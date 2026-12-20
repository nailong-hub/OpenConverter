//! NetEase Cloud Music `.ncm` decoder — 1:1 port of `src/decoders/ncm.js`.

use crate::crypto_util::{aes128_ecb_decrypt_raw, decode_base64_clean, pkcs7_unpad, sniff_audio_format, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"CTENFDAM";
const CORE_KEY: [u8; 16] = [
    0x68, 0x7a, 0x48, 0x52, 0x41, 0x6d, 0x73, 0x6f,
    0x35, 0x6b, 0x49, 0x6e, 0x62, 0x61, 0x78, 0x57,
];
const META_KEY: [u8; 16] = [
    0x23, 0x31, 0x34, 0x6c, 0x6a, 0x6b, 0x5f, 0x21,
    0x5c, 0x5d, 0x26, 0x30, 0x55, 0x3c, 0x27, 0x28,
];
const PREFIX: &[u8] = b"neteasecloudmusic";

#[derive(Debug, Clone)]
pub struct NcmDecodedBuffer {
    pub audio: Vec<u8>,
    pub format: String,
    pub tags: BTreeMap<String, String>,
    pub cover: Option<Vec<u8>>,
    pub music_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DecodeFileResult {
    pub output_path: PathBuf,
    pub format: String,
    pub tags: BTreeMap<String, String>,
    pub cover_path: Option<PathBuf>,
    pub music_id: Option<String>,
}

fn build_rc4_keystream(key: &[u8]) -> [u8; 256] {
    let mut s = [0u8; 256];
    for i in 0..256 {
        s[i] = i as u8;
    }
    let mut j: usize = 0;
    for i in 0..256 {
        j = (j + s[i] as usize + key[i % key.len()] as usize) & 0xff;
        s.swap(i, j);
    }
    let mut k = [0u8; 256];
    for i in 0..256 {
        let idx = (s[i] as usize + s[(i + s[i] as usize) & 0xff] as usize) & 0xff;
        k[i] = s[idx];
    }
    k
}

fn extract_tags(meta: Option<&Value>) -> BTreeMap<String, String> {
    let mut tags = BTreeMap::new();
    let Some(obj) = meta.and_then(|v| v.as_object()) else {
        return tags;
    };
    if let Some(title) = obj.get("musicName").and_then(|v| v.as_str()) {
        if !title.is_empty() {
            tags.insert("title".to_string(), title.to_string());
        }
    }
    if let Some(arr) = obj.get("artist").and_then(|v| v.as_array()) {
        let names: Vec<String> = arr
            .iter()
            .filter_map(|a| {
                if let Some(sub) = a.as_array() {
                    sub.first().and_then(|x| x.as_str()).map(ToString::to_string)
                } else {
                    a.as_str().map(ToString::to_string)
                }
            })
            .filter(|s| !s.is_empty())
            .collect();
        if !names.is_empty() {
            tags.insert("artist".to_string(), names.join(" / "));
        }
    }
    if let Some(album) = obj.get("album").and_then(|v| v.as_str()) {
        if !album.is_empty() {
            tags.insert("album".to_string(), album.to_string());
        }
    }
    tags
}

fn extract_music_id(meta: Option<&Value>) -> Option<String> {
    let obj = meta?.as_object()?;
    let raw = obj.get("musicId").or_else(|| obj.get("musicid"))?;
    let s = match raw {
        Value::String(v) => v.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if s.is_empty() { None } else { Some(s) }
}

fn infer_extension(meta: Option<&Value>, probe: &[u8]) -> String {
    if let Some(fmt) = sniff_audio_format(probe) {
        return fmt.to_string();
    }
    if let Some(fmt) = meta.and_then(|m| m.get("format")).and_then(|v| v.as_str()) {
        if fmt.eq_ignore_ascii_case("flac") {
            return "flac".to_string();
        }
    }
    "mp3".to_string()
}

fn parse_meta_block(meta_enc: &mut [u8]) -> Option<Value> {
    for b in meta_enc.iter_mut() {
        *b ^= 0x63;
    }
    if meta_enc.len() <= 22 {
        return None;
    }
    let b64_str = std::str::from_utf8(&meta_enc[22..]).ok()?;
    let raw = decode_base64_clean(b64_str).ok()?;
    let dec = aes128_ecb_decrypt_raw(&raw, &META_KEY).ok()?;
    let unpadded = pkcs7_unpad(&dec).ok()?;
    let text = std::str::from_utf8(unpadded).ok()?;
    let json_text = text.get(6..)?;
    serde_json::from_str(json_text).ok()
}

fn read_u32_le(slice: &[u8], off: usize) -> Result<usize> {
    if off + 4 > slice.len() {
        return Err("NCM header truncated".to_string());
    }
    Ok(u32::from_le_bytes([slice[off], slice[off + 1], slice[off + 2], slice[off + 3]]) as usize)
}

fn parse_keystream(key_enc: &mut [u8]) -> Result<[u8; 256]> {
    for b in key_enc.iter_mut() {
        *b ^= 0x64;
    }
    let dec = aes128_ecb_decrypt_raw(key_enc, &CORE_KEY)?;
    let plain = pkcs7_unpad(&dec)?;
    if plain.len() < PREFIX.len() || &plain[..PREFIX.len()] != PREFIX {
        return Err("Key block did not start with neteasecloudmusic".to_string());
    }
    let rc4_key = &plain[PREFIX.len()..];
    if rc4_key.is_empty() {
        return Err("NCM RC4 key is empty".to_string());
    }
    Ok(build_rc4_keystream(rc4_key))
}

fn cover_ext(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 4 && bytes[0] == 0x89 && bytes[1] == 0x50 {
        "png"
    } else {
        "jpg"
    }
}

pub fn decrypt_buffer(ncm: &[u8]) -> Result<NcmDecodedBuffer> {
    if ncm.len() < 14 || &ncm[..8] != MAGIC {
        return Err("not a valid NCM file: missing CTENFDAM magic".to_string());
    }
    let mut off = 10usize;
    let key_len = read_u32_le(ncm, off)?;
    off += 4;
    if key_len == 0 || off + key_len > ncm.len() {
        return Err(format!("Invalid NCM key length: {key_len}"));
    }
    let mut key_enc = ncm[off..off + key_len].to_vec();
    off += key_len;
    let ks = parse_keystream(&mut key_enc)?;

    let meta_len = read_u32_le(ncm, off)?;
    off += 4;
    let meta = if meta_len > 0 {
        if off + meta_len > ncm.len() {
            return Err("Meta length exceeds file size".to_string());
        }
        let mut meta_enc = ncm[off..off + meta_len].to_vec();
        off += meta_len;
        parse_meta_block(&mut meta_enc)
    } else {
        None
    };

    if off + 5 + 8 > ncm.len() {
        return Err("NCM header truncated before image section".to_string());
    }
    off += 5;
    let image_space = read_u32_le(ncm, off)?;
    off += 4;
    let image_size = read_u32_le(ncm, off)?;
    off += 4;
    if image_size > image_space || off + image_space > ncm.len() {
        return Err("Header parsing ran past end of file".to_string());
    }
    let cover = if image_size > 0 {
        Some(ncm[off..off + image_size].to_vec())
    } else {
        None
    };
    off += image_space;

    let mut audio = ncm[off..].to_vec();
    for (i, b) in audio.iter_mut().enumerate() {
        *b ^= ks[(i + 1) & 0xff];
    }
    let format = infer_extension(meta.as_ref(), &audio[..audio.len().min(16)]);
    let tags = extract_tags(meta.as_ref());
    let music_id = extract_music_id(meta.as_ref());
    Ok(NcmDecodedBuffer { audio, format, tags, cover, music_id })
}

fn read_u32_file(file: &mut File, pos: u64) -> Result<u64> {
    let mut b = [0u8; 4];
    file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    file.read_exact(&mut b).map_err(|e| format!("NCM header truncated: {e}"))?;
    Ok(u32::from_le_bytes(b) as u64)
}

pub fn decode_file(input_path: &Path, output_dir: &Path, extract_cover: bool) -> Result<DecodeFileResult> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let file_len = fs::metadata(input_path).map_err(|e| e.to_string())?.len();
    let mut f = File::open(input_path).map_err(|e| e.to_string())?;
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic)
        .map_err(|_| "not a valid NCM file: missing CTENFDAM magic".to_string())?;
    if &magic != MAGIC {
        return Err("not a valid NCM file: missing CTENFDAM magic".to_string());
    }
    let mut pos = 10u64;
    let key_len = read_u32_file(&mut f, pos)?;
    pos += 4;
    if key_len == 0 || pos + key_len > file_len {
        return Err(format!("Invalid NCM key length: {key_len}"));
    }
    let mut key_enc = vec![0u8; key_len as usize];
    f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    f.read_exact(&mut key_enc).map_err(|e| e.to_string())?;
    pos += key_len;
    let ks = parse_keystream(&mut key_enc)?;

    let meta_len = read_u32_file(&mut f, pos)?;
    pos += 4;
    let meta = if meta_len > 0 {
        if pos + meta_len > file_len {
            return Err("Meta length exceeds file size".to_string());
        }
        let mut meta_enc = vec![0u8; meta_len as usize];
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        f.read_exact(&mut meta_enc).map_err(|e| e.to_string())?;
        pos += meta_len;
        parse_meta_block(&mut meta_enc)
    } else {
        None
    };

    pos += 5;
    let image_space = read_u32_file(&mut f, pos)?;
    pos += 4;
    let image_size = read_u32_file(&mut f, pos)?;
    pos += 4;
    if image_size > image_space || pos + image_space > file_len {
        return Err("Header parsing ran past end of file".to_string());
    }
    let cover_bytes = if extract_cover && image_size > 0 {
        let mut buf = vec![0u8; image_size as usize];
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        Some(buf)
    } else {
        None
    };
    pos += image_space;

    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.ncm.oc-partial"));
    let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);
    let mut audio_off = 0usize;
    f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        for i in 0..n {
            buf[i] ^= ks[(audio_off + i + 1) & 0xff];
        }
        if probe.len() < 16 {
            let take = (16 - probe.len()).min(n);
            probe.extend_from_slice(&buf[..take]);
        }
        if let Err(e) = out.write_all(&buf[..n]) {
            drop(out);
            let _ = fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        audio_off += n;
    }
    drop(out);

    let format = infer_extension(meta.as_ref(), &probe);
    let output_path = output_dir.join(format!("{stem}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    let cover_path = if let Some(img) = cover_bytes {
        let cp = output_dir.join(format!("{stem}.cover.{}", cover_ext(&img)));
        fs::write(&cp, &img).ok().map(|_| cp)
    } else {
        None
    };

    Ok(DecodeFileResult {
        output_path,
        format,
        tags: extract_tags(meta.as_ref()),
        cover_path,
        music_id: extract_music_id(meta.as_ref()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockEncrypt, KeyInit};
    use aes::Aes128;

    fn aes128_ecb_encrypt(plain: &[u8], key: &[u8; 16]) -> Vec<u8> {
        let pad = 16 - (plain.len() % 16);
        let mut buf = plain.to_vec();
        buf.extend(std::iter::repeat(pad as u8).take(pad));
        let cipher = Aes128::new(key.into());
        for chunk in buf.chunks_exact_mut(16) {
            cipher.encrypt_block(chunk.into());
        }
        buf
    }

    #[test]
    fn roundtrip_synthetic_ncm_flac_with_meta_and_cover() {
        let rc4_key = b"0123456789abcdef";
        let mut key_block = Vec::from(PREFIX);
        key_block.extend_from_slice(rc4_key);
        let mut key_enc = aes128_ecb_encrypt(&key_block, &CORE_KEY);
        for b in &mut key_enc {
            *b ^= 0x64;
        }
        let meta_json = r#"music:{"musicId":42,"musicName":"Test Song","artist":[["Tester",1]],"album":"Test Album","format":"flac"}"#;
        let meta_aes = aes128_ecb_encrypt(meta_json.as_bytes(), &META_KEY);
        let mut meta_enc = format!("163 key(Don't modify):{}", crate::crypto_util::encode_base64(&meta_aes)).into_bytes();
        for b in &mut meta_enc {
            *b ^= 0x63;
        }
        let cover = b"\x89PNG\r\n\x1a\nfake".to_vec();
        let mut plain_audio = vec![0x55u8; 70_000];
        plain_audio[..4].copy_from_slice(b"fLaC");
        let ks = build_rc4_keystream(rc4_key);
        let mut enc_audio = plain_audio.clone();
        for (i, b) in enc_audio.iter_mut().enumerate() {
            *b ^= ks[(i + 1) & 0xff];
        }

        let mut ncm = Vec::new();
        ncm.extend_from_slice(MAGIC);
        ncm.extend_from_slice(&[0, 0]);
        ncm.extend_from_slice(&(key_enc.len() as u32).to_le_bytes());
        ncm.extend_from_slice(&key_enc);
        ncm.extend_from_slice(&(meta_enc.len() as u32).to_le_bytes());
        ncm.extend_from_slice(&meta_enc);
        ncm.extend_from_slice(&[0; 5]);
        ncm.extend_from_slice(&(cover.len() as u32).to_le_bytes());
        ncm.extend_from_slice(&(cover.len() as u32).to_le_bytes());
        ncm.extend_from_slice(&cover);
        ncm.extend_from_slice(&enc_audio);

        let dec = decrypt_buffer(&ncm).expect("ncm decrypt");
        assert_eq!(dec.format, "flac");
        assert_eq!(dec.audio, plain_audio);
        assert_eq!(dec.music_id.as_deref(), Some("42"));
        assert_eq!(dec.tags.get("title").map(String::as_str), Some("Test Song"));
        assert_eq!(dec.tags.get("artist").map(String::as_str), Some("Tester"));
        assert_eq!(dec.tags.get("album").map(String::as_str), Some("Test Album"));
        assert_eq!(dec.cover.as_deref(), Some(cover.as_slice()));
    }

    #[test]
    fn rejects_invalid_magic() {
        assert!(decrypt_buffer(b"NOT_NCM_FILE_DATA").is_err());
    }
}

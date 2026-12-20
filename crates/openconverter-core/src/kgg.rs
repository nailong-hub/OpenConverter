//! KuGou KGG v5 decoder — 1:1 port of `src/decoders/kgg/{header,ekey,index}.js`.

use crate::crypto_util::{
    decode_base64_clean, decrypt_tencent_tea, sniff_audio_format, Result, TENCENT_FLAC_TRAILER,
};
use crate::qmc::Qmc2Cipher;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: [u8; 16] = [
    0x7c, 0xd5, 0x32, 0xeb, 0x86, 0x02, 0x7f, 0x4b,
    0xa8, 0xaf, 0xa6, 0x8e, 0x0f, 0xff, 0x99, 0x14,
];
pub const PREFIX_SIZE: usize = 1024;
const ID_LENGTH_OFFSET: usize = 0x44;
const ID_OFFSET: usize = 0x48;
const MAX_ID_LENGTH: usize = 256;

const V2_PREFIX: &[u8] = b"QQMusic EncV2,Key:";
const SIMPLE_KEY: [u8; 8] = [0x69, 0x56, 0x46, 0x38, 0x2b, 0x20, 0x15, 0x0b];
const V2_KEY_1: [u8; 16] = [
    0x33, 0x38, 0x36, 0x5a, 0x4a, 0x59, 0x21, 0x40,
    0x23, 0x2a, 0x24, 0x25, 0x5e, 0x26, 0x29, 0x28,
];
const V2_KEY_2: [u8; 16] = [
    0x2a, 0x2a, 0x23, 0x21, 0x28, 0x23, 0x24, 0x25,
    0x26, 0x5e, 0x61, 0x31, 0x63, 0x5a, 0x2c, 0x54,
];

#[derive(Debug, Clone)]
pub struct KggHeader {
    pub header_length: usize,
    pub crypto_version: u32,
    pub encryption_key_id: String,
}

pub fn parse_header(prefix: &[u8]) -> Result<KggHeader> {
    if prefix.len() < ID_OFFSET {
        return Err(format!("KGG header is truncated: {} < {ID_OFFSET}", prefix.len()));
    }
    if prefix[..MAGIC.len()] != MAGIC {
        return Err("Not a valid KGG v5 file (invalid magic)".to_string());
    }
    let header_length = u32::from_le_bytes([prefix[0x10], prefix[0x11], prefix[0x12], prefix[0x13]]) as usize;
    if header_length < ID_OFFSET || header_length > prefix.len() {
        return Err(format!("KGG header length is invalid: {header_length}"));
    }
    let crypto_version = u32::from_le_bytes([prefix[0x14], prefix[0x15], prefix[0x16], prefix[0x17]]);
    if crypto_version != 3 && crypto_version != 5 {
        if crypto_version == 7 {
            return Err("检测到 KGG crypto version 7，当前版本暂不支持；请在 GitHub Issue #6 附上样本文件与报错以供分析支持".to_string());
        }
        return Err(format!("Unsupported KGG crypto version: {crypto_version}"));
    }
    let id_len = u32::from_le_bytes([
        prefix[ID_LENGTH_OFFSET],
        prefix[ID_LENGTH_OFFSET + 1],
        prefix[ID_LENGTH_OFFSET + 2],
        prefix[ID_LENGTH_OFFSET + 3],
    ]) as usize;
    if id_len == 0 || id_len > MAX_ID_LENGTH {
        return Err(format!("KGG key id length is invalid: {id_len}"));
    }
    if ID_OFFSET + id_len > header_length || ID_OFFSET + id_len > prefix.len() {
        return Err("KGG key id exceeds header length".to_string());
    }
    let id = std::str::from_utf8(&prefix[ID_OFFSET..ID_OFFSET + id_len])
        .map_err(|_| "KGG key id is not valid UTF-8".to_string())?;
    if id.trim().is_empty() {
        return Err("KGG key id is empty".to_string());
    }
    Ok(KggHeader {
        header_length,
        crypto_version,
        encryption_key_id: id.to_string(),
    })
}

pub fn derive_v1_ekey(raw: &[u8]) -> Result<Vec<u8>> {
    if raw.len() < 16 {
        return Err("KGG ekey is too short".to_string());
    }
    let mut tea_key = [0u8; 16];
    for i in 0..8 {
        tea_key[i * 2] = SIMPLE_KEY[i];
        tea_key[i * 2 + 1] = raw[i];
    }
    let suffix = decrypt_tencent_tea(&raw[8..], &tea_key)?;
    let mut out = Vec::with_capacity(8 + suffix.len());
    out.extend_from_slice(&raw[..8]);
    out.extend_from_slice(&suffix);
    Ok(out)
}

pub fn unwrap_ekey(encoded: &str) -> Result<Vec<u8>> {
    let mut raw = decode_base64_clean(encoded)?;
    if raw.len() >= V2_PREFIX.len() && &raw[..V2_PREFIX.len()] == V2_PREFIX {
        let l1 = decrypt_tencent_tea(&raw[V2_PREFIX.len()..], &V2_KEY_1)?;
        let l2 = decrypt_tencent_tea(&l1, &V2_KEY_2)?;
        let inner = std::str::from_utf8(&l2)
            .map_err(|_| "KGG V2 ekey inner is not valid ASCII".to_string())?;
        if inner.contains(' ') {
            return Err("KGG V2 ekey inner is not valid ASCII".to_string());
        }
        raw = decode_base64_clean(inner)?;
    }
    derive_v1_ekey(&raw)
}

#[derive(Debug, Clone)]
pub struct KggDecodeResult {
    pub output_path: PathBuf,
    pub format: String,
    pub stripped_trailer: bool,
}

pub fn decode_file(
    input_path: &Path,
    output_dir: &Path,
    keys: &BTreeMap<String, String>,
) -> Result<KggDecodeResult> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let file_len = fs::metadata(input_path).map_err(|e| e.to_string())?.len();
    let mut f = File::open(input_path).map_err(|e| e.to_string())?;

    let prefix_len = PREFIX_SIZE.min(file_len as usize);
    let mut prefix = vec![0u8; prefix_len];
    f.read_exact(&mut prefix)
        .map_err(|_| "Not a valid KGG v5 file (invalid magic)".to_string())?;
    let hdr = parse_header(&prefix)?;
    if hdr.crypto_version != 5 {
        return Err(format!("KGG crypto version {} belongs to the legacy decoder", hdr.crypto_version));
    }

    let encoded = keys.get(&hdr.encryption_key_id).ok_or_else(|| {
        if keys.is_empty() {
            "No KGG keys imported; auto-scan could not locate KGMusicV3.db keys.".to_string()
        } else {
            format!("Missing KGG key for {}; play the track once in KuGou so its key is written to KGMusicV3.db", hdr.encryption_key_id)
        }
    })?;
    let v1_key = unwrap_ekey(encoded)?;
    let cipher = Qmc2Cipher::new(v1_key)?;

    let audio_len = file_len
        .checked_sub(hdr.header_length as u64)
        .ok_or_else(|| "KGG audio data is empty".to_string())?;
    if audio_len == 0 {
        return Err("KGG audio data is empty".to_string());
    }

    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.kgg.oc-partial"));
    let mut out = OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&tmp_path)
        .map_err(|e| e.to_string())?;

    f.seek(SeekFrom::Start(hdr.header_length as u64)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);
    let mut offset = 0u64;
    while offset < audio_len {
        let want = (buf.len() as u64).min(audio_len - offset) as usize;
        let n = f.read(&mut buf[..want]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        cipher.apply(&mut buf[..n], offset);
        if probe.len() < 16 {
            let take = (16 - probe.len()).min(n);
            probe.extend_from_slice(&buf[..take]);
        }
        if let Err(e) = out.write_all(&buf[..n]) {
            drop(out);
            let _ = fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        offset += n as u64;
    }

    let format = sniff_audio_format(&probe).unwrap_or("mp3");
    let mut stripped_trailer = false;
    let tlen = TENCENT_FLAC_TRAILER.len() as u64;
    if format == "flac" && offset > tlen {
        let mut tail = [0u8; 15];
        out.seek(SeekFrom::Start(offset - tlen)).map_err(|e| e.to_string())?;
        if out.read_exact(&mut tail).is_ok() && tail == TENCENT_FLAC_TRAILER {
            out.set_len(offset - tlen).map_err(|e| e.to_string())?;
            stripped_trailer = true;
        }
    }
    drop(out);

    let output_path = output_dir.join(format!("{stem}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    Ok(KggDecodeResult {
        output_path,
        format: format.to_string(),
        stripped_trailer,
    })
}

pub struct KggDecodedBuffer {
    pub audio: Vec<u8>,
    pub format: String,
    pub stripped_trailer: bool,
}

/// Pure in-memory decode for KuGou KGG v5 buffers using a single caller-supplied
/// encoded ekey (strips the trailing 15-byte `TENCENT_FLAC_TRAILER` when present).
pub fn decrypt_buffer(input: &[u8], encoded_ekey: &str) -> Result<KggDecodedBuffer> {
    let hdr = parse_header(input)?;
    if hdr.crypto_version != 5 {
        return Err(format!("KGG crypto version {} belongs to the legacy decoder", hdr.crypto_version));
    }
    if input.len() <= hdr.header_length {
        return Err("KGG audio data is empty".to_string());
    }
    let v1_key = unwrap_ekey(encoded_ekey)?;
    let cipher = Qmc2Cipher::new(v1_key)?;
    let mut audio = input[hdr.header_length..].to_vec();
    cipher.apply(&mut audio, 0);
    let probe_len = audio.len().min(16);
    let format = sniff_audio_format(&audio[..probe_len]).unwrap_or("mp3");
    let mut stripped_trailer = false;
    let tlen = TENCENT_FLAC_TRAILER.len();
    if format == "flac" && audio.len() > tlen && audio[audio.len() - tlen..] == TENCENT_FLAC_TRAILER {
        audio.truncate(audio.len() - tlen);
        stripped_trailer = true;
    }
    Ok(KggDecodedBuffer {
        audio,
        format: format.to_string(),
        stripped_trailer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_util::{encode_base64, encrypt_tencent_tea};

    fn wrap_v2(v1_key: &[u8]) -> String {
        let mut tea_key = [0u8; 16];
        for i in 0..8 {
            tea_key[i * 2] = SIMPLE_KEY[i];
            tea_key[i * 2 + 1] = v1_key[i];
        }
        let mut v1_raw = v1_key[..8].to_vec();
        v1_raw.extend_from_slice(&encrypt_tencent_tea(&v1_key[8..], &tea_key));
        let inner = encode_base64(&v1_raw);
        let l2 = encrypt_tencent_tea(inner.as_bytes(), &V2_KEY_2);
        let l1 = encrypt_tencent_tea(&l2, &V2_KEY_1);
        let mut wrapped = Vec::from(V2_PREFIX);
        wrapped.extend_from_slice(&l1);
        encode_base64(&wrapped)
    }

    #[test]
    fn roundtrip_v5_map_and_rc4_and_strips_15_byte_flac_trailer() {
        for key_len in [256usize, 512usize] {
            let v1_key: Vec<u8> = (0..key_len).map(|i| ((i * 19 + 3) & 0xff) as u8).collect();
            let wrapped = wrap_v2(&v1_key);
            assert_eq!(unwrap_ekey(&wrapped).unwrap(), v1_key);

            let key_id = "0123456789abcdef0123456789abcdef";
            let mut hdr = vec![0u8; PREFIX_SIZE];
            hdr[..16].copy_from_slice(&MAGIC);
            hdr[0x10..0x14].copy_from_slice(&(PREFIX_SIZE as u32).to_le_bytes());
            hdr[0x14..0x18].copy_from_slice(&5u32.to_le_bytes());
            hdr[0x44..0x48].copy_from_slice(&(key_id.len() as u32).to_le_bytes());
            hdr[0x48..0x48 + key_id.len()].copy_from_slice(key_id.as_bytes());

            let mut flac = (0..70_000).map(|i| ((i * 23 + 1) & 0xff) as u8).collect::<Vec<_>>();
            flac[..4].copy_from_slice(b"fLaC");
            let mut enc = flac.clone();
            enc.extend_from_slice(&TENCENT_FLAC_TRAILER);
            Qmc2Cipher::new(v1_key).unwrap().apply(&mut enc, 0);

            let mut all = hdr;
            all.extend_from_slice(&enc);

            let tmp = std::env::temp_dir().join(format!("oc-kgg-test-{key_len}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp).unwrap();
            let in_path = tmp.join("track.kgg");
            fs::write(&in_path, &all).unwrap();

            let mut keys = BTreeMap::new();
            keys.insert(key_id.to_string(), wrapped);
            let res = decode_file(&in_path, &tmp.join("out"), &keys).unwrap();
            assert_eq!(res.format, "flac");
            assert!(res.stripped_trailer);
            assert_eq!(fs::read(&res.output_path).unwrap(), flac);
            let _ = fs::remove_dir_all(&tmp);
        }
    }

    #[test]
    fn v7_reports_issue_6() {
        let mut hdr = vec![0u8; PREFIX_SIZE];
        hdr[..16].copy_from_slice(&MAGIC);
        hdr[0x10..0x14].copy_from_slice(&(PREFIX_SIZE as u32).to_le_bytes());
        hdr[0x14..0x18].copy_from_slice(&7u32.to_le_bytes());
        let err = parse_header(&hdr).unwrap_err();
        assert!(err.contains("Issue #6"));
    }
}

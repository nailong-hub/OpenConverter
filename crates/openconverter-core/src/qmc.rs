//! QQ Music QMCv2 / `musicex` v1 decoder, shared QMC2 Map/RC4 cipher,
//! `CgiGetVkey` HTTP client, and local `ekey` cache.
//!
//! 1:1 port of `src/decoders/qmc.js` and `src/decoders/kgg/qmc2.js`.

use crate::crypto_util::{
    decode_base64_clean, decrypt_tencent_tea, sniff_audio_format, Result, TENCENT_FLAC_TRAILER,
};
use regex::Regex;
#[cfg(feature = "net")]
use serde_json::json;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const MAP_OFFSET_BOUNDARY: u64 = 0x7fff;
pub const MAP_INDEX_OFFSET: u64 = 71214;
pub const RC4_FIRST_SEGMENT_SIZE: u64 = 128;
pub const RC4_SEGMENT_SIZE: u64 = 5120;

const MIX_KEY_1: [u8; 16] = [
    0x33, 0x38, 0x36, 0x5a, 0x4a, 0x59, 0x21, 0x40,
    0x23, 0x2a, 0x24, 0x25, 0x5e, 0x26, 0x29, 0x28,
];
const MIX_KEY_2: [u8; 16] = [
    0x2a, 0x24, 0x25, 0x5e, 0x26, 0x29, 0x28, 0x23,
    0x40, 0x21, 0x33, 0x38, 0x36, 0x5a, 0x4a, 0x59,
];
const MAX_EKEY_LEN: u64 = 0xffff;

pub enum Qmc2Cipher {
    Map(Vec<u8>),
    Rc4(Qmc2Rc4),
}

impl Qmc2Cipher {
    pub fn new(key: Vec<u8>) -> Result<Self> {
        if key.is_empty() {
            return Err("QMC2 key is empty".to_string());
        }
        if key.len() <= 300 {
            Ok(Self::Map(key))
        } else {
            Ok(Self::Rc4(Qmc2Rc4::new(key)))
        }
    }

    pub fn apply(&self, buf: &mut [u8], abs_offset: u64) {
        match self {
            Self::Map(key) => {
                let klen = key.len() as u64;
                for (i, b) in buf.iter_mut().enumerate() {
                    let mut off = abs_offset + i as u64;
                    if off > MAP_OFFSET_BOUNDARY {
                        off %= MAP_OFFSET_BOUNDARY;
                    }
                    let ki = ((off * off + MAP_INDEX_OFFSET) % klen) as usize;
                    let val = key[ki];
                    let shift = ((ki & 7) + 4) % 8;
                    let mask = if shift == 0 {
                        val
                    } else {
                        ((val as u32) << shift | (val as u32) >> shift) as u8
                    };
                    *b ^= mask;
                }
            }
            Self::Rc4(rc4) => rc4.apply(buf, abs_offset),
        }
    }
}

pub struct Qmc2Rc4 {
    key: Vec<u8>,
    sbox: Vec<u8>,
    hash: u32,
}

impl Qmc2Rc4 {
    pub fn new(key: Vec<u8>) -> Self {
        let n = key.len();
        let mut sbox: Vec<u8> = (0..n).map(|i| (i & 0xff) as u8).collect();
        let mut j: usize = 0;
        for i in 0..n {
            j = (j + sbox[i] as usize + key[i] as usize) % n;
            sbox.swap(i, j);
        }
        let mut hash: u32 = 1;
        for &b in &key {
            if b == 0 {
                continue;
            }
            let next = hash.wrapping_mul(b as u32);
            if next == 0 || next <= hash {
                break;
            }
            hash = next;
        }
        Self { key, sbox, hash }
    }

    fn segment_skip(&self, segment_id: u64) -> usize {
        let n = self.key.len();
        let seed = self.key[(segment_id as usize) % n] as u64;
        if seed == 0 {
            return 0;
        }
        let idx = ((self.hash as f64) / (((segment_id + 1) as f64) * (seed as f64)) * 100.0).floor() as u64;
        (idx as usize) % n
    }

    fn apply_segment(&self, slice: &mut [u8], seg_offset: u64) {
        let n = self.sbox.len();
        let mut state = self.sbox.clone();
        let skip = (seg_offset % RC4_SEGMENT_SIZE) as usize + self.segment_skip(seg_offset / RC4_SEGMENT_SIZE);
        let mut j: usize = 0;
        let mut k: usize = 0;
        for _ in 0..skip {
            j = (j + 1) % n;
            k = (k + state[j] as usize) % n;
            state.swap(j, k);
        }
        for byte in slice.iter_mut() {
            j = (j + 1) % n;
            k = (k + state[j] as usize) % n;
            state.swap(j, k);
            let stream = state[(state[j] as usize + state[k] as usize) % n];
            *byte ^= stream;
        }
    }

    pub fn apply(&self, buf: &mut [u8], mut offset: u64) {
        let mut pos = 0usize;
        let mut rem = buf.len();

        if offset < RC4_FIRST_SEGMENT_SIZE {
            let count = rem.min((RC4_FIRST_SEGMENT_SIZE - offset) as usize);
            for i in 0..count {
                let ki = self.segment_skip(offset + i as u64);
                buf[pos + i] ^= self.key[ki];
            }
            offset += count as u64;
            pos += count;
            rem -= count;
        }

        if rem > 0 && offset % RC4_SEGMENT_SIZE != 0 {
            let to_boundary = (RC4_SEGMENT_SIZE - (offset % RC4_SEGMENT_SIZE)) as usize;
            let count = rem.min(to_boundary);
            self.apply_segment(&mut buf[pos..pos + count], offset);
            offset += count as u64;
            pos += count;
            rem -= count;
        }

        while rem > RC4_SEGMENT_SIZE as usize {
            let seg = RC4_SEGMENT_SIZE as usize;
            self.apply_segment(&mut buf[pos..pos + seg], offset);
            offset += RC4_SEGMENT_SIZE;
            pos += seg;
            rem -= seg;
        }

        if rem > 0 {
            self.apply_segment(&mut buf[pos..pos + rem], offset);
        }
    }
}

fn simple_make_key(salt: f64, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((salt + (i as f64) * 0.1).tan().abs() * 100.0) as i64 as u8)
        .collect()
}

fn decrypt_v2_key(key_buf: &[u8]) -> Result<Vec<u8>> {
    const V2_PREFIX: &[u8] = b"QQMusic EncV2,Key:";
    if key_buf.len() >= V2_PREFIX.len() && &key_buf[..V2_PREFIX.len()] == V2_PREFIX {
        let l1 = decrypt_tencent_tea(&key_buf[V2_PREFIX.len()..], &MIX_KEY_1)?;
        let l2 = decrypt_tencent_tea(&l1, &MIX_KEY_2)?;
        let inner = std::str::from_utf8(&l2).map_err(|e| e.to_string())?;
        let key_dec = decode_base64_clean(inner)?;
        if key_dec.len() < 16 {
            return Err("EncV2 key decode failed".to_string());
        }
        return Ok(key_dec);
    }
    Ok(key_buf.to_vec())
}

pub fn derive_qmc_key(ekey_b64: &str) -> Result<Vec<u8>> {
    let raw_orig = decode_base64_clean(ekey_b64)?;
    if raw_orig.len() < 16 {
        return Ok(raw_orig);
    }
    let attempt = (|| -> Result<Vec<u8>> {
        let raw_dec = decrypt_v2_key(&raw_orig)?;
        let simple = simple_make_key(106.0, 8);
        let mut tea_key = [0u8; 16];
        for i in 0..8 {
            tea_key[i * 2] = simple[i];
            tea_key[i * 2 + 1] = raw_dec[i];
        }
        let sub = decrypt_tencent_tea(&raw_dec[8..], &tea_key)?;
        let mut final_key = Vec::with_capacity(8 + sub.len());
        final_key.extend_from_slice(&raw_dec[..8]);
        final_key.extend_from_slice(&sub);
        Ok(final_key)
    })();
    Ok(attempt.unwrap_or(raw_orig))
}

#[derive(Debug, Clone)]
pub enum DetectedKey {
    Embedded {
        ekey: String,
        audio_offset: u64,
        audio_len: u64,
    },
    Musicex {
        song_mid: String,
        file_mid: String,
        raw_filename: String,
        audio_offset: u64,
        audio_len: u64,
    },
}

fn is_valid_b64_ekey(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

fn decode_utf16le_trimmed(bytes: &[u8]) -> String {
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&u16s).trim_end_matches('\0').to_string()
}

fn read_at<R: Read + Seek>(reader: &mut R, pos: u64, size: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; size];
    reader.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    let mut got = 0;
    while got < size {
        let n = reader.read(&mut buf[got..]).map_err(|e| e.to_string())?;
        if n == 0 {
            buf.truncate(got);
            break;
        }
        got += n;
    }
    Ok(buf)
}

pub fn detect_key_from_reader<R: Read + Seek>(reader: &mut R, len: u64) -> Result<Option<DetectedKey>> {
    if len < 0x18 {
        return Ok(None);
    }
    let head = read_at(reader, 0, 4)?;
    if &head == b"STag" {
        let elen_bytes = read_at(reader, 0x14, 4)?;
        let ekey_len = u32::from_le_bytes([elen_bytes[0], elen_bytes[1], elen_bytes[2], elen_bytes[3]]) as u64;
        let audio_offset = 0x18 + ekey_len;
        if ekey_len > 0 && ekey_len <= MAX_EKEY_LEN && audio_offset < len {
            let ekey_bytes = read_at(reader, 0x18, ekey_len as usize)?;
            let ekey = String::from_utf8_lossy(&ekey_bytes).trim().to_string();
            if is_valid_b64_ekey(&ekey) {
                return Ok(Some(DetectedKey::Embedded {
                    ekey,
                    audio_offset,
                    audio_len: len - audio_offset,
                }));
            }
        }
        return Ok(None);
    }

    let tail16 = read_at(reader, len - 16, 16)?;
    let tail4 = &tail16[12..16];
    if &tail16[8..16] == b"musicex\0" {
        let tail_size = u32::from_le_bytes([tail16[0], tail16[1], tail16[2], tail16[3]]) as u64;
        if tail_size > 0 && tail_size < len - 16 {
            let tail = read_at(reader, len - 16 - tail_size, tail_size as usize)?;
            if tail.len() >= 184 {
                let song_mid = decode_utf16le_trimmed(&tail[28..88]);
                let raw_filename = decode_utf16le_trimmed(&tail[88..184]);
                let ext_re = Regex::new(r"(?i)\.(mflac\d*|mgg\d*|mggl|bkc[a-z0-9]*)$").unwrap();
                let file_mid = ext_re.replace(&raw_filename, "").into_owned();
                return Ok(Some(DetectedKey::Musicex {
                    song_mid,
                    file_mid,
                    raw_filename,
                    audio_offset: 0,
                    audio_len: len - 16 - tail_size,
                }));
            }
        }
        return Err("This file was encrypted with a newer QQ Music client (musicex) without an embedded key. Please ensure QQ Music is running and logged in.".to_string());
    }

    if tail4 == b"STag" && len >= 0x20 {
        return Err("This file contains an STag but no embedded key. 检测到 QQ 音乐 STag 尾部无密钥变体格式（当前版本暂不支持该变体转换）".to_string());
    }

    if tail4 == b"QTag" {
        let meta_len = u32::from_be_bytes([tail16[8], tail16[9], tail16[10], tail16[11]]) as u64;
        if meta_len > 0 && meta_len < len - 8 {
            let audio_len = len - 8 - meta_len;
            let raw_meta = String::from_utf8_lossy(&read_at(reader, audio_len, meta_len as usize)?).into_owned();
            let ekey = raw_meta.split(',').next().unwrap_or("").trim().to_string();
            if is_valid_b64_ekey(&ekey) {
                return Ok(Some(DetectedKey::Embedded {
                    ekey,
                    audio_offset: 0,
                    audio_len,
                }));
            }
        }
        return Ok(None);
    }

    let raw_len = u32::from_le_bytes([tail16[12], tail16[13], tail16[14], tail16[15]]) as u64;
    if raw_len > 0 && raw_len <= MAX_EKEY_LEN && raw_len < len - 4 {
        let audio_len = len - 4 - raw_len;
        let ekey_bytes = read_at(reader, audio_len, raw_len as usize)?;
        let ekey = String::from_utf8_lossy(&ekey_bytes).trim().to_string();
        if is_valid_b64_ekey(&ekey) {
            return Ok(Some(DetectedKey::Embedded {
                ekey,
                audio_offset: 0,
                audio_len,
            }));
        }
    }
    Ok(None)
}

pub fn detect_key_from_file(file: &mut File, len: u64) -> Result<Option<DetectedKey>> {
    detect_key_from_reader(file, len)
}

pub fn read_cached_ekey(cache_path: &Path, cache_key: &str) -> Option<String> {
    let text = fs::read_to_string(cache_path).ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
    let s = val.get(cache_key)?.as_str()?.trim();
    if s.is_empty() { None } else { Some(s.to_string()) }
}

pub fn write_cached_ekey(cache_path: &Path, cache_key: &str, ekey: &str) {
    if cache_key.is_empty() || ekey.trim().is_empty() {
        return;
    }
    let mut map: BTreeMap<String, String> = fs::read_to_string(cache_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.insert(cache_key.to_string(), ekey.trim().to_string());
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = cache_path.with_extension("json.tmp");
    if let Ok(json_text) = serde_json::to_string_pretty(&map) {
        if fs::write(&tmp, json_text).is_ok() {
            let _ = fs::rename(&tmp, cache_path);
        }
    }
}

#[cfg(feature = "net")]
pub fn fetch_ekey_from_api(
    song_mid: &str,
    file_mid: &str,
    raw_filename: &str,
    cookie: &str,
    uin_hint: &str,
    guid_hint: &str,
) -> Result<String> {
    let uin = if !uin_hint.is_empty() {
        uin_hint.trim_start_matches('o').trim_start_matches('0').to_string()
    } else {
        crate::qq_auth::extract_uin_from_cookie(cookie).unwrap_or_default()
    };
    if uin.is_empty() {
        return Err("QQ Music session missing UIN".to_string());
    }
    let guid = if !guid_hint.is_empty() {
        guid_hint.to_string()
    } else {
        crate::qq_auth::extract_guid_from_cookie(cookie).unwrap_or_else(|| "10000".to_string())
    };
    let ext_re = Regex::new(r"(?i)\.(mflac\d*|mgg\d*|mggl|bkc[a-z0-9]*)$").unwrap();
    let target_filename = if ext_re.is_match(raw_filename) {
        raw_filename.to_string()
    } else if file_mid.starts_with("F0") {
        format!("{file_mid}.mflac")
    } else {
        format!("{file_mid}.mgg")
    };

    let body = json!({
        "comm": {
            "cv": 4747474,
            "ct": 24,
            "format": "json",
            "inCharset": "utf-8",
            "outCharset": "utf-8",
            "notice": 0,
            "platform": "yqq.json",
            "needNewCode": 1,
            "uin": uin.parse::<u64>().unwrap_or(0),
            "g_tk_new_20200303": 5381,
            "g_tk": 5381
        },
        "req_1": {
            "module": "vkey.GetVkeyServer",
            "method": "CgiGetVkey",
            "param": {
                "filename": [target_filename],
                "guid": guid,
                "songmid": [song_mid],
                "songtype": [0],
                "uin": uin,
                "loginflag": 1,
                "platform": "20"
            }
        }
    });

    let agent = crate::crypto_util::http_agent();
    let resp = agent
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .set("Content-Type", "application/json")
        .set("Cookie", cookie)
        .set("Referer", "https://y.qq.com/")
        .set("User-Agent", "QQMusic/21")
        .send_json(body)
        .map_err(|e| format!("Network error fetching musicex ekey: {e}"))?;

    let val: Value = resp
        .into_json()
        .map_err(|_| "Invalid API response for musicex ekey".to_string())?;
    let info = val
        .get("req_1")
        .and_then(|r| r.get("data"))
        .and_then(|d| d.get("midurlinfo"))
        .and_then(|m| m.as_array())
        .and_then(|a| a.first());
    if let Some(item) = info {
        if let Some(ekey) = item.get("ekey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            return Ok(ekey.to_string());
        }
        let ret = val
            .get("req_1")
            .and_then(|r| r.get("data"))
            .and_then(|d| d.get("retcode"))
            .map(|v| v.to_string())
            .unwrap_or_default();
        let item_res = item.get("result").map(|v| v.to_string()).unwrap_or_default();
        // Never include API payloads, cookies, or user identifiers in errors.
        return Err(format!("API rejected request (musicex ekey unavailable, retcode={ret}, result={item_res})"));
    }
    Err("Invalid API response for musicex ekey".to_string())
}

// =====================================================================
// QMCv1 static XOR cipher (.qmc0/.qmc3/.qmc4/.qmc6/.qmc8/.qmcflac/.qmcogg)
// =====================================================================

const QMC1_STATIC_BOX: [u8; 256] = [
    0x77, 0x48, 0x32, 0x73, 0xde, 0xf2, 0xc0, 0xc8, 0x95, 0xec, 0x30, 0xb2, 0x51, 0xc3, 0xe1, 0xa0,
    0x9e, 0xe6, 0x9d, 0xcf, 0xfa, 0x7f, 0x14, 0xd1, 0xce, 0xb8, 0xdc, 0xc3, 0x4a, 0x67, 0x93, 0xd6,
    0x28, 0xc2, 0x91, 0x70, 0xca, 0x8d, 0xa2, 0xa4, 0xf0, 0x08, 0x61, 0x90, 0x7e, 0x6f, 0xa2, 0xe0,
    0xeb, 0xae, 0x3e, 0xb6, 0x67, 0xc7, 0x92, 0xf4, 0x91, 0xb5, 0xf6, 0x6c, 0x5e, 0x84, 0x40, 0xf7,
    0xf3, 0x1b, 0x02, 0x7f, 0xd5, 0xab, 0x41, 0x89, 0x28, 0xf4, 0x25, 0xcc, 0x52, 0x11, 0xad, 0x43,
    0x68, 0xa6, 0x41, 0x8b, 0x84, 0xb5, 0xff, 0x2c, 0x92, 0x4a, 0x26, 0xd8, 0x47, 0x6a, 0x7c, 0x95,
    0x61, 0xcc, 0xe6, 0xcb, 0xbb, 0x3f, 0x47, 0x58, 0x89, 0x75, 0xc3, 0x75, 0xa1, 0xd9, 0xaf, 0xcc,
    0x08, 0x73, 0x17, 0xdc, 0xaa, 0x9a, 0xa2, 0x16, 0x41, 0xd8, 0xa2, 0x06, 0xc6, 0x8b, 0xfc, 0x66,
    0x34, 0x9f, 0xcf, 0x18, 0x23, 0xa0, 0x0a, 0x74, 0xe7, 0x2b, 0x27, 0x70, 0x92, 0xe9, 0xaf, 0x37,
    0xe6, 0x8c, 0xa7, 0xbc, 0x62, 0x65, 0x9c, 0xc2, 0x08, 0xc9, 0x88, 0xb3, 0xf3, 0x43, 0xac, 0x74,
    0x2c, 0x0f, 0xd4, 0xaf, 0xa1, 0xc3, 0x01, 0x64, 0x95, 0x4e, 0x48, 0x9f, 0xf4, 0x35, 0x78, 0x95,
    0x7a, 0x39, 0xd6, 0x6a, 0xa0, 0x6d, 0x40, 0xe8, 0x4f, 0xa8, 0xef, 0x11, 0x1d, 0xf3, 0x1b, 0x3f,
    0x3f, 0x07, 0xdd, 0x6f, 0x5b, 0x19, 0x30, 0x19, 0xfb, 0xef, 0x0e, 0x37, 0xf0, 0x0e, 0xcd, 0x16,
    0x49, 0xfe, 0x53, 0x47, 0x13, 0x1a, 0xbd, 0xa4, 0xf1, 0x40, 0x19, 0x60, 0x0e, 0xed, 0x68, 0x09,
    0x06, 0x5f, 0x4d, 0xcf, 0x3d, 0x1a, 0xfe, 0x20, 0x77, 0xe4, 0xd9, 0xda, 0xf9, 0xa4, 0x2b, 0x76,
    0x1c, 0x71, 0xdb, 0x00, 0xbc, 0xfd, 0x0c, 0x6c, 0xa5, 0x47, 0xf7, 0xf6, 0x00, 0x79, 0x4a, 0x11,
];

fn qmc1_mask_byte(offset: u64) -> u8 {
    let idx = if offset < 32_768 {
        offset
    } else {
        offset % MAP_OFFSET_BOUNDARY
    };
    let sq = idx.wrapping_mul(idx).wrapping_add(27) & 0xff;
    QMC1_STATIC_BOX[sq as usize]
}

pub fn apply_v1_mask_range(buf: &mut [u8], start_offset: u64) {
    for (i, b) in buf.iter_mut().enumerate() {
        *b ^= qmc1_mask_byte(start_offset + i as u64);
    }
}

pub fn decrypt_v1_buffer(input: &[u8]) -> Vec<u8> {
    let mut out = input.to_vec();
    apply_v1_mask_range(&mut out, 0);
    out
}

pub fn decode_v1_file(input_path: &Path, output_dir: &Path) -> Result<QmcDecodeResult> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let ext = input_path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_default();
    let expected_fmt = match ext.as_str() {
        ".qmcflac" => "flac",
        ".qmcogg" => "ogg",
        _ => "mp3",
    };
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.qmc1.oc-partial"));

    let mut in_file = File::open(input_path).map_err(|e| e.to_string())?;
    let mut out_file = File::create(&tmp_path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);
    let mut offset = 0u64;

    loop {
        let n = match in_file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(out_file);
                let _ = fs::remove_file(&tmp_path);
                return Err(e.to_string());
            }
        };
        apply_v1_mask_range(&mut buf[..n], offset);
        if probe.len() < 16 {
            let take = (16 - probe.len()).min(n);
            probe.extend_from_slice(&buf[..take]);
        }
        if let Err(e) = out_file.write_all(&buf[..n]) {
            drop(out_file);
            let _ = fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        offset += n as u64;
    }
    drop(out_file);

    let Some(format) = sniff_audio_format(&probe) else {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "QMCv1 解密失败：解密结果不是可识别的音频流（预期 {expected_fmt}）。文件可能已损坏，或并非 QMCv1 加密缓存。"
        ));
    };

    let output_path = output_dir.join(format!("{stem}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    Ok(QmcDecodeResult {
        output_path,
        format: format.to_string(),
        fetched_from_api: false,
        used_cache: false,
    })
}

#[derive(Debug, Clone)]
pub struct QmcDecodeOptions<'a> {
    pub ekey: Option<&'a str>,
    pub qq_cookie: Option<&'a str>,
    pub qq_uin: Option<&'a str>,
    pub qq_guid: Option<&'a str>,
    pub ekey_cache_path: Option<&'a Path>,
}

#[derive(Debug, Clone)]
pub struct QmcDecodeResult {
    pub output_path: PathBuf,
    pub format: String,
    pub fetched_from_api: bool,
    pub used_cache: bool,
}

pub fn decode_file(input_path: &Path, output_dir: &Path, opts: &QmcDecodeOptions<'_>) -> Result<QmcDecodeResult> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let file_len = fs::metadata(input_path).map_err(|e| e.to_string())?.len();
    let mut f = File::open(input_path).map_err(|e| e.to_string())?;
    let detected = detect_key_from_file(&mut f, file_len)?;

    #[cfg_attr(not(feature = "net"), allow(unused_mut))]
    let mut fetched_from_api = false;
    let mut used_cache = false;
    let mut musicex_cache_key: Option<String> = None;
    let (ekey, audio_offset, audio_len, is_musicex) = match detected {
        Some(DetectedKey::Embedded { ekey, audio_offset, audio_len }) => {
            (ekey, audio_offset, audio_len, false)
        }
        Some(DetectedKey::Musicex { song_mid, file_mid, raw_filename, audio_offset, audio_len }) => {
            let ck = if !file_mid.is_empty() { file_mid.clone() } else { song_mid.clone() };
            let resolved = if let Some(cp) = opts.ekey_cache_path {
                read_cached_ekey(cp, &ck).map(|k| {
                    used_cache = true;
                    k
                })
            } else {
                None
            };
            let ekey = match resolved {
                Some(k) => k,
                None => {
                    let supplied = opts.ekey.filter(|s| !s.is_empty());
                    if let Some(k) = supplied {
                        k.to_string()
                    } else {
                        #[cfg(feature = "net")]
                        {
                            let cookie = opts.qq_cookie.filter(|c| !c.is_empty()).ok_or_else(|| {
                                "This musicex file has no embedded key and requires a QQ Music Cookie (auto-detect failed; please ensure QQ Music is running and logged in).".to_string()
                            })?;
                            let k = fetch_ekey_from_api(
                                &song_mid,
                                &file_mid,
                                &raw_filename,
                                cookie,
                                opts.qq_uin.unwrap_or(""),
                                opts.qq_guid.unwrap_or(""),
                            )?;
                            fetched_from_api = true;
                            k
                        }
                        #[cfg(not(feature = "net"))]
                        {
                            let _ = (&song_mid, &file_mid, &raw_filename);
                            return Err("This musicex file has no embedded key and requires an ekey resolved by the caller.".to_string());
                        }
                    }
                }
            };
            musicex_cache_key = Some(ck);
            (ekey, audio_offset, audio_len, true)
        }
        None => {
            let k = opts.ekey.filter(|s| !s.is_empty()).ok_or_else(|| {
                "No embedded key found in this QMCv2 file.".to_string()
            })?;
            (k.to_string(), 0, file_len, false)
        }
    };

    let derived = derive_qmc_key(&ekey)?;
    let cipher = Qmc2Cipher::new(derived)?;

    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.qmc.oc-partial"));
    let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);
    let mut offset = 0u64;
    f.seek(SeekFrom::Start(audio_offset)).map_err(|e| e.to_string())?;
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

    let Some(format) = sniff_audio_format(&probe) else {
        drop(out);
        let _ = fs::remove_file(&tmp_path);
        return Err("QMCv2 decryption failed: decrypted data is not a recognized audio stream.".to_string());
    };

    // Real QQ Music musicex v1 .mflac files place the final FLAC CRC-16 byte at
    // (len - 16 - tailSize), followed by TENCENT_FLAC_TRAILER before the 192-byte footer.
    if is_musicex && format == "flac" && audio_offset + audio_len + 16 <= file_len {
        let mut lookahead = read_at(&mut f, audio_offset + audio_len, 16)?;
        if lookahead.len() == 16 {
            cipher.apply(&mut lookahead, audio_len);
            if lookahead[1..16] == TENCENT_FLAC_TRAILER {
                if let Err(e) = out.write_all(&lookahead[..1]) {
                    drop(out);
                    let _ = fs::remove_file(&tmp_path);
                    return Err(e.to_string());
                }
            }
        }
    }
    drop(out);

    if fetched_from_api {
        if let (Some(cp), Some(ck)) = (opts.ekey_cache_path, musicex_cache_key.as_deref()) {
            write_cached_ekey(cp, ck, &ekey);
        }
    }

    let output_path = output_dir.join(format!("{stem}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    Ok(QmcDecodeResult {
        output_path,
        format: format.to_string(),
        fetched_from_api,
        used_cache,
    })
}

pub struct QmcDecodedBuffer {
    pub audio: Vec<u8>,
    pub format: String,
}

/// Pure in-memory decode for QMCv2 / `musicex` v1 buffers (handles embedded
/// keys, caller-supplied `ekey`, `0x7fff` MapCipher wrap, and final CRC-16 byte
/// recovery before the 15-byte `TENCENT_FLAC_TRAILER`).
pub fn decrypt_buffer(input: &[u8], supplied_ekey: Option<&str>) -> Result<QmcDecodedBuffer> {
    if input.is_empty() {
        return Err("QMC: empty input".to_string());
    }
    let file_len = input.len() as u64;
    let mut cursor = std::io::Cursor::new(input);
    let detected = detect_key_from_reader(&mut cursor, file_len)?;
    let (ekey, audio_offset, audio_len, is_musicex) = match detected {
        Some(DetectedKey::Embedded { ekey, audio_offset, audio_len }) => (ekey, audio_offset, audio_len, false),
        Some(DetectedKey::Musicex { audio_offset, audio_len, .. }) => {
            let k = supplied_ekey
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "This musicex file has no embedded key and requires an ekey resolved by the caller.".to_string())?;
            (k.to_string(), audio_offset, audio_len, true)
        }
        None => {
            let k = supplied_ekey
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "No embedded key found in this QMCv2 file.".to_string())?;
            (k.to_string(), 0, file_len, false)
        }
    };
    let derived = derive_qmc_key(&ekey)?;
    let cipher = Qmc2Cipher::new(derived)?;
    let start = audio_offset as usize;
    let end = (audio_offset + audio_len) as usize;
    if end > input.len() {
        return Err("QMC audio range exceeds buffer length".to_string());
    }
    let mut audio = input[start..end].to_vec();
    cipher.apply(&mut audio, 0);
    let probe_len = audio.len().min(16);
    let Some(format) = sniff_audio_format(&audio[..probe_len]) else {
        return Err("QMCv2 decryption failed: decrypted data is not a recognized audio stream.".to_string());
    };
    if is_musicex && format == "flac" && audio_offset + audio_len + 16 <= file_len {
        let mut lookahead = [0u8; 16];
        lookahead.copy_from_slice(&input[end..end + 16]);
        cipher.apply(&mut lookahead, audio_len);
        if lookahead[1..16] == TENCENT_FLAC_TRAILER {
            audio.push(lookahead[0]);
        }
    }
    Ok(QmcDecodedBuffer {
        audio,
        format: format.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_util::encode_base64;

    #[test]
    fn map_cipher_roundtrip_across_0x7fff_and_0x10000() {
        let key: Vec<u8> = (0..256).map(|i| ((i * 13 + 5) & 0xff) as u8).collect();
        let cipher = Qmc2Cipher::new(key).unwrap();
        let plain: Vec<u8> = (0..70_000).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();
        let mut buf = plain.clone();
        cipher.apply(&mut buf, 0);
        // Decrypt in uneven chunks crossing 0x7fff and 0x10000
        let mut off = 0usize;
        for step in [123usize, 32767, 1024, 65536] {
            let end = (off + step).min(buf.len());
            cipher.apply(&mut buf[off..end], off as u64);
            off = end;
        }
        assert_eq!(buf, plain);
    }

    #[test]
    fn musicex_v1_recovers_final_flac_byte_before_15_byte_trailer() {
        let raw_key: Vec<u8> = (0..256).map(|i| ((i * 17 + 9) & 0xff) as u8).collect();
        let ekey_b64 = encode_base64(&raw_key);
        let derived = derive_qmc_key(&ekey_b64).unwrap();
        let cipher = Qmc2Cipher::new(derived).unwrap();

        let mut flac = vec![0xaa; 512];
        flac[..4].copy_from_slice(b"fLaC");
        flac[4] = 0x80;
        flac[7] = 34;
        flac[511] = 0xb1;

        let mut stream = flac.clone();
        stream.extend_from_slice(&TENCENT_FLAC_TRAILER);
        cipher.apply(&mut stream, 0);

        let mut footer = vec![0u8; 192];
        footer[..4].copy_from_slice(&123456u32.to_le_bytes());
        for (i, u) in "000ThqP30Wzpcy".encode_utf16().enumerate() {
            footer[12 + i * 2..14 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        for (i, u) in "F0M0004M1llh41p23p.mflac".encode_utf16().enumerate() {
            footer[72 + i * 2..74 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        footer[176..180].copy_from_slice(&192u32.to_le_bytes());
        footer[180..184].copy_from_slice(&1u32.to_le_bytes());
        footer[184..192].copy_from_slice(b"musicex\0");

        let tmp = std::env::temp_dir().join(format!("oc-qmc-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let in_path = tmp.join("F0M0004M1llh41p23p.mflac");
        let mut all = stream;
        all.extend_from_slice(&footer);
        fs::write(&in_path, &all).unwrap();

        let cache = tmp.join("cache.json");
        write_cached_ekey(&cache, "F0M0004M1llh41p23p", &ekey_b64);

        let res = decode_file(
            &in_path,
            &tmp.join("out"),
            &QmcDecodeOptions {
                ekey: None,
                qq_cookie: None,
                qq_uin: None,
                qq_guid: None,
                ekey_cache_path: Some(&cache),
            },
        )
        .unwrap();
        assert_eq!(res.format, "flac");
        assert!(res.used_cache);
        let recovered = fs::read(&res.output_path).unwrap();
        assert_eq!(recovered, flac);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn qmc_v1_roundtrip_across_0x7fff_and_rejects_corrupt_input() {
        let mut plain = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        plain.extend((0..70_000).map(|i| ((i * 7 + 19) & 0xff) as u8));
        let enc = decrypt_v1_buffer(&plain);
        assert_eq!(decrypt_v1_buffer(&enc), plain);

        let tmp = std::env::temp_dir().join(format!("oc-qmc1-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let in_path = tmp.join("track.qmc0");
        fs::write(&in_path, &enc).unwrap();
        let res = decode_v1_file(&in_path, &tmp.join("out")).unwrap();
        assert_eq!(res.format, "mp3");
        assert_eq!(fs::read(&res.output_path).unwrap(), plain);

        let bad_path = tmp.join("corrupt.qmc0");
        fs::write(&bad_path, b"not-valid-qmc-audio-data").unwrap();
        let err = decode_v1_file(&bad_path, &tmp.join("out")).unwrap_err();
        assert!(err.contains("QMCv1 解密失败"));

        let _ = fs::remove_dir_all(&tmp);
    }
}

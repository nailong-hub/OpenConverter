//! NetEase Cloud Music PC `.uc` cache file restore.
//!
//! 1:1 port of `src/decoders/uc.js`: every byte is XORed with `0xA3` with no header.

use crate::crypto_util::{sniff_audio_format, Result};
use regex::Regex;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const XOR_KEY: u8 = 0xa3;
const SHORT_PREVIEW_BYTES: u64 = 500 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UcFilenameInfo {
    pub song_id: Option<String>,
    pub bitrate: Option<String>,
    pub hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UcDecodeResult {
    pub output_path: PathBuf,
    pub format: String,
    pub song_id: Option<String>,
    pub note: Option<String>,
}

pub fn restore_buffer(input: &[u8]) -> Result<Vec<u8>> {
    if input.is_empty() {
        return Err("UC 缓存文件为空".to_string());
    }
    Ok(input.iter().map(|b| b ^ XOR_KEY).collect())
}

pub fn parse_uc_filename(filename: &str) -> UcFilenameInfo {
    let base = Path::new(filename)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| filename.to_string());
    let full_re = Regex::new(r"(?i)^(\d+)-(\d+)-([0-9a-f]{32})\.uc$").unwrap();
    if let Some(cap) = full_re.captures(&base) {
        return UcFilenameInfo {
            song_id: Some(cap[1].to_string()),
            bitrate: Some(cap[2].to_string()),
            hash: Some(cap[3].to_string()),
        };
    }
    let fallback_re = Regex::new(r"^(\d+)").unwrap();
    let song_id = fallback_re.captures(&base).map(|c| c[1].to_string());
    UcFilenameInfo {
        song_id,
        bitrate: None,
        hash: None,
    }
}

pub fn decode_file(input_path: &Path, output_dir: &Path) -> Result<UcDecodeResult> {
    let base = input_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if base.to_ascii_lowercase().ends_with(".uc!") {
        return Err(".uc! 分块缓存文件暂未完全证实，跳过处理".to_string());
    }
    let file_len = fs::metadata(input_path).map_err(|e| e.to_string())?.len();
    if file_len == 0 {
        return Err("UC 缓存文件为空".to_string());
    }

    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.uc.oc-partial"));

    let mut in_file = File::open(input_path).map_err(|e| e.to_string())?;
    let mut out_file = File::create(&tmp_path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);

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
        for b in &mut buf[..n] {
            *b ^= XOR_KEY;
        }
        if probe.len() < 16 {
            let take = (16 - probe.len()).min(n);
            probe.extend_from_slice(&buf[..take]);
        }
        if let Err(e) = out_file.write_all(&buf[..n]) {
            drop(out_file);
            let _ = fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
    }
    drop(out_file);

    let format = sniff_audio_format(&probe).unwrap_or("mp3");
    let parsed = parse_uc_filename(&base);
    let out_name = parsed.song_id.as_deref().unwrap_or(&stem);
    let output_path = output_dir.join(format!("{out_name}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    let note = if file_len < SHORT_PREVIEW_BYTES {
        Some("文件尺寸较小（可能为网易云 VIP 试听缓存片段）".to_string())
    } else {
        None
    };

    Ok(UcDecodeResult {
        output_path,
        format: format.to_string(),
        song_id: parsed.song_id,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_fallback_uc_filenames() {
        let full = parse_uc_filename("12345678-320000-0123456789abcdef0123456789abcdef.uc");
        assert_eq!(full.song_id.as_deref(), Some("12345678"));
        assert_eq!(full.bitrate.as_deref(), Some("320000"));
        assert_eq!(full.hash.as_deref(), Some("0123456789abcdef0123456789abcdef"));

        let simple = parse_uc_filename("987654-preview.uc");
        assert_eq!(simple.song_id.as_deref(), Some("987654"));
        assert_eq!(simple.bitrate, None);

        let named = parse_uc_filename("synthetic-tone.uc");
        assert_eq!(named.song_id, None);
    }

    #[test]
    fn restores_uc_buffer_and_file_roundtrip_and_rejects_bad_inputs() {
        let mut plain = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        plain.extend(vec![0x55; 70_000]);
        let enc: Vec<u8> = plain.iter().map(|b| b ^ XOR_KEY).collect();
        assert_eq!(restore_buffer(&enc).unwrap(), plain);
        assert!(restore_buffer(&[]).is_err());

        let tmp = std::env::temp_dir().join(format!("oc-uc-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let bad_part = tmp.join("12345.uc!");
        fs::write(&bad_part, &enc).unwrap();
        assert!(decode_file(&bad_part, &tmp.join("out")).is_err());

        let empty = tmp.join("empty.uc");
        fs::write(&empty, []).unwrap();
        assert!(decode_file(&empty, &tmp.join("out")).is_err());

        let in_path = tmp.join("123456-320000-0123456789abcdef0123456789abcdef.uc");
        fs::write(&in_path, &enc).unwrap();
        let res = decode_file(&in_path, &tmp.join("out")).unwrap();
        assert_eq!(res.format, "mp3");
        assert_eq!(res.song_id.as_deref(), Some("123456"));
        assert!(res.note.is_some());
        assert_eq!(fs::read(&res.output_path).unwrap(), plain);

        let _ = fs::remove_dir_all(&tmp);
    }
}

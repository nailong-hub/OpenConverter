//! Kuwo Music `.kwm` decoder.
//!
//! 1:1 port of `src/decoders/kwm.js`: 32-byte circular XOR mask derived from
//! `seed` (uint32 LE at offset `0x10`) and the fixed 32-byte `ROOT` key.

use crate::crypto_util::{sniff_audio_format, Result};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: &[u8; 12] = b"yeelion-kuwo";
pub const ROOT: &[u8; 32] = b"MoOtOiTvINGwd2E6n0E1i7L5t2IoOoNk";
pub const MASK_SIZE: usize = 32;
pub const AUDIO_OFFSET: u64 = 0x400;
pub const SEED_OFFSET: usize = 0x10;

#[derive(Debug, Clone)]
pub struct KwmDecodeResult {
    pub output_path: PathBuf,
    pub format: String,
}

pub fn build_mask(seed: u32) -> [u8; MASK_SIZE] {
    let decimal = seed.to_string();
    let bytes = decimal.as_bytes();
    let mut mask = [0u8; MASK_SIZE];
    let len = bytes.len().min(MASK_SIZE);
    mask[..len].copy_from_slice(&bytes[..len]);
    for i in 0..MASK_SIZE {
        mask[i] ^= ROOT[i];
    }
    mask
}

pub fn decrypt_buffer(input: &[u8]) -> Result<Vec<u8>> {
    if (input.len() as u64) < AUDIO_OFFSET {
        return Err(format!("KWM: file too small ({} < {AUDIO_OFFSET})", input.len()));
    }
    if &input[..MAGIC.len()] != MAGIC {
        return Err("KWM: bad magic, expected \"yeelion-kuwo\" at offset 0".to_string());
    }
    let seed = u32::from_le_bytes([
        input[SEED_OFFSET],
        input[SEED_OFFSET + 1],
        input[SEED_OFFSET + 2],
        input[SEED_OFFSET + 3],
    ]);
    let mask = build_mask(seed);
    let mut audio = input[AUDIO_OFFSET as usize..].to_vec();
    for (i, b) in audio.iter_mut().enumerate() {
        *b ^= mask[i % MASK_SIZE];
    }
    Ok(audio)
}

pub fn decode_file(input_path: &Path, output_dir: &Path) -> Result<KwmDecodeResult> {
    let file_len = fs::metadata(input_path).map_err(|e| e.to_string())?.len();
    if file_len < AUDIO_OFFSET {
        return Err(format!("KWM: file too small ({file_len} < {AUDIO_OFFSET})"));
    }

    let mut in_file = File::open(input_path).map_err(|e| e.to_string())?;
    let mut header = [0u8; AUDIO_OFFSET as usize];
    in_file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..MAGIC.len()] != MAGIC {
        return Err("KWM: bad magic, expected \"yeelion-kuwo\" at offset 0".to_string());
    }
    let seed = u32::from_le_bytes([
        header[SEED_OFFSET],
        header[SEED_OFFSET + 1],
        header[SEED_OFFSET + 2],
        header[SEED_OFFSET + 3],
    ]);
    let mask = build_mask(seed);

    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".to_string());
    let tmp_path = output_dir.join(format!(".{stem}.kwm.oc-partial"));
    let mut out_file = File::create(&tmp_path).map_err(|e| e.to_string())?;

    in_file
        .seek(SeekFrom::Start(AUDIO_OFFSET))
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut probe = Vec::with_capacity(16);
    let mut audio_offset = 0usize;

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
        for (i, b) in buf[..n].iter_mut().enumerate() {
            *b ^= mask[(audio_offset + i) % MASK_SIZE];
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
        audio_offset += n;
    }
    drop(out_file);

    let format = sniff_audio_format(&probe).unwrap_or("mp3");
    let output_path = output_dir.join(format!("{stem}.{format}"));
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }
    fs::rename(&tmp_path, &output_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    Ok(KwmDecodeResult {
        output_path,
        format: format.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_synthetic_kwm(plain: &[u8], seed: u32) -> Vec<u8> {
        let mut header = vec![0u8; AUDIO_OFFSET as usize];
        header[..MAGIC.len()].copy_from_slice(MAGIC);
        header[SEED_OFFSET..SEED_OFFSET + 4].copy_from_slice(&seed.to_le_bytes());
        let mask = build_mask(seed);
        let mut cipher = plain.to_vec();
        for (i, b) in cipher.iter_mut().enumerate() {
            *b ^= mask[i % MASK_SIZE];
        }
        header.extend_from_slice(&cipher);
        header
    }

    #[test]
    fn decrypts_kwm_buffer_and_streaming_file_and_rejects_bad_inputs() {
        let mut plain = b"fLaC\x80\x00\x00\x22".to_vec();
        plain.extend(vec![0x42; 70_000]);
        let enc = make_synthetic_kwm(&plain, 123_456);
        assert_eq!(decrypt_buffer(&enc).unwrap(), plain);

        assert!(decrypt_buffer(b"too short").is_err());
        let mut bad_magic = enc.clone();
        bad_magic[0] = b'X';
        assert!(decrypt_buffer(&bad_magic).is_err());

        let tmp = std::env::temp_dir().join(format!("oc-kwm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let in_path = tmp.join("sample.kwm");
        fs::write(&in_path, &enc).unwrap();
        let res = decode_file(&in_path, &tmp.join("out")).unwrap();
        assert_eq!(res.format, "flac");
        assert_eq!(fs::read(&res.output_path).unwrap(), plain);
        let _ = fs::remove_dir_all(&tmp);
    }
}

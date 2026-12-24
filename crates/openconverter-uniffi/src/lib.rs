//! UniFFI bindings over `openconverter-core` pure-Rust offline decoders:
//! - NetEase Cloud Music `.ncm`
//! - QQ Music `.mflac` / `.mgg*` (`musicex` v1 + embedded QMCv2)
//! - KuGou `.kgg` v5
//!
//! Security boundary: never logs or returns cookies, UINs, GUIDs, or raw keys.
//! Platform concerns (SAF, Root, MMKV, `KGMusicV3.db`, QQ HTTPS auth, FFmpegKit)
//! stay in Kotlin.

use openconverter_core::{kgg, ncm, qmc};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::File;
use std::path::Path;

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, uniffi::Error)]
pub enum CoreError {
    DecodeFailed { detail: String },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DecodeFailed { detail } => f.write_str(detail),
        }
    }
}

impl std::error::Error for CoreError {}

fn map_err(detail: String) -> CoreError {
    CoreError::DecodeFailed { detail }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct NcmOutput {
    pub audio: Vec<u8>,
    pub format: String,
    pub tags: HashMap<String, String>,
    pub cover: Option<Vec<u8>>,
    pub music_id: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct NcmFileOutput {
    pub output_path: String,
    pub format: String,
    pub tags: HashMap<String, String>,
    pub cover_path: Option<String>,
    pub music_id: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SimpleAudioOutput {
    pub audio: Vec<u8>,
    pub format: String,
    pub stripped_trailer: bool,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum QmcInspectResult {
    None,
    Embedded {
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

#[derive(Debug, Clone, uniffi::Record)]
pub struct QmcFileOutput {
    pub output_path: String,
    pub format: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct KggHeaderInfo {
    pub header_length: u32,
    pub crypto_version: u32,
    pub encryption_key_id: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct KggFileOutput {
    pub output_path: String,
    pub format: String,
    pub stripped_trailer: bool,
}

#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[uniffi::export]
pub fn ncm_decrypt_buffer(input: Vec<u8>) -> Result<NcmOutput, CoreError> {
    let r = ncm::decrypt_buffer(&input).map_err(map_err)?;
    Ok(NcmOutput {
        audio: r.audio,
        format: r.format,
        tags: r.tags.into_iter().collect(),
        cover: r.cover,
        music_id: r.music_id,
    })
}

#[uniffi::export]
pub fn ncm_decrypt_file(
    input_path: String,
    output_dir: String,
    extract_cover: bool,
) -> Result<NcmFileOutput, CoreError> {
    let r = ncm::decode_file(Path::new(&input_path), Path::new(&output_dir), extract_cover)
        .map_err(map_err)?;
    Ok(NcmFileOutput {
        output_path: r.output_path.display().to_string(),
        format: r.format,
        tags: r.tags.into_iter().collect(),
        cover_path: r.cover_path.map(|p| p.display().to_string()),
        music_id: r.music_id,
    })
}

/// Inspects a QMCv2 / `musicex` v1 file footer/header without returning any embedded key.
#[uniffi::export]
pub fn qmc_inspect_file(input_path: String) -> Result<QmcInspectResult, CoreError> {
    let path = Path::new(&input_path);
    let len = std::fs::metadata(path).map_err(|e| map_err(e.to_string()))?.len();
    let mut file = File::open(path).map_err(|e| map_err(e.to_string()))?;
    match qmc::detect_key_from_file(&mut file, len).map_err(map_err)? {
        None => Ok(QmcInspectResult::None),
        Some(qmc::DetectedKey::Embedded { audio_offset, audio_len, .. }) => {
            Ok(QmcInspectResult::Embedded { audio_offset, audio_len })
        }
        Some(qmc::DetectedKey::Musicex {
            song_mid,
            file_mid,
            raw_filename,
            audio_offset,
            audio_len,
        }) => Ok(QmcInspectResult::Musicex {
            song_mid,
            file_mid,
            raw_filename,
            audio_offset,
            audio_len,
        }),
    }
}

#[uniffi::export]
pub fn qmc_decrypt_buffer(
    input: Vec<u8>,
    ekey: Option<String>,
) -> Result<SimpleAudioOutput, CoreError> {
    let r = qmc::decrypt_buffer(&input, ekey.as_deref()).map_err(map_err)?;
    Ok(SimpleAudioOutput {
        audio: r.audio,
        format: r.format,
        stripped_trailer: false,
    })
}

#[uniffi::export]
pub fn qmc_decrypt_file(
    input_path: String,
    output_dir: String,
    ekey: Option<String>,
) -> Result<QmcFileOutput, CoreError> {
    let opts = qmc::QmcDecodeOptions {
        ekey: ekey.as_deref(),
        qq_cookie: None,
        qq_uin: None,
        qq_guid: None,
        ekey_cache_path: None,
    };
    let r = qmc::decode_file(Path::new(&input_path), Path::new(&output_dir), &opts)
        .map_err(map_err)?;
    Ok(QmcFileOutput {
        output_path: r.output_path.display().to_string(),
        format: r.format,
    })
}

#[uniffi::export]
pub fn kgg_parse_header(prefix: Vec<u8>) -> Result<KggHeaderInfo, CoreError> {
    let hdr = kgg::parse_header(&prefix).map_err(map_err)?;
    Ok(KggHeaderInfo {
        header_length: hdr.header_length as u32,
        crypto_version: hdr.crypto_version,
        encryption_key_id: hdr.encryption_key_id,
    })
}

#[uniffi::export]
pub fn kgg_decrypt_buffer(
    input: Vec<u8>,
    encoded_ekey: String,
) -> Result<SimpleAudioOutput, CoreError> {
    let r = kgg::decrypt_buffer(&input, &encoded_ekey).map_err(map_err)?;
    Ok(SimpleAudioOutput {
        audio: r.audio,
        format: r.format,
        stripped_trailer: r.stripped_trailer,
    })
}

#[uniffi::export]
pub fn kgg_decrypt_file(
    input_path: String,
    output_dir: String,
    encoded_ekey: String,
) -> Result<KggFileOutput, CoreError> {
    let hdr_bytes = {
        use std::io::Read;
        let mut f = File::open(&input_path).map_err(|e| map_err(e.to_string()))?;
        let mut buf = vec![0u8; kgg::PREFIX_SIZE];
        let mut got = 0usize;
        while got < buf.len() {
            let n = f.read(&mut buf[got..]).map_err(|e| map_err(e.to_string()))?;
            if n == 0 {
                break;
            }
            got += n;
        }
        buf.truncate(got);
        buf
    };
    let hdr = kgg::parse_header(&hdr_bytes).map_err(map_err)?;
    let mut keys = BTreeMap::new();
    keys.insert(hdr.encryption_key_id, encoded_ekey);
    let r = kgg::decode_file(Path::new(&input_path), Path::new(&output_dir), &keys)
        .map_err(map_err)?;
    Ok(KggFileOutput {
        output_path: r.output_path.display().to_string(),
        format: r.format,
        stripped_trailer: r.stripped_trailer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_crate_version_and_rejects_bad_inputs() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
        assert!(ncm_decrypt_buffer(b"BAD".to_vec()).is_err());
        assert!(qmc_decrypt_buffer(Vec::new(), None).is_err());
        assert!(kgg_parse_header(b"short".to_vec()).is_err());
    }

    #[test]
    fn qmc_inspect_distinguishes_musicex_and_does_not_leak_ekey() {
        let mut footer = vec![0u8; 192];
        for (i, u) in "000SongMidTest".encode_utf16().enumerate() {
            footer[12 + i * 2..14 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        for (i, u) in "F0M000TestFile.mflac".encode_utf16().enumerate() {
            footer[72 + i * 2..74 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        footer[176..180].copy_from_slice(&192u32.to_le_bytes());
        footer[180..184].copy_from_slice(&1u32.to_le_bytes());
        footer[184..192].copy_from_slice(b"musicex\0");

        let mut payload = vec![0u8; 256];
        payload.extend_from_slice(&footer);
        let tmp = std::env::temp_dir().join(format!("oc-uniffi-musicex-{}.mflac", std::process::id()));
        std::fs::write(&tmp, &payload).unwrap();
        let res = qmc_inspect_file(tmp.display().to_string()).unwrap();
        let _ = std::fs::remove_file(&tmp);
        match res {
            QmcInspectResult::Musicex { song_mid, file_mid, raw_filename, audio_offset, audio_len } => {
                assert_eq!(song_mid, "000SongMidTest");
                assert_eq!(file_mid, "F0M000TestFile");
                assert_eq!(raw_filename, "F0M000TestFile.mflac");
                assert_eq!(audio_offset, 0);
                // len (256 + 192) - 16 (lookahead trailer slot) - tail_size (192) = 240
                assert_eq!(audio_len, 240);
            }
            other => panic!("expected Musicex, got {other:?}"),
        }
    }

    #[test]
    fn kgg_v7_preserves_issue_6_message() {
        let mut hdr = vec![0u8; kgg::PREFIX_SIZE];
        hdr[..16].copy_from_slice(&kgg::MAGIC);
        hdr[0x10..0x14].copy_from_slice(&(kgg::PREFIX_SIZE as u32).to_le_bytes());
        hdr[0x14..0x18].copy_from_slice(&7u32.to_le_bytes());
        let err = kgg_parse_header(hdr).unwrap_err().to_string();
        assert!(err.contains("Issue #6"));
    }

    #[test]
    fn qmc_and_kgg_buffer_decoders_handle_15_byte_trailer() {
        use openconverter_core::crypto_util::{encode_base64, TENCENT_FLAC_TRAILER};
        use openconverter_core::qmc::{derive_qmc_key, Qmc2Cipher};

        // QMC musicex v1 buffer roundtrip (recovers final CRC byte before trailer).
        let raw_key: Vec<u8> = (0..256).map(|i| ((i * 17 + 9) & 0xff) as u8).collect();
        let ekey_b64 = encode_base64(&raw_key);
        let derived = derive_qmc_key(&ekey_b64).unwrap();
        let cipher = Qmc2Cipher::new(derived).unwrap();
        let mut flac = vec![0xab; 512];
        flac[..4].copy_from_slice(b"fLaC");
        flac[511] = 0x5c;
        let mut stream = flac.clone();
        stream.extend_from_slice(&TENCENT_FLAC_TRAILER);
        cipher.apply(&mut stream, 0);
        let mut footer = vec![0u8; 192];
        for (i, u) in "000SongMidTest".encode_utf16().enumerate() {
            footer[12 + i * 2..14 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        for (i, u) in "F0M000TestFile.mflac".encode_utf16().enumerate() {
            footer[72 + i * 2..74 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        footer[176..180].copy_from_slice(&192u32.to_le_bytes());
        footer[180..184].copy_from_slice(&1u32.to_le_bytes());
        footer[184..192].copy_from_slice(b"musicex\0");
        stream.extend_from_slice(&footer);
        let dec = qmc_decrypt_buffer(stream, Some(ekey_b64)).unwrap();
        assert_eq!(dec.format, "flac");
        assert_eq!(dec.audio, flac);

        // KGG v5 buffer roundtrip (raw v1-unwrapped test not needed; verify trailer strip via v1 format).
        // Build a synthetic KGG v5 header + encrypted FLAC + 15-byte trailer.
        let mut raw_v1 = vec![0x33u8; 256];
        for (i, b) in raw_v1.iter_mut().enumerate() {
            *b = ((i * 19 + 3) & 0xff) as u8;
        }
        // Encrypt raw_v1[8..] with Tencent TEA using interleaved SIMPLE_KEY + raw_v1[..8].
        const SIMPLE_KEY: [u8; 8] = [0x69, 0x56, 0x46, 0x38, 0x2b, 0x20, 0x15, 0x0b];
        let mut tea_key = [0u8; 16];
        for i in 0..8 {
            tea_key[i * 2] = SIMPLE_KEY[i];
            tea_key[i * 2 + 1] = raw_v1[i];
        }
        fn tea_enc(block: &[u8; 8], key: &[u8; 16]) -> [u8; 8] {
            let k0 = u32::from_be_bytes([key[0], key[1], key[2], key[3]]);
            let k1 = u32::from_be_bytes([key[4], key[5], key[6], key[7]]);
            let k2 = u32::from_be_bytes([key[8], key[9], key[10], key[11]]);
            let k3 = u32::from_be_bytes([key[12], key[13], key[14], key[15]]);
            let mut v0 = u32::from_be_bytes([block[0], block[1], block[2], block[3]]);
            let mut v1 = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
            let mut sum = 0u32;
            for _ in 0..16 {
                sum = sum.wrapping_add(0x9e37_79b9);
                v0 = v0.wrapping_add(((v1 << 4).wrapping_add(k0)) ^ (v1.wrapping_add(sum)) ^ ((v1 >> 5).wrapping_add(k1)));
                v1 = v1.wrapping_add(((v0 << 4).wrapping_add(k2)) ^ (v0.wrapping_add(sum)) ^ ((v0 >> 5).wrapping_add(k3)));
            }
            let mut out = [0u8; 8];
            out[..4].copy_from_slice(&v0.to_be_bytes());
            out[4..].copy_from_slice(&v1.to_be_bytes());
            out
        }
        let plain_tail = &raw_v1[8..];
        let pad_len = (8 - ((plain_tail.len() + 10) % 8)) % 8;
        let mut padded = vec![0u8; 1 + pad_len + 2 + plain_tail.len() + 7];
        padded[0] = pad_len as u8;
        padded[1 + pad_len + 2..1 + pad_len + 2 + plain_tail.len()].copy_from_slice(plain_tail);
        let mut enc_tail = vec![0u8; padded.len()];
        let (mut prev_p, mut prev_c) = ([0u8; 8], [0u8; 8]);
        for off in (0..padded.len()).step_by(8) {
            let mut x = [0u8; 8];
            for j in 0..8 { x[j] = padded[off + j] ^ prev_c[j]; }
            let mut e = tea_enc(&x, &tea_key);
            for j in 0..8 { e[j] ^= prev_p[j]; }
            enc_tail[off..off + 8].copy_from_slice(&e);
            prev_p = x;
            prev_c = e;
        }
        let mut v1_blob = raw_v1[..8].to_vec();
        v1_blob.extend_from_slice(&enc_tail);
        let encoded_ekey = encode_base64(&v1_blob);

        let key_id = "0123456789abcdef0123456789abcdef";
        let mut hdr = vec![0u8; kgg::PREFIX_SIZE];
        hdr[..16].copy_from_slice(&kgg::MAGIC);
        hdr[0x10..0x14].copy_from_slice(&(kgg::PREFIX_SIZE as u32).to_le_bytes());
        hdr[0x14..0x18].copy_from_slice(&5u32.to_le_bytes());
        hdr[0x44..0x48].copy_from_slice(&(key_id.len() as u32).to_le_bytes());
        hdr[0x48..0x48 + key_id.len()].copy_from_slice(key_id.as_bytes());
        let mut kgg_flac = vec![0x77u8; 512];
        kgg_flac[..4].copy_from_slice(b"fLaC");
        let mut kgg_enc = kgg_flac.clone();
        kgg_enc.extend_from_slice(&TENCENT_FLAC_TRAILER);
        Qmc2Cipher::new(raw_v1).unwrap().apply(&mut kgg_enc, 0);
        hdr.extend_from_slice(&kgg_enc);

        let kgg_out = kgg_decrypt_buffer(hdr, encoded_ekey).unwrap();
        assert_eq!(kgg_out.format, "flac");
        assert!(kgg_out.stripped_trailer);
        assert_eq!(kgg_out.audio, kgg_flac);
    }
}

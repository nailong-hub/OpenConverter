//! Shared crypto primitives used by NCM, QMC/musicex, and KGG v5 decoders.

use aes::cipher::{BlockDecrypt, BlockDecryptMut, KeyInit, KeyIvInit};
use aes::{Aes128, Aes128Dec};
use base64::engine::general_purpose::STANDARD as B64_STD;
use base64::Engine;
use md5::{Digest, Md5};

pub type Result<T> = std::result::Result<T, String>;

/// Constant 15-byte marker observed right after the final FLAC CRC-16 byte
/// across real QQ Music `musicex` v1 `.mflac` and KuGou KGG v5 `.kgg` files.
pub const TENCENT_FLAC_TRAILER: [u8; 15] = [
    0xf0, 0x00, 0xff, 0x0f, 0x44, 0x44, 0x40, 0x48,
    0x46, 0x3c, 0x36, 0x0e, 0x55, 0xff, 0xf0,
];

#[cfg(feature = "net")]
pub fn http_agent() -> ureq::Agent {
    let connector = std::sync::Arc::new(
        native_tls::TlsConnector::new().expect("failed to initialize native TLS connector"),
    );
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .tls_connector(connector)
        .build()
}

pub fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let mut hasher = Md5::new();
    hasher.update(data);
    hasher.finalize().into()
}

pub fn aes128_ecb_decrypt_raw(input: &[u8], key: &[u8; 16]) -> Result<Vec<u8>> {
    if input.is_empty() || input.len() % 16 != 0 {
        return Err(format!("AES-128-ECB input length {} is not block-aligned", input.len()));
    }
    let cipher = Aes128::new(key.into());
    let mut out = input.to_vec();
    for chunk in out.chunks_exact_mut(16) {
        cipher.decrypt_block(chunk.into());
    }
    Ok(out)
}

pub fn aes128_cbc_decrypt_raw(input: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Result<Vec<u8>> {
    if input.len() % 16 != 0 {
        return Err(format!("AES-128-CBC input length {} is not block-aligned", input.len()));
    }
    let mut dec = cbc::Decryptor::<Aes128Dec>::new(key.into(), iv.into());
    let mut out = input.to_vec();
    for chunk in out.chunks_exact_mut(16) {
        dec.decrypt_block_mut(chunk.into());
    }
    Ok(out)
}

pub fn pkcs7_unpad(buf: &[u8]) -> Result<&[u8]> {
    if buf.is_empty() {
        return Err("Invalid PKCS7 padding: empty buffer".to_string());
    }
    let pad = *buf.last().unwrap() as usize;
    if pad == 0 || pad > 16 || pad > buf.len() {
        return Err(format!("Invalid PKCS7 padding byte: {pad}"));
    }
    Ok(&buf[..buf.len() - pad])
}

pub fn decode_base64_clean(s: &str) -> Result<Vec<u8>> {
    let cleaned: String = s.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    B64_STD
        .decode(cleaned.as_bytes())
        .map_err(|e| format!("Invalid base64: {e}"))
}

pub fn encode_base64(bytes: &[u8]) -> String {
    B64_STD.encode(bytes)
}

const TEA_DELTA: u32 = 0x9e37_79b9;
const TEA_CYCLES: u32 = 16;

pub fn tea_decrypt_block(block: &[u8], key: &[u8; 16]) -> [u8; 8] {
    let k0 = u32::from_be_bytes([key[0], key[1], key[2], key[3]]);
    let k1 = u32::from_be_bytes([key[4], key[5], key[6], key[7]]);
    let k2 = u32::from_be_bytes([key[8], key[9], key[10], key[11]]);
    let k3 = u32::from_be_bytes([key[12], key[13], key[14], key[15]]);
    let mut v0 = u32::from_be_bytes([block[0], block[1], block[2], block[3]]);
    let mut v1 = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
    let mut sum = TEA_DELTA.wrapping_mul(TEA_CYCLES);
    for _ in 0..TEA_CYCLES {
        let t1 = ((v0 << 4).wrapping_add(k2)) ^ (v0.wrapping_add(sum)) ^ ((v0 >> 5).wrapping_add(k3));
        v1 = v1.wrapping_sub(t1);
        let t0 = ((v1 << 4).wrapping_add(k0)) ^ (v1.wrapping_add(sum)) ^ ((v1 >> 5).wrapping_add(k1));
        v0 = v0.wrapping_sub(t0);
        sum = sum.wrapping_sub(TEA_DELTA);
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&v0.to_be_bytes());
    out[4..].copy_from_slice(&v1.to_be_bytes());
    out
}

/// Tencent CBC-like chained 32-round TEA (16 cycles) decrypt with 7-byte zero check.
pub fn decrypt_tencent_tea(input: &[u8], key: &[u8; 16]) -> Result<Vec<u8>> {
    if input.len() < 16 {
        return Err("Tencent TEA ciphertext is too short".to_string());
    }
    if input.len() % 8 != 0 {
        return Err("Tencent TEA ciphertext is not block aligned".to_string());
    }
    let mut tmp = tea_decrypt_block(&input[..8], key);
    let pad_len = (tmp[0] & 0x07) as usize;
    let salt_len = 2usize;
    let zero_len = 7usize;
    if input.len() < 1 + pad_len + salt_len + zero_len {
        return Err("Invalid Tencent TEA padding length".to_string());
    }
    let out_len = input.len() - 1 - pad_len - salt_len - zero_len;
    let mut out = Vec::with_capacity(out_len);

    let mut iv_prev = [0u8; 8];
    let mut iv_cur = [0u8; 8];
    iv_cur.copy_from_slice(&input[..8]);
    let mut in_pos = 8usize;
    let mut tmp_idx = 1 + pad_len;

    let crypt_block = |tmp: &mut [u8; 8], iv_prev: &mut [u8; 8], iv_cur: &mut [u8; 8], in_pos: &mut usize, tmp_idx: &mut usize| -> Result<()> {
        if *in_pos + 8 > input.len() {
            return Err("Tencent TEA ciphertext truncated".to_string());
        }
        *iv_prev = *iv_cur;
        iv_cur.copy_from_slice(&input[*in_pos..*in_pos + 8]);
        for j in 0..8 {
            tmp[j] ^= iv_cur[j];
        }
        *tmp = tea_decrypt_block(tmp, key);
        *in_pos += 8;
        *tmp_idx = 0;
        Ok(())
    };

    for _ in 0..salt_len {
        if tmp_idx >= 8 {
            crypt_block(&mut tmp, &mut iv_prev, &mut iv_cur, &mut in_pos, &mut tmp_idx)?;
        }
        tmp_idx += 1;
    }

    for _ in 0..out_len {
        if tmp_idx >= 8 {
            crypt_block(&mut tmp, &mut iv_prev, &mut iv_cur, &mut in_pos, &mut tmp_idx)?;
        }
        out.push(tmp[tmp_idx] ^ iv_prev[tmp_idx]);
        tmp_idx += 1;
    }

    for _ in 0..zero_len {
        if tmp_idx >= 8 {
            crypt_block(&mut tmp, &mut iv_prev, &mut iv_cur, &mut in_pos, &mut tmp_idx)?;
        }
        if tmp[tmp_idx] != iv_prev[tmp_idx] {
            return Err("Tencent TEA zero check failed".to_string());
        }
        tmp_idx += 1;
    }

    Ok(out)
}

#[cfg(test)]
pub fn tea_encrypt_block(block: &[u8], key: &[u8; 16]) -> [u8; 8] {
    let k0 = u32::from_be_bytes([key[0], key[1], key[2], key[3]]);
    let k1 = u32::from_be_bytes([key[4], key[5], key[6], key[7]]);
    let k2 = u32::from_be_bytes([key[8], key[9], key[10], key[11]]);
    let k3 = u32::from_be_bytes([key[12], key[13], key[14], key[15]]);
    let mut v0 = u32::from_be_bytes([block[0], block[1], block[2], block[3]]);
    let mut v1 = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
    let mut sum = 0u32;
    for _ in 0..TEA_CYCLES {
        sum = sum.wrapping_add(TEA_DELTA);
        let t0 = ((v1 << 4).wrapping_add(k0)) ^ (v1.wrapping_add(sum)) ^ ((v1 >> 5).wrapping_add(k1));
        v0 = v0.wrapping_add(t0);
        let t1 = ((v0 << 4).wrapping_add(k2)) ^ (v0.wrapping_add(sum)) ^ ((v0 >> 5).wrapping_add(k3));
        v1 = v1.wrapping_add(t1);
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&v0.to_be_bytes());
    out[4..].copy_from_slice(&v1.to_be_bytes());
    out
}

#[cfg(test)]
pub fn encrypt_tencent_tea(plain: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let pad_len = (8 - ((plain.len() + 10) % 8)) % 8;
    let mut padded = vec![0u8; 1 + pad_len + 2 + plain.len() + 7];
    padded[0] = pad_len as u8;
    padded[1 + pad_len + 2..1 + pad_len + 2 + plain.len()].copy_from_slice(plain);
    let mut out = vec![0u8; padded.len()];
    let mut prev_plain = [0u8; 8];
    let mut prev_cipher = [0u8; 8];
    let mut off = 0usize;
    while off < padded.len() {
        let mut xored = [0u8; 8];
        for i in 0..8 {
            xored[i] = padded[off + i] ^ prev_cipher[i];
        }
        let mut enc = tea_encrypt_block(&xored, key);
        for i in 0..8 {
            enc[i] ^= prev_plain[i];
        }
        out[off..off + 8].copy_from_slice(&enc);
        prev_plain = xored;
        prev_cipher = enc;
        off += 8;
    }
    out
}

pub fn sniff_audio_format(probe: &[u8]) -> Option<&'static str> {
    if probe.len() < 4 {
        return None;
    }
    if &probe[..3] == b"ID3" {
        return Some("mp3");
    }
    if &probe[..4] == b"fLaC" {
        return Some("flac");
    }
    if &probe[..4] == b"OggS" {
        return Some("ogg");
    }
    if &probe[..4] == b"RIFF" {
        return Some("wav");
    }
    if probe[0] == 0xff && (probe[1] & 0xe0) == 0xe0 {
        return Some("mp3");
    }
    if probe.len() >= 8 && &probe[4..8] == b"ftyp" {
        return Some("m4a");
    }
    None
}

pub fn sniff_image_ext(data: &[u8]) -> Option<&'static str> {
    if data.len() < 4 {
        return None;
    }
    if data[0] == 0xff && data[1] == 0xd8 && data[2] == 0xff {
        return Some("jpg");
    }
    if data[0] == 0x89 && data[1] == 0x50 && data[2] == 0x4e && data[3] == 0x47 {
        return Some("png");
    }
    None
}

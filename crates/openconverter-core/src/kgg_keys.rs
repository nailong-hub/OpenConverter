//! KuGou `KGMusicV3.db` decryptor & auto-discovery.
//!
//! 1:1 port of `src/decoders/kgg/db-cipher.js` and `src/main/kgg-keys.js`.
//! Decrypted DB bytes are written only to a short-lived temp file and deleted immediately.

use crate::crypto_util::{aes128_cbc_decrypt_raw, md5_bytes, Result};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PAGE_SIZE: usize = 1024;
const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
const MASTER_KEY: [u8; 16] = [
    0x1d, 0x61, 0x31, 0x45, 0xb2, 0x47, 0xbf, 0x7f,
    0x3d, 0x18, 0x96, 0x72, 0x14, 0x4f, 0xe4, 0xbf,
];
const PAGE_KEY_SALT: u32 = 0x546c_4173;
const PRNG_MUL: u64 = 0x9ef4;
const PRNG_DEC: u64 = 0xce26;
const PRNG_MOD: u64 = 0x7fff_ff07;
const MASK32: u64 = 0xffff_ffff;

pub fn page_key(master_key: &[u8; 16], page_number: u32) -> [u8; 16] {
    let mut mat = [0u8; 24];
    mat[..16].copy_from_slice(master_key);
    mat[16..20].copy_from_slice(&page_number.to_le_bytes());
    mat[20..24].copy_from_slice(&PAGE_KEY_SALT.to_le_bytes());
    md5_bytes(&mat)
}

pub fn page_iv(page_number: u32) -> [u8; 16] {
    let mut seed = page_number as u64 + 1;
    let mut mat = [0u8; 16];
    for i in 0..4 {
        let value = seed
            .wrapping_mul(PRNG_MUL)
            .wrapping_sub((seed / PRNG_DEC).wrapping_mul(PRNG_MOD))
            & MASK32;
        let next = if (value & 0x8000_0000) == 0 {
            value
        } else {
            value.wrapping_add(PRNG_MOD) & MASK32
        };
        seed = next;
        mat[i * 4..i * 4 + 4].copy_from_slice(&(next as u32).to_le_bytes());
    }
    md5_bytes(&mat)
}

pub fn is_plaintext_header(page: &[u8]) -> bool {
    page.len() >= SQLITE_HEADER.len() && &page[..SQLITE_HEADER.len()] == SQLITE_HEADER
}

pub fn is_encrypted_header(page: &[u8]) -> bool {
    if page.len() < 24 {
        return false;
    }
    let magic = u32::from_le_bytes([page[20], page[21], page[22], page[23]]);
    if magic != 0x2020_4000 {
        return false;
    }
    let page_size = ((page[16] as u32) << 8) | ((page[17] as u32) << 16);
    if !(0x200..=0x10000).contains(&page_size) {
        return false;
    }
    (page_size & (page_size - 1)) == 0
}

pub fn decrypt_database_buffer(buffer: &[u8]) -> Result<Vec<u8>> {
    if buffer.len() < PAGE_SIZE {
        return Err("Database buffer is too small".to_string());
    }
    let mut dec = buffer.to_vec();
    if is_plaintext_header(&dec) {
        return Ok(dec);
    }
    if !is_encrypted_header(&dec) {
        return Err("Invalid encrypted KGG database header".to_string());
    }
    let expected: [u8; 8] = dec[16..24].try_into().unwrap();
    let swapped: [u8; 8] = dec[8..16].try_into().unwrap();
    dec[16..24].copy_from_slice(&swapped);

    let k1 = page_key(&MASTER_KEY, 1);
    let iv1 = page_iv(1);
    let p1 = aes128_cbc_decrypt_raw(&dec[16..PAGE_SIZE], &k1, &iv1)?;
    dec[16..PAGE_SIZE].copy_from_slice(&p1);
    if dec[16..24] != expected {
        return Err("KGG database page 1 integrity check failed".to_string());
    }
    dec[..16].copy_from_slice(SQLITE_HEADER);

    let mut page_num = 2u32;
    let mut off = PAGE_SIZE;
    while off + PAGE_SIZE <= dec.len() {
        let kp = page_key(&MASTER_KEY, page_num);
        let ivp = page_iv(page_num);
        let plain = aes128_cbc_decrypt_raw(&dec[off..off + PAGE_SIZE], &kp, &ivp)?;
        dec[off..off + PAGE_SIZE].copy_from_slice(&plain);
        off += PAGE_SIZE;
        page_num += 1;
    }
    Ok(dec)
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn import_from_db_bytes(db_bytes: &[u8]) -> Result<BTreeMap<String, String>> {
    let decrypted = decrypt_database_buffer(db_bytes)?;
    let tmp_path = std::env::temp_dir().join(format!(
        ".oc-kgg-db-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::write(&tmp_path, &decrypted).map_err(|e| e.to_string())?;
    let _guard = TempFileGuard(tmp_path.clone());

    let conn = Connection::open_with_flags(&tmp_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Failed to open decrypted KGG database: {e}"))?;
    let mut stmt = conn
        .prepare(
            "SELECT EncryptionKeyId, EncryptionKey FROM ShareFileItems \
             WHERE EncryptionKeyId IS NOT NULL AND EncryptionKeyId != '' \
               AND EncryptionKey IS NOT NULL AND EncryptionKey != ''",
        )
        .map_err(|e| format!("Failed to query KGG keys from database: {e}"))?;

    let mut map = BTreeMap::new();
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| format!("Failed to read KGG key rows: {e}"))?;
    for row in rows {
        let (id, val) = row.map_err(|e| format!("Failed to decode KGG key row: {e}"))?;
        map.insert(id, val);
    }
    Ok(map)
}

pub fn candidate_db_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(windows)]
    {
        let all_users = std::env::var("ALLUSERSPROFILE").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        paths.push(Path::new(&all_users).join("KuGou").join("KGMusic").join("KGMusicV3.db"));
        paths.push(Path::new(&all_users).join("KuGou").join("KGMusicV3.db"));
        paths.push(PathBuf::from(r"C:\Users\Public\KuGou\KGMusic\KGMusicV3.db"));
        if let Ok(appdata) = std::env::var("APPDATA") {
            paths.push(Path::new(&appdata).join("KuGou").join("KGMusicV3.db"));
            paths.push(Path::new(&appdata).join("KuGou8").join("KGMusicV3.db"));
        }
        for code in b'A'..=b'Z' {
            let d = format!("{}:\\", code as char);
            let dp = Path::new(&d);
            if dp.exists() {
                paths.push(dp.join("KuGou").join("KGMusicV3.db"));
                paths.push(dp.join("KuGou").join("KGMusic").join("KGMusicV3.db"));
                paths.push(dp.join("Program Files").join("KuGou").join("KGMusic").join("KGMusicV3.db"));
                paths.push(dp.join("Program Files (x86)").join("KuGou").join("KGMusic").join("KGMusicV3.db"));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let hp = Path::new(&home);
            paths.push(hp.join("Library/Application Support/KuGou/KGMusicV3.db"));
            paths.push(hp.join("Library/Containers/com.kugou.mac/Data/Documents/KuGou/KGMusicV3.db"));
        }
    }
    paths
}

#[derive(Debug, Clone)]
pub struct AutoScanReport {
    pub keys: BTreeMap<String, String>,
    pub matched_db_paths: Vec<PathBuf>,
}

/// Scans default KuGou DB locations and returns merged keys strictly in memory.
pub fn auto_scan_keys() -> AutoScanReport {
    let mut keys = BTreeMap::new();
    let mut matched = Vec::new();
    for db_path in candidate_db_paths() {
        if !db_path.exists() {
            continue;
        }
        if let Ok(bytes) = fs::read(&db_path) {
            if let Ok(found) = import_from_db_bytes(&bytes) {
                if !found.is_empty() {
                    matched.push(db_path);
                    for (k, v) in found {
                        keys.insert(k, v);
                    }
                }
            }
        }
    }
    AutoScanReport {
        keys,
        matched_db_paths: matched,
    }
}

pub fn load_keys_file(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((id, key)) = trimmed.split_once('$') {
            if !id.is_empty() && !key.is_empty() && !key.contains('$') {
                map.insert(id.to_string(), key.to_string());
            }
        }
    }
    map
}

pub fn parse_key_map(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((id, key)) = trimmed.split_once('$') {
            if !id.is_empty() && !key.is_empty() && !key.contains('$') {
                map.insert(id.to_string(), key.to_string());
            }
        }
    }
    map
}

pub fn save_keys_file(path: &Path, map: &BTreeMap<String, String>) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut text = String::new();
    for (id, key) in map {
        text.push_str(id);
        text.push('$');
        text.push_str(key);
        text.push('\n');
    }
    let tmp = path.with_extension(format!("keys.{}.tmp", std::process::id()));
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn auto_scan_and_merge_file(keys_path: &Path) -> Result<(usize, usize)> {
    let mut current = load_keys_file(keys_path);
    let initial = current.len();
    let report = auto_scan_keys();
    for (k, v) in report.keys {
        current.insert(k, v);
    }
    let total = current.len();
    if total > initial {
        save_keys_file(keys_path, &current)?;
    }
    Ok((total - initial, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_from_plaintext_sqlite_db() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE ShareFileItems (EncryptionKeyId TEXT, EncryptionKey TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ShareFileItems VALUES ('id1', 'key1'), ('id2', 'key2'), ('', 'bad'), ('id3', '')",
            [],
        )
        .unwrap();
        let tmp = std::env::temp_dir().join(format!("oc-kgg-dbtest-{}.db", std::process::id()));
        let _ = fs::remove_file(&tmp);
        conn.execute("VACUUM INTO ?", [tmp.to_string_lossy().into_owned()]).unwrap();
        let bytes = fs::read(&tmp).unwrap();
        let _ = fs::remove_file(&tmp);

        let keys = import_from_db_bytes(&bytes).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys.get("id1").map(String::as_str), Some("key1"));
        assert_eq!(keys.get("id2").map(String::as_str), Some("key2"));
    }

    #[test]
    fn page_key_and_iv_are_deterministic_and_distinct() {
        assert_eq!(page_key(&MASTER_KEY, 1), page_key(&MASTER_KEY, 1));
        assert_ne!(page_key(&MASTER_KEY, 1), page_key(&MASTER_KEY, 2));
        assert_eq!(page_iv(1), page_iv(1));
        assert_ne!(page_iv(1), page_iv(2));
    }
}

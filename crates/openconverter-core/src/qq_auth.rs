//! Local QQ Music login session auto-detection (Windows process memory).
//!
//! Security boundary:
//! - Sessions stay strictly in memory (never written to logs, errors, stdout, or plaintext config).
//! - `Debug` impl redacts all credentials and prints only source and masked UIN tail.

use regex::Regex;
use std::fmt;

#[derive(Clone)]
pub struct QqSession {
    pub cookie: String,
    pub uin: String,
    pub guid: String,
    pub source: &'static str,
}

impl QqSession {
    pub fn masked_uin(&self) -> String {
        if self.uin.len() > 4 {
            format!("****{}", &self.uin[self.uin.len() - 4..])
        } else {
            "****".to_string()
        }
    }
}

impl fmt::Debug for QqSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QqSession")
            .field("source", &self.source)
            .field("uin", &self.masked_uin())
            .field("cookie", &"[REDACTED]")
            .finish()
    }
}

pub fn extract_uin_from_cookie(cookie: &str) -> Option<String> {
    let patterns = [
        r"(?i)qqmusic_uin=o?(\d+)",
        r"(?i)qm_hideuin=o?(\d+)",
        r"(?i)p_uin=o?(\d+)",
        r"(?i)(?:^|[;&\s])uin=o?(\d+)",
        r"(?i)(?:^|[;&\s])uid=o?(\d+)",
        r"(?i)ptui_loginuin=o?(\d+)",
    ];
    for p in patterns {
        let re = Regex::new(p).ok()?;
        if let Some(cap) = re.captures(cookie) {
            let norm = cap[1].trim_start_matches('0').to_string();
            if norm.len() >= 5 && norm.len() <= 22 {
                return Some(norm);
            }
        }
    }
    None
}

pub fn extract_guid_from_cookie(cookie: &str) -> Option<String> {
    let re = Regex::new(r"(?i)qqmusic_guid=([^;&\s]+)").ok()?;
    let cap = re.captures(cookie)?;
    let g = cap[1].trim().to_string();
    if is_safe_guid(&g) { Some(g) } else { None }
}

#[cfg(any(windows, test))]
fn is_safe_key(s: &str) -> bool {
    (16..=512).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'/' | b'='))
}

fn is_safe_guid(s: &str) -> bool {
    (4..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

#[cfg(any(windows, test))]
fn take_printable_ascii(s: &str) -> String {
    s.chars()
        .take_while(|c| (' '..='~').contains(c))
        .collect()
}

#[cfg(any(windows, test))]
fn extract_value<'a>(line: &'a str, key: &str) -> String {
    let Some(pos) = line.find(key) else {
        return String::new();
    };
    let rest = &line[pos + key.len()..];
    let end = rest
        .find(';')
        .or_else(|| rest.find('&'))
        .unwrap_or(rest.len());
    take_printable_ascii(&rest[..end])
        .trim()
        .trim_matches('"')
        .to_string()
}

#[cfg(any(windows, test))]
fn normalize_uin(raw: &str) -> Option<String> {
    let t = raw.strip_prefix('o').unwrap_or(raw).trim_start_matches('0');
    if (5..=22).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) {
        Some(t.to_string())
    } else {
        None
    }
}

#[cfg(any(windows, test))]
fn pick_uin(line: &str) -> Option<String> {
    for k in [
        "qqmusic_uin=",
        "qm_hideuin=",
        "p_uin=",
        "ptui_loginuin=",
        "uin=",
        "uid=",
    ] {
        let v = extract_value(line, k);
        if let Some(norm) = normalize_uin(&v) {
            return Some(norm);
        }
    }
    None
}

#[cfg(any(windows, test))]
#[derive(Clone)]
struct RawCand {
    key: String,
    uin: String,
    guid: String,
    has_paired_uin: bool,
}

#[cfg(any(windows, test))]
fn collect_line_candidates(
    line: &str,
    by_key: &mut std::collections::HashMap<String, RawCand>,
    uins: &mut std::collections::BTreeSet<String>,
    guids: &mut std::collections::BTreeSet<String>,
) {
    let line_uin = pick_uin(line).unwrap_or_default();
    if !line_uin.is_empty() {
        uins.insert(line_uin.clone());
    }
    let line_guid = extract_value(line, "qqmusic_guid=");
    let valid_guid = if is_safe_guid(&line_guid) {
        guids.insert(line_guid.clone());
        line_guid
    } else {
        String::new()
    };
    for kk in ["qqmusic_key=", "qm_keyst="] {
        let kv = extract_value(line, kk);
        if is_safe_key(&kv) {
            let entry = by_key.entry(kv.clone()).or_insert_with(|| RawCand {
                key: kv,
                uin: String::new(),
                guid: String::new(),
                has_paired_uin: false,
            });
            if !line_uin.is_empty() {
                entry.uin = line_uin.clone();
                entry.has_paired_uin = true;
            }
            if !valid_guid.is_empty() {
                entry.guid = valid_guid.clone();
            }
        }
    }
}

#[cfg(any(windows, test))]
fn build_sorted_sessions(
    by_key: std::collections::HashMap<String, RawCand>,
    uins: std::collections::BTreeSet<String>,
    guids: std::collections::BTreeSet<String>,
) -> Vec<QqSession> {
    let default_uin = uins.iter().next().cloned().unwrap_or_default();
    let default_guid = guids.iter().next().cloned().unwrap_or_else(|| "10000".to_string());

    let mut cands: Vec<RawCand> = by_key.into_values().collect();
    cands.sort_by(|a, b| {
        b.has_paired_uin
            .cmp(&a.has_paired_uin)
            .then_with(|| b.key.len().cmp(&a.key.len()))
            .then_with(|| a.key.cmp(&b.key))
    });

    let mut sessions = Vec::new();
    for c in cands.into_iter().take(12) {
        let uin = if !c.uin.is_empty() {
            c.uin
        } else {
            default_uin.clone()
        };
        if uin.is_empty() {
            continue;
        }
        let guid = if !c.guid.is_empty() {
            c.guid
        } else {
            default_guid.clone()
        };
        let cookie = format!(
            "qqmusic_uin={uin}; qqmusic_key={}; qm_keyst={}; qqmusic_guid={guid}",
            c.key, c.key
        );
        sessions.push(QqSession {
            cookie,
            uin,
            guid,
            source: "qqmusic_process_memory",
        });
    }
    sessions
}

#[cfg(windows)]
pub fn extract_session_candidates() -> Result<Vec<QqSession>, String> {
    use std::collections::{BTreeSet, HashMap};
    use std::ffi::OsString;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Memory::{VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

    let targets: &[&[u8]] = &[b"qqmusic_key=", b"qm_keyst=", b"qqmusic_guid="];
    let target_procs = ["qqmusic.exe", "qmbrowser.exe"];

    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("Failed to snapshot running processes".to_string());
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if target_procs.contains(&name.as_str()) {
                    pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }

    if pids.is_empty() {
        return Err("QQ Music is not running. Please open QQ Music and log in first.".to_string());
    }

    let mut by_key: HashMap<String, RawCand> = HashMap::new();
    let mut uins: BTreeSet<String> = BTreeSet::new();
    let mut guids: BTreeSet<String> = BTreeSet::new();

    for pid in pids {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if h.is_null() {
                continue;
            }
            let mut addr: usize = 0;
            let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            while VirtualQueryEx(
                h,
                addr as *const core::ffi::c_void,
                &mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            ) != 0
            {
                let sz = mbi.RegionSize;
                let prot = mbi.Protect & 0xff;
                let readable = matches!(prot, 0x02 | 0x04 | 0x06 | 0x08 | 0x20 | 0x40 | 0x60 | 0x80);
                if mbi.State == MEM_COMMIT && readable && sz > 0 && sz < 50 * 1024 * 1024 {
                    let mut buf = vec![0u8; sz];
                    let mut read_bytes: usize = 0;
                    if ReadProcessMemory(
                        h,
                        mbi.BaseAddress,
                        buf.as_mut_ptr() as *mut core::ffi::c_void,
                        sz,
                        &mut read_bytes,
                    ) != 0
                        && read_bytes > 0
                    {
                        let slice = &buf[..read_bytes];
                        for mk in targets {
                            let mut search_from = 0usize;
                            while let Some(rel) = find_bytes(&slice[search_from..], mk) {
                                let idx = search_from + rel;
                                let start = idx.saturating_sub(2000);
                                let end = (idx + 2000).min(read_bytes);
                                let text = String::from_utf8_lossy(&slice[start..end]);
                                for line in text.split(|c| matches!(c, '\r' | '\n' | '\0')) {
                                    if line.contains("qqmusic_key=")
                                        || line.contains("qm_keyst=")
                                        || line.contains("qqmusic_guid=")
                                    {
                                        collect_line_candidates(line, &mut by_key, &mut uins, &mut guids);
                                    }
                                }
                                search_from = idx + mk.len();
                            }
                        }
                    }
                }
                let next_addr = (mbi.BaseAddress as usize).saturating_add(sz);
                if next_addr <= addr {
                    break;
                }
                addr = next_addr;
            }
            CloseHandle(h);
        }
    }

    let sessions = build_sorted_sessions(by_key, uins, guids);
    if sessions.is_empty() {
        return Err("QQ Music is running, but no valid login session was detected. Please log in to QQ Music first.".to_string());
    }
    Ok(sessions)
}

#[cfg(windows)]
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(not(windows))]
pub fn extract_session_candidates() -> Result<Vec<QqSession>, String> {
    Err("QQ Music process-memory session auto-detection is only supported on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    #[test]
    fn extracts_uin_and_guid_and_redacts_debug() {
        let cookie = "p_uin=o00123456789; qqmusic_guid=abc-123_XYZ; qqmusic_key=SECRETKEYVAL123456";
        assert_eq!(extract_uin_from_cookie(cookie).as_deref(), Some("123456789"));
        assert_eq!(extract_guid_from_cookie(cookie).as_deref(), Some("abc-123_XYZ"));
        let sess = QqSession {
            cookie: cookie.to_string(),
            uin: "123456789".to_string(),
            guid: "abc-123_XYZ".to_string(),
            source: "qqmusic_process_memory",
        };
        let dbg = format!("{sess:?}");
        assert!(!dbg.contains("SECRETKEYVAL"));
        assert!(!dbg.contains("123456789"));
        assert!(dbg.contains("****6789"));
    }

    #[test]
    fn ranks_paired_uin_and_longest_key_first() {
        let mut by_key = HashMap::new();
        let mut uins = BTreeSet::new();
        let mut guids = BTreeSet::new();
        let short_k = "a".repeat(24);
        let long_k = "b".repeat(80);
        collect_line_candidates(&format!("qqmusic_key={short_k}; qqmusic_uin=99999999"), &mut by_key, &mut uins, &mut guids);
        collect_line_candidates(&format!("qqmusic_key={long_k}\x0e; p_uin=o88888888; qqmusic_guid=guid1234"), &mut by_key, &mut uins, &mut guids);
        let sessions = build_sorted_sessions(by_key, uins, guids);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].uin, "88888888");
        assert!(sessions[0].cookie.contains(&long_k));
        assert!(!sessions[0].cookie.contains('\x0e'));
    }
}

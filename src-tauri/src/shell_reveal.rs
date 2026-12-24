use serde_json::{json, Value};
use std::path::Path;

#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::marker::PhantomData;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::ptr::{self, NonNull};
#[cfg(not(windows))]
use std::process::Command;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
#[cfg(windows)]
use windows_sys::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::Common::ITEMIDLIST;
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{
    ILClone, ILFindLastID, ILFree, ILRemoveLastID, SHOpenFolderAndSelectItems, SHParseDisplayName,
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RevealOutcome {
    ok: bool,
    fallback: bool,
}

#[cfg(windows)]
impl RevealOutcome {
    fn to_value(self) -> Value {
        if self.ok && self.fallback {
            json!({ "ok": true, "fallback": true })
        } else {
            json!({ "ok": self.ok })
        }
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum RevealPlan {
    SelectFile {
        file: PathBuf,
        fallback_dir: Option<PathBuf>,
    },
    OpenDirectory {
        dir: PathBuf,
        fallback: bool,
    },
    Missing,
}

#[cfg(windows)]
trait ShellOps {
    fn select_file(&self, file: &Path) -> Result<(), String>;
    fn open_directory(&self, dir: &Path) -> Result<(), String>;
}

#[cfg(windows)]
fn is_reserved_dos_name(component: &str) -> bool {
    let base = component.split('.').next().unwrap_or("");
    let upper = base.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[cfg(windows)]
fn is_safe_legacy_components(tail: &str) -> bool {
    for part in tail.split('\\') {
        if part.is_empty() {
            continue;
        }
        if part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || is_reserved_dos_name(part)
        {
            return false;
        }
    }
    true
}

#[cfg(windows)]
fn strip_verbatim_if_safe(path: PathBuf) -> PathBuf {
    const MAX_LEGACY_UTF16: usize = 260;
    let Some(text) = path.to_str() else {
        return path;
    };
    let (candidate, tail) = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        let normalized = rest.replace('/', "\\");
        let Some(first_sep) = normalized.find('\\') else {
            return path;
        };
        let after_server = &normalized[first_sep + 1..];
        let share_tail = after_server.find('\\').map(|i| &after_server[i + 1..]).unwrap_or("");
        (format!(r"\\{normalized}"), share_tail.to_string())
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
            (rest.to_string(), rest[3..].to_string())
        } else {
            return path;
        }
    } else {
        return path;
    };

    if candidate.contains('\0')
        || candidate.encode_utf16().count() >= MAX_LEGACY_UTF16
        || !is_safe_legacy_components(&tail)
    {
        return path;
    }
    PathBuf::from(candidate)
}

#[cfg(windows)]
fn trim_redundant_trailing_sep(path: PathBuf) -> PathBuf {
    let Some(mut text) = path.to_str().map(str::to_string) else {
        return path;
    };
    while text.ends_with('\\') {
        let trimmed = &text[..text.len() - 1];
        if Path::new(trimmed).parent().is_some() {
            text.pop();
        } else {
            break;
        }
    }
    PathBuf::from(text)
}

#[cfg(windows)]
fn normalize_windows_path(raw: &Path) -> Option<PathBuf> {
    if raw.as_os_str().is_empty() || raw.as_os_str().encode_wide().any(|u| u == 0) {
        return None;
    }
    let abs = std::path::absolute(raw).ok()?;
    let simplified = strip_verbatim_if_safe(abs);
    let cleaned = trim_redundant_trailing_sep(simplified);
    if cleaned.as_os_str().is_empty() || cleaned.as_os_str().encode_wide().any(|u| u == 0) {
        return None;
    }
    Some(cleaned)
}

#[cfg(windows)]
fn plan_show_in_folder(raw: &str) -> RevealPlan {
    if raw.is_empty() || raw.contains('\0') {
        return RevealPlan::Missing;
    }
    let raw_path = Path::new(raw);
    match fs::metadata(raw_path) {
        Ok(meta) if meta.is_dir() => match normalize_windows_path(raw_path) {
            Some(dir) => RevealPlan::OpenDirectory { dir, fallback: false },
            None => RevealPlan::Missing,
        },
        Ok(_) => {
            let Some(file) = normalize_windows_path(raw_path) else {
                return RevealPlan::Missing;
            };
            let fallback_dir = file
                .parent()
                .filter(|p| !p.as_os_str().is_empty() && fs::metadata(p).is_ok_and(|m| m.is_dir()))
                .map(Path::to_path_buf);
            RevealPlan::SelectFile { file, fallback_dir }
        }
        Err(_) => {
            // Inspect parent before resolving relative paths so a bare missing filename
            // never falls back to the process working directory.
            let Some(parent) = raw_path.parent().filter(|p| !p.as_os_str().is_empty()) else {
                return RevealPlan::Missing;
            };
            if !fs::metadata(parent).is_ok_and(|m| m.is_dir()) {
                return RevealPlan::Missing;
            }
            match normalize_windows_path(parent) {
                Some(dir) => RevealPlan::OpenDirectory { dir, fallback: true },
                None => RevealPlan::Missing,
            }
        }
    }
}

#[cfg(windows)]
fn plan_open_directory(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }
    let raw_path = Path::new(raw);
    if !fs::metadata(raw_path).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    normalize_windows_path(raw_path)
}

#[cfg(windows)]
fn execute_show_in_folder(raw: &str, shell: &impl ShellOps) -> RevealOutcome {
    match plan_show_in_folder(raw) {
        RevealPlan::Missing => RevealOutcome { ok: false, fallback: false },
        RevealPlan::OpenDirectory { dir, fallback } => {
            let ok = shell.open_directory(&dir).is_ok();
            RevealOutcome { ok, fallback: ok && fallback }
        }
        RevealPlan::SelectFile { file, fallback_dir } => {
            if shell.select_file(&file).is_ok() {
                return RevealOutcome { ok: true, fallback: false };
            }
            if let Some(dir) = fallback_dir {
                let ok = shell.open_directory(&dir).is_ok();
                return RevealOutcome { ok, fallback: ok };
            }
            RevealOutcome { ok: false, fallback: false }
        }
    }
}

#[cfg(windows)]
fn execute_open_path(raw: &str, shell: &impl ShellOps) -> RevealOutcome {
    match plan_open_directory(raw) {
        Some(dir) => RevealOutcome {
            ok: shell.open_directory(&dir).is_ok(),
            fallback: false,
        },
        None => RevealOutcome { ok: false, fallback: false },
    }
}

#[cfg(windows)]
fn encode_wide_z(s: &OsStr) -> Result<Vec<u16>, String> {
    if s.is_empty() {
        return Err("Empty path".into());
    }
    let mut wide = Vec::with_capacity(s.len() + 1);
    for unit in s.encode_wide() {
        if unit == 0 {
            return Err("Path contains embedded NUL".into());
        }
        wide.push(unit);
    }
    wide.push(0);
    Ok(wide)
}

/// RAII STA COM guard bound to the initializing thread (`!Send + !Sync`).
#[cfg(windows)]
struct ComStaGuard {
    _not_send: PhantomData<*const ()>,
}

#[cfg(windows)]
impl ComStaGuard {
    fn init() -> Result<Self, String> {
        // SAFETY: `CoInitializeEx` takes NULL reserved pointer and valid COINIT flags.
        // We only return `Ok` (and later call `CoUninitialize`) when it returns `S_OK` or `S_FALSE`.
        let hr = unsafe {
            CoInitializeEx(
                ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self { _not_send: PhantomData })
        } else if hr == RPC_E_CHANGED_MODE {
            Err("COM already initialized in incompatible apartment mode".into())
        } else {
            Err(format!("CoInitializeEx failed: 0x{:08x}", hr as u32))
        }
    }
}

#[cfg(windows)]
impl Drop for ComStaGuard {
    fn drop(&mut self) {
        // SAFETY: `ComStaGuard` is `!Send + !Sync` and only constructed after a matching
        // `S_OK`/`S_FALSE` `CoInitializeEx` on this exact thread.
        unsafe {
            CoUninitialize();
        }
    }
}

/// Owned Windows Shell `ITEMIDLIST`, always released via `ILFree` on drop.
#[cfg(windows)]
struct Pidl(NonNull<ITEMIDLIST>);

#[cfg(windows)]
impl Pidl {
    fn from_path(path: &Path, _com: &ComStaGuard) -> Result<Self, String> {
        let wide = encode_wide_z(path.as_os_str())?;
        let mut raw: *mut ITEMIDLIST = ptr::null_mut();
        // SAFETY: `wide` is NUL-terminated UTF-16 and `raw` is a valid out-pointer;
        // COM STA is active via `_com`. On success Shell allocates `raw` to be freed by `ILFree`.
        let hr = unsafe {
            SHParseDisplayName(wide.as_ptr(), ptr::null_mut(), &mut raw, 0, ptr::null_mut())
        };
        if hr < 0 {
            return Err(format!("SHParseDisplayName failed: 0x{:08x}", hr as u32));
        }
        NonNull::new(raw)
            .map(Self)
            .ok_or_else(|| "SHParseDisplayName returned null PIDL".into())
    }

    fn clone_parent(&self) -> Result<Self, String> {
        // SAFETY: `self.0` is a valid Shell-allocated PIDL; `ILClone` returns a newly allocated copy.
        let cloned = unsafe { ILClone(self.0.as_ptr()) };
        let parent = NonNull::new(cloned)
            .map(Self)
            .ok_or_else(|| "ILClone failed".to_string())?;
        // SAFETY: `parent.0` is a freshly cloned mutable PIDL owned exclusively by `parent`.
        let removed = unsafe { ILRemoveLastID(parent.0.as_ptr()) };
        if removed == 0 {
            return Err("Path has no parent folder in Shell namespace".into());
        }
        Ok(parent)
    }

    fn last_id(&self) -> *const ITEMIDLIST {
        // SAFETY: `self.0` is a valid PIDL; the returned child pointer aliases `self`
        // and is never separately freed.
        unsafe { ILFindLastID(self.0.as_ptr()) as *const ITEMIDLIST }
    }

    fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0.as_ptr()
    }
}

#[cfg(windows)]
impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated by `SHParseDisplayName` or `ILClone` and not yet freed.
        unsafe {
            ILFree(self.0.as_ptr());
        }
    }
}

#[cfg(windows)]
struct WinShell<'a>(&'a ComStaGuard);

#[cfg(windows)]
impl ShellOps for WinShell<'_> {
    fn select_file(&self, file: &Path) -> Result<(), String> {
        let full = Pidl::from_path(file, self.0)?;
        let parent = full.clone_parent()?;
        let child = full.last_id();
        if child.is_null() {
            return Err("Missing child PIDL".into());
        }
        // SAFETY: `parent` and `full` (backing `child`) stay alive across the call;
        // `cidl = 1` matches the single-element pointer `&child`; COM STA is active via `self.0`.
        let hr = unsafe { SHOpenFolderAndSelectItems(parent.as_ptr(), 1, &child, 0) };
        if hr >= 0 {
            Ok(())
        } else {
            Err(format!("SHOpenFolderAndSelectItems failed: 0x{:08x}", hr as u32))
        }
    }

    fn open_directory(&self, dir: &Path) -> Result<(), String> {
        if !fs::metadata(dir).is_ok_and(|m| m.is_dir()) {
            return Err("Target is not an existing directory".into());
        }
        let verb = encode_wide_z(OsStr::new("open"))?;
        let file = encode_wide_z(dir.as_os_str())?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            // SEE_MASK_NOASYNC ensures Shell completes activation before this short-lived STA
            // thread calls CoUninitialize; SEE_MASK_FLAG_NO_UI suppresses OS error popups.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: `info.cbSize` is initialized and all UTF-16 buffers outlive the synchronous call.
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok != 0 {
            Ok(())
        } else {
            Err("ShellExecuteExW failed".into())
        }
    }
}

#[cfg(windows)]
async fn run_on_sta_thread<F>(work: F) -> Value
where
    F: FnOnce() -> Value + Send + 'static,
{
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    let spawned = std::thread::Builder::new()
        .name("oc-shell-reveal".into())
        .spawn(move || {
            let value = work();
            let _ = tx.blocking_send(value);
        });
    if spawned.is_err() {
        return json!({ "ok": false });
    }
    rx.recv().await.unwrap_or_else(|| json!({ "ok": false }))
}

#[cfg(windows)]
pub async fn show_in_folder_async(path_str: String) -> Value {
    run_on_sta_thread(move || {
        let Ok(com) = ComStaGuard::init() else {
            return RevealOutcome { ok: false, fallback: false }.to_value();
        };
        execute_show_in_folder(&path_str, &WinShell(&com)).to_value()
    })
    .await
}

#[cfg(windows)]
pub async fn open_path_async(path_str: String) -> Value {
    run_on_sta_thread(move || {
        let Ok(com) = ComStaGuard::init() else {
            return RevealOutcome { ok: false, fallback: false }.to_value();
        };
        execute_open_path(&path_str, &WinShell(&com)).to_value()
    })
    .await
}

#[cfg(not(windows))]
fn show_in_folder_unix(path_str: &str) -> Value {
    let p = Path::new(path_str);
    let target = if p.exists() { p } else { p.parent().unwrap_or(p) };
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let ok = Command::new(opener).arg(target).spawn().is_ok();
    json!({ "ok": ok })
}

#[cfg(not(windows))]
fn open_path_unix(path_str: &str) -> Value {
    let p = Path::new(path_str);
    if !p.exists() {
        return json!({ "ok": false });
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let ok = Command::new(opener).arg(p).spawn().is_ok();
    json!({ "ok": ok })
}

#[cfg(not(windows))]
pub async fn show_in_folder_async(path_str: String) -> Value {
    tauri::async_runtime::spawn_blocking(move || show_in_folder_unix(&path_str))
        .await
        .unwrap_or_else(|_| json!({ "ok": false }))
}

#[cfg(not(windows))]
pub async fn open_path_async(path_str: String) -> Value {
    tauri::async_runtime::spawn_blocking(move || open_path_unix(&path_str))
        .await
        .unwrap_or_else(|_| json!({ "ok": false }))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::System::Com::COINIT_MULTITHREADED;
    use windows_sys::Win32::UI::Shell::SHGetPathFromIDListEx;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "oc-shell-reveal-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum ShellCall {
        SelectFile(PathBuf),
        OpenDir(PathBuf),
    }

    struct MockShell {
        select_ok: bool,
        open_ok: bool,
        calls: Mutex<Vec<ShellCall>>,
    }

    impl MockShell {
        fn new(select_ok: bool, open_ok: bool) -> Self {
            Self {
                select_ok,
                open_ok,
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<ShellCall> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl ShellOps for MockShell {
        fn select_file(&self, file: &Path) -> Result<(), String> {
            self.calls.lock().unwrap().push(ShellCall::SelectFile(file.to_path_buf()));
            if self.select_ok { Ok(()) } else { Err("select failed".into()) }
        }

        fn open_directory(&self, dir: &Path) -> Result<(), String> {
            self.calls.lock().unwrap().push(ShellCall::OpenDir(dir.to_path_buf()));
            if self.open_ok { Ok(()) } else { Err("open failed".into()) }
        }
    }

    fn pidl_to_path(pidl: &Pidl) -> PathBuf {
        let mut buf = vec![0u16; 4096];
        // SAFETY: `pidl` is valid and `buf` holds `buf.len()` UTF-16 code units.
        let ok = unsafe {
            SHGetPathFromIDListEx(pidl.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, 0)
        };
        assert_ne!(ok, 0, "SHGetPathFromIDListEx failed");
        let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
        PathBuf::from(String::from_utf16(&buf[..end]).unwrap())
    }

    #[test]
    fn normalizes_slashes_verbatim_unc_and_rejects_invalid_inputs() {
        assert_eq!(
            normalize_windows_path(Path::new(r"D:/Out/中文 目录/歌名, (1).mp3")),
            Some(PathBuf::from(r"D:\Out\中文 目录\歌名, (1).mp3"))
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\D:\Out\测试, 1.mp3")),
            Some(PathBuf::from(r"D:\Out\测试, 1.mp3"))
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\UNC\server\share\dir\a, b.mp3")),
            Some(PathBuf::from(r"\\server\share\dir\a, b.mp3"))
        );
        assert_eq!(
            normalize_windows_path(Path::new("//server/share/dir/a.mp3")),
            Some(PathBuf::from(r"\\server\share\dir\a.mp3"))
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"D:\")),
            Some(PathBuf::from(r"D:\"))
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"D:/Out/sub/")),
            Some(PathBuf::from(r"D:\Out\sub"))
        );
        let long_verbatim = format!(r"\\?\D:\{}\a.mp3", "a".repeat(260));
        assert_eq!(
            normalize_windows_path(Path::new(&long_verbatim)),
            Some(PathBuf::from(&long_verbatim))
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\D:\Out\CON.mp3")),
            Some(PathBuf::from(r"\\?\D:\Out\CON.mp3"))
        );
        assert_eq!(normalize_windows_path(Path::new("")), None);
        assert_eq!(normalize_windows_path(Path::new("D:\\Out\\bad\0name.mp3")), None);
    }

    #[test]
    fn show_in_folder_selects_normalized_file_and_handles_cross_directory_targets() {
        let root = TempDir::new();
        let dir_a = root.0.join("输出 A, 中文");
        let dir_b = root.0.join("输出 B (空格)");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();
        let file_a = dir_a.join("曲目, 1 [无损].mp3");
        let file_b = dir_b.join("track 2, live.flac");
        fs::write(&file_a, b"a").unwrap();
        fs::write(&file_b, b"b").unwrap();

        let mixed_a = format!("{}/曲目, 1 [无损].mp3", dir_a.to_string_lossy().replace('\\', "/"));
        let mixed_b = format!("{}/track 2, live.flac", dir_b.to_string_lossy().replace('\\', "/"));
        let shell = MockShell::new(true, true);

        let res_a = execute_show_in_folder(&mixed_a, &shell).to_value();
        let res_b = execute_show_in_folder(&mixed_b, &shell).to_value();

        assert_eq!(res_a, json!({ "ok": true }));
        assert_eq!(res_b, json!({ "ok": true }));
        assert_eq!(
            shell.calls(),
            vec![
                ShellCall::SelectFile(normalize_windows_path(&file_a).unwrap()),
                ShellCall::SelectFile(normalize_windows_path(&file_b).unwrap()),
            ]
        );
    }

    #[test]
    fn show_in_folder_falls_back_to_parent_only_when_appropriate() {
        let root = TempDir::new();
        let dir = root.0.join("中文, 目录");
        fs::create_dir_all(&dir).unwrap();
        let existing_file = dir.join("song, 1.mp3");
        fs::write(&existing_file, b"ok").unwrap();

        // 1. Existing file whose Shell selection fails falls back to opening parent dir.
        let fail_select = MockShell::new(false, true);
        let res = execute_show_in_folder(&existing_file.to_string_lossy(), &fail_select).to_value();
        assert_eq!(res, json!({ "ok": true, "fallback": true }));
        assert_eq!(
            fail_select.calls(),
            vec![
                ShellCall::SelectFile(normalize_windows_path(&existing_file).unwrap()),
                ShellCall::OpenDir(normalize_windows_path(&dir).unwrap()),
            ]
        );

        // 2. Both select and fallback open failing returns ok: false without fallback flag.
        let fail_both = MockShell::new(false, false);
        assert_eq!(
            execute_show_in_folder(&existing_file.to_string_lossy(), &fail_both).to_value(),
            json!({ "ok": false })
        );

        // 3. Deleted file with existing parent opens parent directly with fallback: true.
        let missing_in_dir = format!("{}/已删除, 歌曲.mp3", dir.to_string_lossy().replace('\\', "/"));
        let mock = MockShell::new(true, true);
        assert_eq!(
            execute_show_in_folder(&missing_in_dir, &mock).to_value(),
            json!({ "ok": true, "fallback": true })
        );
        assert_eq!(mock.calls(), vec![ShellCall::OpenDir(normalize_windows_path(&dir).unwrap())]);

        // 4. Missing file and missing parent returns ok: false without invoking Shell.
        let both_missing = root.0.join("no_such_dir").join("gone.mp3");
        let idle = MockShell::new(true, true);
        assert_eq!(
            execute_show_in_folder(&both_missing.to_string_lossy(), &idle).to_value(),
            json!({ "ok": false })
        );
        assert!(idle.calls().is_empty());

        // 5. Bare missing filename never falls back to process CWD.
        assert_eq!(execute_show_in_folder("missing_only.mp3", &idle).to_value(), json!({ "ok": false }));
        // 6. Parent path that is actually a file never falls back.
        let under_file = existing_file.join("nested.mp3");
        assert_eq!(
            execute_show_in_folder(&under_file.to_string_lossy(), &idle).to_value(),
            json!({ "ok": false })
        );
        // 7. Empty and embedded NUL return ok: false.
        assert_eq!(execute_show_in_folder("", &idle).to_value(), json!({ "ok": false }));
        assert_eq!(execute_show_in_folder("D:\\a\0b.mp3", &idle).to_value(), json!({ "ok": false }));
        assert!(idle.calls().is_empty());
    }

    #[test]
    fn existing_directory_and_open_path_only_open_directories() {
        let root = TempDir::new();
        let dir = root.0.join("目录 空格, 中文");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("audio.mp3");
        fs::write(&file, b"x").unwrap();

        let shell = MockShell::new(true, true);
        let dir_mixed = dir.to_string_lossy().replace('\\', "/");

        // showInFolder on an existing directory opens it directly without fallback flag.
        assert_eq!(execute_show_in_folder(&dir_mixed, &shell).to_value(), json!({ "ok": true }));
        // openPath opens an existing directory.
        assert_eq!(execute_open_path(&dir_mixed, &shell).to_value(), json!({ "ok": true }));
        // openPath rejects files, missing paths, and empty strings.
        assert_eq!(execute_open_path(&file.to_string_lossy(), &shell).to_value(), json!({ "ok": false }));
        assert_eq!(
            execute_open_path(&root.0.join("missing").to_string_lossy(), &shell).to_value(),
            json!({ "ok": false })
        );
        assert_eq!(execute_open_path("", &shell).to_value(), json!({ "ok": false }));

        let expected = normalize_windows_path(&dir).unwrap();
        assert_eq!(
            shell.calls(),
            vec![ShellCall::OpenDir(expected.clone()), ShellCall::OpenDir(expected)]
        );
    }

    #[test]
    fn real_windows_shell_pidl_parses_unicode_space_comma_without_launching_explorer() {
        let root = TempDir::new();
        let dir = root.0.join("测试 目录, 1");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("歌名, (2) [无损].mp3");
        fs::write(&file, b"sample").unwrap();
        let mixed = format!("{}/歌名, (2) [无损].mp3", dir.to_string_lossy().replace('\\', "/"));

        // Run on a dedicated STA thread matching production dispatch; never invoke Explorer.
        let handle = std::thread::spawn(move || {
            let com = ComStaGuard::init().expect("fresh thread STA init");
            let RevealPlan::SelectFile { file: planned_file, fallback_dir } =
                plan_show_in_folder(&mixed)
            else {
                panic!("expected SelectFile plan");
            };
            let full = Pidl::from_path(&planned_file, &com).expect("SHParseDisplayName");
            let parent = full.clone_parent().expect("clone_parent");
            assert!(!full.last_id().is_null());

            let roundtrip_file = pidl_to_path(&full);
            let roundtrip_parent = pidl_to_path(&parent);
            assert!(roundtrip_file.to_string_lossy().eq_ignore_ascii_case(&planned_file.to_string_lossy()));
            assert!(roundtrip_parent
                .to_string_lossy()
                .eq_ignore_ascii_case(&fallback_dir.unwrap().to_string_lossy()));
        });
        handle.join().unwrap();

        // Verify MTA thread returns explicit error without calling CoUninitialize.
        let mta = std::thread::spawn(|| {
            // SAFETY: disposable test thread explicitly initialized as MTA and paired with CoUninitialize.
            let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32) };
            assert!(hr == S_OK || hr == S_FALSE);
            assert!(ComStaGuard::init().is_err());
            unsafe {
                CoUninitialize();
            }
        });
        mta.join().unwrap();
    }

    #[test]
    fn sta_thread_dispatch_isolates_caller_thread_and_initializes_com() {
        let caller = std::thread::current().id();
        let val = tauri::async_runtime::block_on(run_on_sta_thread(move || {
            let worker = std::thread::current().id();
            assert_ne!(worker, caller);
            let _com = ComStaGuard::init().expect("dedicated thread STA init");
            json!({ "ok": true })
        }));
        assert_eq!(val, json!({ "ok": true }));
    }
}

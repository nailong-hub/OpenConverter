//! `ffmpeg` / `ffprobe` wrapper: duration/tag probing, FFMETADATA1 writing,
//! lossless remux / transcode, and FLAC full-decode verification.

use crate::crypto_util::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

// Redirecting stdout/stderr does not stop console applications from opening
// a window when the parent is a Windows GUI process.
fn media_command(bin: &Path) -> Command {
    let cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        let mut cmd = cmd;
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    cmd
}

pub fn is_cover_capable(format: &str) -> bool {
    matches!(format, "mp3" | "flac" | "m4a" | "aac")
}

pub fn is_embed_lyrics_format(format: &str) -> bool {
    matches!(format, "mp3" | "flac" | "m4a")
}

pub fn escape_ffmeta(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | '=' | ';' | '#' | '\n') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn write_ffmetadata(path: &Path, meta: &BTreeMap<String, String>) -> Result<()> {
    let mut lines = Vec::with_capacity(meta.len() + 1);
    lines.push(";FFMETADATA1".to_string());
    for (k, v) in meta {
        if v.is_empty() {
            continue;
        }
        lines.push(format!("{k}={}", escape_ffmeta(v)));
    }
    fs::write(path, format!("{}\n", lines.join("\n"))).map_err(|e| e.to_string())
}

pub fn probe_duration(ffprobe_bin: &Path, file_path: &Path) -> f64 {
    let out = media_command(ffprobe_bin)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(file_path)
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn probe_tags(ffprobe_bin: &Path, file_path: &Path) -> BTreeMap<String, String> {
    let out = media_command(ffprobe_bin)
        .args(["-v", "error", "-show_entries", "format_tags", "-of", "json"])
        .arg(file_path)
        .output();
    let Ok(o) = out else {
        return BTreeMap::new();
    };
    if !o.status.success() {
        return BTreeMap::new();
    }
    parse_ffprobe_tags_json(&String::from_utf8_lossy(&o.stdout))
}

pub fn parse_ffprobe_tags_json(json_text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(val) = serde_json::from_str::<Value>(json_text) else {
        return map;
    };
    let Some(obj) = val
        .get("format")
        .and_then(|f| f.get("tags"))
        .and_then(|t| t.as_object())
    else {
        return map;
    };
    for (k, v) in obj {
        if let Some(s) = v.as_str() {
            if !s.is_empty() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    map
}

pub struct RunOptions<'a> {
    pub ffmpeg_bin: &'a Path,
    pub input_path: &'a Path,
    pub output_path: &'a Path,
    pub format: &'a str,
    pub quality: &'a str,
    pub copy_audio: bool,
    pub cover_path: Option<&'a Path>,
    pub metadata: &'a BTreeMap<String, String>,
    pub metadata_file: Option<&'a Path>,
}

pub fn run(opts: &RunOptions<'_>) -> Result<()> {
    if let Some(parent) = opts.output_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let want_cover = is_cover_capable(opts.format);
    let has_ext_cover = want_cover && opts.cover_path.map(|p| p.exists()).unwrap_or(false);
    let has_meta_file = opts.metadata_file.is_some();

    let mut cmd = media_command(opts.ffmpeg_bin);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i"])
        .arg(opts.input_path);
    if has_ext_cover {
        cmd.arg("-i").arg(opts.cover_path.unwrap());
    }
    if let Some(mf) = opts.metadata_file {
        cmd.arg("-i").arg(mf);
    }

    cmd.args(["-map", "0:a:0"]);
    if has_ext_cover {
        cmd.args(["-map", "1:v:0", "-c:v", "copy", "-disposition:v:0", "attached_pic"]);
    } else if want_cover {
        cmd.args(["-map", "0:v?", "-c:v", "copy", "-disposition:v:0", "attached_pic"]);
    } else {
        cmd.arg("-vn");
    }

    if opts.copy_audio {
        cmd.args(["-c:a", "copy"]);
    } else {
        match opts.format {
            "mp3" => {
                cmd.args(["-c:a", "libmp3lame", "-b:a", opts.quality]);
            }
            "flac" => {
                cmd.args(["-c:a", "flac"]);
            }
            "wav" => {
                cmd.args(["-c:a", "pcm_s16le"]);
            }
            "m4a" | "aac" => {
                cmd.args(["-c:a", "aac", "-b:a", opts.quality]);
            }
            "ogg" | "opus" => {
                cmd.args(["-c:a", "libopus", "-b:a", opts.quality]);
            }
            other => return Err(format!("Unsupported output format: {other}")),
        }
    }

    if opts.format == "mp3" {
        cmd.args(["-id3v2_version", "3"]);
    }
    let meta_idx = if has_meta_file {
        if has_ext_cover { "2" } else { "1" }
    } else {
        "0"
    };
    cmd.args(["-map_metadata", meta_idx]);
    if !has_meta_file {
        for (k, v) in opts.metadata {
            if !v.is_empty() {
                cmd.arg("-metadata").arg(format!("{k}={v}"));
            }
        }
    }
    cmd.arg(opts.output_path);

    let out = cmd.output().map_err(|e| format!("Failed to run ffmpeg: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: String = stderr.trim().chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(format!("ffmpeg exited {}: {tail}", out.status));
    }
    Ok(())
}

pub fn check_ffmpeg(ffmpeg_bin: &Path) -> (bool, Option<String>, Option<String>) {
    let out = match media_command(ffmpeg_bin).arg("-version").output() {
        Ok(o) => o,
        Err(e) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                "ffmpeg not found in PATH".to_string()
            } else {
                e.to_string()
            };
            return (false, None, Some(msg));
        }
    };
    if !out.status.success() {
        return (false, None, Some(format!("ffmpeg exited {}", out.status)));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let version = text
        .split("ffmpeg version ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .map(ToString::to_string)
        .unwrap_or_else(|| "unknown".to_string());
    (true, Some(version), None)
}

pub fn verify_flac_full_decode(ffmpeg_bin: &Path, file_path: &Path) -> Result<()> {
    let out = media_command(ffmpeg_bin)
        .args(["-v", "error", "-i"])
        .arg(file_path)
        .args(["-f", "null", "-"])
        .output()
        .map_err(|e| format!("Failed to run ffmpeg verify: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() || !stderr.is_empty() {
        return Err(format!("flac_tail_corrupt: {stderr}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn media_child_has_no_console_and_preserves_pipes() {
        const CHILD: &str = "OPENCONVERTER_TEST_MEDIA_CHILD";
        if let Some(parent_pid) = std::env::var_os(CHILD) {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetConsoleWindow() -> *mut std::ffi::c_void;
                fn GetConsoleProcessList(lpdw_process_list: *mut u32, dw_process_count: u32) -> u32;
            }
            let self_pid = std::process::id();
            let parent_pid: u32 = parent_pid.to_string_lossy().parse().unwrap();
            let mut pids = [0u32; 4];
            // SAFETY: Both Win32 functions query only this test process; `pids` is valid for its length.
            let (hwnd, count) = unsafe {
                (
                    GetConsoleWindow(),
                    GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32),
                )
            };
            assert!(hwnd.is_null(), "child unexpectedly has a console window");
            assert_ne!(self_pid, parent_pid);
            assert!(
                count == 0 || (count == 1 && pids[0] == self_pid),
                "child should not share parent console (count={count}, pids={pids:?}, self={self_pid}, parent={parent_pid})"
            );
            println!("media stdout captured");
            eprintln!("media stderr captured");
            std::process::exit(17);
        }
        let output = media_command(&std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ffmpeg::tests::media_child_has_no_console_and_preserves_pipes",
                "--nocapture",
            ])
            .env(CHILD, std::process::id().to_string())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(17), "{stderr}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("media stdout captured"));
        assert!(stderr.contains("media stderr captured"));
    }

    #[test]
    fn escapes_ffmeta_and_parses_tags() {
        assert_eq!(escape_ffmeta("a=b;c#d\\e\nf"), "a\\=b\\;c\\#d\\\\e\\\nf");
        let parsed = parse_ffprobe_tags_json(r#"{"format":{"tags":{"TITLE":"Demo Track","EMPTY":"","NUM":123}}}"#);
        assert_eq!(parsed.get("TITLE").map(String::as_str), Some("Demo Track"));
        assert!(!parsed.contains_key("EMPTY"));
        assert!(!parsed.contains_key("NUM"));
    }
}

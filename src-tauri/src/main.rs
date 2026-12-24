#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use openconverter_core::plain_batch::{default_jobs, run_plain_batch};
use openconverter_core::{
    convert_one_with_progress, ffmpeg, kgg_keys, qq_auth, ConvertConfig, SessionContext,
    PLAIN_AUDIO_EXTS,
};
use serde_json::{json, Map, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

const MAX_HISTORY_ENTRIES: usize = 500;

const SUPPORTED_ENCRYPTED_EXTS: &[&str] = &[
    ".ncm", ".qmc0", ".qmc3", ".qmc4", ".qmc6", ".qmc8", ".qmcflac", ".qmcogg", ".mflac", ".mflac0",
    ".mflac2", ".mflac4", ".mgg", ".mgg1", ".mgg2", ".mgg4", ".mggl", ".bkc", ".bkcmp3", ".bkcflac",
    ".bkcogg", ".bkcm4a", ".bkcwav", ".bkcwma", ".bkcape", ".kgm", ".kgma", ".vpr", ".kwm", ".kgg",
    ".kgg.flac", ".uc",
];

const REQUIRES_KEY_EXTS: &[&str] = &[
    ".mflac0", ".mflac", ".mflac2", ".mflac4", ".mgg1", ".mgg", ".mgg2", ".mgg4", ".mggl", ".bkc",
    ".bkcmp3", ".bkcflac", ".bkcogg", ".bkcm4a", ".bkcwav", ".bkcwma", ".bkcape", ".kgg", ".kgg.flac",
];

const REQUIRES_EKEY_EXTS: &[&str] = &[
    ".mflac0", ".mflac", ".mflac2", ".mflac4", ".mgg1", ".mgg", ".mgg2", ".mgg4", ".mggl", ".bkc",
    ".bkcmp3", ".bkcflac", ".bkcogg", ".bkcm4a", ".bkcwav", ".bkcwma", ".bkcape",
];

struct AppState {
    app_data_dir: PathBuf,
    // Shared across batch jobs; QQ Music session stays strictly in memory (never written to config).
    session_ctx: Arc<Mutex<SessionContext>>,
    batches: Arc<BatchControl>,
    job_counter: AtomicU64,
    config_lock: Mutex<()>,
    history_lock: Arc<Mutex<()>>,
}

// One live batch per window bridge. A rejected start must never reset a cancellation.
#[derive(Default)]
struct BatchControl(Mutex<Option<Arc<AtomicBool>>>);

struct BatchGuard {
    control: Arc<BatchControl>,
    cancelled: Arc<AtomicBool>,
}

impl BatchControl {
    fn begin(self: &Arc<Self>) -> Result<BatchGuard, String> {
        let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if active.is_some() {
            return Err("A conversion batch is already running".into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *active = Some(cancelled.clone());
        Ok(BatchGuard { control: self.clone(), cancelled })
    }

    fn cancel(&self) {
        if let Some(flag) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

impl Drop for BatchGuard {
    fn drop(&mut self) {
        *self.control.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn default_config() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("format".into(), json!("mp3"));
    m.insert("quality".into(), json!("320k"));
    m.insert("outputDir".into(), json!(""));
    m.insert("theme".into(), json!("system"));
    m.insert("language".into(), json!("auto"));
    m.insert("reduceMotion".into(), json!(false));
    m.insert("autoClearDone".into(), json!(false));
    m.insert("qmcEkey".into(), json!(""));
    m.insert("qqCookie".into(), json!(""));
    m.insert("qqGuid".into(), json!(""));
    m.insert("qqUin".into(), json!(""));
    m.insert("kggAutoScan".into(), json!(false));
    m.insert("ncmLyricsDir".into(), json!(""));
    m.insert("ncmLyricsEnabled".into(), json!(true));
    m.insert("onlineCoverEnabled".into(), json!(true));
    m.insert("lyricMatchThreshold".into(), json!(0.72));
    m.insert("ytdlpPath".into(), json!(""));
    m.insert("ytdlpCookiesPath".into(), json!(""));
    m
}

fn config_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("openconverter-config.json")
}

fn history_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("history.jsonl")
}

fn kgg_keys_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("kgg.keys")
}

fn qmc_cache_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("qmc-ekey-cache.json")
}

fn read_config(app_data_dir: &Path) -> Map<String, Value> {
    let mut cfg = default_config();
    if let Ok(text) = fs::read_to_string(config_path(app_data_dir)) {
        if let Ok(Value::Object(stored)) = serde_json::from_str::<Value>(&text) {
            for (k, v) in stored {
                if cfg.contains_key(&k) {
                    cfg.insert(k, v);
                }
            }
        }
    }
    cfg
}

fn write_config(app_data_dir: &Path, patch: Option<&Map<String, Value>>) -> Result<Map<String, Value>, String> {
    let _ = fs::create_dir_all(app_data_dir);
    let mut cfg = read_config(app_data_dir);
    if let Some(p) = patch {
        for (k, v) in p {
            if cfg.contains_key(k) {
                cfg.insert(k.clone(), v.clone());
            }
        }
    }
    let path = config_path(app_data_dir);
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(&Value::Object(cfg.clone())).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(cfg)
}

fn read_history(app_data_dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(history_path(app_data_dir)) else {
        return Vec::new();
    };
    let mut records: Vec<Value> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    records.reverse();
    records
}

fn append_history(app_data_dir: &Path, record: &Value) {
    let _ = fs::create_dir_all(app_data_dir);
    let path = history_path(app_data_dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        if let Ok(line) = serde_json::to_string(record) {
            let _ = writeln!(f, "{line}");
        }
    }
    if let Ok(text) = fs::read_to_string(&path) {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.len() > MAX_HISTORY_ENTRIES {
            let kept = &lines[lines.len() - MAX_HISTORY_ENTRIES..];
            let _ = fs::write(&path, format!("{}\n", kept.join("\n")));
        }
    }
}

fn resolve_bin(app: &AppHandle, name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let direct = dir.join(name);
            if direct.exists() {
                return direct;
            }
            let res_sub = dir.join("resources").join(name);
            if res_sub.exists() {
                return res_sub;
            }
        }
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        let candidate = res_dir.join(name);
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

fn platform_name() -> &'static str {
    if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

fn arch_name() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        std::env::consts::ARCH
    }
}

fn classify_error_code(msg: &str) -> &'static str {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("issue #6") || lower.contains("stag") || lower.contains("尚未迁入 rust") {
        "variant_unsupported"
    } else if lower.contains("requires a qq music cookie") || lower.contains("api rejected request") || lower.contains("no valid login session") || lower.contains("qq music is not running") {
        "auth_required"
    } else if lower.contains("missing kgg key") || lower.contains("no kgg keys") {
        "key_missing"
    } else if lower.contains("network error") || lower.contains("timeout") {
        "network_error"
    } else if lower.contains("invalid magic") || lower.contains("corrupt") || lower.contains("not a recognized audio") || lower.contains("truncated") {
        "corrupt_file"
    } else {
        "unknown"
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn cfg_str(cfg: &Map<String, Value>, key: &str) -> String {
    cfg.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

mod online_audio;
mod shell_reveal;

fn input_picker_extensions() -> (Vec<String>, Vec<String>) {
    let enc: Vec<String> = SUPPORTED_ENCRYPTED_EXTS
        .iter()
        .map(|e| e.trim_start_matches('.').to_string())
        .filter(|e| !e.contains('.'))
        .collect();
    let plain: Vec<String> = PLAIN_AUDIO_EXTS
        .iter()
        .map(|e| e.trim_start_matches('.').to_string())
        .collect();
    (enc, plain)
}

fn bundled_ytdlp_candidates(app: &AppHandle) -> Vec<online_audio::BundledYtdlp> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("yt-dlp.exe"));
            paths.push(dir.join("resources").join("yt-dlp.exe"));
        }
    }
    if let Ok(resource_dir) = app.path().resource_dir() {
        paths.push(resource_dir.join("yt-dlp.exe"));
    }
    paths.dedup();
    paths.into_iter().map(|path| online_audio::BundledYtdlp {
        path,
        expected_sha256: "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6".into(),
        expected_version: "2026.12.12".into(),
    }).collect()
}

fn configured_ytdlp_path(cfg_map: &Map<String, Value>) -> Option<PathBuf> {
    let raw = cfg_str(cfg_map, "ytdlpPath");
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// Resolve the `ytdlpPath` override semantics for `ytdlp:status`:
/// - When the request explicitly provides a `"ytdlpPath"` string, honor it directly (empty string
///   means probe `PATH` only, never fall back to saved config).
/// - When omitted or `null`, use the saved `config.ytdlpPath` (falling back to `PATH` if empty).
fn status_ytdlp_override(data: Option<&Value>, cfg_map: &Map<String, Value>) -> Option<PathBuf> {
    if let Some(raw) = data
        .and_then(|v| v.get("ytdlpPath"))
        .and_then(Value::as_str)
    {
        let trimmed = raw.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        };
    }
    configured_ytdlp_path(cfg_map)
}

fn convert_link_item_with_runner<F>(
    idx: usize,
    job_id: &str,
    item: &Value,
    out_path: &Path,
    conv_cfg: &ConvertConfig,
    ytdlp_path: Option<&Path>,
    bundled_ytdlp: &[online_audio::BundledYtdlp],
    cancel_flag: &AtomicBool,
    app_data_dir: &Path,
    history_lock: &Mutex<()>,
    emit: &mut impl FnMut(Value),
    run: F,
) -> Value
where
    F: FnOnce(
        &online_audio::OnlineConvertRequest,
        &AtomicBool,
        &mut dyn FnMut(online_audio::OnlineProgress),
    ) -> Result<online_audio::OnlineConvertResult, online_audio::OnlineAudioError>,
{
    let display_path = item
        .get("displayPath")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let url = item
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let preferred_title = item
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let input_name = if !display_path.is_empty() {
        display_path.clone()
    } else if let Some(ref title) = preferred_title {
        title.clone()
    } else {
        "online-audio".to_string()
    };

    emit(json!({
        "jobId": job_id,
        "filePath": display_path,
        "stage": "queued",
        "percent": 0.0,
    }));

    if cancel_flag.load(Ordering::SeqCst) {
        emit(json!({
            "jobId": job_id,
            "filePath": display_path,
            "stage": "cancelled",
            "percent": null,
        }));
        return json!({
            "jobId": job_id,
            "inputPath": display_path,
            "cancelled": true,
        });
    }

    let req = online_audio::OnlineConvertRequest {
        url,
        preferred_title,
        output_dir: out_path.to_path_buf(),
        format: conv_cfg.format.clone(),
        quality: conv_cfg.quality.clone(),
        ytdlp_path: ytdlp_path.map(Path::to_path_buf),
        bundled_ytdlp: bundled_ytdlp.to_vec(),
        ffmpeg_bin: conv_cfg.ffmpeg_bin.clone(),
        ffprobe_bin: Some(conv_cfg.ffprobe_bin.clone()),
        download_timeout: online_audio::DEFAULT_DOWNLOAD_TIMEOUT,
        transcode_timeout: online_audio::DEFAULT_TRANSCODE_TIMEOUT,
    };

    let mut progress_cb = |progress: online_audio::OnlineProgress| {
        emit(json!({
            "jobId": job_id,
            "filePath": display_path,
            "stage": progress.stage.as_str(),
            "percent": progress.percent,
        }));
    };

    match run(&req, cancel_flag, &mut progress_cb) {
        Ok(res) => {
            let output_str = res.output_path.display().to_string();
            let out_name = res
                .output_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            emit(json!({
                "jobId": job_id,
                "filePath": display_path,
                "stage": "done",
                "percent": 100,
                "outputPath": output_str,
                "durationMs": res.duration_ms,
                "warning": null,
            }));
            {
                let _g = history_lock.lock().unwrap_or_else(|e| e.into_inner());
                let ts = now_ms();
                append_history(
                    app_data_dir,
                    &json!({
                        "id": format!("h-{ts}-{idx}"),
                        "inputName": input_name,
                        "outputName": out_name,
                        "outputPath": output_str,
                        "targetFormat": res.format,
                        "status": "success",
                        "ts": ts,
                        "timestamp": ts,
                        "durationMs": res.duration_ms,
                    }),
                );
            }
            json!({
                "jobId": job_id,
                "inputPath": display_path,
                "outputPath": output_str,
                "format": res.format,
                "durationMs": res.duration_ms,
                "warning": null,
            })
        }
        Err(err) if err.is_cancelled() => {
            emit(json!({
                "jobId": job_id,
                "filePath": display_path,
                "stage": "cancelled",
                "percent": null,
            }));
            json!({
                "jobId": job_id,
                "inputPath": display_path,
                "cancelled": true,
            })
        }
        Err(err) => {
            let code = err.frontend_code();
            let msg = err.message;
            emit(json!({
                "jobId": job_id,
                "filePath": display_path,
                "stage": "error",
                "percent": null,
                "error": msg,
                "errorCode": code,
            }));
            {
                let _g = history_lock.lock().unwrap_or_else(|e| e.into_inner());
                let ts = now_ms();
                append_history(
                    app_data_dir,
                    &json!({
                        "id": format!("h-{ts}-{idx}"),
                        "inputName": input_name,
                        "targetFormat": conv_cfg.format,
                        "status": "error",
                        "error": msg,
                        "ts": ts,
                        "timestamp": ts,
                    }),
                );
            }
            json!({
                "jobId": job_id,
                "inputPath": display_path,
                "error": msg,
                "errorCode": code,
            })
        }
    }
}

#[cfg(test)]
mod plain_batch_tests;

// None leaves the entire batch to the original serial path, including any link objects.
fn desktop_plain_batch(
    files: &[Value],
    out: &Path,
    config: &ConvertConfig,
    jobs: usize,
    base_job_id: u64,
    cancelled: &AtomicBool,
    emit: impl Fn(Value) + Sync,
) -> Option<Vec<Value>> {
    let inputs = files.iter().map(|item| item.as_str().map(PathBuf::from))
        .collect::<Option<Vec<_>>>()?;
    let cfg = ConvertConfig {
        format: config.format.clone(),
        quality: config.quality.clone(),
        ffmpeg_bin: config.ffmpeg_bin.clone(),
        ffprobe_bin: config.ffprobe_bin.clone(),
        lyrics_enabled: false,
        online_cover_enabled: false,
        ..Default::default()
    };
    run_plain_batch(&inputs, out, &cfg.format, jobs, |idx, input, preflight| {
        let id = format!("job-{}", base_job_id + idx as u64 + 1);
        let path = &files[idx];
        let progress = |stage: &str, pct: Option<f64>| {
            if stage != "done" {
                emit(json!({ "jobId": id, "filePath": path, "stage": stage, "percent": pct }));
            }
        };
        // The renderer binds filePath to jobId only on the first queued event.
        progress("queued", Some(0.0));
        if cancelled.load(Ordering::SeqCst) {
            progress("cancelled", None);
            return json!({ "jobId": id, "inputPath": path, "cancelled": true });
        }
        // In-flight encoders finish normally; cancellation stops subsequent starts.
        let result = preflight.and_then(|()| {
            convert_one_with_progress(input, out, &cfg, &mut SessionContext::default(), Some(&progress))
        });
        match result {
            Ok(r) => {
                emit(json!({
                    "jobId": id, "filePath": path, "stage": "done", "percent": 100,
                    "outputPath": r.output_path, "durationMs": r.duration_ms, "warning": null,
                }));
                json!({
                    "jobId": id, "inputPath": path, "outputPath": r.output_path,
                    "format": r.format, "durationMs": r.duration_ms, "warning": null,
                })
            }
            Err(err) => {
                let code = classify_error_code(&err);
                emit(json!({
                    "jobId": id, "filePath": path, "stage": "error", "percent": null,
                    "error": err, "errorCode": code,
                }));
                json!({ "jobId": id, "inputPath": path, "error": err, "errorCode": code })
            }
        }
    })
}

// Only the batch owner writes history, in input order, after joining the workers.
fn record_plain_history(dir: &Path, results: &[Value], format: &str) {
    for (index, result) in results.iter().enumerate() {
        if result["cancelled"] == true {
            continue;
        }
        let name = |value: &Value| value.as_str().and_then(|s| Path::new(s).file_name())
            .map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let time = now_ms();
        let mut entry = json!({
            "id": format!("h-{time}-{index}"), "ts": time, "timestamp": time,
            "inputName": name(&result["inputPath"]), "targetFormat": format,
        });
        if let Some(error) = result.get("error") {
            entry["status"] = json!("error");
            entry["error"] = error.clone();
        } else {
            entry["status"] = json!("success");
            entry["outputName"] = json!(name(&result["outputPath"]));
            entry["outputPath"] = result["outputPath"].clone();
            entry["durationMs"] = result["durationMs"].clone();
        }
        append_history(dir, &entry);
    }
}

#[tauri::command]
async fn oc_invoke(
    app: AppHandle,
    state: State<'_, AppState>,
    method: String,
    data: Option<Value>,
) -> Result<Value, String> {
    match method.as_str() {
        "os:info" => {
            let homedir = dirs::home_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let tmpdir = std::env::temp_dir().display().to_string();
            let cpus = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1);
            let system_dark = app
                .get_webview_window("main")
                .and_then(|w| w.theme().ok())
                .map(|t| matches!(t, tauri::Theme::Dark))
                .unwrap_or(true);
            Ok(json!({
                "platform": platform_name(),
                "arch": arch_name(),
                "nodeVersion": "",
                "electronVersion": "",
                "appVersion": app.package_info().version.to_string(),
                "cpus": cpus,
                "homedir": homedir,
                "tmpdir": tmpdir,
                "release": "tauri",
                "systemDark": system_dark,
            }))
        }

        "decoders:list" => Ok(json!({
            "implemented": ["ncm", "qmc", "kgg", "kgm", "kwm", "uc"],
            "supported": SUPPORTED_ENCRYPTED_EXTS,
            "requiresKey": REQUIRES_KEY_EXTS,
            "requiresEkey": REQUIRES_EKEY_EXTS,
            "plain": PLAIN_AUDIO_EXTS,
        })),

        "config:get" => {
            let _g = state.config_lock.lock().map_err(|e| e.to_string())?;
            Ok(Value::Object(read_config(&state.app_data_dir)))
        }

        "config:set" => {
            let _g = state.config_lock.lock().map_err(|e| e.to_string())?;
            let patch = data
                .as_ref()
                .and_then(|v| v.get("patch"))
                .and_then(Value::as_object);
            let updated = write_config(&state.app_data_dir, patch)?;
            Ok(Value::Object(updated))
        }

        "history:get" => {
            let _g = state.history_lock.lock().map_err(|e| e.to_string())?;
            Ok(Value::Array(read_history(&state.app_data_dir)))
        }

        "history:clear" => {
            let _g = state.history_lock.lock().map_err(|e| e.to_string())?;
            let hp = history_path(&state.app_data_dir);
            if hp.exists() {
                let _ = fs::remove_file(hp);
            }
            Ok(json!({ "ok": true }))
        }

        "ffmpeg:check" => {
            let bin = resolve_bin(&app, if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            let (ok, version, error) = ffmpeg::check_ffmpeg(&bin);
            Ok(json!({
                "ok": ok,
                "version": version,
                "error": error,
                "bin": bin.display().to_string(),
            }))
        }

        "qqmusic:extractCookie" => {
            let ctx = state.session_ctx.clone();
            tauri::async_runtime::spawn_blocking(move || match qq_auth::extract_session_candidates() {
                Ok(cands) => {
                    let source = cands[0].source;
                    let uin = cands[0].masked_uin();
                    if let Ok(mut guard) = ctx.lock() {
                        guard.qq_sessions = Some(cands);
                        guard.qq_working_idx = None;
                    }
                    // Never echo raw cookies/keys to the renderer or persist them to config.
                    Ok(json!({ "ok": true, "source": source, "uin": uin }))
                }
                Err(err) => Ok(json!({ "ok": false, "code": classify_error_code(&err), "error": err })),
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "kgg:triggerScan" => {
            let dir = state.app_data_dir.clone();
            let ctx = state.session_ctx.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let kp = kgg_keys_path(&dir);
                let (added, total) = kgg_keys::auto_scan_and_merge_file(&kp)?;
                if let Ok(mut guard) = ctx.lock() {
                    guard.kgg_keys = None;
                }
                Ok(json!({ "added": added, "total": total }))
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "kgg:importFile" => {
            let app_c = app.clone();
            let dir = state.app_data_dir.clone();
            let ctx = state.session_ctx.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let picked = app_c
                    .dialog()
                    .file()
                    .set_title("Select KGG key file or KGMusicV3.db")
                    .add_filter("KGG key sources (*.key, *V3.db)", &["key", "db"])
                    .add_filter("All files", &["*"])
                    .blocking_pick_file();
                let Some(fp) = picked else {
                    return Ok(json!({ "imported": false }));
                };
                let path = fp.into_path().map_err(|e| e.to_string())?;
                let bytes = fs::read(&path).map_err(|e| e.to_string())?;
                let kp = kgg_keys_path(&dir);
                let mut current = kgg_keys::load_keys_file(&kp);
                let initial = current.len();
                let is_db = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("db"))
                    .unwrap_or(false)
                    || kgg_keys::is_plaintext_header(&bytes)
                    || kgg_keys::is_encrypted_header(&bytes);
                let incoming = if is_db {
                    kgg_keys::import_from_db_bytes(&bytes)?
                } else {
                    let text = String::from_utf8_lossy(&bytes);
                    kgg_keys::parse_key_map(&text)
                };
                for (k, v) in incoming {
                    current.insert(k, v);
                }
                let total = current.len();
                if total > initial {
                    kgg_keys::save_keys_file(&kp, &current)?;
                }
                if let Ok(mut guard) = ctx.lock() {
                    guard.kgg_keys = None;
                }
                Ok(json!({ "imported": true, "added": total - initial, "total": total }))
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "file:pickInput" => {
            let app_c = app.clone();
            let multi = data
                .as_ref()
                .and_then(|v| v.get("multi"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            tauri::async_runtime::spawn_blocking(move || {
                let (enc, plain) = input_picker_extensions();
                let all: Vec<String> = enc.iter().chain(plain.iter()).cloned().collect();
                let all_refs: Vec<&str> = all.iter().map(String::as_str).collect();
                let enc_refs: Vec<&str> = enc.iter().map(String::as_str).collect();
                let plain_refs: Vec<&str> = plain.iter().map(String::as_str).collect();
                let dlg = app_c
                    .dialog()
                    .file()
                    .set_title("Select audio files")
                    .add_filter("Audio files (encrypted + common)", &all_refs)
                    .add_filter("Encrypted audio only", &enc_refs)
                    .add_filter("Common audio", &plain_refs)
                    .add_filter("All files", &["*"]);
                let files: Vec<String> = if multi {
                    dlg.blocking_pick_files()
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|p| p.into_path().ok().map(|pb| pb.display().to_string()))
                        .collect()
                } else {
                    dlg.blocking_pick_file()
                        .and_then(|p| p.into_path().ok().map(|pb| pb.display().to_string()))
                        .into_iter()
                        .collect()
                };
                Ok(json!({ "files": files }))
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "file:pickFile" => {
            let app_c = app.clone();
            let title = data
                .as_ref()
                .and_then(|v| v.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("Select file")
                .to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let picked = app_c
                    .dialog()
                    .file()
                    .set_title(&title)
                    .add_filter("All files", &["*"])
                    .blocking_pick_file();
                let path = picked.and_then(|p| p.into_path().ok().map(|pb| pb.display().to_string()));
                Ok(json!({ "path": path }))
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "file:pickOutputDir" => {
            let app_c = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let picked = app_c
                    .dialog()
                    .file()
                    .set_title("Select output directory")
                    .blocking_pick_folder();
                let dir = picked.and_then(|p| p.into_path().ok().map(|pb| pb.display().to_string()));
                Ok(json!({ "dir": dir }))
            })
            .await
            .map_err(|e| e.to_string())?
        }

        "file:showInFolder" => {
            let p = data.as_ref().and_then(|v| v.get("path")).and_then(Value::as_str).unwrap_or("").to_string();
            Ok(shell_reveal::show_in_folder_async(p).await)
        }

        "file:openPath" => {
            let p = data.as_ref().and_then(|v| v.get("path")).and_then(Value::as_str).unwrap_or("").to_string();
            Ok(shell_reveal::open_path_async(p).await)
        }

        "win:minimize" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.minimize();
            }
            Ok(json!({ "ok": true }))
        }
        "win:toggleMaximize" => {
            if let Some(w) = app.get_webview_window("main") {
                if w.is_maximized().unwrap_or(false) {
                    let _ = w.unmaximize();
                } else {
                    let _ = w.maximize();
                }
                return Ok(json!({ "ok": true, "maximized": w.is_maximized().unwrap_or(false) }));
            }
            Ok(json!({ "ok": false }))
        }
        "win:close" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.close();
            }
            Ok(json!({ "ok": true }))
        }
        "win:isMaximized" => {
            let max = app
                .get_webview_window("main")
                .map(|w| w.is_maximized().unwrap_or(false))
                .unwrap_or(false);
            Ok(json!({ "maximized": max }))
        }

        "ytdlp:status" => {
            let cfg_map = {
                let _g = state.config_lock.lock().map_err(|e| e.to_string())?;
                read_config(&state.app_data_dir)
            };
            let explicit = status_ytdlp_override(data.as_ref(), &cfg_map);
            let bundled = bundled_ytdlp_candidates(&app);
            let status = tauri::async_runtime::spawn_blocking(move || {
                online_audio::check_ytdlp_status(
                    &bundled,
                    explicit.as_deref(),
                    online_audio::DEFAULT_STATUS_TIMEOUT,
                )
            })
            .await
            .map_err(|e| e.to_string())?;
            serde_json::to_value(status).map_err(|e| e.to_string())
        }

        "links:resolve" => {
            let url = data
                .as_ref()
                .and_then(|v| v.get("url"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let cfg_map = {
                let _g = state.config_lock.lock().map_err(|e| e.to_string())?;
                read_config(&state.app_data_dir)
            };
            let bundled = bundled_ytdlp_candidates(&app);
            let opts = online_audio::ResolveOptions {
                ytdlp_path: configured_ytdlp_path(&cfg_map),
                bundled_ytdlp: bundled,
                timeout: online_audio::DEFAULT_RESOLVE_TIMEOUT,
            };
            let resolved = tauri::async_runtime::spawn_blocking(move || {
                let cancel = AtomicBool::new(false);
                online_audio::resolve_link(&url, &opts, &cancel).map_err(|e| e.message)
            })
            .await
            .map_err(|e| e.to_string())??;
            serde_json::to_value(resolved).map_err(|e| e.to_string())
        }

        "ytdlp:checkUpdate" | "ytdlp:update" => Err(
            "桌面版不内置自动下载/更新 yt-dlp；请从官方发布页手动更新并在设置中指定本机 yt-dlp 路径"
                .to_string(),
        ),

        "convert:cancel" | "convert:cancelAll" => {
            state.batches.cancel();
            Ok(json!({ "ok": true }))
        }

        "convert:start" => {
            let batch = state.batches.begin()?;
            let payload = data.ok_or_else(|| "convert:start payload required".to_string())?;
            let files = payload
                .get("files")
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| "files array required".to_string())?;
            let output_dir = payload
                .get("outputDir")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "outputDir required".to_string())?
                .to_string();
            let format = payload
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("mp3")
                .to_ascii_lowercase();
            let quality = payload
                .get("quality")
                .and_then(Value::as_str)
                .unwrap_or("320k")
                .to_string();

            let cfg_map = {
                let _g = state.config_lock.lock().map_err(|e| e.to_string())?;
                read_config(&state.app_data_dir)
            };
            let ffmpeg_bin = resolve_bin(&app, if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            let ffprobe_bin = resolve_bin(&app, if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
            let conv_cfg = ConvertConfig {
                format: format.clone(),
                quality,
                ffmpeg_bin,
                ffprobe_bin,
                lyrics_enabled: cfg_map
                    .get("ncmLyricsEnabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                online_cover_enabled: cfg_map
                    .get("onlineCoverEnabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                lyric_threshold: cfg_map
                    .get("lyricMatchThreshold")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.72),
                qmc_ekey_cache_path: Some(qmc_cache_path(&state.app_data_dir)),
                kgg_keys_path: Some(kgg_keys_path(&state.app_data_dir)),
                qmc_ekey_manual: Some(cfg_str(&cfg_map, "qmcEkey")).filter(|s| !s.is_empty()),
                qq_cookie_manual: Some(cfg_str(&cfg_map, "qqCookie")).filter(|s| !s.is_empty()),
                qq_uin_manual: Some(cfg_str(&cfg_map, "qqUin")).filter(|s| !s.is_empty()),
                qq_guid_manual: Some(cfg_str(&cfg_map, "qqGuid")).filter(|s| !s.is_empty()),
            };

            let ytdlp_path = configured_ytdlp_path(&cfg_map);
            let history_lock = state.history_lock.clone();
            let session_ctx = state.session_ctx.clone();
            let app_data_dir = state.app_data_dir.clone();
            let app_c = app.clone();
            let base_job_id = state.job_counter.fetch_add(files.len() as u64, Ordering::SeqCst);

            let results = tauri::async_runtime::spawn_blocking(move || {
                // Hold the guard through worker completion even if the invoking future is dropped.
                let _batch = batch;
                let cancel_flag = &_batch.cancelled;
                let out_path = PathBuf::from(&output_dir);
                if let Some(results) = desktop_plain_batch(
                    &files, &out_path, &conv_cfg, default_jobs(), base_job_id, cancel_flag,
                    |event| { let _ = app_c.emit("convert:progress", event); },
                ) {
                    let _history = history_lock.lock().unwrap_or_else(|e| e.into_inner());
                    record_plain_history(&app_data_dir, &results, &format);
                    return results;
                }
                let mut out_results = Vec::with_capacity(files.len());
                for (idx, item) in files.iter().enumerate() {
                    let job_id = format!("job-{}", base_job_id + idx as u64 + 1);
                    let is_link = item.is_object()
                        && item.get("kind").and_then(Value::as_str) == Some("link");
                    let display_path = if is_link {
                        item.get("displayPath")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    } else {
                        item.as_str().unwrap_or("").to_string()
                    };

                    if is_link {
                        let mut emit_event = |event: Value| {
                            let _ = app_c.emit("convert:progress", event);
                        };
                        let link_res = convert_link_item_with_runner(
                            idx,
                            &job_id,
                            item,
                            &out_path,
                            &conv_cfg,
                            ytdlp_path.as_deref(),
                            &bundled_ytdlp_candidates(&app_c),
                            cancel_flag,
                            &app_data_dir,
                            &history_lock,
                            &mut emit_event,
                            online_audio::download_and_convert,
                        );
                        out_results.push(link_res);
                        continue;
                    }

                    if cancel_flag.load(Ordering::SeqCst) {
                        let _ = app_c.emit("convert:progress", json!({
                            "jobId": job_id,
                            "filePath": display_path,
                            "stage": "queued",
                            "percent": 0.0,
                        }));
                        let _ = app_c.emit("convert:progress", json!({
                            "jobId": job_id,
                            "filePath": display_path,
                            "stage": "cancelled",
                            "percent": null,
                        }));
                        out_results.push(json!({
                            "jobId": job_id,
                            "inputPath": display_path,
                            "cancelled": true,
                        }));
                        continue;
                    }

                    let input_pb = PathBuf::from(&display_path);
                    let input_name = input_pb
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| display_path.clone());

                    let _ = app_c.emit("convert:progress", json!({
                        "jobId": job_id,
                        "filePath": display_path,
                        "stage": "queued",
                        "percent": 0.0,
                    }));

                    let emit_app = app_c.clone();
                    let emit_job = job_id.clone();
                    let emit_file = display_path.clone();
                    let progress_cb = move |stage: &str, pct: Option<f64>| {
                        if stage != "done" {
                            let _ = emit_app.emit("convert:progress", json!({
                                "jobId": emit_job,
                                "filePath": emit_file,
                                "stage": stage,
                                "percent": pct,
                            }));
                        }
                    };

                    let res = {
                        let mut ctx_guard = session_ctx.lock().unwrap_or_else(|e| e.into_inner());
                        convert_one_with_progress(&input_pb, &out_path, &conv_cfg, &mut ctx_guard, Some(&progress_cb))
                    };

                    match res {
                        Ok(r) => {
                            let out_name = Path::new(&r.output_path)
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let warn_obj = r.warning.as_ref().map(|w| json!({
                                "code": if w.contains("flac_tail_corrupt") { "flac_tail_corrupt" } else { "warning" },
                                "reason": w,
                            }));
                            let _ = app_c.emit("convert:progress", json!({
                                "jobId": job_id,
                                "filePath": display_path,
                                "stage": "done",
                                "percent": 100,
                                "outputPath": r.output_path,
                                "durationMs": r.duration_ms,
                                "warning": warn_obj,
                            }));
                            let ts = now_ms();
                            append_history(&app_data_dir, &json!({
                                "id": format!("h-{ts}-{idx}"),
                                "inputName": input_name,
                                "outputName": out_name,
                                "outputPath": r.output_path,
                                "targetFormat": r.format,
                                "status": "success",
                                "ts": ts,
                                "timestamp": ts,
                                "durationMs": r.duration_ms,
                            }));
                            out_results.push(json!({
                                "jobId": job_id,
                                "inputPath": display_path,
                                "outputPath": r.output_path,
                                "format": r.format,
                                "durationMs": r.duration_ms,
                                "warning": warn_obj,
                            }));
                        }
                        Err(err) => {
                            let code = classify_error_code(&err);
                            let _ = app_c.emit("convert:progress", json!({
                                "jobId": job_id,
                                "filePath": display_path,
                                "stage": "error",
                                "percent": null,
                                "error": err,
                                "errorCode": code,
                            }));
                            let ts = now_ms();
                            append_history(&app_data_dir, &json!({
                                "id": format!("h-{ts}-{idx}"),
                                "inputName": input_name,
                                "targetFormat": format,
                                "status": "error",
                                "error": err,
                                "ts": ts,
                                "timestamp": ts,
                            }));
                            out_results.push(json!({
                                "jobId": job_id,
                                "inputPath": display_path,
                                "error": err,
                                "errorCode": code,
                            }));
                        }
                    }
                }
                out_results
            })
            .await
            .map_err(|e| e.to_string())?;

            Ok(json!({ "results": results }))
        }

        other => Err(format!("Unknown method: {other}")),
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("OpenConverter"));
            let _ = fs::create_dir_all(&app_data_dir);

            let state = AppState {
                app_data_dir,
                session_ctx: Arc::new(Mutex::new(SessionContext::default())),
                batches: Arc::new(BatchControl::default()),
                job_counter: AtomicU64::new(0),
                config_lock: Mutex::new(()),
                history_lock: Arc::new(Mutex::new(())),
            };
            app.manage(state);

            if let Some(win) = app.get_webview_window("main") {
                let win_c = win.clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => {
                        let _ = win_c.emit("oc:drag-enter", json!({}));
                    }
                    WindowEvent::DragDrop(DragDropEvent::Leave) => {
                        let _ = win_c.emit("oc:drag-leave", json!({}));
                    }
                    WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                        let str_paths: Vec<String> =
                            paths.iter().map(|p| p.display().to_string()).collect();
                        let _ = win_c.emit("oc:file-drop", json!({ "paths": str_paths }));
                    }
                    WindowEvent::Resized(_) => {
                        let max = win_c.is_maximized().unwrap_or(false);
                        let _ = win_c.emit("win:maximizedChanged", json!({ "maximized": max }));
                    }
                    _ => {}
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![oc_invoke])
        .run(tauri::generate_context!())
        .expect("error while running OpenConverter Tauri shell");
}

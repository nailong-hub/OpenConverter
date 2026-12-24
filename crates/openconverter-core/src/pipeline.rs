//! End-to-end conversion pipeline for the 3 verified platforms:
//! NetEase `.ncm`, QQ Music `.mflac`/`.mgg*` (`musicex`), and KuGou `.kgg`.

use crate::crypto_util::Result;
use crate::ffmpeg;
use crate::kgg;
use crate::kgg_keys::{self, AutoScanReport};
use crate::kgm;
use crate::kwm;
use crate::lyrics::{self, DEFAULT_THRESHOLD};
use crate::ncm;
use crate::qmc::{self, QmcDecodeOptions};
use crate::qq_auth::{self, QqSession};
use crate::uc;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ConvertConfig {
    pub format: String,
    pub quality: String,
    pub ffmpeg_bin: PathBuf,
    pub ffprobe_bin: PathBuf,
    pub lyrics_enabled: bool,
    pub online_cover_enabled: bool,
    pub lyric_threshold: f64,
    pub qmc_ekey_cache_path: Option<PathBuf>,
    pub kgg_keys_path: Option<PathBuf>,
    pub qmc_ekey_manual: Option<String>,
    pub qq_cookie_manual: Option<String>,
    pub qq_uin_manual: Option<String>,
    pub qq_guid_manual: Option<String>,
}

impl Default for ConvertConfig {
    fn default() -> Self {
        Self {
            format: "flac".to_string(),
            quality: "320k".to_string(),
            ffmpeg_bin: PathBuf::from("ffmpeg"),
            ffprobe_bin: PathBuf::from("ffprobe"),
            lyrics_enabled: true,
            online_cover_enabled: true,
            lyric_threshold: DEFAULT_THRESHOLD,
            qmc_ekey_cache_path: None,
            kgg_keys_path: None,
            qmc_ekey_manual: None,
            qq_cookie_manual: None,
            qq_uin_manual: None,
            qq_guid_manual: None,
        }
    }
}

pub const PLAIN_AUDIO_EXTS: &[&str] = &[".mp3", ".flac", ".wav", ".m4a", ".m4s", ".aac", ".ogg", ".opus"];

/// Shared session state across a batch so auto-detection scans run once.
#[derive(Default)]
pub struct SessionContext {
    pub qq_sessions: Option<Vec<QqSession>>,
    pub qq_working_idx: Option<usize>,
    pub kgg_keys: Option<BTreeMap<String, String>>,
    pub kgg_sources: Vec<String>,
}

impl SessionContext {
    fn ensure_qq_sessions(&mut self) -> Result<&[QqSession]> {
        if self.qq_sessions.is_none() {
            let cands = qq_auth::extract_session_candidates()?;
            self.qq_sessions = Some(cands);
        }
        Ok(self.qq_sessions.as_deref().unwrap())
    }

    fn ensure_kgg_keys(&mut self, extra_key_path: Option<&Path>, force_rescan: bool) -> &BTreeMap<String, String> {
        if self.kgg_keys.is_none() || force_rescan {
            let mut merged = self.kgg_keys.take().unwrap_or_default();
            if let Some(p) = extra_key_path {
                if p.exists() {
                    let loaded = kgg_keys::load_keys_file(p);
                    if !loaded.is_empty() {
                        self.kgg_sources.push(p.display().to_string());
                        merged.extend(loaded);
                    }
                }
            }
            let report: AutoScanReport = kgg_keys::auto_scan_keys();
            for p in report.matched_db_paths {
                let s = p.display().to_string();
                if !self.kgg_sources.contains(&s) {
                    self.kgg_sources.push(s);
                }
            }
            merged.extend(report.keys);
            if let Some(p) = extra_key_path {
                if !merged.is_empty() {
                    let _ = kgg_keys::save_keys_file(p, &merged);
                }
            }
            self.kgg_keys = Some(merged);
        }
        self.kgg_keys.as_ref().unwrap()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ConvertResult {
    pub input: String,
    pub output_path: String,
    pub format: String,
    pub duration_ms: u128,
    pub reencoded: bool,
    pub lyric_source: Option<String>,
    pub cover_source: Option<String>,
    pub warning: Option<String>,
    pub auth_source: Option<String>,
}

fn merge_tags_for_ffmetadata(
    existing: &BTreeMap<String, String>,
    explicit: &BTreeMap<String, String>,
    lrc: &str,
) -> BTreeMap<String, String> {
    let mut override_keys: BTreeSet<String> = explicit
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, _)| k.to_ascii_lowercase())
        .collect();
    override_keys.insert("lyrics".to_string());

    let mut merged = BTreeMap::new();
    for (k, v) in existing {
        if !v.is_empty() && !override_keys.contains(&k.to_ascii_lowercase()) {
            merged.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in explicit {
        if !v.is_empty() {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged.insert("lyrics".to_string(), lrc.to_string());
    merged
}

struct StagingGuard(PathBuf);
impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn replace_ext(path: &Path, new_ext: &str) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    parent.join(format!("{stem}.{new_ext}"))
}

fn maybe_companion_lrc(input_path: &Path) -> Option<String> {
    let lrc_path = replace_ext(input_path, "lrc");
    if lrc_path.exists() {
        if let Ok(text) = fs::read_to_string(&lrc_path) {
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    let krc_path = replace_ext(input_path, "krc");
    if krc_path.exists() {
        if let Ok(bytes) = fs::read(&krc_path) {
            if let Ok(Some(lrc)) = lyrics::decode_krc_to_lrc(&bytes) {
                return Some(lrc);
            }
        }
    }
    None
}

fn decode_qmc_with_auto_session(
    input_path: &Path,
    staging_dir: &Path,
    cfg: &ConvertConfig,
    ctx: &mut SessionContext,
) -> Result<(qmc::QmcDecodeResult, Option<String>)> {
    let cache_ref = cfg.qmc_ekey_cache_path.as_deref();
    let manual_ekey = cfg.qmc_ekey_manual.as_deref().filter(|s| !s.is_empty());
    let manual_cookie = cfg.qq_cookie_manual.as_deref().filter(|s| !s.is_empty());
    // Try cache-only / embedded / manual fallback first.
    let offline_res = qmc::decode_file(
        input_path,
        staging_dir,
        &QmcDecodeOptions {
            ekey: manual_ekey,
            qq_cookie: manual_cookie,
            qq_uin: cfg.qq_uin_manual.as_deref().filter(|s| !s.is_empty()),
            qq_guid: cfg.qq_guid_manual.as_deref().filter(|s| !s.is_empty()),
            ekey_cache_path: cache_ref,
        },
    );
    match offline_res {
        Ok(r) => {
            let src = if r.used_cache {
                Some("qmc_ekey_cache".to_string())
            } else if manual_cookie.is_some() && r.fetched_from_api {
                Some("manual_cookie".to_string())
            } else {
                Some("embedded".to_string())
            };
            return Ok((r, src));
        }
        Err(err) => {
            if manual_cookie.is_some() || !err.contains("requires a QQ Music Cookie") {
                return Err(err);
            }
        }
    }

    let cands = ctx.ensure_qq_sessions()?.to_vec();
    let mut order: Vec<usize> = Vec::new();
    if let Some(w) = ctx.qq_working_idx {
        if w < cands.len() {
            order.push(w);
        }
    }
    for i in 0..cands.len().min(6) {
        if !order.contains(&i) {
            order.push(i);
        }
    }

    let mut last_err = String::from("QQ Music auto-detected session failed to fetch ekey");
    for idx in order {
        let sess = &cands[idx];
        match qmc::decode_file(
            input_path,
            staging_dir,
            &QmcDecodeOptions {
                ekey: None,
                qq_cookie: Some(&sess.cookie),
                qq_uin: Some(&sess.uin),
                qq_guid: Some(&sess.guid),
                ekey_cache_path: cache_ref,
            },
        ) {
            Ok(r) => {
                ctx.qq_working_idx = Some(idx);
                return Ok((r, Some(sess.source.to_string())));
            }
            Err(e) => {
                let auth_retryable = e.contains("API rejected request") || e.contains("musicex ekey unavailable");
                last_err = e;
                if !auth_retryable {
                    break;
                }
            }
        }
    }
    Err(last_err)
}

pub fn convert_one(
    input_path: &Path,
    output_dir: &Path,
    cfg: &ConvertConfig,
    ctx: &mut SessionContext,
) -> Result<ConvertResult> {
    convert_one_with_progress(input_path, output_dir, cfg, ctx, None)
}

fn detect_input_ext_and_stem(path: &Path) -> (String, String) {
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if fname.len() > ".kgg.flac".len() && fname.to_ascii_lowercase().ends_with(".kgg.flac") {
        let stem = fname[..fname.len() - ".kgg.flac".len()].to_string();
        return (".kgg.flac".to_string(), stem);
    }
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    (ext, stem)
}

pub fn convert_one_with_progress(
    input_path: &Path,
    output_dir: &Path,
    cfg: &ConvertConfig,
    ctx: &mut SessionContext,
    on_progress: Option<&dyn Fn(&str, Option<f64>)>,
) -> Result<ConvertResult> {
    let started = Instant::now();
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let (ext, stem) = detect_input_ext_and_stem(input_path);
    let final_audio = output_dir.join(format!("{stem}.{}", cfg.format));

    // Plain audio fast path (incl. .m4s -> .m4a lossless remux).
    if PLAIN_AUDIO_EXTS.contains(&ext.as_str()) {
        if let Some(cb) = on_progress {
            cb("encode", Some(10.0));
        }
        let same_format = ext.trim_start_matches('.') == cfg.format;
        if !same_format && !matches!(
            cfg.format.as_str(), "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus"
        ) {
            return Err(format!("Unsupported output format: {}", cfg.format));
        }
        let remux = ext == ".m4s" && cfg.format == "m4a";
        let reencoded = !same_format && !remux;
        let same_file = same_format && (input_path == final_audio || matches!(
            (input_path.canonicalize(), final_audio.canonicalize()),
            (Ok(src), Ok(dst)) if src == dst
        ));
        if same_file {
            if !input_path.is_file() {
                return Err(format!("Input is not a file: {}", input_path.display()));
            }
        } else {
            if final_audio.try_exists().map_err(|e| e.to_string())? {
                return Err(format!("Output already exists: {}", final_audio.display()));
            }
            // Only write inside an exclusively created directory on the destination volume.
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let stage = output_dir.join(format!(".oc-plain-{}-{id}", std::process::id()));
            fs::create_dir(&stage).map_err(|e| format!("Cannot stage output: {e}"))?;
            let _guard = StagingGuard(stage.clone());
            let staged = stage.join(format!("audio.{}", cfg.format));
            if same_format {
                let mut src = fs::File::open(input_path).map_err(|e| e.to_string())?;
                let mut dst = fs::File::create_new(&staged).map_err(|e| e.to_string())?;
                std::io::copy(&mut src, &mut dst).map_err(|e| e.to_string())?;
                dst.sync_all().map_err(|e| e.to_string())?;
            } else {
                ffmpeg::run(&ffmpeg::RunOptions {
                    ffmpeg_bin: &cfg.ffmpeg_bin,
                    input_path,
                    output_path: &staged,
                    format: &cfg.format,
                    quality: &cfg.quality,
                    copy_audio: remux,
                    cover_path: None,
                    metadata: &BTreeMap::new(),
                    metadata_file: None,
                })?;
            }
            // Unlike rename, a hard link never replaces a concurrently created destination.
            // Fail closed on filesystems without hard links.
            fs::hard_link(&staged, &final_audio).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    format!("Output already exists: {}", final_audio.display())
                } else {
                    format!(
                        "Cannot publish {}: {e}. Choose a writable volume supporting hard links.",
                        final_audio.display()
                    )
                }
            })?;
        }
        if let Some(cb) = on_progress {
            cb("done", Some(100.0));
        }
        return Ok(ConvertResult {
            input: input_path.display().to_string(),
            output_path: final_audio.display().to_string(),
            format: cfg.format.clone(),
            duration_ms: started.elapsed().as_millis(),
            reencoded,
            lyric_source: None,
            cover_source: None,
            warning: None,
            auth_source: None,
        });
    }

    let staging_dir = output_dir.join(format!(
        ".oc-job-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&staging_dir).map_err(|e| e.to_string())?;
    let _staging_guard = StagingGuard(staging_dir.clone());

    if let Some(cb) = on_progress {
        cb("decrypt", None);
    }

    let (decrypted_path, decrypted_ext, explicit_tags, mut cover_path, music_id, auth_source, mut cover_source): (
        PathBuf,
        String,
        BTreeMap<String, String>,
        Option<PathBuf>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = match ext.as_str() {
        ".ncm" => {
            let r = ncm::decode_file(input_path, &staging_dir, true)?;
            let cs = if r.cover_path.is_some() { Some("embedded".to_string()) } else { None };
            (r.output_path, r.format, r.tags, r.cover_path, r.music_id, None, cs)
        }
        ".qmc0" | ".qmc3" | ".qmc4" | ".qmc6" | ".qmc8" | ".qmcflac" | ".qmcogg" => {
            let r = qmc::decode_v1_file(input_path, &staging_dir)?;
            (r.output_path, r.format, BTreeMap::new(), None, None, None, None)
        }
        ".mflac" | ".mflac0" | ".mflac2" | ".mflac4" | ".mgg" | ".mgg1" | ".mgg2" | ".mgg4"
        | ".mggl" | ".bkc" | ".bkcmp3" | ".bkcflac" | ".bkcogg" | ".bkcm4a" | ".bkcwav"
        | ".bkcwma" | ".bkcape" => {
            let (r, src) = decode_qmc_with_auto_session(input_path, &staging_dir, cfg, ctx)?;
            (r.output_path, r.format, BTreeMap::new(), None, None, src, None)
        }
        ".kgg" | ".kgg.flac" => {
            let keys = ctx.ensure_kgg_keys(cfg.kgg_keys_path.as_deref(), false).clone();
            let r = match kgg::decode_file(input_path, &staging_dir, &keys) {
                Ok(ok) => ok,
                Err(first_err) if first_err.contains("Missing KGG key") || first_err.contains("No KGG keys") => {
                    let rescanned = ctx.ensure_kgg_keys(cfg.kgg_keys_path.as_deref(), true).clone();
                    if rescanned.len() > keys.len() {
                        kgg::decode_file(input_path, &staging_dir, &rescanned)?
                    } else {
                        return Err(first_err);
                    }
                }
                Err(e) => return Err(e),
            };
            let src = if ctx.kgg_sources.is_empty() {
                None
            } else {
                Some("kugou_local_db".to_string())
            };
            (r.output_path, r.format, BTreeMap::new(), None, None, src, None)
        }
        ".uc" => {
            let r = uc::decode_file(input_path, &staging_dir)?;
            (r.output_path, r.format, BTreeMap::new(), None, r.song_id, None, None)
        }
        ".kwm" => {
            let r = kwm::decode_file(input_path, &staging_dir)?;
            (r.output_path, r.format, BTreeMap::new(), None, None, None, None)
        }
        ".kgm" | ".kgma" | ".vpr" => {
            let r = kgm::decode_file(input_path, &staging_dir)?;
            (r.output_path, r.format, BTreeMap::new(), None, None, None, None)
        }
        other => {
            return Err(format!("暂不支持该格式 ({other})"));
        }
    };

    if let Some(cb) = on_progress {
        cb("encode", Some(15.0));
    }

    let filename = input_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let duration_sec = ffmpeg::probe_duration(&cfg.ffprobe_bin, &decrypted_path);
    let title_opt = explicit_tags.get("title").map(String::as_str);
    let artist_opt = explicit_tags.get("artist").map(String::as_str);
    let query = lyrics::build_query(title_opt, artist_opt, &filename, duration_sec);

    let mut lrc: Option<String> = None;
    let mut lyric_source: Option<String> = None;
    if cfg.lyrics_enabled {
        if let Some(ref mid) = music_id {
            if let Some(hit) = lyrics::find_netease_local_lrc(mid) {
                lrc = Some(hit);
                lyric_source = Some("netease_local".to_string());
            } else if let Some(hit) = lyrics::fetch_netease_lyric(mid) {
                lrc = Some(hit);
                lyric_source = Some("netease_api".to_string());
            }
        }
        if lrc.is_none() {
            if let Some(hit) = maybe_companion_lrc(input_path) {
                lrc = Some(hit);
                lyric_source = Some("companion".to_string());
            }
        }
        if lrc.is_none() {
            if let Some((hit, src)) = lyrics::resolve_multi_source_lyric(&query, cfg.lyric_threshold) {
                lrc = Some(hit);
                lyric_source = Some(src.to_string());
            }
        }
    }

    if cover_path.is_none() && cfg.online_cover_enabled && ffmpeg::is_cover_capable(&cfg.format) {
        let dest_base = staging_dir.join("online-cover");
        if let Some((cp, src)) = lyrics::resolve_multi_source_cover(music_id.as_deref(), &query, &dest_base, cfg.lyric_threshold) {
            cover_path = Some(cp);
            cover_source = Some(src.to_string());
        }
    }

    let meta_file_path = if let Some(ref lrc_text) = lrc {
        if ffmpeg::is_embed_lyrics_format(&cfg.format) {
            let existing = ffmpeg::probe_tags(&cfg.ffprobe_bin, &decrypted_path);
            let merged = merge_tags_for_ffmetadata(&existing, &explicit_tags, lrc_text);
            let mf = staging_dir.join("meta.ffmetadata");
            ffmpeg::write_ffmetadata(&mf, &merged).ok().map(|_| mf)
        } else {
            None
        }
    } else {
        None
    };

    let reencoded;
    if decrypted_ext == cfg.format {
        if explicit_tags.is_empty() && cover_path.is_none() && meta_file_path.is_none() {
            if final_audio.exists() {
                let _ = fs::remove_file(&final_audio);
            }
            fs::rename(&decrypted_path, &final_audio).map_err(|e| e.to_string())?;
        } else {
            let tagged = staging_dir.join(format!("{stem}.tagged.{}", cfg.format));
            ffmpeg::run(&ffmpeg::RunOptions {
                ffmpeg_bin: &cfg.ffmpeg_bin,
                input_path: &decrypted_path,
                output_path: &tagged,
                format: &cfg.format,
                quality: &cfg.quality,
                copy_audio: true,
                cover_path: cover_path.as_deref(),
                metadata: &explicit_tags,
                metadata_file: meta_file_path.as_deref(),
            })?;
            if final_audio.exists() {
                let _ = fs::remove_file(&final_audio);
            }
            fs::rename(&tagged, &final_audio).map_err(|e| e.to_string())?;
        }
        reencoded = false;
    } else {
        let out_staged = staging_dir.join(format!("{stem}.converted.{}", cfg.format));
        ffmpeg::run(&ffmpeg::RunOptions {
            ffmpeg_bin: &cfg.ffmpeg_bin,
            input_path: &decrypted_path,
            output_path: &out_staged,
            format: &cfg.format,
            quality: &cfg.quality,
            copy_audio: false,
            cover_path: cover_path.as_deref(),
            metadata: &explicit_tags,
            metadata_file: meta_file_path.as_deref(),
        })?;
        if final_audio.exists() {
            let _ = fs::remove_file(&final_audio);
        }
        fs::rename(&out_staged, &final_audio).map_err(|e| e.to_string())?;
        reencoded = true;
    }

    if let Some(ref lrc_text) = lrc {
        let lrc_out = output_dir.join(format!("{stem}.lrc"));
        let _ = fs::write(&lrc_out, lrc_text);
    }

    let warning = if cfg.format == "flac" {
        ffmpeg::verify_flac_full_decode(&cfg.ffmpeg_bin, &final_audio).err()
    } else {
        None
    };

    if let Some(cb) = on_progress {
        cb("done", Some(100.0));
    }

    Ok(ConvertResult {
        input: input_path.display().to_string(),
        output_path: final_audio.display().to_string(),
        format: cfg.format.clone(),
        duration_ms: started.elapsed().as_millis(),
        reencoded,
        lyric_source,
        cover_source,
        warning,
        auth_source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_input_ext_and_stem_handles_compound_kgg_flac() {
        assert_eq!(
            detect_input_ext_and_stem(Path::new("/tmp/song.kgg.flac")),
            (".kgg.flac".to_string(), "song".to_string())
        );
        assert_eq!(
            detect_input_ext_and_stem(Path::new("/tmp/Track.KGG.FLAC")),
            (".kgg.flac".to_string(), "Track".to_string())
        );
        #[cfg(windows)]
        assert_eq!(
            detect_input_ext_and_stem(Path::new("C:\\music\\Track.KGG.FLAC")),
            (".kgg.flac".to_string(), "Track".to_string())
        );
        assert_eq!(
            detect_input_ext_and_stem(Path::new("/tmp/song.flac")),
            (".flac".to_string(), "song".to_string())
        );
        assert_eq!(
            detect_input_ext_and_stem(Path::new("/tmp/a.b.qmc0")),
            (".qmc0".to_string(), "a.b".to_string())
        );
    }

    #[test]
    fn merge_tags_preserves_probed_and_overrides_case_insensitively() {
        let mut existing = BTreeMap::new();
        existing.insert("TITLE".to_string(), "Probed Title".to_string());
        existing.insert("ARTIST".to_string(), "Probed Artist".to_string());
        existing.insert("ALBUM".to_string(), "Probed Album".to_string());
        existing.insert("LYRICS".to_string(), "Old".to_string());

        let mut explicit = BTreeMap::new();
        explicit.insert("title".to_string(), "Decoder Title".to_string());
        explicit.insert("artist".to_string(), String::new());

        let merged = merge_tags_for_ffmetadata(&existing, &explicit, "[00:00.00]New");
        assert_eq!(merged.get("title").map(String::as_str), Some("Decoder Title"));
        assert!(!merged.contains_key("TITLE"));
        assert_eq!(merged.get("ARTIST").map(String::as_str), Some("Probed Artist"));
        assert_eq!(merged.get("ALBUM").map(String::as_str), Some("Probed Album"));
        assert_eq!(merged.get("lyrics").map(String::as_str), Some("[00:00.00]New"));
        assert!(!merged.contains_key("LYRICS"));
    }
}

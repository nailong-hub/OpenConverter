//! Hardened single-video online audio resolver & converter powered by a local `yt-dlp` executable
//! and single-pass `ffmpeg` transcoding.
//!
//! Security & compliance boundary:
//! - Production entry points accept ONLY public, standard HTTPS single-video URLs for YouTube and
//!   Bilibili. Playlists, live streams, shorteners, non-HTTPS schemes, `file://`, loopback/private
//!   addresses, and arbitrary hosts are rejected.
//! - Never reads cookies, browser stores, `.netrc`, or any user credentials; never enables plugins,
//!   external JS runtimes, remote components, challenge solvers, proxies, geo/DRM bypasses, or
//!   self-updates.
//! - Resolves `yt-dlp` / `ffmpeg` / `ffprobe` only from an explicit absolute path or absolute
//!   `PATH` entries (never searches CWD; rejects shell scripts on Windows).
//! - Spawns children directly without a shell, with `CREATE_NO_WINDOW` on Windows, null stdin,
//!   UTF-8 output, `--` argument terminator, parallel bounded stdout/stderr readers, explicit
//!   timeouts, and process-tree termination on cancel/timeout.
//! - Always runs backend metadata validation before downloading (never relies solely on frontend
//!   pre-checks), downloads into an exclusive per-job temporary directory, reads the exact
//!   artifact path from `--print-to-file`, validates containment/non-symlink/plain-media
//!   properties, transcodes ONCE with FFmpeg into an exclusive staging directory on the output
//!   volume, and publishes via atomic no-replace `hard_link`. All temporary/staging directories
//!   are cleaned on every exit.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
pub const DEFAULT_STATUS_TIMEOUT: Duration = Duration::from_secs(10);
#[allow(dead_code)]
pub const DEFAULT_RESOLVE_TIMEOUT: Duration = Duration::from_secs(30);
#[allow(dead_code)]
pub const DEFAULT_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
#[allow(dead_code)]
pub const DEFAULT_TRANSCODE_TIMEOUT: Duration = Duration::from_secs(600);

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_URL_LEN: usize = 2048;
const MAX_STEM_CHARS: usize = 120;
const MAX_STEM_BYTES: usize = 180;
const MAX_VIDEO_DURATION_SECS: f64 = 6.0 * 3600.0;
const MAX_STATUS_STDOUT_BYTES: usize = 4 * 1024;
const MAX_RESOLVE_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_STREAM_STDOUT_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const MAX_STREAM_LINE_BYTES: usize = 8 * 1024;
const MAX_STDERR_RETAIN_BYTES: usize = 256 * 1024;
const MAX_ARTIFACT_RECORD_BYTES: u64 = 16 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(25);
const YTDLP_PROGRESS_PREFIX: &str = "OC_PROG|";
const YTDLP_PROGRESS_TEMPLATE: &str = "download:OC_PROG|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s";
const YTDLP_AUDIO_FORMAT_SELECTOR: &str = "bestaudio[protocol^=http][protocol!=m3u8][protocol!=m3u8_native][protocol!=http_dash_segments]/best[protocol^=http][protocol!=m3u8][protocol!=m3u8_native][protocol!=http_dash_segments]";

const ALLOWED_OUTPUT_FORMATS: &[&str] = &["mp3", "flac", "wav", "m4a", "aac", "ogg", "opus"];

const ALLOWED_DOWNLOAD_MEDIA_EXTS: &[&str] = &[
    "wav", "mp3", "flac", "m4a", "m4s", "aac", "ogg", "opus", "webm", "mp4", "mkv", "mka", "mp2",
    "wma", "mov", "3gp",
];

const REJECTED_PROTECTED_OR_UNSAFE_EXTS: &[&str] = &[
    "ncm", "qmc0", "qmc3", "qmc4", "qmc6", "qmc8", "qmcflac", "qmcogg", "mflac", "mflac0",
    "mflac2", "mflac4", "mgg", "mgg1", "mgg2", "mgg4", "mggl", "bkc", "bkcmp3", "bkcflac",
    "bkcogg", "bkcm4a", "bkcwav", "bkcwma", "bkcape", "kgm", "kgma", "vpr", "kwm", "kgg", "uc",
    "m3u", "m3u8", "mpd", "html", "htm", "txt", "json", "xml", "exe", "bat", "cmd", "ps1", "sh",
    "dll", "so", "dylib", "part", "ytdl",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Youtube,
    Bilibili,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum YtdlpSource {
    Bundled,
    Config,
    Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundledYtdlp {
    pub path: PathBuf,
    pub expected_sha256: String,
    pub expected_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtdlpStatus {
    pub ok: bool,
    pub bin: Option<String>,
    pub source: Option<YtdlpSource>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalVideoUrl {
    pub platform: Platform,
    pub video_id: String,
    pub bvid: Option<String>,
    pub page: u32,
    pub canonical_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPage {
    pub page: u32,
    pub part: String,
    pub duration_sec: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLink {
    pub platform: Platform,
    pub url: String,
    pub title: String,
    pub bvid: Option<String>,
    pub pages: Vec<ResolvedPage>,
}

#[derive(Debug, Clone)]
pub struct ResolveOptions {
    pub ytdlp_path: Option<PathBuf>,
    pub bundled_ytdlp: Vec<BundledYtdlp>,
    pub timeout: Duration,
}

impl Default for ResolveOptions {
    fn default() -> Self {
        Self {
            ytdlp_path: None,
            bundled_ytdlp: Vec::new(),
            timeout: DEFAULT_RESOLVE_TIMEOUT,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OnlineConvertRequest {
    pub url: String,
    pub preferred_title: Option<String>,
    pub output_dir: PathBuf,
    pub format: String,
    pub quality: String,
    pub ytdlp_path: Option<PathBuf>,
    pub bundled_ytdlp: Vec<BundledYtdlp>,
    pub ffmpeg_bin: PathBuf,
    pub ffprobe_bin: Option<PathBuf>,
    pub download_timeout: Duration,
    pub transcode_timeout: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlineStage {
    Download,
    Encode,
}

impl OnlineStage {
    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Encode => "encode",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnlineProgress {
    pub stage: OnlineStage,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineConvertResult {
    pub canonical_url: String,
    pub platform: Platform,
    pub output_path: PathBuf,
    pub format: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OnlineErrorCode {
    Cancelled,
    Timeout,
    ComponentMissing,
    BundledIntegrityFailed,
    UnsupportedUrl,
    LiveNotSupported,
    PlaylistNotSupported,
    AuthOrRestricted,
    DrmNotSupported,
    NotFound,
    NetworkError,
    OutputExists,
    InvalidArtifact,
    OutputLimitExceeded,
    TranscodeFailed,
    ProcessFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineAudioError {
    pub code: OnlineErrorCode,
    pub message: String,
}

impl OnlineAudioError {
    pub fn new(code: OnlineErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    #[allow(dead_code)]
    pub fn is_cancelled(&self) -> bool {
        self.code == OnlineErrorCode::Cancelled
    }

    #[allow(dead_code)]
    pub fn frontend_code(&self) -> &'static str {
        match self.code {
            OnlineErrorCode::Cancelled => "cancelled",
            OnlineErrorCode::Timeout | OnlineErrorCode::NetworkError => "network_error",
            OnlineErrorCode::ComponentMissing | OnlineErrorCode::BundledIntegrityFailed => {
                "component_missing"
            }
            OnlineErrorCode::UnsupportedUrl
            | OnlineErrorCode::LiveNotSupported
            | OnlineErrorCode::PlaylistNotSupported
            | OnlineErrorCode::DrmNotSupported => "unsupported_format",
            OnlineErrorCode::AuthOrRestricted => "auth_required",
            OnlineErrorCode::NotFound | OnlineErrorCode::InvalidArtifact => "corrupt_file",
            OnlineErrorCode::OutputExists => "output_exists",
            OnlineErrorCode::TranscodeFailed => "ffmpeg_error",
            OnlineErrorCode::OutputLimitExceeded | OnlineErrorCode::ProcessFailed => "unknown",
        }
    }
}

impl fmt::Display for OnlineAudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OnlineAudioError {}

// Production builds contain ONLY the validated YouTube/Bilibili HTTPS single-video target.
// The `TestLoopback` variant exists solely under `#[cfg(test)]` and is never compiled into
// production binaries.
#[derive(Debug, Clone)]
enum ValidatedTarget {
    Production(CanonicalVideoUrl),
    #[cfg(test)]
    TestLoopback {
        url: String,
        fallback_stem: String,
    },
}

impl ValidatedTarget {
    fn url(&self) -> &str {
        match self {
            Self::Production(c) => &c.canonical_url,
            #[cfg(test)]
            Self::TestLoopback { url, .. } => url,
        }
    }

    fn platform(&self) -> Platform {
        match self {
            Self::Production(c) => c.platform,
            #[cfg(test)]
            Self::TestLoopback { .. } => Platform::Youtube,
        }
    }

    fn bvid(&self) -> Option<&str> {
        match self {
            Self::Production(c) => c.bvid.as_deref(),
            #[cfg(test)]
            Self::TestLoopback { .. } => None,
        }
    }

    fn page(&self) -> u32 {
        match self {
            Self::Production(c) => c.page,
            #[cfg(test)]
            Self::TestLoopback { .. } => 1,
        }
    }

    fn fallback_stem(&self) -> &str {
        match self {
            Self::Production(c) => &c.video_id,
            #[cfg(test)]
            Self::TestLoopback { fallback_stem, .. } => fallback_stem,
        }
    }
}

// ---------- URL validation & canonicalization ----------

fn is_valid_youtube_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn canonicalize_bvid(raw: &str) -> Option<String> {
    if raw.len() != 12 {
        return None;
    }
    let bytes = raw.as_bytes();
    if !(bytes[0].eq_ignore_ascii_case(&b'b') && bytes[1].eq_ignore_ascii_case(&b'v')) {
        return None;
    }
    if !bytes[2..].iter().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("BV{}", &raw[2..]))
}

fn parse_query_params(query: &str) -> Vec<(&str, &str)> {
    let mut pairs = Vec::new();
    for segment in query.split('&') {
        if segment.is_empty() {
            continue;
        }
        let (k, v) = match segment.split_once('=') {
            Some((k, v)) => (k, v),
            None => (segment, ""),
        };
        if !k.is_empty() {
            pairs.push((k, v));
        }
    }
    pairs
}

fn contains_encoded_path_trick(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("..")
        || lower.contains('\\')
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%2e")
        || lower.contains("%00")
}

/// Strictly parse and canonicalize a public single-video YouTube or Bilibili HTTPS URL.
///
/// Rejects non-HTTPS schemes, `file://`, loopback/private/arbitrary hosts, userinfo, non-default
/// ports, shorteners (`b23.tv`), playlists (`list=`, `/playlist`, `/list/`), and live streams.
pub fn parse_and_validate_url(raw: &str) -> Result<CanonicalVideoUrl, OnlineAudioError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "请输入有效的公开单视频 HTTPS 链接",
        ));
    }
    if trimmed.len() > MAX_URL_LEN
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "链接格式无效：包含非法字符或超长",
        ));
    }

    let Some(prefix) = trimmed.get(..8) else {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "仅支持标准 HTTPS 公开单视频链接（YouTube / Bilibili）",
        ));
    };
    if !prefix.eq_ignore_ascii_case("https://") {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "仅支持标准 HTTPS 公开单视频链接（拒绝 HTTP、本地文件及其他协议）",
        ));
    }
    let after_scheme = &trimmed[8..];
    let without_frag = after_scheme.split('#').next().unwrap_or(after_scheme);
    let split_idx = without_frag
        .find(|c| c == '/' || c == '?')
        .unwrap_or(without_frag.len());
    let authority = &without_frag[..split_idx];
    let rest = &without_frag[split_idx..];

    if authority.is_empty()
        || authority.contains('@')
        || authority.contains(':')
        || authority.contains('[')
        || authority.contains(']')
        || authority.contains('\\')
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "链接域名无效：不允许自定义端口、用户信息或 IP 地址",
        ));
    }

    let host = authority.to_ascii_lowercase();
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };

    if contains_encoded_path_trick(path) || query.is_some_and(|q| q.contains('\\')) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "链接路径包含非法转义或遍历字符",
        ));
    }

    let params = query.map(parse_query_params).unwrap_or_default();
    let has_playlist_param = params.iter().any(|(k, v)| {
        (k.eq_ignore_ascii_case("list") || k.eq_ignore_ascii_case("playlist")) && !v.is_empty()
    });

    if host == "live.bilibili.com" {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::LiveNotSupported,
            "暂不支持 Bilibili 直播链接，请提供公开单视频链接",
        ));
    }

    match host.as_str() {
        "www.youtube.com" | "youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            let trimmed_path = path.trim_end_matches('/');
            if trimmed_path.eq_ignore_ascii_case("/playlist") {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::PlaylistNotSupported,
                    "暂不支持 YouTube 播放列表，请提供单个公开视频链接",
                ));
            }
            if trimmed_path.eq_ignore_ascii_case("/live")
                || trimmed_path
                    .get(..6)
                    .is_some_and(|p| p.eq_ignore_ascii_case("/live/"))
            {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::LiveNotSupported,
                    "暂不支持 YouTube 直播链接，请提供单个公开点播视频链接",
                ));
            }
            if has_playlist_param {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::PlaylistNotSupported,
                    "暂不支持含播放列表参数的链接（list=），请提供单个公开视频链接",
                ));
            }

            if trimmed_path == "/watch" {
                let mut found_v: Option<&str> = None;
                for (k, v) in &params {
                    if *k == "v" {
                        if let Some(prev) = found_v {
                            if prev != *v {
                                return Err(OnlineAudioError::new(
                                    OnlineErrorCode::UnsupportedUrl,
                                    "YouTube 链接包含冲突的视频 ID 参数",
                                ));
                            }
                        }
                        found_v = Some(*v);
                    }
                }
                let Some(video_id) = found_v.filter(|id| is_valid_youtube_id(id)) else {
                    return Err(OnlineAudioError::new(
                        OnlineErrorCode::UnsupportedUrl,
                        "无效的 YouTube 单视频链接（缺少合法的 v 视频 ID）",
                    ));
                };
                return Ok(CanonicalVideoUrl {
                    platform: Platform::Youtube,
                    video_id: video_id.to_string(),
                    bvid: None,
                    page: 1,
                    canonical_url: format!("https://www.youtube.com/watch?v={video_id}"),
                });
            }

            if let Some(id) = trimmed_path.strip_prefix("/shorts/") {
                if !id.contains('/') && is_valid_youtube_id(id) {
                    return Ok(CanonicalVideoUrl {
                        platform: Platform::Youtube,
                        video_id: id.to_string(),
                        bvid: None,
                        page: 1,
                        canonical_url: format!("https://www.youtube.com/watch?v={id}"),
                    });
                }
            }

            Err(OnlineAudioError::new(
                OnlineErrorCode::UnsupportedUrl,
                "仅支持标准 YouTube 单视频链接（/watch?v=...、/shorts/... 或 youtu.be/...）",
            ))
        }
        "youtu.be" => {
            if has_playlist_param {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::PlaylistNotSupported,
                    "暂不支持含播放列表参数的链接（list=），请提供单个公开视频链接",
                ));
            }
            let trimmed_path = path.trim_end_matches('/');
            let Some(id) = trimmed_path.strip_prefix('/') else {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "无效的 youtu.be 单视频链接",
                ));
            };
            if id.contains('/') || !is_valid_youtube_id(id) {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "无效的 youtu.be 单视频 ID",
                ));
            }
            Ok(CanonicalVideoUrl {
                platform: Platform::Youtube,
                video_id: id.to_string(),
                bvid: None,
                page: 1,
                canonical_url: format!("https://www.youtube.com/watch?v={id}"),
            })
        }
        "www.bilibili.com" | "bilibili.com" | "m.bilibili.com" => {
            let trimmed_path = path.trim_end_matches('/');
            if trimmed_path.starts_with("/list/")
                || trimmed_path == "/list"
                || trimmed_path.starts_with("/medialist/")
                || has_playlist_param
            {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::PlaylistNotSupported,
                    "暂不支持 Bilibili 播单/合集链接，请提供单个公开视频 BV 链接",
                ));
            }
            let Some(raw_bvid) = trimmed_path.strip_prefix("/video/") else {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "仅支持标准 Bilibili 公开单视频链接（https://www.bilibili.com/video/BV...）",
                ));
            };
            if raw_bvid.contains('/') {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "无效的 Bilibili 单视频路径",
                ));
            }
            let Some(bvid) = canonicalize_bvid(raw_bvid) else {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "无效的 Bilibili BV 号（需要标准 12 位 BV 编号）",
                ));
            };

            let mut explicit_page: Option<u32> = None;
            for (k, v) in &params {
                if *k == "p" {
                    if !v.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(OnlineAudioError::new(
                            OnlineErrorCode::UnsupportedUrl,
                            "无效的 Bilibili 分P参数 p",
                        ));
                    }
                    let parsed = v.parse::<u32>().ok().filter(|&n| (1..=999).contains(&n));
                    let Some(p) = parsed else {
                        return Err(OnlineAudioError::new(
                            OnlineErrorCode::UnsupportedUrl,
                            "Bilibili 分P参数 p 超出允许范围（1-999）",
                        ));
                    };
                    if explicit_page.is_some_and(|previous| previous != p) {
                        return Err(OnlineAudioError::new(
                            OnlineErrorCode::UnsupportedUrl,
                            "Bilibili 链接包含冲突的分P参数",
                        ));
                    }
                    explicit_page = Some(p);
                }
            }
            let page = explicit_page.unwrap_or(1);
            // Explicit P1 is meaningful: some multipart videos otherwise resolve as a list.
            let canonical_url = if explicit_page.is_none() {
                format!("https://www.bilibili.com/video/{bvid}")
            } else {
                format!("https://www.bilibili.com/video/{bvid}?p={page}")
            };

            Ok(CanonicalVideoUrl {
                platform: Platform::Bilibili,
                video_id: bvid.clone(),
                bvid: Some(bvid),
                page,
                canonical_url,
            })
        }
        _ => Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "仅支持 YouTube 与 Bilibili 的标准 HTTPS 公开单视频链接（不支持短链、直播、列表、本机或其它站点）",
        )),
    }
}

// ---------- Safe filename & log/title sanitization ----------

fn is_reserved_dos_name(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem);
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

fn is_bidi_or_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c as u32,
            0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF
        )
}

/// Strip query strings (`?...`) from any `http://` or `https://` URLs embedded in titles or error
/// logs so query parameters are never leaked into filenames, UI titles, or diagnostics.
fn redact_url_query_params(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        let next_pos = match (lower.find("https://"), lower.find("http://")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(pos) = next_pos else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let token_end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}')
            })
            .unwrap_or(after.len());
        let token = &after[..token_end];
        if let Some(q_idx) = token.find('?') {
            out.push_str(&token[..q_idx]);
        } else {
            out.push_str(token);
        }
        rest = &after[token_end..];
    }
    out
}

fn sanitize_single_stem_candidate(raw: &str) -> String {
    let redacted = redact_url_query_params(raw);
    let mut replaced = String::with_capacity(redacted.len().min(256));
    let mut prev_space = false;
    for ch in redacted.chars() {
        let mapped = if is_bidi_or_control(ch)
            || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        {
            '_'
        } else if ch.is_whitespace() {
            ' '
        } else {
            ch
        };
        if mapped == ' ' {
            if !prev_space {
                replaced.push(' ');
                prev_space = true;
            }
        } else {
            replaced.push(mapped);
            prev_space = false;
        }
    }

    let trimmed = replaced.trim_matches(|c: char| c == ' ' || c == '.');
    let mut truncated = String::new();
    let mut chars_count = 0usize;
    for ch in trimmed.chars() {
        if chars_count >= MAX_STEM_CHARS || truncated.len() + ch.len_utf8() > MAX_STEM_BYTES {
            break;
        }
        truncated.push(ch);
        chars_count += 1;
    }
    let cleaned = truncated.trim_matches(|c: char| c == ' ' || c == '.');
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." || cleaned.chars().all(|c| c == '_')
    {
        return String::new();
    }
    if is_reserved_dos_name(cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned.to_string()
    }
}

/// Sanitize an untrusted video title into a single-component, cross-platform safe filename stem.
/// Never trusts title strings as paths; guarantees a single normal filename component.
pub fn sanitize_output_stem(raw: &str, fallback: &str) -> String {
    let primary = sanitize_single_stem_candidate(raw);
    if !primary.is_empty() {
        return primary;
    }
    let secondary = sanitize_single_stem_candidate(fallback);
    if !secondary.is_empty() {
        return secondary;
    }
    "online-audio".to_string()
}

fn append_page_suffix(stem: String, page: u32) -> String {
    let suffix = format!(" - P{page}");
    if stem.ends_with(&suffix)
        && stem.len() <= MAX_STEM_BYTES
        && stem.chars().count() <= MAX_STEM_CHARS
    {
        return stem;
    }
    let base = stem.strip_suffix(&suffix).unwrap_or(&stem);
    let mut end = 0;
    for (idx, ch) in base.char_indices().take(MAX_STEM_CHARS - suffix.len()) {
        if idx + ch.len_utf8() > MAX_STEM_BYTES - suffix.len() {
            break;
        }
        end = idx + ch.len_utf8();
    }
    format!("{}{suffix}", base[..end].trim_end_matches([' ', '.']))
}

fn ensure_single_filename_component(file_name: &str) -> Result<(), OnlineAudioError> {
    if file_name.is_empty() || file_name.contains('\0') {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "生成的输出文件名无效",
        ));
    }
    let mut comps = Path::new(file_name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "输出文件名校验失败：包含非法路径组件",
        )),
    }
}

// ---------- Executable resolution (strictly NO CWD search) ----------

fn path_has_nul(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().any(|u| u == 0)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().contains(&0)
    }
}

fn is_usable_executable(path: &Path) -> bool {
    if path.as_os_str().is_empty() || path_has_nul(path) {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
}

fn is_local_non_network_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.contains("://") {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if matches!(raw.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..]) {
            // Allow only local verbatim disk paths (`\\?\C:\...`); reject UNC, mixed-slash UNC, & device paths.
            let is_verbatim_disk = matches!(
                path.components().next(),
                Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::VerbatimDisk(_))
            );
            if !is_verbatim_disk {
                return false;
            }
        }
        let drive = match path.components().next() {
            Some(Component::Prefix(p)) => match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => d,
                _ => return false,
            },
            _ => return false,
        };
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
        }
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_FIXED: u32 = 3;
        let root_utf16: [u16; 4] = [drive as u16, b':' as u16, b'\\' as u16, 0];
        // SAFETY: `root_utf16` is a NUL-terminated 3-char Windows drive root (`X:\`).
        let drive_type = unsafe { GetDriveTypeW(root_utf16.as_ptr()) };
        matches!(drive_type, DRIVE_REMOVABLE | DRIVE_FIXED)
    }
    #[cfg(not(windows))]
    {
        !raw.starts_with("//")
    }
}

fn has_exact_expected_filename(path: &Path, expected_names: &[&str]) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    #[cfg(windows)]
    {
        expected_names
            .iter()
            .any(|exp| name.eq_ignore_ascii_case(exp))
    }
    #[cfg(not(windows))]
    {
        expected_names.contains(&name)
    }
}

fn validate_strict_executable(path: &Path, expected_names: &[&str]) -> Option<PathBuf> {
    if path.as_os_str().is_empty()
        || path_has_nul(path)
        || !path.is_absolute()
        || !is_local_non_network_path(path)
        || !has_exact_expected_filename(path, expected_names)
        || !is_usable_executable(path)
    {
        return None;
    }
    let canon = fs::canonicalize(path).ok()?;
    if !is_local_non_network_path(&canon)
        || !has_exact_expected_filename(&canon, expected_names)
        || !is_usable_executable(&canon)
    {
        return None;
    }
    Some(strip_windows_verbatim_for_tool(&canon))
}

fn search_absolute_path_env(names: &[&str], path_env: Option<&OsStr>) -> Option<PathBuf> {
    let raw_path = path_env?;
    for dir in std::env::split_paths(raw_path) {
        // Strictly ignore empty entries, `.`, relative dirs, and network/UNC dirs.
        if dir.as_os_str().is_empty() || !dir.is_absolute() || !is_local_non_network_path(&dir) {
            continue;
        }
        for name in names {
            let candidate = dir.join(name);
            if let Some(valid) = validate_strict_executable(&candidate, names) {
                return Some(valid);
            }
        }
    }
    None
}

fn ytdlp_candidate_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["yt-dlp.exe"]
    }
    #[cfg(not(windows))]
    {
        &["yt-dlp"]
    }
}

fn sha256_file(path: &Path) -> Result<String, OnlineAudioError> {
    let mut file = fs::File::open(path).map_err(|_| {
        OnlineAudioError::new(
            OnlineErrorCode::BundledIntegrityFailed,
            "内置 yt-dlp 文件无法读取，请重新安装应用",
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|_| {
            OnlineAudioError::new(
                OnlineErrorCode::BundledIntegrityFailed,
                "内置 yt-dlp 校验读取失败，请重新安装应用",
            )
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_vec().iter().map(|b| format!("{b:02x}")).collect())
}

fn bundled_matches_path(candidate: &BundledYtdlp, path: &Path) -> bool {
    fs::canonicalize(&candidate.path)
        .ok()
        .is_some_and(|p| fs::canonicalize(path).ok().is_some_and(|q| p == q))
}

fn validate_bundled_candidate(candidate: &BundledYtdlp) -> Result<PathBuf, OnlineAudioError> {
    if !candidate.path.exists() {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::ComponentMissing,
            "内置 yt-dlp 未找到",
        ));
    }
    let expected_name = ytdlp_candidate_names();
    let Some(valid) = validate_strict_executable(&candidate.path, expected_name) else {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::BundledIntegrityFailed,
            "内置 yt-dlp 路径或文件类型无效，请重新安装应用",
        ));
    };
    let actual = sha256_file(&valid)?;
    if !candidate
        .expected_sha256
        .trim()
        .eq_ignore_ascii_case(&actual)
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::BundledIntegrityFailed,
            "内置 yt-dlp SHA-256 校验失败，请重新安装应用",
        ));
    }
    Ok(valid)
}

fn bundled_version_matches(expected: &str, actual: &str) -> bool {
    let expected = expected.trim();
    let actual = actual
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    !expected.is_empty() && actual == expected
}

fn resolve_ytdlp_executable_with_path(
    bundled: &[BundledYtdlp],
    explicit: Option<&Path>,
    path_env: Option<&OsStr>,
) -> Result<(PathBuf, YtdlpSource), OnlineAudioError> {
    for candidate in bundled {
        if candidate.path.exists() {
            return Ok((validate_bundled_candidate(candidate)?, YtdlpSource::Bundled));
        }
    }
    if let Some(raw) = explicit {
        let trimmed = raw.to_string_lossy().trim().to_string();
        if !trimmed.is_empty() {
            let p = PathBuf::from(&trimmed);
            if path_has_nul(&p)
                || !p.is_absolute()
                || !is_local_non_network_path(&p)
                || !has_exact_expected_filename(&p, ytdlp_candidate_names())
            {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::ComponentMissing,
                    "yt-dlp 路径必须是本机绝对 yt-dlp.exe 文件",
                ));
            }
            let Some(valid) = validate_strict_executable(&p, ytdlp_candidate_names()) else {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::ComponentMissing,
                    "指定的 yt-dlp 不可用",
                ));
            };
            return Ok((valid, YtdlpSource::Config));
        }
    }
    if let Some(found) = search_absolute_path_env(ytdlp_candidate_names(), path_env) {
        return Ok((found, YtdlpSource::Path));
    }
    Err(OnlineAudioError::new(
        OnlineErrorCode::ComponentMissing,
        "未找到可用的 yt-dlp：请配置本机路径或安装官方发布版本",
    ))
}

pub fn resolve_ytdlp_executable(
    bundled: &[BundledYtdlp],
    explicit: Option<&Path>,
) -> Result<(PathBuf, YtdlpSource), OnlineAudioError> {
    resolve_ytdlp_executable_with_path(bundled, explicit, std::env::var_os("PATH").as_deref())
}

fn resolve_media_executable_with_path(
    configured: &Path,
    bare_names: &[&str],
    label: &str,
    path_env: Option<&OsStr>,
) -> Result<PathBuf, OnlineAudioError> {
    let raw = configured.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return search_absolute_path_env(bare_names, path_env).ok_or_else(|| {
            OnlineAudioError::new(
                OnlineErrorCode::ComponentMissing,
                format!("未找到可用的 {label} 可执行文件"),
            )
        });
    }

    let p = Path::new(trimmed);
    if path_has_nul(p) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::ComponentMissing,
            format!("{label} 路径包含非法空字符"),
        ));
    }

    if p.is_absolute() {
        if let Some(valid) = validate_strict_executable(p, bare_names) {
            return Ok(valid);
        }
        return Err(OnlineAudioError::new(
            OnlineErrorCode::ComponentMissing,
            format!(
                "指定的 {label} 不可用或非本机受支持可执行文件：{}",
                p.display()
            ),
        ));
    }

    let is_expected_bare = bare_names.iter().any(|n| trimmed.eq_ignore_ascii_case(n))
        && Path::new(trimmed).components().count() == 1;
    if is_expected_bare {
        return search_absolute_path_env(bare_names, path_env).ok_or_else(|| {
            OnlineAudioError::new(
                OnlineErrorCode::ComponentMissing,
                format!("未在系统 PATH 中找到本机 {label}"),
            )
        });
    }

    Err(OnlineAudioError::new(
        OnlineErrorCode::ComponentMissing,
        format!("{label} 路径必须为本机绝对路径或标准命令名（不允许相对路径）"),
    ))
}

fn ffmpeg_candidate_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["ffmpeg.exe"]
    }
    #[cfg(not(windows))]
    {
        &["ffmpeg"]
    }
}

fn ffprobe_candidate_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["ffprobe.exe"]
    }
    #[cfg(not(windows))]
    {
        &["ffprobe"]
    }
}

// ---------- Hardened subprocess execution (no shell, CREATE_NO_WINDOW, tree kill, bounded pipes) ----------

#[derive(Debug, Clone)]
struct ProcessSpec {
    program: PathBuf,
    args: Vec<OsString>,
    work_dir: Option<PathBuf>,
    timeout: Duration,
    max_stdout_bytes: usize,
    max_stderr_bytes: usize,
    stream_stdout_lines: bool,
    stop_on_yt_restriction: bool,
    isolate_tool_temp: bool,
    #[cfg(test)]
    extra_env: Vec<(OsString, OsString)>,
}

#[derive(Debug, Clone)]
struct ProcessOutput {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

trait ProcessRunner {
    fn run(
        &self,
        spec: &ProcessSpec,
        cancel: &AtomicBool,
        on_stdout_line: Option<&mut dyn FnMut(&str)>,
    ) -> Result<ProcessOutput, OnlineAudioError>;
}

struct RealProcessRunner;

#[cfg(windows)]
mod windows_child {
    use super::{OnlineAudioError, OnlineErrorCode, ProcessSpec};
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io::{self, PipeReader};
    use std::mem;
    use std::os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    };
    use std::process::ExitStatus;
    use std::ptr;
    use windows_sys::Win32::Foundation::{
        DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::{JobObjects as jobs, Threading as win};

    pub(super) struct Child {
        process: OwnedHandle,
        job: OwnedHandle,
    }

    fn raw(handle: &impl AsRawHandle) -> HANDLE {
        handle.as_raw_handle()
    }

    fn local_error(context: &str, err: io::Error) -> OnlineAudioError {
        let code = if context == "启动" && err.kind() == io::ErrorKind::NotFound {
            OnlineErrorCode::ComponentMissing
        } else {
            OnlineErrorCode::ProcessFailed
        };
        OnlineAudioError::new(code, format!("{context}媒体工具的隔离子进程失败：{err}"))
    }

    fn inherit_handle(handle: &impl AsRawHandle) -> io::Result<OwnedHandle> {
        let mut duplicate = ptr::null_mut();
        // SAFETY: GetCurrentProcess gives a pseudo-handle for this process. We duplicate only a
        // live handle owned by the calling process, with one valid writable output slot.
        let ok = unsafe {
            let process = win::GetCurrentProcess();
            DuplicateHandle(
                process,
                raw(handle),
                process,
                &mut duplicate,
                0,
                1,
                DUPLICATE_SAME_ACCESS,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: Successful DuplicateHandle returned a newly owned, non-null handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(duplicate) })
    }

    struct Attributes {
        ptr: win::LPPROC_THREAD_ATTRIBUTE_LIST,
        // This heap allocation stays pinned by ownership until DeleteProcThreadAttributeList.
        _storage: Vec<usize>,
    }

    impl Attributes {
        fn new() -> io::Result<Self> {
            let mut size = 0;
            // SAFETY: the documented null-buffer call queries the space required for two attrs.
            unsafe { win::InitializeProcThreadAttributeList(ptr::null_mut(), 2, 0, &mut size) };
            if size == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut storage = vec![0usize; size.div_ceil(mem::size_of::<usize>())];
            let ptr = storage.as_mut_ptr().cast();
            // SAFETY: backing storage is pointer-aligned and has at least `size` writable bytes.
            if unsafe { win::InitializeProcThreadAttributeList(ptr, 2, 0, &mut size) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                ptr,
                _storage: storage,
            })
        }

        fn set_handle_list(&mut self, key: u32, handles: &[HANDLE]) -> io::Result<()> {
            // SAFETY: Called only with a documented handle-array attribute; callers keep the
            // backing array and every owned handle live through process creation and list deletion.
            if unsafe {
                win::UpdateProcThreadAttribute(
                    self.ptr,
                    0,
                    key as usize,
                    handles.as_ptr().cast(),
                    mem::size_of_val(handles),
                    ptr::null_mut(),
                    ptr::null(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Attributes {
        fn drop(&mut self) {
            // SAFETY: Initialized exactly once; `_storage` remains allocated until this returns.
            unsafe { win::DeleteProcThreadAttributeList(self.ptr) };
        }
    }

    fn wide_z(value: &OsStr) -> io::Result<Vec<u16>> {
        let mut wide: Vec<u16> = value.encode_wide().collect();
        if wide.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "路径或参数含 NUL",
            ));
        }
        wide.push(0);
        Ok(wide)
    }

    // CRT and CommandLineToArgvW argument quoting (not cmd.exe syntax). Quotes inside an
    // argument and backslashes before a quote are escaped; every argument is quoted.
    fn append_arg(line: &mut Vec<u16>, arg: &OsStr) -> io::Result<()> {
        const SLASH: u16 = b'\\' as u16;
        const QUOTE: u16 = b'"' as u16;
        if !line.is_empty() {
            line.push(b' ' as u16);
        }
        line.push(QUOTE);
        let mut slashes = 0;
        for unit in arg.encode_wide() {
            match unit {
                0 => return Err(io::Error::new(io::ErrorKind::InvalidInput, "参数含 NUL")),
                SLASH => slashes += 1,
                QUOTE => {
                    line.extend(std::iter::repeat_n(SLASH, slashes * 2 + 1));
                    line.push(QUOTE);
                    slashes = 0;
                }
                _ => {
                    line.extend(std::iter::repeat_n(SLASH, slashes));
                    line.push(unit);
                    slashes = 0;
                }
            }
        }
        line.extend(std::iter::repeat_n(SLASH, slashes * 2));
        line.push(QUOTE);
        Ok(())
    }

    pub(super) fn spawn(
        spec: &ProcessSpec,
        temp: Option<&std::path::Path>,
    ) -> Result<(Child, PipeReader, PipeReader), OnlineAudioError> {
        // SAFETY: Null security attributes and name create an anonymous noninheritable job.
        let job = unsafe { jobs::CreateJobObjectW(ptr::null(), ptr::null()) };
        if job.is_null() {
            return Err(local_error("创建", io::Error::last_os_error()));
        }
        // SAFETY: This successful call created a new handle owned exclusively by this function.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let mut info = jobs::JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = jobs::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The information buffer has the expected Windows ABI and is valid until return.
        if unsafe {
            jobs::SetInformationJobObject(
                raw(&job),
                jobs::JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                mem::size_of_val(&info) as u32,
            )
        } == 0
        {
            return Err(local_error("配置", io::Error::last_os_error()));
        }

        let prepare_err = |e| local_error("准备", e);
        let (stdout, stdout_write) = io::pipe().map_err(prepare_err)?;
        let (stderr, stderr_write) = io::pipe().map_err(prepare_err)?;
        let nul = File::open("NUL").map_err(prepare_err)?;
        // Only the explicit handle list is inherited, not other potentially inheritable handles.
        let stdin_child = inherit_handle(&nul).map_err(prepare_err)?;
        let stdout_child = inherit_handle(&stdout_write).map_err(prepare_err)?;
        let stderr_child = inherit_handle(&stderr_write).map_err(prepare_err)?;
        let inherited = [raw(&stdin_child), raw(&stdout_child), raw(&stderr_child)];
        let job_list = [raw(&job)];
        let mut attrs = Attributes::new().map_err(prepare_err)?;
        attrs
            .set_handle_list(win::PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)
            .map_err(prepare_err)?;
        attrs
            .set_handle_list(win::PROC_THREAD_ATTRIBUTE_JOB_LIST, &job_list)
            .map_err(prepare_err)?;
        let mut startup = win::STARTUPINFOEXW::default();
        startup.StartupInfo.cb = mem::size_of::<win::STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = win::STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = inherited[0];
        startup.StartupInfo.hStdOutput = inherited[1];
        startup.StartupInfo.hStdError = inherited[2];
        startup.lpAttributeList = attrs.ptr;

        let application = wide_z(spec.program.as_os_str()).map_err(prepare_err)?;
        let mut command_line = Vec::new();
        append_arg(&mut command_line, spec.program.as_os_str()).map_err(prepare_err)?;
        for arg in &spec.args {
            append_arg(&mut command_line, arg).map_err(prepare_err)?;
        }
        command_line.push(0);
        let cwd = spec
            .work_dir
            .as_deref()
            .map(|p| wide_z(p.as_os_str()))
            .transpose()
            .map_err(prepare_err)?;

        // Preserve the inherited environment (in particular proxy configuration); override only
        // the tool's own temporary paths. Never change the app's environment or expose values.
        let mut overrides = Vec::new();
        if let Some(temp) = temp {
            overrides.extend(
                ["TEMP", "TMP", "TMPDIR"]
                    .map(|key| (std::ffi::OsString::from(key), temp.as_os_str().to_owned())),
            );
        }
        #[cfg(test)]
        overrides.extend(spec.extra_env.iter().cloned());
        let environment_block = if overrides.is_empty() {
            None
        } else {
            let mut values: Vec<_> = std::env::vars_os().collect();
            for (key, value) in overrides {
                values.retain(|(k, _)| !k.eq_ignore_ascii_case(&key));
                values.push((key, value));
            }
            values.sort_by_cached_key(|(k, _)| k.to_ascii_uppercase());
            let mut block = Vec::new();
            for (key, value) in values {
                block.extend(key.encode_wide());
                block.push(b'=' as u16);
                block.extend(wide_z(&value).map_err(prepare_err)?);
            }
            block.push(0);
            Some(block)
        };
        let environment = environment_block
            .as_ref()
            .map_or(ptr::null(), |buf| buf.as_ptr().cast());
        let mut process_info = win::PROCESS_INFORMATION::default();
        // SAFETY: All wide strings are NUL-terminated, command_line is writable, startup info
        // includes a live job/handle list, and process_info is a writable output struct. Job
        // attachment is atomic with process creation: if the OS rejects it, no child can run.
        if unsafe {
            win::CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                win::CREATE_NO_WINDOW
                    | win::EXTENDED_STARTUPINFO_PRESENT
                    | win::CREATE_UNICODE_ENVIRONMENT,
                environment,
                cwd.as_ref().map_or(ptr::null(), |buf| buf.as_ptr()),
                &startup.StartupInfo,
                &mut process_info,
            )
        } == 0
        {
            return Err(local_error("启动", io::Error::last_os_error()));
        }
        // SAFETY: Successful creation gave two newly owned handles. The primary thread handle is
        // unnecessary; the independent process and job handles govern lifetime and waiting.
        let process = unsafe { OwnedHandle::from_raw_handle(process_info.hProcess) };
        drop(unsafe { OwnedHandle::from_raw_handle(process_info.hThread) });
        Ok((Child { process, job }, stdout, stderr))
    }

    impl Child {
        pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            // SAFETY: Both Win32 calls refer exclusively to this owned process handle.
            unsafe {
                match win::WaitForSingleObject(raw(&self.process), 0) {
                    WAIT_TIMEOUT => Ok(None),
                    WAIT_OBJECT_0 => {
                        let mut code = 0;
                        if win::GetExitCodeProcess(raw(&self.process), &mut code) == 0 {
                            Err(io::Error::last_os_error())
                        } else {
                            Ok(Some(ExitStatus::from_raw(code)))
                        }
                    }
                    _ => Err(io::Error::last_os_error()),
                }
            }
        }

        pub(super) fn terminate_tree(&self) {
            // SAFETY: This job contains only our child and its descendants. Dropping `job` also
            // requests the same termination; no lookup by PID or command name is performed.
            unsafe { jobs::TerminateJobObject(raw(&self.job), 1) };
        }

        pub(super) fn tree_has_exited(&self) -> io::Result<bool> {
            let mut accounting = jobs::JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: `job` is owned, and `accounting` is a valid output buffer for this class.
            let ok = unsafe {
                jobs::QueryInformationJobObject(
                    raw(&self.job),
                    jobs::JobObjectBasicAccountingInformation,
                    (&raw mut accounting).cast(),
                    mem::size_of_val(&accounting) as u32,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(accounting.ActiveProcesses == 0)
        }
    }
}

#[cfg(not(windows))]
fn spawn_command(
    spec: &ProcessSpec,
    temp: Option<&Path>,
) -> Result<(Child, std::process::ChildStdout, std::process::ChildStderr), OnlineAudioError> {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .process_group(0);
    if let Some(dir) = &spec.work_dir {
        cmd.current_dir(dir);
    }
    #[cfg(test)]
    cmd.envs(spec.extra_env.iter().map(|(k, v)| (k, v)));
    if let Some(temp) = temp {
        cmd.env("TMPDIR", temp).env("TEMP", temp).env("TMP", temp);
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some() {
        cmd.env_remove("PYTHONHOME")
            .env_remove("PYTHONPATH")
            .env_remove("LD_LIBRARY_PATH");
    }
    let mut child = cmd.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            OnlineErrorCode::ComponentMissing
        } else {
            OnlineErrorCode::ProcessFailed
        };
        OnlineAudioError::new(code, format!("启动媒体工具失败：{e}"))
    })?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    Ok((child, stdout, stderr))
}

#[cfg(not(windows))]
fn terminate_process_tree(child: &mut Child) {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let Ok(pid) = i32::try_from(child.id()) else {
        return;
    };
    if pid > 0 {
        // SAFETY: Child was spawned in its own process group (`process_group(0)`), so targeting
        // `-pid` while the process handle is live terminates only it and its descendants.
        unsafe { kill(-pid, 9) };
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn read_bounded_stream<R: Read>(
    mut reader: R,
    limit: usize,
    overflow_flag: Arc<AtomicBool>,
    restriction: Option<Arc<std::sync::Mutex<Option<OnlineAudioError>>>>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) if n <= limit - out.len() => {
                // Compare across read boundaries without rescanning all prior output.
                let start = out.len().saturating_sub(256);
                out.extend_from_slice(&buf[..n]);
                if let Some(shared) = &restriction {
                    if let Some(blocked) = blocked_ytdlp_diagnostic(&out[start..]) {
                        *shared.lock().unwrap() = Some(blocked);
                        break;
                    }
                }
            }
            Ok(_) => {
                overflow_flag.store(true, Ordering::SeqCst);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    out
}

fn read_streaming_lines<R: Read>(
    mut reader: R,
    max_total_bytes: usize,
    overflow_flag: Arc<AtomicBool>,
    tx: mpsc::SyncSender<String>,
) -> Vec<u8> {
    let mut total = 0usize;
    let mut retained = Vec::new();
    let mut line_buf: Vec<u8> = Vec::with_capacity(256);
    let mut buf = [0u8; 4096];

    let flush_line = |line_buf: &mut Vec<u8>, tx: &mpsc::SyncSender<String>| {
        if line_buf.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(line_buf).into_owned();
        line_buf.clear();
        let _ = tx.try_send(text);
    };

    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total = total.saturating_add(n);
                if total > max_total_bytes {
                    overflow_flag.store(true, Ordering::SeqCst);
                    break;
                }
                for &b in &buf[..n] {
                    if retained.len() < 64 * 1024 {
                        retained.push(b);
                    }
                    if b == b'\n' || b == b'\r' {
                        flush_line(&mut line_buf, &tx);
                    } else if line_buf.len() < MAX_STREAM_LINE_BYTES {
                        line_buf.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }
    flush_line(&mut line_buf, &tx);
    retained
}

impl ProcessRunner for RealProcessRunner {
    fn run(
        &self,
        spec: &ProcessSpec,
        cancel: &AtomicBool,
        mut on_stdout_line: Option<&mut dyn FnMut(&str)>,
    ) -> Result<ProcessOutput, OnlineAudioError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(OnlineAudioError::new(
                OnlineErrorCode::Cancelled,
                "已取消任务",
            ));
        }

        // PyInstaller extracts into a child-specific temp directory. Forced termination may
        // prevent its normal cleanup, so keep the extraction under our own RAII guard.
        let child_temp = spec
            .isolate_tool_temp
            .then(|| TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-engine"))
            .transpose()?;
        let temp_path = child_temp.as_ref().map(TempDirGuard::path);
        #[cfg(windows)]
        let (mut child, child_stdout, child_stderr) = windows_child::spawn(spec, temp_path)?;
        #[cfg(not(windows))]
        let (mut child, child_stdout, child_stderr) = spawn_command(spec, temp_path)?;

        let stdout_overflow = Arc::new(AtomicBool::new(false));
        let stderr_overflow = Arc::new(AtomicBool::new(false));

        let (line_rx, stdout_handle) = if spec.stream_stdout_lines {
            let (tx, rx) = mpsc::sync_channel::<String>(256);
            let max_bytes = spec.max_stdout_bytes;
            let flag = stdout_overflow.clone();
            let handle =
                thread::spawn(move || read_streaming_lines(child_stdout, max_bytes, flag, tx));
            (Some(rx), handle)
        } else {
            let max_bytes = spec.max_stdout_bytes;
            let flag = stdout_overflow.clone();
            let handle =
                thread::spawn(move || read_bounded_stream(child_stdout, max_bytes, flag, None));
            (None, handle)
        };

        let stderr_retain = spec.max_stderr_bytes.min(MAX_STDERR_RETAIN_BYTES);
        let stderr_flag = stderr_overflow.clone();
        let restriction = Arc::new(std::sync::Mutex::new(None));
        let stderr_guard = spec.stop_on_yt_restriction.then(|| restriction.clone());
        let stderr_handle = thread::spawn(move || {
            read_bounded_stream(child_stderr, stderr_retain, stderr_flag, stderr_guard)
        });

        let started = Instant::now();
        let mut failure: Option<OnlineAudioError> = None;
        let mut exit_code: Option<i32> = None;

        loop {
            if let Some(blocked) = restriction.lock().unwrap().take() {
                failure = Some(blocked);
                break;
            }
            if let (Some(rx), Some(cb)) = (line_rx.as_ref(), on_stdout_line.as_deref_mut()) {
                while let Ok(line) = rx.try_recv() {
                    cb(&line);
                }
            }

            if cancel.load(Ordering::SeqCst) {
                failure = Some(OnlineAudioError::new(
                    OnlineErrorCode::Cancelled,
                    "已取消任务",
                ));
                break;
            }

            if stdout_overflow.load(Ordering::SeqCst) || stderr_overflow.load(Ordering::SeqCst) {
                failure = Some(OnlineAudioError::new(
                    OnlineErrorCode::OutputLimitExceeded,
                    "子进程输出超过安全上限，已中止执行",
                ));
                break;
            }

            if started.elapsed() >= spec.timeout {
                failure = Some(OnlineAudioError::new(
                    OnlineErrorCode::Timeout,
                    format!("外部工具执行超时（超过 {} 秒）", spec.timeout.as_secs()),
                ));
                break;
            }

            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_code = status.code();
                    break;
                }
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(e) => {
                    failure = Some(OnlineAudioError::new(
                        OnlineErrorCode::ProcessFailed,
                        format!("等待子进程退出失败：{e}"),
                    ));
                    break;
                }
            }
        }

        #[cfg(windows)]
        child.terminate_tree();
        #[cfg(not(windows))]
        if failure.is_some() {
            terminate_process_tree(&mut child);
        }

        // Wait until our Job is empty and its stdio is drained before dropping the temp guard.
        // Pipes can linger briefly while children terminate; the shutdown path remains bounded.
        let drain = Instant::now();
        loop {
            #[cfg(windows)]
            let tree_finished = child.tree_has_exited().map_err(|err| {
                OnlineAudioError::new(
                    OnlineErrorCode::ProcessFailed,
                    format!("无法确认媒体工具已经退出：{err}"),
                )
            })?;
            #[cfg(not(windows))]
            let tree_finished = true;
            if tree_finished && stdout_handle.is_finished() && stderr_handle.is_finished() {
                break;
            }
            if drain.elapsed() >= Duration::from_secs(2) {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::ProcessFailed,
                    "媒体工具未能在清理期限内退出并关闭输出管道",
                ));
            }
            thread::sleep(POLL_INTERVAL);
        }
        #[cfg(windows)]
        drop(child);
        let stdout = stdout_handle.join().map_err(|_| {
            OnlineAudioError::new(OnlineErrorCode::ProcessFailed, "读取媒体工具标准输出失败")
        })?;
        let stderr = stderr_handle.join().map_err(|_| {
            OnlineAudioError::new(OnlineErrorCode::ProcessFailed, "读取媒体工具错误输出失败")
        })?;

        if let (Some(rx), Some(cb)) = (line_rx.as_ref(), on_stdout_line.as_deref_mut()) {
            while let Ok(line) = rx.try_recv() {
                cb(&line);
            }
        }

        if let Some(err) = failure {
            return Err(err);
        }
        if stdout_overflow.load(Ordering::SeqCst) || stderr_overflow.load(Ordering::SeqCst) {
            return Err(OnlineAudioError::new(
                OnlineErrorCode::OutputLimitExceeded,
                "子进程输出超过安全上限，已中止执行",
            ));
        }

        Ok(ProcessOutput {
            exit_code,
            stdout,
            stderr,
        })
    }
}

// ---------- Exclusive temp / staging directory RAII guard ----------

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn create_in(parent: &Path, prefix: &str) -> Result<Self, OnlineAudioError> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        for attempt in 0..32u64 {
            let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let dir = parent.join(format!("{prefix}-{pid}-{nanos}-{seq}-{attempt}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(OnlineAudioError::new(
                        OnlineErrorCode::ProcessFailed,
                        format!("无法创建独占临时目录：{} ({e})", dir.display()),
                    ));
                }
            }
        }

        Err(OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            "无法分配独占临时目录（重试耗尽）",
        ))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        for attempt in 0..5u64 {
            match fs::remove_dir_all(&self.0) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) if attempt < 4 => thread::sleep(Duration::from_millis(30 * (attempt + 1))),
                Err(_) => return,
            }
        }
    }
}

// ---------- yt-dlp argument builders & error/progress/metadata parsers ----------

fn push_hardened_ytdlp_base_args(args: &mut Vec<OsString>) {
    for flag in [
        "--ignore-config",
        "--no-config-locations",
        "--no-plugin-dirs",
        "--no-js-runtimes",
        "--no-remote-components",
        "--no-update",
        "--no-cookies",
        "--no-cookies-from-browser",
        "--no-cache-dir",
        "--no-exec",
        // Keep warnings: even an exit-0 extraction may report a platform restriction.
        "--no-geo-bypass",
        "--xff",
        "never",
        "--extractor-retries",
        "0",
        "--retries",
        "0",
        "--fragment-retries",
        "0",
        "--encoding",
        "utf-8",
        "--color",
        "never",
    ] {
        args.push(OsString::from(flag));
    }
}

fn build_status_args() -> Vec<OsString> {
    let mut args = Vec::new();
    push_hardened_ytdlp_base_args(&mut args);
    args.push(OsString::from("--version"));
    args
}

fn allow_target_extractor(args: &mut Vec<OsString>, target: &ValidatedTarget) {
    let extractor = match target {
        ValidatedTarget::Production(c) => match c.platform {
            Platform::Youtube => "(?i)^youtube$",
            Platform::Bilibili => "(?i)^bilibili$",
        },
        #[cfg(test)]
        ValidatedTarget::TestLoopback { .. } => "(?i)^generic$",
    };
    args.extend(["--use-extractors".into(), extractor.into()]);
}

fn build_resolve_args(target: &ValidatedTarget) -> Vec<OsString> {
    let mut args = Vec::new();
    push_hardened_ytdlp_base_args(&mut args);
    allow_target_extractor(&mut args, target);
    for flag in [
        "--no-playlist",
        "--flat-playlist",
        "--socket-timeout",
        "15",
        "-J",
        "--",
    ] {
        args.push(OsString::from(flag));
    }
    args.push(OsString::from(target.url()));
    args
}

fn build_download_args(
    target: &ValidatedTarget,
    temp_dir: &Path,
    record_file: &Path,
) -> Vec<OsString> {
    let mut args = Vec::new();
    push_hardened_ytdlp_base_args(&mut args);
    allow_target_extractor(&mut args, target);
    match target {
        ValidatedTarget::Production(c) => {
            let base = "!is_live & !has_drm & age_limit <=? 0 & availability =? public & live_status ~=? '^(not_live|was_live)$'";
            let alternate = (c.platform == Platform::Bilibili && c.page == 1)
                .then(|| format!("{}_p1", c.video_id));
            let expected = if c.platform == Platform::Bilibili && c.page > 1 {
                format!("{}_p{}", c.video_id, c.page)
            } else {
                c.video_id.clone()
            };
            for id in std::iter::once(expected).chain(alternate) {
                args.extend([
                    "--break-match-filters".into(),
                    format!("id = {id} & {base}").into(),
                ]);
            }
        }
        #[cfg(test)]
        ValidatedTarget::TestLoopback { .. } => {}
    }
    for flag in [
        "--no-playlist",
        "--no-simulate",
        "--no-part",
        "--no-continue",
        "--no-mtime",
        "--no-write-subs",
        "--no-write-info-json",
        "--no-embed-thumbnail",
        "--no-embed-metadata",
        "--fixup",
        "never",
        "--socket-timeout",
        "15",
        "--newline",
        "--progress",
        "--progress-template",
        YTDLP_PROGRESS_TEMPLATE,
        "--print-to-file",
        "after_move:filepath",
    ] {
        args.push(OsString::from(flag));
    }
    args.push(record_file.as_os_str().to_os_string());
    args.push(OsString::from("-f"));
    args.push(OsString::from(YTDLP_AUDIO_FORMAT_SELECTOR));
    args.push(OsString::from("-o"));
    args.push(temp_dir.join("source.%(ext)s").into_os_string());
    args.push(OsString::from("--"));
    args.push(OsString::from(target.url()));
    args
}

fn sanitize_error_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let err_lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && (l.contains("ERROR") || l.contains("error")))
        .collect();
    let chosen: Vec<&str> = if !err_lines.is_empty() {
        err_lines
            .into_iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    } else {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    };
    let joined = redact_url_query_params(&chosen.join(" | "));
    joined
        .chars()
        .filter(|c| !is_bidi_or_control(*c))
        .take(240)
        .collect()
}

fn blocked_ytdlp_diagnostic(stderr: &[u8]) -> Option<OnlineAudioError> {
    let raw = String::from_utf8_lossy(stderr);
    let lower = raw.to_ascii_lowercase();

    if lower.contains("drm")
        || lower.contains("widevine")
        || lower.contains("fairplay")
        || lower.contains("playready")
    {
        return Some(OnlineAudioError::new(
            OnlineErrorCode::DrmNotSupported,
            "该视频受 DRM 保护，不支持且不会绕过 DRM",
        ));
    }

    if lower.contains("sign in to confirm")
        || lower.contains("not a bot")
        || lower.contains("sign in")
        || lower.contains("log in")
        || lower.contains("login required")
        || lower.contains("verify you are human")
        || lower.contains("verify that you are human")
        || lower.contains("human verification")
        || lower.contains("proof of work")
        || lower.contains("http error 412")
        || lower.contains("precondition failed")
        || lower.contains("http error 429")
        || lower.contains("too many requests")
        || lower.contains("risk control")
        || lower.contains("paywall")
        || lower.contains("subscriber only")
        || lower.contains("subscription required")
        || lower.contains("purchase required")
        || raw.contains("风控")
        || raw.contains("验证")
        || raw.contains("请登录")
        || raw.contains("登录后")
        || lower.contains("confirm your age")
        || lower.contains("age-restricted")
        || lower.contains("age restricted")
        || lower.contains("members-only")
        || lower.contains("private video")
        || lower.contains("requires authentication")
        || lower.contains("use --cookies")
        || lower.contains("cookies")
        || lower.contains("captcha")
        || lower.contains("challenge")
        || lower.contains("http error 401")
        || lower.contains("http error 403")
        || lower.contains("not available in your country")
        || lower.contains("geo-restricted")
        || raw.contains("大会员")
        || raw.contains("地区限制")
    {
        return Some(OnlineAudioError::new(
            OnlineErrorCode::AuthOrRestricted,
            "该视频需要登录、会员/地区权限或人机验证：当前仅支持无需登录的公开单视频，不读取 Cookie 且不绕过访问限制",
        ));
    }

    None
}

fn require_allowed_ytdlp_output(out: &ProcessOutput) -> Result<(), OnlineAudioError> {
    if let Some(blocked) = blocked_ytdlp_diagnostic(&out.stderr) {
        return Err(blocked);
    }
    if out.exit_code == Some(0) {
        Ok(())
    } else {
        Err(classify_ytdlp_stderr(&out.stderr, out.exit_code))
    }
}

fn classify_ytdlp_stderr(stderr: &[u8], exit_code: Option<i32>) -> OnlineAudioError {
    let raw = String::from_utf8_lossy(stderr);
    let lower = raw.to_ascii_lowercase();

    if lower.contains("live event")
        || lower.contains("is live")
        || lower.contains("premieres in")
        || lower.contains("upcoming")
        || raw.contains("直播")
    {
        return OnlineAudioError::new(
            OnlineErrorCode::LiveNotSupported,
            "暂不支持直播或未开播内容，请提供公开点播单视频链接",
        );
    }

    if lower.contains("video unavailable")
        || lower.contains("removed by the uploader")
        || lower.contains("http error 404")
        || lower.contains("-404")
        || lower.contains("does not exist")
        || lower.contains("has been deleted")
    {
        return OnlineAudioError::new(OnlineErrorCode::NotFound, "视频不存在、已删除或已设为私密");
    }

    if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("getaddrinfo")
        || lower.contains("connection")
        || lower.contains("http error 429")
        || lower.contains("http error 412")
        || lower.contains("http error 5")
        || lower.contains("ssl")
        || lower.contains("tls")
        || lower.contains("unable to download webpage")
    {
        return OnlineAudioError::new(
            OnlineErrorCode::NetworkError,
            "网络请求失败、超时或触发平台限流，请稍后重试",
        );
    }

    if lower.contains("unsupported url")
        || lower.contains("no video formats")
        || lower.contains("requested format is not available")
    {
        return OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "未找到可用的公开音频格式或链接不受支持",
        );
    }

    OnlineAudioError::new(
        OnlineErrorCode::ProcessFailed,
        format!("yt-dlp 执行失败（退出码 {exit_code:?}）"),
    )
}

fn parse_ytdlp_progress_line(line: &str) -> Option<f64> {
    let payload = line.trim().strip_prefix(YTDLP_PROGRESS_PREFIX)?;
    let mut parts = payload.split('|');
    let pct_str = parts.next()?.trim();
    let dl_str = parts.next().unwrap_or("").trim();
    let total_str = parts.next().unwrap_or("").trim();
    let est_str = parts.next().unwrap_or("").trim();

    if let Some(num) = pct_str
        .strip_suffix('%')
        .unwrap_or(pct_str)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
    {
        return Some(num.clamp(0.0, 100.0));
    }

    let downloaded = dl_str
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)?;
    let total = total_str
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| {
            est_str
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0)
        })?;
    Some(((downloaded / total) * 100.0).clamp(0.0, 100.0))
}

fn parse_resolved_metadata(
    stdout: &[u8],
    target: &ValidatedTarget,
) -> Result<ResolvedLink, OnlineAudioError> {
    let text = String::from_utf8_lossy(stdout);
    let trimmed = text.trim();
    let val: Value = serde_json::from_str(trimmed).map_err(|_| {
        OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            "yt-dlp 返回的元数据不是有效 JSON",
        )
    })?;
    let Some(obj) = val.as_object() else {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            "yt-dlp 返回的元数据格式异常",
        ));
    };

    if obj.contains_key("entries")
        || matches!(
            obj.get("_type").and_then(Value::as_str),
            Some("playlist" | "multi_video")
        )
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::PlaylistNotSupported,
            "检测到列表/合集响应，当前仅支持单个公开视频",
        ));
    }
    if obj
        .get("_type")
        .is_some_and(|ty| ty.as_str() != Some("video"))
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::UnsupportedUrl,
            "无法确认返回的是单个视频，已停止解析",
        ));
    }

    if obj.get("is_live").and_then(Value::as_bool) == Some(true) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::LiveNotSupported,
            "暂不支持直播内容",
        ));
    }
    if let Some(ls) = obj.get("live_status").and_then(Value::as_str) {
        // Reject live, upcoming, and post_live (still-processing live DVR streams); finished VOD
        // archives report `was_live` or `not_live` and remain allowed.
        if matches!(ls, "is_live" | "is_upcoming" | "post_live") {
            return Err(OnlineAudioError::new(
                OnlineErrorCode::LiveNotSupported,
                "暂不支持直播或未开播内容",
            ));
        }
    }

    if obj.get("has_drm").and_then(Value::as_bool) == Some(true) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::DrmNotSupported,
            "该视频受 DRM 保护，不支持转换",
        ));
    }
    if let Some(formats) = obj.get("formats").and_then(Value::as_array) {
        if !formats.is_empty()
            && formats
                .iter()
                .all(|f| f.get("has_drm").and_then(Value::as_bool) == Some(true))
        {
            return Err(OnlineAudioError::new(
                OnlineErrorCode::DrmNotSupported,
                "该视频所有可用流均受 DRM 保护，不支持转换",
            ));
        }
    }

    if obj
        .get("availability")
        .is_some_and(|avail| !avail.is_null() && avail.as_str() != Some("public"))
        || obj
            .get("age_limit")
            .is_some_and(|age| !age.is_null() && age.as_u64() != Some(0))
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::AuthOrRestricted,
            "该视频未公开或需要额外权限，已停止解析",
        ));
    }

    match target {
        ValidatedTarget::Production(canonical) => {
            let extractor = obj
                .get("extractor_key")
                .or_else(|| obj.get("extractor"))
                .and_then(Value::as_str);
            let expected = match canonical.platform {
                Platform::Youtube => "youtube",
                Platform::Bilibili => "bilibili",
            };
            let id = obj.get("id").and_then(Value::as_str).unwrap_or_default();
            let same_id = match canonical.platform {
                Platform::Youtube => id == canonical.video_id,
                Platform::Bilibili => {
                    (canonical.page == 1 && id == canonical.video_id)
                        || id == format!("{}_p{}", canonical.video_id, canonical.page)
                }
            };
            if !extractor.is_some_and(|key| key.eq_ignore_ascii_case(expected)) || !same_id {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "无法确认解析结果对应请求的单个公开视频或分P，已停止解析",
                ));
            }
        }
        #[cfg(test)]
        ValidatedTarget::TestLoopback { .. } => {}
    }

    let duration_sec = match obj.get("duration").and_then(Value::as_f64) {
        Some(d) => {
            if !d.is_finite() || d <= 0.0 || d > MAX_VIDEO_DURATION_SECS {
                return Err(OnlineAudioError::new(
                    OnlineErrorCode::UnsupportedUrl,
                    "视频时长异常或超过单视频允许上限（6 小时）",
                ));
            }
            Some(d.round() as u64)
        }
        None => None,
    };

    let raw_title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| target.fallback_stem());

    let display_title: String = redact_url_query_params(raw_title)
        .chars()
        .filter(|c| !is_bidi_or_control(*c))
        .take(200)
        .collect::<String>()
        .trim()
        .to_string();
    let title = if display_title.is_empty() {
        target.fallback_stem().to_string()
    } else {
        display_title
    };

    let page = target.page();
    Ok(ResolvedLink {
        platform: target.platform(),
        url: target.url().to_string(),
        title: title.clone(),
        bvid: target.bvid().map(ToString::to_string),
        pages: vec![ResolvedPage {
            page,
            part: title,
            duration_sec,
        }],
    })
}

// ---------- Downloaded artifact verification ----------

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn strip_windows_verbatim_for_tool(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str() {
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                if !rest.starts_with(r"UNC\") && rest.encode_utf16().count() < 260 {
                    return PathBuf::from(rest);
                }
            }
        }
    }
    path.to_path_buf()
}

fn verify_downloaded_artifact(
    record_file: &Path,
    temp_dir: &Path,
) -> Result<PathBuf, OnlineAudioError> {
    let rec_meta = fs::symlink_metadata(record_file).map_err(|_| {
        OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "下载完成但未产生准确产物路径记录",
        )
    })?;
    if !rec_meta.is_file() || rec_meta.file_type().is_symlink() || is_reparse_point(&rec_meta) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "产物路径记录文件类型异常",
        ));
    }
    if rec_meta.len() > MAX_ARTIFACT_RECORD_BYTES {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::OutputLimitExceeded,
            "产物路径记录文件超出大小上限",
        ));
    }

    let raw_bytes = fs::read(record_file).map_err(|e| {
        OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            format!("读取下载产物路径记录失败：{e}"),
        )
    })?;
    let text = String::from_utf8_lossy(&raw_bytes);
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{FEFF}'))
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() != 1 {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            format!("预期恰好 1 个下载产物，实际记录 {} 项", lines.len()),
        ));
    }

    let recorded = lines[0];
    if recorded.contains("://") || recorded.contains('\0') {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "下载产物路径非法（禁止 URL 或空字节）",
        ));
    }

    let artifact_path = PathBuf::from(recorded);
    if !artifact_path.is_absolute() {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "下载产物路径必须为绝对路径",
        ));
    }

    let meta = fs::symlink_metadata(&artifact_path).map_err(|_| {
        OnlineAudioError::new(OnlineErrorCode::InvalidArtifact, "记录的下载产物文件不存在")
    })?;
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_file() {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "下载产物不是有效的常规文件（拒绝符号链接与目录）",
        ));
    }
    if meta.len() == 0 {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "下载产物为空文件（0 字节）",
        ));
    }

    let canon_temp = fs::canonicalize(temp_dir).map_err(|e| {
        OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            format!("无法规范化临时目录：{e}"),
        )
    })?;
    let canon_artifact = fs::canonicalize(&artifact_path).map_err(|e| {
        OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            format!("无法规范化下载产物路径：{e}"),
        )
    })?;
    if !canon_artifact.starts_with(&canon_temp) || canon_artifact == canon_temp {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "安全校验失败：下载产物不在本次独占临时目录内",
        ));
    }

    let file_name_lower = canon_artifact
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if file_name_lower.ends_with(".kgg.flac") {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            "拒绝将受保护格式交由在线音频转码流程",
        ));
    }
    let ext = canon_artifact
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if REJECTED_PROTECTED_OR_UNSAFE_EXTS.contains(&ext.as_str())
        || !ALLOWED_DOWNLOAD_MEDIA_EXTS.contains(&ext.as_str())
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::InvalidArtifact,
            format!("下载产物格式不受支持或非普通媒体文件（.{ext}）"),
        ));
    }

    Ok(strip_windows_verbatim_for_tool(&canon_artifact))
}

// ---------- Single-pass FFmpeg transcode & atomic no-replace publish ----------

fn clamp_opus_bitrate(quality: &str) -> String {
    let trimmed = quality.trim();
    if let Some(num_str) = trimmed
        .strip_suffix('k')
        .or_else(|| trimmed.strip_suffix('K'))
    {
        if let Ok(kbps) = num_str.trim().parse::<u32>() {
            if kbps > 0 {
                return format!("{}k", kbps.min(256));
            }
        }
    }
    "192k".to_string()
}

fn sanitize_quality(quality: &str) -> String {
    let trimmed = quality.trim();
    if let Some(num_str) = trimmed
        .strip_suffix('k')
        .or_else(|| trimmed.strip_suffix('K'))
    {
        if let Ok(kbps) = num_str.trim().parse::<u32>() {
            if (32..=512).contains(&kbps) {
                return format!("{kbps}k");
            }
        }
    }
    "320k".to_string()
}

fn build_ffmpeg_transcode_args(
    local_input: &Path,
    staged_output: &Path,
    format: &str,
    quality: &str,
) -> Result<Vec<OsString>, OnlineAudioError> {
    if !ALLOWED_OUTPUT_FORMATS.contains(&format) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::TranscodeFailed,
            format!("不支持的目标音频格式：{format}"),
        ));
    }
    let q = sanitize_quality(quality);
    let mut args: Vec<OsString> = vec![
        OsString::from("-hide_banner"),
        OsString::from("-nostdin"),
        OsString::from("-loglevel"),
        OsString::from("error"),
        OsString::from("-protocol_whitelist"),
        OsString::from("file,pipe"),
        OsString::from("-progress"),
        OsString::from("pipe:1"),
        OsString::from("-nostats"),
        OsString::from("-y"),
        OsString::from("-i"),
        local_input.as_os_str().to_os_string(),
        OsString::from("-map"),
        OsString::from("0:a:0"),
        OsString::from("-vn"),
    ];

    match format {
        "mp3" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("libmp3lame"));
            args.push(OsString::from("-b:a"));
            args.push(OsString::from(q));
            args.push(OsString::from("-id3v2_version"));
            args.push(OsString::from("3"));
        }
        "flac" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("flac"));
        }
        "wav" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("pcm_s16le"));
        }
        "m4a" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("aac"));
            args.push(OsString::from("-b:a"));
            args.push(OsString::from(q));
            args.push(OsString::from("-movflags"));
            args.push(OsString::from("+faststart"));
        }
        "aac" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("aac"));
            args.push(OsString::from("-b:a"));
            args.push(OsString::from(q));
        }
        "ogg" | "opus" => {
            args.push(OsString::from("-c:a"));
            args.push(OsString::from("libopus"));
            args.push(OsString::from("-b:a"));
            args.push(OsString::from(clamp_opus_bitrate(&q)));
        }
        _ => unreachable!(),
    }

    args.push(staged_output.as_os_str().to_os_string());
    Ok(args)
}

fn probe_local_duration(
    runner: &dyn ProcessRunner,
    ffprobe_bin: &Path,
    local_input: &Path,
    work_dir: &Path,
    cancel: &AtomicBool,
) -> Option<f64> {
    let spec = ProcessSpec {
        program: ffprobe_bin.to_path_buf(),
        args: vec![
            OsString::from("-v"),
            OsString::from("error"),
            OsString::from("-protocol_whitelist"),
            OsString::from("file"),
            OsString::from("-show_entries"),
            OsString::from("format=duration"),
            OsString::from("-of"),
            OsString::from("default=noprint_wrappers=1:nokey=1"),
            local_input.as_os_str().to_os_string(),
        ],
        work_dir: Some(work_dir.to_path_buf()),
        timeout: PROBE_TIMEOUT,
        max_stdout_bytes: 1024,
        max_stderr_bytes: 8 * 1024,
        stream_stdout_lines: false,
        stop_on_yt_restriction: false,
        isolate_tool_temp: false,
        #[cfg(test)]
        extra_env: Vec::new(),
    };
    let out = runner.run(&spec, cancel, None).ok()?;
    if out.exit_code != Some(0) {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
}

// ---------- Internal testable implementations ----------

fn check_ytdlp_status_with_runner(
    bundled: &[BundledYtdlp],
    explicit_path: Option<&Path>,
    path_env: Option<&OsStr>,
    timeout: Duration,
    runner: &dyn ProcessRunner,
) -> YtdlpStatus {
    let resolved = match resolve_ytdlp_executable_with_path(bundled, explicit_path, path_env) {
        Ok(r) => r,
        Err(err) => {
            let source = explicit_path
                .filter(|p| !p.to_string_lossy().trim().is_empty())
                .map(|_| YtdlpSource::Config);
            return YtdlpStatus {
                ok: false,
                bin: None,
                source,
                version: None,
                error: Some(err.message),
            };
        }
    };

    let (bin, source) = resolved;
    let spec = ProcessSpec {
        program: bin.clone(),
        args: build_status_args(),
        work_dir: None,
        timeout,
        max_stdout_bytes: MAX_STATUS_STDOUT_BYTES,
        max_stderr_bytes: 32 * 1024,
        stream_stdout_lines: false,
        stop_on_yt_restriction: false,
        isolate_tool_temp: true,
        #[cfg(test)]
        extra_env: Vec::new(),
    };
    let never_cancel = AtomicBool::new(false);
    match runner.run(&spec, &never_cancel, None) {
        Ok(out) if out.exit_code == Some(0) => {
            let version = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(ToString::to_string);
            match version {
                Some(ver)
                    if source == YtdlpSource::Bundled
                        && bundled
                            .iter()
                            .find(|c| bundled_matches_path(c, &bin))
                            .is_some_and(|c| c.expected_version.trim() != ver.trim()) =>
                {
                    YtdlpStatus {
                        ok: false,
                        bin: None,
                        source: None,
                        version: None,
                        error: Some("内置 yt-dlp 版本与发布清单不符，请重新安装应用".into()),
                    }
                }
                Some(ver) => YtdlpStatus {
                    ok: true,
                    bin: Some(bin.display().to_string()),
                    source: Some(source),
                    version: Some(ver),
                    error: None,
                },
                None => YtdlpStatus {
                    ok: false,
                    bin: Some(bin.display().to_string()),
                    source: Some(source),
                    version: None,
                    error: Some("yt-dlp 未输出有效版本号".to_string()),
                },
            }
        }
        Ok(out) => {
            let tail = sanitize_error_tail(&out.stderr);
            let msg = if tail.is_empty() {
                format!("yt-dlp 检测失败（退出码 {:?}）", out.exit_code)
            } else {
                format!("yt-dlp 检测失败：{tail}")
            };
            YtdlpStatus {
                ok: false,
                bin: Some(bin.display().to_string()),
                source: Some(source),
                version: None,
                error: Some(msg),
            }
        }
        Err(err) => YtdlpStatus {
            ok: false,
            bin: Some(bin.display().to_string()),
            source: Some(source),
            version: None,
            error: Some(err.message),
        },
    }
}

fn resolve_target_with_runner(
    target: &ValidatedTarget,
    ytdlp_bin: &Path,
    timeout: Duration,
    cancel: &AtomicBool,
    runner: &dyn ProcessRunner,
) -> Result<ResolvedLink, OnlineAudioError> {
    let spec = ProcessSpec {
        program: ytdlp_bin.to_path_buf(),
        args: build_resolve_args(target),
        work_dir: None,
        timeout,
        max_stdout_bytes: MAX_RESOLVE_STDOUT_BYTES,
        max_stderr_bytes: MAX_STDERR_RETAIN_BYTES,
        stream_stdout_lines: false,
        stop_on_yt_restriction: true,
        isolate_tool_temp: true,
        #[cfg(test)]
        extra_env: Vec::new(),
    };
    let out = runner.run(&spec, cancel, None)?;
    require_allowed_ytdlp_output(&out)?;
    parse_resolved_metadata(&out.stdout, target)
}

fn download_and_convert_target_with_runner(
    target: &ValidatedTarget,
    req: &OnlineConvertRequest,
    ytdlp_bin: &Path,
    ffmpeg_bin: &Path,
    ffprobe_bin: Option<&Path>,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(OnlineProgress),
    runner: &dyn ProcessRunner,
) -> Result<OnlineConvertResult, OnlineAudioError> {
    let started = Instant::now();
    if cancel.load(Ordering::SeqCst) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::Cancelled,
            "已取消任务",
        ));
    }

    let format = req.format.trim().to_ascii_lowercase();
    if !ALLOWED_OUTPUT_FORMATS.contains(&format.as_str()) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::TranscodeFailed,
            format!("不支持的目标音频格式：{format}"),
        ));
    }

    let out_dir_str = req.output_dir.to_string_lossy();
    if out_dir_str.trim().is_empty() || path_has_nul(&req.output_dir) || out_dir_str.contains("://")
    {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            "输出目录路径无效",
        ));
    }
    fs::create_dir_all(&req.output_dir).map_err(|e| {
        OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            format!("无法创建输出目录：{e}"),
        )
    })?;

    // Step 0 (Mandatory backend metadata validation before download — never rely solely on UI).
    let resolve_timeout = DEFAULT_RESOLVE_TIMEOUT.min(req.download_timeout);
    let resolved = resolve_target_with_runner(target, ytdlp_bin, resolve_timeout, cancel, runner)?;

    // Backend-resolved metadata title is authoritative; untrusted frontend `preferred_title` is
    // only a fallback if metadata title is empty, and all candidates pass through `sanitize_output_stem`.
    let resolved_title = resolved.title.trim();
    let stem_source = if !resolved_title.is_empty() {
        resolved_title
    } else {
        req.preferred_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(target.fallback_stem())
    };
    let base_stem = sanitize_output_stem(stem_source, target.fallback_stem());
    let stem = if target.platform() == Platform::Bilibili && target.page() > 1 {
        append_page_suffix(base_stem, target.page())
    } else {
        base_stem
    };
    let file_name = format!("{stem}.{format}");
    ensure_single_filename_component(&file_name)?;
    let final_output = req.output_dir.join(&file_name);

    // Fail closed before downloading if the resolved destination already exists.
    if final_output.try_exists().map_err(|e| {
        OnlineAudioError::new(
            OnlineErrorCode::ProcessFailed,
            format!("检查目标路径失败：{e}"),
        )
    })? {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::OutputExists,
            format!("输出文件已存在，已拒绝覆盖：{}", final_output.display()),
        ));
    }

    // Step 1: Exclusive per-job download directory (cleaned on Drop).
    let dl_temp = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-dl")?;
    let record_file = dl_temp.path().join("artifact.path");

    on_progress(OnlineProgress {
        stage: OnlineStage::Download,
        percent: Some(0.0),
    });

    let dl_spec = ProcessSpec {
        program: ytdlp_bin.to_path_buf(),
        args: build_download_args(target, dl_temp.path(), &record_file),
        work_dir: Some(dl_temp.path().to_path_buf()),
        timeout: req.download_timeout,
        max_stdout_bytes: MAX_STREAM_STDOUT_TOTAL_BYTES,
        max_stderr_bytes: MAX_STDERR_RETAIN_BYTES,
        stream_stdout_lines: true,
        stop_on_yt_restriction: true,
        isolate_tool_temp: true,
        #[cfg(test)]
        extra_env: Vec::new(),
    };

    let mut last_dl_pct: f64 = -1.0;
    let mut dl_line_cb = |line: &str| {
        if let Some(pct) = parse_ytdlp_progress_line(line) {
            if last_dl_pct < 0.0 || (pct - last_dl_pct).abs() >= 0.5 || pct >= 100.0 {
                last_dl_pct = pct;
                on_progress(OnlineProgress {
                    stage: OnlineStage::Download,
                    percent: Some(pct),
                });
            }
        }
    };

    let dl_out = runner.run(&dl_spec, cancel, Some(&mut dl_line_cb))?;
    require_allowed_ytdlp_output(&dl_out)?;

    let verified_media = verify_downloaded_artifact(&record_file, dl_temp.path())?;
    on_progress(OnlineProgress {
        stage: OnlineStage::Download,
        percent: Some(100.0),
    });

    if cancel.load(Ordering::SeqCst) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::Cancelled,
            "已取消任务",
        ));
    }

    // Optional duration probe for accurate FFmpeg encode progress.
    let duration_sec = ffprobe_bin
        .and_then(|probe| {
            probe_local_duration(runner, probe, &verified_media, dl_temp.path(), cancel)
        })
        .or_else(|| {
            resolved
                .pages
                .first()
                .and_then(|p| p.duration_sec)
                .map(|s| s as f64)
        });

    // Step 2: Single-pass FFmpeg transcode into an exclusive staging directory on output volume.
    on_progress(OnlineProgress {
        stage: OnlineStage::Encode,
        percent: Some(0.0),
    });

    let stage_dir = TempDirGuard::create_in(&req.output_dir, ".oc-online-stage")?;
    let staged_output = stage_dir.path().join(format!("audio.{format}"));
    let ff_args =
        build_ffmpeg_transcode_args(&verified_media, &staged_output, &format, &req.quality)?;

    let ff_spec = ProcessSpec {
        program: ffmpeg_bin.to_path_buf(),
        args: ff_args,
        work_dir: Some(stage_dir.path().to_path_buf()),
        timeout: req.transcode_timeout,
        max_stdout_bytes: MAX_STREAM_STDOUT_TOTAL_BYTES,
        max_stderr_bytes: MAX_STDERR_RETAIN_BYTES,
        stream_stdout_lines: true,
        stop_on_yt_restriction: false,
        isolate_tool_temp: false,
        #[cfg(test)]
        extra_env: Vec::new(),
    };

    let mut kv_block: BTreeMap<String, String> = BTreeMap::new();
    let mut last_enc_pct: f64 = -1.0;
    let mut ff_line_cb = |line: &str| {
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if key == "progress" {
                if val == "end" {
                    last_enc_pct = 100.0;
                    on_progress(OnlineProgress {
                        stage: OnlineStage::Encode,
                        percent: Some(100.0),
                    });
                } else if let Some(total) = duration_sec {
                    let us = kv_block
                        .get("out_time_us")
                        .or_else(|| kv_block.get("out_time_ms"))
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.0);
                    if let Some(micros) = us {
                        let pct = ((micros / 1_000_000.0 / total) * 100.0).clamp(0.0, 99.9);
                        if last_enc_pct < 0.0 || (pct - last_enc_pct).abs() >= 0.5 {
                            last_enc_pct = pct;
                            on_progress(OnlineProgress {
                                stage: OnlineStage::Encode,
                                percent: Some(pct),
                            });
                        }
                    }
                }
                kv_block.clear();
            } else {
                kv_block.insert(key.to_string(), val.to_string());
            }
        }
    };

    let ff_out = runner.run(&ff_spec, cancel, Some(&mut ff_line_cb))?;
    if ff_out.exit_code != Some(0) {
        let tail = sanitize_error_tail(&ff_out.stderr);
        let msg = if tail.is_empty() {
            format!("FFmpeg 转码失败（退出码 {:?}）", ff_out.exit_code)
        } else {
            format!("FFmpeg 转码失败：{tail}")
        };
        return Err(OnlineAudioError::new(OnlineErrorCode::TranscodeFailed, msg));
    }

    let staged_meta = fs::symlink_metadata(&staged_output).map_err(|_| {
        OnlineAudioError::new(
            OnlineErrorCode::TranscodeFailed,
            "FFmpeg 未生成转码后的音频文件",
        )
    })?;
    if !staged_meta.is_file() || staged_meta.len() == 0 {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::TranscodeFailed,
            "FFmpeg 生成的音频文件为空",
        ));
    }

    if cancel.load(Ordering::SeqCst) {
        return Err(OnlineAudioError::new(
            OnlineErrorCode::Cancelled,
            "已取消任务",
        ));
    }

    // Step 3: Atomic no-replace publish (matches openconverter-core plain_batch/pipeline contract).
    fs::hard_link(&staged_output, &final_output).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            OnlineAudioError::new(
                OnlineErrorCode::OutputExists,
                format!("输出文件已存在，已拒绝覆盖：{}", final_output.display()),
            )
        } else {
            OnlineAudioError::new(
                OnlineErrorCode::TranscodeFailed,
                format!(
                    "无法无覆盖发布输出文件 {}：{e}（请确认输出目录位于支持硬链接的可写磁盘）",
                    final_output.display()
                ),
            )
        }
    })?;

    on_progress(OnlineProgress {
        stage: OnlineStage::Encode,
        percent: Some(100.0),
    });

    Ok(OnlineConvertResult {
        canonical_url: target.url().to_string(),
        platform: target.platform(),
        output_path: final_output,
        format,
        duration_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
    })
}

// ---------- Public production API ----------

/// Probe local `yt-dlp` availability and version without searching CWD or contacting the network.
pub fn check_ytdlp_status(
    bundled: &[BundledYtdlp],
    explicit_path: Option<&Path>,
    timeout: Duration,
) -> YtdlpStatus {
    let path_env = std::env::var_os("PATH");
    check_ytdlp_status_with_runner(
        bundled,
        explicit_path,
        path_env.as_deref(),
        timeout,
        &RealProcessRunner,
    )
}

/// Resolve metadata for a single public YouTube or Bilibili HTTPS video URL.
pub fn resolve_link(
    raw_url: &str,
    opts: &ResolveOptions,
    cancel: &AtomicBool,
) -> Result<ResolvedLink, OnlineAudioError> {
    let canonical = parse_and_validate_url(raw_url)?;
    let (ytdlp_bin, _) = resolve_ytdlp_executable(&opts.bundled_ytdlp, opts.ytdlp_path.as_deref())?;
    let target = ValidatedTarget::Production(canonical);
    resolve_target_with_runner(
        &target,
        &ytdlp_bin,
        opts.timeout,
        cancel,
        &RealProcessRunner,
    )
}

/// Validate metadata, download a single public YouTube/Bilibili video's audio into an exclusive
/// temp directory, transcode it once with FFmpeg in an exclusive staging directory, and atomically
/// publish without overwriting any existing file.
pub fn download_and_convert(
    req: &OnlineConvertRequest,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(OnlineProgress),
) -> Result<OnlineConvertResult, OnlineAudioError> {
    let canonical = parse_and_validate_url(&req.url)?;
    let path_env = std::env::var_os("PATH");
    let (ytdlp_bin, _) = resolve_ytdlp_executable_with_path(
        &req.bundled_ytdlp,
        req.ytdlp_path.as_deref(),
        path_env.as_deref(),
    )?;
    let ffmpeg_bin = resolve_media_executable_with_path(
        &req.ffmpeg_bin,
        ffmpeg_candidate_names(),
        "ffmpeg",
        path_env.as_deref(),
    )?;
    let ffprobe_bin = req.ffprobe_bin.as_deref().and_then(|p| {
        resolve_media_executable_with_path(
            p,
            ffprobe_candidate_names(),
            "ffprobe",
            path_env.as_deref(),
        )
        .ok()
    });
    let target = ValidatedTarget::Production(canonical);
    download_and_convert_target_with_runner(
        &target,
        req,
        &ytdlp_bin,
        &ffmpeg_bin,
        ffprobe_bin.as_deref(),
        cancel,
        on_progress,
        &RealProcessRunner,
    )
}

// ---------- Tests (unit tests + process hardening + opt-in real-engine loopback WAV tests) ----------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Mutex;

    fn make_dummy_exe(dir: &Path, base: &str) -> PathBuf {
        #[cfg(windows)]
        let path = dir.join(format!("{base}.exe"));
        #[cfg(not(windows))]
        let path = dir.join(base);
        fs::write(&path, b"dummy").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&path, perms).unwrap();
        }
        path
    }

    type MockAction = Box<
        dyn Fn(
                &ProcessSpec,
                &AtomicBool,
                Option<&mut dyn FnMut(&str)>,
            ) -> Result<ProcessOutput, OnlineAudioError>
            + Send
            + Sync,
    >;

    struct MockRunner {
        calls: Mutex<Vec<ProcessSpec>>,
        actions: Mutex<VecDeque<MockAction>>,
    }

    impl MockRunner {
        fn new(actions: Vec<MockAction>) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                actions: Mutex::new(actions.into()),
            }
        }

        fn calls(&self) -> Vec<ProcessSpec> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl ProcessRunner for MockRunner {
        fn run(
            &self,
            spec: &ProcessSpec,
            cancel: &AtomicBool,
            on_stdout_line: Option<&mut dyn FnMut(&str)>,
        ) -> Result<ProcessOutput, OnlineAudioError> {
            self.calls.lock().unwrap().push(spec.clone());
            let action = self
                .actions
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected subprocess call in MockRunner");
            action(spec, cancel, on_stdout_line)
        }
    }

    // 1. Strict URL allowlist & canonicalization
    #[test]
    fn url_validator_accepts_only_public_single_video_https_urls() {
        let yt1 =
            parse_and_validate_url("https://www.youtube.com/watch?v=jNQXAC9IVRw&t=12s").unwrap();
        assert_eq!(yt1.platform, Platform::Youtube);
        assert_eq!(
            yt1.canonical_url,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        );
        assert_eq!(yt1.bvid, None);
        assert_eq!(yt1.page, 1);

        let yt2 = parse_and_validate_url("https://youtu.be/jNQXAC9IVRw?si=abc").unwrap();
        assert_eq!(
            yt2.canonical_url,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        );

        let yt3 = parse_and_validate_url("https://m.youtube.com/shorts/jNQXAC9IVRw/").unwrap();
        assert_eq!(
            yt3.canonical_url,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        );

        let b1 =
            parse_and_validate_url("https://www.bilibili.com/video/BV1fx411N7bU/?vd_source=xyz")
                .unwrap();
        assert_eq!(b1.platform, Platform::Bilibili);
        assert_eq!(b1.bvid.as_deref(), Some("BV1fx411N7bU"));
        assert_eq!(b1.page, 1);
        assert_eq!(
            b1.canonical_url,
            "https://www.bilibili.com/video/BV1fx411N7bU"
        );

        let b2 = parse_and_validate_url("https://m.bilibili.com/video/BV1fx411N7bU?p=3").unwrap();
        assert_eq!(b2.page, 3);
        assert_eq!(
            b2.canonical_url,
            "https://www.bilibili.com/video/BV1fx411N7bU?p=3"
        );

        let first =
            parse_and_validate_url("https://www.bilibili.com/video/BV1fx411N7bU?p=1").unwrap();
        assert!(first.canonical_url.ends_with("?p=1"));
        assert!(
            parse_and_validate_url("https://www.bilibili.com/video/BV1fx411N7bU?p=1&p=2").is_err()
        );

        // Reject playlists & live streams
        assert_eq!(
            parse_and_validate_url("https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL123")
                .unwrap_err()
                .code,
            OnlineErrorCode::PlaylistNotSupported
        );
        assert_eq!(
            parse_and_validate_url("https://www.youtube.com/playlist?list=PL123")
                .unwrap_err()
                .code,
            OnlineErrorCode::PlaylistNotSupported
        );
        assert_eq!(
            parse_and_validate_url("https://www.youtube.com/live/jNQXAC9IVRw")
                .unwrap_err()
                .code,
            OnlineErrorCode::LiveNotSupported
        );
        assert_eq!(
            parse_and_validate_url("https://live.bilibili.com/123456")
                .unwrap_err()
                .code,
            OnlineErrorCode::LiveNotSupported
        );
        assert_eq!(
            parse_and_validate_url("https://www.bilibili.com/list/ml123")
                .unwrap_err()
                .code,
            OnlineErrorCode::PlaylistNotSupported
        );

        // Reject HTTP, file://, loopback, private IPs, shorteners, arbitrary hosts, userinfo, ports, flags
        for bad in [
            "http://www.youtube.com/watch?v=jNQXAC9IVRw",
            "http://127.0.0.1:8080/fixture-tone5.wav",
            "https://127.0.0.1/video/BV1fx411N7bU",
            "https://localhost/watch?v=jNQXAC9IVRw",
            "https://[::1]/watch?v=jNQXAC9IVRw",
            "file:///C:/Windows/System32/calc.exe",
            "https://b23.tv/abc123",
            "BV1fx411N7bU",
            "https://www.youtube.com@127.0.0.1/watch?v=jNQXAC9IVRw",
            "https://www.youtube.com:443/watch?v=jNQXAC9IVRw",
            "https://evil.example/watch?v=jNQXAC9IVRw",
            "https://www.bilibili.com/bangumi/play/ep12345",
            "https://www.bilibili.com/video/BV1fx411N7bU?p=0",
            "--exec=calc",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw\n--exec",
            "C:\\Users\\test\\song.wav",
        ] {
            let err = parse_and_validate_url(bad).expect_err(&format!("must reject: {bad}"));
            assert_eq!(
                err.code,
                OnlineErrorCode::UnsupportedUrl,
                "unexpected code for {bad}"
            );
        }
    }

    // 2. Executable discovery strictly skips CWD and relative entries
    #[test]
    fn executable_resolution_never_searches_cwd_or_relative_paths() {
        let root = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-path-test").unwrap();
        let abs_dir = root.path().join("bin");
        fs::create_dir_all(&abs_dir).unwrap();
        let real_bin = make_dummy_exe(&abs_dir, "yt-dlp");

        let path_with_rel = std::env::join_paths([
            PathBuf::from(""),
            PathBuf::from("."),
            PathBuf::from("relative_bin"),
            abs_dir.clone(),
        ])
        .unwrap();
        let (found, src) =
            resolve_ytdlp_executable_with_path(&[], None, Some(path_with_rel.as_os_str())).unwrap();
        assert_eq!(
            fs::canonicalize(&found).unwrap(),
            fs::canonicalize(&real_bin).unwrap()
        );
        assert_eq!(src, YtdlpSource::Path);

        let only_rel = std::env::join_paths([PathBuf::from(""), PathBuf::from(".")]).unwrap();
        assert_eq!(
            resolve_ytdlp_executable_with_path(&[], None, Some(only_rel.as_os_str()))
                .unwrap_err()
                .code,
            OnlineErrorCode::ComponentMissing
        );

        assert_eq!(
            resolve_ytdlp_executable_with_path(&[], Some(Path::new("yt-dlp.exe")), None)
                .unwrap_err()
                .code,
            OnlineErrorCode::ComponentMissing
        );

        // Arbitrary executable name must be rejected.
        let arbitrary_exe = make_dummy_exe(&abs_dir, "calc");
        assert_eq!(
            resolve_ytdlp_executable_with_path(&[], Some(&arbitrary_exe), None)
                .unwrap_err()
                .code,
            OnlineErrorCode::ComponentMissing
        );

        #[cfg(windows)]
        {
            let bat = abs_dir.join("yt-dlp.bat");
            fs::write(&bat, b"@echo off\r\n").unwrap();
            assert_eq!(
                resolve_ytdlp_executable_with_path(&[], Some(&bat), None)
                    .unwrap_err()
                    .code,
                OnlineErrorCode::ComponentMissing
            );
            let cmd_script = abs_dir.join("yt-dlp.cmd");
            fs::write(&cmd_script, b"@echo off\r\n").unwrap();
            assert_eq!(
                resolve_ytdlp_executable_with_path(&[], Some(&cmd_script), None)
                    .unwrap_err()
                    .code,
                OnlineErrorCode::ComponentMissing
            );
            // Network / UNC & mixed-slash UNC paths must be rejected even with exact filename.
            for unc in [
                r"\\server\share\yt-dlp.exe",
                r"//server/share/yt-dlp.exe",
                r"\/server/share/yt-dlp.exe",
                r"/\server\share\yt-dlp.exe",
                r"\\?\UNC\server\share\yt-dlp.exe",
            ] {
                assert_eq!(
                    resolve_ytdlp_executable_with_path(&[], Some(Path::new(unc)), None)
                        .unwrap_err()
                        .code,
                    OnlineErrorCode::ComponentMissing,
                    "must reject UNC path {unc}"
                );
            }
        }

        let (cfg_found, cfg_src) =
            resolve_ytdlp_executable_with_path(&[], Some(&real_bin), None).unwrap();
        assert_eq!(
            fs::canonicalize(&cfg_found).unwrap(),
            fs::canonicalize(&real_bin).unwrap()
        );
        assert_eq!(cfg_src, YtdlpSource::Config);
    }

    // 3. Untrusted title sanitization & URL query parameter redaction
    #[test]
    fn sanitize_output_stem_and_logs_strip_traversal_reserved_names_bidi_and_url_queries() {
        assert_eq!(
            sanitize_output_stem("../../etc/passwd", "fallback"),
            "_.._etc_passwd"
        );
        let s1 = sanitize_output_stem(r"C:\Windows\System32\evil:name*?<>|", "vid");
        assert!(!s1.contains('\\') && !s1.contains('/') && !s1.contains(':'));
        assert!(ensure_single_filename_component(&format!("{s1}.mp3")).is_ok());

        assert_eq!(sanitize_output_stem("CON", "vid"), "_CON");
        assert_eq!(sanitize_output_stem("nul.txt", "vid"), "_nul.txt");
        assert_eq!(
            sanitize_output_stem("   ...   ", "jNQXAC9IVRw"),
            "jNQXAC9IVRw"
        );
        assert_eq!(sanitize_output_stem("...", "..."), "online-audio");
        assert_eq!(
            sanitize_output_stem("周杰伦\u{202E}gpj.mp3", "vid"),
            "周杰伦_gpj.mp3"
        );

        let scrubbed = sanitize_error_tail(
            b"ERROR: failed for https://www.youtube.com/watch?v=jNQXAC9IVRw&secret_token=abc123\n",
        );
        assert!(!scrubbed.contains("secret_token"));
        assert!(!scrubbed.contains("abc123"));
        assert!(scrubbed.contains("https://www.youtube.com/watch"));
    }

    // 4. Metadata parser rejects playlists, live streams, DRM, auth-required, and wrong extractors
    #[test]
    fn metadata_parser_validates_single_public_video_constraints() {
        let yt = ValidatedTarget::Production(
            parse_and_validate_url("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap(),
        );
        let ok = parse_resolved_metadata(
            br#"{"id":"jNQXAC9IVRw","title":"Me at the zoo","duration":19,"extractor_key":"Youtube"}"#,
            &yt,
        )
        .unwrap();
        assert_eq!(ok.platform, Platform::Youtube);
        assert_eq!(ok.url, "https://www.youtube.com/watch?v=jNQXAC9IVRw");
        assert_eq!(ok.pages.len(), 1);
        assert_eq!(ok.pages[0].duration_sec, Some(19));

        assert_eq!(
            parse_resolved_metadata(br#"{"_type":"playlist","entries":[{"id":"a"}]}"#, &yt)
                .unwrap_err()
                .code,
            OnlineErrorCode::PlaylistNotSupported
        );
        assert_eq!(
            parse_resolved_metadata(br#"{"title":"Live","is_live":true}"#, &yt)
                .unwrap_err()
                .code,
            OnlineErrorCode::LiveNotSupported
        );
        assert_eq!(
            parse_resolved_metadata(br#"{"title":"Soon","live_status":"is_upcoming"}"#, &yt)
                .unwrap_err()
                .code,
            OnlineErrorCode::LiveNotSupported
        );
        assert_eq!(
            parse_resolved_metadata(br#"{"title":"DRM","has_drm":true}"#, &yt)
                .unwrap_err()
                .code,
            OnlineErrorCode::DrmNotSupported
        );
        assert_eq!(
            parse_resolved_metadata(
                br#"{"title":"Members","availability":"subscriber_only"}"#,
                &yt
            )
            .unwrap_err()
            .code,
            OnlineErrorCode::AuthOrRestricted
        );
        for bad_ext in ["Generic", "YoutubeTab", "youtube:tab", "YoutubePlaylist"] {
            let payload = format!(r#"{{"title":"Wrong","extractor_key":"{bad_ext}"}}"#);
            assert_eq!(
                parse_resolved_metadata(payload.as_bytes(), &yt)
                    .unwrap_err()
                    .code,
                OnlineErrorCode::UnsupportedUrl,
                "must reject extractor_key {bad_ext}"
            );
        }

        // Bilibili explicit part (?p=3) preserves page & strictly requires single-video BiliBili extractor
        let bili = ValidatedTarget::Production(
            parse_and_validate_url("https://www.bilibili.com/video/BV1fx411N7bU?p=3").unwrap(),
        );
        let bili_ok = parse_resolved_metadata(
            br#"{"id":"BV1fx411N7bU_p3","title":"Part Three Title","duration":240,"extractor_key":"BiliBili"}"#,
            &bili,
        )
        .unwrap();
        assert_eq!(bili_ok.platform, Platform::Bilibili);
        assert_eq!(
            bili_ok.url,
            "https://www.bilibili.com/video/BV1fx411N7bU?p=3"
        );
        assert_eq!(bili_ok.bvid.as_deref(), Some("BV1fx411N7bU"));
        assert_eq!(bili_ok.pages.len(), 1);
        assert_eq!(bili_ok.pages[0].page, 3);
        for bad_bili in [
            "BiliBiliPlaylist",
            "BiliBiliSearch",
            "BiliBiliBangumi",
            "BiliBiliCheese",
            "BiliLive",
            "Generic",
        ] {
            let payload = format!(r#"{{"title":"Wrong","extractor_key":"{bad_bili}"}}"#);
            assert_eq!(
                parse_resolved_metadata(payload.as_bytes(), &bili)
                    .unwrap_err()
                    .code,
                OnlineErrorCode::UnsupportedUrl,
                "must reject bilibili extractor_key {bad_bili}"
            );
        }
    }

    #[test]
    fn multipart_suffix_survives_ascii_and_utf8_title_limits() {
        for title in ["a".repeat(120), "汉".repeat(60)] {
            let stem = sanitize_output_stem(&title, "track");
            let p3 = append_page_suffix(stem.clone(), 3);
            let p4 = append_page_suffix(stem, 4);
            assert_ne!(p3, p4);
            assert!(p3.ends_with(" - P3"));
            assert!(p4.ends_with(" - P4"));
            assert!(p3.chars().count() <= MAX_STEM_CHARS && p3.len() <= MAX_STEM_BYTES);
            assert_eq!(append_page_suffix(p3.clone(), 3), p3);
        }
    }

    #[test]
    fn bundled_version_match_is_exact_and_path_errors_are_redacted() {
        assert!(bundled_version_matches("2026.12.12", "2026.12.12\n"));
        assert!(!bundled_version_matches("2026.12.12", "2026.12.12-dev\n"));
        assert!(!bundled_version_matches("", "2026.12.12\n"));
        let err = OnlineAudioError::new(
            OnlineErrorCode::BundledIntegrityFailed,
            "内置 yt-dlp SHA-256 校验失败，请重新安装应用",
        );
        assert!(!err.message.contains("C:"));
    }

    #[test]
    fn metadata_requires_extractor_and_requested_id_and_refuses_successful_warning() {
        let target = ValidatedTarget::Production(
            parse_and_validate_url("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap(),
        );
        for payload in [
            r#"{}"#,
            r#"{"id":"jNQXAC9IVRw"}"#,
            r#"{"extractor_key":"Youtube"}"#,
            r#"{"extractor_key":"Youtube","id":"xNQXAC9IVRw"}"#,
            r#"{"extractor_key":"Youtube","id":"jNQXAC9IVRw","_type":"url"}"#,
            r#"{"extractor_key":"Youtube","id":"jNQXAC9IVRw","entries":[]}"#,
            r#"{"extractor_key":"Youtube","id":"jNQXAC9IVRw","availability":"unlisted"}"#,
        ] {
            assert!(
                parse_resolved_metadata(payload.as_bytes(), &target).is_err(),
                "{payload}"
            );
        }
        let out = ProcessOutput {
            exit_code: Some(0),
            stdout: br#"{"extractor_key":"Youtube","id":"jNQXAC9IVRw"}"#.to_vec(),
            stderr: b"WARNING: human verification required".to_vec(),
        };
        assert_eq!(
            require_allowed_ytdlp_output(&out).unwrap_err().code,
            OnlineErrorCode::AuthOrRestricted
        );
    }

    // 5. Progress line parser
    #[test]
    fn progress_parser_handles_percent_and_byte_fallbacks() {
        assert_eq!(
            parse_ytdlp_progress_line("OC_PROG|  42.5%|1024|2048|NA"),
            Some(42.5)
        );
        assert_eq!(
            parse_ytdlp_progress_line("OC_PROG|NA|500|1000|NA"),
            Some(50.0)
        );
        assert_eq!(
            parse_ytdlp_progress_line("OC_PROG|NA|250|NA|1000"),
            Some(25.0)
        );
        assert_eq!(parse_ytdlp_progress_line("unrelated stdout line"), None);
    }

    // 6. Artifact verification enforces containment, regular file, and plain media extension
    #[test]
    fn artifact_verification_blocks_escape_multi_line_and_protected_formats() {
        let temp = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-art-test").unwrap();
        let outside = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-out-test").unwrap();
        let outside_wav = outside.path().join("outside.wav");
        fs::write(&outside_wav, b"RIFFdata").unwrap();
        let record = temp.path().join("artifact.path");

        fs::write(&record, format!("{}\n", outside_wav.display())).unwrap();
        assert_eq!(
            verify_downloaded_artifact(&record, temp.path())
                .unwrap_err()
                .code,
            OnlineErrorCode::InvalidArtifact
        );

        let valid_wav = temp.path().join("source.wav");
        fs::write(&valid_wav, b"RIFFdata").unwrap();
        fs::write(
            &record,
            format!("{}\n{}\n", valid_wav.display(), valid_wav.display()),
        )
        .unwrap();
        assert_eq!(
            verify_downloaded_artifact(&record, temp.path())
                .unwrap_err()
                .code,
            OnlineErrorCode::InvalidArtifact
        );

        let ncm = temp.path().join("source.ncm");
        fs::write(&ncm, b"CTENFDAM").unwrap();
        fs::write(&record, format!("{}\n", ncm.display())).unwrap();
        assert_eq!(
            verify_downloaded_artifact(&record, temp.path())
                .unwrap_err()
                .code,
            OnlineErrorCode::InvalidArtifact
        );

        let m3u8 = temp.path().join("source.m3u8");
        fs::write(&m3u8, b"#EXTM3U").unwrap();
        fs::write(&record, format!("{}\n", m3u8.display())).unwrap();
        assert_eq!(
            verify_downloaded_artifact(&record, temp.path())
                .unwrap_err()
                .code,
            OnlineErrorCode::InvalidArtifact
        );

        fs::write(&record, "https://example.com/a.wav\n").unwrap();
        assert_eq!(
            verify_downloaded_artifact(&record, temp.path())
                .unwrap_err()
                .code,
            OnlineErrorCode::InvalidArtifact
        );

        fs::write(&record, format!("{}\n", valid_wav.display())).unwrap();
        let verified = verify_downloaded_artifact(&record, temp.path()).unwrap();
        assert!(verified.is_file());
    }

    // 7. Full mocked pipeline: pre-download metadata gate, flags audit, single FFmpeg pass, no-replace, cleanup
    #[test]
    fn mocked_pipeline_verifies_precheck_flags_single_transcode_no_replace_and_cleanup() {
        let root = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-mock-test").unwrap();
        let bin_dir = root.path().join("bin");
        let out_dir = root.path().join("out");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&out_dir).unwrap();
        let fake_ytdlp = make_dummy_exe(&bin_dir, "yt-dlp");
        let fake_ffmpeg = make_dummy_exe(&bin_dir, "ffmpeg");

        // Status check
        let status_runner = MockRunner::new(vec![Box::new(|spec, _, _| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            assert!(args.contains(&"--ignore-config".to_string()));
            assert!(args.contains(&"--no-plugin-dirs".to_string()));
            assert!(args.contains(&"--no-js-runtimes".to_string()));
            assert!(args.contains(&"--no-remote-components".to_string()));
            assert!(args.contains(&"--version".to_string()));
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: b"2026.12.12\n".to_vec(),
                stderr: Vec::new(),
            })
        })]);
        let st = check_ytdlp_status_with_runner(
            &[],
            Some(&fake_ytdlp),
            None,
            DEFAULT_STATUS_TIMEOUT,
            &status_runner,
        );
        assert!(st.ok);
        assert_eq!(st.version.as_deref(), Some("2026.12.12"));
        assert_eq!(st.source, Some(YtdlpSource::Config));

        // Pre-download metadata check blocks live stream BEFORE download or FFmpeg ever run
        let live_gate_runner = MockRunner::new(vec![Box::new(|spec, _, _| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            assert!(args.contains(&"-J".to_string()));
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: br#"{"id":"jNQXAC9IVRw","title":"Live","is_live":true,"extractor_key":"Youtube"}"#.to_vec(),
                stderr: Vec::new(),
            })
        })]);
        let base_req = OnlineConvertRequest {
            url: "https://youtu.be/jNQXAC9IVRw".into(),
            preferred_title: Some("../../evil: Demo Song".into()),
            output_dir: out_dir.clone(),
            format: "mp3".into(),
            quality: "320k".into(),
            ytdlp_path: Some(fake_ytdlp.clone()),
            bundled_ytdlp: Vec::new(),
            ffmpeg_bin: fake_ffmpeg.clone(),
            ffprobe_bin: None,
            download_timeout: Duration::from_secs(30),
            transcode_timeout: Duration::from_secs(30),
        };
        let target = ValidatedTarget::Production(parse_and_validate_url(&base_req.url).unwrap());
        let cancel = AtomicBool::new(false);
        let gate_err = download_and_convert_target_with_runner(
            &target,
            &base_req,
            &fake_ytdlp,
            &fake_ffmpeg,
            None,
            &cancel,
            &mut |_| {},
            &live_gate_runner,
        )
        .unwrap_err();
        assert_eq!(gate_err.code, OnlineErrorCode::LiveNotSupported);
        assert_eq!(
            live_gate_runner.calls().len(),
            1,
            "must stop after metadata precheck without downloading or transcoding"
        );

        // Happy path: resolve -> download -> single-pass FFmpeg -> atomic no-replace publish
        let resolve_ok = || -> MockAction {
            Box::new(|spec, _, _| {
                let args: Vec<String> = spec
                    .args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect();
                assert!(args.contains(&"-J".to_string()));
                assert!(args.contains(&"--flat-playlist".to_string()));
                assert!(args.contains(&"--no-playlist".to_string()));
                Ok(ProcessOutput {
                    exit_code: Some(0),
                    stdout: br#"{"id":"jNQXAC9IVRw","title":"Demo Song","duration":19,"extractor_key":"Youtube"}"#.to_vec(),
                    stderr: Vec::new(),
                })
            })
        };

        let dl_action: MockAction = Box::new(|spec, _, mut on_line| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            for required in [
                "--ignore-config",
                "--no-config-locations",
                "--no-plugin-dirs",
                "--no-js-runtimes",
                "--no-remote-components",
                "--no-update",
                "--no-cookies",
                "--no-cookies-from-browser",
                "--no-cache-dir",
                "--no-exec",
                "--no-playlist",
                "--no-simulate",
                "--fixup",
            ] {
                assert!(
                    args.contains(&required.to_string()),
                    "missing flag {required}"
                );
            }
            assert!(!args
                .iter()
                .any(|a| a == "--cookies" || a == "--cookies-from-browser"));
            let sep_idx = args.iter().position(|a| a == "--").expect("must have --");
            assert_eq!(
                args[sep_idx + 1],
                "https://www.youtube.com/watch?v=jNQXAC9IVRw"
            );

            let rec_idx = args
                .iter()
                .position(|a| a == "--print-to-file")
                .expect("must have --print-to-file");
            let rec_path = PathBuf::from(&args[rec_idx + 2]);
            let media_path = spec.work_dir.as_ref().unwrap().join("source.webm");
            fs::write(&media_path, b"synthetic-webm-audio").unwrap();
            fs::write(&rec_path, format!("{}\n", media_path.display())).unwrap();
            if let Some(cb) = on_line.as_deref_mut() {
                cb("OC_PROG|  50.0%|10|20|NA");
                cb("OC_PROG| 100.0%|20|20|NA");
            }
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        });

        let ff_action: MockAction = Box::new(|spec, _, mut on_line| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            assert!(args
                .windows(2)
                .any(|w| w == ["-protocol_whitelist", "file,pipe"]));
            let input_idx = args.iter().position(|a| a == "-i").unwrap();
            assert!(
                !args[input_idx + 1].contains("://"),
                "FFmpeg must never receive a network URL"
            );
            assert!(Path::new(&args[input_idx + 1]).is_file());
            let staged_out = PathBuf::from(args.last().unwrap());
            fs::write(&staged_out, b"ID3-synthetic-mp3").unwrap();
            if let Some(cb) = on_line.as_deref_mut() {
                cb("progress=end");
            }
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        });

        let runner = MockRunner::new(vec![resolve_ok(), dl_action, ff_action]);
        let mut progress = Vec::new();
        let res = download_and_convert_target_with_runner(
            &target,
            &base_req,
            &fake_ytdlp,
            &fake_ffmpeg,
            None,
            &cancel,
            &mut |p| progress.push(p),
            &runner,
        )
        .unwrap();

        assert_eq!(
            runner.calls().len(),
            3,
            "must run resolve, download, and single ffmpeg pass"
        );
        assert_eq!(res.output_path, out_dir.join("Demo Song.mp3"));
        assert_eq!(fs::read(&res.output_path).unwrap(), b"ID3-synthetic-mp3");
        assert!(progress.iter().any(|p| p.stage == OnlineStage::Download));
        assert!(progress.iter().any(|p| p.stage == OnlineStage::Encode));
        assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 1);

        // Second run to same target MUST fail closed after metadata resolve without downloading or overwriting.
        let dup_runner = MockRunner::new(vec![resolve_ok()]);
        let err = download_and_convert_target_with_runner(
            &target,
            &base_req,
            &fake_ytdlp,
            &fake_ffmpeg,
            None,
            &cancel,
            &mut |_| {},
            &dup_runner,
        )
        .unwrap_err();
        assert_eq!(err.code, OnlineErrorCode::OutputExists);
        assert_eq!(
            dup_runner.calls().len(),
            1,
            "must stop right after resolve without starting download or ffmpeg"
        );
        assert_eq!(fs::read(&res.output_path).unwrap(), b"ID3-synthetic-mp3");

        // Failure in FFmpeg cleans up staging dir and writes no target file.
        let fail_out_dir = root.path().join("fail_out");
        fs::create_dir_all(&fail_out_dir).unwrap();
        let dl_ok: MockAction = Box::new(|spec, _, _| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let rec_idx = args.iter().position(|a| a == "--print-to-file").unwrap();
            let rec_path = PathBuf::from(&args[rec_idx + 2]);
            let media_path = spec.work_dir.as_ref().unwrap().join("source.wav");
            fs::write(&media_path, b"RIFF").unwrap();
            fs::write(&rec_path, format!("{}\n", media_path.display())).unwrap();
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        });
        let ff_fail: MockAction = Box::new(|spec, _, _| {
            let staged_out = PathBuf::from(spec.args.last().unwrap());
            let _ = fs::write(&staged_out, b"partial-corrupt");
            Ok(ProcessOutput {
                exit_code: Some(1),
                stdout: Vec::new(),
                stderr: b"Invalid data found when processing input\n".to_vec(),
            })
        });
        let fail_runner = MockRunner::new(vec![resolve_ok(), dl_ok, ff_fail]);
        let fail_req = OnlineConvertRequest {
            output_dir: fail_out_dir.clone(),
            ..base_req
        };
        let fail_err = download_and_convert_target_with_runner(
            &target,
            &fail_req,
            &fake_ytdlp,
            &fake_ffmpeg,
            None,
            &cancel,
            &mut |_| {},
            &fail_runner,
        )
        .unwrap_err();
        assert_eq!(fail_err.code, OnlineErrorCode::TranscodeFailed);
        assert_eq!(
            fs::read_dir(&fail_out_dir).unwrap().count(),
            0,
            "staging dir and partial file must be cleaned on failure"
        );
    }

    // 7b. Bilibili explicit ?p=N part preservation across resolve, download URL, and output filename
    #[test]
    fn bilibili_explicit_part_is_preserved_end_to_end_and_backend_title_wins() {
        let root = TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-bili-p-test").unwrap();
        let bin_dir = root.path().join("bin");
        let out_dir = root.path().join("out");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&out_dir).unwrap();
        let fake_ytdlp = make_dummy_exe(&bin_dir, "yt-dlp");
        let fake_ffmpeg = make_dummy_exe(&bin_dir, "ffmpeg");

        let expected_url = "https://www.bilibili.com/video/BV1fx411N7bU?p=3";
        let canonical =
            parse_and_validate_url("https://m.bilibili.com/video/BV1fx411N7bU/?p=3&vd_source=abc")
                .unwrap();
        assert_eq!(canonical.canonical_url, expected_url);
        assert_eq!(canonical.page, 3);

        let resolve_bili: MockAction = Box::new(move |spec, _, _| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let sep = args.iter().position(|a| a == "--").unwrap();
            assert_eq!(args[sep + 1], expected_url, "resolve must keep ?p=3");
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: r#"{"id":"BV1fx411N7bU_p3","title":"周杰伦 MV","duration":238,"extractor_key":"BiliBili"}"#.as_bytes().to_vec(),
                stderr: Vec::new(),
            })
        });
        let dl_bili: MockAction = Box::new(move |spec, _, _| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let sep = args.iter().position(|a| a == "--").unwrap();
            assert_eq!(args[sep + 1], expected_url, "download must keep ?p=3");
            let rec_idx = args.iter().position(|a| a == "--print-to-file").unwrap();
            let rec_path = PathBuf::from(&args[rec_idx + 2]);
            let media_path = spec.work_dir.as_ref().unwrap().join("source.m4a");
            fs::write(&media_path, b"synthetic-m4a").unwrap();
            fs::write(&rec_path, format!("{}\n", media_path.display())).unwrap();
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        });
        let ff_bili: MockAction = Box::new(|spec, _, _| {
            let staged_out = PathBuf::from(spec.args.last().unwrap());
            fs::write(&staged_out, b"fLaC-synthetic").unwrap();
            Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        });

        let runner = MockRunner::new(vec![resolve_bili, dl_bili, ff_bili]);
        let req = OnlineConvertRequest {
            url: "https://m.bilibili.com/video/BV1fx411N7bU/?p=3&vd_source=abc".into(),
            preferred_title: Some("untrusted-frontend-title".into()),
            output_dir: out_dir.clone(),
            format: "flac".into(),
            quality: "320k".into(),
            ytdlp_path: Some(fake_ytdlp.clone()),
            bundled_ytdlp: Vec::new(),
            ffmpeg_bin: fake_ffmpeg.clone(),
            ffprobe_bin: None,
            download_timeout: Duration::from_secs(30),
            transcode_timeout: Duration::from_secs(30),
        };
        let target = ValidatedTarget::Production(canonical);
        let cancel = AtomicBool::new(false);
        let res = download_and_convert_target_with_runner(
            &target,
            &req,
            &fake_ytdlp,
            &fake_ffmpeg,
            None,
            &cancel,
            &mut |_| {},
            &runner,
        )
        .unwrap();
        assert_eq!(res.canonical_url, expected_url);
        assert_eq!(res.output_path, out_dir.join("周杰伦 MV - P3.flac"));
    }

    // 8. Real OS subprocess hardening: CREATE_NO_WINDOW, parallel pipes, bounded output, timeout & cancel
    #[test]
    fn real_subprocess_enforces_no_console_parallel_pipes_cap_timeout_and_cancel() {
        const MODE_ENV: &str = "OC_ONLINE_AUDIO_SUBPROC_TEST_MODE";
        if let Ok(mode) = std::env::var(MODE_ENV) {
            match mode.as_str() {
                "pipes_and_noconsole" => {
                    #[cfg(windows)]
                    {
                        #[link(name = "kernel32")]
                        extern "system" {
                            fn GetConsoleWindow() -> *mut std::ffi::c_void;
                        }
                        // SAFETY: Queries only this test child's console window.
                        unsafe {
                            assert!(
                                GetConsoleWindow().is_null(),
                                "child must not have a console"
                            );
                        }
                    }
                    let chunk = vec![b'A'; 128 * 1024];
                    let err_chunk = vec![b'E'; 128 * 1024];
                    std::io::stdout().write_all(&chunk).unwrap();
                    std::io::stderr().write_all(&err_chunk).unwrap();
                    std::io::stdout().flush().unwrap();
                    std::io::stderr().flush().unwrap();
                    std::process::exit(0);
                }
                "overflow_stdout" => {
                    let chunk = vec![b'X'; 64 * 1024];
                    for _ in 0..8 {
                        if std::io::stdout().write_all(&chunk).is_err() {
                            break;
                        }
                    }
                    std::process::exit(0);
                }
                "leave_unpack_and_wait" => {
                    let temp = PathBuf::from(std::env::var_os("TEMP").unwrap());
                    assert_eq!(std::env::var_os("TMP").as_deref(), Some(temp.as_os_str()));
                    assert_eq!(
                        std::env::var_os("TMPDIR").as_deref(),
                        Some(temp.as_os_str())
                    );
                    let unpack = temp.join("_MEI_fixture");
                    fs::create_dir(&unpack).unwrap();
                    fs::write(unpack.join("payload"), b"synthetic unpack marker").unwrap();
                    fs::write("child-temp-path.txt", temp.to_str().unwrap()).unwrap();
                    println!("unpacked");
                    std::io::stdout().flush().unwrap();
                    thread::sleep(Duration::from_secs(30));
                    std::process::exit(0);
                }
                "restriction_then_wait" => {
                    eprintln!("WARNING: human verification required");
                    std::io::stderr().flush().unwrap();
                    thread::sleep(Duration::from_secs(30));
                    std::process::exit(0);
                }
                "sleep_forever" => {
                    thread::sleep(Duration::from_secs(30));
                    std::process::exit(0);
                }
                _ => std::process::exit(2),
            }
        }

        let self_exe = std::env::current_exe().unwrap();
        let mod_suffix = module_path!()
            .split_once("::")
            .map(|(_, rest)| rest)
            .unwrap_or(module_path!());
        let test_name = format!(
            "{mod_suffix}::real_subprocess_enforces_no_console_parallel_pipes_cap_timeout_and_cancel"
        );

        let run_mode = |mode: &str, timeout: Duration, max_out: usize, cancel: &AtomicBool| {
            let spec = ProcessSpec {
                program: self_exe.clone(),
                args: vec![
                    OsString::from("--exact"),
                    OsString::from(&test_name),
                    OsString::from("--nocapture"),
                ],
                work_dir: None,
                timeout,
                max_stdout_bytes: max_out,
                max_stderr_bytes: 256 * 1024,
                stream_stdout_lines: false,
                stop_on_yt_restriction: mode == "restriction_then_wait",
                isolate_tool_temp: false,
                extra_env: vec![(OsString::from(MODE_ENV), OsString::from(mode))],
            };
            RealProcessRunner.run(&spec, cancel, None)
        };

        let no_cancel = AtomicBool::new(false);
        let out = run_mode(
            "pipes_and_noconsole",
            Duration::from_secs(10),
            256 * 1024,
            &no_cancel,
        )
        .unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(out.stdout.len() >= 128 * 1024);
        assert!(out.stderr.len() >= 128 * 1024);

        let err = run_mode(
            "overflow_stdout",
            Duration::from_secs(10),
            16 * 1024,
            &no_cancel,
        )
        .unwrap_err();
        assert_eq!(err.code, OnlineErrorCode::OutputLimitExceeded);

        let started = Instant::now();
        let err = run_mode(
            "restriction_then_wait",
            Duration::from_secs(10),
            64 * 1024,
            &no_cancel,
        )
        .unwrap_err();
        assert_eq!(err.code, OnlineErrorCode::AuthOrRestricted);
        assert!(started.elapsed() < Duration::from_secs(5));

        let t0 = Instant::now();
        let err = run_mode(
            "sleep_forever",
            Duration::from_millis(250),
            64 * 1024,
            &no_cancel,
        )
        .unwrap_err();
        assert_eq!(err.code, OnlineErrorCode::Timeout);
        assert!(t0.elapsed() < Duration::from_secs(5));

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            cancel_bg.store(true, Ordering::SeqCst);
        });
        let t1 = Instant::now();
        let err =
            run_mode("sleep_forever", Duration::from_secs(15), 64 * 1024, &cancel).unwrap_err();
        trigger.join().unwrap();
        assert_eq!(err.code, OnlineErrorCode::Cancelled);
        assert!(t1.elapsed() < Duration::from_secs(5));

        let observer =
            TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-observer").unwrap();
        let cancel = AtomicBool::new(false);
        let spec = ProcessSpec {
            program: self_exe,
            args: vec!["--exact".into(), test_name.into(), "--nocapture".into()],
            work_dir: Some(observer.path().to_path_buf()),
            timeout: Duration::from_secs(10),
            max_stdout_bytes: 64 * 1024,
            max_stderr_bytes: 64 * 1024,
            stream_stdout_lines: true,
            stop_on_yt_restriction: false,
            isolate_tool_temp: true,
            extra_env: vec![(MODE_ENV.into(), "leave_unpack_and_wait".into())],
        };
        let parent_temp = std::env::var_os("TEMP");
        let error = RealProcessRunner
            .run(
                &spec,
                &cancel,
                Some(&mut |line| {
                    if line == "unpacked" {
                        cancel.store(true, Ordering::SeqCst);
                    }
                }),
            )
            .unwrap_err();
        let owned_temp =
            PathBuf::from(fs::read_to_string(observer.path().join("child-temp-path.txt")).unwrap());
        assert_eq!(error.code, OnlineErrorCode::Cancelled);
        assert!(owned_temp
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("oc-online-engine-"));
        assert!(
            !owned_temp.exists(),
            "tool and all of its unpacked files must be removed"
        );
        assert_eq!(std::env::var_os("TEMP"), parent_temp);
    }

    // 9. Opt-in real-engine integration test against an ephemeral loopback WAV fixture.
    //    Runs ONLY when `OC_TEST_YTDLP_BIN` and `OC_TEST_FFMPEG_BIN` are explicitly set.
    //    Never contacts any external website; production API has no loopback bypass.
    fn spawn_ephemeral_wav_server(
        wav_bytes: Vec<u8>,
        throttle_ms_after_first_get: u64,
    ) -> (String, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}/fixture-tone5.wav");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let payload = Arc::new(wav_bytes);
        let get_counter = Arc::new(AtomicU64::new(0));

        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let stop_conn = stop_bg.clone();
                        let data = payload.clone();
                        let gets = get_counter.clone();
                        thread::spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            let mut req_buf = [0u8; 4096];
                            let n = stream.read(&mut req_buf).unwrap_or(0);
                            let req_text = String::from_utf8_lossy(&req_buf[..n]);
                            let first_line = req_text.lines().next().unwrap_or("");
                            let is_head = first_line.starts_with("HEAD ");
                            let path_ok = first_line.contains(" /fixture-tone5.wav ");
                            if !path_ok {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                                return;
                            }
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                                data.len()
                            );
                            if stream.write_all(header.as_bytes()).is_err() {
                                return;
                            }
                            if !is_head {
                                let seq = gets.fetch_add(1, Ordering::SeqCst);
                                let delay = if seq >= 2 {
                                    throttle_ms_after_first_get
                                } else {
                                    0
                                };
                                for chunk in data.chunks(4096) {
                                    if stop_conn.load(Ordering::SeqCst) {
                                        break;
                                    }
                                    if stream.write_all(chunk).is_err() {
                                        break;
                                    }
                                    if delay > 0 {
                                        let _ = stream.flush();
                                        thread::sleep(Duration::from_millis(delay));
                                    }
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        (url, stop, handle)
    }

    fn make_synthetic_5s_wav() -> Vec<u8> {
        let sample_rate: u32 = 44100;
        let channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let num_samples = sample_rate as usize * 5;
        let data_bytes = (num_samples * channels as usize * 2) as u32;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * channels as u32 * (bits_per_sample as u32 / 8);
        out.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * (bits_per_sample / 8);
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits_per_sample.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let t = i as f64 / sample_rate as f64;
            let sample = ((2.0 * std::f64::consts::PI * 440.0 * t).sin() * 12000.0) as i16;
            out.extend_from_slice(&sample.to_le_bytes());
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    #[ignore = "requires explicitly supplied local yt-dlp and FFmpeg binaries"]
    fn real_engine_loopback_wav_end_to_end_when_env_configured() {
        let ytdlp_env = std::env::var("OC_TEST_YTDLP_BIN").expect("set OC_TEST_YTDLP_BIN");
        let ffmpeg_env = std::env::var("OC_TEST_FFMPEG_BIN").expect("set OC_TEST_FFMPEG_BIN");
        let ytdlp_bin = PathBuf::from(ytdlp_env);
        let ffmpeg_bin = PathBuf::from(ffmpeg_env);
        let ffprobe_bin = std::env::var("OC_TEST_FFPROBE_BIN").ok().map(PathBuf::from);

        // 1. Real yt-dlp status check
        let status = check_ytdlp_status(&[], Some(&ytdlp_bin), DEFAULT_STATUS_TIMEOUT);
        assert!(status.ok, "status failed: {:?}", status.error);
        eprintln!("loopback QA: yt-dlp version {:?}", status.version);
        assert_eq!(status.source, Some(YtdlpSource::Config));
        assert!(status.version.as_deref().is_some_and(|v| !v.is_empty()));

        let wav_bytes = make_synthetic_5s_wav();

        // 2. Production API MUST still reject the loopback URL.
        let (loopback_url, stop, server_handle) = spawn_ephemeral_wav_server(wav_bytes.clone(), 0);
        let prod_url = loopback_url;
        assert_eq!(
            parse_and_validate_url(&prod_url).unwrap_err().code,
            OnlineErrorCode::UnsupportedUrl
        );

        let target = ValidatedTarget::TestLoopback {
            url: prod_url.clone(),
            fallback_stem: "fixture-tone5".to_string(),
        };
        let cancel = AtomicBool::new(false);

        // 3. Real yt-dlp -J metadata resolve against local loopback WAV
        let resolved = resolve_target_with_runner(
            &target,
            &ytdlp_bin,
            Duration::from_secs(60),
            &cancel,
            &RealProcessRunner,
        )
        .unwrap();
        assert_eq!(resolved.pages.len(), 1);
        assert!(!resolved.title.is_empty());

        // 4. Real yt-dlp download + real FFmpeg single-pass transcode to mp3, flac, m4a & ogg
        let out_root =
            TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-real-out").unwrap();
        for (idx, fmt) in ["mp3", "flac", "m4a", "ogg"].iter().enumerate() {
            let req = OnlineConvertRequest {
                url: prod_url.clone(),
                preferred_title: Some("untrusted-hint".to_string()),
                output_dir: out_root.path().to_path_buf(),
                format: (*fmt).to_string(),
                quality: "320k".to_string(),
                ytdlp_path: Some(ytdlp_bin.clone()),
                bundled_ytdlp: Vec::new(),
                ffmpeg_bin: ffmpeg_bin.clone(),
                ffprobe_bin: ffprobe_bin.clone(),
                download_timeout: Duration::from_secs(60),
                transcode_timeout: Duration::from_secs(60),
            };
            let mut events = Vec::new();
            let res = download_and_convert_target_with_runner(
                &target,
                &req,
                &ytdlp_bin,
                &ffmpeg_bin,
                ffprobe_bin.as_deref(),
                &cancel,
                &mut |p| events.push(p),
                &RealProcessRunner,
            )
            .unwrap();

            assert_eq!(
                res.output_path,
                out_root.path().join(format!("fixture-tone5.{fmt}"))
            );
            assert!(res.output_path.is_file());
            assert!(fs::metadata(&res.output_path).unwrap().len() > 1000);
            assert!(events.iter().any(|e| e.stage == OnlineStage::Download));
            assert!(events.iter().any(|e| e.stage == OnlineStage::Encode));

            if let Some(ref probe) = ffprobe_bin {
                let dur = probe_local_duration(
                    &RealProcessRunner,
                    probe,
                    &res.output_path,
                    out_root.path(),
                    &cancel,
                )
                .expect("ffprobe must read transcoded output duration");
                assert!(
                    (4.8..=5.3).contains(&dur),
                    "expected ~5.0s output for {fmt}, got {dur}s"
                );
            }

            // 5. Existing output must NOT be overwritten (verified on first format to keep real test crisp)
            if idx == 0 {
                let before = fs::read(&res.output_path).unwrap();
                let dup = download_and_convert_target_with_runner(
                    &target,
                    &req,
                    &ytdlp_bin,
                    &ffmpeg_bin,
                    ffprobe_bin.as_deref(),
                    &cancel,
                    &mut |_| {},
                    &RealProcessRunner,
                )
                .unwrap_err();
                assert_eq!(dup.code, OnlineErrorCode::OutputExists);
                assert_eq!(fs::read(&res.output_path).unwrap(), before);
            }
        }

        eprintln!("loopback QA: mp3, flac, m4a, ogg and no-replace verified");
        let leftover_dirs: Vec<_> = fs::read_dir(out_root.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .collect();
        assert!(
            leftover_dirs.is_empty(),
            "leftover staging dirs: {leftover_dirs:?}"
        );

        stop.store(true, Ordering::SeqCst);
        server_handle.join().unwrap();

        // 6. Real cancellation during throttled loopback download kills yt-dlp tree & cleans up
        let (slow_url, slow_stop, slow_handle) = spawn_ephemeral_wav_server(wav_bytes, 40);
        let slow_target = ValidatedTarget::TestLoopback {
            url: slow_url.clone(),
            fallback_stem: "cancelled-track".to_string(),
        };
        let cancel_out =
            TempDirGuard::create_in(&std::env::temp_dir(), "oc-online-real-cancel").unwrap();
        let cancel_req = OnlineConvertRequest {
            url: slow_url,
            preferred_title: Some("Cancelled Track".to_string()),
            output_dir: cancel_out.path().to_path_buf(),
            format: "mp3".to_string(),
            quality: "320k".to_string(),
            ytdlp_path: Some(ytdlp_bin.clone()),
            bundled_ytdlp: Vec::new(),
            ffmpeg_bin: ffmpeg_bin.clone(),
            ffprobe_bin: ffprobe_bin.clone(),
            download_timeout: Duration::from_secs(60),
            transcode_timeout: Duration::from_secs(60),
        };
        let live_cancel = Arc::new(AtomicBool::new(false));
        let cancel_trigger = live_cancel.clone();
        let t_cancel = Instant::now();
        eprintln!("loopback QA: starting throttled cancellation");
        let err = download_and_convert_target_with_runner(
            &slow_target,
            &cancel_req,
            &ytdlp_bin,
            &ffmpeg_bin,
            ffprobe_bin.as_deref(),
            &live_cancel,
            &mut |p| {
                if p.stage == OnlineStage::Download && p.percent.unwrap_or(0.0) > 0.0 {
                    cancel_trigger.store(true, Ordering::SeqCst);
                }
            },
            &RealProcessRunner,
        )
        .unwrap_err();
        slow_stop.store(true, Ordering::SeqCst);
        slow_handle.join().unwrap();

        assert_eq!(err.code, OnlineErrorCode::Cancelled);
        assert!(t_cancel.elapsed() < Duration::from_secs(15));
        assert_eq!(
            fs::read_dir(cancel_out.path()).unwrap().count(),
            0,
            "cancelled run must leave zero files or staging dirs"
        );
    }
}

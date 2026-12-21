//! Lyrics decoding, local lookup, conservative fuzzy matching, and 3-source
//! online lyrics/cover resolver (NetEase -> KuGou `song_search_v2` -> QQ `smartbox`).
//!
//! 1:1 port of `src/main/{krc-decoder,netease-lyric-parser,netease-lyric-lookup,
//! netease-lyric-resolve,lyric-matcher,kugou-lyric-http,qq-lyric-http,multi-source-meta}.js`.

use crate::crypto_util::{decode_base64_clean, sniff_image_ext, Result};
use flate2::read::ZlibDecoder;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DEFAULT_THRESHOLD: f64 = 0.72;
const MAX_COVER_BYTES: usize = 5 * 1024 * 1024;
const KRC_MAGIC: &[u8; 4] = b"krc1";
const KRC_XOR_KEY: [u8; 16] = [64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105];

fn format_ts(millis: i64) -> String {
    let total_cs = (millis.max(0)) / 10;
    let minutes = total_cs / 6000;
    let seconds = (total_cs % 6000) / 100;
    let cs = total_cs % 100;
    format!("[{minutes:02}:{seconds:02}.{cs:02}]")
}

pub fn decode_krc_to_lrc(bytes: &[u8]) -> Result<Option<String>> {
    if bytes.len() < 4 || &bytes[..4] != KRC_MAGIC {
        return Err("Invalid KRC magic".to_string());
    }
    let dec: Vec<u8> = bytes[4..]
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KRC_XOR_KEY[i % KRC_XOR_KEY.len()])
        .collect();
    let mut zlib = ZlibDecoder::new(dec.as_slice());
    let mut text = String::new();
    zlib.read_to_string(&mut text)
        .map_err(|e| format!("KRC zlib decompress failed: {e}"))?;
    Ok(krc_text_to_lrc(&text))
}

fn krc_text_to_lrc(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let header_keep = Regex::new(r"(?i)^\[(ti|ar|al|by|offset):").unwrap();
    let header_skip = Regex::new(r"(?i)^\[(language|id|hash|total|sign):").unwrap();
    let timed_re = Regex::new(r"^\[(\d+),(\d+)\](.*)$").unwrap();
    let syl_re = Regex::new(r"<\d+,\d+,\d+>").unwrap();

    let mut headers = Vec::new();
    let mut timed = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if header_skip.is_match(t) {
            continue;
        }
        if header_keep.is_match(t) {
            headers.push(t.to_string());
            continue;
        }
        if let Some(cap) = timed_re.captures(t) {
            if let Ok(ms) = cap[1].parse::<i64>() {
                let body = syl_re.replace_all(&cap[3], "").trim().to_string();
                if !body.is_empty() {
                    timed.push(format!("{}{body}", format_ts(ms)));
                }
            }
        }
    }
    headers.extend(timed);
    if headers.is_empty() { None } else { Some(headers.join("\n")) }
}

fn decode_html_entities(text: &str) -> String {
    let mut s = text
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ");
    let dec_re = Regex::new(r"&#(\d+);").unwrap();
    s = dec_re
        .replace_all(&s, |cap: &regex::Captures<'_>| {
            cap[1]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| cap[0].to_string())
        })
        .into_owned();
    let hex_re = Regex::new(r"&#x([0-9a-fA-F]+);").unwrap();
    s = hex_re
        .replace_all(&s, |cap: &regex::Captures<'_>| {
            u32::from_str_radix(&cap[1], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| cap[0].to_string())
        })
        .into_owned();
    s.replace("&amp;", "&")
}

fn is_pure_music_placeholder(text: &str) -> bool {
    let ts_re = Regex::new(r"\[\d{2}:\d{2}(?:\.\d{1,3})?\]").unwrap();
    let pats = [
        "纯音乐",
        "暂无歌词",
        "没有填词",
        "没有歌词",
    ];
    let mut has_content = false;
    for line in text.lines() {
        let content = ts_re.replace_all(line.trim(), "").trim().to_string();
        if content.is_empty() {
            continue;
        }
        has_content = true;
        if !pats.iter().any(|p| content.contains(p)) {
            return false;
        }
    }
    has_content
}

fn looks_like_lrc(body: &str) -> bool {
    let ts_start = Regex::new(r"^\[\d{2}:\d{2}").unwrap();
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    !lines.is_empty()
        && !lines.iter().any(|l| l.starts_with('{'))
        && lines.iter().any(|l| ts_start.is_match(l))
}

fn parse_nested_line(line: &str) -> Option<String> {
    if !line.starts_with('{') {
        return None;
    }
    let val: Value = serde_json::from_str(line).ok()?;
    let millis = val.get("t").and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse::<f64>().ok()))?;
    if !millis.is_finite() || millis < 0.0 {
        return None;
    }
    let mut text = String::new();
    if let Some(parts) = val.get("c").and_then(|v| v.as_array()) {
        for p in parts {
            if let Some(tx) = p.get("tx").and_then(|v| v.as_str()) {
                text.push_str(tx);
            }
        }
    }
    Some(format!("{}{text}", format_ts(millis as i64)))
}

fn convert_body(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if looks_like_lrc(trimmed) {
        return Some(trimmed.replace("\r\n", "\n"));
    }
    let mut out = Vec::new();
    for line in trimmed.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match parse_nested_line(line) {
            Some(l) => out.push(l),
            None => return if out.is_empty() { None } else { Some(out.join("\n")) },
        }
    }
    if out.is_empty() { None } else { Some(out.join("\n")) }
}

fn parse_lrc_ts_ms(line: &str) -> Option<i64> {
    let re = Regex::new(r"^\[(\d{2}):(\d{2}(?:\.\d{1,3})?)\]").unwrap();
    let cap = re.captures(line)?;
    let min = cap[1].parse::<f64>().ok()?;
    let sec = cap[2].parse::<f64>().ok()?;
    Some(((min * 60.0 + sec) * 1000.0).round() as i64)
}

fn merge_lrc_with_translation(orig: &str, trans: &str) -> String {
    if trans.trim().is_empty() {
        return orig.to_string();
    }
    let mut headers = Vec::new();
    let mut timed: Vec<(i64, bool, usize, String)> = Vec::new();
    for (idx, line) in orig.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        match parse_lrc_ts_ms(line) {
            Some(ts) => timed.push((ts, false, idx, line.to_string())),
            None => headers.push(line.to_string()),
        }
    }
    for (idx, line) in trans.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        if let Some(ts) = parse_lrc_ts_ms(line) {
            timed.push((ts, true, idx, line.to_string()));
        }
    }
    timed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    headers.extend(timed.into_iter().map(|e| e.3));
    headers.join("\n")
}

fn lyric_text(node: Option<&Value>) -> Option<String> {
    let n = node?;
    if let Some(s) = n.as_str() {
        if !s.trim().is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(obj) = n.as_object() {
        if let Some(s) = obj.get("lyric").and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

pub fn to_lrc_bytes(input: &[u8]) -> Option<String> {
    if input.len() >= 4 && &input[..4] == KRC_MAGIC {
        return decode_krc_to_lrc(input).ok().flatten();
    }
    let text = std::str::from_utf8(input).ok()?;
    to_lrc_str(text)
}

pub fn to_lrc_str(input: &str) -> Option<String> {
    let text = input.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return None;
    }
    let (body, translated) = if text.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<Value>(text) {
            if val.get("nolyric").and_then(|v| v.as_bool()) == Some(true)
                || val.get("uncollected").and_then(|v| v.as_bool()) == Some(true)
            {
                return None;
            }
            if let Some(lrc_node) = val.get("lrc") {
                let Some(b) = lyric_text(Some(lrc_node)) else {
                    return None;
                };
                let tr = lrc_node
                    .get("tlyric")
                    .and_then(|t| lyric_text(Some(t)))
                    .or_else(|| lyric_text(val.get("tlyric")));
                (b, tr)
            } else {
                (text.to_string(), None)
            }
        } else {
            (text.to_string(), None)
        }
    } else {
        (text.to_string(), None)
    };

    let mut out = convert_body(&body)?;
    if let Some(tr) = translated {
        if let Some(tr_lrc) = convert_body(&tr) {
            out = merge_lrc_with_translation(&out, &tr_lrc);
        }
    }
    out = decode_html_entities(&out);
    if is_pure_music_placeholder(&out) {
        return None;
    }
    Some(out)
}

// === Local NetEase lyric lookup ===

pub fn default_netease_lyric_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = Path::new(&local).join("Netease").join("CloudMusic");
        if p.exists() {
            roots.push(p);
        }
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let hp = Path::new(&home);
        for rel in [
            "Library/Containers/com.netease.163music/Data",
            ".config/NetEase/Cloud Music",
        ] {
            let p = hp.join(rel);
            if p.exists() {
                roots.push(p);
            }
        }
    }
    roots
}

pub fn find_netease_local_lrc(music_id: &str) -> Option<String> {
    let id = music_id.trim();
    if id.is_empty() {
        return None;
    }
    for root in default_netease_lyric_roots() {
        for rel in [
            Path::new("LrcDownload").join(id),
            Path::new("LrcCache").join(id),
            PathBuf::from(id),
        ] {
            if let Ok(bytes) = fs::read(root.join(rel)) {
                if let Some(lrc) = to_lrc_bytes(&bytes) {
                    return Some(lrc);
                }
            }
        }
    }
    None
}

// === Conservative fuzzy matcher ===

#[derive(Debug, Clone)]
pub struct TrackQuery {
    pub title: String,
    pub artist: String,
    pub duration_sec: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct TrackCandidate {
    pub id: String,
    pub mid: String,
    pub hash: String,
    pub title: String,
    pub artist: String,
    pub duration_sec: Option<f64>,
    pub cover_url: Option<String>,
}

pub fn normalize_text(value: &str) -> String {
    let noise = Regex::new(r"(?i)[\(\[（【《](?:hq|sq|hires|hi-res|lossless|flac|mp3|320k|128k|无损|高品质|试听|官方版|原版|正式版|歌词版)[\)\]）】》]").unwrap();
    let punct = Regex::new(r#"[·•.,!?，。！？；;：:\-—–_/\\()\[\]{}（）【】《》"“”]+"#).unwrap();
    let ws = Regex::new(r"\s+").unwrap();
    let lower = value.to_lowercase();
    let s = noise.replace_all(&lower, " ");
    let s = s.replace(['\u{2018}', '\u{2019}', '`'], "'");
    let s = punct.replace_all(&s, " ");
    ws.replace_all(&s, " ").trim().to_string()
}

pub fn parse_filename_query(filename: &str) -> (String, String) {
    let base = Path::new(filename)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext_re = Regex::new(r"(?i)\.(kgg\.flac|[^.]+)$").unwrap();
    let noise = Regex::new(r"(?i)[\(\[（【《](?:hq|sq|hires|hi-res|lossless|flac|mp3|320k|128k|无损|高品质|试听|官方版|原版|正式版|歌词版)[\)\]）】》]").unwrap();
    let ws = Regex::new(r"\s+").unwrap();
    let stem = ext_re.replace(&base, "");
    let stem = noise.replace_all(&stem, " ");
    let stem = ws.replace_all(&stem, " ").trim().to_string();
    if stem.is_empty() {
        return (String::new(), String::new());
    }
    let sep = Regex::new(r"^(.+?)\s[-–—]\s(.+)$").unwrap();
    if let Some(cap) = sep.captures(&stem) {
        return (cap[1].trim().to_string(), cap[2].trim().to_string());
    }
    (String::new(), stem)
}

pub fn dice_similarity(a_raw: &str, b_raw: &str) -> f64 {
    let a: Vec<char> = normalize_text(a_raw).chars().filter(|c| !c.is_whitespace()).collect();
    let b: Vec<char> = normalize_text(b_raw).chars().filter(|c| !c.is_whitespace()).collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.len() == 1 || b.len() == 1 {
        let sa: String = a.iter().collect();
        let sb: String = b.iter().collect();
        return if sa.contains(&sb) || sb.contains(&sa) { 0.5 } else { 0.0 };
    }
    let mut bigrams: HashMap<(char, char), usize> = HashMap::new();
    for w in a.windows(2) {
        *bigrams.entry((w[0], w[1])).or_insert(0) += 1;
    }
    let mut overlap = 0usize;
    for w in b.windows(2) {
        if let Some(cnt) = bigrams.get_mut(&(w[0], w[1])) {
            if *cnt > 0 {
                overlap += 1;
                *cnt -= 1;
            }
        }
    }
    (2.0 * overlap as f64) / ((a.len() - 1 + b.len() - 1) as f64)
}

fn variant_penalty(q_title: &str, c_title: &str) -> f64 {
    let q = normalize_text(q_title);
    let c = normalize_text(c_title);
    for tok in [
        "live", "现场", "remix", "dj", "翻唱", "伴奏", "instrumental",
        "karaoke", "治愈版", "变速", "慢摇", "钢琴版", "纯音乐", "cover", "demo",
    ] {
        if c.contains(tok) && !q.contains(tok) {
            return 0.25;
        }
    }
    0.0
}

fn duration_score(q_sec: Option<f64>, c_sec: Option<f64>) -> Option<f64> {
    let (q, c) = (q_sec?, c_sec?);
    if !q.is_finite() || q <= 0.0 || !c.is_finite() || c <= 0.0 {
        return None;
    }
    let diff = (q - c).abs();
    Some(if diff <= 2.0 {
        1.0
    } else if diff <= 5.0 {
        0.9
    } else if diff <= 10.0 {
        0.7
    } else if diff <= 20.0 {
        0.35
    } else {
        0.0
    })
}

pub fn score_candidate(query: &TrackQuery, cand: &TrackCandidate) -> f64 {
    let mut title_sim = dice_similarity(&query.title, &cand.title);
    let mut artist_sim = if !query.artist.is_empty() && !cand.artist.is_empty() {
        Some(dice_similarity(&query.artist, &cand.artist))
    } else {
        None
    };

    if !query.artist.is_empty() {
        let swap_t = dice_similarity(&query.artist, &cand.title);
        let swap_a = if !cand.artist.is_empty() { dice_similarity(&query.title, &cand.artist) } else { 0.0 };
        if swap_t * 0.6 + swap_a * 0.4 > title_sim * 0.6 + artist_sim.unwrap_or(0.0) * 0.4 {
            title_sim = swap_t;
            artist_sim = Some(swap_a);
        }
    } else if !cand.artist.is_empty() {
        let q_norm = normalize_text(&query.title);
        let ct = normalize_text(&cand.title);
        let ca = normalize_text(&cand.artist);
        if !q_norm.is_empty() && q_norm.contains(&ct) && q_norm.contains(&ca) {
            title_sim = title_sim.max(0.95);
            artist_sim = Some(0.95);
        } else {
            let comb = dice_similarity(&query.title, &format!("{} {}", cand.title, cand.artist));
            title_sim = title_sim.max(comb);
        }
    }

    let dur_sim = duration_score(query.duration_sec, cand.duration_sec);
    if dur_sim == Some(0.0) {
        return 0.0; // hard >20s duration gate
    }
    let mut w_sum = title_sim * 0.55;
    let mut w_tot = 0.55;
    if let Some(a) = artist_sim {
        w_sum += a * 0.25;
        w_tot += 0.25;
    }
    if let Some(d) = dur_sim {
        w_sum += d * 0.20;
        w_tot += 0.20;
    }
    let mut score = w_sum / w_tot;
    score -= variant_penalty(&query.title, &cand.title);
    score.clamp(0.0, 1.0)
}

pub fn pick_best_candidate<'a>(
    query: &TrackQuery,
    cands: &'a [TrackCandidate],
    threshold: f64,
) -> Option<(&'a TrackCandidate, f64)> {
    let mut best: Option<(&TrackCandidate, f64)> = None;
    for c in cands {
        let s = score_candidate(query, c);
        if best.map(|(_, bs)| s > bs).unwrap_or(true) {
            best = Some((c, s));
        }
    }
    best.filter(|(_, s)| *s >= threshold)
}

// === Live HTTP resolvers ===

fn http_agent() -> ureq::Agent {
    crate::crypto_util::http_agent()
}

fn http_get_text(url: &str, referer: Option<&str>) -> Option<String> {
    let mut req = http_agent().get(url).set("User-Agent", "Mozilla/5.0");
    if let Some(r) = referer {
        req = req.set("Referer", r);
    }
    let resp = req.call().ok()?;
    if resp.status() < 200 || resp.status() > 299 {
        return None;
    }
    resp.into_string().ok()
}

fn http_get_bytes(url: &str, referer: Option<&str>) -> Option<Vec<u8>> {
    let mut req = http_agent().get(url).set("User-Agent", "Mozilla/5.0");
    if let Some(r) = referer {
        req = req.set("Referer", r);
    }
    let resp = req.call().ok()?;
    if resp.status() < 200 || resp.status() > 299 {
        return None;
    }
    let mut buf = Vec::new();
    resp.into_reader()
        .take((MAX_COVER_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > MAX_COVER_BYTES { None } else { Some(buf) }
}

pub fn fetch_netease_lyric(music_id: &str) -> Option<String> {
    let url = format!(
        "https://music.163.com/api/song/lyric?id={}&lv=-1&kv=-1&tv=-1",
        urlencoding::encode(music_id.trim())
    );
    let body = http_get_text(&url, Some("https://music.163.com/"))?;
    to_lrc_str(&body)
}

fn search_netease(keyword: &str) -> Vec<TrackCandidate> {
    let url = format!(
        "https://music.163.com/api/search/get?s={}&type=1&limit=5",
        urlencoding::encode(keyword.trim())
    );
    let Some(body) = http_get_text(&url, Some("https://music.163.com/")) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&body) else {
        return Vec::new();
    };
    let Some(songs) = val.get("result").and_then(|r| r.get("songs")).and_then(|s| s.as_array()) else {
        return Vec::new();
    };
    songs
        .iter()
        .filter_map(|s| {
            let id = s.get("id").map(|v| match v {
                Value::Number(n) => n.to_string(),
                Value::String(st) => st.clone(),
                _ => String::new(),
            })?;
            if id.is_empty() {
                return None;
            }
            let artist = s
                .get("artists")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.get("name").and_then(|v| v.as_str()))
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .unwrap_or_default();
            let dur = s
                .get("duration")
                .and_then(|v| v.as_f64())
                .filter(|&d| d > 0.0)
                .map(|d| d / 1000.0);
            Some(TrackCandidate {
                id,
                mid: String::new(),
                hash: String::new(),
                title: s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                artist,
                duration_sec: dur,
                cover_url: None,
            })
        })
        .collect()
}

fn fetch_netease_cover_url(music_id: &str) -> Option<String> {
    let enc = urlencoding::encode(music_id.trim());
    let url = format!("https://music.163.com/api/song/detail/?id={enc}&ids=%5B{enc}%5D");
    let body = http_get_text(&url, Some("https://music.163.com/"))?;
    let val: Value = serde_json::from_str(&body).ok()?;
    let pic = val
        .get("songs")?
        .as_array()?
        .first()?
        .get("album")?
        .get("picUrl")?
        .as_str()?;
    if pic.is_empty() {
        return None;
    }
    let https = if let Some(rest) = pic.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        pic.to_string()
    };
    Some(format!("{https}?param=500y500"))
}

fn search_kugou(keyword: &str) -> Vec<TrackCandidate> {
    let url = format!(
        "https://songsearch.kugou.com/song_search_v2?keyword={}&page=1&pagesize=5&platform=WebFilter",
        urlencoding::encode(keyword.trim())
    );
    let Some(body) = http_get_text(&url, None) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&body) else {
        return Vec::new();
    };
    if val.get("status").and_then(|v| v.as_i64()) != Some(1) {
        return Vec::new();
    }
    let Some(lists) = val.get("data").and_then(|d| d.get("lists")).and_then(|l| l.as_array()) else {
        return Vec::new();
    };
    let tag_re = Regex::new(r"<[^>]+>").unwrap();
    lists
        .iter()
        .filter_map(|item| {
            let hash = item
                .get("FileHash")
                .or_else(|| item.get("HQFileHash"))
                .or_else(|| item.get("SQFileHash"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = tag_re
                .replace_all(item.get("SongName").and_then(|v| v.as_str()).unwrap_or(""), "")
                .into_owned();
            if hash.is_empty() && title.is_empty() {
                return None;
            }
            let artist = tag_re
                .replace_all(item.get("SingerName").and_then(|v| v.as_str()).unwrap_or(""), "")
                .into_owned();
            let cover_url = item
                .get("Image")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.replace("{size}", "400"))
                .map(|s| match s.strip_prefix("http://") {
                    Some(rest) => format!("https://{rest}"),
                    None => s,
                });
            let duration_sec = item
                .get("Duration")
                .and_then(|v| v.as_f64())
                .filter(|&d| d > 0.0);
            Some(TrackCandidate {
                id: String::new(),
                mid: String::new(),
                hash,
                title,
                artist,
                duration_sec,
                cover_url,
            })
        })
        .collect()
}

fn fetch_kugou_lyric_by_hash(hash: &str) -> Option<String> {
    let url = format!(
        "https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash={}",
        urlencoding::encode(hash.trim())
    );
    let body = http_get_text(&url, None)?;
    let val: Value = serde_json::from_str(&body).ok()?;
    if val.get("status").and_then(|v| v.as_i64()) != Some(200) {
        return None;
    }
    let first = val.get("candidates")?.as_array()?.first()?;
    let id = first.get("id")?.as_str()?;
    let accesskey = first.get("accesskey")?.as_str()?;
    let dl_url = format!(
        "https://lyrics.kugou.com/download?ver=1&client=pc&id={}&accesskey={}&fmt=lrc&charset=utf8",
        urlencoding::encode(id),
        urlencoding::encode(accesskey)
    );
    let dl_body = http_get_text(&dl_url, None)?;
    let dl_val: Value = serde_json::from_str(&dl_body).ok()?;
    if dl_val.get("status").and_then(|v| v.as_i64()) != Some(200) {
        return None;
    }
    let content = dl_val.get("content")?.as_str()?;
    let raw = decode_base64_clean(content).ok()?;
    if raw.len() >= 4 && &raw[..4] == KRC_MAGIC {
        decode_krc_to_lrc(&raw).ok().flatten()
    } else {
        std::str::from_utf8(&raw)
            .ok()
            .map(|s| s.trim_start_matches('\u{feff}').trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

fn search_qq(keyword: &str) -> Vec<TrackCandidate> {
    let url = format!(
        "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key={}&format=json",
        urlencoding::encode(keyword.trim())
    );
    let Some(body) = http_get_text(&url, Some("https://y.qq.com/")) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&body) else {
        return Vec::new();
    };
    if val.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return Vec::new();
    }
    let Some(items) = val
        .get("data")
        .and_then(|d| d.get("song"))
        .and_then(|s| s.get("itemlist"))
        .and_then(|a| a.as_array())
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let mid = item.get("mid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if mid.is_empty() {
                return None;
            }
            Some(TrackCandidate {
                id: String::new(),
                mid,
                hash: String::new(),
                title: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                artist: item.get("singer").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                duration_sec: None,
                cover_url: None,
            })
        })
        .collect()
}

fn enrich_qq_candidates(mut cands: Vec<TrackCandidate>) -> Vec<TrackCandidate> {
    cands.truncate(3);
    for c in &mut cands {
        let url = format!(
            "https://c.y.qq.com/v8/fcg-bin/fcg_play_single_song.fcg?songmid={}&format=json",
            urlencoding::encode(&c.mid)
        );
        if let Some(body) = http_get_text(&url, Some("https://y.qq.com/")) {
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                if let Some(item) = val.get("data").and_then(|d| d.as_array()).and_then(|a| a.first()) {
                    c.duration_sec = item.get("interval").and_then(|v| v.as_f64()).filter(|&d| d > 0.0);
                    if let Some(amid) = item
                        .get("album")
                        .and_then(|a| a.get("mid"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        c.cover_url = Some(format!(
                            "https://y.gtimg.cn/music/photo_new/T002R500x500M000{}.jpg",
                            urlencoding::encode(amid)
                        ));
                    }
                }
            }
        }
    }
    cands
}

fn fetch_qq_lyric(songmid: &str) -> Option<String> {
    let url = format!(
        "https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={}&format=json&nobase64=1",
        urlencoding::encode(songmid.trim())
    );
    let body = http_get_text(&url, Some("https://y.qq.com/"))?;
    let val: Value = serde_json::from_str(&body).ok()?;
    if val.get("retcode").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let lyric = val.get("lyric")?.as_str()?.trim();
    if lyric.is_empty() {
        return None;
    }
    to_lrc_str(lyric).or_else(|| Some(lyric.to_string()))
}

pub fn build_query(title: Option<&str>, artist: Option<&str>, filename: &str, duration_sec: f64) -> TrackQuery {
    let (fa, ft) = if title.unwrap_or("").is_empty() || artist.unwrap_or("").is_empty() {
        parse_filename_query(filename)
    } else {
        (String::new(), String::new())
    };
    TrackQuery {
        title: title.filter(|s| !s.is_empty()).unwrap_or(&ft).trim().to_string(),
        artist: artist.filter(|s| !s.is_empty()).unwrap_or(&fa).trim().to_string(),
        duration_sec: if duration_sec > 0.0 { Some(duration_sec) } else { None },
    }
}

pub fn resolve_multi_source_lyric(query: &TrackQuery, threshold: f64) -> Option<(String, &'static str)> {
    let keyword = [query.title.as_str(), query.artist.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if keyword.is_empty() {
        return None;
    }
    let ncm = search_netease(&keyword);
    if let Some((hit, _)) = pick_best_candidate(query, &ncm, threshold) {
        if let Some(lrc) = fetch_netease_lyric(&hit.id) {
            return Some((lrc, "netease"));
        }
    }
    let kg = search_kugou(&keyword);
    if let Some((hit, _)) = pick_best_candidate(query, &kg, threshold) {
        if !hit.hash.is_empty() {
            if let Some(lrc) = fetch_kugou_lyric_by_hash(&hit.hash) {
                return Some((lrc, "kugou"));
            }
        }
    }
    let qq = enrich_qq_candidates(search_qq(&keyword));
    if let Some((hit, _)) = pick_best_candidate(query, &qq, threshold) {
        if let Some(lrc) = fetch_qq_lyric(&hit.mid) {
            return Some((lrc, "qq"));
        }
    }
    None
}

pub fn resolve_multi_source_cover(
    music_id: Option<&str>,
    query: &TrackQuery,
    dest_base: &Path,
    threshold: f64,
) -> Option<(PathBuf, &'static str)> {
    let save_img = |url: &str, referer: Option<&str>, src: &'static str| -> Option<(PathBuf, &'static str)> {
        let bytes = http_get_bytes(url, referer)?;
        let ext = sniff_image_ext(&bytes)?;
        let out_path = PathBuf::from(format!("{}.{ext}", dest_base.display()));
        fs::write(&out_path, bytes).ok()?;
        Some((out_path, src))
    };

    if let Some(mid) = music_id.filter(|s| !s.is_empty()) {
        if let Some(pic) = fetch_netease_cover_url(mid) {
            if let Some(hit) = save_img(&pic, Some("https://music.163.com/"), "netease") {
                return Some(hit);
            }
        }
    }

    let keyword = [query.title.as_str(), query.artist.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if keyword.is_empty() {
        return None;
    }

    let ncm = search_netease(&keyword);
    if let Some((hit, _)) = pick_best_candidate(query, &ncm, threshold) {
        if let Some(pic) = fetch_netease_cover_url(&hit.id) {
            if let Some(saved) = save_img(&pic, Some("https://music.163.com/"), "netease") {
                return Some(saved);
            }
        }
    }
    let kg = search_kugou(&keyword);
    if let Some((hit, _)) = pick_best_candidate(query, &kg, threshold) {
        if let Some(url) = hit.cover_url.as_deref() {
            if let Some(saved) = save_img(url, None, "kugou") {
                return Some(saved);
            }
        }
    }
    let qq = enrich_qq_candidates(search_qq(&keyword));
    if let Some((hit, _)) = pick_best_candidate(query, &qq, threshold) {
        if let Some(url) = hit.cover_url.as_deref() {
            if let Some(saved) = save_img(url, Some("https://y.qq.com/"), "qq") {
                return Some(saved);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_duration_gate_rejects_mismatch_over_20s() {
        let q = TrackQuery {
            title: "Song".to_string(),
            artist: "Demo Artist".to_string(),
            duration_sec: Some(2.0),
        };
        let c = TrackCandidate {
            id: "1".to_string(),
            mid: String::new(),
            hash: String::new(),
            title: "Song".to_string(),
            artist: "Demo Artist".to_string(),
            duration_sec: Some(259.7),
            cover_url: None,
        };
        assert_eq!(score_candidate(&q, &c), 0.0);
        assert!(pick_best_candidate(&q, &[c], DEFAULT_THRESHOLD).is_none());
    }

    #[test]
    fn parses_filename_and_merges_translated_lrc() {
        let (artist, title) = parse_filename_query("Demo Artist - Sample Song (Remix).mflac");
        assert_eq!(artist, "Demo Artist");
        assert_eq!(title, "Sample Song (Remix)");

        let json = r#"{"lrc":{"lyric":"[00:01.00]Hello\n[00:05.00]World"},"tlyric":{"lyric":"[00:01.00]你好\n[00:05.00]世界"}}"#;
        let merged = to_lrc_str(json).unwrap();
        assert_eq!(merged, "[00:01.00]Hello\n[00:01.00]你好\n[00:05.00]World\n[00:05.00]世界");
    }

    #[test]
    fn filters_pure_music_placeholder() {
        assert!(to_lrc_str("[00:00.00]纯音乐，请欣赏").is_none());
    }
}

/**
 * OpenConverter renderer — vanilla JS, no framework. Talks to main via window.api.
 *
 * Rendering model: the queue is *keyed* — each file owns one <li> that is
 * created once and updated in place, so CSS transitions (progress bars,
 * status colour, enter/leave) actually animate instead of being torn down
 * on every state change.
 */

import { mountIslands, remountAppearanceLabels } from './ui/islands.jsx';
import { mountPills, refreshPillLabels } from './ui/pill.js';
import copy from '../shared/ui-copy.js';
import swipe from '../shared/swipe-math.js';

const api = window.api;

const state = {
  files: [], // { id, path, name, status: 'pending'|'queued'|'decrypt'|'encode'|'done'|'error'|'cancelled', progress, outputPath, error, durationMs }
  outputDir: '',
  format: 'mp3',
  quality: '320k',
  language: 'auto',
  theme: 'system',
  systemDark: true,
  reduceMotion: false,
  autoClearDone: false,
  decoders: null,
  ffmpeg: null, // { ok, version, error }
  ytdlp: null,  // { ok, bin, source, version, error }
  savedYtdlpPath: '',
  ytdlpCheckSeq: 0,
  converting: false,
  view: 'convert',
  linkResolved: null, // { platform, url, title, bvid, pages } from links:resolve
  linkResolvedInput: '',
};

const onlineState = {
  resolved: null,
  resolvedInput: '',
  format: state.format,
  quality: state.quality,
  outputDir: state.outputDir,
};

// ---------- translations ----------
const TRANSLATIONS = {
  en: {
    nav_convert: 'Convert',
    nav_online: 'Online',
    nav_history: 'History',
    nav_settings: 'Settings',
    nav_about: 'About',
    title_convert_audio: 'Convert audio',
    title_online: 'Online parsing',
    title_history: 'History',
    title_settings: 'Settings',
    title_about: 'About',
    label_format: 'Format',
    label_quality: 'Quality',
    label_language: 'Language',
    lang_auto: 'Auto',
    label_theme: 'Theme',
    theme_system: 'System',
    theme_dark: 'Dark',
    theme_light: 'Light',
    label_output: 'Output:',
    btn_choose_folder: 'Choose folder',
    btn_open_folder: 'Open output folder',
    ekey_panel_title: 'QQ Music',
    ekey_placeholder: 'EKey',
    btn_save: 'Save',
    btn_browse: 'Browse',
    btn_update_ytdlp: 'Update yt-dlp',
    btn_check_ytdlp: 'Check yt-dlp',
    online_options_title: 'Output',
    online_start: 'Start conversion',
    online_cover_title: 'Fetch cover fallback',
    lyric_threshold_label: 'Match threshold',
    warn_flac_repaired: 'FLAC tail anomaly repaired losslessly ({reason})',
    warn_flac_corrupt: 'FLAC integrity check warned ({reason})',
    toast_ytdlp_updated: 'yt-dlp updated to {version} (SHA-256 verified)',
    toast_ytdlp_latest: 'yt-dlp is already up to date ({version})',
    qq_cookie_placeholder: 'Cookie',
    btn_scan_qq_memory: 'Scan',
    ekey_hint: 'Only .mflac / .mgg. Scan while QQ Music is open.',
    dropzone_text: 'Drop here',
    dropzone_hint_or: 'or',
    dropzone_hint_browse: 'browse files',
    dropzone_hint_choose: '',
    drop_overlay_text: 'Release to add files',
    queue_title: 'Queue',
    btn_add_more: 'Add files',
    btn_clear_all: 'Clear all',
    btn_clear_done: 'Clear finished',
    btn_convert: 'Convert',
    btn_convert_files: 'file(s)',
    btn_converting: 'Converting…',
    btn_cancel: 'Cancel',
    btn_remove: 'Remove',
    btn_show_in_folder: 'Show in folder',
    toast_location_failed: 'Could not open the output location. Check that the folder exists and is accessible.',
    toast_location_fallback: 'Could not select the output file. Opened its folder instead.',
    btn_retry: 'Retry',
    summary_pending: '{n} waiting',
    summary_running: '{done}/{total} done',
    summary_done: '{done} done, {failed} failed',
    history_title: 'History',
    btn_clear_history: 'Clear history',
    history_empty: 'No conversion history yet',
    about_title: 'About',
    about_desc1: 'OpenConverter is a source-available audio format converter. Decryption and transcoding stay local; lyrics may GET the song id unless the switch is off. No audio is uploaded.',
    about_desc2: 'It supports encrypted formats (NCM, QMC, KGM, KWM, KGG) via pure-JavaScript decoders and uses ffmpeg for format conversion.',
    about_desc2_tauri: 'It uses a native Rust core (NCM, QMC, KGG, KGM, KWM, UC) with ffmpeg for local format conversion.',
    about_verified_formats: 'Supported formats',
    about_system_status: 'Status',
    appearance_title: 'Appearance',
    reduce_motion_label: 'Reduce motion',
    auto_clear_label: 'Remove finished files from the queue automatically',
    clear_dialog_title: 'Clear history?',
    clear_dialog_msg: 'This will delete all conversion records. Converted files will not be deleted.',
    btn_clear: 'Clear',
    output_not_set: 'Not set',
    supported_formats_prefix: 'Supported: ',
    about_verified_none: 'None yet',
    status_ncm: 'NCM — verified (byte-diff against Python ncmdump); tags & cover art embedded',
    status_qmc0: 'QMC0 / QMC3 / QMCFLAC / QMCOGG — verified (round-trip on real MP3)',
    status_qmcv2: 'QMCv2 (.mflac / .mgg / .bkc) — embedded keys (STag/QTag) or QQ Music Cookie',
    status_kgm: 'KGM / KGMA / VPR — implemented (round-trip on real MP3)',
    status_kwm: 'KWM — implemented (round-trip on real MP3)',
    status_kgg: 'KGG — implemented (v5 decrypter, requires database keys)',
    status_uc: 'UC — implemented (NetEase cache XOR 0xA3 restore)',
    ffmpeg_detected: 'ffmpeg {version} ready',
    ffmpeg_not_detected: 'ffmpeg not found — install it and restart',
    ffmpeg_pill_ok: 'ffmpeg {version}',
    ffmpeg_pill_missing: 'ffmpeg missing',
    toast_ekey_saved: 'QQ Music settings saved',
    toast_ekey_cleared: 'QQ Music settings cleared',
    toast_qq_scan_success: 'Cookie found! uin: {uin}',
    toast_history_cleared: 'History cleared',
    toast_history_load_failed: 'Failed to load history',
    toast_output_folder_required: 'Choose an output folder first',
    toast_ffmpeg_missing: 'ffmpeg was not found. Install ffmpeg to convert files.',
    toast_converted_success: 'Converted {count} file(s)',
    toast_converted_mixed: 'Converted {success}, {failed} failed',
    toast_converted_all_failed: 'All conversions failed',
    toast_cancelled: 'Conversion cancelled',
    toast_added: 'Added {count} file(s)',
    toast_skipped_unsupported: '{count} unsupported file(s) skipped',
    toast_formats_unavailable: 'Could not load supported formats. Add the files again to retry.',
    toast_init_failed: 'Init failed: {message}',
    toast_settings_saved: 'Settings saved',
    toast_truncated_warn: '{n} file(s) converted with a warning: output shorter than input',
    warn_truncated: 'Output {out}s is shorter than input {inSec}s — the input file may be incomplete',
    ytdlp_settings_advanced_hint: 'The Online page is the only place to resolve links. The bundled engine is used by default; an optional local executable override is available here.',
    ytdlp_advanced_summary: 'Advanced: local engine override',
    ytdlp_path_placeholder: 'yt-dlp path (optional; used for YouTube links)',
    ytdlp_path_placeholder_tauri: 'yt-dlp path (optional; leave empty to use PATH)',
    ytdlp_cookies_placeholder: 'cookies.txt path (optional; for login-required videos)',
    ytdlp_hint: 'Only used for YouTube links. Leave empty to use yt-dlp from PATH. Only for content you are authorized to access (no paywall/region/DRM bypass); cookies stay local and connect directly to the platform.',
    ytdlp_hint_tauri: 'Used for public single-video YouTube / Bilibili links (no login or cookies). Leave empty to use yt-dlp from PATH. Not auto-downloaded; get official releases at https://github.com/yt-dlp/yt-dlp/releases. Checking only verifies the local binary and does not guarantee site availability.',
    ytdlp_status_ok: 'yt-dlp {version} found ({source}) — local binary only; site availability still depends on the video',
    ytdlp_status_source_bundled: 'bundled',
    ytdlp_status_source_config: 'configured path',
    ytdlp_status_source_path: 'PATH',
    ytdlp_status_missing: 'yt-dlp not found. Configure a local binary or install from https://github.com/yt-dlp/yt-dlp/releases',
    ytdlp_status_error: 'yt-dlp check failed: {error}',
    ytdlp_status_unsaved: 'yt-dlp path changed — save settings to apply before resolving links',
    toast_ytdlp_unsaved: 'You have unsaved yt-dlp path changes in Settings. Save them first before resolving links.',
    status_ready: 'Ready',
    status_queued: 'Waiting',
    status_download: 'Downloading',
    status_decrypt: 'Decrypting',
    status_encode: 'Encoding',
    link_input_placeholder_tauri: 'https://www.bilibili.com/video/BV... · https://www.youtube.com/watch?v=... (full HTTPS single-video URL)',
    link_resolve: 'Resolve',
    link_add_selected: 'Add to queue',
    link_compliance: 'For personal study and authorized content only — no DRM or paywall circumvention.',
    link_compliance_tauri: 'Full HTTPS public single-video URLs only (YouTube watch/shorts/youtu.be, Bilibili /video/BV... with optional ?p=N; no bare BV IDs, b23.tv short links, playlists, live streams, or login/cookies). For authorized personal study only — no DRM or paywall circumvention.',
    link_platform_bilibili: 'Bilibili',
    link_platform_youtube: 'YouTube',
    toast_link_added: 'Added {count} item(s) from link',
    toast_link_no_selection: 'Select at least one part',
    toast_link_no_selection_tauri: 'Select the resolved video first',
    toast_link_input_changed: 'Link changed — resolve it again before adding to the queue',
    status_done: 'Done',
    status_error: 'Error',
    status_cancelled: 'Cancelled',
    status_success: 'Success',
    status_failed: 'Failed',
    time_just_now: 'Just now',
    time_mins_ago: '{mins}m ago',
    time_hours_ago: '{hours}h ago',
    time_days_ago: '{days}d ago',
    ncm_lyrics_title: 'Fetch lyrics',
    ncm_lyrics_hint: 'NetEase -> KuGou -> QQ fallback for lyrics & covers (threshold-gated). Connects directly to platforms; no audio or credentials uploaded.',
    kgg_panel_title: 'KuGou Music KGG Settings (required for .kgg / .kgg.flac)',
    kgg_autoscan_label: 'Auto scan',
    kgg_scan_now_btn: 'Scan now',
    kgg_import_btn: 'Import key',
    kgg_linux_warning: 'Linux cannot read the KuGou library. Import a key.',
    kgg_autoscan_hint: 'Scan local client\'s database to extract ekeys automatically. Or manually import your KGMusicV3.db / kgg.key file.',
    toast_kgg_scan_success: 'Scan complete: found {count} new keys (total {total})',
    toast_kgg_import_success: 'Import complete: added {count} keys (total {total})',
    toast_kgg_import_none: 'No new keys imported',
    needs_key: 'needs key',
  },
  zh: {
    nav_convert: '转换',
    nav_online: '在线解析',
    nav_history: '历史记录',
    nav_settings: '设置',
    nav_about: '关于',
    title_convert_audio: '音频格式转换',
    title_online: '在线解析',
    title_history: '转换历史',
    title_settings: '设置',
    title_about: '关于',
    label_format: '格式',
    label_quality: '音质',
    label_language: '语言',
    lang_auto: '自动 (Auto)',
    label_theme: '主题',
    theme_system: '跟随系统',
    theme_dark: '深色',
    theme_light: '浅色',
    label_output: '输出目录：',
    btn_choose_folder: '选择目录',
    btn_open_folder: '打开输出目录',
    ekey_panel_title: 'QQ 音乐',
    ekey_placeholder: 'EKey',
    btn_save: '保存',
    btn_browse: '浏览',
    btn_update_ytdlp: '在线更新',
    btn_check_ytdlp: '检测 yt-dlp',
    online_options_title: '输出',
    online_start: '开始转换',
    online_cover_title: '缺失封面时联网补全',
    lyric_threshold_label: '模糊匹配阈值',
    warn_flac_repaired: '检测到 FLAC 尾部异常，已无损重建修复（{reason}）',
    warn_flac_corrupt: 'FLAC 完整性校验异常（{reason}），建议核验输出播放',
    toast_ytdlp_updated: 'yt-dlp 已更新至 {version}（SHA-256 校验通过）',
    toast_ytdlp_latest: 'yt-dlp 已是最新版本（{version}）',
    qq_cookie_placeholder: 'Cookie',
    btn_scan_qq_memory: '扫描',
    ekey_hint: '仅 .mflac / .mgg 需要。QQ 音乐开着时可以扫描。',
    dropzone_text: '拖到这里',
    dropzone_hint_or: '或',
    dropzone_hint_browse: '浏览文件',
    dropzone_hint_choose: '',
    drop_overlay_text: '松开即可添加文件',
    queue_title: '等待队列',
    btn_add_more: '添加文件',
    btn_clear_all: '清空全部',
    btn_clear_done: '清除已完成',
    btn_convert: '开始转换',
    btn_convert_files: '个文件',
    btn_converting: '转换中…',
    btn_cancel: '取消',
    btn_remove: '移除',
    btn_show_in_folder: '在文件夹中显示',
    toast_location_failed: '无法打开输出位置，请检查文件夹是否存在且可访问。',
    toast_location_fallback: '未能选中输出文件，已打开其所在文件夹。',
    btn_retry: '重试',
    summary_pending: '{n} 个待处理',
    summary_running: '已完成 {done}/{total}',
    summary_done: '成功 {done} 个，失败 {failed} 个',
    history_title: '转换历史',
    btn_clear_history: '清除历史',
    history_empty: '暂无转换记录',
    about_title: '关于',
    about_desc1: 'OpenConverter 是一款跨平台轻量级音频格式转换与本地解码工具。解密与转码在本地完成；歌词默认可能按歌曲 id 向网易请求（可关闭）。不上传音频。',
    about_desc2: '项目基于纯 JavaScript 解码管线，支持各种加密格式 (NCM, QMC, KGM, KWM, KGG) 的本地直接解密，并使用 FFmpeg 进行转码。',
    about_desc2_tauri: '项目基于原生 Rust 核心解码管线，支持 NCM、QMC、KGG、KGM、KWM、UC 等加密格式本地解密，并调用 FFmpeg 完成转码。',
    about_verified_formats: '支持格式',
    about_system_status: '系统状态',
    appearance_title: '外观',
    reduce_motion_label: '减弱动画效果',
    auto_clear_label: '转换完成后自动从队列移除',
    clear_dialog_title: '清除历史记录？',
    clear_dialog_msg: '此操作将清除所有转换记录，已生成的音频文件不会被删除。',
    btn_clear: '清除',
    output_not_set: '未设置',
    supported_formats_prefix: '支持格式：',
    about_verified_none: '暂无',
    status_ncm: 'NCM — 已验证 (与 Python 版 ncmdump 逐字节比对一致)；自动写入歌曲信息与封面',
    status_qmc0: 'QMC0 / QMC3 / QMCFLAC / QMCOGG — 已验证 (真实 MP3 双向验证成功)',
    status_qmcv2: 'QMCv2 (.mflac / .mgg / .bkc) — 支持内嵌密钥 (STag/QTag) 或 QQ 音乐 Cookie 拉取',
    status_kgm: 'KGM / KGMA / VPR — 已实现 (真实 MP3 双向验证成功)',
    status_kwm: 'KWM — 已实现 (真实 MP3 双向验证成功)',
    status_kgg: 'KGG — 已实现 (v5 解密，需要导入密钥或 KGMusicV3.db)',
    status_uc: 'UC — 已实现 (网易云缓存 XOR 0xA3 还原)',
    ffmpeg_detected: 'ffmpeg {version} 已就绪',
    ffmpeg_not_detected: '未检测到 ffmpeg — 请安装后重启应用',
    ffmpeg_pill_ok: 'ffmpeg {version}',
    ffmpeg_pill_missing: '缺少 ffmpeg',
    toast_ekey_saved: 'QQ 音乐设置已保存',
    toast_ekey_cleared: 'QQ 音乐设置已清空',
    toast_qq_scan_success: '已成功提取 Cookie！uin: {uin}',
    toast_history_cleared: '历史记录已清除',
    toast_history_load_failed: '加载历史记录失败',
    toast_output_folder_required: '请先选择输出文件夹',
    toast_ffmpeg_missing: '未找到 ffmpeg，请先安装后再转换。',
    toast_converted_success: '成功转换 {count} 个文件',
    toast_converted_mixed: '成功转换 {success} 个，{failed} 个失败',
    toast_converted_all_failed: '所有文件转换失败',
    toast_cancelled: '已取消转换',
    toast_added: '已添加 {count} 个文件',
    toast_skipped_unsupported: '已跳过 {count} 个不支持的文件',
    toast_formats_unavailable: '支持格式列表加载失败，请重新添加文件以重试。',
    toast_init_failed: '初始化失败: {message}',
    toast_settings_saved: '设置已保存',
    toast_truncated_warn: '{n} 个文件转换时出现警告：输出短于输入',
    warn_truncated: '输出 {out}s 短于输入 {inSec}s——输入文件可能不完整',
    ytdlp_settings_advanced_hint: '在线解析页是唯一的链接入口，默认使用内置引擎；此处仅提供可选的本地引擎覆盖。',
    ytdlp_advanced_summary: '高级：更换本地引擎',
    ytdlp_path_placeholder: 'yt-dlp 路径（可选；用于 YouTube 链接）',
    ytdlp_path_placeholder_tauri: 'yt-dlp 路径（可选；留空则使用系统 PATH）',
    ytdlp_cookies_placeholder: 'cookies.txt 路径（可选；登录所需视频用）',
    ytdlp_hint: '仅供 YouTube 链接解析使用（留空则走系统 PATH）。仅处理有权访问的内容，不绕过付费墙/订阅权限/地区限制/DRM；Cookie 仅存本机并直连平台，绝不上传。',
    ytdlp_hint_tauri: '仅支持无需登录的公开单视频 YouTube / Bilibili 链接（不使用 Cookie）。留空则查找系统 PATH，不自动下载；缺失请从官方发布页获取：https://github.com/yt-dlp/yt-dlp/releases。检测仅确认本地程序可用，不等同于任意站点或视频可用。',
    ytdlp_status_ok: '检测到 yt-dlp {version}（{source}）— 仅表示本地程序可用，不等同站点支持',
    ytdlp_status_source_bundled: '内置引擎',
    ytdlp_status_source_config: '指定路径',
    ytdlp_status_source_path: 'PATH',
    ytdlp_status_missing: '未检测到 yt-dlp，请指定本地路径或从官方发布页安装：https://github.com/yt-dlp/yt-dlp/releases',
    ytdlp_status_error: 'yt-dlp 检测失败：{error}',
    ytdlp_status_unsaved: 'yt-dlp 路径已修改尚未保存，请先点“保存”再解析链接',
    toast_ytdlp_unsaved: '设置中的 yt-dlp 路径已修改但尚未保存，请先保存后再解析链接。',
    status_ready: '就绪',
    status_queued: '等待中',
    status_download: '下载中',
    status_decrypt: '解密中',
    status_encode: '转码中',
    link_input_placeholder_tauri: 'https://www.bilibili.com/video/BV... · https://www.youtube.com/watch?v=...（完整 HTTPS 单视频链接）',
    link_resolve: '解析',
    link_add_selected: '加入队列',
    link_compliance: '仅供个人学习与有权访问的内容使用；不绕过 DRM 与付费限制。',
    link_compliance_tauri: '仅支持完整 HTTPS 公开单视频链接（YouTube watch/shorts/youtu.be，B站 /video/BV... 可选 ?p=N；不支持裸 BV 号、b23.tv 短链、合集列表、直播或登录/Cookie）。仅供个人学习与有权访问的内容使用，不绕过 DRM 或付费限制。',
    link_platform_bilibili: '哔哩哔哩',
    link_platform_youtube: 'YouTube',
    toast_link_added: '已从链接加入 {count} 项',
    toast_link_no_selection: '请至少选择一个分P',
    toast_link_no_selection_tauri: '请先勾选已解析的视频',
    toast_link_input_changed: '链接已变更，请重新解析后再加入队列',
    status_done: '完成',
    status_error: '错误',
    status_cancelled: '已取消',
    status_success: '成功',
    status_failed: '失败',
    time_just_now: '刚刚',
    time_mins_ago: '{mins} 分钟前',
    time_hours_ago: '{hours} 小时前',
    time_days_ago: '{days} 天前',
    ncm_lyrics_title: '获取歌词',
    ncm_lyrics_hint: '离线优先，在线按网易云 → 酷狗 → QQ 三源回退匹配歌词与封面（低于阈值跳过，宁缺毋滥）。仅传曲目元数据直连平台，不上传音频。',
    kgg_panel_title: '酷狗音乐 KGG 设置 (解密 .kgg / .kgg.flac 必需)',
    kgg_autoscan_label: '自动扫描',
    kgg_scan_now_btn: '立即扫描',
    kgg_import_btn: '导入密钥',
    kgg_linux_warning: 'Linux 不能直接读取酷狗本地库，请导入密钥。',
    kgg_autoscan_hint: '自动扫描酷狗客户端的本地数据库并提取歌曲密钥。或者手动导入您的 KGMusicV3.db / kgg.key 文件。',
    toast_kgg_scan_success: '扫描完成：发现 {count} 个新密钥 (总计 {total} 个)',
    toast_kgg_import_success: '导入完成：新增 {count} 个密钥 (总计 {total} 个)',
    toast_kgg_import_none: '未发现新密钥',
    needs_key: '需要密钥',
  },
};

function currentLang() {
  return state.language === 'auto' ? (navigator.language.startsWith('zh') ? 'zh' : 'en') : state.language;
}

function t(key, replacements = {}) {
  const lang = currentLang();
  let str = TRANSLATIONS[lang]?.[key] ?? TRANSLATIONS.en[key] ?? key;
  for (const [k, v] of Object.entries(replacements)) str = str.replaceAll(`{${k}}`, v);
  return str;
}

const VIEW_TITLES = { convert: 'title_convert_audio', online: 'title_online', history: 'title_history', settings: 'title_settings', about: 'title_about' };

function applyLanguage() {
  const lang = currentLang();
  document.documentElement.lang = currentLang() === 'zh' ? 'zh' : 'en';

  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const translation = TRANSLATIONS[lang]?.[el.dataset.i18n] ?? TRANSLATIONS.en[el.dataset.i18n];
    if (translation === undefined) return;
    if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') el.placeholder = translation;
    else el.textContent = translation;
  });
  document.querySelectorAll('[data-i18n-title]').forEach((el) => { el.title = t(el.dataset.i18nTitle); });

  $('page-title').textContent = t(VIEW_TITLES[state.view] || 'title_convert_audio');
  updateOutputDisplay();
  renderQueue();
  if (state.view === 'history') loadHistory();
  renderAbout();
  renderFfmpegStatus();
  applyLinkUiMode();
  remountAppearanceLabels();
  refreshPillLabels();
}

const isTauriRuntime = () => typeof window !== 'undefined' && !!window.__TAURI__;

function applyLinkUiMode() {
  const tauri = isTauriRuntime();
  const checkRow = $('ytdlp-check-row');
  if (checkRow) checkRow.hidden = true;
  const pathInput = $('ytdlp-path-input');
  if (pathInput) pathInput.placeholder = t('ytdlp_path_placeholder_tauri');
  const ytdlpHint = $('ytdlp-hint');
  if (ytdlpHint) ytdlpHint.textContent = t(tauri ? 'ytdlp_hint_tauri' : 'ytdlp_hint');
  const compliance = $('link-compliance-hint');
  if (compliance) compliance.textContent = t(tauri ? 'link_compliance_tauri' : 'link_compliance');
  const linkInput = $('link-input');
  if (linkInput && tauri) linkInput.placeholder = t('link_input_placeholder_tauri');
  const linkPanel = $('link-panel');
  if (linkPanel) linkPanel.hidden = tauri;
  const onlineCompliance = $('online-link-compliance');
  if (onlineCompliance) onlineCompliance.textContent = t(tauri ? 'link_compliance_tauri' : 'link_compliance');
  const onlineInput = $('online-link-input');
  if (onlineInput && tauri) onlineInput.placeholder = t('link_input_placeholder_tauri');
  if (tauri) renderYtdlpStatus();
}

function isYtdlpPathDirty() {
  const pathInput = $('ytdlp-path-input');
  if (!pathInput) return false;
  return pathInput.value.trim() !== (state.savedYtdlpPath || '');
}

function invalidateYtdlpStatus() {
  state.ytdlpCheckSeq = (state.ytdlpCheckSeq || 0) + 1;
  state.ytdlp = null;
  renderYtdlpStatus();
}

function formatYtdlpStatus(info) {
  if (!info) {
    if (isTauriRuntime() && isYtdlpPathDirty()) {
      return { text: t('ytdlp_status_unsaved'), title: '', warn: true, ok: false };
    }
    return { text: '', title: '', warn: false, ok: false };
  }
  if (info.ok) {
    const srcKey = info.source === 'bundled'
      ? 'ytdlp_status_source_bundled'
      : (info.source === 'config' ? 'ytdlp_status_source_config' : 'ytdlp_status_source_path');
    return {
      text: t('ytdlp_status_ok', { version: info.version || 'ok', source: info.source ? t(srcKey) : 'PATH' }),
      title: info.bin || '',
      warn: false,
      ok: true,
    };
  }
  const detail = typeof info.error === 'string' && info.error.trim() ? info.error.trim() : '';
  const showDetail = !!detail && (currentLang() === 'zh' || /^[\x20-\x7e]+$/.test(detail));
  const text = showDetail ? t('ytdlp_status_error', { error: detail }) : t('ytdlp_status_missing');
  return { text, title: showDetail ? detail : '', warn: true, ok: false };
}

function renderYtdlpStatus() {
  const elStatus = $('ytdlp-status-text');
  if (!elStatus) return;
  const view = formatYtdlpStatus(state.ytdlp);
  elStatus.textContent = view.text;
  elStatus.title = view.title;
  elStatus.classList.toggle('warn', view.warn);
}

async function checkYtdlpStatus(showToast = false) {
  const pathInput = $('ytdlp-path-input');
  const checkedPath = pathInput ? pathInput.value.trim() : '';
  const seq = (state.ytdlpCheckSeq = (state.ytdlpCheckSeq || 0) + 1);
  const info = await api.invoke('ytdlp:status', { ytdlpPath: checkedPath });
  // Ignore stale probe results if the input changed or a newer check started while waiting.
  const currentPath = pathInput ? pathInput.value.trim() : '';
  if (seq !== state.ytdlpCheckSeq || currentPath !== checkedPath) return null;
  state.ytdlp = info || { ok: false };
  renderYtdlpStatus();
  if (showToast) {
    const view = formatYtdlpStatus(state.ytdlp);
    toast(view.text, view.ok ? 'ok' : 'warn', view.ok ? 3500 : 6000);
  }
  return state.ytdlp;
}

function renderAbout() {
  const legal = $('about-disclaimer');
  if (legal) legal.textContent = '本项目仅作为个人音频学习、文件格式整理及兼容性研究的技术工具使用，不涉及任何版权音频内容的提供、分发或存储。使用者在使用过程中应严格遵守相关法律法规，尊重音乐作品著作权人的合法权益，不得将本工具用于任何侵犯著作权的行为。由于使用本工具引发的任何法律争议或纠纷，均由使用者自行承担，与本项目作者及贡献者无关。';
  const desc2 = document.querySelector('[data-i18n="about_desc2"]');
  if (desc2 && isTauriRuntime()) desc2.textContent = t('about_desc2_tauri');
  if (!state.decoders) return;
  const formatsEl = $('supported-formats');
  if (formatsEl) {
    const formatsJoined = state.decoders.supported.map((e) => e.replace('.', '')).join(' · ');
    formatsEl.textContent = t('supported_formats_prefix') + formatsJoined;
  }

  const needKey = new Set(state.decoders.requiresKey || []);
  const all = [...state.decoders.supported, ...(state.decoders.plain || [])];
  $('verified-formats').replaceChildren(...all.map((e) => {
    const chip = el('span', { class: 'chip' + (needKey.has(e) ? ' chip-key' : '') }, e);
    if (needKey.has(e)) chip.title = t('needs_key');
    return chip;
  }));

  const impl = new Set(Array.isArray(state.decoders.implemented) ? state.decoders.implemented : ['ncm', 'qmc', 'kgg', 'kgm', 'kwm']);
  const statusRows = [
    ['ncm', 'status_ncm'],
    ['qmc', 'status_qmc0'],
    ['qmc', 'status_qmcv2'],
    ['kgg', 'status_kgg'],
    ['kgm', 'status_kgm'],
    ['kwm', 'status_kwm'],
    ['uc', 'status_uc'],
  ].filter(([id]) => impl.has(id)).map(([, k]) => k);
  const ffmpegLabel = state.ffmpeg?.ok ? t('ffmpeg_detected', { version: state.ffmpeg.version }) : t('ffmpeg_not_detected');
  $('status-list').replaceChildren(
    ...statusRows.map((k) => el('li', {}, t(k))),
    el('li', { class: state.ffmpeg?.ok ? 'ok' : 'bad' }, ffmpegLabel),
  );
}

function renderFfmpegStatus() {
  const pill = $('ffmpeg-pill');
  if (!state.ffmpeg) return;
  pill.classList.toggle('ok', !!state.ffmpeg.ok);
  pill.classList.toggle('bad', !state.ffmpeg.ok);
  $('ffmpeg-pill-text').textContent = state.ffmpeg.ok ? t('ffmpeg_pill_ok', { version: state.ffmpeg.version }) : t('ffmpeg_pill_missing');
  pill.title = state.ffmpeg.ok ? (state.ffmpeg.bin || '') : (state.ffmpeg.error || '');
}

// ---------- helpers ----------
const $ = (id) => document.getElementById(id);
const basename = (p) => p.split(/[\\/]/).pop();
const motionOK = () => !state.reduceMotion && !window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Tiny element builder: el('div', { class: 'x', onclick: fn }, child, 'text') */
function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on') && typeof v === 'function') node.addEventListener(k.slice(2), v);
    else if (k === 'class') node.className = v;
    else if (k === 'hidden') node.hidden = !!v;
    else node.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children) {
    if (c === undefined || c === null || c === false) continue;
    node.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return node;
}

function icon(name, cls = 'ico') {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', cls);
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', `#${name}`);
  svg.append(use);
  return svg;
}

/** Animate an element out then remove it (respects reduced motion). */
function removeWithAnimation(node, done) {
  if (!motionOK()) { node.remove(); done?.(); return; }
  const h = node.getBoundingClientRect().height;
  node.style.setProperty('--h', `${h}px`);
  node.classList.add('leaving');
  node.addEventListener('animationend', () => { node.remove(); done?.(); }, { once: true });
}

// ---------- toasts (stacked, animated) ----------
function toast(msg, kind = '', ms = 3500) {
  const stack = $('toast-stack');
  const node = el('div', { class: `toast ${kind}`, role: 'status' }, msg);
  stack.append(node);
  requestAnimationFrame(() => node.classList.add('show'));
  const dismiss = () => {
    node.classList.remove('show');
    node.classList.add('hide');
    node.addEventListener('transitionend', () => node.remove(), { once: true });
    setTimeout(() => node.remove(), 400);
  };
  const timer = setTimeout(dismiss, ms);
  node.addEventListener('click', () => { clearTimeout(timer); dismiss(); });
  // Keep at most 4 visible.
  while (stack.children.length > 4) stack.firstElementChild.remove();
}

// ---------- init ----------
function bindWindowControls() {
  const winMaxBtn = $('win-max');
  $('win-min').addEventListener('click', () => api.invoke('win:minimize'));
  winMaxBtn.addEventListener('click', () => api.invoke('win:toggleMaximize'));
  $('win-close').addEventListener('click', () => api.invoke('win:close'));
  $('window-bar').addEventListener('dblclick', (event) => {
    if (!event.target.closest('.window-bar-controls')) api.invoke('win:toggleMaximize');
  });
  api.on('win:maximizedChanged', ({ maximized }) => { winMaxBtn.title = maximized ? 'Restore' : 'Maximize'; });
}

async function init() {
  bindWindowControls();
  const os = await api.invoke('os:info');
  if (os.platform === 'win32') document.body.classList.add('platform-win32');
  if (os.platform === 'linux') {
    $('kgg-linux-warning').hidden = false;
    $('kgg-autoscan-label').hidden = true;
    $('kgg-scan-btn').hidden = true;
    $('kgg-autoscan-hint').hidden = true;
  }
  state.systemDark = !!os.systemDark;
  $('os-info').textContent = `v${os.appVersion} · ${os.platform}/${os.arch}`;
  $('about-version').textContent = `v${os.appVersion}`;

  const cfg = await api.invoke('config:get');
  if (cfg.format) state.format = cfg.format;
  if (cfg.quality) state.quality = cfg.quality;
  if (cfg.outputDir) state.outputDir = cfg.outputDir;
  if (cfg.language) state.language = cfg.language;
  if (cfg.theme) state.theme = cfg.theme;
  state.reduceMotion = !!cfg.reduceMotion;
  state.autoClearDone = !!cfg.autoClearDone;
  if (cfg.qmcEkey) $('ekey-input').value = cfg.qmcEkey;
  if (cfg.qqCookie) $('qq-cookie-input').value = cfg.qqCookie;
  if (cfg.ytdlpPath) $('ytdlp-path-input').value = cfg.ytdlpPath;
  state.savedYtdlpPath = typeof cfg.ytdlpPath === 'string' ? cfg.ytdlpPath.trim() : '';
  if (cfg.ytdlpCookiesPath && $('ytdlp-cookies-input')) $('ytdlp-cookies-input').value = cfg.ytdlpCookiesPath;
  $('kgg-autoscan-checkbox').checked = !!cfg.kggAutoScan;
  $('ncm-lyrics-enabled').checked = cfg.ncmLyricsEnabled !== false;
  if ($('online-cover-enabled')) $('online-cover-enabled').checked = cfg.onlineCoverEnabled !== false;
  if ($('lyric-threshold-select') && cfg.lyricMatchThreshold != null) {
    $('lyric-threshold-select').value = Number(cfg.lyricMatchThreshold).toFixed(2);
  }
  const reduceBoxInit = $('reduce-motion-checkbox');
  if (reduceBoxInit) reduceBoxInit.checked = state.reduceMotion;
  $('auto-clear-checkbox').checked = state.autoClearDone;
  $('format-select').value = state.format;
  $('quality-select').value = state.quality;
  $('language-select').value = state.language;
  $('theme-select').value = state.theme;

  // Default output dir to ~/Music/OpenConverter if not set
  if (!state.outputDir) state.outputDir = `${os.homedir}/Music/OpenConverter`;
  onlineState.format = state.format;
  onlineState.quality = state.quality;
  onlineState.outputDir = state.outputDir;

  applyTheme();
  applyMotion();
  bindEvents();
  updateQualityVisibility();
  applyLanguage();
  mountIslands();

  // Non-blocking: these can arrive after first paint.
  loadInputFormats();
  api.invoke('ffmpeg:check').then((r) => { state.ffmpeg = r; renderFfmpegStatus(); renderAbout(); });
}

function applyTheme() {
  const dark = state.theme === 'system' ? state.systemDark : state.theme === 'dark';
  document.body.classList.add('theme-anim');
  document.body.classList.toggle('light', !dark);
  setTimeout(() => document.body.classList.remove('theme-anim'), 400);
}

function applyMotion() {
  document.body.classList.toggle('reduce-motion', state.reduceMotion);
}

function updateQualityVisibility() {
  // Bitrate is meaningless for lossless targets.
  const lossless = state.format === 'flac' || state.format === 'wav';
  $('quality-field').classList.toggle('disabled', lossless);
  $('quality-select').disabled = lossless;
}

function bindEvents() {
  $('format-select').addEventListener('change', (e) => {
    state.format = e.target.value;
    api.invoke('config:set', { patch: { format: e.target.value } });
    updateQualityVisibility();
  });
  $('quality-select').addEventListener('change', (e) => { state.quality = e.target.value; api.invoke('config:set', { patch: { quality: e.target.value } }); });
  $('language-select').addEventListener('change', (e) => {
    state.language = e.target.value;
    api.invoke('config:set', { patch: { language: e.target.value } });
    applyLanguage();
  });
  $('theme-select').addEventListener('change', (e) => {
    state.theme = e.target.value;
    api.invoke('config:set', { patch: { theme: e.target.value } });
    applyTheme();
  });
  api.on('theme:systemChanged', ({ dark }) => { state.systemDark = dark; if (state.theme === 'system') applyTheme(); });

  const reduceBox = $('reduce-motion-checkbox');
  if (reduceBox) reduceBox.addEventListener('change', (e) => {
    state.reduceMotion = e.target.checked;
    api.invoke('config:set', { patch: { reduceMotion: e.target.checked } });
    applyMotion();
  });
  $('auto-clear-checkbox').addEventListener('change', (e) => {
    state.autoClearDone = e.target.checked;
    api.invoke('config:set', { patch: { autoClearDone: state.autoClearDone } });
  });

  // Link engine advanced override is intentionally kept minimal in Settings.
  // Online is the only URL parsing entrypoint.
  const ytdlpInput = $('ytdlp-path-input');
  const ytdlpCheckRow = $('ytdlp-check-row');
  if (ytdlpInput) {
    ytdlpInput.addEventListener('input', () => {
      invalidateYtdlpStatus();
      if (ytdlpCheckRow) ytdlpCheckRow.hidden = !isYtdlpPathDirty();
    });
  }
  const ytdlpBrowseBtn = $('ytdlp-browse-btn');
  if (ytdlpBrowseBtn) {
    ytdlpBrowseBtn.addEventListener('click', () => withBusy(ytdlpBrowseBtn, async () => {
      const res = await api.invoke('file:pickFile', { title: 'yt-dlp' });
      if (res?.path && ytdlpInput) {
        ytdlpInput.value = res.path;
        invalidateYtdlpStatus();
        if (ytdlpCheckRow) ytdlpCheckRow.hidden = !isYtdlpPathDirty();
      }
    }));
  }
  const ytdlpSaveBtn = $('ytdlp-save-btn');
  if (ytdlpSaveBtn) {
    ytdlpSaveBtn.addEventListener('click', () => withBusy(ytdlpSaveBtn, async () => {
      const nextPath = ytdlpInput ? ytdlpInput.value.trim() : '';
      await api.invoke('config:set', { patch: { ytdlpPath: nextPath } });
      state.savedYtdlpPath = nextPath;
      toast(t('toast_settings_saved'), 'ok');
      if (ytdlpCheckRow) ytdlpCheckRow.hidden = false;
      await checkYtdlpStatus(true);
    }));
  }

  // ekey (QQ Music)
  $('ekey-save-btn').addEventListener('click', async () => {
    const btn = $('ekey-save-btn');
    const v = $('ekey-input').value.trim();
    const c = $('qq-cookie-input').value.trim();
    try {
      await api.invoke('config:set', { patch: { qmcEkey: v, qqCookie: c } });
      toast(v || c ? t('toast_ekey_saved') : t('toast_ekey_cleared'), 'ok');
      flashButton(btn, 'ok');
    } catch {
      flashButton(btn, 'bad');
    }
  });

  $('qq-scan-btn').addEventListener('click', async () => {
    const btn = $('qq-scan-btn');
    let kind = 'bad';
    await withBusy(btn, async () => {
      const res = await api.invoke('qqmusic:extractCookie');
      if (res.ok) {
        // Session stays strictly in main-process memory (never echoed into renderer or plaintext config).
        toast(t('toast_qq_scan_success', { uin: res.uin }), 'ok');
        kind = 'ok';
      } else {
        toast(res.error || 'Failed to detect QQ Music login session', 'error');
      }
    });
    flashButton(btn, kind);
  });

  $('ncm-lyrics-enabled').addEventListener('change', (e) => {
    api.invoke('config:set', { patch: { ncmLyricsEnabled: e.target.checked } });
  });
  if ($('online-cover-enabled')) $('online-cover-enabled').addEventListener('change', (e) => {
    api.invoke('config:set', { patch: { onlineCoverEnabled: e.target.checked } });
  });
  if ($('lyric-threshold-select')) $('lyric-threshold-select').addEventListener('change', (e) => {
    api.invoke('config:set', { patch: { lyricMatchThreshold: parseFloat(e.target.value) || 0.72 } });
  });

  // KGG Settings (KuGou)
  $('kgg-autoscan-checkbox').addEventListener('change', async (e) => {
    const checked = e.target.checked;
    await api.invoke('config:set', { patch: { kggAutoScan: checked } });
    if (checked) {
      const res = await api.invoke('kgg:triggerScan').catch(() => null);
      if (res && res.added > 0) toast(t('toast_kgg_scan_success', { count: res.added, total: res.total }), 'ok');
    }
  });
  $('kgg-scan-btn').addEventListener('click', () => withBusy($('kgg-scan-btn'), async () => {
    const res = await api.invoke('kgg:triggerScan');
    toast(t('toast_kgg_scan_success', { count: res.added, total: res.total }), 'ok');
  }));
  $('kgg-import-btn').addEventListener('click', () => withBusy($('kgg-import-btn'), async () => {
    const res = await api.invoke('kgg:importFile');
    if (!res.imported) return;
    if (res.added > 0) toast(t('toast_kgg_import_success', { count: res.added, total: res.total }), 'ok');
    else toast(t('toast_kgg_import_none'));
  }));

  api.on('convert:progress', ({ jobId, filePath, stage, percent, error, errorCode, outputPath, durationMs }) => {
    const f = state.files.find((x) => x.path === filePath);
    if (!f) return;
    if (stage === 'queued' && f.status === 'queued' && !f.jobId) f.jobId = jobId;
    if (f.jobId !== jobId || f.status === 'done' || f.status === 'error' || f.status === 'cancelled') return;
    f.status = stage;
    if (typeof percent === 'number') f.progress = percent;
    if (stage === 'done') { f.outputPath = outputPath; f.durationMs = durationMs; }
    if (stage === 'error') { f.error = error; f.errorCode = errorCode || null; }
    renderQueueItem(f);
    renderQueueSummary();
  });

  // Output dir
  $('pick-output-btn').addEventListener('click', async () => {
    const r = await api.invoke('file:pickOutputDir');
    if (r.dir) {
      state.outputDir = r.dir;
      updateOutputDisplay();
      api.invoke('config:set', { patch: { outputDir: r.dir } });
    }
  });
  $('open-output-btn').addEventListener('click', () => openOutputLocation(state.outputDir, true));

  const online = (id) => $(id);
  if (!window.__ocOnlineBound) {
  window.__ocOnlineBound = true;
  const oState = typeof onlineState !== 'undefined' ? onlineState : state;
  const syncOnlineQuality = () => {
    const q = online('online-quality-select');
    if (q) q.disabled = oState.format === 'flac' || oState.format === 'wav';
  };
  const onlineStatus = (text, kind = '') => {
    const elStatus = online('online-queue-status');
    if (elStatus) { elStatus.textContent = text; elStatus.className = `settings-hint ${kind}`; }
  };
  const renderOnlineEngine = () => {
    const elStatus = online('online-engine-status');
    if (!elStatus) return;
    if (typeof formatYtdlpStatus !== 'function') return;
    const view = formatYtdlpStatus(state.ytdlp);
    elStatus.textContent = view.text || t('ytdlp_status_missing');
    elStatus.className = `online-engine-status settings-hint ${view.warn ? 'warn' : ''}`;
    elStatus.title = view.title || '';
  };
  const clearOnlineResolved = () => { oState.resolved = null; oState.resolvedInput = ''; online('online-link-result').hidden = true; };
  const renderOnlinePages = (r) => {
    online('online-link-platform').textContent = t(r.platform === 'bilibili' ? 'link_platform_bilibili' : 'link_platform_youtube');
    online('online-link-title').textContent = r.title || r.url;
    online('online-link-pages').replaceChildren(...r.pages.map((p, i) => {
      const cb = el('input', { type: 'checkbox', id: `online-page-${p.page}` }); cb.checked = i === 0; cb.dataset.page = String(p.page);
      const dur = p.durationSec ? ` · ${Math.floor(p.durationSec / 60)}:${String(p.durationSec % 60).padStart(2, '0')}` : '';
      return el('label', { class: 'link-page', for: cb.id }, cb, el('span', {}, `P${p.page} ${p.part || ''}${dur}`));
    }));
    online('online-link-result').hidden = false;
  };
  const addCheckedOnlinePages = () => {
    const r = oState.resolved;
    if (!r || online('online-link-input').value.trim() !== oState.resolvedInput) {
      onlineStatus(t('toast_link_input_changed'), 'warn');
      return 0;
    }
    const pages = [...online('online-link-pages').querySelectorAll('input:checked')].map((x) => Number(x.dataset.page));
    if (!pages.length) {
      onlineStatus(t(isTauriRuntime() ? 'toast_link_no_selection_tauri' : 'toast_link_no_selection'), 'warn');
      return 0;
    }
    const items = pages.map((page) => ({
      kind: 'link',
      platform: r.platform,
      url: r.url,
      bvid: r.bvid || null,
      page,
      title: r.title,
      displayPath: `${r.title}${(r.platform === 'bilibili' && page > 1) || r.pages.length > 1 ? ` - P${page}` : ''}`,
    }));
    const n = addLinkItems(items);
    onlineStatus(t('toast_link_added', { count: n }), 'ok');
    return n;
  };
  online('online-format-select').value = oState.format || state.format;
  online('online-quality-select').value = oState.quality || state.quality;
  syncOnlineQuality();
  online('online-output-dir').textContent = oState.outputDir || state.outputDir || t('output_not_set');
  online('online-output-dir').title = oState.outputDir || state.outputDir || '';
  online('online-link-compliance').textContent = t(isTauriRuntime() ? 'link_compliance_tauri' : 'link_compliance');
  online('online-format-select').addEventListener('change', (e) => { oState.format = e.target.value; syncOnlineQuality(); });
  online('online-quality-select').addEventListener('change', (e) => { oState.quality = e.target.value; });
  online('online-pick-output-btn').addEventListener('click', async () => {
    const r = await api.invoke('file:pickOutputDir');
    if (r?.dir) {
      oState.outputDir = r.dir;
      online('online-output-dir').textContent = r.dir;
      online('online-output-dir').title = r.dir;
    }
  });
  online('online-open-output-btn').addEventListener('click', () => openOutputLocation(oState.outputDir || state.outputDir, true));
  online('online-link-input').addEventListener('input', () => { if (oState.resolved && online('online-link-input').value.trim() !== oState.resolvedInput) clearOnlineResolved(); });
  online('online-link-input').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); online('online-resolve-btn').click(); } });
  online('online-resolve-btn').addEventListener('click', () => withBusy(online('online-resolve-btn'), async () => {
    const url = online('online-link-input').value.trim(); if (!url) return;
    if (isTauriRuntime() && isYtdlpPathDirty()) { onlineStatus(t('toast_ytdlp_unsaved'), 'warn'); return; }
    clearOnlineResolved();
    const r = await api.invoke('links:resolve', { url });
    if (online('online-link-input').value.trim() !== url) return;
    const resolved = { ...r, url: r.url || url, pages: Array.isArray(r.pages) && r.pages.length ? r.pages : [{ page: 1, part: r.title || url }] };
    oState.resolved = resolved; oState.resolvedInput = url; renderOnlinePages(resolved);
    onlineStatus('');
  }));
  online('online-add-btn').addEventListener('click', () => { addCheckedOnlinePages(); });
  online('online-start-btn').addEventListener('click', () => {
    if (oState.resolved && online('online-link-input').value.trim() === oState.resolvedInput) {
      addCheckedOnlinePages();
    }
    const pending = state.files.filter((f) => f.link && (f.status === 'pending' || f.status === 'error' || f.status === 'cancelled'));
    if (pending.length) {
      const targetOut = oState.outputDir || state.outputDir;
      switchView('convert');
      if (typeof runConvert === 'function') {
        runConvert({ format: oState.format || state.format, quality: oState.quality || state.quality, outputDir: targetOut, linkOnly: true });
      } else {
        convert();
      }
    } else {
      onlineStatus(t('summary_pending', { n: 0 }));
    }
  });
  api.on('convert:progress', () => { renderOnlineEngine(); });

  const oldOnlineSwitch = switchView;
  switchView = (name, animate = true) => {
    oldOnlineSwitch(name, animate);
    if (name === 'online') {
      renderOnlineEngine();
      if (typeof checkYtdlpStatus === 'function' && isTauriRuntime() && state.ytdlp === null && !isYtdlpPathDirty()) {
        checkYtdlpStatus(false).then(renderOnlineEngine).catch(() => {});
      }
    }
  };
  }
  // Input picker
  const pick = async () => { const r = await api.invoke('file:pickInput', { multi: true }); addFiles(r.files); };
  $('pick-input-btn').addEventListener('click', (e) => { e.stopPropagation(); pick(); });
  $('add-more-btn').addEventListener('click', pick);
  $('dropzone').addEventListener('click', pick);
  $('dropzone').addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(); } });

  // Link resolver (Bilibili / YouTube → audio) — resolve shows title + parts,
  // then the picked parts join the same conversion queue as local files.
  const clearResolvedLink = () => {
    state.linkResolved = null;
    state.linkResolvedInput = '';
    $('link-result').hidden = true;
  };
  $('link-input').addEventListener('input', () => {
    if (state.linkResolved && $('link-input').value.trim() !== state.linkResolvedInput) {
      clearResolvedLink();
    }
  });
  $('link-resolve-btn').addEventListener('click', () => withBusy($('link-resolve-btn'), async () => {
    const url = $('link-input').value.trim();
    if (!url) return;
    if (isTauriRuntime() && isYtdlpPathDirty()) {
      clearResolvedLink();
      toast(t('toast_ytdlp_unsaved'), 'warn', 5000);
      return;
    }
    clearResolvedLink();
    const r = await api.invoke('links:resolve', { url });
    // Discard stale resolve result if the user edited the link input while waiting.
    if ($('link-input').value.trim() !== url) return;
    const resolvedUrl = (typeof r?.url === 'string' && r.url.trim()) ? r.url.trim() : url;
    const pages = Array.isArray(r?.pages) && r.pages.length
      ? r.pages
      : [{ page: 1, part: r?.title || resolvedUrl, durationSec: r?.durationSec || 0 }];
    state.linkResolved = { ...r, url: resolvedUrl, pages };
    state.linkResolvedInput = url;
    $('link-platform').textContent = t(r.platform === 'bilibili' ? 'link_platform_bilibili' : 'link_platform_youtube');
    $('link-title').textContent = r.title || resolvedUrl;
    const pagesEl = $('link-pages');
    pagesEl.replaceChildren(...pages.map((p, i) => {
      const id = `link-page-${p.page}`;
      const cb = el('input', { type: 'checkbox', id });
      cb.checked = i === 0; // default: first part only
      cb.dataset.page = String(p.page);
      const dur = p.durationSec ? ` · ${Math.floor(p.durationSec / 60)}:${String(p.durationSec % 60).padStart(2, '0')}` : '';
      return el('label', { class: 'link-page', for: id }, cb, el('span', {}, `P${p.page} ${p.part}${dur}`));
    }));
    $('link-result').hidden = false;
  }));
  $('link-input').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); $('link-resolve-btn').click(); } });
  $('link-add-btn').addEventListener('click', () => {
    const r = state.linkResolved;
    if (!r) return;
    if ($('link-input').value.trim() !== state.linkResolvedInput) {
      clearResolvedLink();
      toast(t('toast_link_input_changed'), 'warn');
      return;
    }
    const checked = [...$('link-pages').querySelectorAll('input:checked')].map((cb) => Number(cb.dataset.page));
    if (checked.length === 0) { toast(t(isTauriRuntime() ? 'toast_link_no_selection_tauri' : 'toast_link_no_selection'), 'warn'); return; }
    const items = checked.map((page) => {
      const showPage = (r.platform === 'bilibili' && page > 1) || r.pages.length > 1;
      return {
        kind: 'link', platform: r.platform, url: r.url, bvid: r.bvid || null, page, title: r.title,
        displayPath: `${r.title}${showPage ? ` - P${page}` : ''}`,
      };
    });
    const n = addLinkItems(items);
    if (n) {
      toast(t('toast_link_added', { count: n }), 'ok');
      clearResolvedLink();
      $('link-input').value = '';
    }
  });

  // Drag and drop — accepted anywhere in the window, with a full-screen overlay.
  let dragDepth = 0;
  const overlay = $('drop-overlay');
  const hasFiles = (e) => Array.from(e.dataTransfer?.types || []).includes('Files');
  window.addEventListener('dragenter', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragDepth++;
    overlay.hidden = false;
    $('dropzone').classList.add('dragging');
    requestAnimationFrame(() => overlay.classList.add('show'));
  });
  window.addEventListener('dragover', (e) => { if (hasFiles(e)) e.preventDefault(); });
  const endDrag = () => {
    dragDepth = 0;
    overlay.classList.remove('show');
    $('dropzone').classList.remove('dragging');
    setTimeout(() => { if (!overlay.classList.contains('show')) overlay.hidden = true; }, 200);
  };
  window.addEventListener('dragleave', (e) => { if (!hasFiles(e)) return; dragDepth = Math.max(0, dragDepth - 1); if (dragDepth === 0) endDrag(); });
  window.addEventListener('drop', (e) => {
    e.preventDefault();
    endDrag();
    const paths = [];
    for (const f of e.dataTransfer?.files || []) if (f.path) paths.push(f.path);
    addFiles(paths);
    if (state.view !== 'convert') switchView('convert');
  });
  window.addEventListener('oc:drop-files', (e) => {
    addFiles(e.detail?.paths || []);
    if (state.view !== 'convert') switchView('convert');
  });

  // Convert / cancel
  $('convert-btn').addEventListener('click', convert);
  $('cancel-btn').addEventListener('click', cancelAll);

  // Queue actions
  $('clear-queue-btn').addEventListener('click', () => {
    if (state.converting) return;
    const items = [...$('queue-list').children];
    if (pendingPaths) pendingPaths.length = 0;
    state.files = [];
    items.forEach((n) => removeWithAnimation(n));
    renderQueue();
  });
  $('clear-done-btn').addEventListener('click', clearFinished);

  // Clear history dialog & actions
  const clearDialog = $('clear-confirm-dialog');
  $('clear-history-btn').addEventListener('click', () => clearDialog.showModal());
  $('confirm-clear-cancel').addEventListener('click', () => clearDialog.close());
  $('confirm-clear-ok').addEventListener('click', async () => {
    clearDialog.close();
    await api.invoke('history:clear');
    toast(t('toast_history_cleared'), 'ok');
    loadHistory();
  });
  clearDialog.addEventListener('click', (event) => {
    if (event.target !== clearDialog) return;
    const rect = clearDialog.getBoundingClientRect();
    const inside = rect.top <= event.clientY && event.clientY <= rect.bottom && rect.left <= event.clientX && event.clientX <= rect.right;
    if (!inside) clearDialog.close();
  });

  // Nav
  document.querySelectorAll('.nav-item').forEach((b) => b.addEventListener('click', () => switchView(b.dataset.view)));
  window.addEventListener('resize', () => positionNavIndicator(false));

  // Keyboard shortcuts
  window.addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === 'o') { e.preventDefault(); pick(); }
    if (mod && e.key === 'Enter' && state.view === 'convert' && !state.converting) { e.preventDefault(); convert(); }
    if (e.key === 'Escape' && state.converting) cancelAll();
    if (mod && ['1', '2', '3', '4', '5'].includes(e.key)) { e.preventDefault(); switchView(['convert', 'history', 'settings', 'about', 'online'][+e.key - 1]); }
  });

  const initialView = (location.hash || '').replace('#', '') || 'convert';
  switchView(initialView, false);
  mountPills();
}

/** Disable a button and show a spinner while `fn` runs; toast on error. */
async function withBusy(btn, fn) {
  btn.disabled = true;
  btn.classList.add('busy');
  try { await fn(); } catch (err) { toast(err.message || 'Error', 'error'); }
  finally { btn.disabled = false; btn.classList.remove('busy'); }
}

function flashButton(btn, kind) {
  if (!btn || btn.dataset.busy) return;
  const home = btn.textContent;
  btn.dataset.busy = '1';
  btn.textContent = copy.feedbackText(kind, currentLang() === 'zh' ? 'zh' : 'en');
  btn.classList.add(copy.feedbackClass(kind));
  setTimeout(() => {
    btn.textContent = home;
    btn.classList.remove('is-ok', 'is-bad');
    delete btn.dataset.busy;
  }, copy.FEEDBACK_MS);
}

// ---------- views ----------
function positionNavIndicator(animate = true) {
  const active = document.querySelector('.nav-item.active');
  const ind = $('nav-indicator');
  if (!active) return;
  ind.style.transition = animate && motionOK() ? '' : 'none';
  ind.style.transform = `translateY(${active.offsetTop}px)`;
  ind.style.height = `${active.offsetHeight}px`;
  if (!animate) requestAnimationFrame(() => { ind.style.transition = ''; });
}

function switchView(name, animate = true) {
  if (!VIEW_TITLES[name]) name = 'convert';
  const prev = state.view;
  state.view = name;
  document.body.dataset.view = name;
  document.querySelectorAll('.nav-item').forEach((x) => x.classList.toggle('active', x.dataset.view === name));
  positionNavIndicator(animate);

  const order = Object.keys(VIEW_TITLES);
  const dir = order.indexOf(name) >= order.indexOf(prev) ? 'fwd' : 'back';
  document.querySelectorAll('.view').forEach((v) => {
    const isActive = v.id === 'view-' + name;
    v.classList.remove('enter-fwd', 'enter-back');
    v.classList.toggle('active', isActive);
    if (isActive && animate && prev !== name && motionOK()) {
      v.classList.add(dir === 'fwd' ? 'enter-fwd' : 'enter-back');
      v.addEventListener('animationend', () => v.classList.remove('enter-fwd', 'enter-back'), { once: true });
    }
  });
  const title = $('page-title');
  title.textContent = t(VIEW_TITLES[name]);
  if (animate && motionOK()) { title.classList.remove('swap'); void title.offsetWidth; title.classList.add('swap'); }
  $('content').scrollTop = 0;
  if (location.hash !== '#' + name) history.replaceState(null, '', '#' + name);
  if (name === 'history') loadHistory();
  renderQueueSummary();
}

// ---------- queue ----------
let fileSeq = 0;

// Keep early drops out of the visible queue until their extensions can be checked.
let pendingPaths = null;
async function loadInputFormats(paths = []) {
  if (pendingPaths) {
    for (const path of paths) pendingPaths.push(path);
    return;
  }
  pendingPaths = [...paths];
  let timer;
  try {
    const formats = await Promise.race([
      api.invoke('decoders:list'),
      new Promise(resolve => { timer = setTimeout(() => resolve(null), 5000); }),
    ]);
    if (Array.isArray(formats?.supported) && Array.isArray(formats.plain ?? [])) {
      const all = [...formats.supported, ...(formats.plain ?? [])];
      if (all.length && all.every(ext => typeof ext === 'string' && /^\..+/.test(ext))) state.decoders = formats;
    }
  } catch { /* An unavailable list and an invalid response use the same retry path. */ }
  finally { clearTimeout(timer); }
  const waiting = pendingPaths;
  pendingPaths = null;
  if (!state.decoders) {
    toast(t('toast_formats_unavailable'), 'warn');
    return;
  }
  if (waiting.length) addFiles(waiting);
  renderAbout();
}

function isSupportedPath(p) {
  const lower = p.toLowerCase();
  return [...state.decoders.supported, ...(state.decoders.plain || [])].some((ext) => lower.endsWith(ext));
}

function addFiles(paths) {
  if (!paths.length) return;
  if (!state.decoders) return loadInputFormats(paths);
  let added = 0, skipped = 0;
  for (const p of paths) {
    if (!p) continue;
    if (state.files.find((f) => f.path === p)) continue;
    if (!isSupportedPath(p)) { skipped++; continue; }
    state.files.push({ id: ++fileSeq, path: p, name: basename(p), status: 'pending', progress: 0, outputPath: null, error: null });
    added++;
  }
  if (added) renderQueue();
  if (skipped) toast(t('toast_skipped_unsupported', { count: skipped }), 'warn');
}

/** Add resolved-link jobs; they ride the same queue/progress machinery. */
function addLinkItems(items) {
  let added = 0;
  for (const it of items) {
    const linkKey = `${it.url || ''}#${it.page ?? 1}`;
    if (state.files.find((f) => f.link && `${f.link.url || ''}#${f.link.page ?? 1}` === linkKey)) continue;
    let displayPath = it.displayPath;
    if (state.files.find((f) => f.path === displayPath)) {
      let suffix = 2;
      while (state.files.find((f) => f.path === `${it.displayPath} (${suffix})`)) suffix++;
      displayPath = `${it.displayPath} (${suffix})`;
    }
    const entry = { ...it, displayPath };
    state.files.push({ id: ++fileSeq, path: displayPath, name: displayPath, status: 'pending', progress: 0, outputPath: null, error: null, link: entry });
    added++;
  }
  if (added) renderQueue();
  return added;
}

function removeFile(f) {
  if (state.converting && !['done', 'error', 'cancelled', 'pending'].includes(f.status)) return;
  state.files = state.files.filter((x) => x !== f);
  const node = $('queue-list').querySelector(`[data-id="${f.id}"]`);
  if (node) removeWithAnimation(node, () => renderQueue());
  else renderQueue();
}

function clearFinished() {
  const gone = state.files.filter((f) => f.status === 'done' || f.status === 'cancelled');
  state.files = state.files.filter((f) => !gone.includes(f));
  gone.forEach((f) => { const n = $('queue-list').querySelector(`[data-id="${f.id}"]`); if (n) removeWithAnimation(n); });
  renderQueue();
}

// Only the directory control uses the current setting. Completed items retain their actual output path.
async function openOutputLocation(path, directory = false) {
  let result;
  if (typeof path === 'string' && path.trim()) {
    try {
      result = await api.invoke(directory ? 'file:openPath' : 'file:showInFolder', { path });
    } catch { /* A rejected bridge request is also a failure to open the location. */ }
  }
  if (!result?.ok) toast(t('toast_location_failed'), 'error');
  else if (result.fallback) toast(t('toast_location_fallback'), 'warn');
}

function updateOutputDisplay() {
  $('output-dir').textContent = state.outputDir || t('output_not_set');
  $('output-dir').title = state.outputDir || '';
  $('open-output-btn').hidden = !state.outputDir;
  $('open-output-btn').title = `${t('btn_open_folder')}\n${state.outputDir}`;
}

const STATUS_KEYS = { pending: 'status_ready', queued: 'status_queued', download: 'status_download', decrypt: 'status_decrypt', encode: 'status_encode', done: 'status_done', error: 'status_error', cancelled: 'status_cancelled' };
const ACTIVE = new Set(['queued', 'download', 'decrypt', 'encode']);

const SWIPE_ACTION_WIDTH = 88;

function bindQueueSwipe(li, face, f, action) {
  let dragging = false;
  let startX = 0;
  let origin = 0;
  let x = 0;
  let rawX = 0;

  const setX = (next) => {
    x = next;
    face.style.transform = `translate3d(${next}px,0,0)`;
  };

  li.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    if (e.target.closest('button')) return;
    dragging = true;
    startX = e.clientX;
    origin = x;
    rawX = origin;
    face.style.transition = 'none';
    try { li.setPointerCapture(e.pointerId); } catch { /* capture is optional */ }
  });

  li.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    rawX = e.clientX - startX + origin;
    setX(swipe.rubberOffset(rawX, SWIPE_ACTION_WIDTH));
  });

  const snapBack = () => {
    face.style.transition = 'transform .2s ease';
    setX(0);
  };

  const finish = () => {
    if (!dragging) return;
    dragging = false;
    face.style.transition = 'transform .2s ease';
    if (swipe.shouldCollapse(rawX, li.getBoundingClientRect().width)) {
      removeFile(f);
      if (state.files.includes(f)) snapBack();
      return;
    }
    setX(swipe.snapTarget(x, SWIPE_ACTION_WIDTH));
  };

  li.addEventListener('pointerup', finish);
  li.addEventListener('pointercancel', finish);
  action.onclick = () => {
    removeFile(f);
    if (state.files.includes(f)) snapBack();
  };
}

function buildQueueItem(f) {
  const face = el('div', { class: 'swipe-face' },
    el('div', { class: 'icon' }, icon('i-music', 'ico ico-music'), icon('i-check', 'ico ico-done'), icon('i-error', 'ico ico-error')),
    el('div', { class: 'meta' },
      el('div', { class: 'name', title: f.path }, f.name),
      el('div', { class: 'sub' }),
      el('div', { class: 'progress' }, el('div', { class: 'progress-fill' })),
    ),
    el('div', { class: 'status' }),
    el('div', { class: 'actions' },
      el('button', { class: 'btn btn-icon act-show', onclick: () => openOutputLocation(f.outputPath) }, icon('i-folder')),
      el('button', { class: 'btn btn-icon act-remove', title: t('btn_remove'), onclick: () => removeFile(f) }, icon('i-x')),
    ),
  );
  const action = el('button', { type: 'button', class: 'swipe-action', 'data-i18n': 'btn_remove' }, t('btn_remove'));
  const li = el('li', { class: 'queue-item', 'data-id': f.id }, action, face);
  bindQueueSwipe(li, face, f, action);
  if (motionOK()) li.classList.add('entering');
  li.addEventListener('animationend', () => li.classList.remove('entering'), { once: true });
  return li;
}

function renderQueueItem(f, node) {
  node = node || $('queue-list').querySelector(`[data-id="${f.id}"]`);
  if (!node) return;
  node.className = `queue-item ${f.status}` + (node.classList.contains('entering') ? ' entering' : '');
  const subEl = node.querySelector('.sub');
  subEl.textContent = f.outputPath ? '→ ' + basename(f.outputPath) : (f.error || (f.status === 'pending' ? '—' : ''));
  if (f.status === 'error' && f.errorCode) subEl.title = `诊断码：${f.errorCode}`;
  if (f.warning) {
    subEl.textContent += ' ⚠';
    if (f.warning.code === 'flac_repaired') subEl.title = t('warn_flac_repaired', { reason: f.warning.reason || 'tail' });
    else if (f.warning.code === 'flac_tail_corrupt') subEl.title = t('warn_flac_corrupt', { reason: f.warning.reason || 'tail' });
    else subEl.title = t('warn_truncated', { out: f.warning.outSec, inSec: f.warning.inSec });
  }
  const fill = node.querySelector('.progress-fill');
  const indeterminate = f.status === 'decrypt' || f.status === 'queued';
  node.querySelector('.progress').classList.toggle('indeterminate', indeterminate);
  fill.style.width = indeterminate ? '100%' : `${f.status === 'done' ? 100 : (f.progress || 0)}%`;
  const statusEl = node.querySelector('.status');
  let statusText = t(STATUS_KEYS[f.status] || 'status_ready');
  if (f.status === 'encode' || f.status === 'download') statusText = `${statusText} ${Math.round(f.progress || 0)}%`;
  if (f.status === 'done' && f.durationMs != null) statusText += ` · ${(f.durationMs / 1000).toFixed(1)}s`;
  statusEl.textContent = statusText;
  node.querySelector('.act-show').hidden = f.status !== 'done' || !f.outputPath;
  node.querySelector('.act-remove').hidden = ACTIVE.has(f.status);
  node.querySelector('.act-show').title = `${t('btn_show_in_folder')}\n${f.outputPath || ''}`;
  node.querySelector('.act-remove').title = t('btn_remove');
}

/** Reconcile the DOM list with state.files (keyed by id). */
function renderQueue() {
  const list = $('queue-list');
  const byId = new Map(Array.from(list.children).map((n) => [Number(n.dataset.id), n]));
  const wanted = new Set(state.files.map((f) => f.id));
  for (const [id, node] of byId) if (!wanted.has(id) && !node.classList.contains('leaving')) node.remove();

  let prev = null;
  for (const f of state.files) {
    let node = byId.get(f.id);
    if (!node) node = buildQueueItem(f);
    const anchor = prev ? prev.nextSibling : list.firstChild;
    if (node !== anchor) list.insertBefore(node, anchor);
    renderQueueItem(f, node);
    prev = node;
  }

  const n = state.files.length;
  const convertible = state.files.filter((f) => f.status === 'pending' || f.status === 'error' || f.status === 'cancelled').length;
  const hasQueue = n > 0 || list.querySelector('.leaving');
  $('queue').hidden = !hasQueue;
  $('dropzone').classList.toggle('compact', n > 0);
  $('queue-count').textContent = state.converting ? state.files.filter((f) => ACTIVE.has(f.status)).length : convertible;
  $('convert-bar').hidden = n === 0;
  $('convert-btn').disabled = n === 0 || state.converting || convertible === 0;
  $('cancel-btn').hidden = !state.converting;
  $('clear-queue-btn').disabled = state.converting;
  $('add-more-btn').disabled = state.converting;
  $('clear-done-btn').hidden = !state.files.some((f) => f.status === 'done' || f.status === 'cancelled');
  renderQueueSummary();
}

function renderQueueSummary() {
  const total = state.files.length;
  const done = state.files.filter((f) => f.status === 'done').length;
  const failed = state.files.filter((f) => f.status === 'error').length;
  const finished = done + failed + state.files.filter((f) => f.status === 'cancelled').length;
  const summary = $('queue-summary');
  const badge = $('nav-badge-convert');
  const overall = $('queue-overall');

  if (state.converting) {
    summary.textContent = t('summary_running', { done: finished, total });
    // Aggregate progress: finished items count 100, download counts half,
    // decrypt counts as a fixed third, encode its own percent.
    let sum = 0;
    for (const f of state.files) {
      if (f.status === 'done' || f.status === 'error' || f.status === 'cancelled') sum += 100;
      else if (f.status === 'encode') sum += f.progress || 0;
      else if (f.status === 'download') sum += (f.progress || 0) / 2;
      else if (f.status === 'decrypt') sum += 30;
    }
    overall.hidden = false;
    $('queue-overall-fill').style.width = `${total ? sum / total : 0}%`;
    $('convert-bar-info').textContent = t('summary_running', { done: finished, total });
  } else {
    overall.hidden = true;
    const pending = state.files.filter((f) => f.status === 'pending').length;
    summary.textContent = finished ? t('summary_done', { done, failed }) : (pending ? t('summary_pending', { n: pending }) : '');
    $('convert-bar-info').textContent = '';
  }
  const activeCount = state.files.filter((f) => ACTIVE.has(f.status)).length;
  const showConvertBadge = state.view !== 'convert' && (activeCount > 0 || state.files.some((f) => f.status === 'pending'));
  badge.hidden = !showConvertBadge;
  badge.textContent = activeCount || state.files.filter((f) => f.status === 'pending').length;
  const onlineBadge = $('nav-badge-online');
  if (onlineBadge) {
    const onlinePending = state.files.filter((f) => f.link && (ACTIVE.has(f.status) || f.status === 'pending')).length;
    onlineBadge.hidden = !(state.view !== 'online' && onlinePending > 0);
    onlineBadge.textContent = onlinePending;
  }
}

async function convert() {
  return runConvert();
}

async function runConvert(opts = {}) {
  if (state.converting) return;
  const outDir = opts.outputDir || state.outputDir;
  const fmt = opts.format || state.format;
  const qual = opts.quality || state.quality;
  if (!outDir) { toast(t('toast_output_folder_required'), 'error'); switchView('convert'); return; }
  if (state.ffmpeg && !state.ffmpeg.ok) toast(t('toast_ffmpeg_missing'), 'warn', 6000);

  const targets = state.files.filter((f) => (opts.linkOnly ? !!f.link : true) && (f.status === 'pending' || f.status === 'error' || f.status === 'cancelled'));
  if (targets.length === 0) return;
  state.converting = true;
  targets.forEach((f) => { f.jobId = null; f.status = 'queued'; f.progress = 0; f.error = null; f.outputPath = null; f.durationMs = null; });
  renderQueue();
  $('convert-btn').classList.add('busy');

  try {
    const r = await api.invoke('convert:start', {
      files: targets.map((f) => (f.link
        ? { kind: 'link', platform: f.link.platform, url: f.link.url, bvid: f.link.bvid, page: f.link.page, title: f.link.title, displayPath: f.path }
        : f.path)),
      format: fmt,
      quality: qual,
      outputDir: outDir,
    });
    let success = 0, fail = 0, cancelled = 0, warned = 0;
    r.results.forEach((res, i) => {
      const f = targets[i];
      if (!f) return;
      if (res.cancelled) { f.status = 'cancelled'; f.error = null; f.errorCode = null; cancelled++; }
      else if (res.error) { f.status = 'error'; f.error = res.error; f.errorCode = res.errorCode || null; fail++; }
      else {
        f.status = 'done'; f.progress = 100; f.outputPath = res.outputPath; f.durationMs = res.durationMs;
        if (res.warning) { f.warning = res.warning; warned++; }
        success++;
      }
    });
    if (warned > 0) toast(t('toast_truncated_warn', { n: warned }), 'warn', 6000);
    if (cancelled && !success && !fail) toast(t('toast_cancelled'), 'warn');
    else if (success > 0 && fail === 0) toast(t('toast_converted_success', { count: success }), 'ok');
    else if (success > 0) toast(t('toast_converted_mixed', { success, failed: fail }), 'warn');
    else toast(t('toast_converted_all_failed'), 'error');
    if (state.autoClearDone) setTimeout(clearFinished, 1200);
  } catch (e) {
    targets.forEach((f) => { if (ACTIVE.has(f.status)) { f.status = 'error'; f.error = e.message; } });
    toast(e.message || t('toast_converted_all_failed'), 'error');
  } finally {
    state.converting = false;
    $('convert-btn').classList.remove('busy');
    renderQueue();
  }
}

async function cancelAll() {
  if (!state.converting) return;
  $('cancel-btn').disabled = true;
  try { await api.invoke('convert:cancelAll'); } finally { setTimeout(() => { $('cancel-btn').disabled = false; }, 500); }
}

// ---------- history ----------
async function loadHistory() {
  try {
    const records = await api.invoke('history:get');
    const listEl = $('history-list');
    const emptyEl = $('history-empty');
    $('clear-history-btn').disabled = records.length === 0;
    emptyEl.hidden = records.length !== 0;

    listEl.replaceChildren(...records.map((r, i) => {
      const ok = r.status === 'success';
      const li = el('li', { class: `queue-item ${ok ? 'done' : 'error'}`, style: motionOK() && i < 12 ? `animation-delay:${i * 30}ms` : '' },
        el('div', { class: 'icon' }, icon(ok ? 'i-check' : 'i-error', 'ico')),
        el('div', { class: 'meta' },
          el('div', { class: 'name', title: r.outputPath || '' }, r.inputName),
          el('div', { class: 'sub' }, ok ? `→ ${r.outputName || r.targetFormat}` : `→ ${r.targetFormat} (${r.error})`),
        ),
        el('div', { class: 'time-status' },
          el('div', { class: 'status' }, ok ? t('status_success') : t('status_failed'), r.durationMs ? ` · ${(r.durationMs / 1000).toFixed(1)}s` : ''),
          el('div', { class: 'time' }, formatRelativeTime(r.ts ?? r.timestamp)),
        ),
        el('div', { class: 'actions' },
          ok && r.outputPath ? el('button', { class: 'btn btn-icon', title: `${t('btn_show_in_folder')}\n${r.outputPath}`, onclick: () => openOutputLocation(r.outputPath) }, icon('i-folder')) : null,
        ),
      );
      if (motionOK() && i < 12) li.classList.add('entering');
      return li;
    }));
  } catch (e) {
    console.error('Failed to load history:', e);
    toast(t('toast_history_load_failed'), 'error');
  }
}

function formatRelativeTime(ts) {
  if (typeof ts !== 'number' || !Number.isFinite(ts)) return '';
  const secs = Math.floor((Date.now() - ts) / 1000);
  if (secs < 60) return t('time_just_now');
  const mins = Math.floor(secs / 60);
  if (mins < 60) return t('time_mins_ago', { mins });
  const hours = Math.floor(mins / 60);
  if (hours < 24) return t('time_hours_ago', { hours });
  const days = Math.floor(hours / 24);
  if (days < 30) return t('time_days_ago', { days });
  return new Date(ts).toLocaleDateString();
}

init().catch((e) => { console.error(e); toast(t('toast_init_failed', { message: e.message }), 'error'); });

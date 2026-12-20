'use strict';

/**
 * Structured conversion error classifier — Electron-free so desktop main,
 * CLI, and tests share the same Chinese user-facing messages without leaking
 * raw English stack traces.
 */

const MESSAGES = {
  cancelled: '已取消转换',
  variant_unsupported: '暂不支持该加密变体（可在 GitHub Issue 中附文件头/样本以便适配）',
  missing_embedded_key: '文件未内嵌解密密钥：请在设置中填入 QQ 音乐 ekey 或 Cookie',
  auth_required: '需要登录态获取密钥或访问该内容：请在本机设置中配置对应平台 Cookie（仅存本机、直连平台，不上传）',
  key_missing: '本地未找到该歌曲的解密密钥：请先在酷狗音乐中播放一次目标歌曲（使密钥写入本地数据库），再重新扫描或导入 KGMusicV3.db / kgg.key',
  corrupt_file: '输入文件可能已损坏、被截断或并非受支持的音频加密格式',
  network_error: '网络请求失败或超时，请检查网络连接后重试',
  unsupported_format: '不支持的文件格式',
  ffmpeg_error: '转码失败：请确认 ffmpeg 可用且输入文件可正常解码',
  unknown: '转换失败，请稍后重试或查看诊断码',
};

function classifyError(errOrMessage, opts = {}) {
  const raw = typeof errOrMessage === 'string'
    ? errOrMessage
    : (errOrMessage && typeof errOrMessage.message === 'string' ? errOrMessage.message : String(errOrMessage || ''));
  const kind = errOrMessage && typeof errOrMessage === 'object' ? errOrMessage.kind : null;
  const lower = raw.toLowerCase();

  if (raw === 'aborted' || lower === 'cancelled' || lower === 'canceled') {
    return { code: 'cancelled', message: MESSAGES.cancelled, raw };
  }

  // LinkError kinds take precedence when present
  if (kind === 'forbidden') {
    return { code: 'auth_required', message: raw || MESSAGES.auth_required, raw };
  }
  if (kind === 'risk_control' || kind === 'network') {
    return { code: 'network_error', message: raw || MESSAGES.network_error, raw };
  }
  if (kind === 'component_missing') {
    return { code: 'ffmpeg_error', message: raw, raw };
  }
  if (kind === 'not_found') {
    return { code: 'corrupt_file', message: raw, raw };
  }
  if (kind === 'unsupported') {
    return { code: 'unsupported_format', message: raw, raw };
  }

  // Variant explicitly unsupported (KGG v7, STag tail, QRC, .uc!)
  if (
    /crypto version 7|kgg.*version 7/i.test(raw) ||
    /stag.*无内嵌|stag.*尾部变体|contains an stag but no embedded key/i.test(raw) ||
    /qrc.*暂不支持|unsupported kgg crypto version/i.test(raw) ||
    /\.uc!\s*分块缓存|belongs to the legacy decoder/i.test(raw)
  ) {
    const detail = /version 7/i.test(raw)
      ? '检测到酷狗 KGG v7 变体，当前版本暂不支持（可附文件头/样本至 Issue #6 协助适配）'
      : (/stag/i.test(raw)
        ? '检测到 QQ 音乐 STag 尾部无密钥变体，当前版本暂不支持（请在本机确认客户端版本，或附文件头/样本至 Issue 协助适配）'
        : (/qrc/i.test(raw)
          ? 'QQ 逐字歌词 .qrc 格式暂不支持解密'
          : (/\.uc!/i.test(raw) ? '网易云 .uc! 分块缓存暂不支持还原' : MESSAGES.variant_unsupported)));
    return { code: 'variant_unsupported', message: detail, raw };
  }

  // Login / cookie required (musicex, YouTube age/sign-in, empty ekey rejection)
  if (
    /musicex/i.test(raw) ||
    /qq music vip cookie required|cookie expired|provide your qq music cookie|api rejected request/i.test(raw) ||
    /sign in to confirm|age.?restrict|需登录态访问/i.test(raw)
  ) {
    const detail = /musicex|api rejected request/i.test(raw)
      ? '新版 QQ 音乐 (musicex) 未内嵌密钥或接口拒绝返回 ekey：请在本机设置中配置/更新有权访问该曲目的 QQ 音乐 Cookie（仅存本机、直连平台，不上传）后重试'
      : MESSAGES.auth_required;
    return { code: 'auth_required', message: detail, raw };
  }

  // Local key database missing key (KGG)
  if (
    /no kgg keys imported|missing kgg key for|未找到歌曲密钥|未导入任何 kgg 密钥/i.test(raw)
  ) {
    const idMatch = /missing kgg key for\s+([^\s;]+)/i.exec(raw) || /\(ID:\s*([^)]+)\)/i.exec(raw);
    const id = idMatch ? idMatch[1].trim() : '';
    const detail = id
      ? `本地未找到歌曲密钥（ID: ${id}）。请先在酷狗音乐中播放一次该歌曲，使密钥写入本地数据库后再重新扫描或导入 KGMusicV3.db / kgg.key`
      : MESSAGES.key_missing;
    return { code: 'key_missing', message: detail, raw };
  }

  // Missing embedded key (QMCv2 keyless without cookie/ekey)
  if (/no embedded key found|requires an ekey string|key is missing/i.test(raw)) {
    return { code: 'missing_embedded_key', message: MESSAGES.missing_embedded_key, raw };
  }

  // Unsupported format / no decoder
  if (/no decoder for file|unsupported output format|unsupported format/i.test(raw)) {
    const extMatch = /unsupported format:\s*([^)\s]+)/i.exec(raw);
    const detail = extMatch ? `不支持的文件格式：${extMatch[1]}` : MESSAGES.unsupported_format;
    return { code: 'unsupported_format', message: detail, raw };
  }

  // Network failures
  if (/timeout|econnrefused|enotfound|etimedout|network|网络失败|连接中断|http 5\d\d|http 429|fetch failed/i.test(raw)) {
    return { code: 'network_error', message: MESSAGES.network_error, raw };
  }

  // Corrupt / truncated / invalid header / unrecognized decrypted stream
  if (
    /bad magic|invalid magic|truncated|too small|too short|empty input|audio data is empty|缓存文件为空/i.test(raw) ||
    /not a recognized audio stream|不是可识别的音频流|ekey.*mismatched|header length is invalid|key id/i.test(raw) ||
    /invalid data found|moov atom not found|flac.*corrupt|tail.*corrupt/i.test(raw) ||
    /integrity check failed|padding is invalid|zero check failed/i.test(raw)
  ) {
    const detail = /mismatched|not a recognized audio stream|不是可识别的音频流/i.test(raw)
      ? '解密结果不是可识别的音频流：密钥/Cookie 可能不匹配或已过期，或文件已损坏'
      : MESSAGES.corrupt_file;
    return { code: 'corrupt_file', message: detail, raw };
  }

  // Output collision / ffmpeg errors
  if (/would replace the input file/i.test(raw)) {
    return { code: 'ffmpeg_error', message: '输出路径与输入文件冲突，请更换输出目录', raw };
  }
  if (/ffmpeg not found|enoent/i.test(raw)) {
    return { code: 'ffmpeg_error', message: '未找到 ffmpeg，请确认已安装或随包组件完整', raw };
  }
  if (/ffmpeg exited|decoder worker exited|audio stream/i.test(raw)) {
    return { code: 'ffmpeg_error', message: MESSAGES.ffmpeg_error, raw };
  }

  // If the upstream message is already concise Chinese without stack noise, keep it.
  if (opts.preserveChinese && /[\u4e00-\u9fff]/.test(raw) && !raw.includes('\n    at ') && raw.length <= 160) {
    return { code: 'unknown', message: raw, raw };
  }

  return { code: 'unknown', message: MESSAGES.unknown, raw };
}

module.exports = { classifyError, MESSAGES };

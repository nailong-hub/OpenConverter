package com.openconverter.app.engine

import com.openconverter.app.online.OnlineAudioException
import com.openconverter.app.online.OnlineErrorCode

/**
 * Structured conversion error classifier mirroring `src/main/error-classifier.js`.
 * Keeps UI and history free of raw English stack traces.
 */
data class ClassifiedError(
    val code: String,
    val message: String,
    val raw: String,
)

object ErrorClassifier {
    const val CANCELLED = "cancelled"
    const val VARIANT_UNSUPPORTED = "variant_unsupported"
    const val MISSING_EMBEDDED_KEY = "missing_embedded_key"
    const val AUTH_REQUIRED = "auth_required"
    const val KEY_MISSING = "key_missing"
    const val CORRUPT_FILE = "corrupt_file"
    const val UNSUPPORTED_FORMAT = "unsupported_format"
    const val NETWORK_ERROR = "network_error"
    const val FFMPEG_ERROR = "ffmpeg_error"
    const val ONLINE_UNSUPPORTED = "online_unsupported"
    const val ONLINE_RATE_LIMITED = "online_rate_limited"
    const val ONLINE_PRIVATE_OR_PAID = "online_private_or_paid"
    const val ONLINE_INVALID_MEDIA = "online_invalid_media"
    const val UNKNOWN = "unknown"

    fun classify(throwable: Throwable): ClassifiedError {
        if (throwable is OnlineAudioException) {
            val code = when (throwable.code) {
                OnlineErrorCode.CANCELLED -> CANCELLED
                OnlineErrorCode.RATE_LIMITED -> ONLINE_RATE_LIMITED
                OnlineErrorCode.PRIVATE_OR_PAID -> ONLINE_PRIVATE_OR_PAID
                OnlineErrorCode.INVALID_MEDIA, OnlineErrorCode.NO_AUDIO_STREAM -> ONLINE_INVALID_MEDIA
                OnlineErrorCode.NETWORK_ERROR, OnlineErrorCode.HTTP_ERROR -> NETWORK_ERROR
                OnlineErrorCode.UNSUPPORTED_URL,
                OnlineErrorCode.PLATFORM_UNSUPPORTED,
                OnlineErrorCode.PLAYLIST_NOT_SUPPORTED,
                OnlineErrorCode.LIVE_NOT_SUPPORTED,
                OnlineErrorCode.DURATION_EXCEEDED,
                OnlineErrorCode.SIZE_EXCEEDED -> ONLINE_UNSUPPORTED
            }
            return ClassifiedError(code, throwable.message, throwable.message)
        }
        return classifyMessage(throwable.message ?: throwable::class.simpleName ?: "error")
    }

    fun classifyMessage(rawMessage: String): ClassifiedError {
        val raw = rawMessage.trim()
        val lower = raw.lowercase()

        if (raw.isEmpty()) {
            return ClassifiedError(UNKNOWN, "转换失败，请稍后重试", raw)
        }
        if (lower == "cancelled" || lower == "canceled" || lower == "aborted") {
            return ClassifiedError(CANCELLED, "已取消转换", raw)
        }

        // Unsupported variants (KGG v7, STag tail, QRC)
        if (lower.contains("crypto version 7") || lower.contains("kgg") && lower.contains("version 7")) {
            return ClassifiedError(
                VARIANT_UNSUPPORTED,
                "检测到酷狗 KGG v7 变体，当前版本暂不支持（可附文件头/样本至 Issue #6 协助适配）",
                raw,
            )
        }
        if (lower.contains("stag") && (lower.contains("no embedded key") || lower.contains("尾部变体"))) {
            return ClassifiedError(
                VARIANT_UNSUPPORTED,
                "检测到 QQ 音乐 STag 尾部无密钥变体，当前版本暂不支持（请附文件头/样本协助适配）",
                raw,
            )
        }
        if (lower.contains("qrc") && lower.contains("暂不支持")) {
            return ClassifiedError(VARIANT_UNSUPPORTED, "QQ 逐字歌词 .qrc 格式暂不支持解密", raw)
        }
        if (lower.contains("unsupported kgg crypto version") || lower.contains("belongs to the legacy decoder")) {
            return ClassifiedError(VARIANT_UNSUPPORTED, "暂不支持该酷狗加密版本变体", raw)
        }

        // Auth / Cookie required (musicex)
        if (lower.contains("musicex") || lower.contains("vip cookie required") || lower.contains("cookie expired")) {
            return ClassifiedError(
                AUTH_REQUIRED,
                "新版 QQ 音乐 (musicex) 未内嵌密钥：请在设置中导入 QQ 音乐 Cookie（仅存本机、直连平台，不上传）后重试",
                raw,
            )
        }

        // Local KGG key missing
        if (
            lower.contains("missing kgg key for") ||
            lower.contains("no kgg keys imported") ||
            raw.contains("未找到歌曲密钥") ||
            raw.contains("未导入任何 KGG 密钥")
        ) {
            val idMatch = Regex("""Missing KGG key for ([^;]+)""", RegexOption.IGNORE_CASE).find(raw)
                ?: Regex("""\(ID:\s*([^)]+)\)""").find(raw)
            val keyId = idMatch?.groupValues?.get(1)?.trim().orEmpty()
            val msg = if (keyId.isNotBlank()) {
                "本地未找到歌曲密钥（ID: $keyId）。请先在酷狗音乐中播放一次目标歌曲（使密钥写入本地数据库），再重新同步或导入 KGMusicV3.db / kgg.key"
            } else {
                "本地尚未导入任何 KGG 密钥。请先在酷狗音乐中播放一次目标歌曲，再在设置中同步或导入 KGMusicV3.db / kgg.key"
            }
            return ClassifiedError(KEY_MISSING, msg, raw)
        }

        // Missing embedded key (keyless QMCv2)
        if (lower.contains("no embedded key") || lower.contains("key is missing") || lower.contains("requires an ekey")) {
            return ClassifiedError(
                MISSING_EMBEDDED_KEY,
                "文件未内嵌解密密钥：请在设置中配置 QQ 音乐 Cookie（仅存本机、直连平台）或使用含内嵌密钥的文件",
                raw,
            )
        }

        // Unsupported format
        if (lower.contains("no decoder for") || lower.contains("unsupported target format") || lower.contains("unsupported format")) {
            val ext = Regex("""no decoder for (\S+)""", RegexOption.IGNORE_CASE).find(raw)?.groupValues?.get(1)
            val msg = if (!ext.isNullOrBlank()) "不支持的文件格式：$ext" else "不支持的文件格式"
            return ClassifiedError(UNSUPPORTED_FORMAT, msg, raw)
        }

        // Online rate limit / risk control
        if (lower.contains("412") && (lower.contains("bilibili") || lower.contains("风控") || lower.contains("限流"))) {
            return ClassifiedError(ONLINE_RATE_LIMITED, raw, raw)
        }

        // Network errors
        if (
            lower.contains("timeout") || lower.contains("timed out") ||
            lower.contains("unknownhost") || lower.contains("connect") && lower.contains("fail") ||
            lower.contains("network") || raw.contains("网络")
        ) {
            return ClassifiedError(NETWORK_ERROR, "网络请求失败或超时，请检查网络连接后重试", raw)
        }

        // Corrupt / invalid / truncated / key mismatch
        if (
            lower.contains("bad magic") || lower.contains("invalid magic") || lower.contains("magic is invalid") ||
            lower.contains("truncated") || lower.contains("too small") || lower.contains("too short") ||
            lower.contains("empty input") || raw.contains("文件为空") ||
            lower.contains("header length is invalid") || lower.contains("zero check failed") ||
            lower.contains("not a recognized audio stream") || raw.contains("格式无法识别")
        ) {
            val msg = if (lower.contains("not a recognized audio stream") || raw.contains("格式无法识别")) {
                "解密结果不是可识别的音频流：密钥/Cookie 可能不匹配或已过期，或文件已损坏"
            } else {
                "输入文件可能已损坏、被截断或并非受支持的音频加密格式"
            }
            return ClassifiedError(CORRUPT_FILE, msg, raw)
        }

        // FFmpeg failures
        if (lower.contains("ffmpeg")) {
            return ClassifiedError(FFMPEG_ERROR, "转码失败：请确认输入文件未损坏或更换目标格式重试", raw)
        }

        // Keep concise Chinese messages without stack traces
        if (Regex("[\\u4e00-\\u9fff]").containsMatchIn(raw) && !raw.contains("\n    at ") && raw.length <= 180) {
            return ClassifiedError(UNKNOWN, raw, raw)
        }

        return ClassifiedError(UNKNOWN, "转换失败，请稍后重试或检查文件权限与格式", raw)
    }
}

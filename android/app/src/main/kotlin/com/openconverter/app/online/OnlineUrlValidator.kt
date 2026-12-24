package com.openconverter.app.online

import java.net.URI
import java.net.URL

object OnlineUrlValidator {
    const val MAX_URL_LEN = 2048
    const val MAX_DURATION_SECS = 6 * 3600
    const val MAX_DOWNLOAD_BYTES = 512L * 1024L * 1024L
    const val MAX_COVER_BYTES = 4 * 1024 * 1024
    const val MAX_STEM_CHARS = 100

    private val ALLOWED_CDN_SUFFIXES = listOf(
        ".bilivideo.com",
        ".bilivideo.cn",
        ".bilivideo.net",
        ".hdslb.com",
        ".acgvideo.com",
        ".akamaized.net",
    )

    private val IPV4_LITERAL = Regex("""^\d{1,3}(\.\d{1,3}){3}$""")
    private val ILLEGAL_STEM_CHARS = Regex("""[\u0000-\u001F\\/:*?"<>|]+""")
    private val MULTI_SPACE = Regex("""\s+""")

    fun parseAndValidateBilibiliUrl(raw: String): CanonicalBilibiliUrl {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "请输入有效的 Bilibili 公开单视频 HTTPS 链接",
            )
        }
        if (trimmed.length > MAX_URL_LEN || trimmed.startsWith('-') ||
            trimmed.any { it.isWhitespace() || it.isISOControl() }
        ) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "链接格式无效：包含非法字符或超长",
            )
        }
        if (!trimmed.startsWith("https://", ignoreCase = true)) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "仅支持标准 HTTPS 公开单视频链接（拒绝 HTTP、本地文件及其他协议）",
            )
        }

        val afterScheme = trimmed.substring(8).substringBefore('#')
        val splitIdx = afterScheme.indexOfFirst { it == '/' || it == '?' }
        val authority = if (splitIdx >= 0) afterScheme.substring(0, splitIdx) else afterScheme
        val rest = if (splitIdx >= 0) afterScheme.substring(splitIdx) else ""

        if (authority.isEmpty() || authority.contains('@') || authority.contains(':') ||
            authority.contains('[') || authority.contains(']') || authority.contains('\\')
        ) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "链接域名无效：不允许自定义端口、用户信息或 IP 地址",
            )
        }

        val host = authority.lowercase()
        if (host == "localhost" || IPV4_LITERAL.matches(host)) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "不允许访问本地或 IP 地址链接",
            )
        }

        val qIdx = rest.indexOf('?')
        val path = if (qIdx >= 0) rest.substring(0, qIdx) else rest
        val query = if (qIdx >= 0) rest.substring(qIdx + 1) else null

        if (containsEncodedPathTrick(path) || query?.contains('\\') == true) {
            throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "链接路径包含非法转义或遍历字符",
            )
        }

        val params = parseQueryParams(query)
        val hasPlaylistParam = params.any { (k, v) ->
            (k.equals("list", true) || k.equals("playlist", true)) && v.isNotEmpty()
        }

        return when (host) {
            "live.bilibili.com" -> throw OnlineAudioException(
                OnlineErrorCode.LIVE_NOT_SUPPORTED,
                "暂不支持 Bilibili 直播链接，请提供公开单视频链接",
            )
            "b23.tv", "bili2233.cn" -> throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "暂不支持短链（b23.tv），请粘贴完整的 https://www.bilibili.com/video/BV... 链接",
            )
            "www.youtube.com", "youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be" ->
                throw OnlineAudioException(
                    OnlineErrorCode.PLATFORM_UNSUPPORTED,
                    "Android 端当前仅支持 Bilibili 公开单视频，暂未接入 YouTube 解析引擎",
                )
            "www.bilibili.com", "bilibili.com", "m.bilibili.com" -> {
                val trimmedPath = path.trimEnd('/')
                if (trimmedPath == "/list" || trimmedPath.startsWith("/list/") ||
                    trimmedPath.startsWith("/medialist/") || hasPlaylistParam
                ) {
                    throw OnlineAudioException(
                        OnlineErrorCode.PLAYLIST_NOT_SUPPORTED,
                        "暂不支持播单/合集链接，请提供单个公开视频 BV 链接",
                    )
                }
                if (trimmedPath == "/bangumi" || trimmedPath.startsWith("/bangumi/")) {
                    throw OnlineAudioException(
                        OnlineErrorCode.PRIVATE_OR_PAID,
                        "暂不支持番剧/影视剧集链接，请提供公开单视频 BV 链接",
                    )
                }
                if (!trimmedPath.startsWith("/video/")) {
                    throw OnlineAudioException(
                        OnlineErrorCode.UNSUPPORTED_URL,
                        "仅支持 Bilibili 公开单视频链接（https://www.bilibili.com/video/BV...）",
                    )
                }
                val rawBvid = trimmedPath.removePrefix("/video/")
                if (rawBvid.contains('/')) {
                    throw OnlineAudioException(
                        OnlineErrorCode.UNSUPPORTED_URL,
                        "无效的 Bilibili 单视频路径",
                    )
                }
                val bvid = canonicalizeBvid(rawBvid) ?: throw OnlineAudioException(
                    OnlineErrorCode.UNSUPPORTED_URL,
                    "无效的 Bilibili BV 号（需要标准 12 位 BV 编号）",
                )
                val page = parsePageParam(params)
                val canonicalUrl = if (page <= 1) {
                    "https://www.bilibili.com/video/$bvid"
                } else {
                    "https://www.bilibili.com/video/$bvid?p=$page"
                }
                CanonicalBilibiliUrl(bvid, page, canonicalUrl)
            }
            else -> throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "仅支持 Bilibili 公开单视频 HTTPS 链接（https://www.bilibili.com/video/BV...）",
            )
        }
    }

    fun validateApiUrl(raw: String): URL {
        val uri = parseStrictHttpsUri(raw)
        val host = uri.host?.lowercase().orEmpty()
        if (uri.port != -1 && uri.port != 443) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "非法接口端口")
        }
        if (host != "api.bilibili.com") {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "非法接口域名：$host")
        }
        return uri.toURL()
    }

    fun validateCdnAudioUrl(raw: String): URL {
        val uri = parseStrictHttpsUri(raw)
        val host = uri.host?.lowercase().orEmpty()
        if (host.isEmpty() || IPV4_LITERAL.matches(host) || host.contains(':')) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "非法音频 CDN 域名")
        }
        val port = uri.port
        if (port != -1 && port != 443 && port !in 1024..65535) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "非法音频 CDN 端口：$port")
        }
        if (ALLOWED_CDN_SUFFIXES.none { suffix -> host.endsWith(suffix) && host.length > suffix.length }) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "未授权的音频 CDN 域名：$host")
        }
        return uri.toURL()
    }

    fun normalizeCoverUrl(raw: String?): String? {
        val trimmed = raw?.trim().orEmpty()
        if (trimmed.isEmpty()) return null
        val upgraded = if (trimmed.startsWith("http://", ignoreCase = true)) {
            "https://" + trimmed.substring(7)
        } else {
            trimmed
        }
        return upgraded.takeIf { isAllowedCoverUrl(it) }
    }

    fun isAllowedCoverUrl(raw: String): Boolean {
        val uri = runCatching { parseStrictHttpsUri(raw) }.getOrNull() ?: return false
        val host = uri.host?.lowercase().orEmpty()
        if (uri.port != -1 && uri.port != 443) return false
        return host.endsWith(".hdslb.com") && host.length > ".hdslb.com".length && !IPV4_LITERAL.matches(host)
    }

    fun validateCoverUrl(raw: String): URL {
        if (!isAllowedCoverUrl(raw)) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "未授权的封面域名")
        }
        return URI(raw).toURL()
    }

    fun sanitizeStem(
        title: String,
        part: String?,
        totalPages: Int,
        page: Int,
        fallbackBvid: String,
    ): String {
        val cleanTitle = title.trim()
        val cleanPart = part?.trim().orEmpty()
        val combined = if (totalPages > 1 && cleanPart.isNotEmpty() && cleanPart != cleanTitle) {
            "$cleanTitle - P$page $cleanPart"
        } else {
            cleanTitle
        }
        val replaced = ILLEGAL_STEM_CHARS.replace(combined, "_")
            .let { MULTI_SPACE.replace(it, " ") }
            .trim()
            .trim('.')
            .trim()
        if (replaced.isEmpty()) return fallbackBvid
        return if (replaced.length > MAX_STEM_CHARS) {
            replaced.substring(0, MAX_STEM_CHARS).trimEnd('.', ' ')
        } else {
            replaced
        }
    }

    fun detectAudioFormatExt(header: ByteArray, mimeType: String?): String? {
        if (header.size < 4) return null
        val prefixAscii = String(header, 0, minOf(header.size, 32), Charsets.ISO_8859_1)
            .trimStart()
            .lowercase()
        if (prefixAscii.startsWith("<html") || prefixAscii.startsWith("<!doctype") ||
            prefixAscii.startsWith("<?xml") || prefixAscii.startsWith("#extm3u") ||
            prefixAscii.startsWith("{") || prefixAscii.startsWith("[")
        ) {
            return null
        }

        if (header.size >= 8 &&
            header[4] == 'f'.code.toByte() && header[5] == 't'.code.toByte() &&
            header[6] == 'y'.code.toByte() && header[7] == 'p'.code.toByte()
        ) {
            return "m4s"
        }
        if (header[0] == 'f'.code.toByte() && header[1] == 'L'.code.toByte() &&
            header[2] == 'a'.code.toByte() && header[3] == 'C'.code.toByte()
        ) {
            return "flac"
        }
        if (header[0] == 'O'.code.toByte() && header[1] == 'g'.code.toByte() &&
            header[2] == 'g'.code.toByte() && header[3] == 'S'.code.toByte()
        ) {
            return "ogg"
        }
        if (header.size >= 12 &&
            header[0] == 'R'.code.toByte() && header[1] == 'I'.code.toByte() &&
            header[2] == 'F'.code.toByte() && header[3] == 'F'.code.toByte() &&
            header[8] == 'W'.code.toByte() && header[9] == 'A'.code.toByte() &&
            header[10] == 'V'.code.toByte() && header[11] == 'E'.code.toByte()
        ) {
            return "wav"
        }
        if (header[0] == 0x1A.toByte() && header[1] == 0x45.toByte() &&
            header[2] == 0xDF.toByte() && header[3] == 0xA3.toByte()
        ) {
            return "webm"
        }
        if (header[0] == 'I'.code.toByte() && header[1] == 'D'.code.toByte() &&
            header[2] == '3'.code.toByte()
        ) {
            return "mp3"
        }
        val b0 = header[0].toInt() and 0xFF
        val b1 = header[1].toInt() and 0xFF
        val isAdts = b0 == 0xFF && (b1 == 0xF1 || b1 == 0xF9)
        if (b0 == 0xFF && (b1 and 0xE0) == 0xE0) {
            if (isAdts && mimeType?.contains("mpeg", ignoreCase = true) != true) return "aac"
            return "mp3"
        }
        return null
    }

    fun isValidImageHeader(bytes: ByteArray): Boolean {
        if (bytes.size < 12) return false
        val isJpeg = (bytes[0].toInt() and 0xFF) == 0xFF && (bytes[1].toInt() and 0xFF) == 0xD8 &&
            (bytes[2].toInt() and 0xFF) == 0xFF
        val isPng = (bytes[0].toInt() and 0xFF) == 0x89 && bytes[1] == 'P'.code.toByte() &&
            bytes[2] == 'N'.code.toByte() && bytes[3] == 'G'.code.toByte()
        val isWebp = bytes[0] == 'R'.code.toByte() && bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte() && bytes[3] == 'F'.code.toByte() &&
            bytes[8] == 'W'.code.toByte() && bytes[9] == 'E'.code.toByte() &&
            bytes[10] == 'B'.code.toByte() && bytes[11] == 'P'.code.toByte()
        return isJpeg || isPng || isWebp
    }

    private fun parseStrictHttpsUri(raw: String): URI {
        val trimmed = raw.trim()
        if (trimmed.isEmpty() || trimmed.any { it.isISOControl() || it.isWhitespace() }) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "非法网络链接")
        }
        val uri = runCatching { URI(trimmed) }.getOrNull()
            ?: throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "无法解析网络链接")
        if (!uri.scheme.equals("https", ignoreCase = true)) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "仅允许 HTTPS 链接")
        }
        if (uri.rawUserInfo != null || uri.host.isNullOrBlank()) {
            throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "链接包含非法用户信息或缺少域名")
        }
        return uri
    }

    private fun canonicalizeBvid(raw: String): String? {
        if (raw.length != 12) return null
        if (!(raw[0].equals('B', true) && raw[1].equals('V', true))) return null
        if (!raw.substring(2).all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }) return null
        return "BV" + raw.substring(2)
    }

    private fun containsEncodedPathTrick(path: String): Boolean {
        val lower = path.lowercase()
        return lower.contains("..") || lower.contains('\\') ||
            lower.contains("%2f") || lower.contains("%5c") ||
            lower.contains("%2e") || lower.contains("%00")
    }

    private fun parseQueryParams(query: String?): List<Pair<String, String>> {
        if (query.isNullOrEmpty()) return emptyList()
        return query.split('&').mapNotNull { seg ->
            if (seg.isEmpty()) return@mapNotNull null
            val eq = seg.indexOf('=')
            if (eq >= 0) seg.substring(0, eq) to seg.substring(eq + 1) else seg to ""
        }.filter { it.first.isNotEmpty() }
    }

    private fun parsePageParam(params: List<Pair<String, String>>): Int {
        var explicitPage: Int? = null
        for ((k, v) in params) {
            if (k == "p") {
                if (v.isEmpty() || !v.all { it in '0'..'9' }) {
                    throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "无效的 Bilibili 分P参数 p")
                }
                val parsed = v.toIntOrNull()?.takeIf { it in 1..999 }
                    ?: throw OnlineAudioException(
                        OnlineErrorCode.UNSUPPORTED_URL,
                        "Bilibili 分P参数 p 超出允许范围（1-999）",
                    )
                if (explicitPage != null && explicitPage != parsed) {
                    throw OnlineAudioException(OnlineErrorCode.UNSUPPORTED_URL, "Bilibili 链接包含冲突的分P参数")
                }
                explicitPage = parsed
            }
        }
        return explicitPage ?: 1
    }
}

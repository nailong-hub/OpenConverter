package com.openconverter.app.online

import kotlinx.coroutines.CancellationException
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.URL

data class HttpTextResponse(val code: Int, val body: String)

data class HttpDownloadResult(val code: Int, val bytesWritten: Long, val contentType: String?)

interface OnlineHttpPort {
    fun getText(
        url: String,
        headers: Map<String, String>,
        timeoutMs: Int,
        maxBytes: Int,
        validateUrl: (String) -> URL,
    ): HttpTextResponse

    fun getBytes(
        url: String,
        headers: Map<String, String>,
        timeoutMs: Int,
        maxBytes: Int,
        validateUrl: (String) -> URL,
    ): ByteArray?

    fun downloadToFile(
        url: String,
        headers: Map<String, String>,
        dest: File,
        timeoutMs: Int,
        maxBytes: Long,
        validateUrl: (String) -> URL,
        isCancelled: () -> Boolean,
        onProgress: (downloadedBytes: Long, totalBytes: Long) -> Unit,
    ): HttpDownloadResult
}

class JvmOnlineHttpPort(
    private val resolveAddresses: (String) -> Array<InetAddress> = { InetAddress.getAllByName(it) },
    private val openConnection: (URL) -> HttpURLConnection = { it.openConnection() as HttpURLConnection },
    private val maxRedirects: Int = 3,
) : OnlineHttpPort {

    override fun getText(
        url: String,
        headers: Map<String, String>,
        timeoutMs: Int,
        maxBytes: Int,
        validateUrl: (String) -> URL,
    ): HttpTextResponse {
        val conn = connectWithRedirects(url, headers, timeoutMs, validateUrl)
        try {
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val bytes = stream?.use { readBounded(it, maxBytes.toLong(), { false }) } ?: ByteArray(0)
            return HttpTextResponse(code, String(bytes, Charsets.UTF_8))
        } finally {
            conn.disconnect()
        }
    }

    override fun getBytes(
        url: String,
        headers: Map<String, String>,
        timeoutMs: Int,
        maxBytes: Int,
        validateUrl: (String) -> URL,
    ): ByteArray? {
        val conn = connectWithRedirects(url, headers, timeoutMs, validateUrl)
        try {
            val code = conn.responseCode
            if (code !in 200..299) return null
            val contentLength = conn.contentLengthLong
            if (contentLength > maxBytes) return null
            return conn.inputStream.use { readBounded(it, maxBytes.toLong(), { false }) }
        } finally {
            conn.disconnect()
        }
    }

    override fun downloadToFile(
        url: String,
        headers: Map<String, String>,
        dest: File,
        timeoutMs: Int,
        maxBytes: Long,
        validateUrl: (String) -> URL,
        isCancelled: () -> Boolean,
        onProgress: (downloadedBytes: Long, totalBytes: Long) -> Unit,
    ): HttpDownloadResult {
        val conn = connectWithRedirects(url, headers, timeoutMs, validateUrl)
        try {
            val code = conn.responseCode
            if (code !in 200..299) {
                return HttpDownloadResult(code, 0L, conn.contentType)
            }
            val totalBytes = conn.contentLengthLong
            if (totalBytes > maxBytes) {
                throw OnlineAudioException(
                    OnlineErrorCode.SIZE_EXCEEDED,
                    "音频流大小超过安全上限（${maxBytes / (1024 * 1024)} MB）",
                )
            }
            var written = 0L
            var lastReportedPct = -1
            conn.inputStream.use { input ->
                FileOutputStream(dest).use { output ->
                    val buf = ByteArray(32 * 1024)
                    while (true) {
                        if (isCancelled()) throw CancellationException("Download cancelled")
                        val n = input.read(buf)
                        if (n < 0) break
                        written += n
                        if (written > maxBytes) {
                            throw OnlineAudioException(
                                OnlineErrorCode.SIZE_EXCEEDED,
                                "音频流大小超过安全上限（${maxBytes / (1024 * 1024)} MB）",
                            )
                        }
                        output.write(buf, 0, n)
                        if (totalBytes > 0L) {
                            val pct = ((written * 100L) / totalBytes).toInt().coerceIn(0, 100)
                            if (pct != lastReportedPct) {
                                lastReportedPct = pct
                                onProgress(written, totalBytes)
                            }
                        } else if (written / (256 * 1024) != (written - n) / (256 * 1024)) {
                            onProgress(written, -1L)
                        }
                    }
                    output.flush()
                }
            }
            return HttpDownloadResult(code, written, conn.contentType)
        } finally {
            conn.disconnect()
        }
    }

    private fun connectWithRedirects(
        startUrl: String,
        headers: Map<String, String>,
        timeoutMs: Int,
        validateUrl: (String) -> URL,
    ): HttpURLConnection {
        var current = startUrl
        for (hop in 0..maxRedirects) {
            val parsed = validateUrl(current)
            verifyPublicHost(parsed.host)
            val conn = openConnection(parsed)
            conn.instanceFollowRedirects = false
            conn.useCaches = false
            conn.requestMethod = "GET"
            conn.connectTimeout = timeoutMs
            conn.readTimeout = timeoutMs
            for ((k, v) in headers) conn.setRequestProperty(k, v)
            val code = conn.responseCode
            if (code in setOf(301, 302, 303, 307, 308)) {
                val location = conn.getHeaderField("Location")
                conn.disconnect()
                if (location.isNullOrBlank() || hop == maxRedirects) {
                    throw OnlineAudioException(OnlineErrorCode.HTTP_ERROR, "重定向次数过多或目标为空")
                }
                current = parsed.toURI().resolve(location).toString()
                continue
            }
            return conn
        }
        throw OnlineAudioException(OnlineErrorCode.HTTP_ERROR, "重定向次数过多")
    }

    private fun verifyPublicHost(host: String) {
        val addrs = try {
            resolveAddresses(host)
        } catch (e: IOException) {
            throw OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "无法解析域名：$host", e)
        }
        if (addrs.isEmpty()) {
            throw OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "域名无可用地址：$host")
        }
        for (addr in addrs) {
            if (addr.isLoopbackAddress || addr.isAnyLocalAddress ||
                addr.isLinkLocalAddress || addr.isSiteLocalAddress || addr.isMulticastAddress
            ) {
                throw OnlineAudioException(
                    OnlineErrorCode.UNSUPPORTED_URL,
                    "拒绝访问内网或本地地址：$host",
                )
            }
        }
    }

    private fun readBounded(
        input: java.io.InputStream,
        maxBytes: Long,
        isCancelled: () -> Boolean,
    ): ByteArray {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(8 * 1024)
        var total = 0L
        while (true) {
            if (isCancelled()) throw CancellationException("Request cancelled")
            val n = input.read(buf)
            if (n < 0) break
            total += n
            if (total > maxBytes) {
                throw OnlineAudioException(OnlineErrorCode.SIZE_EXCEEDED, "响应内容超过安全大小上限")
            }
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }
}

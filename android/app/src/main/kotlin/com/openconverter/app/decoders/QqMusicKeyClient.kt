package com.openconverter.app.decoders

import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

data class MusicexMeta(
    val songMid: String,
    val fileMid: String,
    val rawFilename: String,
)

/**
 * Direct client to QQ Music's `vkey.GetVkeyServer/CgiGetVkey` endpoint.
 * Mirrors desktop `src/decoders/qmc.js:fetchEkeyFromApi`.
 *
 * Compliance boundary: only queries using the user's own local cookie directly
 * against `u.y.qq.com`, never logs or uploads cookies, and caches resolved ekeys
 * locally so repeat conversions stay offline.
 */
class QqMusicKeyClient(
    private val store: QqCredentialPort,
    private val httpPost: (url: String, body: String, headers: Map<String, String>) -> Pair<Int, String> = ::defaultPost,
) {
    fun resolveEkey(meta: MusicexMeta): String {
        val cacheKey = meta.fileMid.ifBlank { meta.songMid }
        store.getCachedEkey(cacheKey)?.let { return it }

        val creds = store.loadCredentials()
            ?: throw IllegalArgumentException("This file was encrypted with a newer QQ Music client (musicex) without an embedded key. QQ Music VIP Cookie required.")
        if (creds.uin.isBlank()) {
            throw IllegalArgumentException("QQ Music Cookie expired or missing UIN. Please re-import your QQ Music Cookie in Settings.")
        }

        val targetFilename = buildTargetFilename(meta)
        val payload = JSONObject().apply {
            put("comm", JSONObject().apply {
                put("cv", 4747474)
                put("ct", 24)
                put("format", "json")
                put("inCharset", "utf-8")
                put("outCharset", "utf-8")
                put("notice", 0)
                put("platform", "yqq.json")
                put("needNewCode", 1)
                put("uin", creds.uin.toLongOrNull() ?: creds.uin)
                put("g_tk_new_20200303", 5381)
                put("g_tk", 5381)
            })
            put("req_1", JSONObject().apply {
                put("module", "vkey.GetVkeyServer")
                put("method", "CgiGetVkey")
                put("param", JSONObject().apply {
                    put("filename", JSONArray().put(targetFilename))
                    put("guid", creds.guid.ifBlank { "10000" })
                    put("songmid", JSONArray().put(meta.songMid))
                    put("songtype", JSONArray().put(0))
                    put("uin", creds.uin)
                    put("loginflag", 1)
                    put("platform", "20")
                })
            })
        }.toString()

        val (code, body) = try {
            httpPost(
                ENDPOINT,
                payload,
                mapOf(
                    "Content-Type" to "application/json",
                    "Cookie" to creds.cookie,
                    "Referer" to "https://y.qq.com/",
                    "User-Agent" to "QQMusic/21",
                ),
            )
        } catch (e: Exception) {
            throw IllegalStateException("network timeout fetching QQ ekey: ${e.message}", e)
        }
        if (code !in 200..299) {
            throw IllegalStateException("network error HTTP $code fetching QQ ekey")
        }

        val json = runCatching { JSONObject(body) }.getOrNull()
            ?: throw IllegalStateException("invalid QQ API response")
        val midurlinfo = json.optJSONObject("req_1")
            ?.optJSONObject("data")
            ?.optJSONArray("midurlinfo")
        val ekey = if (midurlinfo != null && midurlinfo.length() > 0) {
            midurlinfo.optJSONObject(0)?.optString("ekey").orEmpty().trim()
        } else ""
        if (ekey.isEmpty()) {
            throw IllegalArgumentException("QQ Music VIP Cookie required or cookie expired (empty ekey)")
        }
        store.cacheEkey(cacheKey, ekey)
        return ekey
    }

    internal fun buildTargetFilename(meta: MusicexMeta): String {
        val raw = meta.rawFilename.trim()
        if (raw.isNotEmpty() && Regex("""\.(mflac\d*|mgg\d*|mggl)$""", RegexOption.IGNORE_CASE).containsMatchIn(raw)) {
            return raw
        }
        val ext = if (meta.fileMid.startsWith("F0")) ".mflac" else ".mgg"
        return "${meta.fileMid}$ext"
    }

    companion object {
        private const val ENDPOINT = "https://u.y.qq.com/cgi-bin/musicu.fcg"

        private fun defaultPost(url: String, body: String, headers: Map<String, String>): Pair<Int, String> {
            val conn = (URL(url).openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                doOutput = true
                connectTimeout = 15_000
                readTimeout = 15_000
                headers.forEach { (k, v) -> setRequestProperty(k, v) }
            }
            return try {
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                val code = conn.responseCode
                val stream = if (code in 200..299) conn.inputStream else conn.errorStream
                val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
                code to text
            } finally {
                conn.disconnect()
            }
        }
    }
}

package com.openconverter.app.meta

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/**
 * QQ Music public lyrics & cover client mirroring `src/main/qq-lyric-http.js`.
 * Endpoints verified live on 2026-12-20:
 *   - `smartbox_new.fcg` (search)
 *   - `fcg_play_single_song.fcg` (duration + case-sensitive album.mid)
 *   - `fcg_query_lyric_new.fcg?nobase64=1` (lyric)
 *   - `y.gtimg.cn/music/photo_new/T002R500x500M000<albumMid>.jpg` (cover)
 */
object QqMusicLyricHttp {
    private const val DEFAULT_TIMEOUT_MS = 15_000

    @Volatile
    internal var httpGet: ((url: String, timeoutMs: Int) -> Pair<Int, String>?)? = null

    private fun get(url: String, timeoutMs: Int): Pair<Int, String>? {
        httpGet?.let { return it(url, timeoutMs) }
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(url).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = timeoutMs
                readTimeout = timeoutMs
                setRequestProperty("User-Agent", "Mozilla/5.0")
                setRequestProperty("Referer", "https://y.qq.com/")
                connect()
            }
            if (conn.responseCode !in 200..299) return null
            conn.responseCode to conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    fun coverUrl(albumMid: String?): String? {
        val mid = albumMid?.trim().orEmpty()
        if (mid.isEmpty()) return null
        return "https://y.gtimg.cn/music/photo_new/T002R500x500M000${URLEncoder.encode(mid, "UTF-8")}.jpg"
    }

    fun searchSongs(keyword: String, timeoutMs: Int = DEFAULT_TIMEOUT_MS): List<TrackCandidate> {
        val kw = keyword.trim()
        if (kw.isEmpty()) return emptyList()
        val encoded = URLEncoder.encode(kw, "UTF-8")
        val (_, body) = get("https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key=$encoded&format=json", timeoutMs)
            ?: return emptyList()
        return runCatching {
            val json = JSONObject(body)
            if (json.optInt("code") != 0) return@runCatching emptyList()
            val items = json.optJSONObject("data")?.optJSONObject("song")?.optJSONArray("itemlist")
                ?: return@runCatching emptyList()
            (0 until items.length()).mapNotNull { i ->
                val obj = items.optJSONObject(i) ?: return@mapNotNull null
                val mid = obj.optString("mid").trim()
                if (mid.isEmpty()) null else TrackCandidate(
                    id = mid,
                    title = obj.optString("name"),
                    artist = obj.optString("singer"),
                )
            }
        }.getOrDefault(emptyList())
    }

    fun fetchSongDetail(songmid: String, timeoutMs: Int = DEFAULT_TIMEOUT_MS): TrackCandidate? {
        val mid = songmid.trim()
        if (mid.isEmpty()) return null
        val (_, body) = get(
            "https://c.y.qq.com/v8/fcg-bin/fcg_play_single_song.fcg?songmid=${URLEncoder.encode(mid, "UTF-8")}&format=json",
            timeoutMs,
        ) ?: return null
        return runCatching {
            val item = JSONObject(body).optJSONArray("data")?.optJSONObject(0) ?: return@runCatching null
            val singers = item.optJSONArray("singer")?.let { arr ->
                (0 until arr.length()).mapNotNull { arr.optJSONObject(it)?.optString("name")?.takeIf { n -> n.isNotBlank() } }
                    .joinToString("/")
            }.orEmpty()
            val albumMid = item.optJSONObject("album")?.optString("mid")
            val interval = item.optDouble("interval", 0.0).takeIf { it > 0.0 }
            TrackCandidate(mid, item.optString("name"), singers, interval, coverUrl(albumMid))
        }.getOrNull()
    }

    fun fetchLyricByMid(songmid: String, timeoutMs: Int = DEFAULT_TIMEOUT_MS): String? {
        val mid = songmid.trim()
        if (mid.isEmpty()) return null
        val (_, body) = get(
            "https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=${URLEncoder.encode(mid, "UTF-8")}&format=json&nobase64=1",
            timeoutMs,
        ) ?: return null
        return runCatching {
            val json = JSONObject(body)
            if (json.optInt("retcode", -1) != 0) return@runCatching null
            json.optString("lyric").trim().takeIf { it.isNotEmpty() }
        }.getOrNull()
    }
}

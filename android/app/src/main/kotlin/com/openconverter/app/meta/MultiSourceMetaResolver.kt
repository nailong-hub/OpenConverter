package com.openconverter.app.meta

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/**
 * Multi-source online lyrics + album cover resolver (NetEase -> KuGou -> QQ)
 * mirroring `src/main/multi-source-meta.js`.
 */
object MultiSourceMetaResolver {
    private const val TIMEOUT_MS = 15_000
    private const val MAX_COVER_BYTES = 5 * 1024 * 1024

    fun resolveLyric(
        title: String?,
        artist: String?,
        filename: String,
        durationSec: Double?,
        threshold: Double = TrackMatcher.DEFAULT_THRESHOLD,
    ): String? {
        val parsed = if (title.isNullOrBlank() || artist.isNullOrBlank()) TrackMatcher.parseFilename(filename) else TrackQuery("")
        val query = TrackQuery(
            title = title?.takeIf { it.isNotBlank() } ?: parsed.title,
            artist = artist?.takeIf { it.isNotBlank() } ?: parsed.artist,
            durationSec = durationSec?.takeIf { it > 0.0 },
        )
        val keyword = listOf(query.title, query.artist).filter { it.isNotBlank() }.joinToString(" ")
        if (keyword.isBlank()) return null

        // 1. NetEase
        val ncmHit = TrackMatcher.pickBest(query, searchNeteaseSongs(keyword), threshold)
        if (ncmHit != null) {
            val json = NeteaseLyricHttp.fetchJson(ncmHit.candidate.id)
            val lrc = json?.let { NeteaseLyricParser.toLrc(it.toByteArray(Charsets.UTF_8)) }
            if (!lrc.isNullOrBlank()) return lrc
        }

        // 2. KuGou song_search_v2 -> hash -> lyrics.kugou.com
        val kgHit = TrackMatcher.pickBest(query, KugouLyricHttp.searchSongsByKeyword(keyword), threshold)
        if (kgHit != null) {
            val lrc = KugouLyricHttp.fetchLyricByHash(kgHit.candidate.id)
            if (!lrc.isNullOrBlank()) return lrc
        }

        // 3. QQ smartbox -> single_song detail -> lyric
        val qqCandidates = QqMusicLyricHttp.searchSongs(keyword).take(3).map { cand ->
            QqMusicLyricHttp.fetchSongDetail(cand.id) ?: cand
        }
        val qqHit = TrackMatcher.pickBest(query, qqCandidates, threshold)
        if (qqHit != null) {
            val raw = QqMusicLyricHttp.fetchLyricByMid(qqHit.candidate.id)
            val lrc = raw?.let { NeteaseLyricParser.toLrc(it.toByteArray(Charsets.UTF_8)) ?: it }
            if (!lrc.isNullOrBlank()) return lrc
        }
        return null
    }

    fun resolveCoverBytes(
        musicId: String?,
        title: String?,
        artist: String?,
        filename: String,
        durationSec: Double?,
        threshold: Double = TrackMatcher.DEFAULT_THRESHOLD,
    ): ByteArray? {
        if (!musicId.isNullOrBlank()) {
            val url = fetchNeteaseCoverUrl(musicId)
            val bytes = downloadImage(url, "https://music.163.com/")
            if (bytes != null) return bytes
        }
        val parsed = if (title.isNullOrBlank() || artist.isNullOrBlank()) TrackMatcher.parseFilename(filename) else TrackQuery("")
        val query = TrackQuery(
            title = title?.takeIf { it.isNotBlank() } ?: parsed.title,
            artist = artist?.takeIf { it.isNotBlank() } ?: parsed.artist,
            durationSec = durationSec?.takeIf { it > 0.0 },
        )
        val keyword = listOf(query.title, query.artist).filter { it.isNotBlank() }.joinToString(" ")
        if (keyword.isBlank()) return null

        val ncmHit = TrackMatcher.pickBest(query, searchNeteaseSongs(keyword), threshold)
        if (ncmHit != null) {
            val bytes = downloadImage(fetchNeteaseCoverUrl(ncmHit.candidate.id), "https://music.163.com/")
            if (bytes != null) return bytes
        }
        val kgHit = TrackMatcher.pickBest(query, KugouLyricHttp.searchSongsByKeyword(keyword), threshold)
        if (kgHit?.candidate?.coverUrl != null) {
            val bytes = downloadImage(kgHit.candidate.coverUrl, null)
            if (bytes != null) return bytes
        }
        val qqCandidates = QqMusicLyricHttp.searchSongs(keyword).take(3).map { cand ->
            QqMusicLyricHttp.fetchSongDetail(cand.id) ?: cand
        }
        val qqHit = TrackMatcher.pickBest(query, qqCandidates, threshold)
        if (qqHit?.candidate?.coverUrl != null) {
            return downloadImage(qqHit.candidate.coverUrl, "https://y.qq.com/")
        }
        return null
    }

    private fun searchNeteaseSongs(keyword: String): List<TrackCandidate> {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL("https://music.163.com/api/search/get?s=${URLEncoder.encode(keyword, "UTF-8")}&type=1&limit=5")
            conn = (url.openConnection() as HttpURLConnection).apply {
                connectTimeout = TIMEOUT_MS
                readTimeout = TIMEOUT_MS
                setRequestProperty("User-Agent", "Mozilla/5.0")
                setRequestProperty("Referer", "https://music.163.com/")
            }
            if (conn.responseCode !in 200..299) return emptyList()
            val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val songs = JSONObject(body).optJSONObject("result")?.optJSONArray("songs") ?: return emptyList()
            (0 until songs.length()).mapNotNull { i ->
                val s = songs.optJSONObject(i) ?: return@mapNotNull null
                val id = s.optString("id").trim()
                if (id.isEmpty()) return@mapNotNull null
                val artists = s.optJSONArray("artists")?.let { arr ->
                    (0 until arr.length()).mapNotNull { arr.optJSONObject(it)?.optString("name") }.joinToString("/")
                }.orEmpty()
                val dur = s.optDouble("duration", 0.0).takeIf { it > 0.0 }?.div(1000.0)
                TrackCandidate(id, s.optString("name"), artists, dur)
            }
        } catch (_: Exception) {
            emptyList()
        } finally {
            conn?.disconnect()
        }
    }

    private fun fetchNeteaseCoverUrl(id: String): String? {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL("https://music.163.com/api/song/detail/?id=${URLEncoder.encode(id, "UTF-8")}&ids=%5B${URLEncoder.encode(id, "UTF-8")}%5D")
            conn = (url.openConnection() as HttpURLConnection).apply {
                connectTimeout = TIMEOUT_MS
                readTimeout = TIMEOUT_MS
                setRequestProperty("User-Agent", "Mozilla/5.0")
                setRequestProperty("Referer", "https://music.163.com/")
            }
            if (conn.responseCode !in 200..299) return null
            val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val pic = JSONObject(body).optJSONArray("songs")?.optJSONObject(0)
                ?.optJSONObject("album")?.optString("picUrl")?.takeIf { it.isNotBlank() }
                ?: return null
            "${pic.replace(Regex("^http://", RegexOption.IGNORE_CASE), "https://")}?param=500y500"
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun downloadImage(urlStr: String?, referer: String?): ByteArray? {
        if (urlStr.isNullOrBlank()) return null
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                connectTimeout = TIMEOUT_MS
                readTimeout = TIMEOUT_MS
                setRequestProperty("User-Agent", "Mozilla/5.0")
                if (referer != null) setRequestProperty("Referer", referer)
            }
            if (conn.responseCode !in 200..299) return null
            val bytes = conn.inputStream.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(8192)
                var total = 0
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > MAX_COVER_BYTES) return null
                    out.write(buf, 0, n)
                }
                out.toByteArray()
            }
            if (isSupportedImage(bytes)) bytes else null
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun isSupportedImage(bytes: ByteArray): Boolean = bytes.size >= 4 && (
        (bytes[0] == 0xff.toByte() && bytes[1] == 0xd8.toByte() && bytes[2] == 0xff.toByte()) ||
            (bytes[0] == 0x89.toByte() && bytes[1] == 0x50.toByte() && bytes[2] == 0x4e.toByte() && bytes[3] == 0x47.toByte())
        )
}

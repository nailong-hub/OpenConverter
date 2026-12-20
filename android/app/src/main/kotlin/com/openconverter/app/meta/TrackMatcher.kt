package com.openconverter.app.meta

import kotlin.math.abs

data class TrackQuery(
    val title: String,
    val artist: String = "",
    val durationSec: Double? = null,
)

data class TrackCandidate(
    val id: String,
    val title: String,
    val artist: String = "",
    val durationSec: Double? = null,
    val coverUrl: String? = null,
)

data class MatchResult(
    val candidate: TrackCandidate,
    val score: Double,
)

/**
 * Pure fuzzy track matcher mirroring `src/main/lyric-matcher.js`.
 * Conservative threshold (0.72 default) avoids attaching wrong lyrics/covers.
 */
object TrackMatcher {
    const val DEFAULT_THRESHOLD = 0.72

    private val NOISE_BRACKET = Regex("""[\(\[（【《](?:hq|sq|hires|hi-res|lossless|flac|mp3|320k|128k|无损|高品质|试听|官方版|原版|正式版|歌词版)[\)\]）】》]""", RegexOption.IGNORE_CASE)
    private val PUNCT = Regex("""[·•.,!?，。！？；;：:\-—–_/\\()\[\]{}（）【】《》"“”]+""")
    private val WS = Regex("""\s+""")
    private val VARIANT_TOKENS = listOf(
        "live", "现场", "remix", "dj", "翻唱", "伴奏", "instrumental",
        "karaoke", "治愈版", "变速", "慢摇", "钢琴版", "纯音乐", "cover", "demo",
    )

    fun normalize(value: String?): String = value.orEmpty()
        .lowercase()
        .replace(NOISE_BRACKET, " ")
        .replace(Regex("[\u2018\u2019'`]"), "'")
        .replace(PUNCT, " ")
        .replace(WS, " ")
        .trim()

    fun parseFilename(filename: String): TrackQuery {
        val stem = filename.substringAfterLast('/').substringAfterLast('\\')
            .replace(Regex("""\.(kgg\.flac|[^.]+)$""", RegexOption.IGNORE_CASE), "")
            .replace(NOISE_BRACKET, " ")
            .replace(WS, " ")
            .trim()
        if (stem.isEmpty()) return TrackQuery("")
        val sep = Regex("""^(.+?)\s[-–—]\s(.+)$""").find(stem)
        return if (sep != null) {
            TrackQuery(title = sep.groupValues[2].trim(), artist = sep.groupValues[1].trim())
        } else {
            TrackQuery(title = stem)
        }
    }

    fun diceSimilarity(aRaw: String?, bRaw: String?): Double {
        val a = normalize(aRaw).replace(" ", "")
        val b = normalize(bRaw).replace(" ", "")
        if (a.isEmpty() || b.isEmpty()) return 0.0
        if (a == b) return 1.0
        if (a.length == 1 || b.length == 1) return if (a.contains(b) || b.contains(a)) 0.5 else 0.0
        val bigrams = HashMap<String, Int>()
        for (i in 0 until a.length - 1) {
            val bg = a.substring(i, i + 2)
            bigrams[bg] = (bigrams[bg] ?: 0) + 1
        }
        var overlap = 0
        for (i in 0 until b.length - 1) {
            val bg = b.substring(i, i + 2)
            val c = bigrams[bg] ?: 0
            if (c > 0) {
                overlap++
                bigrams[bg] = c - 1
            }
        }
        return (2.0 * overlap) / (a.length - 1 + (b.length - 1))
    }

    fun score(query: TrackQuery, candidate: TrackCandidate): Double {
        var titleSim = diceSimilarity(query.title, candidate.title)
        var artistSim: Double? = if (query.artist.isNotBlank() && candidate.artist.isNotBlank()) {
            diceSimilarity(query.artist, candidate.artist)
        } else null

        if (query.artist.isNotBlank()) {
            val swapTitle = diceSimilarity(query.artist, candidate.title)
            val swapArtist = if (candidate.artist.isNotBlank()) diceSimilarity(query.title, candidate.artist) else 0.0
            if (swapTitle * 0.6 + swapArtist * 0.4 > titleSim * 0.6 + (artistSim ?: 0.0) * 0.4) {
                titleSim = swapTitle
                artistSim = swapArtist
            }
        } else if (candidate.artist.isNotBlank()) {
            val qNorm = normalize(query.title)
            val cTitleNorm = normalize(candidate.title)
            val cArtistNorm = normalize(candidate.artist)
            if (qNorm.isNotEmpty() && cTitleNorm.isNotEmpty() && cArtistNorm.isNotEmpty() &&
                qNorm.contains(cTitleNorm) && qNorm.contains(cArtistNorm)
            ) {
                titleSim = maxOf(titleSim, 0.95)
                artistSim = 0.95
            } else {
                titleSim = maxOf(titleSim, diceSimilarity(query.title, "${candidate.title} ${candidate.artist}"))
            }
        }

        val durSim = durationScore(query.durationSec, candidate.durationSec)
        // Hard duration gate: if both durations are known and differ by >20s, never attach mismatched lyrics/covers.
        if (durSim == 0.0) return 0.0
        var weighted = titleSim * 0.55
        var totalW = 0.55
        if (artistSim != null) { weighted += artistSim * 0.25; totalW += 0.25 }
        if (durSim != null) { weighted += durSim * 0.20; totalW += 0.20 }
        var score = if (totalW > 0) weighted / totalW else 0.0
        val qLow = normalize(query.title)
        val cLow = normalize(candidate.title)
        if (VARIANT_TOKENS.any { cLow.contains(it) && !qLow.contains(it) }) {
            score -= 0.25
        }
        return score.coerceIn(0.0, 1.0)
    }

    fun pickBest(
        query: TrackQuery,
        candidates: List<TrackCandidate>,
        threshold: Double = DEFAULT_THRESHOLD,
    ): MatchResult? {
        var best: TrackCandidate? = null
        var bestScore = -1.0
        for (c in candidates) {
            val s = score(query, c)
            if (s > bestScore) {
                bestScore = s
                best = c
            }
        }
        return if (best != null && bestScore >= threshold) MatchResult(best, bestScore) else null
    }

    private fun durationScore(q: Double?, c: Double?): Double? {
        if (q == null || q <= 0.0 || c == null || c <= 0.0) return null
        val diff = abs(q - c)
        return when {
            diff <= 2.0 -> 1.0
            diff <= 5.0 -> 0.9
            diff <= 10.0 -> 0.7
            diff <= 20.0 -> 0.35
            else -> 0.0
        }
    }
}

package com.openconverter.app.meta

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class TrackMatcherTest {
    @Test
    fun parses_filename_and_handles_swapped_artist_title() {
        val parsed = TrackMatcher.parseFilename("周杰伦 - 稻香 (HQ).kgg.flac")
        assertEquals("周杰伦", parsed.artist)
        assertEquals("稻香", parsed.title)

        val swapped = TrackMatcher.pickBest(
            TrackQuery(title = "周杰伦", artist = "稻香", durationSec = 223.0),
            listOf(
                TrackCandidate("1", "稻香 (治愈版)", "翻唱歌手", 220.0),
                TrackCandidate("2", "稻香", "周杰伦", 223.0),
            ),
        )
        assertNotNull(swapped)
        assertEquals("2", swapped?.candidate?.id)
    }

    @Test
    fun rejects_unrequested_variants_and_strict_duration_mismatch() {
        val query = TrackQuery(title = "稻香", artist = "周杰伦", durationSec = 223.0)
        val badHits = listOf(
            TrackCandidate("1", "稻香 (治愈版)", "翻唱歌手", 220.0),
            TrackCandidate("2", "稻香 Live", "周杰伦", 230.0),
        )
        assertNull(TrackMatcher.pickBest(query, badHits, 0.72))
        assertNull(
            TrackMatcher.pickBest(
                query,
                listOf(TrackCandidate("3", "稻香", "周杰伦", 120.0)),
                0.85,
            ),
        )
        // Hard duration gate rejects bare title-only short clips (e.g. "song.qmc0" 2s vs 259s).
        assertEquals(
            0.0,
            TrackMatcher.score(
                TrackQuery(title = "song", artist = "", durationSec = 2.0),
                TrackCandidate("10000001", "Song", "Demo Artist", 259.693),
            ),
            0.0001,
        )
    }
}

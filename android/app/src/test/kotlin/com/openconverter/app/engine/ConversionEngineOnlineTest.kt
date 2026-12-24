package com.openconverter.app.engine

import com.openconverter.app.decoders.DecoderRegistry
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ConversionEngineOnlineTest {
    @Test fun online_m4s_to_m4a_uses_stream_copy_skips_music_lyrics_and_maps_two_stage_progress() = runTest {
        val fs = FakeFileSystemPort()
        val ffmpeg = FakeFfmpegRunner(fs = fs, outputBytes = byteArrayOf(1, 2, 3))
        val sink = RecordingProgressSink()
        var lyricCalled = false
        val fakeDownloader = OnlineAudioDownloaderPort { _, allocate, onProgress ->
            val path = allocate("m4s")
            fs.cache[path] = byteArrayOf(0, 0, 0, 0x24)
            onProgress(50)
            onProgress(100)
            OnlineDownloadedAudio(
                cachePath = path,
                formatExt = "m4s",
                tags = mapOf("title" to "Test v1.0", "artist" to "UP"),
                coverBytes = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte()),
            )
        }
        val engine = ConversionEngine(
            registry = DecoderRegistry(emptyList()),
            ffmpeg = ffmpeg,
            fs = fs,
            sink = sink,
            multiSourceLyrics = { _, _, _, _ -> lyricCalled = true; "[00:01.00]bad" },
            onlineDownloader = fakeDownloader,
        )
        val results = engine.convertAll(
            ConversionRequest(
                inputUris = listOf("https://www.bilibili.com/video/BV1fx411N7bU"),
                inputDisplayNames = listOf("Test v1.0"),
                targetFormat = "m4a",
                outputFolderUri = "content://out",
                bitrate = "192k",
                plainInputExts = setOf(".mp3", ".flac", ".m4a", ".m4s"),
            ),
        )
        assertNull(results[0].error)
        assertEquals("Test v1.0.m4a", fs.writes[0].second)
        assertTrue(ffmpeg.calls[0].copyAudio)
        assertEquals("Test v1.0", ffmpeg.calls[0].metadata["title"])
        assertEquals("UP", ffmpeg.calls[0].metadata["artist"])
        assertEquals(false, lyricCalled)
        assertTrue(sink.events.contains("prog 0 25"))
        assertTrue(sink.events.contains("prog 0 50"))
        assertTrue(sink.events.contains("prog 0 75"))
    }
}

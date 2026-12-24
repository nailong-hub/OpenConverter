package com.openconverter.app.online

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OnlineUrlValidatorTest {
    private fun assertError(expected: OnlineErrorCode, url: String) {
        val thrown = try {
            OnlineUrlValidator.parseAndValidateBilibiliUrl(url)
            null
        } catch (e: OnlineAudioException) {
            e
        }
        assertEquals("url=$url", expected, thrown?.code)
    }

    @Test fun canonicalizes_valid_bilibili_urls() {
        assertEquals(
            CanonicalBilibiliUrl("BV1fx411N7bU", 1, "https://www.bilibili.com/video/BV1fx411N7bU"),
            OnlineUrlValidator.parseAndValidateBilibiliUrl("https://www.bilibili.com/video/bv1fx411N7bU/?spm_id_from=333.999#reply"),
        )
        assertEquals(
            CanonicalBilibiliUrl("BV1fx411N7bU", 3, "https://www.bilibili.com/video/BV1fx411N7bU?p=3"),
            OnlineUrlValidator.parseAndValidateBilibiliUrl("https://m.bilibili.com/video/BV1fx411N7bU?p=3"),
        )
    }

    @Test fun rejects_disallowed_schemes_hosts_playlists_live_and_youtube() {
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "http://www.bilibili.com/video/BV1fx411N7bU")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "file:///etc/passwd")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://127.0.0.1/video/BV1fx411N7bU")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://www.bilibili.com:8443/video/BV1fx411N7bU")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://user:pass@www.bilibili.com/video/BV1fx411N7bU")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://b23.tv/abcdef")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://www.bilibili.com/video/BV1fx411N7bU?p=0")
        assertError(OnlineErrorCode.UNSUPPORTED_URL, "https://www.bilibili.com/video/BV1fx411N7bU?p=1&p=2")
        assertError(OnlineErrorCode.LIVE_NOT_SUPPORTED, "https://live.bilibili.com/12345")
        assertError(OnlineErrorCode.PLAYLIST_NOT_SUPPORTED, "https://www.bilibili.com/list/watchlater")
        assertError(OnlineErrorCode.PLAYLIST_NOT_SUPPORTED, "https://www.bilibili.com/video/BV1fx411N7bU?list=abc")
        assertError(OnlineErrorCode.PRIVATE_OR_PAID, "https://www.bilibili.com/bangumi/play/ep123")
        assertError(OnlineErrorCode.PLATFORM_UNSUPPORTED, "https://www.youtube.com/watch?v=jNQXAC9IVRw")
        assertError(OnlineErrorCode.PLATFORM_UNSUPPORTED, "https://youtu.be/jNQXAC9IVRw")
    }

    @Test fun validates_cdn_and_cover_allowlists() {
        assertEquals(
            "upos-sz-mirrorcos.bilivideo.com",
            OnlineUrlValidator.validateCdnAudioUrl("https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/a.m4s").host,
        )
        assertEquals(
            8082,
            OnlineUrlValidator.validateCdnAudioUrl("https://xy36x152x200x59xy.mcdn.bilivideo.cn:8082/v1/resource/a.m4s").port,
        )
        assertTrue(runCatching { OnlineUrlValidator.validateCdnAudioUrl("https://evil.example.com/a.m4s") }.isFailure)
        assertTrue(runCatching { OnlineUrlValidator.validateCdnAudioUrl("https://bilivideo.com/a.m4s") }.isFailure)
        assertTrue(runCatching { OnlineUrlValidator.validateCdnAudioUrl("http://upos-sz-mirrorcos.bilivideo.com/a.m4s") }.isFailure)

        assertEquals(
            "https://i1.hdslb.com/bfs/archive/abc.jpg",
            OnlineUrlValidator.normalizeCoverUrl("http://i1.hdslb.com/bfs/archive/abc.jpg"),
        )
        assertNull(OnlineUrlValidator.normalizeCoverUrl("https://evil.example.com/pic.jpg"))
        assertFalse(OnlineUrlValidator.isAllowedCoverUrl("https://127.0.0.1/pic.jpg"))
    }

    @Test fun sanitizes_stem_and_detects_media_magic() {
        assertEquals(
            "周杰伦 _ MV - P2 晴天",
            OnlineUrlValidator.sanitizeStem("周杰伦 / MV", "晴天", totalPages = 2, page = 2, fallbackBvid = "BV1fx411N7bU"),
        )
        assertEquals("m4s", OnlineUrlValidator.detectAudioFormatExt(byteArrayOf(0, 0, 0, 0x24, 'f'.code.toByte(), 't'.code.toByte(), 'y'.code.toByte(), 'p'.code.toByte()), "audio/mp4"))
        assertEquals("flac", OnlineUrlValidator.detectAudioFormatExt("fLaC\u0000\u0000\u0000\u0022".toByteArray(), "audio/flac"))
        assertNull(OnlineUrlValidator.detectAudioFormatExt("<html>412</html>".toByteArray(), "text/html"))
        assertNull(OnlineUrlValidator.detectAudioFormatExt("{\"code\":-412}".toByteArray(), "application/json"))
    }
}

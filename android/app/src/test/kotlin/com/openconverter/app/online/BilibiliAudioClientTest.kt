package com.openconverter.app.online

import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.URL

class BilibiliAudioClientTest {
    private val validM4sBytes = byteArrayOf(0, 0, 0, 0x24) + "ftypiso5".toByteArray() + ByteArray(64)
    private val fakeJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte()) + ByteArray(32)

    private class ScriptedHttp(
        private val onText: (String, Map<String, String>) -> HttpTextResponse,
        private val onDownload: (String, Map<String, String>, File) -> HttpDownloadResult = { _, _, _ ->
            HttpDownloadResult(404, 0L, null)
        },
        private val onBytes: (String) -> ByteArray? = { null },
    ) : OnlineHttpPort {
        val textHeaders = mutableListOf<Pair<String, Map<String, String>>>()
        val downloadUrls = mutableListOf<String>()

        override fun getText(
            url: String,
            headers: Map<String, String>,
            timeoutMs: Int,
            maxBytes: Int,
            validateUrl: (String) -> URL,
        ): HttpTextResponse {
            validateUrl(url)
            textHeaders += url to headers
            return onText(url, headers)
        }

        override fun getBytes(
            url: String,
            headers: Map<String, String>,
            timeoutMs: Int,
            maxBytes: Int,
            validateUrl: (String) -> URL,
        ): ByteArray? {
            validateUrl(url)
            return onBytes(url)
        }

        override fun downloadToFile(
            url: String,
            headers: Map<String, String>,
            dest: File,
            timeoutMs: Int,
            maxBytes: Long,
            validateUrl: (String) -> URL,
            isCancelled: () -> Boolean,
            onProgress: (Long, Long) -> Unit,
        ): HttpDownloadResult {
            validateUrl(url)
            downloadUrls += url
            val result = onDownload(url, headers, dest)
            if (result.code in 200..299) onProgress(result.bytesWritten, result.bytesWritten)
            return result
        }
    }

    @Test fun resolves_multipart_video_and_validates_page_duration_not_total_duration() = runTest {
        val viewJson = """
            {
              "code": 0,
              "data": {
                "title": "合集示例",
                "duration": 50722,
                "pic": "http://i1.hdslb.com/bfs/archive/cover.jpg",
                "owner": { "name": "UP主A" },
                "rights": { "pay": 0, "ugc_pay": 0 },
                "pages": [
                  { "page": 1, "cid": 111, "part": "第一首", "duration": 238 },
                  { "page": 2, "cid": 222, "part": "第二首", "duration": 180 }
                ]
              }
            }
        """.trimIndent()
        val http = ScriptedHttp(onText = { _, _ -> HttpTextResponse(200, viewJson) })
        val client = BilibiliAudioClient(http, userAgent = "OpenConverter-Android/1.4.8")

        val video = client.resolve("https://www.bilibili.com/video/BV1fx411N7bU?p=2")
        assertEquals("BV1fx411N7bU", video.bvid)
        assertEquals(2, video.selectedPage)
        assertEquals(222L, video.currentPage().cid)
        assertEquals("https://i1.hdslb.com/bfs/archive/cover.jpg", video.coverUrl)
        assertEquals("合集示例 - P2 第二首", video.suggestedStem())
        val ua = http.textHeaders.first().second["User-Agent"].orEmpty()
        assertFalse("must not spoof desktop browser UA", ua.contains("Mozilla"))
    }

    @Test fun maps_412_and_paid_videos_to_structured_errors() = runTest {
        val rateClient = BilibiliAudioClient(ScriptedHttp(onText = { _, _ -> HttpTextResponse(412, "blocked") }))
        val rateErr = runCatching { rateClient.resolve("https://www.bilibili.com/video/BV1fx411N7bU") }.exceptionOrNull() as OnlineAudioException
        assertEquals(OnlineErrorCode.RATE_LIMITED, rateErr.code)

        val paidJson = """
            {"code":0,"data":{"title":"付费","rights":{"pay":1},"pages":[{"page":1,"cid":1,"part":"","duration":10}]}}
        """.trimIndent()
        val paidClient = BilibiliAudioClient(ScriptedHttp(onText = { _, _ -> HttpTextResponse(200, paidJson) }))
        val paidErr = runCatching { paidClient.resolve("https://www.bilibili.com/video/BV1fx411N7bU") }.exceptionOrNull() as OnlineAudioException
        assertEquals(OnlineErrorCode.PRIVATE_OR_PAID, paidErr.code)
    }

    @Test fun prefers_standard_bilivideo_com_cdn_and_falls_back_on_transient_failure() = runTest {
        val tmpDir = createTempDir("oc-bili-test")
        try {
            val viewJson = """
                {
                  "code": 0,
                  "data": {
                    "title": "Test Song",
                    "pic": "https://i1.hdslb.com/bfs/archive/cover.jpg",
                    "owner": { "name": "Tester" },
                    "rights": { "pay": 0, "ugc_pay": 0 },
                    "pages": [{ "page": 1, "cid": 999, "part": "", "duration": 120 }]
                  }
                }
            """.trimIndent()
            val playJson = """
                {
                  "code": 0,
                  "data": {
                    "dash": {
                      "audio": [
                        {
                          "bandwidth": 130000,
                          "mimeType": "audio/mp4",
                          "baseUrl": "https://xy1.mcdn.bilivideo.cn:8082/a.m4s",
                          "backupUrl": ["https://upos-sz-mirrorcos.bilivideo.com/a.m4s"]
                        }
                      ]
                    }
                  }
                }
            """.trimIndent()
            val http = ScriptedHttp(
                onText = { url, _ ->
                    if (url.contains("view")) HttpTextResponse(200, viewJson)
                    else HttpTextResponse(200, playJson)
                },
                onDownload = { url, _, dest ->
                    if (url.contains("mirrorcos.bilivideo.com")) {
                        HttpDownloadResult(503, 0L, null)
                    } else {
                        dest.writeBytes(validM4sBytes)
                        HttpDownloadResult(200, validM4sBytes.size.toLong(), "application/octet-stream")
                    }
                },
                onBytes = { fakeJpeg },
            )
            val client = BilibiliAudioClient(http)
            val progress = mutableListOf<Int>()
            val result = client.downloadToCache(
                url = "https://www.bilibili.com/video/BV1fx411N7bU",
                allocateCachePath = { suffix -> File(tmpDir, "audio.$suffix").absolutePath },
                onProgress = { progress += it },
            )
            assertEquals("upos-sz-mirrorcos.bilivideo.com", URL(http.downloadUrls[0]).host)
            assertEquals("xy1.mcdn.bilivideo.cn", URL(http.downloadUrls[1]).host)
            assertEquals("m4s", result.formatExt)
            assertTrue(result.cachePath.endsWith(".m4s"))
            assertEquals("Test Song", result.tags["title"])
            assertEquals("Tester", result.tags["artist"])
            assertTrue(result.coverBytes?.contentEquals(fakeJpeg) == true)
            assertEquals(100, progress.last())
        } finally {
            tmpDir.deleteRecursively()
        }
    }

    @Test fun rejects_html_body_disguised_as_audio_stream() = runTest {
        val tmpDir = createTempDir("oc-bili-bad")
        try {
            val viewJson = """{"code":0,"data":{"title":"X","pages":[{"page":1,"cid":1,"part":"","duration":10}]}}"""
            val playJson = """{"code":0,"data":{"dash":{"audio":[{"bandwidth":1000,"baseUrl":"https://upos-sz-mirrorcos.bilivideo.com/a.m4s"}]}}}"""
            val http = ScriptedHttp(
                onText = { url, _ -> if (url.contains("view")) HttpTextResponse(200, viewJson) else HttpTextResponse(200, playJson) },
                onDownload = { _, _, dest ->
                    val html = "<html>blocked</html>".toByteArray()
                    dest.writeBytes(html)
                    HttpDownloadResult(200, html.size.toLong(), "text/html")
                },
            )
            val client = BilibiliAudioClient(http)
            val err = runCatching {
                client.downloadToCache(
                    "https://www.bilibili.com/video/BV1fx411N7bU",
                    allocateCachePath = { File(tmpDir, "a.$it").absolutePath },
                    onProgress = {},
                )
            }.exceptionOrNull() as OnlineAudioException
            assertEquals(OnlineErrorCode.INVALID_MEDIA, err.code)
        } finally {
            tmpDir.deleteRecursively()
        }
    }
}

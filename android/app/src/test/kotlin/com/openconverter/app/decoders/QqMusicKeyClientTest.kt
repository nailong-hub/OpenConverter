package com.openconverter.app.decoders

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class QqMusicKeyClientTest {
    private class FakeCredentialStore(
        private var creds: QqCredentials? = null,
    ) : QqCredentialPort {
        private val cache = linkedMapOf<String, String>()
        override fun loadCredentials(): QqCredentials? = creds
        override fun saveCredentials(cookie: String, guid: String, uin: String): QqCredentials {
            val resolved = QqCredentials(
                cookie = cookie.trim(),
                guid = guid.ifBlank { QqCookieParser.extractGuid(cookie) },
                uin = uin.ifBlank { QqCookieParser.extractUin(cookie) },
            )
            creds = resolved
            return resolved
        }
        override fun clearCredentials() {
            creds = null
            cache.clear()
        }
        override fun getCachedEkey(fileMid: String): String? = cache[fileMid]
        override fun cacheEkey(fileMid: String, ekey: String) {
            cache[fileMid] = ekey
        }
        override fun cachedEkeyCount(): Int = cache.size
    }

    @Test
    fun cookie_parser_extracts_uin_guid_and_masks_secret() {
        val raw = "qqmusic_uin=o0012345678; qqmusic_guid=998877; qqmusic_key=SUPER_SECRET_TOKEN"
        assertEquals("12345678", QqCookieParser.extractUin(raw))
        assertEquals("998877", QqCookieParser.extractGuid(raw))
        val masked = QqCookieParser.maskCookie(raw)
        assertFalse(masked.contains("SUPER_SECRET_TOKEN"))
        assertTrue(masked.contains("5678"))
    }

    @Test
    fun preserves_variant_filenames_and_caches_resolved_ekey() {
        val store = FakeCredentialStore(
            QqCredentials(cookie = "qqmusic_uin=123456; qqmusic_guid=777", guid = "777", uin = "123456"),
        )
        var calls = 0
        val seenFilenames = mutableListOf<String>()
        val client = QqMusicKeyClient(store) { _, body, _ ->
            calls++
            val req = JSONObject(body)
            seenFilenames += req.getJSONObject("req_1").getJSONObject("param").getJSONArray("filename").getString(0)
            200 to """{"req_1":{"data":{"midurlinfo":[{"ekey":"FAKE_EKEY"}]}}}"""
        }

        val variants = listOf(
            MusicexMeta("0039MnYb0qxYhV", "F0000039MnYb0qxYhV_L", "F0000039MnYb0qxYhV_L.mflac"),
            MusicexMeta("0039MnYb0qxYhV", "F0000039MnYb0qxYhV", "F0000039MnYb0qxYhV.mflac2"),
            MusicexMeta("001AbCdEfGhIjK", "O600001AbCdEfGhIjK", "O600001AbCdEfGhIjK.mggl"),
        )
        variants.forEach { meta ->
            assertEquals("FAKE_EKEY", client.resolveEkey(meta))
            // Second lookup hits local cache without HTTP call
            assertEquals("FAKE_EKEY", client.resolveEkey(meta))
        }
        assertEquals(3, calls)
        assertEquals(3, store.cachedEkeyCount())
        assertEquals(variants.map { it.rawFilename }, seenFilenames)
    }

    @Test
    fun qmc_with_musicex_resolver_decrypts_synthetic_payload() {
        val plain = ByteArray(512) { 0x55 }.apply {
            "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
            this[4] = 0x80.toByte()
            this[7] = 34
        }
        val rawEkey = ByteArray(64) { 0x33 }
        val ekeyB64 = Base64.getEncoder().encodeToString(rawEkey)
        val encrypted = QmcDecoder.decryptV2(plain, rawEkey)

        val songMid = "0039MnYb0qxYhV"
        val filename = "F0000039MnYb0qxYhV_L.mflac"
        val tail = ByteArray(184)
        songMid.toByteArray(Charsets.UTF_16LE).copyInto(tail, 28)
        filename.toByteArray(Charsets.UTF_16LE).copyInto(tail, 88)
        val footer = ByteArray(16)
        ByteBuffer.wrap(footer, 0, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(184)
        "musicex\u0000".toByteArray(Charsets.ISO_8859_1).copyInto(footer, 8)

        val fileBytes = encrypted + tail + footer
        var captured: MusicexMeta? = null
        val decoder = QmcDecoder.withMusicexResolver { meta ->
            captured = meta
            ekeyB64
        }
        val out = decoder.decrypt(fileBytes)
        assertEquals("flac", out.format)
        assertArrayEquals(plain, out.audio)
        assertEquals(songMid, captured?.songMid)
        assertEquals(filename, captured?.rawFilename)
        assertEquals("F0000039MnYb0qxYhV_L", captured?.fileMid)
    }

    @Test
    fun rejects_missing_cookie_and_empty_ekey() {
        val emptyStore = FakeCredentialStore()
        val client = QqMusicKeyClient(emptyStore) { _, _, _ -> 200 to "{}" }
        assertThrows(IllegalArgumentException::class.java) {
            client.resolveEkey(MusicexMeta("s", "f", "f.mflac"))
        }

        emptyStore.saveCredentials("qqmusic_uin=12345; qqmusic_guid=9", "", "")
        val rejectClient = QqMusicKeyClient(emptyStore) { _, _, _ ->
            200 to """{"req_1":{"data":{"midurlinfo":[{"ekey":""}]}}}"""
        }
        assertThrows(IllegalArgumentException::class.java) {
            rejectClient.resolveEkey(MusicexMeta("s", "f", "f.mflac"))
        }
    }

    @Test
    fun pending_cookie_ingest_saves_redacts_status_and_deletes_file() {
        val dir = java.io.File.createTempFile("oc-pending-test-", "").apply {
            delete()
            mkdirs()
        }
        try {
            val store = FakeCredentialStore()
            assertFalse(QqCookiePendingIngest.ingestIfPresent(dir, store))

            val pending = java.io.File(dir, QqCookiePendingIngest.PENDING_FILE_NAME)
            val secretToken = "SYNTH_SECRET_TOKEN_XYZ"
            pending.writeText("""{"cookie":"qqmusic_uin=123456; qqmusic_key=$secretToken","guid":"g9","uin":"123456"}""")
            assertTrue(QqCookiePendingIngest.ingestIfPresent(dir, store))
            assertFalse("pending file must be deleted", pending.exists())
            assertEquals("123456", store.loadCredentials()?.uin)
            assertEquals("g9", store.loadCredentials()?.guid)

            val statusText = java.io.File(dir, QqCookiePendingIngest.STATUS_FILE_NAME).readText()
            assertFalse("status must never leak cookie token", statusText.contains(secretToken))
            assertFalse("status must never leak uin", statusText.contains("123456"))
            val statusJson = JSONObject(statusText)
            assertTrue(statusJson.getBoolean("ok"))
            assertTrue(statusJson.getBoolean("hasUin"))
            assertTrue(statusJson.getBoolean("hasGuid"))

            pending.writeText("{not-json")
            assertFalse(QqCookiePendingIngest.ingestIfPresent(dir, store))
            assertFalse("invalid pending file must still be deleted", pending.exists())
            assertFalse(JSONObject(java.io.File(dir, QqCookiePendingIngest.STATUS_FILE_NAME).readText()).getBoolean("ok"))
        } finally {
            dir.deleteRecursively()
        }
    }
}

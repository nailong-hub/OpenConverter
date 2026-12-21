package com.openconverter.app.decoders

import com.openconverter.app.decoders.kgg.KggKeyProvider
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import uniffi.openconverter_uniffi.CoreException
import uniffi.openconverter_uniffi.KggFileOutput
import uniffi.openconverter_uniffi.KggHeaderInfo
import uniffi.openconverter_uniffi.NcmFileOutput
import uniffi.openconverter_uniffi.NcmOutput
import uniffi.openconverter_uniffi.QmcFileOutput
import uniffi.openconverter_uniffi.QmcInspectResult
import uniffi.openconverter_uniffi.SimpleAudioOutput
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File

class RustCoreAdapterTest {

    private class FakeBackend(
        var available: Boolean = true,
        var inspectResult: QmcInspectResult = QmcInspectResult.None,
        var kggHeader: KggHeaderInfo = KggHeaderInfo(1024u, 5u, "key-id-01"),
        var failNcm: Throwable? = null,
        var failQmc: Throwable? = null,
        var failKggHeader: Throwable? = null,
        var failKggDecrypt: Throwable? = null,
    ) : RustCoreBackend {
        var lastQmcEkey: String? = null
        var lastKggEkey: String? = null
        var ncmCalls = 0
        var qmcCalls = 0
        var kggCalls = 0

        override fun isAvailable(): Boolean = available
        override fun version(): String = "0.4.0"

        override fun ncmDecryptBuffer(input: ByteArray): NcmOutput {
            ncmCalls++
            failNcm?.let { throw it }
            return NcmOutput(
                audio = "fLaC-rust".toByteArray(),
                format = "flac",
                tags = mapOf("title" to "Test Song"),
                cover = byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47),
                musicId = "42",
            )
        }

        override fun ncmDecryptFile(inputPath: String, outputDir: String, extractCover: Boolean): NcmFileOutput {
            ncmCalls++
            failNcm?.let { throw it }
            val dir = File(outputDir).apply { mkdirs() }
            val out = File(dir, "out.flac").apply { writeBytes("fLaC-rust-stream".toByteArray()) }
            val cover = if (extractCover) File(dir, "cover.png").apply { writeBytes(byteArrayOf(1, 2, 3)) } else null
            return NcmFileOutput(
                outputPath = out.absolutePath,
                format = "flac",
                tags = mapOf("title" to "Stream Song", "artist" to "Tester"),
                coverPath = cover?.absolutePath,
                musicId = "99",
            )
        }

        override fun qmcInspectFile(inputPath: String): QmcInspectResult = inspectResult

        override fun qmcDecryptBuffer(input: ByteArray, ekey: String?): SimpleAudioOutput {
            qmcCalls++
            lastQmcEkey = ekey
            failQmc?.let { throw it }
            return SimpleAudioOutput("fLaC-qmc".toByteArray(), "flac", false)
        }

        override fun qmcDecryptFile(inputPath: String, outputDir: String, ekey: String?): QmcFileOutput {
            qmcCalls++
            lastQmcEkey = ekey
            failQmc?.let { throw it }
            val out = File(outputDir).apply { mkdirs() }.resolve("out.flac").apply { writeBytes("fLaC-qmc-file".toByteArray()) }
            return QmcFileOutput(out.absolutePath, "flac")
        }

        override fun kggParseHeader(prefix: ByteArray): KggHeaderInfo {
            failKggHeader?.let { throw it }
            return kggHeader
        }

        override fun kggDecryptBuffer(input: ByteArray, encodedEkey: String): SimpleAudioOutput {
            kggCalls++
            lastKggEkey = encodedEkey
            failKggDecrypt?.let { throw it }
            return SimpleAudioOutput("fLaC-kgg".toByteArray(), "flac", true)
        }

        override fun kggDecryptFile(inputPath: String, outputDir: String, encodedEkey: String): KggFileOutput {
            kggCalls++
            lastKggEkey = encodedEkey
            failKggDecrypt?.let { throw it }
            val out = File(outputDir).apply { mkdirs() }.resolve("out.flac").apply { writeBytes("fLaC-kgg-file".toByteArray()) }
            return KggFileOutput(out.absolutePath, "flac", true)
        }
    }

    @Test fun registryWithRustCore_routes_only_three_platforms_to_rust_adapters() {
        val backend = FakeBackend()
        val r = DefaultDecoders.registryWithRustCore(KggKeyProvider { null }, backend = backend)

        assertEquals(RustNcmDecoder::class.java, r.find(".ncm")!!.javaClass)
        assertEquals(RustKggV5Decoder::class.java, r.find(".kgg")!!.javaClass)
        assertEquals(RustKggV5Decoder::class.java, r.find(".kgg.flac")!!.javaClass)
        for (ext in listOf(".mflac", ".mflac0", ".mflac2", ".mflac4", ".mgg", ".mgg1", ".mgg2", ".mgg4", ".mggl")) {
            assertEquals("expected RustQmcDecoder for $ext", RustQmcDecoder::class.java, r.find(ext)!!.javaClass)
        }
        // Unmigrated formats remain on existing Kotlin decoders.
        assertEquals(QmcDecoder, r.find(".qmc0"))
        assertEquals(QmcDecoder, r.find(".qmcflac"))
        assertEquals(KgmDecoder, r.find(".kgm"))
        assertEquals(KwmDecoder, r.find(".kwm"))
        assertEquals(UcDecoder, r.find(".uc"))
    }

    @Test fun ncm_adapter_propagates_metadata_and_cover_on_stream() {
        val backend = FakeBackend()
        val decoder = RustNcmDecoder(backend = backend)
        val out = ByteArrayOutputStream()
        val res = decoder.decryptStreaming(ByteArrayInputStream(byteArrayOf(1, 2, 3)), out, 64)

        assertEquals("flac", res.format)
        assertEquals("Stream Song", res.tags["title"])
        assertEquals("Tester", res.tags["artist"])
        assertEquals("99", res.musicId)
        assertArrayEquals(byteArrayOf(1, 2, 3), res.cover)
        assertEquals("fLaC-rust-stream", out.toString(Charsets.UTF_8))
    }

    @Test fun ncm_adapter_falls_back_only_when_native_unavailable() {
        val unavailable = FakeBackend(available = false)
        val synth = SyntheticNcm.build()
        val fallbackOut = RustNcmDecoder(backend = unavailable).decrypt(synth)
        assertEquals("wav", fallbackOut.format)
        assertArrayEquals(SyntheticNcm.audio, fallbackOut.audio)
        assertEquals(0, unavailable.ncmCalls)

        val failing = FakeBackend(available = true, failNcm = IllegalArgumentException("bad ncm header"))
        val err = runCatching { RustNcmDecoder(backend = failing).decrypt(synth) }.exceptionOrNull()
        assertTrue(err is IllegalArgumentException)
        assertEquals("bad ncm header", err!!.message)
        assertEquals(1, failing.ncmCalls)
    }

    @Test fun qmc_adapter_resolves_musicex_via_kotlin_callback_without_leaking_key() {
        var capturedMeta: MusicexMeta? = null
        val backend = FakeBackend(
            inspectResult = QmcInspectResult.Musicex("000SongMid", "F0M000File", "F0M000File.mflac", 0uL, 240uL),
        )
        val decoder = RustQmcDecoder(
            backend = backend,
            musicexResolver = { meta ->
                capturedMeta = meta
                "TEST_EKEY_SENTINEL"
            },
        )
        val out = ByteArrayOutputStream()
        val fmt = decoder.decrypt(ByteArrayInputStream(byteArrayOf(0, 1, 2)), out, 64)

        assertEquals("flac", fmt)
        assertEquals(MusicexMeta("000SongMid", "F0M000File", "F0M000File.mflac"), capturedMeta)
        assertEquals("TEST_EKEY_SENTINEL", backend.lastQmcEkey)
        assertEquals("fLaC-qmc-file", out.toString(Charsets.UTF_8))
    }

    @Test fun qmc_adapter_skips_resolver_for_embedded_and_rejects_missing_resolver_for_musicex() {
        var resolverCalls = 0
        val embedded = FakeBackend(inspectResult = QmcInspectResult.Embedded(0uL, 100uL))
        RustQmcDecoder(embedded, musicexResolver = { resolverCalls++; "unused" })
            .decrypt(ByteArrayInputStream(byteArrayOf(1)), ByteArrayOutputStream(), 64)
        assertEquals(0, resolverCalls)
        assertNull(embedded.lastQmcEkey)

        val musicex = FakeBackend(
            inspectResult = QmcInspectResult.Musicex("song", "file", "file.mflac", 0uL, 100uL),
        )
        val err = runCatching {
            RustQmcDecoder(musicex, musicexResolver = null)
                .decrypt(ByteArrayInputStream(byteArrayOf(1)), ByteArrayOutputStream(), 64)
        }.exceptionOrNull()
        assertTrue(err is IllegalArgumentException)
        assertTrue(err!!.message!!.contains("musicex"))
    }

    @Test fun kgg_adapter_checks_version_and_looks_up_single_key() {
        val backend = FakeBackend(kggHeader = KggHeaderInfo(1024u, 5u, "hash-abc"))
        val provider = KggKeyProvider { id -> if (id == "hash-abc") "ENCODED_KEY_TEST" else null }
        val decoder = RustKggV5Decoder(keyProvider = provider, backend = backend)

        val out = ByteArrayOutputStream()
        val fmt = decoder.decrypt(ByteArrayInputStream(ByteArray(1024)), out, 64)
        assertEquals("flac", fmt)
        assertEquals("ENCODED_KEY_TEST", backend.lastKggEkey)
        assertEquals("fLaC-kgg-file", out.toString(Charsets.UTF_8))

        val missing = RustKggV5Decoder(keyProvider = object : KggKeyProvider {
            override fun find(encryptionKeyId: String): String? = null
            override fun count(): Int = 0
        }, backend = backend)
        val missErr = runCatching { missing.decrypt(ByteArray(1024)) }.exceptionOrNull()
        assertTrue(missErr!!.message!!.contains("No KGG keys imported"))
    }

    @Test fun unwrapCoreErrorMessage_returns_detail_message() {
        val expected = "检测到 KGG crypto version 7，当前版本暂不支持；请在 GitHub Issue #6 附上样本文件与报错以供分析支持"
        val err = CoreException.DecodeFailed(expected)
        assertEquals(expected, unwrapCoreErrorMessage(err))
        assertTrue(unwrapCoreErrorMessage(err).contains("Issue #6"))
    }

    @Test fun uniffi_native_ncm_synthetic_roundtrip_when_library_present() {
        assumeTrue(
            "native libopenconverter_uniffi not present on java.library.path",
            UniffiRustCoreBackend.isAvailable(),
        )
        assertEquals("0.4.0", UniffiRustCoreBackend.version())
        val synth = SyntheticNcm.build()
        val rustOut = RustNcmDecoder(backend = UniffiRustCoreBackend).decrypt(synth)
        val kotlinOut = NcmDecoder.decrypt(synth)
        assertEquals(kotlinOut.format, rustOut.format)
        assertArrayEquals(kotlinOut.audio, rustOut.audio)
    }
}

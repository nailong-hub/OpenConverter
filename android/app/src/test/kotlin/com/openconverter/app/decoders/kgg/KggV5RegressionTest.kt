package com.openconverter.app.decoders.kgg

import com.openconverter.app.engine.ErrorClassifier
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Mirrors desktop `tests/kgg-regression.test.js` (community report thread-2134661):
 * v5 audioHash parsing (incl. v7 Issue #6), TC-TEA V1/EncV2 -> QMC2 round-trip,
 * MapCipher/RC4 boundary parity, and 55-file batch isolation.
 */
class KggV5RegressionTest {
    private val magic = byteArrayOf(
        0x7c, 0xd5.toByte(), 0x32, 0xeb.toByte(), 0x86.toByte(), 0x02, 0x7f, 0x4b,
        0xa8.toByte(), 0xaf.toByte(), 0xa6.toByte(), 0x8e.toByte(), 0x0f, 0xff.toByte(),
        0x99.toByte(), 0x14,
    )
    private val simpleKey = byteArrayOf(0x69, 0x56, 0x46, 0x38, 0x2b, 0x20, 0x15, 0x0b)
    private val v2Prefix = "QQMusic EncV2,Key:".toByteArray(Charsets.US_ASCII)
    private val v2Key1 = byteArrayOf(
        0x33, 0x38, 0x36, 0x5a, 0x4a, 0x59, 0x21, 0x40,
        0x23, 0x2a, 0x24, 0x25, 0x5e, 0x26, 0x29, 0x28,
    )
    private val v2Key2 = byteArrayOf(
        0x2a, 0x2a, 0x23, 0x21, 0x28, 0x23, 0x24, 0x25,
        0x26, 0x5e, 0x61, 0x31, 0x63, 0x5a, 0x2c, 0x54,
    )

    private fun teaEncryptBlock(block: ByteArray, key: ByteArray): ByteArray {
        val mask = 0xffffffffL
        val delta = 0x9e3779b9L
        val kb = ByteBuffer.wrap(key).order(ByteOrder.BIG_ENDIAN)
        val keys = LongArray(4) { kb.int.toLong() and mask }
        val ib = ByteBuffer.wrap(block).order(ByteOrder.BIG_ENDIAN)
        var v0 = ib.int.toLong() and mask
        var v1 = ib.int.toLong() and mask
        var sum = 0L
        repeat(16) {
            sum = (sum + delta) and mask
            v0 = (v0 + (((v1 shl 4) + keys[0]) xor (v1 + sum) xor ((v1 ushr 5) + keys[1]))) and mask
            v1 = (v1 + (((v0 shl 4) + keys[2]) xor (v0 + sum) xor ((v0 ushr 5) + keys[3]))) and mask
        }
        return ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN).putInt(v0.toInt()).putInt(v1.toInt()).array()
    }

    private fun encryptTencentTea(plain: ByteArray, key: ByteArray): ByteArray {
        val padLen = (8 - ((plain.size + 10) % 8)) % 8
        val padded = ByteArray(1 + padLen + 2 + plain.size + 7)
        padded[0] = padLen.toByte()
        plain.copyInto(padded, 1 + padLen + 2)
        val out = ByteArray(padded.size)
        var prevPlain = ByteArray(8)
        var prevCipher = ByteArray(8)
        var off = 0
        while (off < padded.size) {
            val xored = ByteArray(8) { i -> (padded[off + i].toInt() xor prevCipher[i].toInt()).toByte() }
            val enc = teaEncryptBlock(xored, key)
            for (i in 0 until 8) enc[i] = (enc[i].toInt() xor prevPlain[i].toInt()).toByte()
            enc.copyInto(out, off)
            prevPlain = xored
            prevCipher = enc
            off += 8
        }
        return out
    }

    private fun wrapV1Ekey(v1Key: ByteArray): String {
        val prefix8 = v1Key.copyOfRange(0, 8)
        val teaKey = ByteArray(16)
        repeat(8) { i ->
            teaKey[i * 2] = simpleKey[i]
            teaKey[i * 2 + 1] = prefix8[i]
        }
        val suffix = encryptTencentTea(v1Key.copyOfRange(8, v1Key.size), teaKey)
        return Base64.getEncoder().encodeToString(prefix8 + suffix)
    }

    private fun wrapV2Ekey(v1Key: ByteArray): String {
        val inner = wrapV1Ekey(v1Key).toByteArray(Charsets.US_ASCII)
        val l2 = encryptTencentTea(inner, v2Key2)
        val l1 = encryptTencentTea(l2, v2Key1)
        return Base64.getEncoder().encodeToString(v2Prefix + l1)
    }

    private fun buildKgg(keyId: String, v1Key: ByteArray, plainAudio: ByteArray, version: Int = 5): ByteArray {
        val hdr = ByteArray(1024)
        magic.copyInto(hdr, 0)
        ByteBuffer.wrap(hdr, 0x10, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(1024)
        ByteBuffer.wrap(hdr, 0x14, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(version)
        val idBytes = keyId.toByteArray(Charsets.UTF_8)
        ByteBuffer.wrap(hdr, 0x44, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(idBytes.size)
        idBytes.copyInto(hdr, 0x48)
        val enc = plainAudio.copyOf()
        KggQmc2.cipher(v1Key).apply(enc, enc.size, 0L)
        return hdr + enc
    }

    @Test
    fun parses_v5_audio_hash_and_classifies_v7_issue6() {
        val hash = "0123456789abcdef0123456789abcdef"
        val hdr = ByteArray(1024)
        magic.copyInto(hdr, 0)
        ByteBuffer.wrap(hdr, 0x10, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(1024)
        ByteBuffer.wrap(hdr, 0x14, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(5)
        ByteBuffer.wrap(hdr, 0x44, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(hash.length)
        hash.toByteArray(Charsets.UTF_8).copyInto(hdr, 0x48)
        assertEquals(hash, KggHeaderParser.parse(hdr).encryptionKeyId)

        val v7 = hdr.copyOf()
        ByteBuffer.wrap(v7, 0x14, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(7)
        val ex = assertThrows(IllegalArgumentException::class.java) { KggHeaderParser.parse(v7) }
        assertTrue(ex.message.orEmpty().contains("Issue #6"))
        assertEquals("variant_unsupported", ErrorClassifier.classify(ex).code)
    }

    @Test
    fun tea_ekey_unwrap_and_qmc2_round_trip_v1_and_v2() {
        val plain = ByteArray(12_000) { ((it * 31) and 0xff).toByte() }.apply {
            "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
        }
        val shortKey = ByteArray(160) { ((it * 7 + 5) and 0xff).toByte() }
        val longKey = ByteArray(360) { ((it * 13 + 11) and 0xff).toByte() }

        listOf(
            shortKey to wrapV1Ekey(shortKey),
            shortKey to wrapV2Ekey(shortKey),
            longKey to wrapV1Ekey(longKey),
            longKey to wrapV2Ekey(longKey),
        ).forEach { (v1Key, wrapped) ->
            assertArrayEquals(v1Key, KggEkey.unwrap(wrapped))
            val keyId = "aabbccddeeff00112233445566778899"
            val provider = object : KggKeyProvider {
                override fun find(id: String): String? = if (id == keyId) wrapped else null
                override fun count(): Int = 1
            }
            val res = KggV5Decoder(provider).decrypt(buildKgg(keyId, v1Key, plain))
            assertEquals("flac", res.format)
            assertArrayEquals(plain, res.audio)
        }
    }

    @Test
    fun rc4_and_map_boundaries_match_across_chunk_sizes() {
        val key300 = ByteArray(300) { ((it * 17 + 1) and 0xff).toByte() }
        val bigPlain = ByteArray(0x8200) { ((it * 19 + 3) and 0xff).toByte() }
        val mapEnc = bigPlain.copyOf()
        KggQmc2.cipher(key300).apply(mapEnc, mapEnc.size, 0L)
        listOf(64, 1024, 65536).forEach { step ->
            val buf = mapEnc.copyOf()
            var off = 0
            while (off < buf.size) {
                val len = minOf(step, buf.size - off)
                val slice = buf.copyOfRange(off, off + len)
                KggQmc2.cipher(key300).apply(slice, len, off.toLong())
                slice.copyInto(buf, off)
                off += len
            }
            assertArrayEquals(bigPlain, buf)
        }

        val key301 = ByteArray(301) { ((it * 29 + 7) and 0xff).toByte() }
        listOf(128, 129, 5119, 5120, 5121, 10240, 10245).forEach { size ->
            val src = ByteArray(size) { ((it * 23 + 9) and 0xff).toByte() }
            val enc = src.copyOf()
            KggQmc2.cipher(key301).apply(enc, enc.size, 0L)
            val dec = enc.copyOf()
            var off = 0
            while (off < dec.size) {
                val len = minOf(1024, dec.size - off)
                val slice = dec.copyOfRange(off, off + len)
                KggQmc2.cipher(key301).apply(slice, len, off.toLong())
                slice.copyInto(dec, off)
                off += len
            }
            assertArrayEquals(src, dec)
        }
    }

    @Test
    fun batch_of_55_files_isolates_missing_key_and_corrupt_entries() {
        val keys = linkedMapOf<String, String>()
        val inputs = (0 until 55).map { i ->
            val id = i.toString(16).padStart(32, '0')
            val key = ByteArray(320) { ((it * 11 + i) and 0xff).toByte() }
            val plain = ByteArray(2048) { ((it + i) and 0xff).toByte() }.apply {
                "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
            }
            if (i < 52) keys[id] = wrapV2Ekey(key)
            val bytes = if (i == 54) ByteArray(256) { 0x42 } else buildKgg(id, key, plain)
            Triple(i, bytes, plain)
        }
        val provider = object : KggKeyProvider {
            override fun find(id: String): String? = keys[id]
            override fun count(): Int = keys.size
        }
        val decoder = KggV5Decoder(provider)
        var passed = 0
        val errors = mutableMapOf<Int, String>()
        inputs.forEach { (i, bytes, plain) ->
            try {
                val out = ByteArrayOutputStream()
                val fmt = decoder.decrypt(ByteArrayInputStream(bytes), out)
                assertEquals("flac", fmt)
                assertArrayEquals(plain, out.toByteArray())
                passed++
            } catch (e: Exception) {
                errors[i] = ErrorClassifier.classify(e).code
            }
        }
        assertEquals(52, passed)
        assertEquals("key_missing", errors[52])
        assertEquals("key_missing", errors[53])
        assertEquals("corrupt_file", errors[54])
    }

    @Test
    fun strips_constant_15_byte_flac_trailer_across_chunks() {
        val keyId = "fedcba98765432100123456789abcdef"
        val v1Key = ByteArray(256) { ((it * 13 + 5) and 0xff).toByte() }
        val wrapped = wrapV2Ekey(v1Key)
        val provider = object : KggKeyProvider {
            override fun find(id: String): String? = if (id == keyId) wrapped else null
            override fun count(): Int = 1
        }
        val decoder = KggV5Decoder(provider)
        val flac = ByteArray(70_000) { ((it * 31 + 7) and 0xff).toByte() }.apply {
            "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
            this[4] = 0x80.toByte()
            this[7] = 34
        }
        val withTrailer = buildKgg(keyId, v1Key, flac + KggV5Decoder.KGG_FLAC_TRAILER)

        // Buffered path
        val memOut = decoder.decrypt(withTrailer)
        assertEquals("flac", memOut.format)
        assertArrayEquals(flac, memOut.audio)

        // Streaming path across tiny and large chunk boundaries (<=15, ==15, >15, >64KB)
        listOf(7, 15, 1024, 65536).forEach { bufSize ->
            val out = ByteArrayOutputStream()
            val fmt = decoder.decrypt(ByteArrayInputStream(withTrailer), out, bufSize)
            assertEquals("flac", fmt)
            assertArrayEquals(flac, out.toByteArray())
        }

        // Negative case: arbitrary trailing bytes must NOT be stripped
        val customSuffix = ByteArray(15) { 0x42 }
        val normalFlac = flac + customSuffix
        val keptOut = ByteArrayOutputStream()
        assertEquals("flac", decoder.decrypt(ByteArrayInputStream(buildKgg(keyId, v1Key, normalFlac)), keptOut, 1024))
        assertArrayEquals(normalFlac, keptOut.toByteArray())

        // Exact 15-byte payload must NOT be stripped to empty
        val tinyFlac = "fLaC".toByteArray(Charsets.US_ASCII) + KggV5Decoder.KGG_FLAC_TRAILER.copyOfRange(0, 11)
        val tinyOut = ByteArrayOutputStream()
        assertEquals("flac", decoder.decrypt(ByteArrayInputStream(buildKgg(keyId, v1Key, tinyFlac)), tinyOut, 8))
        assertArrayEquals(tinyFlac, tinyOut.toByteArray())
    }
}

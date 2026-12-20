package com.openconverter.app.decoders

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64

class QmcKeyDiscoveryTest {
    @Test fun unknown_header_without_embedded_key_fails_instead_of_returning_mp3() {
        val error = assertThrows(IllegalArgumentException::class.java) {
            QmcDecoder.decrypt(ByteArray(256) { 0x42 })
        }
        assertTrue(error.message!!.contains("key", ignoreCase = true))
    }

    @Test fun plain_audio_with_qmc_extension_is_preserved() {
        val result = QmcDecoder.decrypt(SyntheticNcm.audio)
        assertEquals("wav", result.format)
        assertArrayEquals(SyntheticNcm.audio, result.audio)
    }

    @Test fun aac_wma_and_dff_keep_their_format_before_and_after_qmc_v1_decode() {
        val headers = listOf(
            "aac" to byteArrayOf(0xff.toByte(), 0xf1.toByte(), 0x50, 0x80.toByte()),
            "dff" to "FRM8".toByteArray(),
            "wma" to byteArrayOf(0x30, 0x26, 0xb2.toByte(), 0x75, 0x8e.toByte(), 0x66, 0xcf.toByte(), 0x11,
                0xa6.toByte(), 0xd9.toByte(), 0, 0xaa.toByte(), 0, 0x62, 0xce.toByte(), 0x6c),
        )
        for ((format, header) in headers) {
            val audio = header + ByteArray(64) { 0x34 }
            val plain = QmcDecoder.decrypt(audio)
            assertEquals(format, plain.format)
            assertArrayEquals(audio, plain.audio)
            val decrypted = QmcDecoder.decrypt(QmcDecoder.decryptV1(audio))
            assertEquals(format, decrypted.format)
            assertArrayEquals(audio, decrypted.audio)
        }
    }

    @Test fun external_key_layouts_report_missing_key_for_buffered_and_streaming_paths() {
        for (tail in listOf("STag", "musicex\u0000")) {
            val cipher = ByteArray(100) { 0x42 } + tail.toByteArray()
            val buffered = assertThrows(IllegalArgumentException::class.java) { QmcDecoder.decrypt(cipher) }
            val streaming = assertThrows(IllegalArgumentException::class.java) {
                QmcDecoder.decrypt(ByteArrayInputStream(cipher), ByteArrayOutputStream(), 13)
            }
            assertEquals(buffered.message, streaming.message)
            assertTrue(buffered.message!!.contains("key", ignoreCase = true))
        }
    }

    private fun encryptMap0x7fff(plain: ByteArray, rawKey: ByteArray): ByteArray {
        val kLen = rawKey.size.toLong()
        val out = plain.copyOf()
        for (i in out.indices) {
            val off = if (i > 0x7fff) (i % 0x7fff).toLong() else i.toLong()
            val keyIndex = ((off * off + 71214L) % kLen).toInt()
            val value = rawKey[keyIndex].toInt() and 0xff
            val shift = (keyIndex + 4) % 8
            val mask = if (shift == 0) value else ((value shl shift) or (value ushr shift)) and 0xff
            out[i] = (out[i].toInt() xor mask).toByte()
        }
        return out
    }

    @Test fun map_cipher_wraps_at_0x7fff_across_64kb_for_buffered_and_streaming() {
        val rawKey = ByteArray(256) { ((it * 13 + 5) and 0xff).toByte() }
        val ekeyB64 = Base64.getEncoder().encodeToString(rawKey).toByteArray(Charsets.US_ASCII)
        val plain = ByteArray(70_000) { ((it * 31 + 7) and 0xff).toByte() }.apply {
            "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
            this[4] = 0x80.toByte()
            this[7] = 34
        }
        val tailLen = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(ekeyB64.size).array()
        val qmcBytes = encryptMap0x7fff(plain, rawKey) + ekeyB64 + tailLen

        val buffered = QmcDecoder.decrypt(qmcBytes)
        assertEquals("flac", buffered.format)
        assertArrayEquals(plain, buffered.audio)

        val streamOut = ByteArrayOutputStream()
        val fmt = QmcDecoder.decrypt(ByteArrayInputStream(qmcBytes), streamOut, 4096)
        assertEquals("flac", fmt)
        assertArrayEquals(plain, streamOut.toByteArray())
    }

    @Test fun musicex_v1_recovers_final_flac_byte_before_15_byte_trailer() {
        val rawKey = ByteArray(256) { ((it * 17 + 9) and 0xff).toByte() }
        val ekeyB64 = Base64.getEncoder().encodeToString(rawKey)
        val flac = ByteArray(512) { 0xaa.toByte() }.apply {
            "fLaC".toByteArray(Charsets.US_ASCII).copyInto(this, 0)
            this[4] = 0x80.toByte()
            this[7] = 34
            this[lastIndex] = 0xb1.toByte()
        }
        val trailer15 = byteArrayOf(
            0xf0.toByte(), 0x00, 0xff.toByte(), 0x0f, 0x44, 0x44, 0x40, 0x48,
            0x46, 0x3c, 0x36, 0x0e, 0x55, 0xff.toByte(), 0xf0.toByte(),
        )
        val encStream = encryptMap0x7fff(flac + trailer15, rawKey)
        val footer192 = ByteArray(192)
        ByteBuffer.wrap(footer192, 0, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(123456)
        "000ThqP30Wzpcy".toByteArray(Charsets.UTF_16LE).copyInto(footer192, 12)
        "F0M0004M1llh41p23p.mflac".toByteArray(Charsets.UTF_16LE).copyInto(footer192, 72)
        ByteBuffer.wrap(footer192, 176, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(192)
        ByteBuffer.wrap(footer192, 180, 4).order(ByteOrder.LITTLE_ENDIAN).putInt(1)
        "musicex\u0000".toByteArray(Charsets.ISO_8859_1).copyInto(footer192, 184)

        val decoder = QmcDecoder.withMusicexResolver { meta ->
            assertEquals("000ThqP30Wzpcy", meta.songMid)
            assertEquals("F0M0004M1llh41p23p.mflac", meta.rawFilename)
            ekeyB64
        }
        val res = decoder.decrypt(encStream + footer192)
        assertEquals("flac", res.format)
        assertArrayEquals(flac, res.audio)
    }
}

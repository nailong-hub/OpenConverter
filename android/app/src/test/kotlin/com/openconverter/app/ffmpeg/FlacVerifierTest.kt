package com.openconverter.app.ffmpeg

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FlacVerifierTest {
    private fun syntheticFlac(
        sampleRate: Int = 44100,
        totalSamples: Long = 44100L * 180L,
        payload: ByteArray = byteArrayOf(0xff.toByte(), 0xf8.toByte(), 1, 2),
        tail: ByteArray = ByteArray(0),
    ): ByteArray {
        val header = ByteArray(4 + 4 + 34)
        "fLaC".toByteArray(Charsets.US_ASCII).copyInto(header, 0)
        header[4] = 0x80.toByte()
        header[7] = 34
        header[18] = ((sampleRate ushr 12) and 0xff).toByte()
        header[19] = ((sampleRate ushr 4) and 0xff).toByte()
        header[20] = (((sampleRate and 0x0f) shl 4) or 2).toByte()
        header[21] = ((totalSamples ushr 32) and 0x0f).toByte()
        header[22] = ((totalSamples ushr 24) and 0xff).toByte()
        header[23] = ((totalSamples ushr 16) and 0xff).toByte()
        header[24] = ((totalSamples ushr 8) and 0xff).toByte()
        header[25] = (totalSamples and 0xff).toByte()
        return header + payload + tail
    }

    @Test
    fun validates_healthy_and_detects_corrupt_flac_structures() {
        val ok = FlacVerifier.inspect(syntheticFlac())
        assertTrue(ok.ok)
        assertEquals(44100, ok.sampleRate)
        assertEquals(44100L * 180L, ok.totalSamples)

        assertEquals("too_short", FlacVerifier.inspect(byteArrayOf(1, 2, 3)).reason)
        assertEquals("bad_magic", FlacVerifier.inspect("ID3\u0004\u0000\u0000\u0000\u0000".toByteArray()).reason)
        assertEquals("empty_audio_payload", FlacVerifier.inspect(syntheticFlac(payload = ByteArray(0))).reason)
        assertEquals("trailing_container_marker", FlacVerifier.inspect(syntheticFlac(tail = "musicex\u0000".toByteArray(Charsets.ISO_8859_1))).reason)
        assertEquals("trailing_container_marker", FlacVerifier.inspect(syntheticFlac(tail = "QTag".toByteArray(Charsets.US_ASCII))).reason)
        assertEquals("trailing_container_marker", FlacVerifier.inspect(syntheticFlac(tail = "STag".toByteArray(Charsets.US_ASCII))).reason)
        assertFalse(FlacVerifier.inspect(byteArrayOf(0x66, 0x4c, 0x61, 0x43, 0x80.toByte(), 0, 0, 34, 0)).ok)
    }
}

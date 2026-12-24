package com.openconverter.app.ui.components

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream

class FlacCoverParserTest {
    private fun writeU32(out: ByteArrayOutputStream, v: Int) {
        out.write((v ushr 24) and 0xFF)
        out.write((v ushr 16) and 0xFF)
        out.write((v ushr 8) and 0xFF)
        out.write(v and 0xFF)
    }

    private fun writeBlock(out: ByteArrayOutputStream, type: Int, isLast: Boolean, payload: ByteArray) {
        out.write((if (isLast) 0x80 else 0) or (type and 0x7F))
        out.write((payload.size ushr 16) and 0xFF)
        out.write((payload.size ushr 8) and 0xFF)
        out.write(payload.size and 0xFF)
        out.write(payload)
    }

    @Test fun extracts_embedded_picture_after_streaminfo_block() {
        val fakeJpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte(), 1, 2, 3, 4)
        val picPayload = ByteArrayOutputStream().apply {
            writeU32(this, 3) // cover front
            val mime = "image/jpeg".toByteArray(Charsets.US_ASCII)
            writeU32(this, mime.size)
            write(mime)
            val desc = "cover".toByteArray(Charsets.UTF_8)
            writeU32(this, desc.size)
            write(desc)
            writeU32(this, 100) // width
            writeU32(this, 100) // height
            writeU32(this, 24)  // depth
            writeU32(this, 0)   // colors
            writeU32(this, fakeJpeg.size)
            write(fakeJpeg)
        }.toByteArray()

        val flac = ByteArrayOutputStream().apply {
            write("fLaC".toByteArray(Charsets.US_ASCII))
            writeBlock(this, type = 0, isLast = false, payload = ByteArray(34))
            writeBlock(this, type = 6, isLast = true, payload = picPayload)
        }.toByteArray()

        assertArrayEquals(fakeJpeg, extractFlacPictureBytes(ByteArrayInputStream(flac)))
    }

    @Test fun returns_null_when_no_picture_block_exists() {
        val flac = ByteArrayOutputStream().apply {
            write("fLaC".toByteArray(Charsets.US_ASCII))
            writeBlock(this, type = 0, isLast = true, payload = ByteArray(34))
        }.toByteArray()

        assertNull(extractFlacPictureBytes(ByteArrayInputStream(flac)))
    }

    @Test fun returns_null_for_non_flac_and_truncated_inputs() {
        assertNull(extractFlacPictureBytes(ByteArrayInputStream("ID3\u0003\u0000".toByteArray())))
        assertNull(extractFlacPictureBytes(ByteArrayInputStream("fLaC\u0086\u0000\u0000".toByteArray())))
    }

    @Test fun computes_power_of_two_sample_size_without_dividing_by_zero() {
        assertEquals(1, computeSampleSize(300, 300))
        assertEquals(2, computeSampleSize(640, 480))
        assertEquals(4, computeSampleSize(1000, 1000))
        assertEquals(1, computeSampleSize(0, 100))
        assertEquals(1, computeSampleSize(-1, -1))
    }

    @Test fun bounded_lru_cache_evicts_least_recently_used_entry() {
        val cache = BoundedLruCache<String, String>(maxEntries = 2)
        cache.put("a", "1")
        cache.put("b", "2")
        assertEquals("1", cache.get("a")) // touch a so b becomes eldest
        cache.put("c", "3")
        assertEquals("1", cache.get("a"))
        assertNull(cache.get("b"))
        assertEquals("3", cache.get("c"))
        assertEquals(2, cache.size())
    }
}

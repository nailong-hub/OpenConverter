package com.openconverter.app.ffmpeg

import java.io.File

data class FlacCheckResult(
    val ok: Boolean,
    val reason: String? = null,
    val sampleRate: Int = 0,
    val totalSamples: Long = 0L,
    val audioOffset: Int = 0,
)

/**
 * Pure-Kotlin FLAC container structure verifier mirroring `src/main/flac-repair.js`.
 * Detects bad magic, truncated metadata blocks, invalid STREAMINFO, empty payload,
 * and leftover trailing container markers (musicex/QTag/STag).
 */
object FlacVerifier {
    private val FLAC_MAGIC = byteArrayOf('f'.code.toByte(), 'L'.code.toByte(), 'a'.code.toByte(), 'C'.code.toByte())
    private const val STREAMINFO_LEN = 34

    fun inspect(bytes: ByteArray): FlacCheckResult {
        if (bytes.size < 8) return FlacCheckResult(false, "too_short")
        for (i in FLAC_MAGIC.indices) {
            if (bytes[i] != FLAC_MAGIC[i]) return FlacCheckResult(false, "bad_magic")
        }
        var offset = 4
        var hasStreamInfo = false
        var sampleRate = 0
        var totalSamples = 0L

        while (offset + 4 <= bytes.size) {
            val header = bytes[offset].toInt() and 0xff
            val isLast = (header and 0x80) != 0
            val type = header and 0x7f
            val length = ((bytes[offset + 1].toInt() and 0xff) shl 16) or
                ((bytes[offset + 2].toInt() and 0xff) shl 8) or
                (bytes[offset + 3].toInt() and 0xff)
            offset += 4
            if (type == 127) return FlacCheckResult(false, "invalid_block_type")
            if (offset + length > bytes.size) return FlacCheckResult(false, "truncated_metadata_block")

            if (type == 0) {
                if (length != STREAMINFO_LEN) return FlacCheckResult(false, "invalid_streaminfo_length")
                hasStreamInfo = true
                sampleRate = ((bytes[offset + 10].toInt() and 0xff) shl 12) or
                    ((bytes[offset + 11].toInt() and 0xff) shl 4) or
                    ((bytes[offset + 12].toInt() and 0xf0) ushr 4)
                val tsHi = (bytes[offset + 13].toInt() and 0x0f).toLong()
                val tsLo = ((bytes[offset + 14].toInt() and 0xff).toLong() shl 24) or
                    ((bytes[offset + 15].toInt() and 0xff).toLong() shl 16) or
                    ((bytes[offset + 16].toInt() and 0xff).toLong() shl 8) or
                    (bytes[offset + 17].toInt() and 0xff).toLong()
                totalSamples = (tsHi shl 32) or tsLo
            }

            offset += length
            if (isLast) {
                if (!hasStreamInfo) return FlacCheckResult(false, "missing_streaminfo", audioOffset = offset)
                if (offset >= bytes.size) {
                    return FlacCheckResult(false, "empty_audio_payload", sampleRate, totalSamples, offset)
                }
                if (hasTrailingMarker(bytes)) {
                    return FlacCheckResult(false, "trailing_container_marker", sampleRate, totalSamples, offset)
                }
                return FlacCheckResult(true, null, sampleRate, totalSamples, offset)
            }
        }
        return FlacCheckResult(false, "unterminated_metadata")
    }

    fun inspectFile(file: File, maxHeaderBytes: Int = 1024 * 1024): FlacCheckResult {
        if (!file.exists() || file.length() < 8L) return FlacCheckResult(false, "too_short")
        val len = file.length()
        if (len <= maxHeaderBytes) return inspect(file.readBytes())
        val head = ByteArray(maxHeaderBytes)
        file.inputStream().use { it.read(head) }
        val res = inspect(head)
        if (!res.ok && (res.reason == "truncated_metadata_block" || res.reason == "unterminated_metadata")) {
            return FlacCheckResult(true, null) // Metadata spans >1MB (large embedded cover)
        }
        val tail = ByteArray(16)
        java.io.RandomAccessFile(file, "r").use { raf ->
            raf.seek(len - tail.size)
            raf.readFully(tail)
        }
        if (res.ok && hasTrailingMarker(tail)) {
            return FlacCheckResult(false, "trailing_container_marker", res.sampleRate, res.totalSamples, res.audioOffset)
        }
        return res
    }

    private fun hasTrailingMarker(bytes: ByteArray): Boolean {
        if (bytes.size >= 8) {
            val tail8 = String(bytes, bytes.size - 8, 8, Charsets.ISO_8859_1)
            if (tail8 == "musicex\u0000") return true
        }
        if (bytes.size >= 4) {
            val tail4 = String(bytes, bytes.size - 4, 4, Charsets.US_ASCII)
            if (tail4 == "QTag" || tail4 == "STag") return true
        }
        return false
    }
}

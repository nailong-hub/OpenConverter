package com.openconverter.app.engine

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ErrorClassifierTest {
    @Test fun classifies_variant_auth_key_corrupt_network_and_ffmpeg() {
        val cases = listOf(
            "检测到 KGG crypto version 7，当前版本暂不支持" to ErrorClassifier.VARIANT_UNSUPPORTED,
            "This file contains an STag but no embedded key." to ErrorClassifier.VARIANT_UNSUPPORTED,
            "This file was encrypted with a newer QQ Music client (musicex)" to ErrorClassifier.AUTH_REQUIRED,
            "Missing KGG key for deadbeef; import db" to ErrorClassifier.KEY_MISSING,
            "No KGG keys imported" to ErrorClassifier.KEY_MISSING,
            "No embedded key found" to ErrorClassifier.MISSING_EMBEDDED_KEY,
            "no decoder for .xyz" to ErrorClassifier.UNSUPPORTED_FORMAT,
            "KWM: bad magic at offset 0" to ErrorClassifier.CORRUPT_FILE,
            "KGG magic is invalid" to ErrorClassifier.CORRUPT_FILE,
            "QMCv2 decryption failed: decrypted data is not a recognized audio stream" to ErrorClassifier.CORRUPT_FILE,
            "connect timeout" to ErrorClassifier.NETWORK_ERROR,
            "ffmpeg rc=1\nError opening input" to ErrorClassifier.FFMPEG_ERROR,
            "Cancelled" to ErrorClassifier.CANCELLED,
        )
        for ((input, expected) in cases) {
            val classified = ErrorClassifier.classifyMessage(input)
            assertEquals("input=$input", expected, classified.code)
            assertTrue("must contain Chinese: ${classified.message}", Regex("[\\u4e00-\\u9fff]").containsMatchIn(classified.message))
            assertFalse("must not leak stack trace", classified.message.contains("\n    at "))
        }
    }

    @Test fun key_missing_includes_id_and_play_first_guidance() {
        val classified = ErrorClassifier.classifyMessage("Missing KGG key for abc123; import")
        assertEquals(ErrorClassifier.KEY_MISSING, classified.code)
        assertTrue(classified.message.contains("abc123"))
        assertTrue(classified.message.contains("播放一次"))
    }
}

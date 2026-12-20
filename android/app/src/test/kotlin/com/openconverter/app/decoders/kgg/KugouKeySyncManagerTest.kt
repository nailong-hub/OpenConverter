package com.openconverter.app.decoders.kgg

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KugouKeySyncManagerTest {
    @After fun cleanup() {
        KugouKeySyncManager.resetCacheForTest()
        KugouKeySyncManager.shellRunner = { _, _ -> KugouKeySyncManager.ShellOutcome(127, ByteArray(0), false) }
    }

    @Test fun probe_uses_extended_timeout_and_allows_retry_after_timeout() {
        val seenTimeouts = mutableListOf<Long>()
        var attempts = 0
        KugouKeySyncManager.shellRunner = { _, timeoutMs ->
            seenTimeouts += timeoutMs
            attempts++
            if (attempts <= 5) {
                KugouKeySyncManager.ShellOutcome(-1, ByteArray(0), timedOut = true)
            } else {
                KugouKeySyncManager.ShellOutcome(0, "uid=0(root)\n".toByteArray(), timedOut = false)
            }
        }

        val first = KugouKeySyncManager.probeRootStatus()
        assertEquals(KugouKeySyncManager.RootProbeStatus.DENIED_OR_TIMEOUT, first)
        assertTrue("default timeout must accommodate grant dialog", seenTimeouts.all { it >= 10_000L })

        val second = KugouKeySyncManager.probeRootStatus()
        assertEquals(KugouKeySyncManager.RootProbeStatus.GRANTED, second)
    }

    @Test fun probe_reports_unavailable_when_su_missing() {
        KugouKeySyncManager.shellRunner = { _, _ ->
            throw java.io.IOException("Cannot run program \"su\"")
        }
        assertEquals(KugouKeySyncManager.RootProbeStatus.UNAVAILABLE, KugouKeySyncManager.probeRootStatus())
    }
}

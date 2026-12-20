package com.openconverter.app.decoders.kgg

import android.content.pm.PackageManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import rikka.shizuku.Shizuku
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.concurrent.TimeUnit

object KugouKeySyncManager {
    /** Allow enough time for Magisk / KernelSU / APatch interactive grant prompts. */
    const val ROOT_PROBE_TIMEOUT_MS = 12_000L
    const val ROOT_CMD_TIMEOUT_MS = 15_000L

    enum class RootProbeStatus {
        GRANTED,
        DENIED_OR_TIMEOUT,
        UNAVAILABLE,
    }

    data class ShellOutcome(val exitCode: Int, val stdout: ByteArray, val timedOut: Boolean)

    private val KUGOU_PACKAGES = listOf(
        "com.kugou.android",
        "com.kugou.android.lite",
        "com.kugou.android.hifi",
        "com.kugou.android.vip",
        "com.kugou.android.elder",
    )
    private val KNOWN_KEY_FILES = listOf(
        "files/mmkv/mggkey_multi_process",
        "files/mmkv/mggkey",
        "databases/kugou_music_v2.db",
        "databases/KGMusicV3.db",
    )
    private const val MAX_KEY_FILE_BYTES = 20 * 1024 * 1024
    private val FIND_SCRIPT = KUGOU_PACKAGES.flatMap { listOf("/data/data/$it", "/data/user/0/$it") }
        .joinToString(" ").let { roots ->
            "find $roots -maxdepth 6 -type f \\( -iname '*mggkey*' -o -iname '*kugou_music*' -o -iname 'KGMusicV3.db' -o -iname 'kugou_music_v2.db' \\) 2>/dev/null || true"
        }

    fun isShizukuAvailable(): Boolean {
        return runCatching {
            Shizuku.pingBinder()
        }.getOrDefault(false)
    }

    fun hasShizukuPermission(): Boolean {
        return runCatching {
            Shizuku.pingBinder() && Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED
        }.getOrDefault(false)
    }

    // Only cache positive grants; denials or timeouts must remain re-probeable
    // after the user grants Root in Magisk / KernelSU / APatch.
    @Volatile private var rootGranted = false

    @Volatile
    internal var shellRunner: (cmd: Array<String>, timeoutMs: Long) -> ShellOutcome = ::execWithTimeout

    private fun execWithTimeout(cmd: Array<String>, timeoutMs: Long): ShellOutcome {
        val process = Runtime.getRuntime().exec(cmd)
        val outBuf = ByteArrayOutputStream()
        val reader = Thread {
            runCatching {
                val data = ByteArray(8192)
                val stream = process.inputStream
                while (true) {
                    val n = stream.read(data)
                    if (n < 0) break
                    outBuf.write(data, 0, n)
                }
            }
        }.apply { isDaemon = true; start() }
        val finished = process.waitFor(timeoutMs, TimeUnit.MILLISECONDS)
        if (!finished) {
            process.destroyForcibly()
            reader.join(200)
            return ShellOutcome(exitCode = -1, stdout = outBuf.toByteArray(), timedOut = true)
        }
        reader.join(500)
        return ShellOutcome(exitCode = process.exitValue(), stdout = outBuf.toByteArray(), timedOut = false)
    }

    internal fun resetCacheForTest() {
        rootGranted = false
    }

    fun probeRootStatus(timeoutMs: Long = ROOT_PROBE_TIMEOUT_MS, forceRetry: Boolean = false): RootProbeStatus {
        if (rootGranted && !forceRetry) return RootProbeStatus.GRANTED
        val checkCommands = listOf(
            arrayOf("su", "-c", "id"),
            arrayOf("su", "0", "id"),
            arrayOf("su", "root", "id"),
            arrayOf("/system/xbin/su", "0", "id"),
            arrayOf("/system/bin/su", "-c", "id"),
        )
        var sawSuInvocation = false
        var sawTimeoutOrDenied = false
        for (cmd in checkCommands) {
            val outcome = runCatching { shellRunner(cmd, timeoutMs) }.getOrNull() ?: continue
            sawSuInvocation = true
            if (!outcome.timedOut && outcome.exitCode == 0) {
                rootGranted = true
                return RootProbeStatus.GRANTED
            }
            if (outcome.timedOut || outcome.exitCode != 127) {
                sawTimeoutOrDenied = true
            }
        }
        return when {
            sawSuInvocation && sawTimeoutOrDenied -> RootProbeStatus.DENIED_OR_TIMEOUT
            else -> RootProbeStatus.UNAVAILABLE
        }
    }

    fun isRootAvailable(timeoutMs: Long = ROOT_PROBE_TIMEOUT_MS): Boolean =
        probeRootStatus(timeoutMs) == RootProbeStatus.GRANTED

    suspend fun syncKeys(): Map<String, String> = withContext(Dispatchers.IO) {
        val aggregated = mutableMapOf<String, String>()

        // 1. Direct Root (su) execution (wait up to 12s for first-time grant prompt)
        val rootStatus = probeRootStatus(ROOT_PROBE_TIMEOUT_MS, forceRetry = true)
        var rootSawFiles = false
        if (rootStatus == RootProbeStatus.GRANTED) {
            val (rootKeys, sawFiles) = readViaRoot()
            rootSawFiles = sawFiles
            if (rootKeys.isNotEmpty()) aggregated.putAll(rootKeys)
        }

        // 2. Shizuku if granted
        if (hasShizukuPermission()) {
            val shizukuKeys = readViaShizuku()
            if (shizukuKeys.isNotEmpty()) aggregated.putAll(shizukuKeys)
        }

        // 3. Public storage scanner (/sdcard/Download, /sdcard/Music, kgmusic, etc.)
        val publicKeys = PublicStorageKeyScanner.scanPublicKeys()
        if (publicKeys.isNotEmpty()) aggregated.putAll(publicKeys)

        if (aggregated.isNotEmpty()) {
            return@withContext aggregated
        }

        // Detailed, actionable diagnosis (maps to Chinese guidance in SettingsViewModel)
        when {
            rootStatus == RootProbeStatus.DENIED_OR_TIMEOUT ->
                throw IllegalStateException("ROOT_DENIED_OR_TIMEOUT")
            rootStatus == RootProbeStatus.GRANTED && rootSawFiles ->
                throw IllegalStateException("ROOT_KEYS_EMPTY_PLAY_FIRST")
            rootStatus == RootProbeStatus.GRANTED ->
                throw IllegalStateException("ROOT_OK_NO_KEY_FILE")
            isShizukuAvailable() && !hasShizukuPermission() ->
                throw IllegalStateException("SHIZUKU_PERMISSION_REQUIRED")
            !isShizukuAvailable() ->
                throw IllegalStateException("NO_ROOT_OR_PUBLIC_KEY")
            else ->
                throw IllegalStateException("NO_PERMISSION_OR_KEYS")
        }
    }

    private fun readViaShizuku(): Map<String, String> {
        return runCatching {
            val method = Shizuku::class.java.getDeclaredMethod(
                "newProcess",
                Array<String>::class.java,
                Array<String>::class.java,
                String::class.java
            )
            method.isAccessible = true
            val process = method.invoke(
                null,
                arrayOf("sh", "-c", FIND_SCRIPT),
                null,
                null
            ) as Process
            val listed = String(process.inputStream.readAllBytesCompat(), Charsets.UTF_8)
            process.waitFor()
            val paths = listed.lines().filter { it.isNotBlank() }.ifEmpty { knownPaths() }
            parseKeyFiles(paths) { path ->
                val cat = method.invoke(null, arrayOf("sh", "-c", "head -c $MAX_KEY_FILE_BYTES ${shellQuote(path)}"), null, null) as Process
                val bytes = cat.inputStream.readAllBytesCompat()
                cat.waitFor()
                bytes
            }
        }.getOrDefault(emptyMap())
    }

    private fun readViaRoot(): Pair<Map<String, String>, Boolean> {
        val shells = listOf(
            arrayOf("su", "0", "sh", "-c"),
            arrayOf("su", "-c"),
            arrayOf("su", "root", "sh", "-c"),
            arrayOf("/system/xbin/su", "0", "sh", "-c"),
            arrayOf("/system/bin/su", "-c"),
        )
        var sawAnyCandidateFile = false
        for (shell in shells) {
            val listOutcome = runCatching { shellRunner(shell + FIND_SCRIPT, ROOT_CMD_TIMEOUT_MS) }.getOrNull() ?: continue
            if (listOutcome.timedOut) continue
            val listed = String(listOutcome.stdout, Charsets.UTF_8)
            val discovered = listed.lines().filter { it.isNotBlank() }.distinct()
            if (discovered.isNotEmpty()) sawAnyCandidateFile = true
            val paths = discovered.ifEmpty { knownPaths() }
            val parsed = parseKeyFiles(paths) { path ->
                val outcome = runCatching {
                    shellRunner(shell + "head -c $MAX_KEY_FILE_BYTES ${shellQuote(path)}", ROOT_CMD_TIMEOUT_MS)
                }.getOrNull()
                if (outcome != null && !outcome.timedOut && outcome.exitCode == 0) {
                    if (outcome.stdout.isNotEmpty()) sawAnyCandidateFile = true
                    outcome.stdout
                } else ByteArray(0)
            }
            if (parsed.isNotEmpty()) return parsed to true
        }
        return emptyMap<String, String>() to sawAnyCandidateFile
    }

    private fun knownPaths(): List<String> =
        KUGOU_PACKAGES.flatMap { pkg ->
            KNOWN_KEY_FILES.flatMap { file -> listOf("/data/data/$pkg/$file", "/data/user/0/$pkg/$file") }
        }

    private fun parseKeyFiles(paths: Iterable<String>, read: (String) -> ByteArray): Map<String, String> {
        val result = linkedMapOf<String, String>()
        for (path in paths) {
            if (path.isBlank()) continue
            val bytes = runCatching { read(path) }.getOrDefault(ByteArray(0))
            if (bytes.isEmpty()) continue
            val mmkv = MmkvKeyParser.parse(bytes)
            if (mmkv.isNotEmpty()) {
                result.putAll(mmkv)
                continue
            }
            val text = runCatching { String(bytes, Charsets.UTF_8) }.getOrNull()
            if (text != null && '\u0000' !in text && '$' in text) {
                val parsed = runCatching { KggKeyMap.parse(text) }.getOrDefault(emptyMap())
                if (parsed.isNotEmpty()) {
                    result.putAll(parsed)
                    continue
                }
            }
            if (path.endsWith(".db", ignoreCase = true) || bytes.size >= KggDatabaseCipher.PAGE_SIZE) {
                val dbKeys = runCatching { KggDatabaseReader.readKeysFromBytes(bytes) }.getOrDefault(emptyMap())
                if (dbKeys.isNotEmpty()) {
                    result.putAll(dbKeys)
                    continue
                }
            }
        }
        return result
    }

    private fun shellQuote(path: String): String = "'" + path.replace("'", "'\\''") + "'"

    private fun InputStream.readAllBytesCompat(): ByteArray {
        val buffer = ByteArrayOutputStream()
        val data = ByteArray(8192)
        var nRead: Int
        while (read(data, 0, data.size).also { nRead = it } != -1) {
            buffer.write(data, 0, nRead)
        }
        return buffer.toByteArray()
    }
}



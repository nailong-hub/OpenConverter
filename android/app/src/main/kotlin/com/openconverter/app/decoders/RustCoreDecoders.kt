package com.openconverter.app.decoders

import com.openconverter.app.decoders.kgg.KggKeyProvider
import com.openconverter.app.decoders.kgg.KggV5Decoder
import uniffi.openconverter_uniffi.CoreException
import uniffi.openconverter_uniffi.KggFileOutput
import uniffi.openconverter_uniffi.KggHeaderInfo
import uniffi.openconverter_uniffi.NcmFileOutput
import uniffi.openconverter_uniffi.NcmOutput
import uniffi.openconverter_uniffi.QmcFileOutput
import uniffi.openconverter_uniffi.QmcInspectResult
import uniffi.openconverter_uniffi.SimpleAudioOutput
import uniffi.openconverter_uniffi.coreVersion
import java.io.File
import java.io.InputStream
import java.io.OutputStream

/**
 * Abstraction over the UniFFI-generated `uniffi.openconverter_uniffi` functions
 * so JVM unit tests can exercise adapter contracts without a compiled `.so`.
 *
 * Security boundary: implementations MUST NOT log or return cookies, UINs,
 * GUIDs, or raw keys/ekeys in error messages.
 */
interface RustCoreBackend {
    fun isAvailable(): Boolean
    fun version(): String
    fun ncmDecryptBuffer(input: ByteArray): NcmOutput
    fun ncmDecryptFile(inputPath: String, outputDir: String, extractCover: Boolean): NcmFileOutput
    fun qmcInspectFile(inputPath: String): QmcInspectResult
    fun qmcDecryptBuffer(input: ByteArray, ekey: String?): SimpleAudioOutput
    fun qmcDecryptFile(inputPath: String, outputDir: String, ekey: String?): QmcFileOutput
    fun kggParseHeader(prefix: ByteArray): KggHeaderInfo
    fun kggDecryptBuffer(input: ByteArray, encodedEkey: String): SimpleAudioOutput
    fun kggDecryptFile(inputPath: String, outputDir: String, encodedEkey: String): KggFileOutput
}

object UniffiRustCoreBackend : RustCoreBackend {
    private val loadResult: Result<String> by lazy {
        runCatching { coreVersion() }
    }

    override fun isAvailable(): Boolean = loadResult.isSuccess

    override fun version(): String = loadResult.getOrThrow()

    override fun ncmDecryptBuffer(input: ByteArray): NcmOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.ncmDecryptBuffer(input) }

    override fun ncmDecryptFile(inputPath: String, outputDir: String, extractCover: Boolean): NcmFileOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.ncmDecryptFile(inputPath, outputDir, extractCover) }

    override fun qmcInspectFile(inputPath: String): QmcInspectResult =
        unwrapCoreError { uniffi.openconverter_uniffi.qmcInspectFile(inputPath) }

    override fun qmcDecryptBuffer(input: ByteArray, ekey: String?): SimpleAudioOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.qmcDecryptBuffer(input, ekey) }

    override fun qmcDecryptFile(inputPath: String, outputDir: String, ekey: String?): QmcFileOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.qmcDecryptFile(inputPath, outputDir, ekey) }

    override fun kggParseHeader(prefix: ByteArray): KggHeaderInfo =
        unwrapCoreError { uniffi.openconverter_uniffi.kggParseHeader(prefix) }

    override fun kggDecryptBuffer(input: ByteArray, encodedEkey: String): SimpleAudioOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.kggDecryptBuffer(input, encodedEkey) }

    override fun kggDecryptFile(inputPath: String, outputDir: String, encodedEkey: String): KggFileOutput =
        unwrapCoreError { uniffi.openconverter_uniffi.kggDecryptFile(inputPath, outputDir, encodedEkey) }
}

internal fun unwrapCoreErrorMessage(error: CoreException): String = when (error) {
    // uniffi 0.29 generates `override val message get() = "message=${ `message` }"` when the Rust field is named `message`.
    is CoreException.DecodeFailed -> error.message.removePrefix("message=")
}

private inline fun <T> unwrapCoreError(block: () -> T): T = try {
    block()
} catch (e: CoreException) {
    throw IllegalArgumentException(unwrapCoreErrorMessage(e), e)
}

private fun <T> withTempDir(parent: File?, prefix: String, block: (File) -> T): T {
    val dir = File.createTempFile(prefix, "", parent)
    dir.delete()
    if (!dir.mkdirs()) {
        throw IllegalStateException("Failed to create temp directory: ${dir.name}")
    }
    return try {
        block(dir)
    } finally {
        dir.deleteRecursively()
    }
}

private fun streamFileTo(path: String, output: OutputStream, bufferSize: Int) {
    File(path).inputStream().use { it.copyTo(output, bufferSize) }
}

private fun <T> tryRustOrFallback(
    backend: RustCoreBackend,
    rustCall: () -> T,
    fallbackCall: () -> T,
): T {
    if (!backend.isAvailable()) return fallbackCall()
    return try {
        rustCall()
    } catch (_: UnsatisfiedLinkError) {
        fallbackCall()
    }
}

/**
 * UniFFI adapter for NetEase `.ncm`, falling back to pure-Kotlin [NcmDecoder]
 * only when the native library is absent.
 */
class RustNcmDecoder(
    private val backend: RustCoreBackend = UniffiRustCoreBackend,
    private val cacheDir: File? = null,
    private val fallback: StreamingDecoder = NcmDecoder,
) : StreamingDecoder {

    override val supportedExtensions: Set<String> = setOf(".ncm")

    override fun decrypt(input: ByteArray): DecryptResult = tryRustOrFallback(
        backend = backend,
        rustCall = {
            val out = backend.ncmDecryptBuffer(input)
            DecryptResult(audio = out.audio, format = out.format, meta = null)
        },
        fallbackCall = { fallback.decrypt(input) },
    )

    override fun decrypt(input: InputStream, output: OutputStream, bufferSize: Int): String =
        decryptStreaming(input, output, bufferSize).format

    override fun decryptStreaming(
        input: InputStream,
        output: OutputStream,
        bufferSize: Int,
    ): StreamDecryptResult {
        require(bufferSize > 0) { "NCM buffer size must be positive" }
        return tryRustOrFallback(
            backend = backend,
            rustCall = {
                withTempDir(cacheDir, "oc-rust-ncm-") { tmpDir ->
                    val inFile = File(tmpDir, "input.ncm")
                    val outDir = File(tmpDir, "out")
                    inFile.outputStream().use { input.copyTo(it, bufferSize) }
                    val res = backend.ncmDecryptFile(inFile.absolutePath, outDir.absolutePath, extractCover = true)
                    streamFileTo(res.outputPath, output, bufferSize)
                    val coverBytes = res.coverPath?.let { p -> File(p).takeIf(File::exists)?.readBytes() }
                    StreamDecryptResult(
                        format = res.format,
                        tags = res.tags,
                        cover = coverBytes,
                        musicId = res.musicId,
                        rawMeta = null,
                    )
                }
            },
            fallbackCall = { fallback.decryptStreaming(input, output, bufferSize) },
        )
    }
}

/**
 * UniFFI adapter for QQ Music `.mflac*` / `.mgg*` (`musicex` v1 + embedded QMCv2).
 *
 * Online ekey resolution stays in Kotlin via [musicexResolver] so credentials
 * and HTTPS remain inside the Android host; Rust receives only a single track ekey.
 */
class RustQmcDecoder(
    private val backend: RustCoreBackend = UniffiRustCoreBackend,
    private val cacheDir: File? = null,
    private val musicexResolver: ((MusicexMeta) -> String)? = null,
    private val fallback: StreamingDecoder = QmcDecoder,
) : StreamingDecoder {

    override val supportedExtensions: Set<String> = SUPPORTED_EXTENSIONS

    override fun decrypt(input: ByteArray): DecryptResult = tryRustOrFallback(
        backend = backend,
        rustCall = {
            val out = backend.qmcDecryptBuffer(input, ekey = null)
            DecryptResult(audio = out.audio, format = out.format)
        },
        fallbackCall = { fallback.decrypt(input) },
    )

    override fun decrypt(input: InputStream, output: OutputStream, bufferSize: Int): String {
        require(bufferSize > 0) { "QMC buffer size must be positive" }
        return tryRustOrFallback(
            backend = backend,
            rustCall = {
                withTempDir(cacheDir, "oc-rust-qmc-") { tmpDir ->
                    val inFile = File(tmpDir, "input.mflac")
                    val outDir = File(tmpDir, "out")
                    inFile.outputStream().use { input.copyTo(it, bufferSize) }
                    val ekey = when (val inspected = backend.qmcInspectFile(inFile.absolutePath)) {
                        is QmcInspectResult.None -> null
                        is QmcInspectResult.Embedded -> null
                        is QmcInspectResult.Musicex -> {
                            val resolver = musicexResolver
                                ?: throw IllegalArgumentException(
                                    "This file was encrypted with a newer QQ Music client (musicex) without an embedded key. Please provide your QQ Music Cookie in Settings to unlock it.",
                                )
                            val resolved = resolver(
                                MusicexMeta(
                                    songMid = inspected.songMid,
                                    fileMid = inspected.fileMid,
                                    rawFilename = inspected.rawFilename,
                                ),
                            ).trim()
                            if (resolved.isEmpty()) {
                                throw IllegalArgumentException("QQ Music VIP Cookie required or cookie expired (empty ekey)")
                            }
                            resolved
                        }
                    }
                    val res = backend.qmcDecryptFile(inFile.absolutePath, outDir.absolutePath, ekey)
                    streamFileTo(res.outputPath, output, bufferSize)
                    res.format
                }
            },
            fallbackCall = { fallback.decrypt(input, output, bufferSize) },
        )
    }

    companion object {
        val SUPPORTED_EXTENSIONS: Set<String> = setOf(
            ".mflac", ".mflac0", ".mflac2", ".mflac4",
            ".mgg", ".mgg1", ".mgg2", ".mgg4", ".mggl",
        )
    }
}

/**
 * UniFFI adapter for KuGou `.kgg` v5.
 *
 * Key storage (`KGMusicV3.db` / Root / MMKV / SAF) stays in Kotlin via [keyProvider];
 * Rust receives only the single track's encoded ekey and handles TEA unwrap,
 * QMC2 Map/RC4 decryption, and 15-byte `TENCENT_FLAC_TRAILER` stripping.
 */
class RustKggV5Decoder(
    private val keyProvider: KggKeyProvider,
    private val backend: RustCoreBackend = UniffiRustCoreBackend,
    private val cacheDir: File? = null,
    private val fallback: StreamingDecoder = KggV5Decoder(keyProvider),
) : StreamingDecoder {

    override val supportedExtensions: Set<String> = setOf(".kgg", ".kgg.flac")

    private fun lookupEncodedKey(encryptionKeyId: String): String =
        keyProvider.find(encryptionKeyId) ?: when (keyProvider.count()) {
            0 -> throw IllegalArgumentException(
                "No KGG keys imported; import KGMusicV3.db or kgg.key in Settings",
            )
            else -> throw IllegalArgumentException(
                "Missing KGG key for $encryptionKeyId; import a database or key file containing this ID",
            )
        }

    override fun decrypt(input: ByteArray): DecryptResult = tryRustOrFallback(
        backend = backend,
        rustCall = {
            val prefix = input.copyOf(minOf(input.size, KGG_PREFIX_SIZE))
            val hdr = backend.kggParseHeader(prefix)
            require(hdr.cryptoVersion == 5u) {
                "KGG crypto version ${hdr.cryptoVersion} belongs to the legacy decoder"
            }
            val encodedKey = lookupEncodedKey(hdr.encryptionKeyId)
            val out = backend.kggDecryptBuffer(input, encodedKey)
            DecryptResult(audio = out.audio, format = out.format)
        },
        fallbackCall = { fallback.decrypt(input) },
    )

    override fun decrypt(input: InputStream, output: OutputStream, bufferSize: Int): String {
        require(bufferSize > 0) { "KGG buffer size must be positive" }
        return tryRustOrFallback(
            backend = backend,
            rustCall = {
                withTempDir(cacheDir, "oc-rust-kgg-") { tmpDir ->
                    val inFile = File(tmpDir, "input.kgg")
                    val outDir = File(tmpDir, "out")
                    inFile.outputStream().use { input.copyTo(it, bufferSize) }
                    val prefix = inFile.inputStream().use { fis ->
                        val buf = ByteArray(KGG_PREFIX_SIZE)
                        var got = 0
                        while (got < buf.size) {
                            val n = fis.read(buf, got, buf.size - got)
                            if (n <= 0) break
                            got += n
                        }
                        if (got == buf.size) buf else buf.copyOf(got)
                    }
                    val hdr = backend.kggParseHeader(prefix)
                    require(hdr.cryptoVersion == 5u) {
                        "KGG crypto version ${hdr.cryptoVersion} belongs to the legacy decoder"
                    }
                    val encodedKey = lookupEncodedKey(hdr.encryptionKeyId)
                    val res = backend.kggDecryptFile(inFile.absolutePath, outDir.absolutePath, encodedKey)
                    streamFileTo(res.outputPath, output, bufferSize)
                    res.format
                }
            },
            fallbackCall = { fallback.decrypt(input, output, bufferSize) },
        )
    }

    companion object {
        private const val KGG_PREFIX_SIZE = 1024
    }
}

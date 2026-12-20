package com.openconverter.app.decoders

import com.openconverter.app.decoders.kgg.KggKeyProvider
import com.openconverter.app.decoders.kgg.KggV5Decoder

import java.io.File

/**
 * The default registry wired with all decoders. The engine resolves a file
 * to a [Decoder] by extension; missing extensions fall through to plaintext.
 *
 * Registered:
 *   .ncm                                   → NcmDecoder
 *   .uc                                    → UcDecoder (NetEase PC cache restore)
 *   .qmc* / .mflac* / .mgg* / .bkc* / .qrc → QmcDecoder (offline + optional musicex online ekey)
 *   .kgm / .kgma / .vpr                    → KgmDecoder
 *   .kgg / .kgg.flac                       → KggV5Decoder
 *   .kwm                                   → KwmDecoder
 */
object DefaultDecoders {
    fun registry(
        kggKeys: KggKeyProvider,
        qqKeyClient: QqMusicKeyClient? = null,
        cacheDir: File? = null,
    ): DecoderRegistry {
        val qmc: StreamingDecoder = if (qqKeyClient != null) {
            QmcDecoder.withMusicexResolver(cacheDir = cacheDir) { meta -> qqKeyClient.resolveEkey(meta) }
        } else {
            QmcDecoder
        }
        return DecoderRegistry(
            listOf(NcmDecoder, UcDecoder, qmc, KgmDecoder, KggV5Decoder(kggKeys), KwmDecoder),
        )
    }

    /**
     * Opt-in registry routing `.ncm`, QQ `.mflac*`/`.mgg*`, and `.kgg` v5 to
     * UniFFI Rust core adapters (falling back to Kotlin only when the native
     * library is unavailable). Legacy formats stay on Kotlin decoders.
     *
     * Note: [DecoderRegistry] keeps the last decoder registered per extension,
     * so `rustQmc` is listed after `qmc` to override only `.mflac*`/`.mgg*`.
     */
    fun registryWithRustCore(
        kggKeys: KggKeyProvider,
        qqKeyClient: QqMusicKeyClient? = null,
        cacheDir: File? = null,
        backend: RustCoreBackend = UniffiRustCoreBackend,
    ): DecoderRegistry {
        val resolver: ((MusicexMeta) -> String)? = qqKeyClient?.let { client -> { meta -> client.resolveEkey(meta) } }
        val qmc: StreamingDecoder = if (resolver != null) {
            QmcDecoder.withMusicexResolver(cacheDir = cacheDir, musicexResolver = resolver)
        } else {
            QmcDecoder
        }
        val rustNcm = RustNcmDecoder(backend = backend, cacheDir = cacheDir, fallback = NcmDecoder)
        val rustQmc = RustQmcDecoder(
            backend = backend,
            cacheDir = cacheDir,
            musicexResolver = resolver,
            fallback = qmc,
        )
        val rustKgg = RustKggV5Decoder(
            keyProvider = kggKeys,
            backend = backend,
            cacheDir = cacheDir,
            fallback = KggV5Decoder(kggKeys),
        )
        return DecoderRegistry(
            listOf(rustNcm, UcDecoder, qmc, rustQmc, KgmDecoder, rustKgg, KwmDecoder),
        )
    }
}

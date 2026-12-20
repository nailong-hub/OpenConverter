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
}

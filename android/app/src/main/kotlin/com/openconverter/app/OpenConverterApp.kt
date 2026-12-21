package com.openconverter.app

import android.app.Application
import com.openconverter.app.decoders.QqCookiePendingIngest
import com.openconverter.app.decoders.QqMusicCredentialStore
import com.openconverter.app.decoders.QqMusicKeyClient
import com.openconverter.app.decoders.kgg.KggKeyStore

class OpenConverterApp : Application() {
    val kggKeyStore: KggKeyStore by lazy { KggKeyStore(this) }
    val qqCredentialStore: QqMusicCredentialStore by lazy { QqMusicCredentialStore(this) }
    val qqKeyClient: QqMusicKeyClient by lazy { QqMusicKeyClient(qqCredentialStore) }

    override fun onCreate() {
        super.onCreate()
        if (BuildConfig.DEBUG) {
            QqCookiePendingIngest.ingestIfPresent(filesDir, qqCredentialStore)
        }
    }
}

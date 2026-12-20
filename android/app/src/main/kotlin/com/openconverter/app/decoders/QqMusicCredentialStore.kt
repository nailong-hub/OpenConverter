package com.openconverter.app.decoders

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

data class QqCredentials(
    val cookie: String,
    val guid: String,
    val uin: String,
)

interface QqCredentialPort {
    fun loadCredentials(): QqCredentials?
    fun saveCredentials(cookie: String, guid: String, uin: String): QqCredentials
    fun clearCredentials()
    fun getCachedEkey(fileMid: String): String?
    fun cacheEkey(fileMid: String, ekey: String)
    fun cachedEkeyCount(): Int
}

object QqCookieParser {
    fun extractUin(cookie: String): String {
        val patterns = listOf(
            Regex("""qqmusic_uin=o?(\d+)"""),
            Regex("""(?:^|;\s*)uin=o?(\d+)"""),
            Regex("""qm_hideuin=o?(\d+)"""),
            Regex("""uid=o?(\d+)"""),
            Regex("""ptui_loginuin=o?([^;]+)"""),
        )
        for (p in patterns) {
            val raw = p.find(cookie)?.groupValues?.get(1)?.trim().orEmpty()
            val cleaned = raw.removePrefix("o").trimStart('0')
            if (cleaned.isNotEmpty()) return cleaned
        }
        return ""
    }

    fun extractGuid(cookie: String): String {
        return Regex("""qqmusic_guid=([^;]+)""").find(cookie)?.groupValues?.get(1)?.trim()
            ?.takeIf { it.isNotEmpty() } ?: "10000"
    }

    fun maskCookie(cookie: String?): String {
        val c = cookie?.trim().orEmpty()
        if (c.isEmpty()) return ""
        val uin = extractUin(c)
        val uinHint = if (uin.length > 4) "****${uin.takeLast(4)}" else if (uin.isNotEmpty()) "****" else ""
        val head = c.take(8)
        return if (uinHint.isNotEmpty()) "$head… (UIN: $uinHint, ${c.length} chars)" else "$head… (${c.length} chars)"
    }
}

/**
 * Local-only encrypted credential + ekey cache store backed by Android Keystore
 * (AES-256-GCM). Credentials stay on device, are never logged, and only ever
 * sent directly to QQ Music's own endpoint when resolving user-owned musicex files.
 */
class QqMusicCredentialStore(
    private val context: Context,
) : QqCredentialPort {
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val ekeyFile = File(context.filesDir, EKEY_CACHE_FILE)

    @Volatile
    private var ekeyCache: MutableMap<String, String> = loadEkeyCache()

    override fun loadCredentials(): QqCredentials? {
        val enc = prefs.getString(KEY_CREDS, null) ?: return null
        return runCatching {
            val plain = decrypt(enc)
            val obj = JSONObject(plain)
            val cookie = obj.optString("cookie").trim()
            if (cookie.isEmpty()) return null
            QqCredentials(
                cookie = cookie,
                guid = obj.optString("guid").ifBlank { QqCookieParser.extractGuid(cookie) },
                uin = obj.optString("uin").ifBlank { QqCookieParser.extractUin(cookie) },
            )
        }.getOrNull()
    }

    override fun saveCredentials(cookie: String, guid: String, uin: String): QqCredentials {
        val cleanCookie = cookie.trim()
        require(cleanCookie.isNotEmpty()) { "Cookie 不能为空" }
        val resolvedGuid = guid.trim().ifBlank { QqCookieParser.extractGuid(cleanCookie) }
        val resolvedUin = uin.trim().ifBlank { QqCookieParser.extractUin(cleanCookie) }
        val json = JSONObject().apply {
            put("cookie", cleanCookie)
            put("guid", resolvedGuid)
            put("uin", resolvedUin)
        }.toString()
        prefs.edit().putString(KEY_CREDS, encrypt(json)).apply()
        return QqCredentials(cleanCookie, resolvedGuid, resolvedUin)
    }

    override fun clearCredentials() {
        prefs.edit().remove(KEY_CREDS).apply()
        synchronized(this) {
            ekeyCache.clear()
            if (ekeyFile.exists()) ekeyFile.delete()
        }
    }

    override fun getCachedEkey(fileMid: String): String? = synchronized(this) {
        ekeyCache[fileMid.trim()]
    }

    override fun cacheEkey(fileMid: String, ekey: String) {
        val k = fileMid.trim()
        val v = ekey.trim()
        if (k.isEmpty() || v.isEmpty()) return
        synchronized(this) {
            ekeyCache[k] = v
            runCatching {
                val obj = JSONObject()
                ekeyCache.forEach { (id, key) -> obj.put(id, key) }
                ekeyFile.writeText(encrypt(obj.toString()), Charsets.UTF_8)
            }
        }
    }

    override fun cachedEkeyCount(): Int = synchronized(this) { ekeyCache.size }

    private fun loadEkeyCache(): MutableMap<String, String> {
        if (!ekeyFile.exists()) return linkedMapOf()
        return runCatching {
            val obj = JSONObject(decrypt(ekeyFile.readText(Charsets.UTF_8)))
            val out = linkedMapOf<String, String>()
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val v = obj.optString(k)
                if (k.isNotBlank() && v.isNotBlank()) out[k] = v
            }
            out
        }.getOrDefault(linkedMapOf())
    }

    private fun secretKey(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    private fun encrypt(plain: String): String {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val iv = cipher.iv
        val ct = cipher.doFinal(plain.toByteArray(Charsets.UTF_8))
        return Base64.encodeToString(iv, Base64.NO_WRAP) + ":" + Base64.encodeToString(ct, Base64.NO_WRAP)
    }

    private fun decrypt(encoded: String): String {
        val sep = encoded.indexOf(':')
        require(sep > 0) { "Invalid encrypted blob" }
        val iv = Base64.decode(encoded.substring(0, sep), Base64.NO_WRAP)
        val ct = Base64.decode(encoded.substring(sep + 1), Base64.NO_WRAP)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, iv))
        return String(cipher.doFinal(ct), Charsets.UTF_8)
    }

    companion object {
        private const val PREFS_NAME = "oc_qq_secure"
        private const val KEY_CREDS = "qq_creds_v1"
        private const val KEY_ALIAS = "openconverter_qq_cred_key"
        private const val EKEY_CACHE_FILE = "qq_ekey_cache.enc"
    }
}

package com.openconverter.app.decoders

import java.io.File
import org.json.JSONObject

/**
 * Debug-only one-shot importer for a user-supplied pending QQ Music session file
 * placed in app-private `files/qq_cookie.pending` (e.g. via `adb shell run-as`).
 *
 * Security boundary:
 * - Always encrypts into [QqCredentialPort] (backed by Android Keystore AES-256-GCM).
 * - Never writes cookies, UINs, or GUIDs to logs or status output.
 * - Zero-wipes and deletes the pending file in `finally` regardless of outcome.
 */
object QqCookiePendingIngest {
    const val PENDING_FILE_NAME = "qq_cookie.pending"
    const val STATUS_FILE_NAME = "qq_cookie_import.status"

    fun parsePendingPayload(raw: String): QqCredentials? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null
        if (trimmed.startsWith("{")) {
            val obj = runCatching { JSONObject(trimmed) }.getOrNull() ?: return null
            val cookie = obj.optString("cookie").trim()
            if (cookie.isEmpty()) return null
            return QqCredentials(
                cookie = cookie,
                guid = obj.optString("guid").trim(),
                uin = obj.optString("uin").trim(),
            )
        }
        return QqCredentials(cookie = trimmed, guid = "", uin = "")
    }

    fun ingestIfPresent(filesDir: File, store: QqCredentialPort): Boolean {
        val pending = File(filesDir, PENDING_FILE_NAME)
        if (!pending.exists() || !pending.isFile) return false
        val statusFile = File(filesDir, STATUS_FILE_NAME)
        return try {
            val raw = pending.readText(Charsets.UTF_8)
            val parsed = parsePendingPayload(raw)
                ?: throw IllegalArgumentException("invalid_payload")
            val saved = store.saveCredentials(parsed.cookie, parsed.guid, parsed.uin)
            val status = JSONObject().apply {
                put("ok", true)
                put("hasUin", saved.uin.isNotBlank())
                put("hasGuid", saved.guid.isNotBlank())
                put("cookieLen", saved.cookie.length)
            }.toString()
            statusFile.writeText(status, Charsets.UTF_8)
            true
        } catch (e: Exception) {
            val status = JSONObject().apply {
                put("ok", false)
                put("error", e::class.java.simpleName)
            }.toString()
            runCatching { statusFile.writeText(status, Charsets.UTF_8) }
            false
        } finally {
            runCatching {
                val len = pending.length()
                if (len > 0L && len <= 1024L * 1024L) {
                    pending.writeBytes(ByteArray(len.toInt()))
                }
            }
            pending.delete()
        }
    }
}

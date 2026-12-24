package com.openconverter.app.ui.components

import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.openconverter.app.R
import com.openconverter.app.online.JvmOnlineHttpPort
import com.openconverter.app.online.OnlineUrlValidator
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.InputStream

enum class FileState { Pending, Running, Done, Failed, Cancelled }

@Composable
fun WaveArt(modifier: Modifier = Modifier) {
    val green = MaterialTheme.colorScheme.primary
    Canvas(modifier.clip(RoundedCornerShape(12.dp)).background(green.copy(alpha = .10f))) {
        listOf(.14f, .32f, .52f, .24f, .40f, .18f, .10f).forEachIndexed { i, height ->
            val x = size.width * (.2f + .1f * i)
            val dy = size.height * height / 2
            drawLine(green, Offset(x, center.y - dy), Offset(x, center.y + dy), size.width * .052f, StrokeCap.Round)
        }
    }
}

private fun readFully(input: InputStream, buf: ByteArray): Boolean {
    var offset = 0
    while (offset < buf.size) {
        val n = input.read(buf, offset, buf.size - offset)
        if (n < 0) return false
        offset += n
    }
    return true
}

private fun skipFully(input: InputStream, count: Int): Boolean {
    var remaining = count.toLong()
    val scratch = ByteArray(4096)
    while (remaining > 0L) {
        val n = input.read(scratch, 0, minOf(remaining, scratch.size.toLong()).toInt())
        if (n < 0) return false
        remaining -= n
    }
    return true
}

private fun readU32BE(bytes: ByteArray, offset: Int): Long =
    ((bytes[offset].toLong() and 0xFFL) shl 24) or
        ((bytes[offset + 1].toLong() and 0xFFL) shl 16) or
        ((bytes[offset + 2].toLong() and 0xFFL) shl 8) or
        (bytes[offset + 3].toLong() and 0xFFL)

/**
 * Fallback parser for FLAC `METADATA_BLOCK_PICTURE` (block type 6), used when
 * Android 10's `MediaMetadataRetriever` fails to surface embedded FLAC cover art.
 */
internal fun extractFlacPictureBytes(input: InputStream, maxBytes: Int = 4 * 1024 * 1024): ByteArray? {
    val magic = ByteArray(4)
    if (!readFully(input, magic)) return null
    if (magic[0] != 'f'.code.toByte() || magic[1] != 'L'.code.toByte() ||
        magic[2] != 'a'.code.toByte() || magic[3] != 'C'.code.toByte()
    ) return null

    val header = ByteArray(4)
    var blocks = 0
    while (blocks++ < 64) {
        if (!readFully(input, header)) return null
        val isLast = (header[0].toInt() and 0x80) != 0
        val blockType = header[0].toInt() and 0x7F
        val length = ((header[1].toInt() and 0xFF) shl 16) or
            ((header[2].toInt() and 0xFF) shl 8) or
            (header[3].toInt() and 0xFF)
        if (blockType == 6) {
            if (length <= 32 || length > maxBytes) {
                if (isLast || !skipFully(input, length)) return null
                continue
            }
            val block = ByteArray(length)
            if (!readFully(input, block)) return null
            var off = 4 // picture type
            if (off + 4 > block.size) return null
            val mimeLen = readU32BE(block, off); off += 4
            if (mimeLen < 0 || off + mimeLen + 4 > block.size) return null
            off += mimeLen.toInt()
            val descLen = readU32BE(block, off); off += 4
            if (descLen < 0 || off + descLen + 20 > block.size) return null
            off += descLen.toInt() + 16 // width, height, depth, colors
            val picLen = readU32BE(block, off); off += 4
            if (picLen <= 0 || picLen > maxBytes || off + picLen > block.size) return null
            return block.copyOfRange(off, off + picLen.toInt())
        }
        if (isLast) return null
        if (!skipFully(input, length)) return null
    }
    return null
}

internal class BoundedLruCache<K, V>(private val maxEntries: Int = 32) {
    private val map = object : LinkedHashMap<K, V>(maxEntries, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K, V>?): Boolean =
            size > maxEntries
    }

    @Synchronized
    fun get(key: K): V? = map[key]

    @Synchronized
    fun put(key: K, value: V) {
        if (maxEntries <= 0) return
        map[key] = value
    }

    @Synchronized
    fun size(): Int = map.size
}

internal object CoverCache {
    private val cache = BoundedLruCache<String, ImageBitmap>(maxEntries = 32)
    fun get(key: String): ImageBitmap? = cache.get(key)
    fun put(key: String, bitmap: ImageBitmap) = cache.put(key, bitmap)
}

internal fun formatDuration(seconds: Int): String {
    if (seconds <= 0) return ""
    val h = seconds / 3600
    val m = (seconds % 3600) / 60
    val s = seconds % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%02d:%02d".format(m, s)
}

internal fun computeSampleSize(width: Int, height: Int, maxDim: Int = 320): Int {
    if (width <= 0 || height <= 0 || maxDim <= 0) return 1
    var sample = 1
    val longest = maxOf(width, height)
    while (longest / sample > maxDim) sample *= 2
    return sample
}

@Composable
fun Cover(uri: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val cached = remember(uri) { if (uri.isNotBlank()) CoverCache.get(uri) else null }
    val art by produceState<ImageBitmap?>(cached, uri) {
        if (uri.isBlank()) {
            value = null
            return@produceState
        }
        val existing = CoverCache.get(uri)
        if (existing != null) {
            value = existing
            return@produceState
        }
        value = withContext(Dispatchers.IO) {
            try {
                val bytes = if (uri.startsWith("https://", ignoreCase = true)) {
                    if (!OnlineUrlValidator.isAllowedCoverUrl(uri)) return@withContext null
                    JvmOnlineHttpPort().getBytes(
                        url = uri,
                        headers = mapOf(
                            "User-Agent" to "OpenConverter-Android/${com.openconverter.app.BuildConfig.VERSION_NAME}",
                            "Referer" to "https://www.bilibili.com/",
                        ),
                        timeoutMs = 8_000,
                        maxBytes = OnlineUrlValidator.MAX_COVER_BYTES,
                        validateUrl = OnlineUrlValidator::validateCoverUrl,
                    )?.takeIf { OnlineUrlValidator.isValidImageHeader(it) } ?: return@withContext null
                } else if (uri.startsWith("http://", ignoreCase = true)) {
                    return@withContext null
                } else {
                    val parsed = Uri.parse(uri)
                    val reader = MediaMetadataRetriever()
                    try {
                        reader.setDataSource(context, parsed)
                        reader.embeddedPicture
                    } catch (_: Exception) {
                        null
                    } finally {
                        reader.release()
                    } ?: runCatching {
                        context.contentResolver.openInputStream(parsed)?.buffered()?.use {
                            extractFlacPictureBytes(it)
                        }
                    }.getOrNull() ?: return@withContext null
                }
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
                if (opts.outWidth <= 0 || opts.outHeight <= 0) return@withContext null
                opts.inSampleSize = computeSampleSize(opts.outWidth, opts.outHeight, 320)
                opts.inJustDecodeBounds = false
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)?.asImageBitmap()?.also {
                    CoverCache.put(uri, it)
                }
            } catch (_: Exception) { null }
        }
    }
    val square = modifier.size(48.dp).clip(RoundedCornerShape(10.dp))
    art?.let { Image(it, null, square, contentScale = ContentScale.Crop) } ?: WaveArt(square)
}

@Composable
fun FileCard(
    name: String, sizeBytes: Long, state: FileState, percent: Int, error: String?,
    artworkUri: String, onRemove: (() -> Unit)?, modifier: Modifier = Modifier,
    isOnline: Boolean = false, durationSec: Int? = null,
) {
    val colors = MaterialTheme.colorScheme
    Surface(
        modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        color = colors.surface,
        border = BorderStroke(1.dp, colors.outlineVariant.copy(alpha = 0.6f)),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Cover(artworkUri)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        if (isOnline) name else name.substringBeforeLast('.'),
                        style = MaterialTheme.typography.titleSmall,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val ext = when {
                            isOnline -> "BILIBILI"
                            name.endsWith(".kgg.flac", true) -> "KGG"
                            else -> name.substringAfterLast('.', "").uppercase()
                        }
                        if (ext.isNotEmpty()) Text(ext.take(8), Modifier.background(colors.surfaceVariant, RoundedCornerShape(5.dp))
                            .padding(horizontal = 6.dp, vertical = 2.dp), style = MaterialTheme.typography.labelSmall)
                        val metaLabel = if (isOnline && durationSec != null && durationSec > 0) {
                            formatDuration(durationSec)
                        } else {
                            formatBytes(sizeBytes)
                        }
                        if (metaLabel.isNotEmpty()) Text(metaLabel, color = colors.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                        Text(labelFor(state, percent), style = MaterialTheme.typography.labelMedium, color = colorFor(state))
                    }
                }
                if (onRemove != null) IconButton(onClick = onRemove) {
                    Icon(Icons.Rounded.Close, stringResource(R.string.queue_remove) + " " + name,
                        Modifier.size(19.dp), tint = colors.onSurfaceVariant)
                }
            }
            if (state == FileState.Running) LinearProgressIndicator(
                progress = { percent.coerceIn(0, 100) / 100f }, modifier = Modifier.fillMaxWidth(),
                color = colors.primary, trackColor = colors.surfaceVariant,
            )
            if (state == FileState.Failed && !error.isNullOrBlank()) {
                Text(error, style = MaterialTheme.typography.bodySmall, color = colors.error)
            }
        }
    }
}

@Composable
private fun labelFor(state: FileState, percent: Int) = when (state) {
    FileState.Pending -> stringResource(R.string.queue_pending)
    FileState.Running -> "$percent%"
    FileState.Done    -> stringResource(R.string.queue_done)
    FileState.Failed  -> stringResource(R.string.queue_failed)
    FileState.Cancelled -> stringResource(R.string.queue_cancelled)
}

@Composable
private fun colorFor(state: FileState) = when (state) {
    FileState.Done    -> MaterialTheme.colorScheme.primary
    FileState.Failed  -> MaterialTheme.colorScheme.error
    FileState.Running -> MaterialTheme.colorScheme.primary
    FileState.Pending, FileState.Cancelled -> MaterialTheme.colorScheme.onSurfaceVariant
}

package com.openconverter.app.ui.components

import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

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

@Composable
private fun Cover(uri: String) {
    val context = LocalContext.current
    val art by produceState<ImageBitmap?>(null, uri) {
        value = null
        value = withContext(Dispatchers.IO) {
            try {
                val reader = MediaMetadataRetriever()
                val bytes = try {
                    reader.setDataSource(context, Uri.parse(uri))
                    reader.embeddedPicture
                } finally { reader.release() } ?: return@withContext null
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
                while (maxOf(opts.outWidth, opts.outHeight) / opts.inSampleSize > 320) opts.inSampleSize *= 2
                opts.inJustDecodeBounds = false
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)?.asImageBitmap()
            } catch (_: Exception) { null }
        }
    }
    val square = Modifier.size(48.dp).clip(RoundedCornerShape(10.dp))
    art?.let { Image(it, null, square, contentScale = ContentScale.Crop) } ?: WaveArt(square)
}

@Composable
fun FileCard(
    name: String, sizeBytes: Long, state: FileState, percent: Int, error: String?,
    artworkUri: String, onRemove: (() -> Unit)?, modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    Surface(modifier.fillMaxWidth(), shape = RoundedCornerShape(14.dp), color = colors.surface) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Cover(artworkUri)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(name.substringBeforeLast('.'), style = MaterialTheme.typography.titleSmall,
                        maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val ext = if (name.endsWith(".kgg.flac", true)) "KGG" else name.substringAfterLast('.', "").uppercase()
                        if (ext.isNotEmpty()) Text(ext.take(8), Modifier.background(colors.surfaceVariant, RoundedCornerShape(5.dp))
                            .padding(horizontal = 6.dp, vertical = 2.dp), style = MaterialTheme.typography.labelSmall)
                        Text(formatBytes(sizeBytes), color = colors.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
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

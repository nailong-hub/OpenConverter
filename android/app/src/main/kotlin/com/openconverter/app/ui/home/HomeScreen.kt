package com.openconverter.app.ui.home

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.openconverter.app.R
import com.openconverter.app.saf.SafAdapter
import com.openconverter.app.ui.components.*

@Composable
fun HomeScreen(viewModel: HomeViewModel) {
    val state by viewModel.state.collectAsState()
    val ctx = LocalContext.current
    val colors = MaterialTheme.colorScheme
    val pickFiles = rememberLauncherForActivityResult(SafAdapter.openMultipleAudioFilesContract()) {
        if (it.isNotEmpty()) viewModel.setFiles(it)
    }
    val pickFolder = rememberLauncherForActivityResult(SafAdapter.openOutputFolderContract()) {
        if (it != null) viewModel.setOutputFolder(it)
    }
    val browse = { pickFiles.launch(viewModel.getLastFolderUri()) }
    val chooseFolder = { pickFolder.launch(state.outputFolderUri?.let(Uri::parse)) }
    val files = state.files
    val pending = files.any { it.state == FileState.Pending }
    val retry = files.any { it.state == FileState.Failed || it.state == FileState.Cancelled }
    val done = files.count { it.state == FileState.Done }
    val border = BorderStroke(1.dp, colors.outlineVariant.copy(alpha = 0.6f))
    Scaffold(
        containerColor = colors.background,
        contentWindowInsets = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top),
        bottomBar = {
            if (files.isNotEmpty()) {
                val full = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
                when {
                    state.running -> GreenCta(stringResource(R.string.cancel_conversion), viewModel::cancel, full)
                    !pending && !retry -> OutlinedButton(
                        onClick = viewModel::clearFiles,
                        modifier = full.height(48.dp),
                        shape = RoundedCornerShape(12.dp),
                    ) { Text(stringResource(R.string.clear_queue)) }
                    state.outputFolderUri == null -> GreenCta(stringResource(R.string.choose_destination), chooseFolder, full)
                    pending -> GreenCta(stringResource(R.string.home_start), { viewModel.start(ctx) }, full)
                    else -> GreenCta(stringResource(R.string.retry_failed), { viewModel.retryFailed(ctx) }, full)
                }
            }
        },
    ) { padding ->
        LazyColumn(
            Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                    val dark = colors.background.luminance() < .5f
                    Image(painterResource(if (dark) R.drawable.brand_wordmark else R.drawable.brand_wordmark_light),
                        stringResource(R.string.app_name), Modifier.height(25.dp).widthIn(max = 176.dp))
                    Spacer(Modifier.weight(1f))
                    if (files.isNotEmpty()) TextButton(onClick = browse, enabled = !state.running) {
                        Icon(Icons.Rounded.Add, null, Modifier.size(18.dp))
                        Text(stringResource(R.string.home_add))
                    }
                }
            }
            item {
                Surface(shape = RoundedCornerShape(18.dp), border = border, color = colors.surface) {
                    Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(stringResource(R.string.home_target_format), style = MaterialTheme.typography.titleSmall)
                            Spacer(Modifier.weight(1f))
                            if (state.bitrate == null) Text(stringResource(R.string.home_bitrate_lossless),
                                color = colors.primary, style = MaterialTheme.typography.labelMedium)
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            listOf("flac", "mp3", "wav", "m4a").forEach { fmt ->
                                FormatChip(fmt.uppercase(), fmt == state.targetFormat, { viewModel.setTargetFormat(fmt) },
                                    Modifier.weight(1f), enabled = !state.running)
                            }
                        }
                        if (state.bitrate != null) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text(stringResource(R.string.home_bitrate), style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
                                listOf("128k", "192k", "320k").forEach { rate ->
                                    FormatChip(rate, state.bitrate == rate, { viewModel.setBitrate(rate) }, Modifier.weight(1f), enabled = !state.running)
                                }
                            }
                        }
                        HorizontalDivider(color = colors.outline.copy(alpha = .18f))
                        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(enabled = !state.running, onClick = chooseFolder),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Icon(Icons.Rounded.FolderOpen, null, tint = colors.primary)
                            Column(Modifier.weight(1f)) {
                                Text(stringResource(R.string.home_pick_folder), style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
                                Text(state.outputFolderName ?: stringResource(R.string.choose_destination), style = MaterialTheme.typography.bodyMedium)
                            }
                            Icon(Icons.Rounded.ChevronRight, null, tint = colors.onSurfaceVariant)
                        }
                        state.folderError?.let { Text(it, color = colors.error, style = MaterialTheme.typography.bodySmall) }
                    }
                }
            }
            item {
                Row(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.queue_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.weight(1f))
                    if (files.isNotEmpty()) Text(stringResource(R.string.queue_summary, done, files.size),
                        color = colors.onSurfaceVariant, style = MaterialTheme.typography.labelMedium)
                }
            }
            if (files.isEmpty()) item {
                Surface(shape = RoundedCornerShape(18.dp), border = border, color = colors.surface) {
                    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(16.dp)) {
                        WaveArt(Modifier.size(68.dp))
                        Text("NCM  ·  MFLAC  ·  KGG  ·  MP3  ·  FLAC", style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
                        GreenCta(stringResource(R.string.home_pick_files), browse, Modifier.fillMaxWidth(), height = 48.dp)
                    }
                }
            }
            items(files, key = { it.uri }) { file ->
                val remove = { viewModel.removeFile(file.uri) }
                val card: @Composable () -> Unit = {
                    FileCard(
                        name = file.displayName,
                        sizeBytes = file.sizeBytes,
                        state = file.state,
                        percent = file.percent,
                        error = file.error,
                        artworkUri = file.outputUri ?: file.coverUrl.orEmpty().ifBlank { if (file.isOnline) "" else file.uri },
                        onRemove = if (state.running) null else ({ remove(); Unit }),
                        isOnline = file.isOnline,
                        durationSec = file.durationSec,
                    )
                }
                if (state.running) card() else SwipeRow(onRemove = remove, content = card)
            }
        }
    }
}

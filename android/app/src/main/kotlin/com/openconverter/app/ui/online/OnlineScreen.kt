package com.openconverter.app.ui.online

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.openconverter.app.R
import com.openconverter.app.saf.SafAdapter
import com.openconverter.app.ui.components.Cover
import com.openconverter.app.ui.components.FormatChip
import com.openconverter.app.ui.components.GreenCta
import com.openconverter.app.ui.components.formatDuration
import com.openconverter.app.ui.home.HomeViewModel

@Composable
fun OnlineScreen(
    onlineViewModel: OnlineViewModel,
    homeViewModel: HomeViewModel,
    onNavigateToConvert: () -> Unit,
) {
    val state by onlineViewModel.state.collectAsState()
    val homeState by homeViewModel.state.collectAsState()
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val focusManager = LocalFocusManager.current
    val colors = MaterialTheme.colorScheme
    val border = BorderStroke(1.dp, colors.outlineVariant.copy(alpha = 0.6f))
    var showPartDialog by remember { mutableStateOf(false) }

    val pickFolder = rememberLauncherForActivityResult(SafAdapter.openOutputFolderContract()) { uri ->
        if (uri != null) homeViewModel.setOutputFolder(uri)
    }
    val chooseFolder = { pickFolder.launch(homeState.outputFolderUri?.let(Uri::parse)) }

    Scaffold(
        containerColor = colors.background,
        contentWindowInsets = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top),
    ) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Row(
                    modifier = Modifier.fillMaxWidth().heightIn(min = 44.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        stringResource(R.string.online_title),
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.width(10.dp))
                    Text(
                        "Bilibili",
                        modifier = Modifier
                            .background(colors.primary.copy(alpha = 0.14f), RoundedCornerShape(6.dp))
                            .padding(horizontal = 8.dp, vertical = 3.dp),
                        color = colors.primary,
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }

            item {
                Surface(shape = RoundedCornerShape(18.dp), border = border, color = colors.surface) {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        OutlinedTextField(
                            value = state.urlInput,
                            onValueChange = onlineViewModel::updateUrl,
                            modifier = Modifier.fillMaxWidth(),
                            placeholder = {
                                Text(
                                    stringResource(R.string.online_url_hint),
                                    style = MaterialTheme.typography.bodyMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            keyboardOptions = KeyboardOptions(
                                keyboardType = KeyboardType.Uri,
                                imeAction = ImeAction.Done,
                            ),
                            keyboardActions = KeyboardActions(
                                onDone = {
                                    focusManager.clearFocus()
                                    if (!state.resolving) onlineViewModel.resolve()
                                },
                            ),
                            trailingIcon = {
                                if (state.urlInput.isEmpty()) {
                                    IconButton(
                                        onClick = {
                                            clipboard.getText()?.text?.trim()?.takeIf { it.isNotEmpty() }?.let {
                                                onlineViewModel.updateUrl(it)
                                            }
                                        },
                                    ) {
                                        Icon(
                                            Icons.Rounded.ContentPaste,
                                            contentDescription = stringResource(R.string.online_paste),
                                            tint = colors.onSurfaceVariant,
                                        )
                                    }
                                } else {
                                    IconButton(onClick = onlineViewModel::clear) {
                                        Icon(
                                            Icons.Rounded.Close,
                                            contentDescription = stringResource(R.string.online_clear),
                                            tint = colors.onSurfaceVariant,
                                        )
                                    }
                                }
                            },
                        )

                        Button(
                            onClick = {
                                focusManager.clearFocus()
                                onlineViewModel.resolve()
                            },
                            enabled = !state.resolving,
                            modifier = Modifier.fillMaxWidth().height(48.dp),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = colors.primary,
                                contentColor = colors.onPrimary,
                            ),
                        ) {
                            if (state.resolving) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(18.dp),
                                    strokeWidth = 2.dp,
                                    color = colors.onPrimary,
                                )
                                Spacer(Modifier.width(8.dp))
                                Text(stringResource(R.string.online_resolving))
                            } else {
                                Text(
                                    stringResource(R.string.online_resolve),
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }

                        Text(
                            stringResource(R.string.online_compliance_note),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.onSurfaceVariant,
                        )

                        state.error?.let { err ->
                            Text(
                                err,
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.error,
                            )
                        }
                        state.infoMessage?.let { msg ->
                            Text(
                                msg,
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.primary,
                            )
                        }
                    }
                }
            }

            state.resolved?.let { video ->
                val activePage = video.pages.firstOrNull { it.page == state.selectedPage } ?: video.pages.first()
                item {
                    Surface(shape = RoundedCornerShape(18.dp), border = border, color = colors.surface) {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Cover(video.coverUrl.orEmpty(), modifier = Modifier.size(64.dp))
                                Spacer(Modifier.width(12.dp))
                                Column(
                                    modifier = Modifier.weight(1f),
                                    verticalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Text(
                                        video.title,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Text(
                                            video.bvid,
                                            modifier = Modifier
                                                .background(colors.surfaceVariant, RoundedCornerShape(5.dp))
                                                .padding(horizontal = 6.dp, vertical = 2.dp),
                                            style = MaterialTheme.typography.labelSmall,
                                        )
                                        if (activePage.durationSec > 0) {
                                            Text(
                                                formatDuration(activePage.durationSec),
                                                color = colors.onSurfaceVariant,
                                                style = MaterialTheme.typography.labelSmall,
                                            )
                                        }
                                        if (video.pages.size > 1) {
                                            Text(
                                                stringResource(R.string.online_parts_count, video.pages.size),
                                                color = colors.primary,
                                                style = MaterialTheme.typography.labelSmall,
                                            )
                                        }
                                    }
                                    if (video.owner.isNotBlank()) {
                                        Text(
                                            video.owner,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = colors.onSurfaceVariant,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }

                            if (video.pages.size > 1) {
                                HorizontalDivider(color = colors.outlineVariant.copy(alpha = 0.5f))
                                if (video.pages.size <= 6) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        video.pages.forEach { p ->
                                            val selected = p.page == activePage.page
                                            Row(
                                                modifier = Modifier
                                                    .fillMaxWidth()
                                                    .background(
                                                        if (selected) colors.primary.copy(alpha = 0.12f) else colors.background,
                                                        RoundedCornerShape(10.dp),
                                                    )
                                                    .clickable { onlineViewModel.selectPage(p.page) }
                                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                                                verticalAlignment = Alignment.CenterVertically,
                                            ) {
                                                Text(
                                                    "P${p.page} · ${p.part.ifBlank { video.title }}",
                                                    modifier = Modifier.weight(1f),
                                                    style = MaterialTheme.typography.bodySmall,
                                                    color = if (selected) colors.primary else colors.onSurface,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                                if (p.durationSec > 0) {
                                                    Spacer(Modifier.width(8.dp))
                                                    Text(
                                                        formatDuration(p.durationSec),
                                                        style = MaterialTheme.typography.labelSmall,
                                                        color = colors.onSurfaceVariant,
                                                    )
                                                }
                                                if (selected) {
                                                    Spacer(Modifier.width(6.dp))
                                                    Icon(
                                                        Icons.Rounded.Check,
                                                        contentDescription = null,
                                                        modifier = Modifier.size(16.dp),
                                                        tint = colors.primary,
                                                    )
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .heightIn(min = 44.dp)
                                            .clickable { showPartDialog = true },
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(
                                                stringResource(R.string.online_select_part),
                                                style = MaterialTheme.typography.labelMedium,
                                                color = colors.onSurfaceVariant,
                                            )
                                            Text(
                                                "P${activePage.page} · ${activePage.part.ifBlank { video.title }}",
                                                style = MaterialTheme.typography.bodyMedium,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                        Icon(
                                            Icons.Rounded.ChevronRight,
                                            contentDescription = null,
                                            tint = colors.onSurfaceVariant,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                item {
                    Surface(shape = RoundedCornerShape(18.dp), border = border, color = colors.surface) {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(stringResource(R.string.home_target_format), style = MaterialTheme.typography.titleSmall)
                                Spacer(Modifier.weight(1f))
                                if (homeState.bitrate == null) {
                                    Text(
                                        stringResource(R.string.home_bitrate_lossless),
                                        color = colors.primary,
                                        style = MaterialTheme.typography.labelMedium,
                                    )
                                }
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                listOf("flac", "mp3", "wav", "m4a").forEach { fmt ->
                                    FormatChip(
                                        fmt.uppercase(),
                                        fmt == homeState.targetFormat,
                                        { homeViewModel.setTargetFormat(fmt) },
                                        Modifier.weight(1f),
                                        enabled = !homeState.running,
                                    )
                                }
                            }
                            if (homeState.bitrate != null) {
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        stringResource(R.string.home_bitrate),
                                        style = MaterialTheme.typography.labelMedium,
                                        color = colors.onSurfaceVariant,
                                    )
                                    listOf("128k", "192k", "320k").forEach { rate ->
                                        FormatChip(
                                            rate,
                                            homeState.bitrate == rate,
                                            { homeViewModel.setBitrate(rate) },
                                            Modifier.weight(1f),
                                            enabled = !homeState.running,
                                        )
                                    }
                                }
                            }
                            HorizontalDivider(color = colors.outline.copy(alpha = 0.18f))
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 48.dp)
                                    .clickable(enabled = !homeState.running, onClick = chooseFolder),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                Icon(Icons.Rounded.FolderOpen, null, tint = colors.primary)
                                Column(Modifier.weight(1f)) {
                                    Text(
                                        stringResource(R.string.home_pick_folder),
                                        style = MaterialTheme.typography.labelMedium,
                                        color = colors.onSurfaceVariant,
                                    )
                                    Text(
                                        homeState.outputFolderName ?: stringResource(R.string.choose_destination),
                                        style = MaterialTheme.typography.bodyMedium,
                                    )
                                }
                                Icon(Icons.Rounded.ChevronRight, null, tint = colors.onSurfaceVariant)
                            }
                            homeState.folderError?.let {
                                Text(it, color = colors.error, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }

                item {
                    val pageUrl = video.pageCanonicalUrl(activePage.page)
                    val displayStem = video.suggestedStem(activePage.page)
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (homeState.running) {
                            Text(
                                stringResource(R.string.online_queue_running),
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.onSurfaceVariant,
                            )
                            GreenCta(
                                stringResource(R.string.online_view_queue),
                                onNavigateToConvert,
                                Modifier.fillMaxWidth(),
                            )
                        } else {
                            if (homeState.outputFolderUri == null || homeState.folderError != null) {
                                GreenCta(
                                    stringResource(R.string.choose_destination),
                                    chooseFolder,
                                    Modifier.fillMaxWidth(),
                                )
                            } else {
                                GreenCta(
                                    stringResource(R.string.online_download_and_convert),
                                    {
                                        if (homeViewModel.startOnlineNow(
                                                context = context,
                                                canonicalUrl = pageUrl,
                                                displayName = displayStem,
                                                durationSec = activePage.durationSec.takeIf { it > 0 },
                                                coverUrl = video.coverUrl,
                                            )
                                        ) {
                                            onNavigateToConvert()
                                        }
                                    },
                                    Modifier.fillMaxWidth(),
                                )
                            }
                            OutlinedButton(
                                onClick = {
                                    if (homeViewModel.addOnlineEntry(
                                            canonicalUrl = pageUrl,
                                            displayName = displayStem,
                                            durationSec = activePage.durationSec.takeIf { it > 0 },
                                            coverUrl = video.coverUrl,
                                        )
                                    ) {
                                        onlineViewModel.showInfo(
                                            context.getString(
                                                R.string.online_added_to_queue,
                                                homeViewModel.state.value.files.size,
                                            ),
                                        )
                                    }
                                },
                                modifier = Modifier.fillMaxWidth().height(48.dp),
                                shape = RoundedCornerShape(12.dp),
                            ) {
                                Text(stringResource(R.string.online_add_to_queue))
                            }
                        }
                    }
                }
            }
        }
    }

    val resolvedForDialog = state.resolved
    if (showPartDialog && resolvedForDialog != null) {
        AlertDialog(
            onDismissRequest = { showPartDialog = false },
            title = {
                Text(
                    "${stringResource(R.string.online_select_part)}（${stringResource(R.string.online_parts_count, resolvedForDialog.pages.size)}）",
                    style = MaterialTheme.typography.titleMedium,
                )
            },
            text = {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 360.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    items(resolvedForDialog.pages, key = { it.page }) { p ->
                        val selected = p.page == state.selectedPage
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(
                                    if (selected) colors.primary.copy(alpha = 0.12f) else colors.surface,
                                    RoundedCornerShape(8.dp),
                                )
                                .clickable {
                                    onlineViewModel.selectPage(p.page)
                                    showPartDialog = false
                                }
                                .padding(horizontal = 10.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                "P${p.page} · ${p.part.ifBlank { resolvedForDialog.title }}",
                                modifier = Modifier.weight(1f),
                                style = MaterialTheme.typography.bodySmall,
                                color = if (selected) colors.primary else colors.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (p.durationSec > 0) {
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    formatDuration(p.durationSec),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = colors.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showPartDialog = false }) {
                    Text(stringResource(R.string.cancel_action))
                }
            },
        )
    }
}

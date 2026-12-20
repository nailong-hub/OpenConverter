package com.openconverter.app.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.openconverter.app.BuildConfig
import com.openconverter.app.decoders.kgg.KggImportResult
import com.openconverter.app.decoders.kgg.KggImportState
import com.openconverter.app.decoders.kgg.KggKeyImporter
import com.openconverter.app.decoders.kgg.KggKeyStore
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class SettingsUiState(
    val versionName: String = BuildConfig.VERSION_NAME,
    val versionCode: Int = BuildConfig.VERSION_CODE,
    val supportedInputs: List<String> = listOf(
        ".ncm (网易云)", ".qmc0/.qmc3/.qmcflac/.qmcogg (QQ音乐 v1)",
        ".kgm/.kgma/.vpr/.kgg (酷狗)", ".kwm (酷我)",
        ".mp3/.flac/.wav/.m4a/.aac/.ogg/.opus (明文)",
    ),
    val supportedOutputs: List<String> = listOf("MP3", "FLAC", "WAV", "M4A (AAC)", "OGG (Vorbis)"),
    val deferred: String = "QMCv2 (.mflac/.mgg/.bkc) — v2 (需 ekey)",
    val githubUrl: String = "https://github.com/nowa277/OpenConverter",
    val issuesUrl: String = "https://github.com/nowa277/OpenConverter/issues/new",
    val license: String = "Apache-2.0",
    val kggKeyCount: Int = 0,
    val kggImporting: Boolean = false,
    val kggLastResult: KggImportResult? = null,
    val kggImportError: String? = null,
    val autoSyncKugou: Boolean = true,
    val isRootDetected: Boolean = false,
) {
    companion object {
        const val REPO_URL = "https://github.com/nowa277/OpenConverter"
        const val ISSUES_URL = "https://github.com/nowa277/OpenConverter/issues/new"
    }
}

class SettingsViewModel(
    private val store: KggKeyStore,
    keyState: StateFlow<KggImportState>,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    val state: StateFlow<SettingsUiState> = keyState
        .map(::toUiState)
        .stateIn(viewModelScope, SharingStarted.Eagerly, toUiState(keyState.value))

    fun importKggKeys(uri: String) {
        viewModelScope.launch(ioDispatcher) {
            runCatching { store.import(uri) }
        }
    }

    fun autoSyncKuGouSilently() {
        viewModelScope.launch(ioDispatcher) {
            runCatching {
                val keys = com.openconverter.app.decoders.kgg.KugouKeySyncManager.syncKeys()
                if (keys.isNotEmpty()) {
                    store.mergeKeys(keys)
                }
            }
        }
    }

    fun syncFromKugou(onRequestShizukuPermission: () -> Unit) {
        viewModelScope.launch(ioDispatcher) {
            try {
                val keys = com.openconverter.app.decoders.kgg.KugouKeySyncManager.syncKeys()
                store.mergeKeys(keys)
            } catch (e: Exception) {
                if (e.message == "SHIZUKU_PERMISSION_REQUIRED") {
                    kotlinx.coroutines.withContext(Dispatchers.Main) {
                        onRequestShizukuPermission()
                    }
                } else {
                    val msg = when (e.message) {
                        "ROOT_DENIED_OR_TIMEOUT" -> "Root 授权等待超时或被拒绝：请在 Magisk / KernelSU / APatch 中授予 OpenConverter Root 权限后重试，或改用文件导入"
                        "ROOT_KEYS_EMPTY_PLAY_FIRST" -> "已通过 Root 找到酷狗密钥文件，但未解析出有效密钥：请先在酷狗中完整播放一次目标歌曲，再点同步"
                        "ROOT_OK_NO_KEY_FILE" -> "已获得 Root 权限，但未在常见路径找到酷狗密钥文件（可能为分身/新版本路径）：请先播放目标歌曲，或手动导入 KGMusicV3.db / mggkey 文件"
                        "SHIZUKU_PERMISSION_REQUIRED" -> "请在 Shizuku 中授予 OpenConverter 访问权限"
                        "NO_ROOT_OR_PUBLIC_KEY" -> "未检测到 Root 权限（su）且公共目录未找到密钥文件：免 Root 用户可将 KGMusicV3.db / kgg.key 通过「导入」按钮选取"
                        "NO_PERMISSION_OR_KEYS" -> "未能从酷狗获取到密钥：请先在酷狗中播放一次目标歌曲后再试，或手动导入密钥文件"
                        else -> com.openconverter.app.engine.ErrorClassifier.classify(e).message
                    }
                    store.notifyFailed(msg)
                }
            }
        }
    }

    class Factory(private val store: KggKeyStore) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            require(modelClass.isAssignableFrom(SettingsViewModel::class.java))
            return SettingsViewModel(store, store.state) as T
        }
    }

    companion object {
        private fun toUiState(state: KggImportState): SettingsUiState {
            // Avoid blocking UI state mapping with a 12s su prompt; probe is cached once granted.
            val rootDetected = false
            return when (state) {
                is KggImportState.Ready -> SettingsUiState(
                    kggKeyCount = state.total,
                    kggLastResult = state.lastResult,
                    isRootDetected = rootDetected,
                )
                KggImportState.Importing -> SettingsUiState(
                    kggImporting = true,
                    isRootDetected = rootDetected,
                )
                is KggImportState.Failed -> SettingsUiState(
                    kggKeyCount = state.total,
                    kggImportError = state.message,
                    isRootDetected = rootDetected,
                )
            }
        }
    }
}

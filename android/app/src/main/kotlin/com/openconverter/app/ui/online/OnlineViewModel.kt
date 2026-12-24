package com.openconverter.app.ui.online

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.openconverter.app.BuildConfig
import com.openconverter.app.engine.ErrorClassifier
import com.openconverter.app.online.BilibiliAudioClient
import com.openconverter.app.online.ResolvedBilibiliVideo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class OnlineUiState(
    val urlInput: String = "",
    val resolving: Boolean = false,
    val resolved: ResolvedBilibiliVideo? = null,
    val selectedPage: Int = 1,
    val error: String? = null,
    val infoMessage: String? = null,
)

class OnlineViewModel(app: Application) : AndroidViewModel(app) {
    private val client = BilibiliAudioClient(
        userAgent = "OpenConverter-Android/${BuildConfig.VERSION_NAME}",
    )
    private var resolveJob: Job? = null

    private val _state = MutableStateFlow(OnlineUiState())
    val state: StateFlow<OnlineUiState> = _state.asStateFlow()

    fun updateUrl(text: String) {
        _state.update { it.copy(urlInput = text, error = null, infoMessage = null) }
    }

    fun clear() {
        resolveJob?.cancel()
        _state.value = OnlineUiState()
    }

    fun selectPage(page: Int) {
        _state.update { st ->
            val video = st.resolved ?: return@update st
            if (video.pages.none { it.page == page }) return@update st
            st.copy(selectedPage = page, infoMessage = null, error = null)
        }
    }

    fun showInfo(message: String) {
        _state.update { it.copy(infoMessage = message, error = null) }
    }

    fun clearInfo() {
        _state.update { it.copy(infoMessage = null) }
    }

    fun resolve() {
        val raw = _state.value.urlInput.trim()
        resolveJob?.cancel()
        _state.update { it.copy(resolving = true, resolved = null, error = null, infoMessage = null) }
        resolveJob = viewModelScope.launch {
            try {
                val video = client.resolve(raw)
                _state.update {
                    it.copy(
                        resolving = false,
                        resolved = video,
                        selectedPage = video.selectedPage,
                        error = null,
                    )
                }
            } catch (ce: CancellationException) {
                throw ce
            } catch (t: Exception) {
                val classified = ErrorClassifier.classify(t)
                _state.update {
                    it.copy(
                        resolving = false,
                        resolved = null,
                        error = classified.message,
                    )
                }
            }
        }
    }
}

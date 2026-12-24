package com.openconverter.app.online

enum class OnlineErrorCode {
    UNSUPPORTED_URL,
    PLATFORM_UNSUPPORTED,
    PLAYLIST_NOT_SUPPORTED,
    LIVE_NOT_SUPPORTED,
    PRIVATE_OR_PAID,
    RATE_LIMITED,
    DURATION_EXCEEDED,
    SIZE_EXCEEDED,
    INVALID_MEDIA,
    NO_AUDIO_STREAM,
    NETWORK_ERROR,
    HTTP_ERROR,
    CANCELLED,
}

class OnlineAudioException(
    val code: OnlineErrorCode,
    override val message: String,
    cause: Throwable? = null,
) : Exception(message, cause)

data class CanonicalBilibiliUrl(
    val bvid: String,
    val page: Int,
    val canonicalUrl: String,
)

data class BilibiliPage(
    val page: Int,
    val cid: Long,
    val part: String,
    val durationSec: Int,
)

data class ResolvedBilibiliVideo(
    val bvid: String,
    val canonicalUrl: String,
    val title: String,
    val owner: String,
    val coverUrl: String?,
    val selectedPage: Int,
    val pages: List<BilibiliPage>,
) {
    fun currentPage(): BilibiliPage =
        pages.firstOrNull { it.page == selectedPage } ?: pages.first()

    fun suggestedStem(page: Int = selectedPage): String {
        val pageInfo = pages.firstOrNull { it.page == page }
        return OnlineUrlValidator.sanitizeStem(
            title = title,
            part = pageInfo?.part,
            totalPages = pages.size,
            page = page,
            fallbackBvid = bvid,
        )
    }

    fun pageCanonicalUrl(page: Int): String =
        if (page <= 1) "https://www.bilibili.com/video/$bvid"
        else "https://www.bilibili.com/video/$bvid?p=$page"
}

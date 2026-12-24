package com.openconverter.app.online

import com.openconverter.app.engine.OnlineAudioDownloaderPort
import com.openconverter.app.engine.OnlineDownloadedAudio
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException

class BilibiliAudioClient(
    private val http: OnlineHttpPort = JvmOnlineHttpPort(),
    private val userAgent: String = "OpenConverter-Android/1.4.9",
    private val timeoutMs: Int = 20_000,
) : OnlineAudioDownloaderPort {

    suspend fun resolve(rawUrl: String): ResolvedBilibiliVideo = withContext(Dispatchers.IO) {
        val canonical = OnlineUrlValidator.parseAndValidateBilibiliUrl(rawUrl)
        val apiUrl = "https://api.bilibili.com/x/web-interface/view?bvid=${canonical.bvid}"
        val resp = try {
            http.getText(
                url = apiUrl,
                headers = mapOf("User-Agent" to userAgent, "Accept" to "application/json"),
                timeoutMs = timeoutMs,
                maxBytes = MAX_JSON_BYTES,
                validateUrl = OnlineUrlValidator::validateApiUrl,
            )
        } catch (ce: CancellationException) {
            throw ce
        } catch (oe: OnlineAudioException) {
            throw oe
        } catch (io: IOException) {
            throw OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "连接 Bilibili 接口失败或超时", io)
        }

        checkHttpStatus(resp.code, "视频信息")
        val json = runCatching { JSONObject(resp.body) }.getOrNull()
            ?: throw OnlineAudioException(OnlineErrorCode.INVALID_MEDIA, "Bilibili 返回了无效的视频信息")
        val apiCode = json.optInt("code", -1)
        when (apiCode) {
            0 -> Unit
            -412 -> throw OnlineAudioException(OnlineErrorCode.RATE_LIMITED, "触发 Bilibili 风控限流（-412），请稍后再试")
            -404, 62002, 62004 -> throw OnlineAudioException(OnlineErrorCode.PRIVATE_OR_PAID, "视频不存在、已删除或仅限登录可见")
            -403 -> throw OnlineAudioException(OnlineErrorCode.PRIVATE_OR_PAID, "视频需要登录或权限访问，游客模式无法提取")
            else -> throw OnlineAudioException(
                OnlineErrorCode.HTTP_ERROR,
                "Bilibili 接口返回异常（code=$apiCode）",
            )
        }

        val data = json.optJSONObject("data")
            ?: throw OnlineAudioException(OnlineErrorCode.INVALID_MEDIA, "Bilibili 视频信息缺少 data 字段")
        val rights = data.optJSONObject("rights")
        if (rights != null && (rights.optInt("pay", 0) == 1 || rights.optInt("ugc_pay", 0) == 1)) {
            throw OnlineAudioException(OnlineErrorCode.PRIVATE_OR_PAID, "暂不支持付费或充电专属视频")
        }

        val title = data.optString("title", canonical.bvid).trim().ifEmpty { canonical.bvid }
        val owner = data.optJSONObject("owner")?.optString("name", "")?.trim().orEmpty()
        val coverUrl = OnlineUrlValidator.normalizeCoverUrl(data.optString("pic", ""))
        val pagesArr = data.optJSONArray("pages")
        val pages = mutableListOf<BilibiliPage>()
        if (pagesArr != null) {
            for (i in 0 until pagesArr.length()) {
                val p = pagesArr.optJSONObject(i) ?: continue
                val cid = p.optLong("cid", 0L)
                val pageNum = p.optInt("page", i + 1)
                if (cid <= 0L || pageNum <= 0) continue
                val part = p.optString("part", "").trim()
                val dur = p.optInt("duration", 0).coerceAtLeast(0)
                pages += BilibiliPage(page = pageNum, cid = cid, part = part, durationSec = dur)
            }
        }
        if (pages.isEmpty()) {
            val fallbackCid = data.optLong("cid", 0L)
            if (fallbackCid <= 0L) {
                throw OnlineAudioException(OnlineErrorCode.NO_AUDIO_STREAM, "视频缺少可用的分P信息（cid）")
            }
            pages += BilibiliPage(
                page = 1,
                cid = fallbackCid,
                part = "",
                durationSec = data.optInt("duration", 0).coerceAtLeast(0),
            )
        }
        val selected = pages.firstOrNull { it.page == canonical.page }
            ?: throw OnlineAudioException(
                OnlineErrorCode.UNSUPPORTED_URL,
                "未找到分P P${canonical.page}（该视频共 ${pages.size} P）",
            )
        if (selected.durationSec > OnlineUrlValidator.MAX_DURATION_SECS) {
            throw OnlineAudioException(
                OnlineErrorCode.DURATION_EXCEEDED,
                "单视频时长超过允许上限（6 小时）",
            )
        }

        ResolvedBilibiliVideo(
            bvid = canonical.bvid,
            canonicalUrl = canonical.canonicalUrl,
            title = title,
            owner = owner,
            coverUrl = coverUrl,
            selectedPage = selected.page,
            pages = pages,
        )
    }

    override suspend fun downloadToCache(
        url: String,
        allocateCachePath: (suffix: String) -> String,
        onProgress: (percent: Int) -> Unit,
    ): OnlineDownloadedAudio = withContext(Dispatchers.IO) {
        val ctx = currentCoroutineContext()
        val video = resolve(url)
        val page = video.currentPage()
        val playUrl = "https://api.bilibili.com/x/player/playurl?bvid=${video.bvid}&cid=${page.cid}&fnval=16"
        val playResp = try {
            http.getText(
                url = playUrl,
                headers = mapOf(
                    "User-Agent" to userAgent,
                    "Referer" to "https://www.bilibili.com/video/${video.bvid}",
                    "Accept" to "application/json",
                ),
                timeoutMs = timeoutMs,
                maxBytes = MAX_JSON_BYTES,
                validateUrl = OnlineUrlValidator::validateApiUrl,
            )
        } catch (ce: CancellationException) {
            throw ce
        } catch (oe: OnlineAudioException) {
            throw oe
        } catch (io: IOException) {
            throw OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "获取音频流地址失败或超时", io)
        }

        checkHttpStatus(playResp.code, "播放地址")
        val playJson = runCatching { JSONObject(playResp.body) }.getOrNull()
            ?: throw OnlineAudioException(OnlineErrorCode.INVALID_MEDIA, "Bilibili 返回了无效的播放信息")
        when (val apiCode = playJson.optInt("code", -1)) {
            0 -> Unit
            -412 -> throw OnlineAudioException(OnlineErrorCode.RATE_LIMITED, "触发 Bilibili 风控限流（-412），请稍后再试")
            -403, -10403 -> throw OnlineAudioException(OnlineErrorCode.PRIVATE_OR_PAID, "该视频需要登录或大会员权限，游客模式无法提取")
            else -> throw OnlineAudioException(OnlineErrorCode.NO_AUDIO_STREAM, "获取音频流失败（code=$apiCode）")
        }

        val candidates = extractAudioCandidates(playJson)
        if (candidates.isEmpty()) {
            throw OnlineAudioException(OnlineErrorCode.NO_AUDIO_STREAM, "未找到可用的直连 HTTP 音频流")
        }

        val rawPath = allocateCachePath("raw")
        val rawFile = File(rawPath)
        var lastError: Exception? = null
        var downloadedMime: String? = null
        var succeeded = false

        for (candidate in candidates) {
            if (!ctx.isActive) throw CancellationException("Cancelled before download")
            try {
                rawFile.delete()
                val res = http.downloadToFile(
                    url = candidate.url,
                    headers = mapOf(
                        "User-Agent" to userAgent,
                        "Referer" to "https://www.bilibili.com/",
                    ),
                    dest = rawFile,
                    timeoutMs = timeoutMs,
                    maxBytes = OnlineUrlValidator.MAX_DOWNLOAD_BYTES,
                    validateUrl = OnlineUrlValidator::validateCdnAudioUrl,
                    isCancelled = { !ctx.isActive },
                    onProgress = { dl, total ->
                        if (total > 0L) {
                            onProgress(((dl * 100L) / total).toInt().coerceIn(0, 100))
                        }
                    },
                )
                if (res.code == 412 || res.code == 429) {
                    rawFile.delete()
                    throw OnlineAudioException(
                        OnlineErrorCode.RATE_LIMITED,
                        "触发 Bilibili CDN 限流（HTTP ${res.code}），请稍后再试",
                    )
                }
                if (res.code !in 200..299 || res.bytesWritten <= 0L) {
                    rawFile.delete()
                    lastError = OnlineAudioException(
                        OnlineErrorCode.HTTP_ERROR,
                        "音频流下载失败（HTTP ${res.code}）",
                    )
                    continue
                }
                downloadedMime = candidate.mimeType ?: res.contentType
                succeeded = true
                break
            } catch (ce: CancellationException) {
                rawFile.delete()
                throw ce
            } catch (oe: OnlineAudioException) {
                rawFile.delete()
                if (oe.code == OnlineErrorCode.SIZE_EXCEEDED || oe.code == OnlineErrorCode.RATE_LIMITED) {
                    throw oe
                }
                lastError = oe
            } catch (io: IOException) {
                rawFile.delete()
                lastError = OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "音频流下载中断或超时", io)
            }
        }

        if (!succeeded || !rawFile.isFile || rawFile.length() <= 0L) {
            rawFile.delete()
            throw lastError ?: OnlineAudioException(OnlineErrorCode.NETWORK_ERROR, "所有音频 CDN 节点均下载失败")
        }

        val header = rawFile.inputStream().use { inp ->
            val buf = ByteArray(32)
            val n = inp.read(buf)
            if (n > 0) buf.copyOf(n) else ByteArray(0)
        }
        val detectedExt = OnlineUrlValidator.detectAudioFormatExt(header, downloadedMime)
        if (detectedExt == null) {
            rawFile.delete()
            throw OnlineAudioException(
                OnlineErrorCode.INVALID_MEDIA,
                "下载到的内容不是有效音频流，可能触发风控或链接已失效",
            )
        }

        val finalPath = allocateCachePath(detectedExt)
        val finalFile = File(finalPath)
        val activePath = if (finalPath != rawPath) {
            finalFile.delete()
            if (rawFile.renameTo(finalFile)) finalPath else rawPath
        } else {
            rawPath
        }

        onProgress(100)
        val coverBytes = fetchCoverBestEffort(video.coverUrl)
        val tags = buildMap {
            put("title", video.suggestedStem(page.page))
            if (video.owner.isNotBlank()) put("artist", video.owner)
        }
        OnlineDownloadedAudio(
            cachePath = activePath,
            formatExt = detectedExt,
            tags = tags,
            coverBytes = coverBytes,
        )
    }

    private fun checkHttpStatus(code: Int, stage: String) {
        when (code) {
            in 200..299 -> Unit
            412, 429 -> throw OnlineAudioException(
                OnlineErrorCode.RATE_LIMITED,
                "触发 Bilibili 风控限流（HTTP $code），请稍后重试",
            )
            403, 404 -> throw OnlineAudioException(
                OnlineErrorCode.PRIVATE_OR_PAID,
                "无法访问$stage（HTTP $code），可能已失效或需要登录",
            )
            else -> throw OnlineAudioException(
                OnlineErrorCode.HTTP_ERROR,
                "请求$stage 失败（HTTP $code）",
            )
        }
    }

    private data class AudioCandidate(val url: String, val mimeType: String?, val score: Int)

    private fun extractAudioCandidates(playJson: JSONObject): List<AudioCandidate> {
        val data = playJson.optJSONObject("data") ?: return emptyList()
        val tracks = mutableListOf<Triple<Int, String?, List<String>>>()

        val dashAudio = data.optJSONObject("dash")?.optJSONArray("audio")
        if (dashAudio != null) {
            for (i in 0 until dashAudio.length()) {
                val obj = dashAudio.optJSONObject(i) ?: continue
                val bandwidth = obj.optInt("bandwidth", 0)
                val mime = obj.optString("mimeType", obj.optString("mime_type", "")).ifBlank { null }
                val urls = mutableListOf<String>()
                val base = obj.optString("baseUrl", obj.optString("base_url", ""))
                if (base.isNotBlank()) urls += base
                val backup = obj.optJSONArray("backupUrl") ?: obj.optJSONArray("backup_url")
                if (backup != null) {
                    for (j in 0 until backup.length()) {
                        val b = backup.optString(j, "")
                        if (b.isNotBlank()) urls += b
                    }
                }
                if (urls.isNotEmpty()) tracks += Triple(bandwidth, mime, urls)
            }
        }

        if (tracks.isEmpty()) {
            val durl = data.optJSONArray("durl")
            if (durl != null) {
                for (i in 0 until durl.length()) {
                    val obj = durl.optJSONObject(i) ?: continue
                    val urls = mutableListOf<String>()
                    val base = obj.optString("url", "")
                    if (base.isNotBlank()) urls += base
                    val backup = obj.optJSONArray("backup_url")
                    if (backup != null) {
                        for (j in 0 until backup.length()) {
                            val b = backup.optString(j, "")
                            if (b.isNotBlank()) urls += b
                        }
                    }
                    if (urls.isNotEmpty()) tracks += Triple(1, null, urls)
                }
            }
        }

        val sortedTracks = tracks.sortedByDescending { it.first }
        val seen = LinkedHashSet<String>()
        val result = mutableListOf<AudioCandidate>()
        for ((bw, mime, urls) in sortedTracks) {
            val ordered = urls.sortedBy { candidateUrl ->
                val host = runCatching { OnlineUrlValidator.validateCdnAudioUrl(candidateUrl).host.lowercase() }.getOrNull()
                when {
                    host == null -> 3
                    host.endsWith(".bilivideo.com") -> 0
                    host.endsWith(".mcdn.bilivideo.cn") -> 1
                    else -> 2
                }
            }
            for (u in ordered) {
                if (!seen.add(u)) continue
                val valid = runCatching { OnlineUrlValidator.validateCdnAudioUrl(u) }.isSuccess
                if (!valid) continue
                val lowerPath = u.substringBefore('?').lowercase()
                if (lowerPath.endsWith(".m3u8") || lowerPath.endsWith(".mpd")) continue
                result += AudioCandidate(u, mime, bw)
            }
        }
        return result
    }

    private fun fetchCoverBestEffort(coverUrl: String?): ByteArray? {
        if (coverUrl.isNullOrBlank()) return null
        return try {
            val bytes = http.getBytes(
                url = coverUrl,
                headers = mapOf("User-Agent" to userAgent, "Referer" to "https://www.bilibili.com/"),
                timeoutMs = 8_000,
                maxBytes = OnlineUrlValidator.MAX_COVER_BYTES,
                validateUrl = OnlineUrlValidator::validateCoverUrl,
            ) ?: return null
            bytes.takeIf { OnlineUrlValidator.isValidImageHeader(it) }
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Exception) {
            null
        }
    }

    companion object {
        private const val MAX_JSON_BYTES = 4 * 1024 * 1024
    }
}

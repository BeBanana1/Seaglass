package dev.seaglass.mobile

import android.content.Context
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.LoadControl
import androidx.media3.exoplayer.source.MediaSource.MediaPeriodId
import androidx.media3.exoplayer.upstream.DefaultAllocator

/**
 * How far ahead `Playback`'s player loads: burst buffering (gitea#323), and only the start of a
 * track on a metered network until it has played for a while (#276).
 *
 * By default Media3 keeps 50 s ahead (minimum = maximum) and so downloads again drip by drip
 * throughout playback: the modem never sleeps. Here the player loads up to 5 minutes ahead in one
 * go, then asks for nothing more until it has dropped back to 1 minute. A current track fits in
 * one burst. The byte limit (13 MB by default, about 2 min of 16/44.1 FLAC) is raised so as not
 * to cut the burst short. In-memory buffer only, nothing on disk.
 *
 * A subclass, because `DefaultLoadControl`'s limits are final: ExoPlayer asks
 * `shouldContinueLoading` before each segment, so the answer can change during playback without
 * building the player again. Everything runs on the playback thread.
 */
@OptIn(UnstableApi::class)
internal class BurstLoadControl(context: Context) : DefaultLoadControl(
    /* allocator = */ DefaultAllocator(true, C.DEFAULT_BUFFER_SEGMENT_SIZE),
    // A Java constructor, so no named arguments: check their order when updating Media3. Each
    // limit comes twice, streaming then "local playback", with the same value: a DASH manifest
    // goes as a `data:` URL (`Playback.item`), which Media3 counts as local.
    /* minBufferMs = */ MIN_BUFFER_MS,
    /* minBufferForLocalPlaybackMs = */ MIN_BUFFER_MS,
    /* maxBufferMs = */ MAX_BUFFER_MS,
    /* maxBufferForLocalPlaybackMs = */ MAX_BUFFER_MS,
    // Playback start unchanged: Media3's default thresholds.
    /* bufferForPlaybackMs = */ DEFAULT_BUFFER_FOR_PLAYBACK_MS,
    /* bufferForPlaybackForLocalPlaybackMs = */ DEFAULT_BUFFER_FOR_PLAYBACK_MS,
    /* bufferForPlaybackAfterRebufferMs = */ DEFAULT_BUFFER_FOR_PLAYBACK_AFTER_REBUFFER_MS,
    /* bufferForPlaybackAfterRebufferForLocalPlaybackMs = */ DEFAULT_BUFFER_FOR_PLAYBACK_AFTER_REBUFFER_MS,
    /* targetBufferBytes = */ TARGET_BUFFER_BYTES,
    /* prioritizeTimeOverSizeThresholds = */ DEFAULT_PRIORITIZE_TIME_OVER_SIZE_THRESHOLDS,
    /* prioritizeTimeOverSizeThresholdsForLocalPlayback = */ DEFAULT_PRIORITIZE_TIME_OVER_SIZE_THRESHOLDS,
    /* backBufferDurationMs = */ DEFAULT_BACK_BUFFER_DURATION_MS,
    /* retainBackBufferFromKeyframe = */ DEFAULT_RETAIN_BACK_BUFFER_FROM_KEYFRAME,
) {
    private val appContext = context.applicationContext

    private var metered = false
    private var meteredReadAt = 0L

    /**
     * The track held back, for the log only. The track and not a flag: a skip replaces the track
     * without going through `onStopped` or `onPrepared`, where a flag could be reset.
     */
    private var held: MediaPeriodId? = null

    override fun shouldContinueLoading(parameters: LoadControl.Parameters): Boolean {
        val wanted = super.shouldContinueLoading(parameters)
        val hold = wanted && startIsEnough(parameters) && isMetered()
        if (wanted) logHold(parameters.mediaPeriodId, hold)
        return wanted && !hold
    }

    private fun logHold(track: MediaPeriodId, hold: Boolean) {
        if (hold == (track == held)) return
        held = if (hold) track else null
        Log.i(TAG, if (hold) "metered network: only the start of the track for now" else "loading ahead again")
    }

    /**
     * The track has not played for long, and its start is loaded. The position is the one in the
     * track being loaded, so negative for the preloaded next one while the current one plays:
     * the sum is how far that track is loaded, which playback does not move. No drip, then: the
     * rest comes in one burst.
     */
    private fun startIsEnough(p: LoadControl.Parameters): Boolean =
        p.playbackPositionUs < SETTLED_US && p.playbackPositionUs + p.bufferedDurationUs >= START_US

    /** Read on demand, like the quality (`DeviceConditions`), at most every 2 s. */
    private fun isMetered(): Boolean {
        val now = SystemClock.elapsedRealtime()
        if (meteredReadAt == 0L || now - meteredReadAt >= METERED_READ_MS) {
            metered = DeviceConditions.isMetered(appContext)
            meteredReadAt = now
        }
        return metered
    }

    private companion object {
        /** Same log tag as `Playback`: the logcat filter in `docs/android.md` keeps working. */
        const val TAG = "SeaglassPlayback"

        const val MIN_BUFFER_MS = 60_000
        const val MAX_BUFFER_MS = 300_000
        const val TARGET_BUFFER_BYTES = 64 * 1024 * 1024

        /**
         * On a metered network, only the first 60 s of a track are loaded until 30 s of it have
         * played: most skips come early, and a full burst is 35 MB in 16/44.1. The difference,
         * 30 s, is what is left to play when the full burst starts.
         */
        const val START_US = 60_000_000L
        const val SETTLED_US = 30_000_000L

        const val METERED_READ_MS = 2_000L
    }
}

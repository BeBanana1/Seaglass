package dev.seaglass.mobile

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.AudioTrackAudioOutputProvider
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import kotlin.math.min
import kotlin.math.pow

/**
 * Android playback engine (gitea#24): the app's ExoPlayer and its window of at most 2 entries
 * (current track + preloaded next one), like mpv on the desktop. Rust decides everything
 * (`engine::Op`); what happens here goes back up as events through `events`.
 *
 * Everything runs on the main thread, ExoPlayer's. The object lives as long as the process:
 * the service and the session can be recreated around it.
 */
@OptIn(UnstableApi::class)
internal object Playback {
    private const val TAG = "SeaglassPlayback"
    /**
     * Position sent during playback (gitea#147): the UI interpolates between two sends and Rust
     * only needs it for preloading (30 s before the end) and for saving. Spaced further apart
     * when no activity is visible (screen off, another app in the foreground). A seek, a
     * pause or a track change always sends it right away. In the foreground, every 2 s since
     * gitea#473 (1 s before): every send wakes up everything in the UI that reads the player
     * state, which interpolates anyway.
     */
    private const val FOREGROUND_POSITION_MS = 2_000L
    private const val BACKGROUND_POSITION_MS = 5_000L

    private val main = Handler(Looper.getMainLooper())
    private var context: Context? = null
    private var exo: ExoPlayer? = null

    /** The player as the session sees it: its commands go back to Rust. */
    var remote: RemotePlayer? = null
        private set

    private var events: Channel? = null
    private var commands: Channel? = null

    private var level = 100
    private var muted = false
    private var currentGain: Double? = null
    private var nextGain: Double? = null
    /** Equalizer (gitea#467), in front of the audio sink; the profile applies to the whole playback. */
    private val equalizer = Equalizer()
    /** Audio offload (gitea#474): what the chip decodes, and whether it is allowed now. */
    private val offload = AudioOffload()
    /** USB DAC bit-perfect output on Android 14+ (#549). */
    private var bitPerfect: UsbBitPerfect? = null
    private var metadata: MediaMetadata = MediaMetadata.EMPTY
    private var idle: Boolean? = null
    private var buffering: Boolean? = null
    private var foreground = true
    private var observing = false

    fun onMain(block: () -> Unit) = main.post(block)

    /** Creates the player if it does not exist yet, then plugs the events into `channel`. */
    fun start(appContext: Context, channel: Channel, exclusive: Boolean = false) {
        context = appContext
        val player = exo ?: build(appContext)
        bitPerfect?.setEnabled(exclusive)
        events = channel
        idle = null
        buffering = null
        send("driver") { put("value", "audiotrack") }
        updateIdle(player)
        // Android Auto may have bound the service before the app was opened (#204).
        remote?.let { PlaybackService.current?.attachPlayer(it) }
        startService()
        if (!observing) {
            ProcessLifecycleOwner.get().lifecycle.addObserver(appLifecycle)
            observing = true
        }
        refreshWidget()
    }

    /**
     * What the home screen widget shows (gitea#329), on the main thread. Without the service, its
     * buttons do not respond even with Rust attached (#419): from the background, Android refuses
     * to start it again, so the music would play without a notification, or not at all. A tap
     * opens the app instead.
     */
    fun widgetState(): WidgetState {
        val live = commands != null && PlaybackService.current != null
        val p = exo
        return WidgetState(
            live = live,
            title = metadata.title?.toString()?.takeIf { it.isNotEmpty() },
            artist = metadata.artist?.toString(),
            artwork = metadata.artworkUri,
            playing = live && p != null && p.playWhenReady && p.mediaItemCount > 0,
        )
    }

    /** Track, pause, session or service changed: the widget follows, if one is placed. */
    fun refreshWidget() {
        context?.let { NowPlayingWidget.refresh(it) }
    }

    fun isSessionAttached(): Boolean = commands != null

    fun attachSession(channel: Channel) {
        commands = channel
        LaunchRequests.attach(channel)
        PlaybackService.current?.notifyLibraryChanged(CarLibrary.ROOT)
        refreshWidget()
    }

    /** Action from the notification, the lock screen or the headphones. */
    fun command(name: String, positionMs: Long? = null) {
        val o = JSObject()
        o.put("command", name)
        if (positionMs != null) o.put("position", positionMs / 1000.0)
        commands?.send(o) ?: Log.w(TAG, "command \"$name\" without a plugged-in session")
    }

    /** Action that expects an answer from Rust (Android Auto, #204). False: Rust is not plugged in. */
    fun sendAction(action: JSObject): Boolean {
        val channel = commands ?: return false
        channel.send(action)
        return true
    }

    /** Repeat requested by a controller (gitea#254): `off`, `all` or `one`. */
    fun setRepeat(mode: String) {
        val o = JSObject()
        o.put("command", "setRepeat")
        o.put("repeat", mode)
        commands?.send(o) ?: Log.w(TAG, "command \"setRepeat\" without a plugged-in session")
    }

    /** Shuffle requested by a controller (gitea#254). */
    fun setShuffle(on: Boolean) {
        val o = JSObject()
        o.put("command", "setShuffle")
        o.put("shuffle", on)
        commands?.send(o) ?: Log.w(TAG, "command \"setShuffle\" without a plugged-in session")
    }

    /** Hardware volume step to apply on the linked computer (#192). */
    fun remoteVolumeStep(delta: Int) {
        val o = JSObject()
        o.put("command", "remoteVolumeStep")
        o.put("delta", delta)
        commands?.send(o) ?: Log.w(TAG, "command \"remoteVolumeStep\" without a plugged-in session")
    }

    fun apply(args: EngineArgs) {
        val p = exo ?: throw IllegalStateException("player not started")
        when (args.op) {
            "play" -> {
                val url = args.url ?: throw IllegalArgumentException("missing url")
                // `metadata` is already this track's: Rust sends it as soon as the track is chosen,
                // before its address is known, and not again unless it changes (#417).
                p.setMediaItem(item(url, metadata), millis(args.start))
                currentGain = args.gain
                nextGain = null
                equalizer.profile = args.eq
                // A flat profile changes nothing: offload stays possible (#276).
                offload.update(p, args.eq?.takeUnless { it.isFlat() })
                applyVolume()
                // Sent before `prepare()` so the load barrier lifts even if ExoPlayer jumps
                // straight to `STATE_ENDED` without `STATE_READY` (#269).
                send("started") { args.playId?.let { put("id", it) } }
                p.prepare()
                p.playWhenReady = true
                startService()
            }
            "preload" -> {
                val url = args.url ?: throw IllegalArgumentException("missing url")
                if (p.mediaItemCount == 0) return
                val next = p.currentMediaItemIndex + 1
                if (p.mediaItemCount > next) p.removeMediaItems(next, p.mediaItemCount)
                // Shown as soon as the player moves to it, before Rust hears of it (#451).
                // `metadata` stays the current track's: only Rust says when it changes.
                p.addMediaItem(item(url, args.media))
                nextGain = args.gain
            }
            "removeNext" -> {
                val next = p.currentMediaItemIndex + 1
                if (p.mediaItemCount > next) p.removeMediaItems(next, p.mediaItemCount)
                nextGain = null
            }
            "dropPrevious" -> {
                val current = p.currentMediaItemIndex
                if (current > 0) p.removeMediaItems(0, current)
            }
            "stop" -> {
                p.stop()
                p.clearMediaItems()
                refreshWidget()
            }
            // The track will be loaded again (#418). One entry stays, never prepared: without any,
            // Media3 removes the notification and leaves the foreground, and Android 15 then
            // refuses the audio focus to the next `play`. It may still be the previous track's
            // stream (Pause during a load), hence a new entry: no duration, the right metadata.
            "interrupt" -> {
                if (args.paused == true) p.playWhenReady = false
                p.stop()
                p.currentMediaItem?.let {
                    val shown = it.buildUpon().setMediaMetadata(metadata).build()
                    p.setMediaItem(shown, millis(args.position))
                }
                nextGain = null
            }
            "togglePause" -> {
                val play = !p.playWhenReady
                p.playWhenReady = play
                if (play && PlaybackService.current == null) startService()
            }
            "setPaused" -> {
                val play = args.paused != true
                p.playWhenReady = play
                if (play && PlaybackService.current == null) startService()
            }
            "seek" -> p.seekTo(millis(args.position))
            "loop" -> {
                val mode = if (args.on == true) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
                if (p.repeatMode != mode) {
                    p.repeatMode = mode
                    // ExoPlayer just told the session its own: the queue's again.
                    remote?.modesChanged()
                }
            }
            "exclusive" -> bitPerfect?.setEnabled(args.on == true)
            "volume" -> {
                level = (args.level ?: 100).coerceIn(0, 100)
                muted = args.muted == true
                applyVolume()
            }
            // `previewGain`: an equalizer slider is moving (#364), `currentGain` comes on release.
            "currentGain", "previewGain" -> {
                currentGain = args.gain
                equalizer.profile = args.eq
                // A flat profile changes nothing: offload stays possible (#276). Under a moving
                // slider it waits for the release: allowing it again reopens the output.
                val active = args.eq?.takeUnless { it.isFlat() }
                if (active != null || args.op == "currentGain") offload.update(p, active)
                applyVolume()
            }
            else -> throw IllegalArgumentException("unknown operation: ${args.op}")
        }
    }

    private fun millis(seconds: Double?): Long = ((seconds ?: 0.0) * 1000).toLong().coerceAtLeast(0L)

    /** State of the notification's shuffle and repeat buttons (gitea#163), held by Rust. */
    var modes = SessionModes()
        private set

    fun setModes(next: SessionModes) {
        if (next == modes) return
        modes = next
        remote?.modesChanged()
        PlaybackService.current?.refreshLayout()
    }

    /** Title, artist, album and artwork of the current track, for the notification. */
    fun setNowPlaying(meta: MediaMetadata) {
        metadata = meta
        refreshWidget()
        val p = exo ?: return
        if (p.mediaItemCount == 0) return
        val index = p.currentMediaItemIndex
        val current = p.getMediaItemAt(index)
        // Same URI: Media3 updates the entry without reloading the stream.
        p.replaceMediaItem(index, current.buildUpon().setMediaMetadata(meta).build())
    }

    private fun build(appContext: Context): ExoPlayer {
        val attributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()
        val usb = UsbBitPerfect(
            appContext,
            main,
            onReopenRequested = { reopenAudioOutput() },
        ) { active, device, format, rate, channels ->
            onMain {
                send("usbBitPerfect") {
                    put("active", active)
                    if (device != null) put("device", device)
                    if (format != null) put("format", format)
                    if (rate != null) put("samplerate", rate)
                    if (channels != null) put("channelCount", channels)
                }
            }
        }
        bitPerfect = usb
        // Media3's default sink, behind the equalizer (`EqAudioSink`). Float output (#208):
        // hi-res tracks keep their 24 bits instead of being decoded to 16. The sink then skips
        // its custom audio processors for high-resolution PCM, hence the equalizer in front of
        // it rather than in it; and Media3 would ask every decoder for float, which Samsung's
        // FLAC decoder gets wrong, hence `SeaglassAudioRenderer` (Google's FLAC decoder first,
        // 16-bit default for the other formats). Offload is decided before any decoder and
        // does not change. The output provider is the one the sink would build itself, with our
        // offload support (`AudioOffload.support`, #259): since Media3 1.11 it carries it.
        // On Android 14+, `UsbBitPerfect` wraps it to request bit-perfect USB DAC output (#549).
        val renderers = object : DefaultRenderersFactory(appContext) {
            override fun buildAudioSink(
                context: Context,
                enableFloatOutput: Boolean,
                enableAudioOutputPlaybackParams: Boolean,
            ): AudioSink = EqAudioSink(
                DefaultAudioSink.Builder(context)
                    .setEnableFloatOutput(enableFloatOutput)
                    .setEnableAudioOutputPlaybackParameters(enableAudioOutputPlaybackParams)
                    .setAudioOutputProvider(
                        usb.wrap(
                            AudioTrackAudioOutputProvider.Builder(context)
                                .setAudioOffloadSupportProvider(offload.support(context))
                                .build(),
                        ),
                    )
                    .build(),
                equalizer,
            )

            override fun buildAudioRenderers(
                context: Context,
                extensionRendererMode: Int,
                mediaCodecSelector: MediaCodecSelector,
                enableDecoderFallback: Boolean,
                audioSink: AudioSink,
                eventHandler: Handler,
                eventListener: AudioRendererEventListener,
                out: ArrayList<Renderer>,
            ) {
                out.add(
                    SeaglassAudioRenderer(
                        context,
                        codecAdapterFactory,
                        mediaCodecSelector,
                        enableDecoderFallback,
                        eventHandler,
                        eventListener,
                        audioSink,
                    ),
                )
            }
        }.setEnableAudioFloatOutput(true)
        val player = ExoPlayer.Builder(appContext, renderers)
            .setLoadControl(BurstLoadControl(appContext))
            .setAudioAttributes(attributes, true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            // Dynamic scheduling, Media3's default since 1.11 (#138): the playback thread
            // sleeps while the AudioTrack buffer is full instead of waking every 10 ms
            // (gitea#474). Turned off in 1.5.1 for dropouts on Bluetooth headphones (gitea#491); 1.11
            // fixed its wake-up time and uses a fixed 500 ms PCM buffer. Only settable when
            // the player is created: `experimentalSetDynamicSchedulingEnabled(false)` here
            // turns it off again.
            .build()
        player.addListener(listener)
        player.addAnalyticsListener(analytics)
        offload.reset()
        exo = player
        remote = RemotePlayer(player)
        return player
    }

    /** Forces `DefaultAudioSink` to release and reopen its `AudioTrack` at the current position
     *  (used when USB DAC bit-perfect is toggled or a USB DAC is plugged/unplugged, #549). */
    private fun reopenAudioOutput() {
        val p = exo ?: return
        if (p.mediaItemCount == 0) return
        val state = p.playbackState
        if (state == Player.STATE_IDLE || state == Player.STATE_ENDED) return
        p.seekTo(p.currentPosition)
    }

    private fun startService() {
        val ctx = context ?: return
        try {
            ctx.startService(Intent(ctx, PlaybackService::class.java))
        } catch (e: IllegalStateException) {
            // App in the background: the session will resume at the next launch.
            Log.w(TAG, "playback service not started: $e")
        }
    }

    /** A `data:` URL carries the MPD (nothing on disk or on a local port); else a direct stream. */
    private fun item(url: String, meta: MediaMetadata): MediaItem {
        val builder = MediaItem.Builder().setUri(Uri.parse(url)).setMediaMetadata(meta)
        if (url.startsWith("data:application/dash+xml")) builder.setMimeType(MimeTypes.APPLICATION_MPD)
        return builder.build()
    }

    /** App volume with mpv's cubic curve, and normalization gain (<= 0 dB). */
    private fun applyVolume() {
        val p = exo ?: return
        val gain = currentGain?.let { min(1.0, 10.0.pow(it / 20.0)) } ?: 1.0
        p.volume = if (muted) 0f else ((level / 100.0).pow(3) * gain).toFloat()
    }

    private fun send(type: String, fill: JSObject.() -> Unit = {}) {
        val o = JSObject()
        o.put("type", type)
        o.fill()
        events?.send(o)
    }

    /**
     * Position, and what Media3 already has in memory for the current track (gitea#453). In a
     * single event: sent apart, the second one was only shown up to a second later (#311).
     */
    private fun sendPosition() {
        val p = exo ?: return
        send("position") {
            if (p.mediaItemCount > 0) {
                put("value", p.currentPosition / 1000.0)
                put("cached", p.bufferedPosition / 1000.0)
            }
        }
    }

    private fun sendDuration() {
        val p = exo ?: return
        val duration = p.duration
        send("duration") { if (duration != C.TIME_UNSET) put("value", duration / 1000.0) }
    }

    private fun updateIdle(p: Player) {
        val now = p.mediaItemCount == 0 ||
            p.playbackState == Player.STATE_ENDED ||
            p.playbackState == Player.STATE_IDLE
        if (now != idle) {
            idle = now
            send("idle") { put("value", now) }
        }
        // Another app has the sound for a moment (call, assistant): `playWhenReady` stays, and Rust
        // would keep counting the position (#420).
        val suppressed = p.playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE
        val loading = p.playWhenReady &&
            (p.playbackState == Player.STATE_BUFFERING || (p.playbackState == Player.STATE_READY && suppressed))
        if (loading != buffering) {
            buffering = loading
            send("buffering") { put("value", loading) }
        }
    }

    private val tick = object : Runnable {
        override fun run() {
            val p = exo ?: return
            sendPosition()
            if (p.isPlaying) {
                main.postDelayed(this, if (foreground) FOREGROUND_POSITION_MS else BACKGROUND_POSITION_MS)
            }
        }
    }

    /** Back to the foreground: position right away, then at the foreground rate. */
    private val appLifecycle = object : DefaultLifecycleObserver {
        override fun onStart(owner: LifecycleOwner) {
            foreground = true
            main.removeCallbacks(tick)
            if (exo?.isPlaying == true) main.post(tick) else sendPosition()
        }

        override fun onStop(owner: LifecycleOwner) {
            foreground = false
        }
    }

    private val listener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            main.removeCallbacks(tick)
            if (isPlaying) main.post(tick) else sendPosition()
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            send("paused") { put("value", !playWhenReady) }
            refreshWidget()
            exo?.let { updateIdle(it) }
        }

        override fun onPlaybackSuppressionReasonChanged(reason: Int) {
            exo?.let { updateIdle(it) }
        }

        override fun onPlaybackStateChanged(state: Int) {
            val p = exo ?: return
            when (state) {
                Player.STATE_READY -> {
                    send("loaded")
                    sendDuration()
                }
                Player.STATE_ENDED -> send("ended") { put("reason", "eof") }
            }
            updateIdle(p)
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            // Only the automatic transition counts as moving to the preloaded track; replacing
            // the window (`play`) or looping (repeat One) is not one.
            if (reason != Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) return
            currentGain = nextGain
            nextGain = null
            applyVolume()
            send("advanced")
            sendDuration()
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) = sendDuration()

        override fun onPositionDiscontinuity(
            oldPosition: Player.PositionInfo,
            newPosition: Player.PositionInfo,
            reason: Int,
        ) = sendPosition()

        override fun onPlayerError(error: PlaybackException) {
            val detail = listOfNotNull(error.errorCodeName, error.cause?.message?.let(::redact))
                .joinToString(" : ")
                .take(300)
            Log.w(TAG, "playback error: $detail")
            send("ended") {
                put("reason", "error")
                put("error", detail)
            }
            exo?.let { updateIdle(it) }
        }
    }

    private val analytics = object : AnalyticsListener {
        override fun onAudioTrackInitialized(
            eventTime: AnalyticsListener.EventTime,
            audioTrackConfig: AudioSink.AudioTrackConfig,
        ) {
            Log.i(
                TAG,
                "AudioTrack: offload ${if (audioTrackConfig.offload) "active" else "inactive"}, " +
                    "buffer ${audioTrackConfig.bufferSize} bytes",
            )
            // In offload (gitea#474), the AudioTrack receives the compressed stream, decoded by the
            // audio chip.
            val format = if (audioTrackConfig.offload) "offload" else when (audioTrackConfig.encoding) {
                C.ENCODING_PCM_16BIT -> "s16"
                C.ENCODING_PCM_24BIT -> "s24"
                C.ENCODING_PCM_32BIT -> "s32"
                C.ENCODING_PCM_FLOAT -> "float"
                else -> return
            }
            send("format") {
                put("format", format)
                put("samplerate", audioTrackConfig.sampleRate)
                put("channelCount", Integer.bitCount(audioTrackConfig.channelConfig))
            }
        }

        /** An audible dropout: the AudioTrack ran dry (#138, checks dynamic scheduling). */
        override fun onAudioUnderrun(
            eventTime: AnalyticsListener.EventTime,
            bufferSize: Int,
            bufferSizeMs: Long,
            elapsedSinceLastFeedMs: Long,
        ) {
            Log.w(TAG, "audio underrun: buffer ${bufferSizeMs} ms, last feed ${elapsedSinceLastFeedMs} ms ago")
        }
    }

    // Segment URLs are signed: never logged nor sent back up with their signature.
    private fun redact(text: String): String = text.replace(Regex("""\?[^\s"'<>]*"""), "?<signature redacted>")
}

/** Shuffle, repeat (`off`, `all`, `one`) and labels of the two buttons. */
internal data class SessionModes(
    val shuffle: Boolean = false,
    val repeat: String = "off",
    val shuffleLabel: String = "Shuffle",
    val repeatLabel: String = "Repeat",
)

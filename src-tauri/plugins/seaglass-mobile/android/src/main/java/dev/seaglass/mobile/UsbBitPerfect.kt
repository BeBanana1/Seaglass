package dev.seaglass.mobile

import android.content.Context
import android.media.AudioAttributes as PlatformAudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioMixerAttributes
import android.media.AudioTrack
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.annotation.RequiresApi
import androidx.media3.common.C
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.util.Clock
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.analytics.PlayerId
import androidx.media3.exoplayer.audio.AudioOutput
import androidx.media3.exoplayer.audio.AudioOutputProvider
import androidx.media3.exoplayer.audio.AudioOutputProvider.FormatConfig
import androidx.media3.exoplayer.audio.AudioOutputProvider.FormatSupport
import androidx.media3.exoplayer.audio.AudioOutputProvider.OutputConfig
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/**
 * USB DAC bit-perfect output on Android 14+ (API 34+, #549).
 *
 * Uses `AudioManager.getSupportedMixerAttributes` / `setPreferredMixerAttributes` with
 * `MIXER_BEHAVIOR_BIT_PERFECT` when the routed output for media playback is a USB DAC.
 * Speakers and Bluetooth stay on the normal shared path.
 *
 * Wraps Media3's `AudioTrackAudioOutputProvider` so `DefaultAudioSink` keeps consistent
 * `OutputConfig` frame math, while the underlying `AudioTrack` opens in the DAC's preferred
 * integer or float PCM encoding.
 */
@OptIn(UnstableApi::class)
internal class UsbBitPerfect(
    context: Context,
    private val mainHandler: Handler,
    private val onStateChanged: (
        active: Boolean,
        deviceName: String?,
        format: String?,
        sampleRate: Int?,
        channelCount: Int?,
    ) -> Unit,
) {
    private val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    private val listeners = CopyOnWriteArrayList<AudioOutputProvider.Listener>()

    @Volatile
    private var enabled = false

    @Volatile
    private var playbackLooper: Looper? = null

    private var activeLock = Any()
    private var activeAttrs: PlatformAudioAttributes? = null
    private var activeDevice: AudioDeviceInfo? = null
    private var lastReported: ReportedState? = null
    private var deviceCallbackRegistered = false

    private data class ReportedState(
        val active: Boolean,
        val deviceName: String?,
        val format: String?,
        val sampleRate: Int?,
        val channelCount: Int?,
    )

    private val deviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>) {
            if (addedDevices.any(::isUsbAudio) && (enabled || hasActivePreferred())) {
                notifyFormatSupportChanged()
            }
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>) {
            if (removedDevices.any(::isUsbAudio) && (enabled || hasActivePreferred())) {
                notifyFormatSupportChanged()
            }
        }
    }

    /** Wraps Media3's default `AudioTrackAudioOutputProvider`. */
    fun wrap(inner: AudioOutputProvider): AudioOutputProvider =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE && audioManager != null) {
            registerDeviceCallback()
            BitPerfectAudioOutputProvider(inner)
        } else {
            inner
        }

    /** Turns the user preference on or off, reconfiguring the active track live. */
    fun setEnabled(on: Boolean) {
        if (enabled == on) return
        enabled = on
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return
        if (!on) {
            clearPreferred()
            report(false, null, null, null, null)
        }
        notifyFormatSupportChanged()
    }

    private fun registerDeviceCallback() {
        val manager = audioManager ?: return
        if (deviceCallbackRegistered) return
        manager.registerAudioDeviceCallback(deviceCallback, mainHandler)
        deviceCallbackRegistered = true
    }

    private fun unregisterDeviceCallback() {
        val manager = audioManager ?: return
        if (!deviceCallbackRegistered) return
        manager.unregisterAudioDeviceCallback(deviceCallback)
        deviceCallbackRegistered = false
    }

    private fun hasActivePreferred(): Boolean = synchronized(activeLock) { activeDevice != null }

    private fun report(
        active: Boolean,
        deviceName: String?,
        format: String?,
        sampleRate: Int?,
        channelCount: Int?,
    ) {
        val next = ReportedState(active, deviceName, format, sampleRate, channelCount)
        synchronized(activeLock) {
            if (next == lastReported) return
            lastReported = next
        }
        onStateChanged(active, deviceName, format, sampleRate, channelCount)
    }

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun clearPreferred() {
        val manager = audioManager ?: return
        val (attrs, device) = synchronized(activeLock) {
            val pair = activeAttrs to activeDevice
            activeAttrs = null
            activeDevice = null
            pair
        }
        if (attrs != null && device != null) {
            runCatching { manager.clearPreferredMixerAttributes(attrs, device) }
                .onFailure { Log.w(TAG, "could not clear preferred mixer attributes: $it") }
        }
    }

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun routedUsbDevice(attrs: PlatformAudioAttributes): AudioDeviceInfo? {
        val manager = audioManager ?: return null
        return runCatching {
            manager.getAudioDevicesForAttributes(attrs).firstOrNull(::isUsbAudio)
        }.onFailure {
            Log.w(TAG, "could not inspect routed audio devices: $it")
        }.getOrNull()
    }

    private fun notifyFormatSupportChanged() {
        if (listeners.isEmpty()) return
        val dispatch = Runnable {
            for (listener in listeners) {
                listener.onFormatSupportChanged()
            }
        }
        val looper = playbackLooper
        if (looper != null && Looper.myLooper() != looper) {
            Handler(looper).post(dispatch)
        } else {
            dispatch.run()
        }
    }

    private fun captureLooper() {
        val current = Looper.myLooper()
        if (current != null) playbackLooper = current
    }

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private inner class BitPerfectAudioOutputProvider(
        private val inner: AudioOutputProvider,
    ) : AudioOutputProvider {
        override fun getFormatSupport(formatConfig: FormatConfig): FormatSupport {
            captureLooper()
            return inner.getFormatSupport(formatConfig)
        }

        override fun getOutputConfig(formatConfig: FormatConfig): OutputConfig {
            captureLooper()
            return inner.getOutputConfig(formatConfig)
        }

        override fun getAudioOutput(outputConfig: OutputConfig): AudioOutput {
            captureLooper()
            val manager = audioManager
            val attrs = outputConfig.audioAttributes.platformAudioAttributes
            if (manager != null && shouldTryBitPerfect(outputConfig)) {
                val device = routedUsbDevice(attrs)
                if (device != null) {
                    val output = openBitPerfect(manager, attrs, device, outputConfig)
                    if (output != null) return output
                }
            }
            clearPreferred()
            report(false, null, null, null, null)
            val fallback = inner.getAudioOutput(outputConfig)
            return SharedAudioOutput(fallback) { shouldTryBitPerfect(it) && routedUsbDevice(it.audioAttributes.platformAudioAttributes) != null }
        }

        private fun openBitPerfect(
            manager: AudioManager,
            attrs: PlatformAudioAttributes,
            device: AudioDeviceInfo,
            outputConfig: OutputConfig,
        ): AudioOutput? {
            val channelCount = Integer.bitCount(outputConfig.channelMask)
            val supported = runCatching { manager.getSupportedMixerAttributes(device) }
                .onFailure { Log.w(TAG, "could not read USB mixer attributes: $it") }
                .getOrNull()
                ?: return null
            val chosen = pickBitPerfect(
                supported = supported,
                sampleRate = outputConfig.sampleRate,
                channelMask = outputConfig.channelMask,
                channelCount = channelCount,
                inputEncoding = outputConfig.encoding,
            ) ?: return null

            val prev = synchronized(activeLock) { activeAttrs to activeDevice }
            if (prev.first != null && prev.second != null && (prev.first != attrs || prev.second?.id != device.id)) {
                clearPreferred()
            }

            val applied = runCatching {
                manager.setPreferredMixerAttributes(attrs, device, chosen)
            }.onFailure {
                Log.w(TAG, "could not set bit-perfect mixer attributes: $it")
            }.getOrDefault(false)
            if (!applied) return null

            val targetEncoding = chosen.format.encoding
            val inputFrameSize = frameSize(outputConfig.encoding, channelCount)
            val targetFrameSize = frameSize(targetEncoding, channelCount)
            if (inputFrameSize <= 0 || targetFrameSize <= 0) {
                runCatching { manager.clearPreferredMixerAttributes(attrs, device) }
                return null
            }

            val scaledBuffer = ((outputConfig.bufferSize.toLong() * targetFrameSize) / inputFrameSize).toInt()
            val minBuffer = AudioTrack.getMinBufferSize(
                outputConfig.sampleRate,
                outputConfig.channelMask,
                targetEncoding,
            ).coerceAtLeast(targetFrameSize)
            val alignedBuffer = ((maxOf(scaledBuffer, minBuffer) + targetFrameSize - 1) / targetFrameSize) * targetFrameSize
            val targetConfig = outputConfig.buildUpon()
                .setEncoding(targetEncoding)
                .setBufferSize(alignedBuffer)
                .build()

            val delegate = try {
                inner.getAudioOutput(targetConfig)
            } catch (e: AudioOutputProvider.InitializationException) {
                Log.w(TAG, "bit-perfect AudioTrack init failed, falling back to shared: $e")
                runCatching { manager.clearPreferredMixerAttributes(attrs, device) }
                return null
            } catch (e: RuntimeException) {
                Log.w(TAG, "bit-perfect AudioTrack error, falling back to shared: $e")
                runCatching { manager.clearPreferredMixerAttributes(attrs, device) }
                return null
            }

            val deviceName = device.productName?.toString()?.takeIf { it.isNotBlank() }
            val formatLabel = encodingLabel(targetEncoding)
            synchronized(activeLock) {
                activeAttrs = attrs
                activeDevice = device
            }
            Log.i(
                TAG,
                "USB DAC bit-perfect active: ${deviceName ?: "USB DAC"}, " +
                    "$formatLabel @ ${outputConfig.sampleRate} Hz, $channelCount ch",
            )
            report(true, deviceName, formatLabel, outputConfig.sampleRate, channelCount)

            val deviceId = device.id
            return BitPerfectAudioOutput(
                delegate = delegate,
                inputEncoding = outputConfig.encoding,
                targetEncoding = targetEncoding,
                channelCount = channelCount,
                isStillValid = {
                    enabled && routedUsbDevice(attrs)?.id == deviceId
                },
            )
        }

        private fun shouldTryBitPerfect(config: OutputConfig): Boolean =
            enabled &&
                !config.isOffload &&
                !config.isTunneling &&
                (config.encoding == C.ENCODING_PCM_FLOAT || config.encoding == C.ENCODING_PCM_16BIT)

        override fun addListener(listener: AudioOutputProvider.Listener) {
            captureLooper()
            listeners.addIfAbsent(listener)
            inner.addListener(listener)
        }

        override fun removeListener(listener: AudioOutputProvider.Listener) {
            listeners.remove(listener)
            inner.removeListener(listener)
        }

        override fun setClock(clock: Clock) = inner.setClock(clock)

        override fun hasPendingReleases(): Boolean = inner.hasPendingReleases()

        override fun release() {
            unregisterDeviceCallback()
            clearPreferred()
            listeners.clear()
            inner.release()
        }
    }

    /** Thin wrapper on the shared path so a newly connected USB DAC triggers reconfiguration. */
    private class SharedAudioOutput(
        private val delegate: AudioOutput,
        private val shouldSwitchToBitPerfect: (OutputConfig) -> Boolean,
    ) : AudioOutput by delegate {
        override fun canReuseAudioOutput(
            oldConfig: OutputConfig,
            newFormatConfig: FormatConfig,
            newOutputConfig: OutputConfig,
        ): Boolean = !shouldSwitchToBitPerfect(newOutputConfig) &&
            delegate.canReuseAudioOutput(oldConfig, newFormatConfig, newOutputConfig)
    }

    /**
     * Wraps a bit-perfect `AudioOutput`, converting Media3's decoded PCM (`float` or `s16`)
     * into the DAC's preferred integer/float encoding when they differ.
     */
    private class BitPerfectAudioOutput(
        private val delegate: AudioOutput,
        private val inputEncoding: Int,
        private val targetEncoding: Int,
        private val channelCount: Int,
        private val isStillValid: () -> Boolean,
    ) : AudioOutput by delegate {
        private val inputFrameSize = frameSize(inputEncoding, channelCount)
        private val targetFrameSize = frameSize(targetEncoding, channelCount)

        private var converted: ByteBuffer = ByteBuffer.allocateDirect(0).order(ByteOrder.nativeOrder())
        private var pendingSource: ByteBuffer? = null
        private var convertedTotalFrames = 0
        private var consumedFrames = 0

        override fun write(
            buffer: ByteBuffer,
            encodedAccessUnitCount: Int,
            presentationTimeUs: Long,
        ): Boolean {
            if (inputEncoding == targetEncoding) {
                return delegate.write(buffer, encodedAccessUnitCount, presentationTimeUs)
            }
            if (buffer !== pendingSource || !converted.hasRemaining()) {
                val remaining = buffer.remaining()
                val frames = remaining / inputFrameSize
                if (frames == 0) {
                    buffer.position(buffer.limit())
                    return true
                }
                val needed = frames * targetFrameSize
                if (converted.capacity() < needed) {
                    converted = ByteBuffer.allocateDirect(needed).order(ByteOrder.nativeOrder())
                }
                converted.clear()
                convertPcm(buffer, frames, channelCount, inputEncoding, targetEncoding, converted)
                converted.flip()
                pendingSource = buffer
                convertedTotalFrames = frames
                consumedFrames = 0
            }

            val handled = delegate.write(converted, encodedAccessUnitCount, presentationTimeUs)
            val framesConsumedNow = convertedTotalFrames - (converted.remaining() / targetFrameSize)
            val deltaFrames = framesConsumedNow - consumedFrames
            if (deltaFrames > 0) {
                consumedFrames = framesConsumedNow
                val advanceBytes = deltaFrames * inputFrameSize
                buffer.position((buffer.position() + advanceBytes).coerceAtMost(buffer.limit()))
            }
            if (handled) {
                pendingSource = null
                converted.clear().flip()
                if (buffer.hasRemaining() && buffer.remaining() < inputFrameSize) {
                    buffer.position(buffer.limit())
                }
            }
            return handled
        }

        override fun flush() {
            clearPending()
            delegate.flush()
        }

        override fun stop() {
            clearPending()
            delegate.stop()
        }

        override fun release() {
            clearPending()
            delegate.release()
        }

        override fun canReuseAudioOutput(
            oldConfig: OutputConfig,
            newFormatConfig: FormatConfig,
            newOutputConfig: OutputConfig,
        ): Boolean = isStillValid() &&
            delegate.canReuseAudioOutput(oldConfig, newFormatConfig, newOutputConfig)

        override fun setPlayerId(playerId: PlayerId) = delegate.setPlayerId(playerId)

        override fun setPlaybackParameters(playbackParameters: PlaybackParameters) =
            delegate.setPlaybackParameters(playbackParameters)

        private fun clearPending() {
            pendingSource = null
            converted.clear().flip()
            convertedTotalFrames = 0
            consumedFrames = 0
        }
    }

    companion object {
        private const val TAG = "SeaglassPlayback"

        private fun isUsbAudio(info: AudioDeviceInfo): Boolean =
            info.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
                info.type == AudioDeviceInfo.TYPE_USB_HEADSET

        private fun encodingLabel(encoding: Int): String = when (encoding) {
            C.ENCODING_PCM_16BIT -> "s16"
            C.ENCODING_PCM_24BIT -> "s24"
            C.ENCODING_PCM_32BIT -> "s32"
            C.ENCODING_PCM_FLOAT -> "float"
            else -> "pcm"
        }

        private fun frameSize(encoding: Int, channelCount: Int): Int {
            val sampleBytes = when (encoding) {
                C.ENCODING_PCM_16BIT -> 2
                C.ENCODING_PCM_24BIT -> 3
                C.ENCODING_PCM_32BIT, C.ENCODING_PCM_FLOAT -> 4
                else -> return 0
            }
            return sampleBytes * channelCount
        }

        @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        private fun pickBitPerfect(
            supported: List<AudioMixerAttributes>,
            sampleRate: Int,
            channelMask: Int,
            channelCount: Int,
            inputEncoding: Int,
        ): AudioMixerAttributes? {
            val candidates = supported.filter { attrs ->
                val fmt = attrs.format
                attrs.mixerBehavior == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT &&
                    fmt.sampleRate == sampleRate &&
                    (fmt.channelMask == channelMask ||
                        (fmt.channelMask != AudioFormat.CHANNEL_INVALID && fmt.channelCount == channelCount))
            }
            if (candidates.isEmpty()) return null
            val preference = if (inputEncoding == C.ENCODING_PCM_FLOAT) {
                intArrayOf(
                    C.ENCODING_PCM_FLOAT,
                    C.ENCODING_PCM_24BIT,
                    C.ENCODING_PCM_32BIT,
                    C.ENCODING_PCM_16BIT,
                )
            } else {
                intArrayOf(
                    C.ENCODING_PCM_16BIT,
                    C.ENCODING_PCM_24BIT,
                    C.ENCODING_PCM_32BIT,
                    C.ENCODING_PCM_FLOAT,
                )
            }
            for (encoding in preference) {
                candidates.firstOrNull { it.format.encoding == encoding }?.let { return it }
            }
            return null
        }

        private fun convertPcm(
            src: ByteBuffer,
            frames: Int,
            channelCount: Int,
            srcEncoding: Int,
            dstEncoding: Int,
            dst: ByteBuffer,
        ) {
            val samples = frames * channelCount
            val base = src.position()
            val prevOrder = src.order()
            src.order(ByteOrder.nativeOrder())
            try {
                when (srcEncoding to dstEncoding) {
                    C.ENCODING_PCM_FLOAT to C.ENCODING_PCM_24BIT -> {
                        for (i in 0 until samples) {
                            val f = src.getFloat(base + i * 4)
                            val v = (f * 8_388_608.0f).roundToInt().coerceIn(-8_388_608, 8_388_607)
                            putS24Le(dst, v)
                        }
                    }
                    C.ENCODING_PCM_FLOAT to C.ENCODING_PCM_32BIT -> {
                        for (i in 0 until samples) {
                            val f = src.getFloat(base + i * 4)
                            val v = (f.toDouble() * 2_147_483_648.0).roundToLong()
                                .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
                            dst.putInt(v)
                        }
                    }
                    C.ENCODING_PCM_FLOAT to C.ENCODING_PCM_16BIT -> {
                        for (i in 0 until samples) {
                            val f = src.getFloat(base + i * 4)
                            val v = (f * 32_768.0f).roundToInt()
                                .coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort()
                            dst.putShort(v)
                        }
                    }
                    C.ENCODING_PCM_16BIT to C.ENCODING_PCM_24BIT -> {
                        for (i in 0 until samples) {
                            val s = src.getShort(base + i * 2).toInt()
                            putS24Le(dst, s shl 8)
                        }
                    }
                    C.ENCODING_PCM_16BIT to C.ENCODING_PCM_32BIT -> {
                        for (i in 0 until samples) {
                            val s = src.getShort(base + i * 2).toInt()
                            dst.putInt(s shl 16)
                        }
                    }
                    C.ENCODING_PCM_16BIT to C.ENCODING_PCM_FLOAT -> {
                        for (i in 0 until samples) {
                            val s = src.getShort(base + i * 2).toInt()
                            dst.putFloat(s / 32_768.0f)
                        }
                    }
                }
            } finally {
                src.order(prevOrder)
            }
        }

        private fun putS24Le(dst: ByteBuffer, value: Int) {
            dst.put((value and 0xFF).toByte())
            dst.put(((value ushr 8) and 0xFF).toByte())
            dst.put(((value ushr 16) and 0xFF).toByte())
        }
    }
}

package dev.seaglass.mobile

import androidx.annotation.OptIn
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.AudioSink.AudioSinkConfig
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import java.nio.ByteBuffer

/**
 * Media3's sink with the equalizer in front of it (#208). With float output, `DefaultAudioSink`
 * skips its custom `AudioProcessor`s for high-resolution PCM ("Enabling floating point output
 * disables audio processing", `DefaultRenderersFactory`): the equalizer has to run on the
 * buffers handed to the sink.
 *
 * `AudioSink.handleBuffer` contract: a buffer that was not handled in full comes back, the
 * same object, until it is, unless `flush` or `configure` happens in between. The equalizer
 * runs once per buffer: its output is kept and handed over again until the sink accepts it
 * (`DefaultAudioSink` only answers `true` once it has written or copied all of it).
 */
@OptIn(UnstableApi::class)
internal class EqAudioSink(
    sink: AudioSink,
    private val equalizer: Equalizer,
) : ForwardingAudioSink(sink) {
    /** Buffer received from the renderer and not yet accepted by the sink. */
    private var source: ByteBuffer? = null

    /** Equalizer's output for `source`, or `source` itself when there was nothing to do. */
    private var pending: ByteBuffer? = null

    override fun configure(audioSinkConfig: AudioSinkConfig) {
        val format = audioSinkConfig.format
        if (MimeTypes.AUDIO_RAW == format.sampleMimeType) {
            equalizer.configure(format.pcmEncoding, format.sampleRate, format.channelCount)
        } else {
            equalizer.disable()
        }
        dropPending()
        super.configure(audioSinkConfig)
    }

    override fun handleBuffer(
        buffer: ByteBuffer,
        presentationTimeUs: Long,
        encodedAccessUnitCount: Int,
    ): Boolean {
        if (buffer !== source) {
            source = buffer
            pending = equalizer.process(buffer) ?: buffer
        }
        val toSink = pending ?: buffer
        val handled = super.handleBuffer(toSink, presentationTimeUs, encodedAccessUnitCount)
        if (handled) dropPending()
        return handled
    }

    override fun flush() {
        dropPending()
        equalizer.reset()
        super.flush()
    }

    override fun reset() {
        dropPending()
        equalizer.reset()
        super.reset()
    }

    private fun dropPending() {
        source = null
        pending = null
    }
}

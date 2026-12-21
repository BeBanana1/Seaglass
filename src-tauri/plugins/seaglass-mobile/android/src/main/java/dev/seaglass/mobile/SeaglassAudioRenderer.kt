package dev.seaglass.mobile

import android.content.Context
import android.media.AudioFormat
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecInfo
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector

/**
 * Media3's audio renderer, with the FLAC decoder and the PCM encoding chosen by us (#208).
 *
 * With float output, `MediaCodecAudioRenderer` asks every decoder for float
 * (`KEY_PCM_ENCODING`). Samsung's FLAC decoder on the S21 (`c2.sec.flac.decoder`, Android 15,
 * picked first by default) gets it wrong both ways: asked for float, it writes 32-bit integers
 * while declaring float (read as float: a loud, continuous distortion); asked for 32-bit
 * integers, it delivers them, but with the low 16 bits always zero, a 24-bit track truncated
 * to 16 anyway. Google's software decoder (`c2.android.flac.decoder`, Codec2, part of Android
 * since 10) converts libFLAC's samples to float with their full depth: it goes first for FLAC.
 *
 * Every other format (AAC) gets no PCM request, hence the decoder's 16-bit default as before
 * float output: a lossy stream gains nothing from float, and no other decoder's float output
 * has to be trusted. A decoder that ignores a request reports what it really outputs, which
 * Media3 reads back.
 */
@OptIn(UnstableApi::class)
internal class SeaglassAudioRenderer(
    context: Context,
    codecAdapterFactory: MediaCodecAdapter.Factory,
    mediaCodecSelector: MediaCodecSelector,
    enableDecoderFallback: Boolean,
    eventHandler: Handler?,
    eventListener: AudioRendererEventListener?,
    audioSink: AudioSink,
) : MediaCodecAudioRenderer(
    context,
    codecAdapterFactory,
    googleFlacFirst(mediaCodecSelector),
    enableDecoderFallback,
    eventHandler,
    eventListener,
    audioSink,
) {
    override fun getMediaFormat(
        format: Format,
        codecMimeType: String,
        codecMaxInputSize: Int,
        codecOperatingRate: Float,
    ): MediaFormat {
        val mediaFormat =
            super.getMediaFormat(format, codecMimeType, codecMaxInputSize, codecOperatingRate)
        if (codecMimeType != MimeTypes.AUDIO_FLAC &&
            mediaFormat.containsKey(MediaFormat.KEY_PCM_ENCODING) &&
            mediaFormat.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_FLOAT
        ) {
            // `removeKey` only exists from Android 10 (#268); 16-bit is the decoders' default.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                mediaFormat.removeKey(MediaFormat.KEY_PCM_ENCODING)
            } else {
                mediaFormat.setInteger(MediaFormat.KEY_PCM_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
            }
        }
        return mediaFormat
    }

    private companion object {
        /** Same log tag as `Playback`: the logcat filter in `docs/android.md` keeps working. */
        const val TAG = "SeaglassPlayback"

        /** Google's Codec2 FLAC decoder; `OMX.google.flac.decoder` is an alias of it. */
        const val GOOGLE_FLAC = "c2.android.flac.decoder"

        /** The device's decoder list, Google's FLAC decoder moved first when present. */
        fun googleFlacFirst(selector: MediaCodecSelector) =
            MediaCodecSelector { mimeType, requiresSecureDecoder, requiresTunnelingDecoder ->
                val decoders: List<MediaCodecInfo> =
                    selector.getDecoderInfos(mimeType, requiresSecureDecoder, requiresTunnelingDecoder)
                if (mimeType != MimeTypes.AUDIO_FLAC) {
                    decoders
                } else {
                    val (google, others) = decoders.partition { it.name == GOOGLE_FLAC }
                    if (google.isEmpty()) {
                        Log.w(TAG, "$GOOGLE_FLAC missing: FLAC decoded by ${decoders.firstOrNull()?.name}")
                    }
                    google + others
                }
            }
    }
}

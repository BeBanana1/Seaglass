package dev.seaglass.mobile

import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/** Filter of an equalizer profile (gitea#467), as Rust sends it (`player::eq::Filter`). */
internal data class EqFilterSpec(val kind: String, val freq: Double, val gain: Double, val q: Double)

/** Applied profile: effective preamp (dB) then filters. */
internal data class EqSpec(val preamp: Double, val filters: List<EqFilterSpec>) {
    /** Changes nothing: 0 dB preamp and only 0 dB filters (#276). */
    fun isFlat(): Boolean = preamp == 0.0 && filters.all { it.gain == 0.0 }
}

/**
 * Android's parametric equalizer (gitea#467): preamp then biquads from R. Bristow-Johnson's
 * "Audio EQ Cookbook", the same as `libavfilter` on the desktop (`equalizer`, `bass`,
 * `treble` with `t=q`) and as AutoEQ.
 *
 * Run by `EqAudioSink` on the decoder's output, before Media3's sink: since float output
 * (#208) the sink skips its custom `AudioProcessor`s for high-resolution PCM, so the
 * equalizer can no longer live there. Handles 16, 24 and 32-bit integer PCM and float, in the
 * stream's own encoding. Without a profile, the input goes through untouched (no copy), which
 * allows enabling the equalizer on the fly without reconfiguring the sink. The profile is set
 * from the main thread (`profile`) and taken into account at the next buffer, on the audio
 * thread.
 */
@OptIn(UnstableApi::class)
internal class Equalizer {
    @Volatile
    var profile: EqSpec? = null

    private var encoding = C.ENCODING_INVALID
    private var rate = 0
    private var channels = 0
    private var applied: EqSpec? = null
    private var preampLinear = 1.0
    /** Where `preampLinear` goes, by `preampStep` per frame (#364). */
    private var preampTarget = 1.0
    private var preampStep = 0.0
    /** Gains that wait for the preamp to have gone down: raised before it, they would clip. */
    private var waiting: List<EqFilterSpec>? = null
    private var stages: Array<Biquad> = emptyArray()
    private var output: ByteBuffer = EMPTY

    /** New input format. PCM encodings other than the four handled leave the equalizer off. */
    fun configure(pcmEncoding: Int, sampleRate: Int, channelCount: Int) {
        val supported = pcmEncoding in SUPPORTED && sampleRate > 0 && channelCount > 0
        if (!supported) {
            Log.w(TAG, "format $pcmEncoding not supported: equalizer inactive")
        }
        encoding = if (supported) pcmEncoding else C.ENCODING_INVALID
        rate = sampleRate
        channels = channelCount
        reset()
    }

    /** Compressed stream (offload): nothing to equalize. */
    fun disable() {
        encoding = C.ENCODING_INVALID
        reset()
    }

    /**
     * New configuration, seek or flush: coefficients recomputed for the current sample rate at
     * the next buffer, filter memory reset to zero.
     */
    fun reset() {
        applied = null
        stages = emptyArray()
        setPreamp(1.0)
    }

    /**
     * Equalized copy of `input`'s remaining bytes, `input` then consumed; `null` when there is
     * nothing to do (no profile, unsupported format, empty buffer): pass `input` on as is. The
     * returned buffer is reused by the next call: the caller hands it over until it is consumed.
     */
    fun process(input: ByteBuffer): ByteBuffer? {
        if (encoding == C.ENCODING_INVALID || !input.hasRemaining()) return null
        val spec = profile
        if (spec !== applied) {
            // `Playback` hands over a new, often equal, object with each gain change: once
            // compared, it is kept, so the next buffers compare references only (#276).
            if (spec != applied) apply(spec) else applied = spec
        }
        // Nothing to change (no profile, flat or invalid one): the input goes on as is (#276).
        if (spec == null || atRest()) return null
        val size = input.remaining()
        if (output.capacity() < size) {
            output = ByteBuffer.allocateDirect(size).order(ByteOrder.LITTLE_ENDIAN)
        } else {
            output.clear()
        }
        // PCM in Media3's encodings is little-endian whatever the buffer's own byte order. Read
        // in place, its order put back after: no `duplicate()` per buffer (#276).
        val src = input
        val order = src.order()
        src.order(ByteOrder.LITTLE_ENDIAN)
        val out = output
        var c = 0
        when (encoding) {
            C.ENCODING_PCM_16BIT -> while (src.remaining() >= 2) {
                val s = process(c, src.getShort() / 32768.0) * 32768.0
                out.putShort(s.coerceIn(-32768.0, 32767.0).toInt().toShort())
                c = if (c + 1 == channels) 0 else c + 1
            }
            C.ENCODING_PCM_24BIT -> while (src.remaining() >= 3) {
                val raw = (src.get().toInt() and 0xFF) or
                    ((src.get().toInt() and 0xFF) shl 8) or
                    (src.get().toInt() shl 16)
                val s = (process(c, raw / 8388608.0) * 8388608.0)
                    .coerceIn(-8388608.0, 8388607.0).toInt()
                out.put(s.toByte())
                out.put((s shr 8).toByte())
                out.put((s shr 16).toByte())
                c = if (c + 1 == channels) 0 else c + 1
            }
            C.ENCODING_PCM_32BIT -> while (src.remaining() >= 4) {
                val s = process(c, src.getInt() / 2147483648.0) * 2147483648.0
                out.putInt(s.coerceIn(-2147483648.0, 2147483647.0).toLong().toInt())
                c = if (c + 1 == channels) 0 else c + 1
            }
            else -> while (src.remaining() >= 4) {
                val s = process(c, src.getFloat().toDouble())
                out.putFloat(s.coerceIn(-1.0, 1.0).toFloat())
                c = if (c + 1 == channels) 0 else c + 1
            }
        }
        src.position(src.limit())
        src.order(order)
        out.flip()
        return out
    }

    private fun process(channel: Int, sample: Double): Double {
        // A non-finite sample would stay in the filters' memory and silence the rest of the
        // track (#268): it plays as silence, alone.
        if (!sample.isFinite()) return 0.0
        if (channel == 0 && preampLinear != preampTarget) stepPreamp()
        var s = sample * preampLinear
        for (stage in stages) s = stage.process(channel, s)
        return s
    }

    private fun setPreamp(gain: Double) {
        preampLinear = gain
        preampTarget = gain
        waiting = null
    }

    private fun stepPreamp() {
        val next = preampLinear + preampStep
        // A step too small to change it would never get there.
        val done = next == preampLinear || if (preampStep > 0) next >= preampTarget else next <= preampTarget
        preampLinear = if (done) preampTarget else next
        if (done) waiting?.let(::tune)
    }

    /** Gives the running filters the gains of `filters`, the same ones otherwise. */
    private fun tune(filters: List<EqFilterSpec>) {
        waiting = null
        for (i in stages.indices) stages[i].tune(filters[i].gain)
    }

    /** Output equal to the input: 0 dB everywhere, and nothing left in the filters' memory. */
    private fun atRest(): Boolean =
        preampLinear == 1.0 && preampTarget == 1.0 && stages.all { it.atRest() }

    /**
     * New profile. Same filters with other gains, as when a slider moves (#364): they keep their
     * memory and the preamp slides, a new memory or a jump of the preamp would click.
     */
    private fun apply(spec: EqSpec?) {
        val playing = applied != null
        applied = spec
        if (spec == null) {
            stages = emptyArray()
            setPreamp(1.0)
            return
        }
        val rate = rate.toDouble()
        // The preamp in dB may be finite and its gain not (#351).
        val gain = 10.0.pow(spec.preamp / 20.0)
        if (rate <= 0.0 || channels <= 0 || !gain.isFinite()) {
            stages = emptyArray()
            setPreamp(1.0)
            return
        }
        // Non-finite, non-positive Q/freq, or >= Nyquist are ignored. A 0 dB filter is kept, for
        // the slider that may move it.
        val filters = spec.filters.filter {
            it.gain.isFinite() &&
                it.freq.isFinite() &&
                it.freq > 0.0 &&
                it.freq < rate * 0.49 &&
                it.q.isFinite() &&
                it.q > 0.0
        }
        if (playing && stages.size == filters.size && stages.indices.all { stages[it].fits(filters[it]) }) {
            preampTarget = gain
            preampStep = (gain - preampLinear) / (rate * PREAMP_SLIDE_S)
            if (gain < preampLinear) waiting = filters else tune(filters)
            return
        }
        setPreamp(gain)
        stages = filters.map { Biquad(it, rate, channels) }.toTypedArray()
        Log.i(
            TAG,
            "equalizer: ${stages.size} filters at ${rate.toInt()} Hz, " +
                "preamp ${spec.preamp} dB, ${encodingName(encoding)}",
        )
    }

    /** Biquad in transposed direct form II, one memory per channel. */
    private class Biquad(private val f: EqFilterSpec, private val rate: Double, channels: Int) {
        private var b0 = 1.0
        private var b1 = 0.0
        private var b2 = 0.0
        private var a1 = 0.0
        private var a2 = 0.0
        private val z1 = DoubleArray(channels)
        private val z2 = DoubleArray(channels)

        init {
            tune(f.gain)
        }

        /** Same filter as `other`, whatever the gain. */
        fun fits(other: EqFilterSpec): Boolean =
            f.kind == other.kind && f.freq == other.freq && f.q == other.q

        /** At 0 dB, what is left of the previous gain fades out: below -180 dB, it is over. */
        fun atRest(): Boolean =
            b0 == 1.0 && b1 == a1 && b2 == a2 &&
                z1.all { abs(it) < 1e-9 } && z2.all { abs(it) < 1e-9 }

        /** Coefficients for `gain` dB, memory untouched. */
        fun tune(gain: Double) {
            val a = 10.0.pow(gain / 40.0)
            val w0 = 2 * PI * f.freq / rate
            val cw = cos(w0)
            val alpha = sin(w0) / (2 * f.q)
            val s = 2 * sqrt(a) * alpha
            val c = when (f.kind) {
                "lowShelf" -> doubleArrayOf(
                    a * ((a + 1) - (a - 1) * cw + s),
                    2 * a * ((a - 1) - (a + 1) * cw),
                    a * ((a + 1) - (a - 1) * cw - s),
                    (a + 1) + (a - 1) * cw + s,
                    -2 * ((a - 1) + (a + 1) * cw),
                    (a + 1) + (a - 1) * cw - s,
                )
                "highShelf" -> doubleArrayOf(
                    a * ((a + 1) + (a - 1) * cw + s),
                    -2 * a * ((a - 1) + (a + 1) * cw),
                    a * ((a + 1) + (a - 1) * cw - s),
                    (a + 1) - (a - 1) * cw + s,
                    2 * ((a - 1) - (a + 1) * cw),
                    (a + 1) - (a - 1) * cw - s,
                )
                else -> doubleArrayOf(
                    1 + alpha * a,
                    -2 * cw,
                    1 - alpha * a,
                    1 + alpha / a,
                    -2 * cw,
                    1 - alpha / a,
                )
            }
            if (c[3].isFinite() && c[3] != 0.0) {
                b0 = c[0] / c[3]
                b1 = c[1] / c[3]
                b2 = c[2] / c[3]
                a1 = c[4] / c[3]
                a2 = c[5] / c[3]
            } else {
                b0 = 1.0
                b1 = 0.0
                b2 = 0.0
                a1 = 0.0
                a2 = 0.0
            }
        }

        fun process(ch: Int, x: Double): Double {
            val y = b0 * x + z1[ch]
            z1[ch] = b1 * x - a1 * y + z2[ch]
            z2[ch] = b2 * x - a2 * y
            return y
        }
    }

    private companion object {
        const val TAG = "SeaglassPlayback"
        /** Time the preamp takes to reach a new gain, in seconds. */
        const val PREAMP_SLIDE_S = 0.01
        val EMPTY: ByteBuffer = ByteBuffer.allocateDirect(0).order(ByteOrder.LITTLE_ENDIAN)
        val SUPPORTED = setOf(
            C.ENCODING_PCM_16BIT,
            C.ENCODING_PCM_24BIT,
            C.ENCODING_PCM_32BIT,
            C.ENCODING_PCM_FLOAT,
        )

        fun encodingName(encoding: Int): String = when (encoding) {
            C.ENCODING_PCM_16BIT -> "s16"
            C.ENCODING_PCM_24BIT -> "s24"
            C.ENCODING_PCM_32BIT -> "s32"
            C.ENCODING_PCM_FLOAT -> "float"
            else -> "none"
        }
    }
}

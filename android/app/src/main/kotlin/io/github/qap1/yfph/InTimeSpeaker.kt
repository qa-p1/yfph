package io.github.qap1.yfph

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTimestamp
import android.media.AudioTrack
import android.os.Process
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * This phone as one of several speakers. Rust knows which sound belongs to which moment; this asks for it and
 * says when it will be heard. The other side is `rust/bridge/src/speaker.rs`.
 */
class InTimeSpeaker {
    @Volatile
    private var track: AudioTrack? = null

    fun start(): Boolean {
        stop()
        val t = try {
            System.loadLibrary("yfph_bridge")
            val format = AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                .setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                .build()
            val least = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_FLOAT)
            AudioTrack(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
                format,
                maxOf(least, PIECE * FRAME * 2),
                AudioTrack.MODE_STREAM,
                0,
            ).also { it.play() }
        } catch (_: Throwable) {
            return false
        }
        track = t
        Thread({ run(t) }, "speaker in time").start()
        return true
    }

    private fun run(t: AudioTrack) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val piece = ByteBuffer.allocateDirect(PIECE * FRAME).order(ByteOrder.nativeOrder())
        val stamp = AudioTimestamp()
        var written = 0L
        while (track === t) {
            // How long it takes until what is written now leaves the speaker.
            val played = if (t.getTimestamp(stamp) && stamp.nanoTime > 0) {
                stamp.framePosition + (System.nanoTime() - stamp.nanoTime) * RATE / 1e9
            } else {
                (t.playbackHeadPosition.toLong() and 0xffffffffL).toDouble()
            }
            val later = ((written - played) * 1000.0 / RATE).coerceIn(0.0, 1000.0)
            piece.clear()
            fill(piece, PIECE, later, RATE.toDouble())
            val n = t.write(piece, PIECE * FRAME, AudioTrack.WRITE_BLOCKING)
            if (n < 0) break
            written += n / FRAME
        }
        runCatching { t.stop() }
        runCatching { t.release() }
    }

    fun stop() {
        track = null
    }

    companion object {
        private const val RATE = 48000

        /** Ten milliseconds. */
        private const val PIECE = 480

        /** Left and right, four bytes each. */
        private const val FRAME = 8

        /** Fills [buffer] with [frames] pairs that are heard in [later] milliseconds. */
        @JvmStatic
        private external fun fill(buffer: ByteBuffer, frames: Int, later: Double, rate: Double)
    }
}

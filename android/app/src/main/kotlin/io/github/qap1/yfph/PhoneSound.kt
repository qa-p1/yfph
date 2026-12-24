package io.github.qap1.yfph

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.EventChannel

/**
 * The sound of the apps on this phone, in pieces of 10 ms: 48 kHz, two channels, 16 bits. Apps can
 * forbid it, and calls are never in it.
 */
class PhoneSound(private val app: Context) : EventChannel.StreamHandler {
    private val main = Handler(Looper.getMainLooper())
    private var sink: EventChannel.EventSink? = null
    private var projection: MediaProjection? = null

    @Volatile
    private var record: AudioRecord? = null

    override fun onListen(arguments: Any?, to: EventChannel.EventSink?) {
        sink = to
    }

    override fun onCancel(arguments: Any?) {
        sink = null
    }

    @SuppressLint("MissingPermission")
    fun start(grant: Intent): Boolean {
        stop()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
        val m = app.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val r = try {
            val p = m.getMediaProjection(Activity.RESULT_OK, grant) ?: return false
            projection = p
            p.registerCallback(
                object : MediaProjection.Callback() {
                    override fun onStop() {
                        // Ended from the system's own bar.
                        if (projection === p) {
                            stop()
                            sink?.endOfStream()
                        }
                    }
                },
                main,
            )
            AudioRecord.Builder()
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(48000)
                        .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
                        .build(),
                )
                .setBufferSizeInBytes(4 * PIECE)
                .setAudioPlaybackCaptureConfig(
                    AudioPlaybackCaptureConfiguration.Builder(p)
                        .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                        .addMatchingUsage(AudioAttributes.USAGE_GAME)
                        .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                        .build(),
                )
                .build()
                .also { it.startRecording() }
        } catch (_: Exception) {
            stop()
            return false
        }
        record = r
        Thread({ run(r) }, "phone sound").start()
        return true
    }

    private fun run(r: AudioRecord) {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_AUDIO)
        while (record === r) {
            val piece = ByteArray(PIECE)
            var n = 0
            while (n < PIECE && record === r) {
                val got = r.read(piece, n, PIECE - n)
                if (got <= 0) return
                n += got
            }
            if (n == PIECE) main.post { sink?.success(piece) }
        }
    }

    fun stop() {
        val (r, p) = record to projection
        record = null
        projection = null
        runCatching { r?.stop() }
        runCatching { r?.release() }
        runCatching { p?.stop() }
    }

    private companion object {
        const val PIECE = 480 * 2 * 2
    }
}

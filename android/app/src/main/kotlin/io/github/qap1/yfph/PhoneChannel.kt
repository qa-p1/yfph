package io.github.qap1.yfph

import android.app.Activity
import android.app.Dialog
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.media.RingtoneManager
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.MediaController
import android.widget.VideoView
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/** What only Android itself knows or can do. The other side is `lib/core/phone_system.dart`. */
class PhoneChannel(private val activity: Activity, messenger: BinaryMessenger) :
    MethodChannel.MethodCallHandler, EventChannel.StreamHandler {
    private val main = Handler(Looper.getMainLooper())
    private val app: Context = activity.applicationContext
    private val audio = app.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private val methods = MethodChannel(messenger, "yfph/phone")
    private val events = EventChannel(messenger, "yfph/phone/events")
    private val pcm = EventChannel(messenger, "yfph/phone/sound")
    private var sink: EventChannel.EventSink? = null
    private val sound = PhoneSound(app)
    private val speaker = Speaker(app)
    private val inTime = InTimeSpeaker()
    val tags = Tags(activity, ::tell)

    var wantsVolumeKeys = false
        private set

    private var player: MediaPlayer? = null
    private var ringer: MediaPlayer? = null
    private var loudness = -1
    private var castResult: MethodChannel.Result? = null
    private var castGranted: Intent? = null

    init {
        methods.setMethodCallHandler(this)
        events.setStreamHandler(this)
        pcm.setStreamHandler(sound)
    }

    /** Tells the app something, from any thread. */
    fun tell(kind: String, value: Any?) {
        main.post { sink?.success(mapOf("k" to kind, "v" to value)) }
    }

    fun close() {
        speaker.close()
        inTime.stop()
        methods.setMethodCallHandler(null)
        events.setStreamHandler(null)
        pcm.setStreamHandler(null)
        onCancel(null)
        sound.stop()
        play(null, null)
        loop(null)
        recorded()
        ring(false)
    }

    // What the phone tells by itself.

    private val devices = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>?) = tellHeadphones()
        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>?) = tellHeadphones()
    }

    private fun tellHeadphones() {
        val worn = audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any {
            when (it.type) {
                AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                AudioDeviceInfo.TYPE_WIRED_HEADSET,
                AudioDeviceInfo.TYPE_USB_HEADSET,
                AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
                AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
                AudioDeviceInfo.TYPE_HEARING_AID,
                26, // TYPE_BLE_HEADSET
                -> true
                else -> false
            }
        }
        tell("headphones", worn)
    }

    private var heat: Any? = null

    private fun followHeat(on: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        val power = app.getSystemService(Context.POWER_SERVICE) as PowerManager
        (heat as? PowerManager.OnThermalStatusChangedListener)?.let(power::removeThermalStatusListener)
        heat = null
        if (!on) return
        val l = PowerManager.OnThermalStatusChangedListener {
            tell("hot", it >= PowerManager.THERMAL_STATUS_SEVERE)
        }
        power.addThermalStatusListener(l)
        heat = l
    }

    /** Do not disturb. False when the person has not allowed it yet. */
    private fun quiet(on: Boolean): Boolean {
        val notes = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (!notes.isNotificationPolicyAccessGranted) return false
        notes.setInterruptionFilter(
            if (on) {
                NotificationManager.INTERRUPTION_FILTER_PRIORITY
            } else {
                NotificationManager.INTERRUPTION_FILTER_ALL
            },
        )
        return true
    }

    /** The words in a photo, line by line. Runs on the phone. */
    private fun readText(photo: ByteArray?, result: MethodChannel.Result) {
        val picture = photo?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
            ?: return result.error("photo", null, null)
        val reader = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
        reader.process(InputImage.fromBitmap(picture, 0))
            .addOnSuccessListener { got ->
                result.success(
                    got.textBlocks.map { block ->
                        val at = block.boundingBox
                        mapOf(
                            "text" to block.text,
                            "x" to (at?.left ?: 0) / picture.width.toDouble(),
                            "y" to (at?.top ?: 0) / picture.height.toDouble(),
                        )
                    },
                )
            }
            .addOnFailureListener { result.error("read", it.message, null) }
            .addOnCompleteListener { reader.close() }
    }

    /** A call through the phone network. Other apps' calls are not told apart from yfph's own mic. */
    private var inCall = false
    private val lookForCall = object : Runnable {
        override fun run() {
            val now = audio.mode == AudioManager.MODE_IN_CALL || audio.mode == AudioManager.MODE_RINGTONE
            if (now != inCall) {
                inCall = now
                tell("call", now)
            }
            main.postDelayed(this, 1500)
        }
    }

    override fun onListen(arguments: Any?, to: EventChannel.EventSink?) {
        sink = to
        audio.registerAudioDeviceCallback(devices, main)
        tellHeadphones()
        followHeat(true)
        main.post(lookForCall)
        NoteService.listener = ::tell
        tags.opened(activity.intent)
    }

    override fun onCancel(arguments: Any?) {
        NoteService.listener = null
        main.removeCallbacks(lookForCall)
        followHeat(false)
        audio.unregisterAudioDeviceCallback(devices)
        light(false)
        sink = null
    }

    private val room = object : SensorEventListener {
        private var told = -100f
        override fun onSensorChanged(e: SensorEvent) {
            val lux = e.values.firstOrNull() ?: return
            if (kotlin.math.abs(lux - told) < 0.5f) return
            told = lux
            tell("light", lux.toDouble())
        }

        override fun onAccuracyChanged(s: Sensor?, a: Int) = Unit
    }

    private fun light(on: Boolean): Boolean {
        val sensors = app.getSystemService(Context.SENSOR_SERVICE) as SensorManager
        sensors.unregisterListener(room)
        val s = sensors.getDefaultSensor(Sensor.TYPE_LIGHT) ?: return false
        return on && sensors.registerListener(room, s, SensorManager.SENSOR_DELAY_NORMAL)
    }

    // What the app asks for.

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "speaker.start" -> result.success(inTime.start())
            "speaker.stop" -> {
                inTime.stop()
                result.success(null)
            }
            "vibrate" -> {
                vibrate(call.argument<Int>("small") ?: 0, call.argument<Int>("large") ?: 0)
                result.success(null)
            }
            "play" -> play(call.argument("path"), result)
            "loop" -> {
                loop(call.arguments as? String)
                result.success(null)
            }
            "voice.record" -> result.success(record(call.arguments as? String))
            "voice.done" -> result.success(recorded())
            "voice.speak" -> speaker.say(
                call.argument("text") ?: "",
                call.argument("lang") ?: "",
                result,
            )
            "film" -> {
                film(call.arguments as? String)
                result.success(null)
            }
            "ring" -> {
                ring(call.arguments == true)
                result.success(null)
            }
            "light" -> result.success(light(call.arguments == true))
            "volume_keys" -> {
                wantsVolumeKeys = call.arguments == true
                result.success(null)
            }
            "access" -> result.success(
                mapOf(
                    "touch" to (TouchService.running != null),
                    "notes" to NoteService.allowed(app),
                    "sound" to (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q),
                ),
            )
            "dial" -> result.success(dial(call.arguments as? String ?: ""))
            "settings" -> {
                openSettings(call.arguments as? String)
                result.success(null)
            }
            "nudge" -> {
                nudge(call.argument("title"), call.argument("text"))
                result.success(null)
            }
            "quiet" -> result.success(quiet(call.arguments == true))
            "tags" -> {
                tags.listen(call.argument<Boolean>("on") == true, call.argument("write"))
                result.success(tags.state)
            }
            "read_text" -> readText(call.arguments as? ByteArray, result)
            "cast.ask" -> askCast(result)
            "cast.sound" -> {
                val grant = castGranted
                castGranted = null
                result.success(grant != null && sound.start(grant))
            }
            "cast.stop" -> {
                sound.stop()
                result.success(null)
            }
            "touch" -> result.success(TouchService.running?.touch(call) ?: false)
            "pointer" -> {
                TouchService.running?.pointer(
                    call.argument<Boolean>("on") == true,
                    call.argument<Double>("x") ?: 0.0,
                    call.argument<Double>("y") ?: 0.0,
                )
                result.success(null)
            }
            "key" -> result.success(TouchService.running?.key(call.arguments as? String ?: "") ?: false)
            "text" -> result.success(TouchService.running?.type(call.arguments as? String ?: "") ?: false)
            "notes" -> result.success(NoteService.running?.all() ?: emptyList<Any>())
            "note.reply" -> result.success(
                NoteService.running?.reply(
                    call.argument<String>("key") ?: "",
                    call.argument<String>("text") ?: "",
                ) ?: false,
            )
            "note.dismiss" -> result.success(NoteService.running?.dismiss(call.arguments as? String ?: "") ?: false)
            "call.do" -> result.success(
                NoteService.running?.call(
                    call.argument<String>("key") ?: "",
                    call.argument<String>("do") == "answer",
                ) ?: false,
            )
            else -> result.notImplemented()
        }
    }

    private val shaker: Vibrator by lazy {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            (app.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
        } else {
            @Suppress("DEPRECATION")
            app.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
        }
    }

    /** Both motors of a controller on the one of a phone, until the game says something else. */
    private fun vibrate(small: Int, large: Int) {
        val much = maxOf(large, small * 2 / 3).coerceIn(0, 255)
        if (much == 0) {
            shaker.cancel()
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val strength = if (shaker.hasAmplitudeControl()) much else VibrationEffect.DEFAULT_AMPLITUDE
            shaker.vibrate(VibrationEffect.createOneShot(1000, strength))
        } else {
            @Suppress("DEPRECATION")
            shaker.vibrate(1000)
        }
    }

    /** Plays a file and answers when it is over. A new one ends the one before. */
    private fun play(path: String?, result: MethodChannel.Result?) {
        player?.release()
        player = null
        if (path == null) {
            result?.success(null)
            return
        }
        var open = result
        fun over() {
            open?.success(null)
            open = null
        }
        try {
            player = MediaPlayer().apply {
                setDataSource(path)
                setOnCompletionListener { over() }
                setOnErrorListener { _, _, _ ->
                    over()
                    true
                }
                prepare()
                start()
            }
        } catch (_: Exception) {
            over()
        }
    }

    private var looper: MediaPlayer? = null

    /** A lullaby: again and again, without a gap, until null. */
    private fun loop(path: String?) {
        looper?.release()
        looper = null
        if (path == null) return
        looper = runCatching {
            MediaPlayer().apply {
                setDataSource(path)
                isLooping = true
                prepare()
                start()
            }
        }.getOrNull()
    }

    private var recorder: MediaRecorder? = null

    /** A few words, as an m4a file. False when the microphone is not allowed or busy. */
    private fun record(path: String?): Boolean {
        recorded()
        if (path == null) return false
        val r = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            MediaRecorder(app)
        } else {
            @Suppress("DEPRECATION")
            MediaRecorder()
        }
        return try {
            r.setAudioSource(MediaRecorder.AudioSource.MIC)
            r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            r.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            r.setAudioSamplingRate(44_100)
            r.setAudioEncodingBitRate(96_000)
            r.setOutputFile(path)
            r.prepare()
            r.start()
            recorder = r
            true
        } catch (_: Exception) {
            r.release()
            false
        }
    }

    /** Ends it. False when nothing was recorded, as after a very short tap. */
    private fun recorded(): Boolean {
        val r = recorder ?: return false
        recorder = null
        val ok = runCatching { r.stop() }.isSuccess
        r.release()
        return ok
    }

    /** Shows a film on the whole screen, with sound and a bar to jump in it. */
    private fun film(path: String?) {
        if (path == null) return
        val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
        val video = VideoView(activity)
        val bar = MediaController(activity)
        bar.setAnchorView(video)
        video.setMediaController(bar)
        val room = FrameLayout(activity)
        room.addView(
            video,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER,
            ),
        )
        dialog.setContentView(room)
        dialog.setOnDismissListener { video.stopPlayback() }
        video.setOnCompletionListener { dialog.dismiss() }
        video.setVideoPath(path)
        dialog.show()
        video.start()
    }

    /** As loud as the phone can, also when it is on silent, to be found under a pillow. */
    private fun ring(on: Boolean) {
        ringer?.release()
        ringer = null
        shaker.cancel()
        if (loudness >= 0) {
            runCatching { audio.setStreamVolume(AudioManager.STREAM_ALARM, loudness, 0) }
            loudness = -1
        }
        if (!on) return
        val tune = RingtoneManager.getActualDefaultRingtoneUri(app, RingtoneManager.TYPE_RINGTONE)
            ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
        loudness = audio.getStreamVolume(AudioManager.STREAM_ALARM)
        runCatching {
            audio.setStreamVolume(AudioManager.STREAM_ALARM, audio.getStreamMaxVolume(AudioManager.STREAM_ALARM), 0)
        }
        try {
            ringer = MediaPlayer().apply {
                setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build())
                setDataSource(app, tune)
                isLooping = true
                prepare()
                start()
            }
        } catch (_: Exception) {
            ringer = null
        }
        val beat = longArrayOf(0, 700, 500)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            shaker.vibrate(VibrationEffect.createWaveform(beat, 0))
        } else {
            @Suppress("DEPRECATION")
            shaker.vibrate(beat, 0)
        }
    }

    /** A notification that opens yfph. Without a title it goes away. */
    private fun nudge(title: String?, text: String?) {
        val notes = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (title == null) {
            notes.cancel(NUDGE)
            return
        }
        val b = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            notes.createNotificationChannel(
                NotificationChannel("nudge", "Your computer asks", NotificationManager.IMPORTANCE_HIGH),
            )
            Notification.Builder(app, "nudge")
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(app).setPriority(Notification.PRIORITY_HIGH)
        }
        val open = PendingIntent.getActivity(
            app,
            0,
            Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        b.setSmallIcon(R.drawable.ic_launcher_monochrome)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setAutoCancel(true)
        runCatching { notes.notify(NUDGE, b.build()) }
    }

    /// Opens the phone app with the number in it. The person there still says yes.
    private fun dial(number: String): Boolean = try {
        activity.startActivity(Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", number, null)))
        true
    } catch (_: Exception) {
        false
    }

    private fun openSettings(page: String?) {
        val own = Uri.fromParts("package", app.packageName, null)
        val intent = when (page) {
            "touch" -> Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
            "quiet" -> Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS)
            "nfc" -> Intent(Settings.ACTION_NFC_SETTINGS)
            "notes" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS).putExtra(
                    Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME,
                    ComponentName(app, NoteService::class.java).flattenToString(),
                )
            } else {
                Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
            }
            else -> Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, own)
        }
        try {
            activity.startActivity(intent)
        } catch (_: Exception) {
            activity.startActivity(Intent(Settings.ACTION_SETTINGS))
        }
    }

    // Sound of other apps needs the same question as a picture of the screen.

    private fun askCast(result: MethodChannel.Result) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || castResult != null) {
            result.success(false)
            return
        }
        castResult = result
        val m = app.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        @Suppress("DEPRECATION")
        activity.startActivityForResult(m.createScreenCaptureIntent(), CAST)
    }

    fun onResult(request: Int, code: Int, data: Intent?): Boolean {
        if (request != CAST) return false
        castGranted = data.takeIf { code == Activity.RESULT_OK }
        castResult?.success(castGranted != null)
        castResult = null
        return true
    }

    private companion object {
        const val CAST = 7041
        const val NUDGE = 7042
    }
}

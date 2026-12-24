package io.github.qap1.yfph

import android.annotation.SuppressLint
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothClass
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHidDevice
import android.bluetooth.BluetoothHidDeviceAppSdpSettings
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.annotation.RequiresApi
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.Executors

/**
 * The phone as a Bluetooth keyboard and mouse, for Android 9 and newer. Some makers take this out of
 * their phones; then `show` answers with `off`.
 */
@SuppressLint("MissingPermission")
class HidBridge(
    private val activity: Activity,
    messenger: BinaryMessenger,
    private val tell: (kind: String, value: Any?) -> Unit,
) : MethodChannel.MethodCallHandler {
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val methods = MethodChannel(messenger, "io.github.qap1.yfph/hid").also { it.setMethodCallHandler(this) }
    private val adapter: BluetoothAdapter? =
        (activity.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter

    // Kept as the plain type, so that older systems can load this class.
    private var hid: BluetoothProfile? = null
    private var host: BluetoothDevice? = null
    private var ready = false

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P || adapter == null) {
            if (call.method == "show") result.success("old") else result.success(null)
            return
        }
        try {
            when (call.method) {
                "show" -> show(call.argument<String>("name") ?: "yfph keyboard", result)
                "visible" -> {
                    // Android asks, and shows this phone to others for five minutes.
                    activity.startActivity(
                        Intent(BluetoothAdapter.ACTION_REQUEST_DISCOVERABLE)
                            .putExtra(BluetoothAdapter.EXTRA_DISCOVERABLE_DURATION, 300),
                    )
                    result.success(null)
                }
                "hosts" -> result.success(hosts())
                "connect" -> {
                    val to = adapter.getRemoteDevice(call.arguments as String)
                    val dev = hid as? BluetoothHidDevice
                    host?.takeIf { it != to }?.let { dev?.disconnect(it) }
                    result.success(dev?.connect(to) ?: false)
                }
                "hide" -> {
                    hide()
                    result.success(null)
                }
                "sendReport" -> {
                    val (dev, to) = hid as? BluetoothHidDevice to host
                    val id = call.argument<Int>("id") ?: 0
                    val data = call.argument<ByteArray>("data")
                    result.success(dev != null && to != null && data != null && dev.sendReport(to, id, data))
                }
                else -> result.notImplemented()
            }
        } catch (_: SecurityException) {
            result.success(if (call.method == "show") "denied" else null)
        }
    }

    @RequiresApi(Build.VERSION_CODES.P)
    private fun show(name: String, result: MethodChannel.Result) {
        if (adapter?.isEnabled != true) {
            result.success("bluetooth_off")
            return
        }
        if (ready) {
            result.success("on")
            return
        }
        var open: MethodChannel.Result? = result
        fun answer(s: String) = main.post {
            open?.success(s)
            open = null
        }
        // Phones without the feature never answer at all.
        main.postDelayed({ answer("off") }, 6000)
        val asked = adapter.getProfileProxy(
            activity.applicationContext,
            object : BluetoothProfile.ServiceListener {
                override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) {
                    val dev = proxy as? BluetoothHidDevice ?: return
                    hid = dev
                    val about = BluetoothHidDeviceAppSdpSettings(
                        name,
                        "Keyboard and mouse",
                        "yfph",
                        BluetoothHidDevice.SUBCLASS1_COMBO,
                        DESCRIPTOR,
                    )
                    val ok = runCatching { dev.registerApp(about, null, null, worker, callback(::answer)) }
                    if (ok.getOrDefault(false) != true) answer("off")
                }

                override fun onServiceDisconnected(profile: Int) {
                    hid = null
                    ready = false
                    use(null)
                }
            },
            BluetoothProfile.HID_DEVICE,
        )
        if (!asked) answer("off")
    }

    @RequiresApi(Build.VERSION_CODES.P)
    private fun callback(answer: (String) -> Unit) = object : BluetoothHidDevice.Callback() {
        override fun onAppStatusChanged(plugged: BluetoothDevice?, registered: Boolean) {
            ready = registered
            if (registered) answer("on") else use(null)
        }

        override fun onConnectionStateChanged(device: BluetoothDevice, state: Int) {
            when (state) {
                BluetoothProfile.STATE_CONNECTED -> use(device)
                BluetoothProfile.STATE_DISCONNECTED -> if (host == device) use(null)
            }
        }

        override fun onGetReport(device: BluetoothDevice, type: Byte, id: Byte, size: Int) {
            val empty = ByteArray(when (id.toInt()) { 1 -> 8; 2 -> 4; 4 -> 9; else -> 2 })
            (hid as? BluetoothHidDevice)?.replyReport(device, type, id, empty)
        }
    }

    private fun use(d: BluetoothDevice?) {
        host = d
        tell("hid", hosts())
    }

    /** Computers, TVs and tablets that were paired with this phone. */
    private fun hosts(): List<Map<String, Any?>> = try {
        adapter?.bondedDevices.orEmpty().filter {
            when (it.bluetoothClass?.majorDeviceClass) {
                BluetoothClass.Device.Major.COMPUTER,
                BluetoothClass.Device.Major.PHONE,
                BluetoothClass.Device.Major.AUDIO_VIDEO,
                -> it.bluetoothClass?.hasService(BluetoothClass.Service.AUDIO) != true || isTv(it) ||
                    it.bluetoothClass?.majorDeviceClass == BluetoothClass.Device.Major.COMPUTER
                else -> it == host
            }
        }.map {
            mapOf(
                "address" to it.address,
                "name" to (it.name ?: "Unnamed device"),
                "tv" to isTv(it),
                "on" to (it == host),
            )
        }
    } catch (_: SecurityException) {
        emptyList()
    }

    private fun isTv(d: BluetoothDevice) = d.bluetoothClass?.deviceClass in setOf(
        BluetoothClass.Device.AUDIO_VIDEO_VIDEO_DISPLAY_AND_LOUDSPEAKER,
        BluetoothClass.Device.AUDIO_VIDEO_VIDEO_MONITOR,
        BluetoothClass.Device.AUDIO_VIDEO_SET_TOP_BOX,
    )

    private fun hide() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return
        val dev = hid as? BluetoothHidDevice ?: return
        runCatching {
            host?.let(dev::disconnect)
            dev.unregisterApp()
        }
        runCatching { adapter?.closeProfileProxy(BluetoothProfile.HID_DEVICE, dev) }
        hid = null
        ready = false
        use(null)
    }

    fun close() {
        methods.setMethodCallHandler(null)
        hide()
        worker.shutdown()
    }

    private companion object {
        private fun bytes(vararg v: Int) = ByteArray(v.size) { v[it].toByte() }

        val DESCRIPTOR = bytes(
            // 1, a keyboard: the modifiers, an empty byte, and up to six keys.
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01,
            0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02,
            0x95, 0x01, 0x75, 0x08, 0x81, 0x01,
            0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xA4, 0x00, 0x19, 0x00, 0x2A, 0xA4, 0x00, 0x81, 0x00,
            0xC0,
            // 2, a mouse: three buttons, across, down, wheel.
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x02, 0x09, 0x01, 0xA1, 0x00,
            0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02,
            0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x03,
            0x81, 0x06, 0xC0, 0xC0,
            // 3, the keys for sound and films.
            0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03,
            0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A, 0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00,
            0xC0,
            // 4, a gamepad: 16 buttons, the cross, two sticks, two triggers.
            0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, 0x85, 0x04,
            0x05, 0x09, 0x19, 0x01, 0x29, 0x10, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x10, 0x81, 0x02,
            0x05, 0x01, 0x09, 0x39, 0x15, 0x01, 0x25, 0x08, 0x35, 0x00, 0x46, 0x3B, 0x01, 0x65, 0x14,
            0x75, 0x08, 0x95, 0x01, 0x81, 0x42, 0x65, 0x00, 0x45, 0x00,
            0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x09, 0x30, 0x09, 0x31, 0x09, 0x32, 0x09, 0x35, 0x95, 0x04, 0x81, 0x02,
            0x05, 0x02, 0x09, 0xC5, 0x09, 0xC4, 0x95, 0x02, 0x81, 0x02,
            0xC0,
        )
    }
}

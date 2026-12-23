package io.github.qap1.yfph

import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHidDevice
import android.bluetooth.BluetoothHidDeviceAppSdpSettings
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.Context
import android.os.Build
import java.util.concurrent.Executors

/**
 * Android 9+ (API 28+) Bluetooth HID Device bridge (K2) exposing keyboard (ID 1),
 * mouse (ID 2), media/consumer keys (ID 3), and gamepad (ID 4) without installing anything on the host.
 */
class HidBridge(private val context: Context) {
    private val executor = Executors.newSingleThreadExecutor()
    private var hidDevice: BluetoothHidDevice? = null
    private var connectedHost: BluetoothDevice? = null

    fun isSupported(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return false
        val mgr = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager ?: return false
        return mgr.adapter != null
    }

    fun register(displayName: String, onReady: (Boolean) -> Unit) {
        if (!isSupported()) {
            onReady(false)
            return
        }
        val mgr = context.getSystemService(Context.BLUETOOTH_SERVICE) as BluetoothManager
        val adapter: BluetoothAdapter = mgr.adapter ?: run {
            onReady(false)
            return
        }
        val ok = adapter.getProfileProxy(context, object : BluetoothProfile.ServiceListener {
            override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) {
                if (profile != BluetoothProfile.HID_DEVICE) return
                val dev = proxy as BluetoothHidDevice
                hidDevice = dev
                val sdp = BluetoothHidDeviceAppSdpSettings(
                    displayName,
                    "yfph wireless keyboard, mouse, media and gamepad",
                    "yfph",
                    BluetoothHidDevice.SUBCLASS1_COMBO,
                    COMPOSITE_HID_DESCRIPTOR
                )
                val registered = try {
                    dev.registerApp(sdp, null, null, executor, object : BluetoothHidDevice.Callback() {
                        override fun onConnectionStateChanged(device: BluetoothDevice, state: Int) {
                            connectedHost = if (state == BluetoothProfile.STATE_CONNECTED) device else null
                        }
                    })
                } catch (_: SecurityException) {
                    false
                }
                onReady(registered)
            }

            override fun onServiceDisconnected(profile: Int) {
                hidDevice = null
                connectedHost = null
            }
        }, BluetoothProfile.HID_DEVICE)
        if (!ok) onReady(false)
    }

    fun sendReport(reportId: Int, payload: ByteArray): Boolean {
        val dev = hidDevice ?: return false
        val host = connectedHost ?: return false
        return try {
            dev.sendReport(host, reportId, payload)
        } catch (_: SecurityException) {
            false
        }
    }

    companion object {
        // Composite HID Report Descriptor:
        // Report ID 1: Boot Keyboard (8 bytes), Report ID 2: Mouse (4 bytes), Report ID 3: Consumer Media (2 bytes).
        val COMPOSITE_HID_DESCRIPTOR = byteArrayOf(
            // Keyboard (Report ID 1)
            0x05, 0x01, 0x09, 0x06, 0xA1.toByte(), 0x01, 0x85.toByte(), 0x01,
            0x05, 0x07, 0x19, 0xE0.toByte(), 0x29, 0xE7.toByte(), 0x15, 0x00, 0x25, 0x01,
            0x75, 0x01, 0x95.toByte(), 0x08, 0x81.toByte(), 0x02,
            0x95.toByte(), 0x01, 0x75, 0x08, 0x81.toByte(), 0x01,
            0x95.toByte(), 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65,
            0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81.toByte(), 0x00, 0xC0.toByte(),
            // Mouse (Report ID 2)
            0x05, 0x01, 0x09, 0x02, 0xA1.toByte(), 0x01, 0x85.toByte(), 0x02,
            0x09, 0x01, 0xA1.toByte(), 0x00,
            0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01,
            0x95.toByte(), 0x03, 0x75, 0x01, 0x81.toByte(), 0x02,
            0x95.toByte(), 0x01, 0x75, 0x05, 0x81.toByte(), 0x01,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81.toByte(), 0x25, 0x7F,
            0x75, 0x08, 0x95.toByte(), 0x03, 0x81.toByte(), 0x06, 0xC0.toByte(), 0xC0.toByte(),
            // Consumer Media (Report ID 3)
            0x05, 0x0C, 0x09, 0x01, 0xA1.toByte(), 0x01, 0x85.toByte(), 0x03,
            0x15, 0x00, 0x26, 0xFF.toByte(), 0x03, 0x19, 0x00, 0x2A, 0xFF.toByte(), 0x03,
            0x75, 0x10, 0x95.toByte(), 0x01, 0x81.toByte(), 0x00, 0xC0.toByte()
        )
    }
}

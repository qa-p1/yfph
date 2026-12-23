package io.github.qap1.yfph

import android.content.Intent
import android.view.KeyEvent
import io.flutter.embedding.android.FlutterFragmentActivity
import io.flutter.embedding.engine.FlutterEngine

/** A FragmentActivity, because Android asks for a fingerprint in one. */
class MainActivity : FlutterFragmentActivity() {
    private var phone: PhoneChannel? = null
    private var keyboard: HidBridge? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val messenger = flutterEngine.dartExecutor.binaryMessenger
        val p = PhoneChannel(this, messenger)
        phone = p
        keyboard = HidBridge(this, messenger, p::tell)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        phone?.tags?.opened(intent)
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        keyboard?.close()
        phone?.close()
        keyboard = null
        phone = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    /** While slides are shown, the volume keys go through them. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val p = phone
        val up = event.keyCode == KeyEvent.KEYCODE_VOLUME_UP
        if (p == null || !p.wantsVolumeKeys || !(up || event.keyCode == KeyEvent.KEYCODE_VOLUME_DOWN)) {
            return super.dispatchKeyEvent(event)
        }
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
            p.tell("volume", if (up) "up" else "down")
        } else if (event.action == KeyEvent.ACTION_UP) {
            p.tell("volume", "let")
        }
        return true
    }

    @Deprecated("The framework still calls it")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (phone?.onResult(requestCode, resultCode, data) == true) return
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
    }
}

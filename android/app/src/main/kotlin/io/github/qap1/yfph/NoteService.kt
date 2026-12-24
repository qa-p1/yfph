package io.github.qap1.yfph

import android.app.ActivityOptions
import android.app.Notification
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import java.io.ByteArrayOutputStream

/**
 * Notifications for the computer that this phone is connected to, once the person allowed it in the
 * settings of Android. Nothing of them is written down or logged.
 */
class NoteService : NotificationListenerService() {
    private val icons = HashMap<String, ByteArray?>()

    override fun onListenerConnected() {
        running = this
        listener?.invoke("notes", null)
    }

    override fun onListenerDisconnected() {
        if (running === this) running = null
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val n = sbn?.let(::describe) ?: return
        listener?.invoke("note", n)
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        val key = sbn?.key ?: return
        listener?.invoke("note.gone", key)
    }

    fun all(): List<Map<String, Any?>> =
        runCatching { activeNotifications.orEmpty().mapNotNull(::describe) }.getOrDefault(emptyList())

    private fun find(key: String) =
        runCatching { activeNotifications.orEmpty().firstOrNull { it.key == key } }.getOrNull()

    private fun describe(sbn: StatusBarNotification): Map<String, Any?>? {
        val n = sbn.notification ?: return null
        val x = n.extras ?: return null
        val call = n.category == Notification.CATEGORY_CALL
        if (sbn.packageName == packageName) return null
        if (n.flags and Notification.FLAG_GROUP_SUMMARY != 0) return null
        if (sbn.isOngoing && !call) return null
        val title = x.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (x.getCharSequence(Notification.EXTRA_BIG_TEXT) ?: x.getCharSequence(Notification.EXTRA_TEXT))
            ?.toString().orEmpty()
        if (title.isEmpty() && text.isEmpty()) return null
        return mapOf(
            "key" to sbn.key,
            "app" to label(sbn.packageName),
            "id" to sbn.packageName,
            "icon" to icon(sbn.packageName),
            "title" to title,
            "text" to text,
            "time" to sbn.postTime,
            "reply" to (replyAction(n) != null),
            "lines" to lines(x),
            "call" to if (call) (if (ringing(n)) "ringing" else "active") else null,
        )
    }

    /** What was said before, in apps for messages. */
    private fun lines(x: Bundle): List<Map<String, Any?>> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return emptyList()
        @Suppress("DEPRECATION")
        val raw = x.getParcelableArray(Notification.EXTRA_MESSAGES) ?: return emptyList()
        return raw.toList().takeLast(12).mapNotNull {
            val b = it as? Bundle ?: return@mapNotNull null
            val text = b.getCharSequence("text")?.toString() ?: return@mapNotNull null
            mapOf("text" to text, "who" to b.getCharSequence("sender")?.toString())
        }
    }

    private fun label(pkg: String): String = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
    }.getOrDefault(pkg.substringAfterLast('.'))

    private fun icon(pkg: String): ByteArray? = icons.getOrPut(pkg) {
        runCatching {
            val d = packageManager.getApplicationIcon(pkg)
            val b = Bitmap.createBitmap(72, 72, Bitmap.Config.ARGB_8888)
            d.setBounds(0, 0, 72, 72)
            d.draw(Canvas(b))
            ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        }.getOrNull()
    }

    private fun replyAction(n: Notification) = n.actions?.firstOrNull { a ->
        a.remoteInputs?.any { it.allowFreeFormInput } == true
    }

    fun reply(key: String, text: String): Boolean {
        val action = find(key)?.notification?.let(::replyAction) ?: return false
        val fill = Intent()
        val said = Bundle()
        action.remoteInputs.forEach { said.putCharSequence(it.resultKey, text) }
        RemoteInput.addResultsToIntent(action.remoteInputs, fill, said)
        return send(action.actionIntent, fill)
    }

    fun dismiss(key: String): Boolean = runCatching { cancelNotification(key) }.isSuccess

    // Calls. New apps name the buttons, for others their words have to do.

    private fun named(n: Notification, key: String): PendingIntent? {
        @Suppress("DEPRECATION")
        return n.extras?.getParcelable(key)
    }

    private fun answerButton(n: Notification): PendingIntent? =
        named(n, "android.answerIntent") ?: button(n, ANSWER) ?: n.fullScreenIntent.takeIf { n.actions.isNullOrEmpty() }

    private fun endButton(n: Notification): PendingIntent? =
        named(n, "android.declineIntent") ?: named(n, "android.hangUpIntent") ?: button(n, END)

    private fun button(n: Notification, words: Regex): PendingIntent? =
        n.actions?.firstOrNull { words.containsMatchIn(it.title?.toString().orEmpty().lowercase()) }?.actionIntent

    private fun ringing(n: Notification) = answerButton(n) != null

    fun call(key: String, answer: Boolean): Boolean {
        val n = find(key)?.notification ?: return false
        return (if (answer) answerButton(n) else endButton(n))?.let { send(it, null) } ?: false
    }

    private fun send(to: PendingIntent, fill: Intent?): Boolean = try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val may = ActivityOptions.makeBasic()
                .setPendingIntentBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED)
            to.send(this, 0, fill, null, null, null, may.toBundle())
        } else {
            to.send(this, 0, fill)
        }
        true
    } catch (_: PendingIntent.CanceledException) {
        false
    }

    companion object {
        private val ANSWER = Regex("answer|accept|annehmen|contestar|responder|répondre|accetta|atender|उत्तर|जवाब|स्वीकार")
        private val END = Regex("decline|reject|hang|end|ablehnen|auflegen|rechazar|colgar|refuser|raccrocher|rifiuta|recusar|अस्वीकार|काटें|समाप्त")

        @Volatile
        var running: NoteService? = null
            private set

        @Volatile
        var listener: ((kind: String, value: Any?) -> Unit)? = null

        fun allowed(c: Context): Boolean {
            val on = Settings.Secure.getString(c.contentResolver, "enabled_notification_listeners").orEmpty()
            val me = ComponentName(c, NoteService::class.java)
            return on.split(':').any { ComponentName.unflattenFromString(it) == me }
        }
    }
}

package io.github.qap1.yfph

import android.app.RemoteInput
import android.content.Intent
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification

/**
 * Android NotificationListenerService for P2 (Notifications and calls).
 * Streams active notifications directly over the encrypted link in memory only —
 * notification text is NEVER written to disk or logged.
 */
class YfphNotificationsService : NotificationListenerService() {
    override fun onListenerConnected() {
        super.onListenerConnected()
        instance = this
    }

    override fun onListenerDisconnected() {
        if (instance === this) instance = null
        super.onListenerDisconnected()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val n = sbn ?: return
        val extras = n.notification?.extras ?: return
        val title = extras.getCharSequence("android.title")?.toString() ?: ""
        val text = extras.getCharSequence("android.text")?.toString() ?: ""
        val canReply = n.notification?.actions?.any { it.remoteInputs?.isNotEmpty() == true } == true
        onPosted?.invoke(n.key, n.packageName, title, text, n.postTime, canReply)
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        sbn?.key?.let { onRemoved?.invoke(it) }
    }

    fun dismissByKey(key: String) {
        cancelNotification(key)
    }

    fun replyByKey(key: String, replyText: String): Boolean {
        val active = activeNotifications?.firstOrNull { it.key == key } ?: return false
        val action = active.notification?.actions?.firstOrNull { it.remoteInputs?.isNotEmpty() == true }
            ?: return false
        val input = action.remoteInputs.first()
        val intent = Intent()
        val bundle = Bundle().apply { putCharSequence(input.resultKey, replyText) }
        RemoteInput.addResultsToIntent(arrayOf(input), intent, bundle)
        return try {
            action.actionIntent.send(this, 0, intent)
            true
        } catch (_: Exception) {
            false
        }
    }

    companion object {
        @Volatile
        var instance: YfphNotificationsService? = null
        var onPosted: ((key: String, app: String, title: String, text: String, time: Long, canReply: Boolean) -> Unit)? = null
        var onRemoved: ((key: String) -> Unit)? = null
    }
}

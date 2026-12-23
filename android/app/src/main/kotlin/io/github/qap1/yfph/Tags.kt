package io.github.qap1.yfph

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.nfc.NdefMessage
import android.nfc.NdefRecord
import android.nfc.NfcAdapter
import android.nfc.Tag
import android.nfc.tech.Ndef
import android.nfc.tech.NdefFormatable

/**
 * NFC tags. A tag that can be written gets `yfph://tag/<id>`, so that tapping it opens yfph. Any other
 * tag, like a card, is known by its number while yfph is open.
 */
class Tags(private val activity: Activity, private val tell: (String, Any?) -> Unit) {
    private val nfc: NfcAdapter? = NfcAdapter.getDefaultAdapter(activity)
    private var write: String? = null

    /** `none`, `off` or `on`. */
    val state: String
        get() = when {
            nfc == null -> "none"
            !nfc.isEnabled -> "off"
            else -> "on"
        }

    /** Listens for tags while yfph is open. With [id], the next tag gets it. */
    fun listen(on: Boolean, id: String?) {
        write = id
        try {
            if (!on) {
                nfc?.disableReaderMode(activity)
                return
            }
            val all = NfcAdapter.FLAG_READER_NFC_A or NfcAdapter.FLAG_READER_NFC_B or
                NfcAdapter.FLAG_READER_NFC_F or NfcAdapter.FLAG_READER_NFC_V
            nfc?.enableReaderMode(activity, ::found, all, null)
        } catch (_: IllegalStateException) {
            // The activity is on its way out.
        }
    }

    private fun found(tag: Tag) {
        val number = tag.id?.joinToString("") { "%02x".format(it) }.orEmpty()
        val new = write
        if (new != null) {
            write = null
            tell("tag_new", if (put(tag, new)) new else number)
            return
        }
        val said = try {
            Ndef.get(tag)?.cachedNdefMessage?.records?.firstNotNullOfOrNull { idOf(it.toUri()) }
        } catch (_: Exception) {
            null
        }
        tell("tag", said ?: number)
    }

    private fun put(tag: Tag, id: String): Boolean {
        val message = NdefMessage(NdefRecord.createUri("yfph://tag/$id"))
        return try {
            val ndef = Ndef.get(tag)
            if (ndef != null) {
                ndef.connect()
                ndef.use {
                    if (!it.isWritable || it.maxSize < message.toByteArray().size) return false
                    it.writeNdefMessage(message)
                }
            } else {
                val blank = NdefFormatable.get(tag) ?: return false
                blank.connect()
                blank.use { it.format(message) }
            }
            true
        } catch (_: Exception) {
            // It was taken away too early, or it is locked.
            false
        }
    }

    /** yfph was opened by a tag. */
    fun opened(intent: Intent?) {
        if (intent?.action != NfcAdapter.ACTION_NDEF_DISCOVERED) return
        val id = idOf(intent.data) ?: return
        intent.action = null
        tell("tag", id)
    }

    private fun idOf(uri: Uri?): String? =
        uri?.takeIf { it.scheme == "yfph" && it.host == "tag" }?.lastPathSegment
}

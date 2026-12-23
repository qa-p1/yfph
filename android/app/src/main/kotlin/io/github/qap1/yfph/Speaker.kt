package io.github.qap1.yfph

import android.content.Context
import android.speech.tts.TextToSpeech
import io.flutter.plugin.common.MethodChannel
import java.util.Locale

/** Reads text aloud with the voice of the phone. It is opened when the first word is said. */
class Speaker(private val app: Context) {
    private var tts: TextToSpeech? = null
    private var ready: Boolean? = null
    private val waiting = mutableListOf<() -> Unit>()

    /** The answer is false when this phone has no voice for the language. */
    fun say(text: String, lang: String, result: MethodChannel.Result) {
        val go = {
            val t = tts
            val can = ready == true && t != null &&
                t.setLanguage(Locale.forLanguageTag(lang)) >= TextToSpeech.LANG_AVAILABLE
            if (can) t?.speak(text, TextToSpeech.QUEUE_ADD, null, "yfph${text.hashCode()}")
            result.success(can)
        }
        if (ready != null) return go()
        waiting += go
        if (tts == null) {
            tts = TextToSpeech(app) { status ->
                ready = status == TextToSpeech.SUCCESS
                waiting.forEach { it() }
                waiting.clear()
            }
        }
    }

    fun close() {
        tts?.shutdown()
        tts = null
        ready = null
    }
}

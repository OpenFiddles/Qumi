package org.openfiddles.qumi

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import java.util.Locale

/**
 * Reads Qumi's reply out loud with the phone's own text to speech
 * (issue #17). The voice and the speed come from the phone settings,
 * not from Qumi, and it works offline. SpeakState holds the decision
 * logic (tested on the desktop JDK); this class only talks to
 * Android's TextToSpeech engine. No permission is needed.
 */
class Speaker(context: Context) {
    val state = SpeakState()
    private val main = Handler(Looper.getMainLooper())
    private var tts: TextToSpeech? = null
    private var ready = false
    private var pendingId = ""
    private var pendingText = ""

    /** Called with the reply id that reads now, or "" when stopped. */
    var onPlayingChanged: ((String) -> Unit)? = null

    /** Called when the phone has no voice installed. */
    var onNoVoice: (() -> Unit)? = null

    init {
        try {
            tts = TextToSpeech(context.applicationContext) { status ->
                main.post { onInit(status) }
            }
        } catch (e: Exception) {
            ready = true
            state.setVoiceAvailable(false)
        }
    }

    private fun onInit(status: Int) {
        ready = true
        val t = tts
        val voices = try { t?.voices } catch (e: Exception) { null }
        val ok = status == TextToSpeech.SUCCESS && t != null && !voices.isNullOrEmpty()
        state.setVoiceAvailable(ok)
        if (!ok) {
            pendingId = ""
            pendingText = ""
            onPlayingChanged?.invoke("")
            onNoVoice?.invoke()
            return
        }
        try {
            t!!.setLanguage(Locale.getDefault())
            t.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(utteranceId: String?) {}

                override fun onDone(utteranceId: String?) {
                    main.post { finished(utteranceId) }
                }

                @Deprecated("Deprecated in Java")
                override fun onError(utteranceId: String?) {
                    main.post { finished(utteranceId) }
                }
            })
        } catch (e: Exception) {
            state.setVoiceAvailable(false)
            onPlayingChanged?.invoke("")
            onNoVoice?.invoke()
            return
        }
        if (pendingId.isNotEmpty()) {
            val id = pendingId
            val text = pendingText
            pendingId = ""
            pendingText = ""
            speakNow(id, text)
        }
    }

    private fun finished(id: String?) {
        if (state.finished(id ?: "")) onPlayingChanged?.invoke("")
    }

    /** One tap on the speaker of reply id with text text. */
    fun tap(id: String, text: String) {
        refreshVoice()
        when (state.tap(id, text)) {
            SpeakState.Action.NO_VOICE -> {
                pendingId = ""
                pendingText = ""
                stopEngine()
                onPlayingChanged?.invoke("")
                onNoVoice?.invoke()
            }
            SpeakState.Action.STOP -> {
                pendingId = ""
                pendingText = ""
                stopEngine()
                onPlayingChanged?.invoke("")
            }
            SpeakState.Action.SPEAK -> {
                onPlayingChanged?.invoke(id)
                if (ready) {
                    speakNow(id, text)
                } else {
                    pendingId = id
                    pendingText = text
                }
            }
            else -> {}
        }
    }

    private fun refreshVoice() {
        if (!ready) return
        val t = tts ?: return
        val ok = try { !t.voices.isNullOrEmpty() } catch (e: Exception) { false }
        state.setVoiceAvailable(ok)
    }

    private fun speakNow(id: String, text: String) {
        val t = tts ?: return
        try {
            t.stop()
            t.speak(text, TextToSpeech.QUEUE_FLUSH, null, id)
        } catch (e: Exception) {
            state.stop()
            onPlayingChanged?.invoke("")
        }
    }

    private fun stopEngine() {
        try { tts?.stop() } catch (e: Exception) {}
    }

    /** Stop the reading now: leave chat, close app or clear chat. */
    fun stopAll() {
        state.stop()
        pendingId = ""
        pendingText = ""
        stopEngine()
        onPlayingChanged?.invoke("")
    }

    /** Stop and let go of the phone's text to speech engine. */
    fun release() {
        stopAll()
        try { tts?.shutdown() } catch (e: Exception) {}
        tts = null
    }
}

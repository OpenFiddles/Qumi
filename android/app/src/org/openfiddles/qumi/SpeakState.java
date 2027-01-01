package org.openfiddles.qumi;

/**
 * Pure-Java state for reading Qumi's reply out loud (issue #17). No
 * Android imports, so the desktop JDK test (SpeakStateTest) runs it
 * directly.
 *
 * Only one reply plays at a time. Tapping a reply's speaker starts
 * reading it; tapping the same speaker again stops it; tapping another
 * reply's speaker stops the first and starts the new one. The reading
 * stops when the person leaves the chat, closes the app or clears the
 * chat. When the phone has no voice installed the state returns
 * {@link Action#NO_VOICE}, one plain line says so and a link opens the
 * phone's text to speech settings. The voice and speed come from the
 * phone settings, not from Qumi.
 */
public final class SpeakState {
    /** Smallest allowed touch target for the speaker button, in dp (#12). */
    public static final int MIN_SPEAK_TOUCH_DP = 48;

    /** One plain line when the phone has no voice installed. */
    public static final String NO_VOICE_LINE =
            "This phone has no voice installed, so Qumi cannot read replies out loud.";

    /** Visible text of the link to the phone's text to speech settings. */
    public static final String SETTINGS_LINK_TEXT = "Text to speech settings";

    /** Android's own text to speech settings screen action. */
    public static final String SETTINGS_ACTION = "com.android.settings.TTS_SETTINGS";

    /** What a speaker tap asks the Android text to speech engine to do. */
    public enum Action { SPEAK, STOP, NONE, NO_VOICE }

    private String playing = "";
    private boolean voiceAvailable = true;

    /** True when the phone reported a voice engine that can speak. */
    public boolean isVoiceAvailable() {
        return voiceAvailable;
    }

    /**
     * Record whether the phone has a voice. No voice stops any reading
     * and makes the next tap return {@link Action#NO_VOICE}.
     */
    public void setVoiceAvailable(boolean available) {
        voiceAvailable = available;
        if (!available) playing = "";
    }

    /** Id of the reply that is reading now; "" when nothing plays. */
    public String playingId() {
        return playing;
    }

    /** True when this reply is the one reading now. */
    public boolean isPlaying(String id) {
        return id != null && !id.isEmpty() && id.equals(playing);
    }

    /**
     * One tap on the speaker of reply {@code id} with text {@code text}.
     * Same reply again = STOP. Another reply = SPEAK (the first stops).
     * No voice = NO_VOICE. Blank id or blank text = NONE.
     */
    public Action tap(String id, String text) {
        if (id == null || id.isEmpty()) return Action.NONE;
        if (text == null || text.trim().isEmpty()) return Action.NONE;
        if (!voiceAvailable) {
            playing = "";
            return Action.NO_VOICE;
        }
        if (id.equals(playing)) {
            playing = "";
            return Action.STOP;
        }
        playing = id;
        return Action.SPEAK;
    }

    /**
     * The phone finished reading reply {@code id} (or failed on it).
     * Returns true when that reply was the one playing.
     */
    public boolean finished(String id) {
        if (id != null && id.equals(playing)) {
            playing = "";
            return true;
        }
        return false;
    }

    /** Stop now: the person left the chat, closed the app or cleared it. */
    public void stop() {
        playing = "";
    }

    /** Plain spoken label for a speaker button: read or stop. */
    public static String labelFor(boolean speakingNow) {
        return speakingNow ? A11yState.LABEL_STOP_SPEAK : A11yState.LABEL_SPEAK_REPLY;
    }

    /** Plain spoken label for reply {@code id}'s speaker button. */
    public String spokenLabel(String id) {
        return labelFor(isPlaying(id));
    }

    /** The one plain line shown when the phone has no voice. */
    public String noVoiceLine() {
        return NO_VOICE_LINE;
    }

    /** The settings screen the no-voice link opens. */
    public String settingsAction() {
        return SETTINGS_ACTION;
    }

    /** The visible text of the no-voice link. */
    public String settingsLinkText() {
        return SETTINGS_LINK_TEXT;
    }
}

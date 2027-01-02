package org.openfiddles.qumi;

/**
 * Pure-Java state for copying Qumi's reply with one tap (issue #18). No
 * Android imports, so the desktop JDK test (CopyStateTest) runs it
 * directly.
 *
 * A reply with text gets a copy button next to the speaker button. One
 * tap puts the whole reply text on the phone clipboard word for word:
 * nothing stripped, nothing added, and never the thinking card. After
 * the tap one short plain line says the reply is copied; that line hides
 * by itself after a few seconds. When the clipboard refuses, one plain
 * line says the copy did not work and never claims a copy happened.
 */
public final class CopyState {
    /** Smallest allowed touch target for the copy button, in dp (#12). */
    public static final int MIN_COPY_TOUCH_DP = 48;

    /** How long the plain line stays on screen after a tap, in ms. */
    public static final long HIDE_AFTER_MS = 3000L;

    /** One short plain line when the copy worked. */
    public static final String COPIED_LINE = "Reply copied to the clipboard.";

    /** One plain line when the clipboard refused. Never claims a copy. */
    public static final String FAILED_LINE =
            "The copy did not work. The clipboard refused the reply.";

    /** What a copy tap asks the phone clipboard to do. */
    public enum Action { COPY, NONE }

    private String line = "";
    private long hideAt = 0L;

    /** True when this reply shows a copy button (it has real text). */
    public boolean hasCopyButton(String text) {
        return text != null && !text.trim().isEmpty();
    }

    /**
     * One tap on the copy button of reply {@code id} with text {@code text}.
     * Blank id or blank text = NONE (no copy button, nothing copied).
     */
    public Action tap(String id, String text) {
        if (id == null || id.isEmpty()) return Action.NONE;
        if (!hasCopyButton(text)) return Action.NONE;
        return Action.COPY;
    }

    /**
     * The exact text to put on the clipboard: the reply word for word.
     * Blank text gives "" because there is nothing to copy.
     */
    public String copyText(String text) {
        return hasCopyButton(text) ? text : "";
    }

    /** The clipboard took the reply. Show the copied line for a few seconds. */
    public void copied(long nowMs) {
        line = COPIED_LINE;
        hideAt = nowMs + HIDE_AFTER_MS;
    }

    /** The clipboard refused the reply. Show the honest failed line. */
    public void refused(long nowMs) {
        line = FAILED_LINE;
        hideAt = nowMs + HIDE_AFTER_MS;
    }

    /**
     * The plain line to show now, or "" when there is none. Once the
     * hide time has passed the line is gone and stays gone.
     */
    public String line(long nowMs) {
        if (line.isEmpty()) return "";
        if (nowMs >= hideAt) {
            line = "";
            hideAt = 0L;
            return "";
        }
        return line;
    }

    /** True while the one plain line is on screen at this caller time. */
    public boolean isVisible(long nowMs) {
        return !line(nowMs).isEmpty();
    }

    /** Milliseconds left before the line hides by itself; 0 when none. */
    public long remainingMs(long nowMs) {
        if (line.isEmpty() || nowMs >= hideAt) return 0L;
        return hideAt - nowMs;
    }

    /** Plain spoken label for the copy button. */
    public static String label() {
        return A11yState.LABEL_COPY_REPLY;
    }

    /** True when a line says the copy did not work (never claims a copy). */
    public static boolean isFailureLine(String text) {
        return FAILED_LINE.equals(text);
    }
}

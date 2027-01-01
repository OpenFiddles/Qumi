package org.openfiddles.qumi;

import java.util.ArrayList;
import java.util.List;

/**
 * Pure-Java state for "Qumi's thinking" (issue #16): a folded card
 * above each reply that carries thinking text. No Android imports, so
 * the desktop JDK test (ThinkingStateTest) runs it directly.
 *
 * The card starts folded and one tap opens or folds it. The thinking
 * text is plain text, read-only, and follows the phone font scale in
 * the UI (sp). When a reply carries no thinking text there is no card
 * and one plain line says so; no thinking is ever invented.
 *
 * qq labels her real thinking steps inside {@code <|think_s>} ...
 * {@code <|think_e>} markers (and /api/say reports that block in its
 * {@code think} field). {@link #clean(String)} strips only those
 * markers and keeps her real words exactly, line by line.
 */
public final class ThinkingState {
    private ThinkingState() {}

    /** Card title shown above the reply. */
    public static final String CARD_TITLE = "Qumi's thinking";

    /** One plain line when a reply carries no thinking text. */
    public static final String NO_THINK_LINE = "No thinking text for this reply.";

    /** Smallest allowed touch target for the card, in dp (issue #12). */
    public static final int MIN_CARD_TOUCH_DP = 48;

    /** Marker qq puts before her labeled thinking block. */
    public static final String OPEN_MARK = "<|think_s>";

    /** Marker qq puts after her labeled thinking block. */
    public static final String CLOSE_MARK = "<|think_e>";

    /**
     * Plain thinking text from a real reply's think block. Only the
     * {@code <|think_s>} and {@code <|think_e>} markers are removed and
     * surrounding blank space is trimmed; her words stay exact. Returns
     * "" when there is no thinking text.
     */
    public static String clean(String raw) {
        if (raw == null) return "";
        String t = raw.replace(OPEN_MARK, "").replace(CLOSE_MARK, "");
        String[] lines = t.split("\\r?\\n", -1);
        StringBuilder sb = new StringBuilder();
        for (String line : lines) {
            String l = line.trim();
            if (l.isEmpty()) continue;
            if (sb.length() > 0) sb.append('\n');
            sb.append(l);
        }
        return sb.toString();
    }

    /** True when a reply carries real thinking text. */
    public static boolean hasThinking(String raw) {
        return !clean(raw).isEmpty();
    }

    /** The card starts folded. */
    public static boolean startsFolded() {
        return true;
    }

    /** One tap opens a folded card and folds an open card. */
    public static boolean toggle(boolean folded) {
        return !folded;
    }

    /** Spoken label in plain words: says a tap opens or folds the card. */
    public static String spokenLabel(boolean folded) {
        return folded ? A11yState.LABEL_THINKING_OPEN : A11yState.LABEL_THINKING_FOLD;
    }

    /**
     * Lines the card shows. No thinking text = no card and nothing
     * invented. Folded = title only. Open = title, then her plain
     * thinking text (read-only).
     */
    public static List<String> shownLines(String raw, boolean folded) {
        List<String> out = new ArrayList<>();
        String think = clean(raw);
        if (think.isEmpty()) return out;
        out.add(CARD_TITLE);
        if (!folded) out.add(think);
        return out;
    }

    /** Plain line shown when a reply carries no thinking text. */
    public static String noThinkLine() {
        return NO_THINK_LINE;
    }
}

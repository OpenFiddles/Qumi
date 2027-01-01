package org.openfiddles.qumi;

import java.nio.charset.StandardCharsets;

/**
 * Pure-Java state for the phone Diary search box and mood picker
 * (issue #14). No Android imports, so the desktop JDK test
 * (DiarySearchStateTest) runs it directly.
 *
 * The phone only sends the query to the real qq route
 * /api/diary/search, which reuses the same matching and mood bands as
 * `qq diary --search` and `--mood`. This class builds that path and
 * the plain lines the screen shows. Empty search and no mood means
 * "show the newest lines", so no filter is sent. Read-only: nothing
 * here writes a diary line or touches her brain.
 */
public final class DiarySearchState {
    private DiarySearchState() {}

    /** How many matching days the server returns at most. */
    public static final int MAX_SHOWN = 20;

    public static final String MOOD_NONE = "";
    public static final String MOOD_LOW = "low";
    public static final String MOOD_MID = "mid";
    public static final String MOOD_HIGH = "high";

    public static final String SEARCHING_LINE = "Searching her diary…";
    public static final String NO_MATCH_LINE =
            "No diary lines matched. Try other words or a different mood.";
    public static final String SERVER_NOT_READY_LINE =
            "Qumi's server is not ready yet. Try the search again in a moment.";
    public static final String SEARCH_FAILED_LINE =
            "Diary search is not available right now.";

    /** True only for the three real mood choices. */
    public static boolean isValidMood(String mood) {
        return MOOD_LOW.equals(mood) || MOOD_MID.equals(mood) || MOOD_HIGH.equals(mood);
    }

    /** Visible chip text for a mood choice. */
    public static String moodLabel(String mood) {
        if (MOOD_LOW.equals(mood)) return "Low";
        if (MOOD_MID.equals(mood)) return "Mid";
        if (MOOD_HIGH.equals(mood)) return "High";
        return "";
    }

    /** Spoken label for a mood chip. */
    public static String moodA11yLabel(String mood) {
        if (MOOD_LOW.equals(mood)) return A11yState.LABEL_DIARY_MOOD_LOW;
        if (MOOD_MID.equals(mood)) return A11yState.LABEL_DIARY_MOOD_MID;
        if (MOOD_HIGH.equals(mood)) return A11yState.LABEL_DIARY_MOOD_HIGH;
        return "";
    }

    /**
     * Picking a mood chips it on. Picking the same choice again clears
     * it. An unknown choice changes nothing.
     */
    public static String toggleMood(String current, String picked) {
        if (!isValidMood(picked)) return current == null ? MOOD_NONE : current;
        String cur = current == null ? MOOD_NONE : current;
        if (picked.equals(cur)) return MOOD_NONE;
        return picked;
    }

    /** True when a real filter is set and the search route should run. */
    public static boolean hasFilter(String search, String mood) {
        return (search != null && !search.trim().isEmpty()) || isValidMood(mood);
    }

    /**
     * Real server path for one search. Words are trimmed and encoded.
     * Empty search and no mood gives the plain route path with no
     * filter parameters (read-only newest lines).
     */
    public static String queryPath(String search, String mood) {
        StringBuilder sb = new StringBuilder("/api/diary/search");
        String q = search == null ? "" : search.trim();
        boolean first = true;
        if (!q.isEmpty()) {
            sb.append(first ? '?' : '&').append("search=").append(encode(q));
            first = false;
        }
        if (isValidMood(mood)) {
            sb.append(first ? '?' : '&').append("mood=").append(mood);
        }
        return sb.toString();
    }

    private static String encode(String s) {
        byte[] bytes = s.getBytes(StandardCharsets.UTF_8);
        StringBuilder out = new StringBuilder();
        for (byte raw : bytes) {
            int b = raw & 0xff;
            if ((b >= 'a' && b <= 'z') || (b >= 'A' && b <= 'Z')
                    || (b >= '0' && b <= '9') || b == '-' || b == '_'
                    || b == '.' || b == '~') {
                out.append((char) b);
            } else {
                out.append('%');
                out.append(Character.toUpperCase(Character.forDigit((b >> 4) & 0xf, 16)));
                out.append(Character.toUpperCase(Character.forDigit(b & 0xf, 16)));
            }
        }
        return out.toString();
    }

    /** Plain line while the request is running. */
    public static String searchingLine(String search) {
        String q = search == null ? "" : search.trim();
        if (q.isEmpty()) return SEARCHING_LINE;
        return "Searching her diary for \"" + q + "\"…";
    }

    /** One plain counts line: lines searched and lines matched. */
    public static String countsLine(int linesSearched, int linesMatched) {
        return "Lines searched: " + Math.max(0, linesSearched)
                + ". Lines matched: " + Math.max(0, linesMatched) + ".";
    }

    /**
     * One plain line when more lines matched than are shown. Empty when
     * every match is shown.
     */
    public static String tooManyLine(int linesMatched, int shown) {
        if (shown < 0) shown = 0;
        if (linesMatched <= shown) return "";
        return "Too many matches, so only the first " + shown + " are shown.";
    }

    /** One plain line when the phone is offline (same line as issue #10). */
    public static String offlineLine() {
        return OfflineState.OFFLINE_LINE;
    }

    /**
     * One plain line for a failed search. Offline says so; a missing
     * or not-yet-ready local server says that; anything else stays a
     * plain line, never a stack trace.
     */
    public static String errorLine(boolean offline, String message) {
        if (offline) return offlineLine();
        String m = message == null ? "" : message.toLowerCase(java.util.Locale.US);
        for (String hint : new String[]{
                "failed to connect", "connection refused", "timed out",
                "unable to resolve host", "connectexception", "sockettimeout",
                "http 0"}) {
            if (m.contains(hint)) return SERVER_NOT_READY_LINE;
        }
        return SEARCH_FAILED_LINE;
    }
}

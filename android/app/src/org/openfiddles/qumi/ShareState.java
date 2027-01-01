package org.openfiddles.qumi;

import java.util.Locale;

/**
 * Pure-Java state for "share text into Qumi" (issue #13). No Android
 * imports, so the desktop JDK test (ShareStateTest) runs it directly.
 *
 * A share only puts text into the message box. It never sends, posts,
 * or starts a network call. Normal text is kept exactly as shared: no
 * characters stripped and nothing added. Only a share longer than
 * MAX_CHARS is cut, and then the result carries one plain line that
 * says what happened. Every other share type is ignored.
 */
public final class ShareState {
    private ShareState() {}

    /** The only share MIME type Qumi accepts. */
    public static final String MIME_TEXT_PLAIN = "text/plain";

    /** Largest shared text Qumi puts in the message box. */
    public static final int MAX_CHARS = 20000;

    /** One plain line when shared text is waiting in the message box. */
    public static final String SHARED_READY_LINE =
            "Shared text is in the message box. You still choose when to send it.";

    /** One plain line when the shared text was longer than MAX_CHARS. */
    public static final String TRIMMED_NOTE =
            "The shared text was too long for the message box, so Qumi kept the "
            + "first 20,000 characters. The rest was not added.";

    public static final class Result {
        /** False when this is not a text/plain share; the caller ignores it. */
        public final boolean accepted;
        /** Exact shared text, or its first MAX_CHARS characters. */
        public final String text;
        public final boolean trimmed;
        /** Plain line when trimmed, otherwise empty. */
        public final String note;

        public Result(boolean accepted, String text, boolean trimmed, String note) {
            this.accepted = accepted;
            this.text = text;
            this.trimmed = trimmed;
            this.note = note;
        }

        public boolean isEmpty() {
            return text.isEmpty();
        }
    }

    /** True only for text/plain (parameters like charset are allowed). */
    public static boolean isSupportedType(String mime) {
        if (mime == null) return false;
        String m = mime.trim().toLowerCase(Locale.US);
        return m.equals(MIME_TEXT_PLAIN) || m.startsWith(MIME_TEXT_PLAIN + ";");
    }

    /**
     * Turn a share into the text for the message box. Rejected types
     * give accepted=false. Null or empty text is an accepted empty share:
     * the chat opens with an empty box.
     */
    public static Result fromShare(String mime, CharSequence shared) {
        if (!isSupportedType(mime)) return new Result(false, "", false, "");
        String text = shared == null ? "" : shared.toString();
        if (text.length() > MAX_CHARS) {
            return new Result(true, text.substring(0, MAX_CHARS), true, TRIMMED_NOTE);
        }
        return new Result(true, text, false, "");
    }

    /**
     * Line to show and announce after the share lands in the box. Empty
     * for an ignored or empty share. It never says the text was sent.
     */
    public static String statusLine(Result r) {
        if (r == null || !r.accepted) return "";
        if (r.trimmed) return r.note;
        if (r.text.isEmpty()) return "";
        return SHARED_READY_LINE;
    }
}

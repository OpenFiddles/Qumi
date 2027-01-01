package org.openfiddles.qumi;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

/**
 * Pure-Java state for "keep the chat and the typed text when Android
 * closes Qumi" (issue #15). No Android imports, so the desktop JDK
 * test (ChatResumeStateTest) runs it directly.
 *
 * A snapshot holds the chat's session id, target, the text in the
 * message box and the last messages shown on screen. It is saved the
 * small plain way: in the activity's saved instance state and in the
 * app's own files folder as chat-resume-v1.txt (outside files/qumi
 * and separate from chat-ui-v1.json). No new permission is needed.
 *
 * A very long draft keeps the newest MAX_DRAFT_CHARS characters and
 * says plainly that older text was dropped. Restoring never sends a
 * message. Clearing the draft removes only the resume file and never
 * touches her diary, her brain or the saved chat history on disk.
 */
public final class ChatResumeState {
    private ChatResumeState() {}

    /** Small resume file in the app's own files folder. */
    public static final String FILE_NAME = "chat-resume-v1.txt";

    /** Largest draft kept; longer text keeps the newest part. */
    public static final int MAX_DRAFT_CHARS = 20000;

    /** Most recent messages kept in the snapshot. */
    public static final int MAX_MESSAGES = 100;

    /** First line of the saved plain-text file. */
    public static final String HEADER = "qumi-resume-v1";

    /** One plain line when the chat and typed text came back. */
    public static final String RESTORED_LINE =
            "Picked up where you left off. Your saved text is back in the "
            + "message box. Nothing was sent.";

    /** One plain line when there is nothing saved to restore. */
    public static final String NOTHING_LINE = "Nothing to restore yet.";

    /** One plain line when the saved draft was too long. */
    public static final String DROPPED_LINE =
            "Your saved text was very long, so Qumi kept the newest 20,000 "
            + "characters and dropped the older text. Nothing was sent.";

    /** One plain line when the server is not ready after a restore. */
    public static final String SERVER_WAITING_LINE =
            "The Qumi server is not ready yet, so the chat is waiting. "
            + "Your saved text is still in the message box. Nothing was sent.";

    /** One plain line after the draft is cleared. */
    public static final String CLEARED_LINE =
            "Draft cleared. Your saved chat history, her diary and her brain "
            + "were not touched.";

    /** One message shown in the chat (role is "you", "qumi" or a QBit). */
    public static final class Msg {
        public final String role;
        public final String text;

        public Msg(String role, String text) {
            this.role = role == null ? "qumi" : role;
            this.text = text == null ? "" : text;
        }
    }

    /** What was on the chat screen: draft plus the last shown messages. */
    public static final class Snapshot {
        public final String sessionId;
        public final String target;
        public final String draft;
        public final boolean trimmed;
        public final List<Msg> messages;

        public Snapshot(String sessionId, String target, String draft,
                        boolean trimmed, List<Msg> messages) {
            this.sessionId = sessionId == null ? "" : sessionId;
            this.target = target == null ? "qumi" : target;
            this.draft = draft == null ? "" : draft;
            this.trimmed = trimmed;
            this.messages = messages == null ? new ArrayList<>() : new ArrayList<>(messages);
        }

        /** True when there is any typed text or message worth restoring. */
        public boolean hasContent() {
            return !draft.isEmpty() || !messages.isEmpty();
        }
    }

    /** Newest MAX_DRAFT_CHARS characters of a draft; longer text loses the oldest part. */
    public static String keepNewest(String draft) {
        if (draft == null) return "";
        if (draft.length() <= MAX_DRAFT_CHARS) return draft;
        return draft.substring(draft.length() - MAX_DRAFT_CHARS);
    }

    /** True when a draft is longer than the limit and must drop older text. */
    public static boolean isTooLong(String draft) {
        return draft != null && draft.length() > MAX_DRAFT_CHARS;
    }

    /**
     * Bound a snapshot: keep the newest draft part, mark it trimmed when
     * older text was dropped, and keep only the last MAX_MESSAGES. Never
     * changes a message's text or invents a sent message.
     */
    public static Snapshot guard(Snapshot s) {
        if (s == null) return null;
        boolean tooLong = isTooLong(s.draft);
        String draft = keepNewest(s.draft);
        List<Msg> msgs = new ArrayList<>();
        int from = Math.max(0, s.messages.size() - MAX_MESSAGES);
        for (int i = from; i < s.messages.size(); i++) {
            msgs.add(s.messages.get(i));
        }
        return new Snapshot(s.sessionId, s.target, draft, s.trimmed || tooLong, msgs);
    }

    /** Same snapshot with only the draft text cleared. Messages stay. */
    public static Snapshot clearDraft(Snapshot s) {
        if (s == null) return null;
        return new Snapshot(s.sessionId, s.target, "", false, s.messages);
    }

    /** Plain lines to show after startup: restored and/or nothing, dropped, waiting. */
    public static List<String> lines(Snapshot s, boolean serverReady) {
        List<String> out = new ArrayList<>();
        Snapshot g = guard(s);
        if (g == null || !g.hasContent()) {
            out.add(NOTHING_LINE);
            return out;
        }
        out.add(RESTORED_LINE);
        if (g.trimmed) out.add(DROPPED_LINE);
        if (!serverReady && !g.draft.isEmpty()) out.add(SERVER_WAITING_LINE);
        return out;
    }

    /** Plain line when there is any saved state, otherwise the nothing line. */
    public static String restoredLine(Snapshot s) {
        return (s != null && s.hasContent()) ? RESTORED_LINE : NOTHING_LINE;
    }

    private static String b64(String s) {
        return Base64.getEncoder().encodeToString(
                (s == null ? "" : s).getBytes(StandardCharsets.UTF_8));
    }

    private static String unb64(String s) {
        return new String(Base64.getDecoder().decode(s), StandardCharsets.UTF_8);
    }

    /** Plain-text form for the small resume file and saved instance state. */
    public static String encode(Snapshot s) {
        Snapshot g = guard(s);
        if (g == null) return "";
        StringBuilder sb = new StringBuilder();
        sb.append(HEADER).append('\n');
        sb.append("s ").append(b64(g.sessionId)).append('\n');
        sb.append("t ").append(b64(g.target)).append('\n');
        sb.append("r ").append(g.trimmed ? "1" : "0").append('\n');
        sb.append("d ").append(b64(g.draft)).append('\n');
        sb.append("n ").append(g.messages.size()).append('\n');
        for (Msg m : g.messages) {
            sb.append("m ").append(b64(m.role)).append(' ')
              .append(b64(m.text)).append('\n');
        }
        return sb.toString();
    }

    /** Decode a saved blob; null when it is empty, old or damaged. */
    public static Snapshot decode(String blob) {
        if (blob == null || blob.isEmpty()) return null;
        try {
            String[] lines = blob.split("\n", -1);
            if (lines.length < 6 || !HEADER.equals(lines[0].trim())) return null;
            String sessionId = "", target = "qumi", draft = "";
            boolean trimmed = false;
            int count = -1;
            List<Msg> msgs = new ArrayList<>();
            for (int i = 1; i < lines.length; i++) {
                String line = lines[i];
                if (line.isEmpty()) continue;
                if (line.startsWith("s ")) sessionId = unb64(line.substring(2));
                else if (line.startsWith("t ")) target = unb64(line.substring(2));
                else if (line.startsWith("r ")) trimmed = "1".equals(line.substring(2).trim());
                else if (line.startsWith("d ")) draft = unb64(line.substring(2));
                else if (line.startsWith("n ")) count = Integer.parseInt(line.substring(2).trim());
                else if (line.startsWith("m ")) {
                    String rest = line.substring(2);
                    int cut = rest.indexOf(' ');
                    if (cut < 0) return null;
                    msgs.add(new Msg(unb64(rest.substring(0, cut)), unb64(rest.substring(cut + 1))));
                } else {
                    return null;
                }
            }
            if (count < 0 || count != msgs.size()) return null;
            return guard(new Snapshot(sessionId, target, draft, trimmed, msgs));
        } catch (Exception e) {
            return null;
        }
    }

    /**
     * Write the resume snapshot into the app's own files folder. Touches
     * only chat-resume-v1.txt (via a .tmp file), never files/qumi and
     * never chat-ui-v1.json. Returns true when the file was written.
     */
    public static boolean save(File dir, Snapshot s) {
        if (dir == null || s == null) return false;
        try {
            if (!dir.exists() && !dir.mkdirs()) return false;
            String text = encode(s);
            if (text.isEmpty()) return false;
            File tmp = new File(dir, FILE_NAME + ".tmp");
            try (FileOutputStream os = new FileOutputStream(tmp)) {
                os.write(text.getBytes(StandardCharsets.UTF_8));
                os.getFD().sync();
            }
            File f = new File(dir, FILE_NAME);
            if (f.exists() && !f.delete()) return false;
            return tmp.renameTo(f);
        } catch (Exception e) {
            return false;
        }
    }

    /** Read the resume snapshot; null when it is missing, empty or damaged. */
    public static Snapshot load(File dir) {
        if (dir == null) return null;
        File f = new File(dir, FILE_NAME);
        try {
            if (!f.isFile() || f.length() == 0 || f.length() > 8 * 1024 * 1024) return null;
            byte[] buf = new byte[(int) f.length()];
            int off = 0, n;
            try (FileInputStream in = new FileInputStream(f)) {
                while (off < buf.length && (n = in.read(buf, off, buf.length - off)) > 0) {
                    off += n;
                }
            }
            return decode(new String(buf, 0, off, StandardCharsets.UTF_8));
        } catch (Exception e) {
            return null;
        }
    }

    /**
     * Clear the saved draft. Deletes only chat-resume-v1.txt and its
     * .tmp helper in the given folder. Her diary, her brain folder and
     * the saved chat history file are never opened or changed.
     */
    public static boolean clearDraftFile(File dir) {
        if (dir == null) return false;
        File f = new File(dir, FILE_NAME);
        File tmp = new File(dir, FILE_NAME + ".tmp");
        try { if (tmp.exists()) tmp.delete(); } catch (Exception ignored) {}
        try { return !f.exists() || f.delete(); } catch (Exception e) { return false; }
    }
}

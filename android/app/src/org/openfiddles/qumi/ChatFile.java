package org.openfiddles.qumi;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Pure-Java read and write for the chat file (files/chat-ui-v1.json).
 * No Android imports, so the desktop JDK tests can save to a real temp
 * file and read it back. ChatStore uses this class for the real file on
 * the phone; the same JSON shape as before is kept, with one new
 * "pinned" true/false flag on each chat (issue #21). An older file with
 * no "pinned" flag reads as not pinned.
 *
 * The write goes to a .tmp file first, syncs, keeps the last good copy
 * as chat-ui-v1.json.bak, then replaces the chat file. write() returns
 * true only when the chat file really holds the new text; a refused
 * write returns false and never claims success.
 */
public final class ChatFile {
    private ChatFile() {}

    /** One message in a saved chat. */
    public static final class Msg {
        public String role;
        public String text;
        public long at;

        public Msg(String role, String text, long at) {
            this.role = role == null ? "" : role;
            this.text = text == null ? "" : text;
            this.at = at;
        }
    }

    /** One saved chat, with its pinned flag. */
    public static final class Rec {
        public String id = "";
        public String title = "Chat";
        public String target = "qumi";
        public long updated;
        public boolean pinned;
        public final List<Msg> messages = new ArrayList<>();

        public Rec(String id, String title, String target, long updated,
                   boolean pinned, List<Msg> messages) {
            this.id = id == null ? "" : id;
            this.title = title == null ? "Chat" : title;
            this.target = target == null ? "qumi" : target;
            this.updated = updated;
            this.pinned = pinned;
            if (messages != null) this.messages.addAll(messages);
        }
    }

    /** Everything in the chat file: the current chat id and the chats. */
    public static final class Data {
        public String currentId = "";
        public final List<Rec> sessions = new ArrayList<>();
    }

    /**
     * Read the chat file. When the main file is missing or damaged, the
     * .bak copy is tried. A missing or damaged pair gives an empty Data.
     */
    public static Data read(File file) {
        if (file == null) return new Data();
        Data d = readOne(file, 30);
        if (d != null) return d;
        File bak = new File(file.getParentFile(), file.getName() + ".bak");
        d = readOne(bak, 30);
        return d != null ? d : new Data();
    }

    private static Data readOne(File file, int maxSessions) {
        try {
            if (file == null || !file.isFile() || file.length() == 0) return null;
            if (file.length() > 16L * 1024 * 1024) return null;
            byte[] buf = new byte[(int) file.length()];
            int off = 0, n;
            try (FileInputStream in = new FileInputStream(file)) {
                while (off < buf.length && (n = in.read(buf, off, buf.length - off)) > 0) {
                    off += n;
                }
            }
            Object rootObj = new Json(new String(buf, 0, off, StandardCharsets.UTF_8)).parse();
            if (!(rootObj instanceof Map)) return null;
            @SuppressWarnings("unchecked")
            Map<String, Object> root = (Map<String, Object>) rootObj;
            Object sessionsObj = root.get("sessions");
            if (!(sessionsObj instanceof List)) return null;
            @SuppressWarnings("unchecked")
            List<Object> arr = (List<Object>) sessionsObj;
            Data d = new Data();
            Object cur = root.get("current");
            d.currentId = cur instanceof String ? (String) cur : "";
            int count = 0;
            for (Object item : arr) {
                if (count >= maxSessions) break;
                if (!(item instanceof Map)) return null;
                @SuppressWarnings("unchecked")
                Map<String, Object> o = (Map<String, Object>) item;
                String id = str(o.get("id"), "chat-" + count);
                String title = str(o.get("title"), "Chat");
                String target = str(o.get("target"), "qumi");
                long updated = lng(o.get("updated"), 0L);
                boolean pinned = Boolean.TRUE.equals(o.get("pinned"));
                List<Msg> msgs = new ArrayList<>();
                Object msgsObj = o.get("messages");
                if (msgsObj instanceof List) {
                    @SuppressWarnings("unchecked")
                    List<Object> mArr = (List<Object>) msgsObj;
                    for (Object mo : mArr) {
                        if (!(mo instanceof Map)) continue;
                        @SuppressWarnings("unchecked")
                        Map<String, Object> m = (Map<String, Object>) mo;
                        msgs.add(new Msg(str(m.get("role"), "qumi"),
                                str(m.get("text"), ""), lng(m.get("at"), 0L)));
                    }
                }
                d.sessions.add(new Rec(id, title, target, updated, pinned, msgs));
                count++;
            }
            return d;
        } catch (Exception ignored) {
            return null;
        }
    }

    private static String str(Object o, String def) {
        return o instanceof String ? (String) o : def;
    }

    private static long lng(Object o, long def) {
        if (o instanceof Number) return ((Number) o).longValue();
        return def;
    }

    /** The chat file text for the data. */
    public static String toJson(Data d) {
        StringBuilder sb = new StringBuilder();
        sb.append("{\"current\":");
        quote(sb, d == null ? "" : d.currentId);
        sb.append(",\"sessions\":[");
        if (d != null) {
            int max = Math.min(d.sessions.size(), 30);
            for (int i = 0; i < max; i++) {
                Rec s = d.sessions.get(i);
                if (i > 0) sb.append(',');
                sb.append("{\"id\":");
                quote(sb, s.id);
                sb.append(",\"title\":");
                quote(sb, s.title);
                sb.append(",\"target\":");
                quote(sb, s.target);
                sb.append(",\"updated\":").append(s.updated);
                sb.append(",\"pinned\":").append(s.pinned);
                sb.append(",\"messages\":[");
                for (int j = 0; j < s.messages.size(); j++) {
                    Msg m = s.messages.get(j);
                    if (j > 0) sb.append(',');
                    sb.append("{\"role\":");
                    quote(sb, m.role);
                    sb.append(",\"text\":");
                    quote(sb, m.text);
                    sb.append(",\"at\":").append(m.at).append('}');
                }
                sb.append("]}");
            }
        }
        sb.append("]}");
        return sb.toString();
    }

    private static void quote(StringBuilder sb, String s) {
        sb.append('"');
        String v = s == null ? "" : s;
        for (int i = 0; i < v.length(); i++) {
            char c = v.charAt(i);
            switch (c) {
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                case '\b': sb.append("\\b"); break;
                case '\f': sb.append("\\f"); break;
                default:
                    if (c < 0x20 || c == 0x2028 || c == 0x2029) {
                        sb.append(String.format("\\u%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
            }
        }
        sb.append('"');
    }

    /**
     * Write the chats to the chat file. Keeps the last good copy as .bak.
     * Returns true only when the chat file really holds the new text.
     * A refused write (bad folder, file is a directory, disk error)
     * returns false and leaves the old file as it was.
     */
    public static boolean write(File file, Data data) {
        if (file == null || data == null) return false;
        File parent = file.getParentFile();
        try {
            if (parent != null && !parent.isDirectory()) {
                if (!parent.mkdirs()) return false;
            }
            String text = toJson(data);
            byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
            File tmp = new File(parent, file.getName() + ".tmp");
            if (tmp.exists() && !tmp.isFile()) return false;
            try (FileOutputStream os = new FileOutputStream(tmp)) {
                os.write(bytes);
                os.getFD().sync();
            }
            // Keep the last good copy before replacing the chat file.
            if (file.isFile()) {
                File bak = new File(parent, file.getName() + ".bak");
                try (FileInputStream in = new FileInputStream(file);
                     FileOutputStream os = new FileOutputStream(bak)) {
                    byte[] buf = new byte[8192];
                    int n;
                    while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                } catch (Exception ignored) {}
            }
            if (!tmp.renameTo(file)) {
                // Some systems cannot rename over an existing file. A
                // directory or unreadable target refuses here.
                if (file.isDirectory()) {
                    tmp.delete();
                    return false;
                }
                try (FileOutputStream os = new FileOutputStream(file)) {
                    os.write(bytes);
                    os.getFD().sync();
                } catch (Exception e) {
                    tmp.delete();
                    return false;
                }
                tmp.delete();
            }
            if (!file.isFile() || file.length() == 0) return false;
            // Read back what was written: an honest save only claims
            // success when the new text is really in the file.
            Data back = readOne(file, 30);
            return back != null && back.sessions.size() == Math.min(data.sessions.size(), 30);
        } catch (Exception e) {
            return false;
        }
    }

    /** Small JSON reader for the chat file shape (objects, arrays, strings, numbers, bools). */
    private static final class Json {
        private final String s;
        private int i = 0;

        Json(String s) { this.s = s == null ? "" : s; }

        Object parse() {
            skip();
            Object v = value();
            skip();
            if (i != s.length()) throw new IllegalArgumentException("trailing text");
            return v;
        }

        private void skip() {
            while (i < s.length()) {
                char c = s.charAt(i);
                if (c == ' ' || c == '\t' || c == '\n' || c == '\r') i++;
                else break;
            }
        }

        private Object value() {
            skip();
            if (i >= s.length()) throw new IllegalArgumentException("end");
            char c = s.charAt(i);
            if (c == '{') return object();
            if (c == '[') return array();
            if (c == '"') return string();
            if (c == 't') { expect("true"); return Boolean.TRUE; }
            if (c == 'f') { expect("false"); return Boolean.FALSE; }
            if (c == 'n') { expect("null"); return null; }
            return number();
        }

        private void expect(String word) {
            if (!s.startsWith(word, i)) throw new IllegalArgumentException("bad word");
            i += word.length();
        }

        private Map<String, Object> object() {
            Map<String, Object> m = new LinkedHashMap<>();
            i++; // {
            skip();
            if (i < s.length() && s.charAt(i) == '}') { i++; return m; }
            while (true) {
                skip();
                if (i >= s.length() || s.charAt(i) != '"') throw new IllegalArgumentException("key");
                String k = string();
                skip();
                if (i >= s.length() || s.charAt(i) != ':') throw new IllegalArgumentException("colon");
                i++;
                m.put(k, value());
                skip();
                if (i >= s.length()) throw new IllegalArgumentException("end obj");
                char c = s.charAt(i);
                if (c == ',') { i++; continue; }
                if (c == '}') { i++; return m; }
                throw new IllegalArgumentException("obj sep");
            }
        }

        private List<Object> array() {
            List<Object> a = new ArrayList<>();
            i++; // [
            skip();
            if (i < s.length() && s.charAt(i) == ']') { i++; return a; }
            while (true) {
                a.add(value());
                skip();
                if (i >= s.length()) throw new IllegalArgumentException("end arr");
                char c = s.charAt(i);
                if (c == ',') { i++; continue; }
                if (c == ']') { i++; return a; }
                throw new IllegalArgumentException("arr sep");
            }
        }

        private String string() {
            StringBuilder sb = new StringBuilder();
            i++; // "
            while (i < s.length()) {
                char c = s.charAt(i++);
                if (c == '"') return sb.toString();
                if (c != '\\') { sb.append(c); continue; }
                if (i >= s.length()) throw new IllegalArgumentException("escape");
                char e = s.charAt(i++);
                switch (e) {
                    case '"': sb.append('"'); break;
                    case '\\': sb.append('\\'); break;
                    case '/': sb.append('/'); break;
                    case 'b': sb.append('\b'); break;
                    case 'f': sb.append('\f'); break;
                    case 'n': sb.append('\n'); break;
                    case 'r': sb.append('\r'); break;
                    case 't': sb.append('\t'); break;
                    case 'u':
                        if (i + 4 > s.length()) throw new IllegalArgumentException("u");
                        sb.append((char) Integer.parseInt(s.substring(i, i + 4), 16));
                        i += 4;
                        break;
                    default:
                        throw new IllegalArgumentException("escape");
                }
            }
            throw new IllegalArgumentException("open string");
        }

        private Number number() {
            int start = i;
            if (i < s.length() && s.charAt(i) == '-') i++;
            boolean dot = false;
            while (i < s.length()) {
                char c = s.charAt(i);
                if (c >= '0' && c <= '9') { i++; continue; }
                if (c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-') {
                    if (c == '.' || c == 'e' || c == 'E') dot = true;
                    i++;
                    continue;
                }
                break;
            }
            if (i == start) throw new IllegalArgumentException("number");
            String num = s.substring(start, i);
            if (dot) return Double.parseDouble(num);
            return Long.parseLong(num);
        }
    }
}

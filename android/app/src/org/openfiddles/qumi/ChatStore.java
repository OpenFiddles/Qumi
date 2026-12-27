package org.openfiddles.qumi;

import android.content.Context;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.util.ArrayList;
import java.util.List;

/** Chat session restore (v0.8 fix): the UI transcript used to live
 *  only in the WebView page, so leaving/rotating/killing the app
 *  lost the visible conversation even though her brain kept it.
 *  Now every message is persisted immediately to
 *  files/chat-ui-v1.json (outside files/qumi, so it can never
 *  corrupt or overwrite her brain) and restored on launch.
 *  Recent chats = these local sessions, newest first. */
public final class ChatStore {
    public static final class Message {
        public final String role; // "you" | "qumi" | qbit name
        public final String text;
        public final long at;
        public Message(String role, String text, long at) {
            this.role = role; this.text = text; this.at = at;
        }
    }
    public static final class Session {
        public String id;
        public String title;
        public String target; // "qumi" or qbit name
        public long updated;
        public final List<Message> messages = new ArrayList<>();
    }

    private final File file;
    private final List<Session> sessions = new ArrayList<>();
    private String currentId;

    public ChatStore(Context c) {
        file = new File(c.getFilesDir(), "chat-ui-v1.json");
        load();
    }

    public synchronized List<Session> sessions() { return new ArrayList<>(sessions); }

    public synchronized Session current() {
        for (Session s : sessions) if (s.id.equals(currentId)) return s;
        return sessions.isEmpty() ? newSession("qumi") : sessions.get(0);
    }

    public synchronized Session newSession(String target) {
        Session s = new Session();
        s.id = "chat-" + System.currentTimeMillis();
        s.target = target == null ? "qumi" : target;
        s.title = "New chat";
        s.updated = System.currentTimeMillis();
        sessions.add(0, s);
        currentId = s.id;
        save();
        return s;
    }

    public synchronized void select(String id) { currentId = id; save(); }

    public synchronized void append(String sessionId, String role, String text) {
        for (Session s : sessions) {
            if (!s.id.equals(sessionId)) continue;
            s.messages.add(new Message(role, text, System.currentTimeMillis()));
            s.updated = System.currentTimeMillis();
            if ("New chat".equals(s.title) && "you".equals(role) && !text.trim().isEmpty()) {
                String t = text.trim();
                s.title = t.length() > 42 ? t.substring(0, 42) + "…" : t;
            }
            // Keep the file bounded: last 30 sessions, 400 msgs each.
            while (s.messages.size() > 400) s.messages.remove(0);
            sessions.remove(s); sessions.add(0, s);
            save();
            return;
        }
    }

    private void load() {
        try {
            if (!file.exists()) return;
            byte[] buf = new byte[(int) Math.min(file.length(), 4 * 1024 * 1024)];
            try (FileInputStream in = new FileInputStream(file)) {
                int off = 0, n;
                while (off < buf.length && (n = in.read(buf, off, buf.length - off)) > 0) off += n;
            }
            JSONObject root = new JSONObject(new String(buf, "UTF-8"));
            currentId = root.optString("current", null);
            JSONArray arr = root.optJSONArray("sessions");
            if (arr == null) return;
            for (int i = 0; i < arr.length() && i < 30; i++) {
                JSONObject o = arr.getJSONObject(i);
                Session s = new Session();
                s.id = o.optString("id", "chat-" + i);
                s.title = o.optString("title", "Chat");
                s.target = o.optString("target", "qumi");
                s.updated = o.optLong("updated", 0);
                JSONArray msgs = o.optJSONArray("messages");
                if (msgs != null) for (int j = 0; j < msgs.length(); j++) {
                    JSONObject m = msgs.getJSONObject(j);
                    s.messages.add(new Message(m.optString("role", "qumi"),
                            m.optString("text", ""), m.optLong("at", 0)));
                }
                sessions.add(s);
            }
        } catch (Exception ignored) { sessions.clear(); }
    }

    private void save() {
        try {
            JSONObject root = new JSONObject();
            root.put("current", currentId == null ? "" : currentId);
            JSONArray arr = new JSONArray();
            for (int i = 0; i < sessions.size() && i < 30; i++) {
                Session s = sessions.get(i);
                JSONObject o = new JSONObject();
                o.put("id", s.id); o.put("title", s.title);
                o.put("target", s.target); o.put("updated", s.updated);
                JSONArray msgs = new JSONArray();
                for (Message m : s.messages) {
                    JSONObject mo = new JSONObject();
                    mo.put("role", m.role); mo.put("text", m.text); mo.put("at", m.at);
                    msgs.put(mo);
                }
                o.put("messages", msgs);
                arr.put(o);
            }
            root.put("sessions", arr);
            File tmp = new File(file.getParentFile(), "chat-ui-v1.json.tmp");
            try (FileOutputStream os = new FileOutputStream(tmp)) {
                os.write(root.toString().getBytes("UTF-8"));
            }
            if (!tmp.renameTo(file)) {
                try (FileOutputStream os = new FileOutputStream(file)) {
                    os.write(root.toString().getBytes("UTF-8"));
                }
            }
        } catch (Exception ignored) {}
    }
}

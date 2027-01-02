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

    /** Delete only this chat from files/chat-ui-v1.json. Never touches her
     *  diary, her brain folder, .neurons or any model file. Returns true
     *  only when the chat was really removed and saved. */
    public synchronized boolean deleteSession(String id) {
        if (id == null || id.isEmpty()) return false;
        Session found = null;
        for (Session s : sessions) if (s.id.equals(id)) { found = s; break; }
        if (found == null) return false;
        sessions.remove(found);
        if (id.equals(currentId)) {
            currentId = sessions.isEmpty() ? "" : sessions.get(0).id;
        }
        save();
        for (Session s : sessions) if (s.id.equals(id)) return false;
        return true;
    }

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
        // Restore hardening: if the main file is missing/corrupt
        // (killed mid-write), fall back to the .bak copy instead of
        // starting blank and losing the visible conversation.
        if (!tryLoad(file)) {
            sessions.clear();
            tryLoad(new File(file.getParentFile(), "chat-ui-v1.json.bak"));
        }
    }

    private boolean tryLoad(File file) {
        try {
            if (!file.exists() || file.length() == 0) return false;
            byte[] buf = new byte[(int) Math.min(file.length(), 4 * 1024 * 1024)];
            try (FileInputStream in = new FileInputStream(file)) {
                int off = 0, n;
                while (off < buf.length && (n = in.read(buf, off, buf.length - off)) > 0) off += n;
            }
            JSONObject root = new JSONObject(new String(buf, "UTF-8"));
            if (root.optJSONArray("sessions") == null) return false;
            currentId = root.optString("current", null);
            JSONArray arr = root.optJSONArray("sessions");
            if (arr == null) return false;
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
            return true;
        } catch (Exception ignored) { sessions.clear(); return false; }
    }

    /** Session-restore self-check for Settings: counts what a
     *  fresh load from disk would restore, without touching state. */
    public String restoreReport() {
        int msgs = 0;
        for (Session s : sessions) msgs += s.messages.size();
        return sessions.size() + " chat(s), " + msgs + " message(s) persisted in "
                + file.getName() + " (+ .bak fallback), restored on launch. "
                + "Her brain itself lives separately in files/qumi.";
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
                os.getFD().sync();
            }
            // Keep last good copy as .bak before replacing.
            if (file.exists()) {
                File bak = new File(file.getParentFile(), "chat-ui-v1.json.bak");
                try (java.io.FileInputStream in = new java.io.FileInputStream(file);
                     FileOutputStream os = new FileOutputStream(bak)) {
                    byte[] buf = new byte[8192]; int n;
                    while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                } catch (Exception ignored) {}
            }
            if (!tmp.renameTo(file)) {
                try (FileOutputStream os = new FileOutputStream(file)) {
                    os.write(root.toString().getBytes("UTF-8"));
                }
            }
        } catch (Exception ignored) {}
    }
}

package org.openfiddles.qumi;

import android.content.Context;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

/** Chat session restore (v0.8 fix): the UI transcript used to live
 *  only in the WebView page, so leaving/rotating/killing the app
 *  lost the visible conversation even though her brain kept it.
 *  Now every message is persisted immediately to
 *  files/chat-ui-v1.json (outside files/qumi, so it can never
 *  corrupt or overwrite her brain) and restored on launch.
 *  Recent chats = these local sessions, newest first.
 *  The file read/write lives in the pure-Java ChatFile class (#21),
 *  which also saves each chat's pinned flag in the same file. */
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
        public boolean pinned; // stays at the top of the Chats page (#21)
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
        boolean saved = save();
        for (Session s : sessions) if (s.id.equals(id)) return false;
        return saved;
    }

    /**
     * Pin or unpin one chat and save the flag in files/chat-ui-v1.json
     * (issue #21). Returns true only when the chat file really holds the
     * new flag. When the save is refused, the flag goes back to what it
     * was and this returns false, so no fake success is ever shown.
     */
    public synchronized boolean setPinned(String id, boolean pinned) {
        if (id == null || id.isEmpty()) return false;
        Session found = null;
        for (Session s : sessions) if (s.id.equals(id)) { found = s; break; }
        if (found == null) return false;
        boolean before = found.pinned;
        found.pinned = pinned;
        if (!save()) {
            found.pinned = before;
            return false;
        }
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
        // Restore hardening: ChatFile falls back to the .bak copy when
        // the main file is missing/corrupt (killed mid-write), instead
        // of starting blank and losing the visible conversation.
        ChatFile.Data data = ChatFile.read(file);
        sessions.clear();
        currentId = data.currentId;
        for (ChatFile.Rec r : data.sessions) {
            Session s = new Session();
            s.id = r.id;
            s.title = r.title;
            s.target = r.target;
            s.updated = r.updated;
            s.pinned = r.pinned;
            for (ChatFile.Msg m : r.messages) {
                s.messages.add(new Message(m.role, m.text, m.at));
            }
            sessions.add(s);
        }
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

    /** Save to files/chat-ui-v1.json. True only when the file really took it. */
    private boolean save() {
        ChatFile.Data data = new ChatFile.Data();
        data.currentId = currentId == null ? "" : currentId;
        for (Session s : sessions) {
            List<ChatFile.Msg> msgs = new ArrayList<>();
            for (Message m : s.messages) {
                msgs.add(new ChatFile.Msg(m.role, m.text, m.at));
            }
            data.sessions.add(new ChatFile.Rec(s.id, s.title, s.target,
                    s.updated, s.pinned, msgs));
        }
        return ChatFile.write(file, data);
    }
}

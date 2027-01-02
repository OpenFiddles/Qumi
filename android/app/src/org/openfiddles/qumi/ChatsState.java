package org.openfiddles.qumi;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * Pure-Java state for the Chats page (issue #19). No Android imports, so
 * the desktop JDK test (ChatsStateTest) runs it directly. The real chats
 * stay in ChatStore / files/chat-ui-v1.json (one system only); this class
 * holds the page state: newest-first rows, opening a chat, starting a new
 * chat, the plain delete ask, the delete decision and the honest lines.
 */
public final class ChatsState {
    /** Smallest allowed touch target for a chat row and its buttons, in dp (#12). */
    public static final int MIN_ROW_TOUCH_DP = 48;

    /** First words of the person's first message, cut here if longer. */
    public static final int TITLE_MAX = 42;

    /** One plain line when there are no past chats yet. */
    public static final String EMPTY_LINE =
            "No past chats yet. Your chats will show up here.";

    /** One plain line after a chat was deleted. */
    public static final String DELETED_LINE = "Chat deleted.";

    /** One plain line when the chat could not be deleted. Never claims it was. */
    public static final String DELETE_FAILED_LINE = "The chat could not be deleted.";

    /** One plain line when the search words match no chat (issue #20). */
    public static final String NO_MATCH_LINE = "No chat holds those words.";

    /** A chat with no words from the person yet. */
    public static final String NEW_TITLE = "New chat";

    /** Plain chat data for the list (same shape as ChatStore.Session). */
    public static final class Message {
        public final String role;
        public final String text;
        public Message(String role, String text) {
            this.role = role == null ? "" : role;
            this.text = text == null ? "" : text;
        }
    }

    public static final class Chat {
        public final String id;
        public final String title;
        public final String target;
        public final long updatedMs;
        public final List<Message> messages;

        public Chat(String id, String title, String target, long updatedMs,
                    List<Message> messages) {
            this.id = id == null ? "" : id;
            this.title = title == null || title.trim().isEmpty() ? NEW_TITLE : title;
            this.target = target == null || target.isEmpty() ? "qumi" : target;
            this.updatedMs = updatedMs;
            this.messages = messages == null ? new ArrayList<>() : new ArrayList<>(messages);
        }
    }

    private final List<Chat> chats = new ArrayList<>();
    private String query = "";
    private String currentId = "";
    private String pendingDeleteId = "";
    private String line = "";

    /** Replace the rows from the real store, newest first, keeping the current chat. */
    public void reload(List<Chat> fromStore, String currentChatId) {
        chats.clear();
        if (fromStore != null) {
            for (Chat c : fromStore) if (c != null) chats.add(c);
        }
        chats.sort((a, b) -> Long.compare(b.updatedMs, a.updatedMs));
        currentId = currentChatId == null ? "" : currentChatId;
    }

    /** All chats, newest first (a copy; callers cannot change the state). */
    public List<Chat> rows() {
        List<Chat> out = new ArrayList<>(chats);
        out.sort((a, b) -> Long.compare(b.updatedMs, a.updatedMs));
        return out;
    }

    public int size() {
        return chats.size();
    }

    /**
     * Search words for the Chats page (issue #20). Typing filters the
     * rows as the person types. The words are trimmed and their spaces
     * are collapsed. An empty box shows every chat again.
     */
    public void setQuery(String q) {
        query = q == null ? "" : q.trim().replaceAll("\\s+", " ");
    }

    public String query() {
        return query;
    }

    public boolean isSearching() {
        return !query.isEmpty();
    }

    /**
     * Chats to show, newest first. With an empty box this is every chat.
     * With search words a chat matches when any of its messages holds
     * the words, whatever the case.
     */
    public List<Chat> matches() {
        List<Chat> all = rows();
        if (query.isEmpty()) return all;
        String needle = query.toLowerCase(Locale.US);
        List<Chat> out = new ArrayList<>();
        for (Chat c : all) {
            for (Message m : c.messages) {
                if (m.text.toLowerCase(Locale.US).contains(needle)) {
                    out.add(c);
                    break;
                }
            }
        }
        return out;
    }

    public int matchCount() {
        return matches().size();
    }

    /**
     * One small line that says how many chats match. Empty when the box
     * is empty (all chats show) or when nothing matches (the plain
     * no-match line shows instead).
     */
    public String countLine() {
        if (query.isEmpty()) return "";
        int n = matches().size();
        if (n == 0) return "";
        return n == 1 ? "1 chat matches." : n + " chats match.";
    }

    /** Plain spoken label for the search box. */
    public static String searchLabel() {
        return A11yState.LABEL_CHATS_SEARCH;
    }

    public String currentId() {
        return currentId;
    }

    /** The current chat, or null when none is selected. */
    public Chat current() {
        for (Chat c : chats) if (c.id.equals(currentId)) return c;
        return null;
    }

    public Chat find(String id) {
        if (id == null) return null;
        for (Chat c : chats) if (c.id.equals(id)) return c;
        return null;
    }

    /**
     * Save the current chat to the list, then start a fresh one on top.
     * The old chat keeps its messages and stays openable. Returns the new
     * chat, or null when the id is blank.
     */
    public Chat startNew(String newId, String target, long nowMs) {
        if (newId == null || newId.trim().isEmpty()) return null;
        pendingDeleteId = "";
        line = "";
        query = "";
        Chat fresh = new Chat(newId, NEW_TITLE, target, nowMs, new ArrayList<>());
        chats.add(fresh);
        currentId = fresh.id;
        return fresh;
    }

    /**
     * Tap a row: open that old chat again with its messages. Returns the
     * chat, or null when it is not in the list (current chat stays as is).
     */
    public Chat open(String id) {
        Chat c = find(id);
        if (c == null) return null;
        currentId = c.id;
        pendingDeleteId = "";
        line = "";
        query = "";
        return c;
    }

    /**
     * Tap delete on one chat: one plain ask that names the chat. Nothing is
     * deleted yet. Returns the ask line, or "" when the chat is not found.
     */
    public String askDelete(String id) {
        Chat c = find(id);
        if (c == null) {
            pendingDeleteId = "";
            return "";
        }
        pendingDeleteId = c.id;
        return deleteAsk(c.title);
    }

    public boolean isAskingDelete() {
        return !pendingDeleteId.isEmpty();
    }

    public String pendingDeleteQuestion() {
        Chat c = find(pendingDeleteId);
        return c == null ? "" : deleteAsk(c.title);
    }

    public String pendingDeleteId() {
        return pendingDeleteId;
    }

    /** The person said no (or closed the ask): nothing is deleted. */
    public boolean refuseDelete() {
        pendingDeleteId = "";
        return false;
    }

    /**
     * The person confirmed the delete. When the store really deleted the
     * chat, the row goes and one plain line says `Chat deleted.`. When the
     * store refused (or the chat is not there), the row stays and one
     * plain line says the chat could not be deleted. Never claims a delete
     * that did not happen.
     */
    public boolean confirmDelete(String id, boolean storeDeleted) {
        pendingDeleteId = "";
        Chat c = find(id);
        if (c == null || !storeDeleted) {
            line = DELETE_FAILED_LINE;
            return false;
        }
        chats.remove(c);
        if (currentId.equals(c.id)) {
            currentId = chats.isEmpty() ? "" : rows().get(0).id;
        }
        line = DELETED_LINE;
        return true;
    }

    /** The one plain line to show: the action line, else the empty-list line. */
    public String visibleLine() {
        if (!line.isEmpty()) return line;
        if (chats.isEmpty()) return EMPTY_LINE;
        if (!query.isEmpty() && matches().isEmpty()) return NO_MATCH_LINE;
        return "";
    }

    public void clearLine() {
        line = "";
    }

    /** Plain spoken label to open a chat row. */
    public static String labelOpen() {
        return A11yState.LABEL_OPEN_CHAT;
    }

    /** Plain spoken label to delete a chat row. */
    public static String labelDelete() {
        return A11yState.LABEL_DELETE_CHAT;
    }

    /** Short title from the first thing the person said. */
    public static String titleFor(String firstUserText) {
        if (firstUserText == null) return NEW_TITLE;
        String t = firstUserText.trim().replaceAll("\\s+", " ");
        if (t.isEmpty()) return NEW_TITLE;
        if (t.length() <= TITLE_MAX) return t;
        return t.substring(0, TITLE_MAX).trim() + "…";
    }

    /** When a chat was last used, in plain words. */
    public static String whenLine(long updatedMs, long nowMs) {
        if (updatedMs <= 0L) return "Saved on this phone";
        long diff = nowMs - updatedMs;
        if (diff < 60_000L) return "Just now";
        long minutes = diff / 60_000L;
        if (minutes < 60L) {
            return minutes + (minutes == 1L ? " minute ago" : " minutes ago");
        }
        long hours = minutes / 60L;
        if (hours < 24L) {
            return hours + (hours == 1L ? " hour ago" : " hours ago");
        }
        long days = hours / 24L;
        if (days < 7L) {
            return days + (days == 1L ? " day ago" : " days ago");
        }
        return new SimpleDateFormat("MMM d, yyyy", Locale.US)
                .format(new Date(updatedMs));
    }

    /**
     * One plain ask that names the chat and says only that chat goes.
     * Returns "" when the title is blank.
     */
    public static String deleteAsk(String title) {
        String t = title == null ? "" : title.trim().replaceAll("\\s+", " ");
        if (t.isEmpty()) return "";
        return "Delete " + t + "? Only this chat is deleted. " +
                "Her diary and brain stay safe.";
    }
}

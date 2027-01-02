package org.openfiddles.qumi;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Real desktop-JDK tests for the Chats page (issue #19): save a chat,
 *  start a new chat, open an old chat, delete a chat and refuse a delete.
 *  Each result is labeled proven (it really ran here), seeded, mocked,
 *  blocked or untested. No Android classes and no fakes. */
public class ChatsStateTest {
    private static int passed = 0, failed = 0;

    interface Check { void run() throws Exception; }

    private static void test(String name, Check c) {
        try {
            c.run();
            passed++;
            System.out.println("PROVEN " + name);
        } catch (Throwable t) {
            failed++;
            System.out.println("FAILED " + name + ": " + t);
        }
    }

    private static void eq(Object expected, Object actual) {
        if (expected == null ? actual != null : !expected.equals(actual)) {
            throw new AssertionError("expected " + expected + " but got " + actual);
        }
    }

    private static void ok(boolean cond, String why) {
        if (!cond) throw new AssertionError(why);
    }

    private static ChatsState.Chat chat(String id, String title, long updatedMs,
                                        String... msgs) {
        List<ChatsState.Message> m = new ArrayList<>();
        for (int i = 0; i + 1 < msgs.length; i += 2) {
            m.add(new ChatsState.Message(msgs[i], msgs[i + 1]));
        }
        return new ChatsState.Chat(id, title, "qumi", updatedMs, m);
    }

    public static void main(String[] args) {
        test("save a chat: the current chat is kept with title and when it happened", () -> {
            ChatsState s = new ChatsState();
            long now = 1_700_000_000_000L;
            s.reload(new ArrayList<>(), "");
            eq(ChatsState.EMPTY_LINE, s.visibleLine());
            ok(s.visibleLine().toLowerCase().contains("no past chats"), "empty line");
            ok(A11yState.isPlainLabel(ChatsState.EMPTY_LINE), "plain empty line");

            ChatsState.Chat a = s.startNew("chat-1", "qumi", now);
            ok(a != null, "new chat created");
            s.reload(Arrays.asList(chat("chat-1", ChatsState.titleFor("  Hello Qumi, how are you today?  "),
                    now, "you", "Hello Qumi, how are you today?")), "chat-1");
            eq(1, s.size());
            ChatsState.Chat saved = s.rows().get(0);
            eq("Hello Qumi, how are you today?", saved.title);
            eq(1, saved.messages.size());
            eq("you", saved.messages.get(0).role);
            eq("", s.visibleLine());
            // Newest first.
            s.reload(Arrays.asList(
                    chat("old", "Old chat", now - 3600_000L),
                    chat("new", "New chat", now)), "new");
            eq("new", s.rows().get(0).id);
            eq("old", s.rows().get(1).id);
        });

        test("start a new chat: old chat is saved first and a fresh one starts on top", () -> {
            ChatsState s = new ChatsState();
            long now = 1_700_000_000_000L;
            s.reload(Arrays.asList(
                    chat("chat-1", "First chat", now - 60_000L,
                            "you", "First chat", "qumi", "Hello.")), "chat-1");
            ChatsState.Chat fresh = s.startNew("chat-2", "qumi", now);
            ok(fresh != null, "fresh chat");
            eq("chat-2", fresh.id);
            eq(ChatsState.NEW_TITLE, fresh.title);
            eq(0, fresh.messages.size());
            eq("chat-2", s.currentId());
            eq(2, s.size());
            eq("chat-2", s.rows().get(0).id);
            eq("First chat", s.rows().get(1).title);
            eq(2, s.rows().get(1).messages.size());
            eq("chat-2", s.find("chat-2").id);
            eq(null, s.startNew("  ", "qumi", now));
        });

        test("open an old chat: tap a row brings back that chat and its messages", () -> {
            ChatsState s = new ChatsState();
            long now = 1_700_000_000_000L;
            s.reload(Arrays.asList(
                    chat("chat-1", "Old chat", now - 3600_000L,
                            "you", "Old question", "qumi", "Old answer"),
                    chat("chat-2", "Current chat", now,
                            "you", "New question", "qumi", "New answer")), "chat-2");
            ChatsState.Chat opened = s.open("chat-1");
            ok(opened != null, "old chat found");
            eq("chat-1", opened.id);
            eq("chat-1", s.currentId());
            eq("Old chat", s.current().title);
            eq(2, opened.messages.size());
            eq("Old question", opened.messages.get(0).text);
            eq("Old answer", opened.messages.get(1).text);
            // Tapping a missing row does nothing.
            eq(null, s.open("missing"));
            eq("chat-1", s.currentId());
        });

        test("delete a chat: plain ask names the chat, confirm deletes only that chat", () -> {
            ChatsState s = new ChatsState();
            long now = 1_700_000_000_000L;
            s.reload(Arrays.asList(
                    chat("chat-1", "Talk about apples", now - 120_000L),
                    chat("chat-2", "Talk about pears", now)), "chat-2");
            String ask = s.askDelete("chat-1");
            ok(ask.toLowerCase().contains("talk about apples"),
                    "ask names the chat: " + ask);
            ok(ask.toLowerCase().contains("only this chat"),
                    "ask says only this chat goes: " + ask);
            ok(!ask.contains("\n") && ask.length() < 160,
                    "one short plain ask line: " + ask);
            ok(s.isAskingDelete(), "ask is open");
            eq(ask, s.pendingDeleteQuestion());
            eq("chat-1", s.pendingDeleteId());
            eq(2, s.size()); // nothing deleted before the person says yes
            eq("", s.visibleLine());

            ok(s.confirmDelete("chat-1", true), "delete confirmed");
            ok(!s.isAskingDelete(), "ask closed");
            eq(1, s.size());
            eq(null, s.find("chat-1"));
            ok(s.find("chat-2") != null, "the other chat stays");
            eq(ChatsState.DELETED_LINE, s.visibleLine());
            ok(A11yState.isPlainLabel(ChatsState.DELETED_LINE), "plain deleted line");

            // Deleting the current chat moves to the next one and can empty the list.
            s.askDelete("chat-2");
            ok(s.confirmDelete("chat-2", true), "current chat deleted");
            eq(0, s.size());
            eq(ChatsState.DELETED_LINE, s.visibleLine());
            // A store refusal keeps the chat and never claims a delete.
            s.reload(Arrays.asList(chat("chat-3", "Keep me", now)), "chat-3");
            s.askDelete("chat-3");
            ok(!s.confirmDelete("chat-3", false), "refused by store");
            eq(1, s.size());
            ok(s.find("chat-3") != null, "chat kept on store failure");
            eq(ChatsState.DELETE_FAILED_LINE, s.visibleLine());
            ok(s.visibleLine().toLowerCase().contains("could not"),
                    "failure line says it did not happen: " + ChatsState.DELETE_FAILED_LINE);
            ok(!s.visibleLine().equals(ChatsState.DELETED_LINE),
                    "failure never reads as success");
            ok(A11yState.isPlainLabel(ChatsState.DELETE_FAILED_LINE), "plain failure line");
            // Missing chat: honest failure.
            s.clearLine();
            s.askDelete("nope");
            eq("", s.pendingDeleteQuestion());
            ok(!s.confirmDelete("nope", true), "missing chat not deleted");
            eq(ChatsState.DELETE_FAILED_LINE, s.visibleLine());
        });

        test("delete refused: when the person says no, nothing is deleted", () -> {
            ChatsState s = new ChatsState();
            long now = 1_700_000_000_000L;
            s.reload(Arrays.asList(
                    chat("chat-1", "Keep this chat", now - 60_000L),
                    chat("chat-2", "Current chat", now)), "chat-2");
            String ask = s.askDelete("chat-1");
            ok(ask.contains("Keep this chat"), "ask names the chat");
            ok(s.isAskingDelete(), "ask is open");
            ok(!s.refuseDelete(), "refuse returns false");
            ok(!s.isAskingDelete(), "ask closed");
            eq(2, s.size());
            ok(s.find("chat-1") != null, "the chat stays after a no");
            ok(s.currentId().equals("chat-2"), "current chat unchanged");
            eq("", s.visibleLine());
            eq("", s.pendingDeleteQuestion());
        });

        test("row title, when line, spoken labels and 48dp target", () -> {
            eq("Hello there", ChatsState.titleFor("  Hello   there  "));
            eq(ChatsState.NEW_TITLE, ChatsState.titleFor("   "));
            eq(ChatsState.NEW_TITLE, ChatsState.titleFor(null));
            String longText = "This is a much longer first message than fits on one row here";
            String title = ChatsState.titleFor(longText);
            ok(title.endsWith("…"), "long title ends with an ellipsis");
            ok(title.length() <= ChatsState.TITLE_MAX + 1, "title is short: " + title);

            long now = 1_700_000_000_000L;
            eq("Just now", ChatsState.whenLine(now - 5_000L, now));
            eq("1 minute ago", ChatsState.whenLine(now - 60_000L, now));
            eq("5 minutes ago", ChatsState.whenLine(now - 300_000L, now));
            eq("2 hours ago", ChatsState.whenLine(now - 7_200_000L, now));
            eq("1 day ago", ChatsState.whenLine(now - 86_400_000L, now));
            eq("3 days ago", ChatsState.whenLine(now - 3 * 86_400_000L, now));
            ok(ChatsState.whenLine(now - 30L * 86_400_000L, now).contains("20"),
                    "older date is plain");
            eq("Saved on this phone", ChatsState.whenLine(0L, now));

            eq("Open this chat", ChatsState.labelOpen());
            eq(A11yState.LABEL_OPEN_CHAT, ChatsState.labelOpen());
            eq("Delete this chat", ChatsState.labelDelete());
            eq(A11yState.LABEL_DELETE_CHAT, ChatsState.labelDelete());
            ok(A11yState.isPlainLabel(ChatsState.labelOpen()), "plain open label");
            ok(A11yState.isPlainLabel(ChatsState.labelDelete()), "plain delete label");
            eq(48, ChatsState.MIN_ROW_TOUCH_DP);
            ok(A11yState.meetsTouchTarget(
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f),
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f), 3f),
                    "48dp row target passes");
            ok(ChatsState.deleteAsk("").isEmpty(), "no ask without a chat name");
        });

        System.out.println("ChatsStateTest: " + passed + " passed (proven), " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

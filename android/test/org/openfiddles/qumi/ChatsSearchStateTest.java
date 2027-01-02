package org.openfiddles.qumi;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Real desktop-JDK tests for Chats search (issue #20): finds a chat by
 *  a word, ignores case, empty box shows all, no match gives one plain
 *  line, tapping a result opens that chat. Each result is labeled proven
 *  (it really ran here), seeded, mocked, blocked or untested. No Android
 *  classes and no fakes. */
public class ChatsSearchStateTest {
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

    private static ChatsState seeded() {
        long now = 1_700_000_000_000L;
        ChatsState s = new ChatsState();
        s.reload(Arrays.asList(
                chat("apples", "Talk about apples", now - 3600_000L,
                        "you", "I love apples in autumn",
                        "qumi", "Apples are sweet and good."),
                chat("dog", "My dog's name", now - 7200_000L,
                        "you", "What should I name my dog?",
                        "qumi", "Pip sounds nice."),
                chat("pears", "Talk about pears", now - 1800_000L,
                        "you", "Pears are sweet",
                        "qumi", "Yes, pears are sweet.")), "apples");
        return s;
    }

    public static void main(String[] args) {
        test("finds a chat by a word: search returns the chat that holds it", () -> {
            ChatsState s = seeded();
            s.setQuery("apples");
            List<ChatsState.Chat> m = s.matches();
            eq(1, m.size());
            eq("apples", m.get(0).id);
            eq("Talk about apples", m.get(0).title);
            ok(ChatsState.whenLine(m.get(0).updatedMs, 1_700_000_000_000L)
                    .contains("hour"), "row still shows its last used day");
            eq(1, s.matchCount());
            eq("1 chat matches.", s.countLine());
            // A word that sits only in her reply also matches.
            s.setQuery("Pip");
            eq(1, s.matchCount());
            eq("dog", s.matches().get(0).id);
            // A word in two chats gives two rows, newest first.
            s.setQuery("sweet");
            eq(2, s.matchCount());
            eq("pears", s.matches().get(0).id);
            eq("apples", s.matches().get(1).id);
            eq("2 chats match.", s.countLine());
            // Other chats stay hidden while the search is on.
            eq("", s.visibleLine());
        });

        test("ignores case: search matches whatever the case in box and chat", () -> {
            ChatsState s = seeded();
            s.setQuery("APPLES");
            eq(1, s.matchCount());
            eq("apples", s.matches().get(0).id);
            s.setQuery("doG");
            eq(1, s.matchCount());
            eq("dog", s.matches().get(0).id);
            s.setQuery("  pEaRs   ARE  ");
            eq(1, s.matchCount());
            eq("pears", s.matches().get(0).id);
            eq("1 chat matches.", s.countLine());
        });

        test("empty box shows all chats again, newest first", () -> {
            ChatsState s = seeded();
            s.setQuery("");
            eq(3, s.matchCount());
            eq("pears", s.matches().get(0).id);
            eq("apples", s.matches().get(1).id);
            eq("dog", s.matches().get(2).id);
            eq("", s.countLine());
            eq("", s.visibleLine());
            // Whitespace only counts as an empty box.
            s.setQuery("apples");
            s.setQuery("   ");
            eq("", s.query());
            eq(3, s.matchCount());
            eq("", s.countLine());
        });

        test("no match gives one plain line: no chat holds those words", () -> {
            ChatsState s = seeded();
            s.setQuery("zebra");
            eq(0, s.matchCount());
            eq("", s.countLine());
            eq(ChatsState.NO_MATCH_LINE, s.visibleLine());
            ok(s.visibleLine().toLowerCase().contains("no chat"), "plain no match line");
            ok(!s.visibleLine().contains("\n"), "one line only");
            ok(A11yState.isPlainLabel(ChatsState.NO_MATCH_LINE), "plain label");
            // Clearing the box brings every chat back.
            s.setQuery("");
            eq(3, s.matchCount());
            eq("", s.visibleLine());
        });

        test("tapping a result opens that chat with its messages", () -> {
            ChatsState s = seeded();
            s.setQuery("Pip");
            eq(1, s.matches().size());
            ChatsState.Chat opened = s.open(s.matches().get(0).id);
            ok(opened != null, "result found");
            eq("dog", opened.id);
            eq("dog", s.currentId());
            eq("My dog's name", s.current().title);
            eq(2, opened.messages.size());
            eq("What should I name my dog?", opened.messages.get(0).text);
            eq("Pip sounds nice.", opened.messages.get(1).text);
            // The search clears after opening, so all chats show next time.
            eq("", s.query());
            eq(3, s.matches().size());
        });

        test("search label is plain, 48dp target, and app has the label", () -> {
            eq("Search your past chats", ChatsState.searchLabel());
            eq(A11yState.LABEL_CHATS_SEARCH, ChatsState.searchLabel());
            ok(A11yState.isPlainLabel(ChatsState.searchLabel()), "plain search label");
            boolean found = false;
            for (String l : A11yState.allLabels()) {
                if (l.equals(ChatsState.searchLabel())) found = true;
            }
            ok(found, "search label is in allLabels");
            eq(48, ChatsState.MIN_ROW_TOUCH_DP);
            ok(A11yState.meetsTouchTarget(
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f),
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f), 3f),
                    "48dp search target passes");
        });

        System.out.println("ChatsSearchStateTest: " + passed + " passed (proven), " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

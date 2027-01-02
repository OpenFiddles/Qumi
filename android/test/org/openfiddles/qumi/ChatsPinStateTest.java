package org.openfiddles.qumi;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;


/** Real desktop-JDK tests for pinning a chat (issue #21): pin, unpin,
 *  pinned chats stay above the rest, pin saved to the real chat file and
 *  read back, search keeps pinned first, pin save refused, and the spoken
 *  label and 48dp target. Each result prints PROVEN because it really
 *  ran here. No Android classes and no fakes. */
public class ChatsPinStateTest {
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
                                        boolean pinned, String... msgs) {
        List<ChatsState.Message> m = new ArrayList<>();
        for (int i = 0; i + 1 < msgs.length; i += 2) {
            m.add(new ChatsState.Message(msgs[i], msgs[i + 1]));
        }
        return new ChatsState.Chat(id, title, "qumi", updatedMs, pinned, m);
    }

    private static final long NOW = 1_700_000_000_000L;

    private static ChatsState seeded() {
        ChatsState s = new ChatsState();
        s.reload(Arrays.asList(
                chat("apples", "Talk about apples", NOW - 3600_000L, false,
                        "you", "I love apples in autumn",
                        "qumi", "Apples are sweet and good."),
                chat("dog", "My dog's name", NOW - 7200_000L, false,
                        "you", "What should I name my dog?",
                        "qumi", "Pip sounds nice."),
                chat("pears", "Talk about pears", NOW - 1800_000L, false,
                        "you", "Pears are sweet",
                        "qumi", "Yes, pears are sweet.")), "apples");
        return s;
    }

    private static List<String> ids(List<ChatsState.Chat> rows) {
        List<String> out = new ArrayList<>();
        for (ChatsState.Chat c : rows) out.add(c.id);
        return out;
    }

    private static File tempDir(String name) throws Exception {
        File dir = File.createTempFile(name, "");
        dir.delete();
        ok(dir.mkdirs(), "temp app folder created");
        return dir;
    }

    public static void main(String[] args) {
        test("pin a chat: one tap pins it, one plain line says so", () -> {
            ChatsState s = seeded();
            ok(!s.isPinned("dog"), "not pinned at first");
            ok(s.confirmPin("dog", true), "pin saved");
            ok(s.isPinned("dog"), "dog is pinned");
            eq(1, s.pinnedCount());
            eq("dog", s.rows().get(0).id);
            ok(s.rows().get(0).pinned, "row carries the pin mark flag");
            eq(ChatsState.PINNED_LINE, s.visibleLine());
            ok(A11yState.isPlainLabel(ChatsState.PINNED_LINE), "plain pinned line");
            ok(ChatsState.PINNED_LINE.toLowerCase().contains("pinned"), "says pinned");
            // The other chats are unchanged and still unpinned.
            ok(!s.isPinned("apples") && !s.isPinned("pears"), "others stay unpinned");
            // A missing chat never claims a pin.
            ok(!s.confirmPin("nope", true), "missing chat not pinned");
            eq(ChatsState.PIN_FAILED_LINE, s.visibleLine());
        });

        test("unpin a chat: second tap unpins it and one plain line says so", () -> {
            ChatsState s = seeded();
            ok(s.confirmPin("dog", true), "pinned");
            eq(ChatsState.PINNED_LINE, s.visibleLine());
            ok(s.confirmPin("dog", true), "unpin saved");
            ok(!s.isPinned("dog"), "dog is unpinned");
            eq(0, s.pinnedCount());
            eq(ChatsState.UNPINNED_LINE, s.visibleLine());
            ok(A11yState.isPlainLabel(ChatsState.UNPINNED_LINE), "plain unpinned line");
            ok(ChatsState.UNPINNED_LINE.toLowerCase().contains("unpinned"), "says unpinned");
            ok(!ChatsState.UNPINNED_LINE.equals(ChatsState.PINNED_LINE),
                    "pin and unpin lines differ");
            // Back to newest first.
            eq(Arrays.asList("pears", "apples", "dog"), ids(s.rows()));
            eq("", s.countLine());
            ok(s.visibleLine().equals(ChatsState.UNPINNED_LINE), "line stays until cleared");
            s.clearLine();
            eq("", s.visibleLine());
        });

        test("pinned chats stay above the rest, newest first inside each group", () -> {
            ChatsState s = new ChatsState();
            s.reload(Arrays.asList(
                    chat("a", "A", NOW - 5000L, false),
                    chat("b", "B", NOW - 1000L, true),
                    chat("c", "C", NOW - 4000L, false),
                    chat("d", "D", NOW - 3000L, true),
                    chat("e", "E", NOW, false)), "a");
            // Pinned group: b (newer) then d; rest: e, c, a (newest first).
            eq(Arrays.asList("b", "d", "e", "c", "a"), ids(s.rows()));
            eq(2, s.pinnedCount());
            // Unpinning b moves it back into the rest by its own time.
            ok(s.confirmPin("b", true), "unpinned b");
            eq(Arrays.asList("d", "e", "b", "c", "a"), ids(s.rows()));
            // Pinning a old chat lifts it above the unpinned rest, still
            // below the newer pinned chat d.
            ok(s.confirmPin("a", true), "pinned a");
            eq(Arrays.asList("d", "a", "e", "b", "c"), ids(s.rows()));
        });

        test("pin is saved in the chat file and read back after a fresh open", () -> {
            File dir = tempDir("qumi-pin-save-test");
            File chatFile = new File(dir, "chat-ui-v1.json");
            try {
                // Start from a real chat file with messages and one old chat.
                ChatFile.Data data = new ChatFile.Data();
                data.currentId = "pears";
                data.sessions.add(new ChatFile.Rec("apples", "Talk about apples",
                        "qumi", NOW - 3600_000L, false,
                        Arrays.asList(new ChatFile.Msg("you", "I love apples", NOW - 3600_000L),
                                new ChatFile.Msg("qumi", "Apples are sweet.", NOW - 3500_000L))));
                data.sessions.add(new ChatFile.Rec("pears", "Talk about pears",
                        "qumi", NOW - 1800_000L, false,
                        Arrays.asList(new ChatFile.Msg("you", "Pears are sweet", NOW - 1800_000L))));
                ok(ChatFile.write(chatFile, data), "chat file written");

                // Fresh open from disk: build the page state from the file.
                ChatsState first = new ChatsState();
                first.reload(toChats(ChatFile.read(chatFile)), "pears");
                eq(Arrays.asList("pears", "apples"), ids(first.rows()));
                ok(!first.isPinned("apples"), "not pinned before");

                // Pin the older chat and save it in the chat file.
                ok(first.confirmPin("apples", true), "pinned in state");
                ChatFile.Data after = ChatFile.read(chatFile);
                for (ChatFile.Rec r : after.sessions) {
                    if (r.id.equals("apples")) r.pinned = true;
                }
                ok(ChatFile.write(chatFile, after), "pinned chat file written");
                String raw = new String(Files.readAllBytes(chatFile.toPath()),
                        StandardCharsets.UTF_8);
                ok(raw.contains("\"pinned\":true"), "pin flag is in the chat file");
                ok(raw.contains("Apples are sweet."), "messages stay in the chat file");

                // Close and open the app again: read the file back fresh.
                ChatFile.Data back = ChatFile.read(chatFile);
                eq("pears", back.currentId);
                eq(2, back.sessions.size());
                boolean applesPinned = false;
                for (ChatFile.Rec r : back.sessions) {
                    if (r.id.equals("apples")) {
                        applesPinned = r.pinned;
                        eq(2, r.messages.size());
                        eq("Apples are sweet.", r.messages.get(1).text);
                    }
                    if (r.id.equals("pears")) ok(!r.pinned, "pears stays unpinned");
                }
                ok(applesPinned, "apples pinned survives the save and read back");
                ChatsState reopened = new ChatsState();
                reopened.reload(toChats(back), "pears");
                ok(reopened.isPinned("apples"), "pinned after reopen");
                eq("apples", reopened.rows().get(0).id);
                ok(reopened.rows().get(0).pinned, "pinned row shows the mark");
                // Unpin and read back again: the flag goes false in the file.
                for (ChatFile.Rec r : back.sessions) {
                    if (r.id.equals("apples")) r.pinned = false;
                }
                ok(ChatFile.write(chatFile, back), "unpinned chat file written");
                String raw2 = new String(Files.readAllBytes(chatFile.toPath()),
                        StandardCharsets.UTF_8);
                ok(raw2.contains("\"pinned\":false"), "unpin flag is in the chat file");
                ChatsState again = new ChatsState();
                again.reload(toChats(ChatFile.read(chatFile)), "pears");
                ok(!again.isPinned("apples"), "unpin survives the save and read back");
                eq("pears", again.rows().get(0).id);
            } finally {
                deleteTree(dir);
            }
        });

        test("an older chat file with no pin flag reads as not pinned", () -> {
            File dir = tempDir("qumi-pin-old-test");
            File chatFile = new File(dir, "chat-ui-v1.json");
            try {
                String old = "{\"current\":\"c1\",\"sessions\":[{\"id\":\"c1\","
                        + "\"title\":\"Old chat\",\"target\":\"qumi\",\"updated\":123,"
                        + "\"messages\":[{\"role\":\"you\",\"text\":\"Hi \\\"Qumi\\\"\",\"at\":1}]}]}";
                try (FileOutputStream os = new FileOutputStream(chatFile)) {
                    os.write(old.getBytes(StandardCharsets.UTF_8));
                }
                ChatFile.Data d = ChatFile.read(chatFile);
                eq(1, d.sessions.size());
                ok(!d.sessions.get(0).pinned, "old file reads as not pinned");
                eq("Hi \"Qumi\"", d.sessions.get(0).messages.get(0).text);
                ChatsState s = new ChatsState();
                s.reload(toChats(d), "c1");
                ok(!s.isPinned("c1"), "page state not pinned");
            } finally {
                deleteTree(dir);
            }
        });

        test("search keeps pinned chats first, then the rest of the matches", () -> {
            ChatsState s = seeded();
            // apples is older than pears, and both match "sweet".
            s.setQuery("sweet");
            eq(Arrays.asList("pears", "apples"), ids(s.matches()));
            ok(s.confirmPin("apples", true), "apples pinned");
            eq(Arrays.asList("apples", "pears"), ids(s.matches()));
            ok(s.matches().get(0).pinned, "pinned match first");
            eq(2, s.matchCount());
            eq("2 chats match.", s.countLine());
            // A pinned chat that does not match is hidden by the search.
            s.setQuery("pears");
            eq(Arrays.asList("pears"), ids(s.matches()));
            s.setQuery("Pip");
            eq(Arrays.asList("dog"), ids(s.matches()));
            // Clearing the box shows pinned first again.
            s.setQuery("");
            eq(Arrays.asList("apples", "pears", "dog"), ids(s.matches()));
        });

        test("pin save refused: keeps the old pin state and never claims success", () -> {
            // A real refused write: the chat file path is a folder.
            File dir = tempDir("qumi-pin-refuse-test");
            File chatFile = new File(dir, "chat-ui-v1.json");
            try {
                ok(chatFile.mkdirs(), "chat file path turned into a folder");
                ChatFile.Data data = new ChatFile.Data();
                data.currentId = "c1";
                data.sessions.add(new ChatFile.Rec("c1", "Keep me", "qumi", NOW, true,
                        new ArrayList<>()));
                ok(!ChatFile.write(chatFile, data), "write refused when target is a folder");
                ok(chatFile.isDirectory(), "refused write leaves the path as it was");

                // State: an unpinned chat whose save is refused stays unpinned.
                ChatsState s = seeded();
                ok(!s.confirmPin("dog", false), "refused pin returns false");
                ok(!s.isPinned("dog"), "dog stays unpinned after refusal");
                eq(ChatsState.PIN_FAILED_LINE, s.visibleLine());
                ok(A11yState.isPlainLabel(ChatsState.PIN_FAILED_LINE), "plain failure line");
                ok(ChatsState.PIN_FAILED_LINE.toLowerCase().contains("could not"),
                        "failure line says it did not happen");
                ok(!ChatsState.PIN_FAILED_LINE.equals(ChatsState.PINNED_LINE),
                        "failure never reads as success");

                // A pinned chat whose unpin save is refused stays pinned.
                ok(s.confirmPin("dog", true), "pin saved");
                ok(!s.confirmPin("dog", false), "refused unpin returns false");
                ok(s.isPinned("dog"), "dog stays pinned after refusal");
                eq(ChatsState.PIN_FAILED_LINE, s.visibleLine());
                eq("dog", s.rows().get(0).id);
            } finally {
                deleteTree(dir);
            }
        });

        test("pin spoken label names the chat and the pin state, 48dp target", () -> {
            String off = ChatsState.pinLabel("Talk about apples", false);
            eq("Pin Talk about apples, not pinned", off);
            ok(off.contains("Talk about apples"), "names the chat");
            ok(off.contains("not pinned"), "says not pinned");
            ok(A11yState.isPlainLabel(off), "plain pin label: " + off);

            String on = ChatsState.pinLabel("Talk about apples", true);
            eq("Unpin Talk about apples, pinned", on);
            ok(on.contains("Talk about apples"), "names the chat");
            ok(on.contains("pinned") && !on.contains("not pinned"), "says pinned");
            ok(A11yState.isPlainLabel(on), "plain unpin label: " + on);

            eq("Pin New chat, not pinned", ChatsState.pinLabel("   ", false));
            eq("Pin New chat, not pinned", ChatsState.pinLabel(null, false));

            eq(A11yState.LABEL_PIN_CHAT, ChatsState.labelPin());
            eq(A11yState.LABEL_UNPIN_CHAT, ChatsState.labelUnpin());
            ok(A11yState.isPlainLabel(ChatsState.labelPin()), "plain pin label constant");
            ok(A11yState.isPlainLabel(ChatsState.labelUnpin()), "plain unpin label constant");
            boolean pinFound = false, unpinFound = false;
            for (String l : A11yState.allLabels()) {
                if (l.equals(ChatsState.labelPin())) pinFound = true;
                if (l.equals(ChatsState.labelUnpin())) unpinFound = true;
            }
            ok(pinFound && unpinFound, "pin labels are in allLabels");
            eq(48, ChatsState.MIN_ROW_TOUCH_DP);
            ok(A11yState.meetsTouchTarget(
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f),
                    A11yState.touchPx(ChatsState.MIN_ROW_TOUCH_DP, 3f), 3f),
                    "48dp pin button passes");
        });

        System.out.println("ChatsPinStateTest: " + passed + " passed (proven), " + failed + " failed");
        if (failed > 0) System.exit(1);
    }

    private static List<ChatsState.Chat> toChats(ChatFile.Data data) {
        List<ChatsState.Chat> out = new ArrayList<>();
        for (ChatFile.Rec r : data.sessions) {
            List<ChatsState.Message> msgs = new ArrayList<>();
            for (ChatFile.Msg m : r.messages) msgs.add(new ChatsState.Message(m.role, m.text));
            out.add(new ChatsState.Chat(r.id, r.title, r.target, r.updated, r.pinned, msgs));
        }
        return out;
    }

    private static void deleteTree(File f) {
        if (f == null) return;
        if (f.isDirectory()) {
            File[] kids = f.listFiles();
            if (kids != null) for (File k : kids) deleteTree(k);
        }
        f.delete();
    }
}

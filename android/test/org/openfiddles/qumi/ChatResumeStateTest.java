package org.openfiddles.qumi;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/** Real desktop-JDK tests for "keep the chat and what you typed"
 *  (issue #15): the saved snapshot round trip, the long-draft rule
 *  (newest part kept, older text dropped), the plain restored and
 *  nothing lines, the server-waiting line that keeps the saved text,
 *  the clear-draft action that touches nothing else, and the small
 *  resume file in the app folder. No Android classes, no fakes, and
 *  no test sends a message or touches a network. */
public class ChatResumeStateTest {
    private static int passed = 0, failed = 0;

    interface Check { void run() throws Exception; }

    private static void test(String name, Check c) {
        try {
            c.run();
            passed++;
            System.out.println("PASS " + name);
        } catch (Throwable t) {
            failed++;
            System.out.println("FAIL " + name + ": " + t);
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

    private static ChatResumeState.Snapshot snapshot(String draft, List<ChatResumeState.Msg> msgs) {
        return new ChatResumeState.Snapshot("chat-7", "qumi", draft, false, msgs);
    }

    private static List<ChatResumeState.Msg> twoMsgs() {
        List<ChatResumeState.Msg> msgs = new ArrayList<>();
        msgs.add(new ChatResumeState.Msg("you", "hello Qumi"));
        msgs.add(new ChatResumeState.Msg("qumi", "hi Alyshia\nline two"));
        return msgs;
    }

    public static void main(String[] args) {
        test("draft and last messages round trip exactly through the saved blob", () -> {
            String draft = "  typed but not sent\nsecond line — café 🌙  ";
            ChatResumeState.Snapshot s = snapshot(draft, twoMsgs());
            String blob = ChatResumeState.encode(s);
            ok(blob.startsWith(ChatResumeState.HEADER + "\n"), "has header");
            ChatResumeState.Snapshot back = ChatResumeState.decode(blob);
            ok(back != null, "decoded");
            eq("chat-7", back.sessionId);
            eq("qumi", back.target);
            eq(draft, back.draft);
            ok(!back.trimmed, "short draft not trimmed");
            eq(2, back.messages.size());
            eq("you", back.messages.get(0).role);
            eq("hello Qumi", back.messages.get(0).text);
            eq("qumi", back.messages.get(1).role);
            eq("hi Alyshia\nline two", back.messages.get(1).text);
        });

        test("nothing saved gives the plain nothing-to-restore line", () -> {
            eq(ChatResumeState.NOTHING_LINE, ChatResumeState.restoredLine(null));
            ChatResumeState.Snapshot empty = snapshot("", new ArrayList<>());
            ok(!empty.hasContent(), "empty snapshot has no content");
            eq(ChatResumeState.NOTHING_LINE, ChatResumeState.restoredLine(empty));
            List<String> lines = ChatResumeState.lines(empty, true);
            eq(1, lines.size());
            eq(ChatResumeState.NOTHING_LINE, lines.get(0));
            eq(null, ChatResumeState.decode(null));
            eq(null, ChatResumeState.decode(""));
            eq(null, ChatResumeState.decode("not a saved chat"));
            eq(null, ChatResumeState.decode("qumi-resume-v1\ns x\n"));
            eq(ChatResumeState.NOTHING_LINE, ChatResumeState.lines(null, false).get(0));
        });

        test("restored line says where she left off and never claims a message was sent", () -> {
            ChatResumeState.Snapshot s = snapshot("half a thought", twoMsgs());
            eq(ChatResumeState.RESTORED_LINE, ChatResumeState.restoredLine(s));
            String line = ChatResumeState.RESTORED_LINE;
            ok(line.startsWith("Picked up where you left off"), line);
            ok(line.contains("Nothing was sent"), line);
            ok(!line.toLowerCase().contains("was sent to qumi"), "never claims sent");
            List<String> lines = ChatResumeState.lines(s, true);
            eq(1, lines.size());
            eq(ChatResumeState.RESTORED_LINE, lines.get(0));
            ok(!ChatResumeState.CLEARED_LINE.toLowerCase().contains("sent"), "clear line no send");
            ok(!ChatResumeState.DROPPED_LINE.toLowerCase().contains("sent to"), "dropped no send");
        });

        test("a very long draft keeps the newest part and says older text was dropped", () -> {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < ChatResumeState.MAX_DRAFT_CHARS + 345; i++) {
                sb.append((char) ('a' + (i % 26)));
            }
            sb.append(" NEWEST-END");
            String raw = sb.toString();
            ok(ChatResumeState.isTooLong(raw), "over the limit");
            ok(!ChatResumeState.isTooLong("short"), "short not too long");

            ChatResumeState.Snapshot s = snapshot(raw, twoMsgs());
            ChatResumeState.Snapshot g = ChatResumeState.guard(s);
            ok(g.trimmed, "marked trimmed");
            ok(g.draft.endsWith("NEWEST-END"), "keeps the newest end");
            ok(raw.endsWith(g.draft), "draft is the exact tail of the typed text");
            eq(ChatResumeState.MAX_DRAFT_CHARS, g.draft.length());
            ok(g.draft.length() < raw.length(), "older text dropped");

            ChatResumeState.Snapshot back = ChatResumeState.decode(ChatResumeState.encode(s));
            ok(back.trimmed, "trimmed flag survives the save");
            eq(g.draft, back.draft);

            List<String> lines = ChatResumeState.lines(back, true);
            eq(2, lines.size());
            eq(ChatResumeState.RESTORED_LINE, lines.get(0));
            eq(ChatResumeState.DROPPED_LINE, lines.get(1));
            ok(ChatResumeState.DROPPED_LINE.toLowerCase().contains("older text"), "names old text");
            ok(ChatResumeState.DROPPED_LINE.toLowerCase().contains("dropped"), "says dropped");

            // Exactly the limit is kept whole, no dropped line.
            StringBuilder at = new StringBuilder();
            for (int i = 0; i < ChatResumeState.MAX_DRAFT_CHARS; i++) at.append('x');
            ChatResumeState.Snapshot exact = ChatResumeState.guard(snapshot(at.toString(), null));
            ok(!exact.trimmed, "at the limit not trimmed");
            eq(ChatResumeState.MAX_DRAFT_CHARS, exact.draft.length());
        });

        test("server not ready after restore gives one plain waiting line and keeps the text", () -> {
            ChatResumeState.Snapshot s = snapshot("keep this in the box", twoMsgs());
            List<String> lines = ChatResumeState.lines(s, false);
            eq(2, lines.size());
            eq(ChatResumeState.RESTORED_LINE, lines.get(0));
            eq(ChatResumeState.SERVER_WAITING_LINE, lines.get(1));
            String wait = ChatResumeState.SERVER_WAITING_LINE;
            ok(wait.toLowerCase().contains("not ready"), wait);
            ok(wait.toLowerCase().contains("waiting"), wait);
            ok(wait.toLowerCase().contains("still in the message box"), wait);
            ok(wait.contains("Nothing was sent"), wait);
            // The saved draft itself is untouched by the waiting state.
            eq("keep this in the box", s.draft);
            // No waiting line when the draft is empty.
            List<String> onlyMessages = ChatResumeState.lines(snapshot("", twoMsgs()), false);
            eq(1, onlyMessages.size());
            // At most the restored, dropped and waiting lines: one plain line each.
            StringBuilder longDraft = new StringBuilder();
            for (int i = 0; i < ChatResumeState.MAX_DRAFT_CHARS + 5; i++) longDraft.append('z');
            List<String> all = ChatResumeState.lines(snapshot(longDraft.toString(), twoMsgs()), false);
            eq(3, all.size());
            eq(ChatResumeState.DROPPED_LINE, all.get(1));
            eq(ChatResumeState.SERVER_WAITING_LINE, all.get(2));
        });

        test("saved messages keep only the newest 100, in order", () -> {
            List<ChatResumeState.Msg> many = new ArrayList<>();
            for (int i = 0; i < ChatResumeState.MAX_MESSAGES + 25; i++) {
                many.add(new ChatResumeState.Msg(i % 2 == 0 ? "you" : "qumi", "message " + i));
            }
            ChatResumeState.Snapshot g = ChatResumeState.guard(snapshot("draft", many));
            eq(ChatResumeState.MAX_MESSAGES, g.messages.size());
            eq("message 25", g.messages.get(0).text);
            eq("message " + (ChatResumeState.MAX_MESSAGES + 24), g.messages.get(g.messages.size() - 1).text);
            ChatResumeState.Snapshot back = ChatResumeState.decode(ChatResumeState.encode(snapshot("draft", many)));
            eq(ChatResumeState.MAX_MESSAGES, back.messages.size());
            eq("message 25", back.messages.get(0).text);
        });

        test("resume file holds the snapshot and clear draft deletes only that file", () -> {
            File dir = File.createTempFile("qumi-resume-test", "");
            dir.delete();
            ok(dir.mkdirs(), "temp app folder created");
            File chatHistory = new File(dir, "chat-ui-v1.json");
            File diary = new File(dir, "qumi/diary.txt");
            File brain = new File(dir, "qumi/qq.neurons");
            ok(diary.getParentFile().mkdirs(), "qumi folder created");
            try (FileOutputStream os = new FileOutputStream(chatHistory)) {
                os.write("{\"sessions\":[]}".getBytes(StandardCharsets.UTF_8));
            }
            try (FileOutputStream os = new FileOutputStream(diary)) {
                os.write("her diary stays".getBytes(StandardCharsets.UTF_8));
            }
            try (FileOutputStream os = new FileOutputStream(brain)) {
                os.write(new byte[]{1, 2, 3, 4});
            }

            ChatResumeState.Snapshot s = snapshot("my saved draft", twoMsgs());
            ok(ChatResumeState.save(dir, s), "saved to app folder");
            File resumeFile = new File(dir, ChatResumeState.FILE_NAME);
            ok(resumeFile.isFile(), "resume file exists");
            ChatResumeState.Snapshot loaded = ChatResumeState.load(dir);
            ok(loaded != null, "loaded back");
            eq("my saved draft", loaded.draft);
            eq(2, loaded.messages.size());
            eq("chat-7", loaded.sessionId);

            // Clear draft: only the resume file goes; chat history, diary, brain stay.
            ok(ChatResumeState.clearDraftFile(dir), "clear draft returns true");
            ok(!resumeFile.exists(), "resume file gone");
            eq(null, ChatResumeState.load(dir));
            ok(chatHistory.isFile(), "saved chat history untouched");
            eq("{\"sessions\":[]}", new String(java.nio.file.Files.readAllBytes(chatHistory.toPath()),
                    StandardCharsets.UTF_8));
            ok(diary.isFile(), "diary untouched");
            eq("her diary stays", new String(java.nio.file.Files.readAllBytes(diary.toPath()),
                    StandardCharsets.UTF_8));
            ok(brain.isFile() && brain.length() == 4, "brain file untouched");
            // Clearing again is safe.
            ok(ChatResumeState.clearDraftFile(dir), "clear draft twice is safe");
            // The in-memory clearDraft keeps the messages and drops only the text.
            ChatResumeState.Snapshot cleared = ChatResumeState.clearDraft(s);
            eq("", cleared.draft);
            eq(2, cleared.messages.size());
            eq("hello Qumi", cleared.messages.get(0).text);
            ok(!cleared.trimmed, "cleared draft is not marked trimmed");

            // A damaged resume file reads as nothing, not as a crash.
            try (FileOutputStream os = new FileOutputStream(resumeFile)) {
                os.write("qumi-resume-v1\nbroken".getBytes(StandardCharsets.UTF_8));
            }
            eq(null, ChatResumeState.load(dir));
            dir.delete();
        });

        test("clear draft spoken label is plain words", () -> {
            ok(A11yState.isPlainLabel(A11yState.LABEL_CLEAR_DRAFT),
                    "plain label: " + A11yState.LABEL_CLEAR_DRAFT);
            ok(A11yState.LABEL_CLEAR_DRAFT.toLowerCase().contains("draft"),
                    "names the draft");
        });

        System.out.println("ChatResumeStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

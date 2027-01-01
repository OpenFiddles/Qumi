package org.openfiddles.qumi;

/** Real desktop-JDK tests for the share-into-Qumi state (issue #13):
 *  exact text, empty shares, the long-text limit and plain note, the
 *  text/plain-only rule, and the status lines. No Android classes, no
 *  fakes, and no test sends a message or touches a network. */
public class ShareStateTest {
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

    public static void main(String[] args) {
        test("shared text lands in the box exactly, nothing stripped or added", () -> {
            String raw = "  Hello Qumi!\nLine two with tabs\tend  ";
            ShareState.Result r = ShareState.fromShare("text/plain", raw);
            ok(r.accepted, "text/plain accepted");
            eq(raw, r.text);
            ok(!r.trimmed, "short text not trimmed");
            eq("", r.note);
            eq(ShareState.SHARED_READY_LINE, ShareState.statusLine(r));
            ok(r.text.contains("\n"), "newlines kept");
            ok(r.text.startsWith("  ") && r.text.endsWith("  "), "spaces kept");
        });

        test("an empty or null share opens chat with an empty box", () -> {
            ShareState.Result empty = ShareState.fromShare("text/plain", "");
            ok(empty.accepted, "empty text/plain accepted");
            eq("", empty.text);
            ok(empty.isEmpty(), "empty box");
            ok(!empty.trimmed, "not trimmed");
            eq("", empty.note);
            eq("", ShareState.statusLine(empty));

            ShareState.Result missing = ShareState.fromShare("text/plain", null);
            ok(missing.accepted, "null text accepted as empty");
            eq("", missing.text);
            eq("", ShareState.statusLine(missing));
        });

        test("long shared text is cut to the limit with a plain note", () -> {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < ShareState.MAX_CHARS + 500; i++) sb.append((char) ('a' + (i % 26)));
            String raw = sb.toString();
            ShareState.Result r = ShareState.fromShare("text/plain", raw);
            ok(r.accepted, "accepted");
            ok(r.trimmed, "trimmed flag set");
            eq(ShareState.MAX_CHARS, r.text.length());
            eq(raw.substring(0, ShareState.MAX_CHARS), r.text);
            eq(ShareState.TRIMMED_NOTE, r.note);
            eq(ShareState.TRIMMED_NOTE, ShareState.statusLine(r));
            ok(r.note.contains("20,000"), "names the kept limit");
            ok(r.note.toLowerCase().contains("too long"), "says it was too long");
            ok(r.note.toLowerCase().contains("rest was not added"), "says the rest was skipped");
            ok(!r.note.toLowerCase().contains("sent"), "never says it was sent");
        });

        test("text exactly at the limit is kept whole", () -> {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < ShareState.MAX_CHARS; i++) sb.append('x');
            ShareState.Result r = ShareState.fromShare("text/plain", sb.toString());
            ok(!r.trimmed, "exactly the limit is not trimmed");
            eq(ShareState.MAX_CHARS, r.text.length());
            eq("", r.note);
            eq(ShareState.SHARED_READY_LINE, ShareState.statusLine(r));
        });

        test("only text/plain shares are accepted", () -> {
            ok(ShareState.isSupportedType("text/plain"), "plain");
            ok(ShareState.isSupportedType("TEXT/PLAIN"), "upper case");
            ok(ShareState.isSupportedType("text/plain; charset=utf-8"), "charset param");
            ok(!ShareState.isSupportedType("image/png"), "image rejected");
            ok(!ShareState.isSupportedType("text/html"), "html rejected");
            ok(!ShareState.isSupportedType("application/pdf"), "pdf rejected");
            ok(!ShareState.isSupportedType(""), "empty rejected");
            ok(!ShareState.isSupportedType(null), "null rejected");

            ShareState.Result img = ShareState.fromShare("image/png", "not text");
            ok(!img.accepted, "image share ignored");
            eq("", img.text);
            eq("", ShareState.statusLine(img));

            ShareState.Result nullMime = ShareState.fromShare(null, "text");
            ok(!nullMime.accepted, "missing type ignored");
        });

        test("status line says the person still chooses to send", () -> {
            ShareState.Result r = ShareState.fromShare("text/plain", "read this later");
            ok(!ShareState.statusLine(r).toLowerCase().contains("sent"), "not sent");
            ok(ShareState.statusLine(r).toLowerCase().contains("choose"), "person chooses");
            ok(ShareState.statusLine(r).contains("message box"), "names the message box");
            eq("", ShareState.statusLine(null));
        });

        System.out.println("ShareStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

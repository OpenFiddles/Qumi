package org.openfiddles.qumi;

/** Real desktop-JDK tests for copying Qumi's reply with one tap (issue
 *  #18): copy taken, clipboard refused, reply with no text, and the
 *  copied line hiding again. Also the exact word-for-word text, the
 *  plain spoken label and the 48dp touch target. No Android classes and
 *  no fakes. */
public class CopyStateTest {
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
        test("copy taken: tap copies the reply word for word and shows the copied line", () -> {
            CopyState s = new CopyState();
            String reply = "  Hello from Qumi.\nSecond line stays.  ";
            ok(s.hasCopyButton(reply), "reply with text has a copy button");
            eq(CopyState.Action.COPY, s.tap("msg-1", reply));
            eq(reply, s.copyText(reply));
            ok(s.copyText(reply).startsWith("  "), "leading spaces kept");
            ok(s.copyText(reply).endsWith("  "), "trailing spaces kept");
            ok(s.copyText(reply).contains("\n"), "line break kept");
            eq("", s.line(1000L));
            s.copied(1000L);
            eq(CopyState.COPIED_LINE, s.line(1000L));
            eq(CopyState.COPIED_LINE, s.line(1500L));
            ok(s.isVisible(1500L), "copied line is visible");
            ok(CopyState.COPIED_LINE.toLowerCase().contains("copied"), "says copied");
            ok(A11yState.isPlainLabel(CopyState.COPIED_LINE),
                    "plain line: " + CopyState.COPIED_LINE);
        });

        test("clipboard refused: plain line says it did not work, never claims a copy", () -> {
            CopyState s = new CopyState();
            eq(CopyState.Action.COPY, s.tap("msg-1", "A reply."));
            s.refused(1000L);
            eq(CopyState.FAILED_LINE, s.line(1000L));
            ok(CopyState.isFailureLine(s.line(1000L)), "failure line");
            ok(s.line(1000L).toLowerCase().contains("did not work"), "says did not work");
            ok(!s.line(1000L).toLowerCase().contains("copied"),
                    "never claims a copy: " + CopyState.FAILED_LINE);
            ok(A11yState.isPlainLabel(CopyState.FAILED_LINE),
                    "plain line: " + CopyState.FAILED_LINE);
            ok(s.isVisible(1500L), "failed line is visible");
        });

        test("reply with no text: no copy button and no copy", () -> {
            CopyState s = new CopyState();
            ok(!s.hasCopyButton(""), "empty reply has no copy button");
            ok(!s.hasCopyButton("   \n "), "blank reply has no copy button");
            ok(!s.hasCopyButton(null), "null reply has no copy button");
            eq(CopyState.Action.NONE, s.tap("msg-1", ""));
            eq(CopyState.Action.NONE, s.tap("msg-1", "   "));
            eq(CopyState.Action.NONE, s.tap("msg-1", null));
            eq("", s.copyText(""));
            eq("", s.copyText(null));
            eq("", s.line(2000L));
            ok(!s.isVisible(2000L), "no line without a copy");
            // A reply with text still copies.
            ok(s.hasCopyButton("Qumi wrote this."), "real text has a copy button");
        });

        test("copied line hides by itself after a few seconds", () -> {
            CopyState s = new CopyState();
            ok(CopyState.HIDE_AFTER_MS >= 2000L && CopyState.HIDE_AFTER_MS <= 5000L,
                    "a few seconds: " + CopyState.HIDE_AFTER_MS);
            s.copied(10000L);
            eq(CopyState.COPIED_LINE, s.line(10000L));
            ok(s.isVisible(10000L + CopyState.HIDE_AFTER_MS - 1),
                    "still visible just before the hide time");
            eq(CopyState.HIDE_AFTER_MS - 1, s.remainingMs(10000L + 1));
            eq("", s.line(10000L + CopyState.HIDE_AFTER_MS));
            ok(!s.isVisible(10000L + CopyState.HIDE_AFTER_MS), "hidden at the hide time");
            eq("", s.line(10000L + CopyState.HIDE_AFTER_MS + 5000L));
            eq(0L, s.remainingMs(10000L + CopyState.HIDE_AFTER_MS));
            // A second tap starts the timer again.
            s.copied(20000L);
            eq(CopyState.COPIED_LINE, s.line(20000L));
            ok(s.isVisible(22000L), "new tap shows the line again");
            eq("", s.line(20000L + CopyState.HIDE_AFTER_MS));
        });

        test("failed line also hides and a new copy replaces it", () -> {
            CopyState s = new CopyState();
            s.refused(1000L);
            eq(CopyState.FAILED_LINE, s.line(1500L));
            s.copied(1600L);
            eq(CopyState.COPIED_LINE, s.line(1700L));
            eq("", s.line(1600L + CopyState.HIDE_AFTER_MS));
        });

        test("copy button label is Copy this reply and target is 48dp", () -> {
            eq("Copy this reply", CopyState.label());
            eq(A11yState.LABEL_COPY_REPLY, CopyState.label());
            ok(A11yState.isPlainLabel(CopyState.label()),
                    "plain label: " + CopyState.label());
            eq(48, CopyState.MIN_COPY_TOUCH_DP);
            ok(A11yState.meetsTouchTarget(
                    A11yState.touchPx(CopyState.MIN_COPY_TOUCH_DP, 3f),
                    A11yState.touchPx(CopyState.MIN_COPY_TOUCH_DP, 3f), 3f),
                    "48dp target passes");
            // The copied line and failure line are short and different.
            ok(!CopyState.COPIED_LINE.equals(CopyState.FAILED_LINE),
                    "failure never reads as success");
        });

        System.out.println("CopyStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

package org.openfiddles.qumi;

import java.util.List;

/** Real desktop-JDK tests for "Qumi's thinking" (issue #16): the
 *  folded card title, plain stripping of the think markers, no card
 *  and an honest plain line when a reply has no thinking text, the
 *  card starting folded and one tap opening or folding it, the plain
 *  spoken label, and the 48dp touch target. No Android classes, no
 *  fakes, and no test invents thinking text. */
public class ThinkingStateTest {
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
        test("clean strips only the think markers and keeps her words exact", () -> {
            String raw = "<|think_s>\n[fact] sky -> blue (confidence 0.90)\n"
                    + "weighed blue 0.90, red 0.10\n<|think_e>";
            eq("[fact] sky -> blue (confidence 0.90)\nweighed blue 0.90, red 0.10",
                    ThinkingState.clean(raw));
            // Real streamed think lines joined with newlines, markers absent.
            eq("line one\nline two", ThinkingState.clean("line one\nline two"));
            // One en-dash and non-English letters stay exactly as typed.
            eq("café — ok", ThinkingState.clean("  café — ok  "));
            eq("", ThinkingState.clean(null));
            eq("", ThinkingState.clean(""));
            eq("", ThinkingState.clean("   \n  \n"));
        });

        test("a reply with no thinking text shows no card and says so plainly", () -> {
            ok(!ThinkingState.hasThinking(null), "null has no thinking");
            ok(!ThinkingState.hasThinking(""), "empty has no thinking");
            ok(!ThinkingState.hasThinking("  \n "), "blank has no thinking");
            ok(!ThinkingState.hasThinking("<|think_s><|think_e>"), "empty markers = no thinking");
            ok(!ThinkingState.hasThinking("<|think_s>\n  \n<|think_e>"), "blank block = no thinking");
            for (String raw : new String[]{null, "", "  ", "<|think_s><|think_e>"}) {
                ok(ThinkingState.shownLines(raw, ThinkingState.startsFolded()).isEmpty(),
                        "folded shows no card");
                ok(ThinkingState.shownLines(raw, false).isEmpty(),
                        "open shows no card");
            }
            String line = ThinkingState.noThinkLine();
            eq(ThinkingState.NO_THINK_LINE, line);
            ok(line.toLowerCase().contains("no thinking"), line);
            ok(A11yState.isPlainLabel(line), "plain line: " + line);
        });

        test("card title is 'Qumi's thinking' and starts folded", () -> {
            eq("Qumi's thinking", ThinkingState.CARD_TITLE);
            ok(A11yState.isPlainLabel(ThinkingState.CARD_TITLE),
                    "plain title: " + ThinkingState.CARD_TITLE);
            ok(ThinkingState.startsFolded(), "starts folded");
            String think = "<|think_s>\nstep one\nstep two\n<|think_e>";
            List<String> folded = ThinkingState.shownLines(think, ThinkingState.startsFolded());
            eq(1, folded.size());
            eq(ThinkingState.CARD_TITLE, folded.get(0));
            ok(!folded.contains("step one"), "thinking text hidden while folded");
        });

        test("one tap opens the card and shows her plain thinking text", () -> {
            String think = "<|think_s>\nstep one\nstep two\n<|think_e>";
            boolean folded = ThinkingState.startsFolded();
            folded = ThinkingState.toggle(folded);
            ok(!folded, "tap opens");
            List<String> open = ThinkingState.shownLines(think, folded);
            eq(2, open.size());
            eq(ThinkingState.CARD_TITLE, open.get(0));
            eq("step one\nstep two", open.get(1));
            eq(ThinkingState.clean(think), open.get(1));
            // A second tap folds it again.
            folded = ThinkingState.toggle(folded);
            ok(folded, "tap folds");
            eq(1, ThinkingState.shownLines(think, folded).size());
        });

        test("spoken label says a tap can open or fold the card", () -> {
            String open = ThinkingState.spokenLabel(true);
            String fold = ThinkingState.spokenLabel(false);
            eq(A11yState.LABEL_THINKING_OPEN, open);
            eq(A11yState.LABEL_THINKING_FOLD, fold);
            ok(open.toLowerCase().contains("tap to open"), open);
            ok(fold.toLowerCase().contains("tap to fold"), fold);
            ok(open.toLowerCase().contains("thinking"), open);
            ok(fold.toLowerCase().contains("thinking"), fold);
            ok(A11yState.isPlainLabel(open), "plain open label: " + open);
            ok(A11yState.isPlainLabel(fold), "plain fold label: " + fold);
            String[] all = A11yState.allLabels();
            boolean hasOpen = false, hasFold = false;
            for (String l : all) {
                if (l.equals(A11yState.LABEL_THINKING_OPEN)) hasOpen = true;
                if (l.equals(A11yState.LABEL_THINKING_FOLD)) hasFold = true;
            }
            ok(hasOpen && hasFold, "labels are in A11yState.allLabels()");
        });

        test("card touch target is at least 48dp", () -> {
            ok(ThinkingState.MIN_CARD_TOUCH_DP >= A11yState.MIN_TOUCH_DP,
                    "card target is at least the 48dp minimum");
            eq(48, ThinkingState.MIN_CARD_TOUCH_DP);
            int px = A11yState.touchPx(ThinkingState.MIN_CARD_TOUCH_DP, 3f);
            ok(A11yState.meetsTouchTarget(px, px, 3f), "48dp card target passes");
            int px275 = A11yState.touchPx(ThinkingState.MIN_CARD_TOUCH_DP, 2.75f);
            ok(A11yState.meetsTouchTarget(px275, px275, 2.75f),
                    "48dp card target on 2.75 density");
        });

        test("thinking text never adds a card above a message with no thinking", () -> {
            List<String> none = ThinkingState.shownLines("", false);
            ok(none.isEmpty(), "no card, no invented lines");
            String raw = "<|think_s>only a thought<|think_e>";
            ok(ThinkingState.hasThinking(raw), "real thinking has a card");
            ok(ThinkingState.shownLines(raw, true).size() == 1, "folded card has title only");
            ok(ThinkingState.shownLines(raw, false).size() == 2, "open card has title and text");
        });

        System.out.println("ThinkingStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

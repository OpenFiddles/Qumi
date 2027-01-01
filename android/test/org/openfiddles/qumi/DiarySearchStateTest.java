package org.openfiddles.qumi;

/** Real desktop-JDK tests for the Diary search box, the mood picker
 *  and the empty result (issue #14): query paths, mood toggle,
 *  counts and plain lines. No Android classes, no fakes, and no test
 *  touches a network or writes a diary line. */
public class DiarySearchStateTest {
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
        test("search box builds the real query path with encoded words", () -> {
            eq("/api/diary/search", DiarySearchState.queryPath("", ""));
            eq("/api/diary/search", DiarySearchState.queryPath("   ", ""));
            eq("/api/diary/search", DiarySearchState.queryPath(null, null));
            eq("/api/diary/search?search=rain",
                    DiarySearchState.queryPath("  rain  ", ""));
            eq("/api/diary/search?search=rain%20moon",
                    DiarySearchState.queryPath("rain moon", ""));
            eq("/api/diary/search?search=a%26b%23c",
                    DiarySearchState.queryPath("a&b#c", ""));
            eq("/api/diary/search?search=caf%C3%A9",
                    DiarySearchState.queryPath("café", ""));
            ok(!DiarySearchState.queryPath("rain", "").contains(" "),
                    "no raw spaces in the path");
            ok(DiarySearchState.hasFilter("rain", ""), "words are a filter");
            ok(DiarySearchState.hasFilter("  ", "low"), "mood is a filter");
            ok(!DiarySearchState.hasFilter("  ", ""), "empty means newest lines");
            ok(!DiarySearchState.hasFilter(null, null), "null means newest lines");
        });

        test("mood picker picks low, mid or high and clears on the same choice", () -> {
            ok(DiarySearchState.isValidMood("low"), "low valid");
            ok(DiarySearchState.isValidMood("mid"), "mid valid");
            ok(DiarySearchState.isValidMood("high"), "high valid");
            ok(!DiarySearchState.isValidMood("happy"), "other names rejected");
            ok(!DiarySearchState.isValidMood(""), "empty is no mood");
            ok(!DiarySearchState.isValidMood(null), "null is no mood");

            eq("Low", DiarySearchState.moodLabel("low"));
            eq("Mid", DiarySearchState.moodLabel("mid"));
            eq("High", DiarySearchState.moodLabel("high"));
            eq("", DiarySearchState.moodLabel(""));

            // Pick -> on, same pick -> cleared, different pick -> switch.
            String m = DiarySearchState.toggleMood("", "low");
            eq("low", m);
            eq("", DiarySearchState.toggleMood(m, "low"));
            eq("high", DiarySearchState.toggleMood(m, "high"));
            eq("low", DiarySearchState.toggleMood("high", "low"));
            eq("low", DiarySearchState.toggleMood("low", "notamood"));
            // Query path carries the mood, alone or with words.
            eq("/api/diary/search?mood=mid", DiarySearchState.queryPath("", "mid"));
            eq("/api/diary/search?search=River&mood=low",
                    DiarySearchState.queryPath(" River ", "low"));
            eq("/api/diary/search?search=moon&mood=high",
                    DiarySearchState.queryPath("moon", "high"));
        });

        test("empty result shows an honest zero count and a plain no-match line", () -> {
            eq("Lines searched: 5. Lines matched: 0.",
                    DiarySearchState.countsLine(5, 0));
            eq("Lines searched: 0. Lines matched: 0.",
                    DiarySearchState.countsLine(0, 0));
            eq("Lines searched: 5. Lines matched: 2.",
                    DiarySearchState.countsLine(5, 2));
            ok(DiarySearchState.NO_MATCH_LINE.contains("No diary lines matched"),
                    "plain no-match line");
            ok(!DiarySearchState.NO_MATCH_LINE.toLowerCase().contains("error"),
                    "no-match is not an error");
            ok(!DiarySearchState.NO_MATCH_LINE.toLowerCase().contains("failed"),
                    "no-match is not a failure");
            // No "too many" line when every match is shown or none matched.
            eq("", DiarySearchState.tooManyLine(0, 0));
            eq("", DiarySearchState.tooManyLine(2, 2));
            eq("", DiarySearchState.tooManyLine(5, 20));
        });

        test("too many matches says only the first 20 show", () -> {
            String line = DiarySearchState.tooManyLine(27, DiarySearchState.MAX_SHOWN);
            eq(20, DiarySearchState.MAX_SHOWN);
            ok(line.contains("only the first 20"), line);
            ok(line.toLowerCase().contains("too many"), line);
            ok(line.contains("shown"), line);
            ok(DiarySearchState.tooManyLine(21, 20).contains("20"),
                    "21 matched shows the 20 limit");
        });

        test("searching, offline and server-not-ready each give one plain line", () -> {
            eq(DiarySearchState.SEARCHING_LINE, DiarySearchState.searchingLine(""));
            ok(DiarySearchState.searchingLine("rain").contains("rain"),
                    "names the words");
            ok(DiarySearchState.searchingLine("rain").toLowerCase().contains("searching"),
                    "says it is searching");
            eq(OfflineState.OFFLINE_LINE, DiarySearchState.offlineLine());
            eq(OfflineState.OFFLINE_LINE,
                    DiarySearchState.errorLine(true, "Connection refused"));
            eq(DiarySearchState.SERVER_NOT_READY_LINE,
                    DiarySearchState.errorLine(false, "Failed to connect to /127.0.0.1:7777"));
            eq(DiarySearchState.SERVER_NOT_READY_LINE,
                    DiarySearchState.errorLine(false, "Connection refused"));
            eq(DiarySearchState.SEARCH_FAILED_LINE,
                    DiarySearchState.errorLine(false, "HTTP 404 /api/diary/search"));
            eq(DiarySearchState.SEARCH_FAILED_LINE,
                    DiarySearchState.errorLine(false, null));
            ok(!DiarySearchState.SERVER_NOT_READY_LINE.toLowerCase().contains("exception"),
                    "plain words only, no code words");
        });

        test("mood chips have spoken labels that are plain words", () -> {
            for (String m : new String[]{"low", "mid", "high"}) {
                String label = DiarySearchState.moodA11yLabel(m);
                ok(A11yState.isPlainLabel(label), "plain mood label: " + label);
                ok(label.toLowerCase().contains(m), "names the mood: " + label);
            }
            ok(A11yState.isPlainLabel(A11yState.LABEL_DIARY_SEARCH),
                    "search box label");
            ok(A11yState.isPlainLabel(A11yState.LABEL_DIARY_SEARCH_ACTION),
                    "search button label");
            ok(A11yState.isPlainLabel(A11yState.LABEL_DIARY_REFRESH),
                    "refresh button label");
        });

        System.out.println("DiarySearchStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

package org.openfiddles.qumi;

/** Real desktop-JDK tests for the offline line state (issue #10): the
 *  plain words, the banner transitions with explicit caller times, and
 *  the skipped update line. No Android classes, no fakes, and no test
 *  pretends a real network state. */
public class OfflineStateTest {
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
        test("offline line is one short sentence naming what still works", () -> {
            String line = OfflineState.OFFLINE_LINE;
            eq(1, line.split("\n").length);
            ok(line.startsWith("Qumi is offline."), "starts plainly with offline");
            String lower = line.toLowerCase();
            ok(lower.contains("talking to her"), "names talking to her");
            ok(lower.contains("memory"), "names her memory");
            ok(lower.contains("diary"), "names her diary");
            ok(lower.contains("backups"), "names backups");
            ok(!lower.contains("server"), "no technical words");
            ok(!lower.contains("api"), "no technical words");
            ok(line.length() <= 120, "short enough for one small line");
        });

        test("back online and skipped update lines are one plain line each", () -> {
            eq("Qumi is back online.", OfflineState.BACK_ONLINE_LINE);
            eq(1, OfflineState.BACK_ONLINE_LINE.split("\n").length);
            String skip = OfflineState.UPDATE_SKIPPED_LINE;
            eq(1, skip.split("\n").length);
            ok(skip.contains("offline, so I cannot check for a release right now"),
                    "says plainly the check was skipped because offline");
        });

        test("update skip line is shown only when offline", () -> {
            eq(null, OfflineState.updateSkipLine(true));
            eq(OfflineState.UPDATE_SKIPPED_LINE, OfflineState.updateSkipLine(false));
        });

        test("first online state shows nothing", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            eq(null, b.onNetwork(true, 1000L));
            eq(null, b.current(1000L));
            eq(null, b.current(5000L));
        });

        test("first offline state shows the offline line and keeps it", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            eq(OfflineState.OFFLINE_LINE, b.onNetwork(false, 1000L));
            eq(OfflineState.OFFLINE_LINE, b.current(1001L));
            eq(OfflineState.OFFLINE_LINE, b.current(900000L));
            // A repeated offline event does not flicker or hide.
            eq(OfflineState.OFFLINE_LINE, b.onNetwork(false, 2000L));
        });

        test("network back shows back online, then hides itself within a few seconds", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            b.onNetwork(false, 1000L);
            eq(OfflineState.BACK_ONLINE_LINE, b.onNetwork(true, 2000L));
            eq(OfflineState.BACK_ONLINE_LINE, b.current(2000L));
            eq(OfflineState.BACK_ONLINE_LINE, b.tick(2000L + OfflineState.BACK_ONLINE_MS - 1));
            // Hidden by itself once the time is up, no tap needed.
            eq(null, b.tick(2000L + OfflineState.BACK_ONLINE_MS));
            eq(null, b.current(2000L + OfflineState.BACK_ONLINE_MS));
            ok(OfflineState.BACK_ONLINE_MS <= 5000L, "hides within a few seconds");
        });

        test("tick keeps offline line and hides only the back-online line", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            b.onNetwork(false, 0L);
            eq(OfflineState.OFFLINE_LINE, b.tick(10000L));
            b.onNetwork(true, 10000L);
            eq(null, b.tick(20000L));
            b.onNetwork(false, 30000L);
            eq(OfflineState.OFFLINE_LINE, b.onNetwork(false, 40000L));
        });

        test("offline again during back-online returns to the offline line", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            b.onNetwork(false, 0L);
            eq(OfflineState.BACK_ONLINE_LINE, b.onNetwork(true, 1000L));
            eq(OfflineState.OFFLINE_LINE, b.onNetwork(false, 2000L));
            eq(OfflineState.OFFLINE_LINE, b.current(2000L));
            eq(OfflineState.OFFLINE_LINE, b.tick(10000L));
        });

        test("repeated online events after recovery do not restart the back-online line", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            b.onNetwork(false, 0L);
            eq(OfflineState.BACK_ONLINE_LINE, b.onNetwork(true, 1000L));
            eq(OfflineState.BACK_ONLINE_LINE, b.onNetwork(true, 2000L));
            eq(null, b.tick(1000L + OfflineState.BACK_ONLINE_MS));
        });

        test("repeated online events while online stay hidden", () -> {
            OfflineState.Banner b = new OfflineState.Banner();
            b.onNetwork(true, 0L);
            eq(null, b.onNetwork(true, 1000L));
            eq(null, b.tick(2000L));
        });

        System.out.println("OfflineStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

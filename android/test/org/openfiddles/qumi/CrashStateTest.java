package org.openfiddles.qumi;

import java.util.TimeZone;

/** Real desktop-JDK tests for the crash card state (issue #9): the crash
 *  line, the plain card words, and the parsing of the real `qq verify`
 *  and `qq backup` output. No Android classes, no fakes, and no crash
 *  is triggered in the app. */
public class CrashStateTest {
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
        final TimeZone utc = TimeZone.getTimeZone("UTC");

        test("crash note is one small line with time, type and screen", () -> {
            String line = CrashState.formatLine(1798641000000L,
                    "IllegalStateException", "Settings");
            ok(!line.contains("\n"), "must be one line");
            ok(line.contains("unix=1798641000000"), "time: " + line);
            ok(line.contains("type=IllegalStateException"), "type: " + line);
            ok(line.contains("screen=Settings"), "screen: " + line);
            CrashState.CrashInfo i = CrashState.parse(line + "\n");
            ok(i != null, "must parse back");
            eq(1798641000000L, i.timeMs);
            eq("IllegalStateException", i.errorType);
            eq("Settings", i.screen);
        });

        test("crash note keeps tabs and newlines out of the fields", () -> {
            String line = CrashState.formatLine(1000L, "Bad\nType\tHere",
                    "Set\ttings\n");
            ok(!line.contains("\n"), "no newline in line: " + line);
            CrashState.CrashInfo i = CrashState.parse(line);
            ok(i != null, "parses");
            eq("Bad Type Here", i.errorType);
            eq("Set tings", i.screen);
        });

        test("empty and malformed crash notes return null", () -> {
            eq(null, CrashState.parse(null));
            eq(null, CrashState.parse(""));
            eq(null, CrashState.parse("   \n"));
            eq(null, CrashState.parse("garbage"));
            eq(null, CrashState.parse("unix=abc\ttype=X\tscreen=Main"));
            eq(null, CrashState.parse("unix=0\ttype=X\tscreen=Main"));
            eq(null, CrashState.parse("unix=123\ttype=\tscreen=Main"));
        });

        test("time text is plain local date and minute", () -> {
            // 1798641000 = 2026-12-30 14:30 UTC
            eq("2026-12-30 14:30",
                    CrashState.formatTime(1798641000000L, utc));
            eq("2026-12-30 09:30",
                    CrashState.formatTime(1798641000000L,
                            TimeZone.getTimeZone("GMT-05:00")));
        });

        test("card says what happened, when, and that it was the last run", () -> {
            CrashState.CrashInfo i =
                    new CrashState.CrashInfo(1798641000000L,
                            "NullPointerException", "Main");
            ok(CrashState.HEADLINE.contains("last run"),
                    "headline: " + CrashState.HEADLINE);
            String d = CrashState.detail(i);
            ok(d.contains("NullPointerException"), "error type: " + d);
            ok(d.contains("Main screen"), "screen: " + d);
            ok(d.contains("When: "), "when: " + d);
            ok(CrashState.unreadable().contains("could not be read"),
                    "honest unreadable line");
        });

        test("data whole line comes from real qq verify output", () -> {
            String out = "files found: 7, expected: 7, readable: 7\n"
                    + "  .qumi: readable, 1 KB\n"
                    + "  .qumi-config: readable, 1 KB\n"
                    + "  .quPhonics: readable, 12 KB\n"
                    + "  .quKnowledge: readable, 2 KB\n"
                    + "  .quMath: readable, 1 KB\n"
                    + "  .quThink: readable, 1 KB\n"
                    + "  diary.txt: readable, 1 KB\n"
                    + "Live data folder is whole: /data/user/0/org.openfiddles.qumi/files/qumi\n";
            eq("Her data is whole: 7 of 7 files are readable.",
                    CrashState.verifyLine(out));
        });

        test("data not whole names the missing file", () -> {
            String out = "files found: 6, expected: 7, readable: 6\n"
                    + "  .quMath: missing\n"
                    + "Live data folder is NOT whole: /x/qumi (.quMath missing)\n";
            eq("Her data is not whole: .quMath is missing.",
                    CrashState.verifyLine(out));
        });

        test("data not whole names an unreadable file and its reason", () -> {
            String out = "Live data folder is NOT whole: /x/qumi "
                    + "(.quPhonics unreadable: Permission denied (os error 13))\n";
            eq("Her data is not whole: .quPhonics is unreadable: "
                    + "Permission denied (os error 13).",
                    CrashState.verifyLine(out));
        });

        test("data not whole names a damaged file and more than one", () -> {
            String out = "Live data folder is NOT whole: /x/qumi "
                    + "(.quPhonics not valid: only 3 chunks; diary.txt missing)\n";
            eq("Her data is not whole: .quPhonics is not valid: only 3 chunks; "
                    + "diary.txt is missing.", CrashState.verifyLine(out));
        });

        test("verify refusal is said plainly", () -> {
            String out = "qq verify: could not verify \u2014 data folder not found: "
                    + "/x/qumi\n";
            eq("Her data could not be checked: data folder not found: /x/qumi.",
                    CrashState.verifyLine(out));
        });

        test("no clear verify answer is honest, never whole", () -> {
            String no = CrashState.verifyLine("");
            ok(no.startsWith("Her data could not be checked:"), no);
            eq("Her data could not be checked: qq verify gave no answer.",
                    CrashState.verifyLine(null));
            String junk = CrashState.verifyLine("something went wrong\n");
            ok(junk.startsWith("Her data could not be checked:"), junk);
            ok(CrashState.verifyError("no binary").startsWith(
                    "Her data could not be checked:"), "error line");
        });

        test("backup done says where the copy went", () -> {
            String out = "Backed up 7 files (12 KB) to "
                    + "/data/user/0/org.openfiddles.qumi/files/backups/2026-12-31-1430\n";
            eq("Backup done: 7 files (12 KB) saved to "
                    + "/data/user/0/org.openfiddles.qumi/files/backups/2026-12-31-1430.",
                    CrashState.backupLine(out));
        });

        test("backup failure says plainly it could not be made", () -> {
            String out = "qq backup: could not back up \u2014 brain files are missing: "
                    + ".quMath (run qq setup first)\n";
            eq("Backup could not be made: brain files are missing: .quMath "
                    + "(run qq setup first).", CrashState.backupLine(out));
            String sameMinute = "qq backup: could not back up \u2014 backup folder "
                    + "already exists: /x/backups/2026-12-31-1430 (not overwritten)\n";
            ok(CrashState.backupLine(sameMinute).startsWith(
                    "Backup could not be made: backup folder already exists:"),
                    "same minute refusal");
        });

        test("no clear backup answer is honest, never done", () -> {
            String no = CrashState.backupLine("");
            ok(no.startsWith("Backup could not be made:"), no);
            eq("Backup could not be made: qq backup gave no answer.",
                    CrashState.backupLine(null));
            String junk = CrashState.backupLine("something odd\n");
            ok(junk.startsWith("Backup could not be made:"), junk);
            ok(CrashState.backupError("no binary").startsWith(
                    "Backup could not be made:"), "error line");
        });

        System.out.println("CrashStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

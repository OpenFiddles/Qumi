package org.openfiddles.qumi;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.TimeZone;

/** Pure-Java state for the crash recovery card (issue #9). No Android
 *  imports here, so android/test/org/openfiddles/qumi/CrashStateTest
 *  compiles and runs on a desktop JDK inside android/build-apk.sh.
 *
 *  It only formats and reads text:
 *  - one small crash line (time, error type, last screen name),
 *  - the plain words on the card,
 *  - the real output of `qq verify` and `qq backup` turned into one
 *    honest line each. No second copy of the verify or backup logic:
 *    the text parsed here is printed by the real qq binary. */
public final class CrashState {
    private CrashState() {}

    /** Crash note file in app storage (outside her brain folder). */
    public static final String FILE_NAME = "last-crash.txt";

    public static final String HEADLINE = "Qumi crashed on the last run";

    public static final class CrashInfo {
        public final long timeMs;
        public final String errorType;
        public final String screen;

        public CrashInfo(long timeMs, String errorType, String screen) {
            this.timeMs = timeMs;
            this.errorType = errorType;
            this.screen = screen;
        }
    }

    private static String clean(String s, String fallback) {
        if (s == null) return fallback;
        String c = s.replace('\t', ' ').replace('\n', ' ').replace('\r', ' ')
                .trim();
        if (c.isEmpty()) return fallback;
        if (c.length() > 120) c = c.substring(0, 120);
        return c;
    }

    /** One small line: unix time in ms, error type, last screen name. */
    public static String formatLine(long timeMs, String errorType, String screen) {
        return "unix=" + Math.max(0, timeMs)
                + "\ttype=" + clean(errorType, "UnknownError")
                + "\tscreen=" + clean(screen, "unknown");
    }

    /** Reads the one crash line. Returns null when the note is empty or
     *  malformed, so the card can say plainly that it could not be read. */
    public static CrashInfo parse(String content) {
        if (content == null) return null;
        int nl = content.indexOf('\n');
        String line = (nl >= 0 ? content.substring(0, nl) : content).trim();
        if (line.isEmpty()) return null;
        String time = null, type = null, screen = null;
        for (String part : line.split("\t")) {
            if (part.startsWith("unix=")) time = part.substring(5).trim();
            else if (part.startsWith("type=")) type = part.substring(5).trim();
            else if (part.startsWith("screen=")) screen = part.substring(7).trim();
        }
        if (time == null || type == null || screen == null) return null;
        long ms;
        try {
            ms = Long.parseLong(time);
        } catch (NumberFormatException e) {
            return null;
        }
        if (ms <= 0 || type.isEmpty() || screen.isEmpty()) return null;
        return new CrashInfo(ms, type, screen);
    }

    public static String formatTime(long ms) {
        return formatTime(ms, TimeZone.getDefault());
    }

    public static String formatTime(long ms, TimeZone tz) {
        SimpleDateFormat f = new SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US);
        f.setTimeZone(tz);
        return f.format(new Date(ms));
    }

    /** What happened and when, under the headline. */
    public static String detail(CrashInfo info) {
        return "What happened: " + info.errorType + " on the " + info.screen
                + " screen.\nWhen: " + formatTime(info.timeMs) + ".";
    }

    /** Honest wording when the crash note exists but cannot be read. */
    public static String unreadable() {
        return "Qumi stopped on the last run, but the crash note could not be read.";
    }

    private static String firstNonEmpty(String[] lines) {
        for (String l : lines) {
            String t = l.trim();
            if (!t.isEmpty()) return t;
        }
        return null;
    }

    private static String valueAfter(String s, String key) {
        int i = s.indexOf(key);
        if (i < 0) return null;
        String rest = s.substring(i + key.length()).trim();
        int comma = rest.indexOf(',');
        if (comma >= 0) rest = rest.substring(0, comma).trim();
        if (rest.isEmpty()) return null;
        for (int k = 0; k < rest.length(); k++) {
            if (!Character.isDigit(rest.charAt(k))) return null;
        }
        return rest;
    }

    /** "7 of 7 files are readable" from qq verify's counts line. */
    private static String wholeCounts(String counts) {
        if (counts == null) return null;
        String readable = valueAfter(counts, "readable:");
        String expected = valueAfter(counts, "expected:");
        if (readable == null || expected == null) return null;
        return readable + " of " + expected + " files are readable";
    }

    /** Turns qq verify's problem list (".quMath missing; ...") into
     *  plain words, keeping the exact file names and reasons. */
    static String problemText(String problems) {
        StringBuilder sb = new StringBuilder();
        for (String part : problems.split("; ")) {
            String t = part.trim();
            if (t.isEmpty()) continue;
            int sp = t.indexOf(' ');
            String name = sp < 0 ? t : t.substring(0, sp);
            String rest = sp < 0 ? "" : t.substring(sp + 1).trim();
            String phr;
            if (rest.equals("missing")) phr = name + " is missing";
            else if (rest.startsWith("unreadable")) phr = name + " is " + rest;
            else if (rest.startsWith("not valid")) phr = name + " is " + rest;
            else if (rest.isEmpty()) phr = name + " has a problem";
            else phr = name + " is " + rest;
            if (sb.length() > 0) sb.append("; ");
            sb.append(phr);
        }
        return sb.toString();
    }

    /** One honest line from the real `qq verify` output on her live
     *  data: whole, not whole with the file named, or could not check. */
    public static String verifyLine(String output) {
        if (output == null) {
            return "Her data could not be checked: qq verify gave no answer.";
        }
        String[] lines = output.split("\r?\n");
        String closing = null;
        for (int i = lines.length - 1; i >= 0; i--) {
            String t = lines[i].trim();
            if (t.startsWith("Live data folder is whole:")
                    || t.startsWith("Live data folder is NOT whole:")) {
                closing = t;
                break;
            }
        }
        if (closing != null) {
            if (closing.startsWith("Live data folder is whole:")) {
                String counts = null;
                for (String l : lines) {
                    String t = l.trim();
                    if (t.startsWith("files found:")) { counts = t; break; }
                }
                String half = wholeCounts(counts);
                return half == null ? "Her data is whole."
                        : "Her data is whole: " + half + ".";
            }
            String marker = "Live data folder is NOT whole:";
            String rest = closing.substring(marker.length()).trim();
            String problems = null;
            int open = rest.indexOf(" (");
            if (open >= 0 && rest.endsWith(")")) {
                problems = rest.substring(open + 2, rest.length() - 1).trim();
            }
            if (problems != null && !problems.isEmpty()) {
                String plain = problemText(problems);
                if (!plain.isEmpty()) {
                    return "Her data is not whole: " + plain + ".";
                }
            }
            return "Her data is not whole.";
        }
        for (String l : lines) {
            String t = l.trim();
            if (t.startsWith("qq verify: could not verify")) {
                int dash = t.indexOf('\u2014');
                String reason = dash >= 0 ? t.substring(dash + 1).trim() : t;
                return "Her data could not be checked: " + reason + ".";
            }
        }
        String first = firstNonEmpty(lines);
        if (first == null) {
            return "Her data could not be checked: qq verify gave no answer.";
        }
        return "Her data could not be checked: qq verify gave no clear answer.";
    }

    /** One honest line from the real `qq backup` output: done and where
     *  the copy went, or could not be made with the real reason. */
    public static String backupLine(String output) {
        if (output == null) {
            return "Backup could not be made: qq backup gave no answer.";
        }
        String[] lines = output.split("\r?\n");
        for (String l : lines) {
            String t = l.trim();
            if (t.startsWith("Backed up ")) {
                int to = t.indexOf(" to ", "Backed up ".length());
                if (to > 0) {
                    String what = t.substring("Backed up ".length(), to).trim();
                    String path = t.substring(to + 4).trim();
                    if (!path.isEmpty()) {
                        return "Backup done: " + what + " saved to " + path + ".";
                    }
                }
                return "Backup done.";
            }
        }
        for (String l : lines) {
            String t = l.trim();
            if (t.startsWith("qq backup: could not back up")) {
                int dash = t.indexOf('\u2014');
                String reason = dash >= 0 ? t.substring(dash + 1).trim() : t;
                return "Backup could not be made: " + reason + ".";
            }
        }
        String first = firstNonEmpty(lines);
        return first == null
                ? "Backup could not be made: qq backup gave no answer."
                : "Backup could not be made: " + first + ".";
    }

    /** Plain line when the verify command could not be started at all. */
    public static String verifyError(String message) {
        return "Her data could not be checked: " + clean(message, "unknown error") + ".";
    }

    /** Plain line when the backup command could not be started at all. */
    public static String backupError(String message) {
        return "Backup could not be made: " + clean(message, "unknown error") + ".";
    }
}

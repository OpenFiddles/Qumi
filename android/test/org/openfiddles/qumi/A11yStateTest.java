package org.openfiddles.qumi;

/** Real desktop-JDK tests for the screen-reader and large-text state
 *  (issue #12): plain spoken labels, announcements only when a state
 *  changes, touch targets of at least 48dp, and text sizes that follow
 *  the phone font scale. No Android classes, no fakes, and no test
 *  pretends a real screen reader or phone ran it. */
public class A11yStateTest {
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
        test("every spoken label is plain words, not a file name or code word", () -> {
            String[] labels = A11yState.allLabels();
            ok(labels.length >= 35, "labels cover every screen: " + labels.length);
            for (String l : labels) {
                ok(A11yState.isPlainLabel(l), "plain label: " + l);
                ok(A11yState.isPlainLabel(A11yState.firstRunLabel(l)), "plain first-run: " + l);
            }
            ok(!A11yState.isPlainLabel("tiny.gguf"), "file name rejected");
            ok(!A11yState.isPlainLabel("open_settings"), "code word rejected");
            ok(!A11yState.isPlainLabel(""), "empty rejected");
        });

        test("icon-only buttons and cards each have a label saying what they do", () -> {
            ok(A11yState.LABEL_MENU.toLowerCase().contains("menu"), "menu");
            ok(A11yState.LABEL_NEW_CHAT.toLowerCase().contains("new chat"), "new chat");
            ok(A11yState.LABEL_MINI.toLowerCase().contains("floating"), "mini window");
            ok(A11yState.LABEL_SETTINGS.toLowerCase().contains("settings"), "settings");
            ok(A11yState.LABEL_MIC.toLowerCase().contains("voice"), "voice input");
            ok(A11yState.LABEL_UPLOAD.toLowerCase().contains("file"), "file upload");
            ok(A11yState.LABEL_SEND.toLowerCase().contains("send"), "send");
            ok(A11yState.LABEL_SAVE_BACKUP.toLowerCase().contains("backup"), "backup");
            ok(A11yState.LABEL_START_QUMI.toLowerCase().contains("start"), "start");
            ok(A11yState.LABEL_CHECK_UPDATE.toLowerCase().contains("check"), "check update");
            ok(A11yState.LABEL_SHOW_MODELS.toLowerCase().contains("model"), "models");
            ok(A11yState.LABEL_CANCEL_MODEL_DOWNLOAD.toLowerCase().contains("cancel"),
                    "cancel model download");
            eq("Chat tab", A11yState.navLabel("chat"));
            eq("Settings tab", A11yState.navLabel("settings"));
            eq("Tab", A11yState.navLabel("anything else"));
        });

        test("first-run buttons map to plain spoken labels", () -> {
            eq(A11yState.LABEL_FIRST_START, A11yState.firstRunLabel("Start"));
            eq(A11yState.LABEL_FIRST_SKIP, A11yState.firstRunLabel("Skip for now"));
            eq(A11yState.LABEL_FIRST_USE_DEFAULT, A11yState.firstRunLabel("Use the default"));
            eq(A11yState.LABEL_FIRST_CHOOSE_FOLDER, A11yState.firstRunLabel("Choose a folder"));
            eq(A11yState.LABEL_FIRST_CHOOSE_FOLDER,
                    A11yState.firstRunLabel("Choose another folder"));
            eq(A11yState.LABEL_FIRST_USE_FOLDER, A11yState.firstRunLabel("Use this folder"));
            eq(A11yState.LABEL_FIRST_TURN_ON, A11yState.firstRunLabel("Turn on — ask Android"));
            eq(A11yState.LABEL_FIRST_NEXT, A11yState.firstRunLabel("Next"));
            eq(A11yState.LABEL_FIRST_SKIP_PERMISSION,
                    A11yState.firstRunLabel("Skip — leave it off"));
            eq(A11yState.LABEL_FIRST_KEEP_QBITS_OFF,
                    A11yState.firstRunLabel("Next — keep QBits off"));
            eq(A11yState.LABEL_FIRST_OPEN_QUMI, A11yState.firstRunLabel("Open Qumi"));
        });

        test("offline line is announced when it appears and not repeated", () -> {
            A11yState.Announcer a = new A11yState.Announcer();
            String line = OfflineState.OFFLINE_LINE;
            eq(A11yState.offlineAnnouncement(line), a.changed(A11yState.offlineAnnouncement(line)));
            eq(null, a.changed(line)); // same line again: silent
            a.clear(); // hidden
            eq(line, a.changed(line)); // shown again: spoken
            eq(OfflineState.BACK_ONLINE_LINE,
                    a.changed(A11yState.offlineAnnouncement(OfflineState.BACK_ONLINE_LINE)));
            eq(null, A11yState.offlineAnnouncement(null));
            eq(null, A11yState.offlineAnnouncement("   "));
        });

        test("download progress speaks at the start, every 10 percent and the end", () -> {
            ok(A11yState.shouldSpeakProgress(-1, 0, false), "first report");
            ok(!A11yState.shouldSpeakProgress(0, 1, false), "small jump silent");
            ok(!A11yState.shouldSpeakProgress(0, 9, false), "under 10 stays silent");
            ok(A11yState.shouldSpeakProgress(0, 10, false), "10 percent step");
            ok(A11yState.shouldSpeakProgress(50, 60, false), "next 10 percent step");
            ok(A11yState.shouldSpeakProgress(90, 90, true), "finish always speaks");
            ok(A11yState.shouldSpeakProgress(90, 100, false), "100 always speaks");
            ok(!A11yState.shouldSpeakProgress(0, -1, false), "no fake percent");
            eq("Model download: 50 percent",
                    A11yState.progressAnnouncement(512, 1024, true));
            ok(A11yState.progressAnnouncement(1024, 0, false).contains("Model download:"),
                    "bytes backup line");
            ok(!A11yState.progressAnnouncement(1024, 0, false).contains("%"),
                    "no fake percent without total");
            eq("Qumi update download: 25 percent",
                    A11yState.updateProgressAnnouncement(25, 100));
        });

        test("crash card and update found are spoken plainly when they appear", () -> {
            CrashState.CrashInfo info = new CrashState.CrashInfo(
                    1798750000000L, "NullPointerException", "Settings");
            String crash = A11yState.crashAnnouncement(info);
            ok(crash.startsWith(CrashState.HEADLINE), "starts with the headline");
            ok(crash.contains("NullPointerException"), "names the error type");
            ok(crash.contains("Settings"), "names the screen");
            ok(A11yState.crashAnnouncement(null).contains(CrashState.unreadable()),
                    "unreadable note is honest");

            eq(null, A11yState.updateFoundAnnouncement(false, "v0.9.0"));
            String found = A11yState.updateFoundAnnouncement(true, "v0.9.0");
            ok(found.contains("update found"), "says update found");
            ok(found.contains("v0.9.0"), "names the version");
            ok(A11yState.updateFoundAnnouncement(true, "").contains("newer version"),
                    "blank version still plain");
        });

        test("touch targets are at least 48dp by 48dp", () -> {
            eq(144, A11yState.minTouchPx(3f));
            eq(144, A11yState.touchPx(48, 3f));
            ok(A11yState.meetsTouchTarget(144, 144, 3f), "48dp passes");
            ok(A11yState.meetsTouchTarget(150, 200, 3f), "bigger passes");
            ok(!A11yState.meetsTouchTarget(143, 144, 3f), "narrow fails");
            ok(!A11yState.meetsTouchTarget(144, 143, 3f), "short fails");
            // 48dp on a 2.75 density phone rounds up, never below.
            int px = A11yState.touchPx(48, 2.75f);
            ok(px >= A11yState.minTouchPx(2.75f), "rounded up");
            ok(A11yState.meetsTouchTarget(px, px, 2.75f), "48dp on 2.75 density");
        });

        test("text sizes are in sp and grow with the phone font scale", () -> {
            eq(16f, A11yState.spPx(16f, 1f));
            eq(32f, A11yState.spPx(16f, 2f));
            ok(A11yState.spPx(16f, 1.3f) > A11yState.spPx(16f, 1f),
                    "large text grows the drawn size");
        });

        System.out.println("A11yStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

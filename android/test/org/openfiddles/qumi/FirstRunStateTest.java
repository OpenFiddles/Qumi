package org.openfiddles.qumi;

import java.util.HashMap;
import java.util.Map;

/** Real desktop-JDK tests for the first-run marker and the default-off
 *  permission choices. No Android classes, no mocks of shipped code. */
public class FirstRunStateTest {
    private static int passed = 0, failed = 0;

    /** In-memory preferences used only by the test (real app uses
     *  SharedPreferences through FirstRunPrefs). */
    static final class MapStore implements FirstRunState.Store {
        final Map<String, Object> map = new HashMap<>();
        @Override public boolean getBoolean(String k, boolean d) {
            Object v = map.get(k);
            return v instanceof Boolean ? (Boolean) v : d;
        }
        @Override public void putBoolean(String k, boolean v) { map.put(k, v); }
        @Override public String getString(String k, String d) {
            Object v = map.get(k);
            return v instanceof String ? (String) v : d;
        }
        @Override public void putString(String k, String v) { map.put(k, v); }
    }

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
        test("marker key is first-run", () ->
                eq("first-run", FirstRunState.MARKER_KEY));

        test("fresh install opens the guide", () -> {
            FirstRunState.Store s = new MapStore();
            ok(FirstRunState.needsGuide(s), "fresh store must need the guide");
            ok(!FirstRunState.isDone(s), "fresh store must not be done");
        });

        test("second launch does not open the guide", () -> {
            MapStore s = new MapStore();
            FirstRunState.markDone(s);
            ok(!FirstRunState.needsGuide(s), "done store must not need the guide");
            ok(FirstRunState.isDone(s), "done store must be done");
        });

        test("marker survives a new preferences instance (store)", () -> {
            MapStore a = new MapStore();
            FirstRunState.markDone(a);
            MapStore b = new MapStore();
            b.map.putAll(a.map);
            ok(!FirstRunState.needsGuide(b), "marker must persist across instances");
        });

        test("restart from Settings brings the guide back", () -> {
            FirstRunState.Store s = new MapStore();
            FirstRunState.markDone(s);
            ok(FirstRunState.needsGuide(s, false) == false, "normal launch stays done");
            ok(FirstRunState.needsGuide(s, true), "restart true must show the guide");
        });

        test("brain folder default is saved only when chosen", () -> {
            FirstRunState.Store s = new MapStore();
            eq("/fallback", FirstRunState.brainFolder(s, "/fallback"));
            FirstRunState.setBrainFolder(s, "/data/qumi");
            eq("/data/qumi", FirstRunState.brainFolder(s, "/fallback"));
        });

        test("all permissions start off", () -> {
            FirstRunState.Choices c = new FirstRunState.Choices();
            ok(c.chosenIds().isEmpty(), "no permission may start on");
            ok(!c.qbitsOff() == false, "QBits default to off");
            ok(FirstRunState.defaultQbitsOn() == false, "QBits default is off");
        });

        test("full run with nothing chosen leaves every permission off", () -> {
            FirstRunState.Choices c = new FirstRunState.Choices();
            for (String id : new String[]{"screen_stream", "notifications", "files",
                    "mic", "camera", "email", "car", "body_sensors", "activity",
                    "overlay", "modes", "media_output", "pip", "install_apps",
                    "alarms", "fullscreen_notif", "wifi"}) {
                c.skip(id);
            }
            ok(c.chosenIds().isEmpty(), "skipping every step must leave all off");
            ok(c.qbitsOff(), "QBits stay off after the full run");
        });

        test("accessibility, notification access and device admin stay off", () -> {
            FirstRunState.Choices c = new FirstRunState.Choices();
            ok(!c.chooseOn("accessibility"), "accessibility must refuse");
            ok(!c.chooseOn("notification_access"), "notification access must refuse");
            ok(!c.chooseOn("notification_listener"), "notification listener must refuse");
            ok(!c.chooseOn("device_admin"), "device admin must refuse");
            ok(c.chosenIds().isEmpty(), "restricted ids must never be recorded on");
            ok(FirstRunState.restrictedPermission("accessibility"), "restricted id");
            ok(FirstRunState.restrictedPermission("device_admin"), "restricted id");
        });

        test("choosing one permission leaves the rest off", () -> {
            FirstRunState.Choices c = new FirstRunState.Choices();
            ok(c.chooseOn("mic"), "mic is allowed to be chosen");
            ok(c.isChosenOn("mic"), "mic recorded");
            ok(!c.isChosenOn("camera"), "camera stays off");
            eq(1, c.chosenIds().size());
        });

        test("brain file detection finds exports and brain files", () -> {
            ok(FirstRunState.isBrainFileName(".neurons"), ".neurons");
            ok(FirstRunState.isBrainFileName("qumi.neurons"), "qumi.neurons");
            ok(FirstRunState.isBrainFileName(".qumi"), ".qumi");
            ok(FirstRunState.isBrainFileName(".quPhonics"), ".quPhonics");
            ok(FirstRunState.isBrainFileName("brain-backup.txt"), "brain name");
            ok(!FirstRunState.isBrainFileName("notes.txt"), "unrelated file");
            ok(!FirstRunState.isBrainFileName(null), "null name");
        });

        test("brain state copy allowlist", () -> {
            ok(FirstRunState.isBrainStateFileName(".qumi"), ".qumi");
            ok(FirstRunState.isBrainStateFileName(".qumi-config"), ".qumi-config");
            ok(FirstRunState.isBrainStateFileName(".quKnowledge"), ".quKnowledge");
            ok(!FirstRunState.isBrainStateFileName("brain.txt"), "arbitrary brain name");
            ok(!FirstRunState.isBrainStateFileName("../secret"), "path traversal");
            ok(!FirstRunState.isBrainStateFileName("qumi.neurons"), "neurons uses import");
        });

        test("size text is plain and readable", () -> {
            eq("0 B", FirstRunState.formatSize(0));
            eq("512 B", FirstRunState.formatSize(512));
            eq("2.0 KB", FirstRunState.formatSize(2048));
            eq("1.5 MB", FirstRunState.formatSize(1572864));
        });

        System.out.println("FirstRunStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

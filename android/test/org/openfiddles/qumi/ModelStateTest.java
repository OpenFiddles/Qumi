package org.openfiddles.qumi;

/** Real desktop-JDK tests for the model card state (issue #11): the
 *  plain lines, the space check, the progress wording, and the
 *  checksum honesty. No Android classes, no fakes, and no test invents
 *  a download. */
public class ModelStateTest {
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
        test("every honest state is one plain line", () -> {
            for (String line : new String[]{
                    ModelState.NO_NETWORK_LINE, ModelState.NO_MODEL_LINE,
                    ModelState.SIZE_UNKNOWN_LINE, ModelState.NO_SPACE_LINE,
                    ModelState.DOWNLOAD_FAILED_LINE, ModelState.DOWNLOAD_CANCELLED_LINE,
                    ModelState.CHECKSUM_MISMATCH_LINE}) {
                eq(1, line.split("\n").length);
                ok(line.length() >= 12 && line.length() <= 120, "plain line: " + line);
            }
            ok(ModelState.NO_NETWORK_LINE.toLowerCase().contains("no network"), "no network");
            ok(ModelState.NO_MODEL_LINE.toLowerCase().contains("no model is published yet"), "no model");
            ok(ModelState.NO_SPACE_LINE.toLowerCase().contains("free space"), "no space");
            ok(ModelState.DOWNLOAD_FAILED_LINE.toLowerCase().contains("failed"), "failed");
            ok(ModelState.DOWNLOAD_CANCELLED_LINE.toLowerCase().contains("cancelled"), "cancelled");
            ok(ModelState.DOWNLOAD_CANCELLED_LINE.toLowerCase().contains("half file")
                    || ModelState.DOWNLOAD_CANCELLED_LINE.toLowerCase().contains("deleted"),
                    "says the half file is deleted");
            ok(ModelState.CHECKSUM_MISMATCH_LINE.toLowerCase().contains("checksum mismatch"),
                    "checksum mismatch");
        });

        test("sizes format plainly and unknown size says so", () -> {
            eq("512 B", ModelState.formatBytes(512));
            eq("1.5 KB", ModelState.formatBytes(1536));
            eq("2.0 MB", ModelState.formatBytes(2L * 1024 * 1024));
            eq("1.5 GB", ModelState.formatBytes(1536L * 1024 * 1024));
            eq("size not known", ModelState.formatBytes(-1));
            ok(ModelState.freeSpaceLine(2L * 1024 * 1024 * 1024).contains("2.0 GB"),
                    "free space line shows GB");
        });

        test("a model fits only when its known size is within free space", () -> {
            ok(ModelState.fits(true, 1000, 1000), "exact fit");
            ok(ModelState.fits(true, 1000, 1001), "room left");
            ok(!ModelState.fits(true, 1001, 1000), "too big");
            ok(!ModelState.fits(false, 0, 1000000), "unknown size never fits");
            ok(ModelState.fitLine(true, 1000, 2000).contains("fits"), "fit line says fits");
            ok(ModelState.fitLine(true, 3000, 2000).contains("does not fit"),
                    "fit line says does not fit");
            eq(ModelState.SIZE_UNKNOWN_LINE, ModelState.fitLine(false, 0, 2000));
        });

        test("item line shows name, size and whether it is on the phone", () -> {
            String a = ModelState.itemLine("tiny.gguf", true, 1024L * 1024 * 1024, true);
            ok(a.contains("tiny.gguf"), "name");
            ok(a.contains("1.0 GB"), "size");
            ok(a.contains("already on the phone"), "on phone");
            String b = ModelState.itemLine("other.gguf", false, 0, false);
            ok(b.contains("other.gguf"), "name");
            ok(b.contains("size not known"), "unknown size is plain");
            ok(b.contains("not on the phone"), "not on phone");
        });

        test("pre-download check refuses offline, unknown size and no space", () -> {
            ModelState.Check c = ModelState.check(false, true, 100, 1000);
            eq("offline", c.status);
            eq(ModelState.NO_NETWORK_LINE, c.line);

            c = ModelState.check(true, false, 0, 1000);
            eq("size_unknown", c.status);
            eq(ModelState.SIZE_UNKNOWN_LINE, c.line);

            c = ModelState.check(true, true, 2000, 1000);
            eq("no_space", c.status);
            ok(c.line.contains("Not enough free space"), "plain no-space line");

            c = ModelState.check(true, true, 1000, 2000);
            eq("ok", c.status);
            eq("", c.line);
        });

        test("progress line shows percent when total is known", () -> {
            String p = ModelState.progressLine("tiny.gguf", 512L * 1024 * 1024,
                    1024L * 1024 * 1024, true);
            ok(p.contains("tiny.gguf"), "name");
            ok(p.contains("50%"), "percent");
            ok(p.contains("512.0 MB") && p.contains("1.0 GB"), "bytes done/total");
            String q = ModelState.progressLine("tiny.gguf", 1024L * 1024, 0, false);
            ok(q.contains("1.0 MB"), "bytes done without total");
            ok(!q.contains("%"), "no fake percent");
        });

        test("done line never calls a file good without a checksum check", () -> {
            String okLine = ModelState.doneLine("tiny.gguf", true, true);
            ok(okLine.contains("Download done"), "done");
            ok(okLine.contains("matches the published checksum"), "match stated");
            String unknown = ModelState.doneLine("tiny.gguf", false, false);
            ok(unknown.contains("Download done"), "done");
            ok(unknown.contains("not checked"), "says not checked");
            ok(!unknown.contains("matches"), "never claims a match without check");
            eq(ModelState.CHECKSUM_MISMATCH_LINE,
                    ModelState.doneLine("tiny.gguf", true, false));
        });

        System.out.println("ModelStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}

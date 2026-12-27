package org.openfiddles.qumi;

import android.content.Context;
import java.io.File;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/**
 * Bundled dashboard (libqq-dashboard) packaging. The dashboard is
 * a separate Rust service (dashboard/ crate, binary qq-dashboard /
 * cdylib libqq_dashboard.so). Android only extracts files named
 * lib*.so from the APK as executables, so build-apk.sh packages
 * the dashboard binary as lib/<abi>/libqq-dashboard.so when a
 * prebuilt artifact exists (dashboard/target/<triple>/release/
 * qq-dashboard). This runner execs it from nativeLibraryDir with
 * a token, exactly like libqq.so. If the artifact was not bundled
 * in this APK, it says so plainly — the qq LAN dashboard on
 * port 7777 still works either way.
 */
public final class DashboardRunner {
    private DashboardRunner() {}

    public static final int PORT = 7878; // dashboard default
    private static Process process;

    public static File bundledBinary(Context c) {
        return new File(c.getApplicationInfo().nativeLibraryDir, "libqq-dashboard.so");
    }

    public static boolean bundled(Context c) {
        File f = bundledBinary(c);
        return f.exists() && f.length() > 0;
    }

    public static String statusText(Context c) {
        if (!bundled(c)) {
            return "Standalone dashboard (libqq-dashboard.so) is NOT bundled in "
                    + "this APK (no dashboard artifact was present at build time). "
                    + "Her qq LAN dashboard still works: " + QumiServer.lanDashboardUrl(c);
        }
        return "Standalone dashboard bundled (" + (bundledBinary(c).length() / 1024)
                + " KB). " + (isRunning() ? "Running on port " + PORT + "."
                : "Not running. Start it below; it needs its own token.");
    }

    public static synchronized boolean isRunning() {
        return process != null && process.isAlive();
    }

    public static String url(Context c) {
        String t = QumiService.prefs(c).getString("dashboard_token", "");
        return "http://127.0.0.1:" + PORT + "/"
                + (t == null || t.isEmpty() ? "" : "?token=" + t);
    }

    /** Start the bundled dashboard binary. Token: reuse the LAN
     *  token so one password guards both, stored separately so
     *  rotating one does not surprise the other. */
    public static synchronized String start(Context c) {
        if (!bundled(c)) return statusText(c);
        if (isRunning()) return "Dashboard already running: " + url(c);
        try {
            String token = QumiServer.token(c);
            if (token.isEmpty()) token = ScreenStreamService.streamToken(c);
            QumiService.prefs(c).edit().putString("dashboard_token", token).apply();
            File dataDir = new File(c.getFilesDir(), "dashboard");
            dataDir.mkdirs();
            List<String> args = new ArrayList<>();
            args.add(bundledBinary(c).getAbsolutePath());
            args.add("--port"); args.add(String.valueOf(PORT));
            args.add("--data-dir"); args.add(dataDir.getAbsolutePath());
            ProcessBuilder pb = new ProcessBuilder(args);
            pb.redirectErrorStream(true);
            pb.directory(dataDir);
            // Token via environment, never argv (argv is world-readable
            // in /proc) and never in a URL we log.
            pb.environment().put("QUMI_DASH_TOKEN", token);
            pb.environment().put("QUMI_DASH_PORT", String.valueOf(PORT));
            process = pb.start();
            drainAsync(process);
            for (int i = 0; i < 25; i++) {
                if (ping()) return "Dashboard running: " + url(c)
                        + " (token-guarded, this phone only unless you "
                        + "start it with --bind yourself in Termux).";
                if (!process.isAlive())
                    return "Dashboard exited immediately (exit " + process.exitValue()
                            + "). It may need different flags — check dashboard/README.";
                Thread.sleep(200);
            }
            return "Dashboard started but did not answer on port " + PORT
                    + " yet. Try " + url(c) + " in a moment.";
        } catch (Exception e) {
            return "Dashboard start failed: " + e.getMessage();
        }
    }

    public static synchronized String stop() {
        if (process != null) { process.destroy(); process = null; }
        return "Dashboard stopped.";
    }

    private static boolean ping() {
        try {
            HttpURLConnection conn = (HttpURLConnection)
                    new URL("http://127.0.0.1:" + PORT + "/").openConnection();
            conn.setConnectTimeout(500);
            conn.setReadTimeout(500);
            int code = conn.getResponseCode();
            return code == 200 || code == 401;
        } catch (Exception e) { return false; }
    }

    private static void drainAsync(Process p) {
        new Thread(() -> {
            try (InputStream in = p.getInputStream()) {
                byte[] buf = new byte[4096];
                while (in.read(buf) != -1) { /* discard; never log tokens */ }
            } catch (Exception ignored) {}
        }).start();
    }
}

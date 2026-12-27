package org.openfiddles.qumi;

import android.content.Context;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.Inet4Address;
import java.net.NetworkInterface;
import java.net.URL;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;

/** Owns the bundled Rust `qq serve` process. Shared by the native
 *  Java fallback UI and the Jetpack Compose UI so both talk to the
 *  exact same brain in app-private storage. Install-over updates
 *  never touch files/qumi (her brain); this class only (re)starts
 *  the server process. */
public final class QumiServer {
    public static final int PORT = 7777;
    private static Process process;
    private static volatile boolean starting = false;

    private QumiServer() {}

    public interface Listener { void onStatus(String status, boolean up); }

    public static String baseUrl() { return "http://127.0.0.1:" + PORT; }

    public static String token(Context c) {
        String t = QumiService.prefs(c).getString("lan_token", "");
        return t == null ? "" : t;
    }

    public static boolean ping(Context c) {
        try {
            HttpURLConnection conn = (HttpURLConnection)
                    new URL(baseUrl() + "/api/stats").openConnection();
            conn.setConnectTimeout(600);
            conn.setReadTimeout(600);
            String t = token(c);
            if (!t.isEmpty()) conn.setRequestProperty("X-QQ-Token", t);
            int code = conn.getResponseCode();
            // 401 still proves the server is up (token not captured yet).
            return code == 200 || code == 401;
        } catch (Exception e) { return false; }
    }

    /** Start qq serve if needed. Safe to call repeatedly. */
    public static synchronized void ensureStarted(Context ctx, Listener listener) {
        final Context c = ctx.getApplicationContext();
        if (starting) return;
        starting = true;
        new Thread(() -> {
            try {
                if (ping(c)) { starting = false; notify(listener, "Qumi is awake.", true); return; }
                File dataDir = QumiService.dataDir(c);
                if (!dataDir.exists()) dataDir.mkdirs();
                File qqBin = new File(c.getApplicationInfo().nativeLibraryDir, "libqq.so");
                if (!new File(dataDir, ".qumi").exists()) {
                    QumiService.runQq(c, "setup");
                }
                boolean lan = QumiService.prefs(c).getBoolean("lan_enabled", true);
                List<String> args = new ArrayList<>();
                args.add(qqBin.getAbsolutePath()); args.add("serve");
                args.add("--port"); args.add(String.valueOf(PORT));
                if (lan) args.add("--lan");
                args.add("--data-dir"); args.add(dataDir.getAbsolutePath());
                if (!lan) QumiService.prefs(c).edit().putString("lan_token", "").apply();
                ProcessBuilder pb = new ProcessBuilder(args);
                pb.environment().put("QQ_DEVICE_STATS",
                        new File(dataDir, "device.json").getAbsolutePath());
                pb.environment().put("QQ_CRASH_LOG",
                        new File(dataDir, "crash.log").getAbsolutePath());
                // CPU-core choice from Settings. qq-side honoring is
                // best-effort; the env is the contract.
                int cores = QumiService.prefs(c).getInt("cpu_cores", 0);
                if (cores > 0) {
                    pb.environment().put("QQ_CPU_CORES", String.valueOf(cores));
                    pb.environment().put("RAYON_NUM_THREADS", String.valueOf(cores));
                }
                pb.redirectErrorStream(true);
                pb.directory(dataDir);
                process = pb.start();
                drain(c, process, dataDir);
                for (int i = 0; i < 60; i++) {
                    if (ping(c)) {
                        starting = false;
                        notify(listener, lan
                            ? "Qumi is awake. Dashboard: " + lanDashboardUrl(c)
                            : "Qumi is awake, on this phone only (LAN off).", true);
                        return;
                    }
                    Thread.sleep(200);
                }
                starting = false;
                notify(listener, "Qumi did not wake up. Her binary: "
                        + qqBin.getAbsolutePath() + " (crash log in Settings)", false);
            } catch (Exception e) {
                starting = false;
                notify(listener, "Could not start Qumi: " + e.getMessage(), false);
            }
        }, "qumi-server-start").start();
    }

    private static void notify(Listener l, String s, boolean up) {
        if (l != null) l.onStatus(s, up);
    }

    /** Restart = new random LAN token (old dashboard links die).
     *  Her brain files are not touched. */
    public static synchronized void restart(Context c, Listener listener) {
        if (process != null) { process.destroy(); process = null; }
        QumiService.prefs(c).edit().putString("lan_token", "").apply();
        new Thread(() -> {
            try { Thread.sleep(600); } catch (InterruptedException ignored) {}
            ensureStarted(c, listener);
        }).start();
    }

    private static void drain(Context c, Process proc, File dataDir) {
        new Thread(() -> {
            try {
                File log = new File(dataDir, "qq-stderr.log");
                if (log.exists() && log.length() > 256 * 1024) {
                    File old = new File(dataDir, "qq-stderr.log.old");
                    if (old.exists()) old.delete();
                    log.renameTo(old);
                }
                try (FileOutputStream fos = new FileOutputStream(log, true)) {
                    fos.write(("--- qq serve start unix="
                            + (System.currentTimeMillis() / 1000) + "\n").getBytes("UTF-8"));
                    byte[] buf = new byte[4096]; int n;
                    InputStream in = proc.getInputStream();
                    StringBuilder seen = new StringBuilder();
                    while ((n = in.read(buf)) != -1) {
                        fos.write(buf, 0, n); fos.flush();
                        seen.append(new String(buf, 0, n, "UTF-8"));
                        int ti = seen.indexOf("token: ");
                        if (ti >= 0) {
                            int end = seen.indexOf("\n", ti);
                            if (end > ti) {
                                String tok = seen.substring(ti + 7, end).trim();
                                QumiService.prefs(c).edit()
                                        .putString("lan_token", tok).apply();
                            }
                        }
                        if (seen.length() > 8192) seen.delete(0, seen.length() - 4096);
                    }
                    int code = proc.waitFor();
                    fos.write(("--- qq serve exit code=" + code + " unix="
                            + (System.currentTimeMillis() / 1000)
                            + (code == 137 || code == 9
                                ? " (likely Android OOM/low-memory kill)" : "")
                            + "\n").getBytes("UTF-8"));
                }
            } catch (Exception ignored) {}
        }, "qumi-server-log").start();
    }

    public static String lanIp() {
        try {
            Enumeration<NetworkInterface> ifs = NetworkInterface.getNetworkInterfaces();
            String fallback = null;
            while (ifs.hasMoreElements()) {
                NetworkInterface ni = ifs.nextElement();
                if (!ni.isUp() || ni.isLoopback()) continue;
                Enumeration<java.net.InetAddress> addrs = ni.getInetAddresses();
                while (addrs.hasMoreElements()) {
                    java.net.InetAddress a = addrs.nextElement();
                    if (a instanceof Inet4Address && !a.isLoopbackAddress()) {
                        if (ni.getName().startsWith("wlan")) return a.getHostAddress();
                        if (fallback == null) fallback = a.getHostAddress();
                    }
                }
            }
            return fallback;
        } catch (Exception e) { return null; }
    }

    public static String lanDashboardUrl(Context c) {
        String ip = lanIp();
        String t = token(c);
        if (ip == null) return "LAN: no Wi-Fi IP yet (join Wi-Fi, reopen Qumi)";
        return "http://" + ip + ":" + PORT + "/dashboard"
                + (t.isEmpty() ? "" : "?token=" + t);
    }
}

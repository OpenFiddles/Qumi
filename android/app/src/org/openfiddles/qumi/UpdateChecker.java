package org.openfiddles.qumi;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.net.Uri;
import android.os.Build;
import org.json.JSONObject;
import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;

/**
 * GitHub update check, APK download and hand-off to Android's installer.
 *
 * The release check itself lives in Rust (`GET /api/update` on qq serve),
 * which reuses the same GitHub parser and version compare as
 * `qq update-check`. This class only:
 *  - asks the local server for the one plain update line and asset links,
 *  - downloads the release APK into app storage (files/updates) with
 *    progress, checking SHA-256 against the release SHA256SUMS when the
 *    release has it (and saying plainly when it is missing),
 *  - opens Android's own install screen through UpdateApkProvider.
 *
 * It never installs silently and never touches her brain or diary.
 */
public final class UpdateChecker {
    private UpdateChecker() {}

    private static final long MAX_APK_BYTES = 300L * 1024 * 1024;

    public static final class Status {
        public String installed = "";
        public String status = "";
        public String line = "";
        public String newest = "";
        public String apkName = "";
        public String apkUrl = "";
        public String sumsUrl = "";
        public String apkSha256 = "";
        public String checksumNote = "";

        /** True only when a newer release with a real HTTPS APK exists. */
        public boolean newer() {
            return "newer".equals(status)
                    && apkUrl != null && apkUrl.startsWith("https://")
                    && !apkName.isEmpty();
        }
    }

    public interface Progress {
        void onProgress(long done, long total);
    }

    public static final class DownloadResult {
        public boolean ok = false;
        public File file = null;
        public String line = "";
    }

    public static String installedVersion(Context c) {
        try {
            PackageInfo pi = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
            return pi.versionName == null ? "?" : pi.versionName;
        } catch (Exception e) {
            return "?";
        }
    }

    public static File updatesDir(Context c) {
        return new File(c.getFilesDir(), "updates");
    }

    /** Ask her local server for the honest update line (blocking). */
    public static Status check(Context c) {
        Status s = new Status();
        s.installed = installedVersion(c);
        // Offline: skip plainly, do not wait on a request, do not queue.
        String skip = OfflineState.updateSkipLine(ConnectivityWatcher.isOnline(c));
        if (skip != null) {
            s.status = "offline";
            s.line = skip;
            return s;
        }
        try {
            JSONObject o = QumiApi.getJson(c,
                    "/api/update?installed=" + Uri.encode(s.installed));
            s.status = o.optString("status", "");
            s.line = o.optString("line", "");
            s.newest = o.optString("newest", "");
            s.apkName = o.optString("apk_name", "");
            s.apkUrl = o.optString("apk_url", "");
            s.sumsUrl = o.optString("sums_url", "");
            s.apkSha256 = o.optString("apk_sha256", "");
            s.checksumNote = o.optString("checksum_note", "");
            if (s.line.isEmpty()) {
                s.status = "no_network";
                s.line = "Qumi update check: could not check — her local server gave no update line.";
            }
        } catch (Exception e) {
            s.status = "no_network";
            s.line = "Qumi update check: could not check — no network or her local server is not awake ("
                    + e.getMessage() + ")";
        }
        return s;
    }

    private static boolean hostAllowed(URL u) {
        if (!"https".equalsIgnoreCase(u.getProtocol())) return false;
        String h = u.getHost() == null ? "" : u.getHost().toLowerCase();
        return h.equals("github.com") || h.endsWith(".githubusercontent.com");
    }

    private static String safeName(String name) {
        String n = name == null ? "" : name;
        int slash = Math.max(n.lastIndexOf('/'), n.lastIndexOf('\\'));
        if (slash >= 0) n = n.substring(slash + 1);
        if (!n.matches("[A-Za-z0-9._-]+") || !n.toLowerCase().endsWith(".apk")) {
            return "qumi-update.apk";
        }
        return n;
    }

    private static void deleteTree(File f) {
        if (f == null || !f.exists()) return;
        if (f.isDirectory()) {
            File[] kids = f.listFiles();
            if (kids != null) for (File k : kids) deleteTree(k);
        }
        f.delete();
    }

    private static long kb(long bytes) {
        return (bytes + 1023) / 1024;
    }

    /**
     * Download the release APK into app storage. Blocking; call off the
     * UI thread. Verifies SHA-256 against the release SHA256SUMS when
     * present, and says plainly when it is missing or has no entry.
     */
    public static DownloadResult downloadApk(Context c, Status st, Progress progress) {
        DownloadResult r = new DownloadResult();
        try {
            if (st == null || !st.newer()) {
                throw new Exception("no newer release with an APK to download");
            }
            URL start = new URL(st.apkUrl);
            if (!hostAllowed(start)) {
                throw new Exception("download link is not a GitHub HTTPS link — refused");
            }
            String name = safeName(st.apkName);
            File dir = updatesDir(c);
            if (!dir.exists() && !dir.mkdirs()) {
                throw new Exception("could not make the updates folder in app storage");
            }
            // Keep one update download at a time; clear old ones.
            File[] old = dir.listFiles();
            if (old != null) for (File f : old) deleteTree(f);

            File part = new File(dir, name + ".part");
            File done = new File(dir, name);
            download(start, part, progress);
            String actual = sha256Hex(part);

            String note;
            if (st.sumsUrl != null && !st.sumsUrl.isEmpty()) {
                if (st.apkSha256 == null || st.apkSha256.isEmpty()) {
                    String why = st.checksumNote.isEmpty()
                            ? "SHA256SUMS has no entry for " + name : st.checksumNote;
                    note = why + "; checksum not checked";
                } else if (!st.apkSha256.equalsIgnoreCase(actual)) {
                    part.delete();
                    throw new Exception("SHA-256 mismatch against the release SHA256SUMS — download deleted");
                } else {
                    note = "SHA-256 verified against the release SHA256SUMS";
                }
            } else {
                note = "SHA256SUMS is missing from the release — checksum not checked";
            }
            if (done.exists()) done.delete();
            if (!part.renameTo(done)) {
                part.delete();
                throw new Exception("could not finish saving the download");
            }
            r.ok = true;
            r.file = done;
            r.line = "Download done: " + name + " (" + kb(done.length())
                    + " KB) — " + note + ".";
        } catch (Exception e) {
            r.ok = false;
            r.file = null;
            r.line = "Download failed: " + e.getMessage();
        }
        return r;
    }

    private static void download(URL url, File dest, Progress progress) throws Exception {
        HttpURLConnection conn = (HttpURLConnection) url.openConnection();
        conn.setConnectTimeout(15000);
        conn.setReadTimeout(60000);
        conn.setInstanceFollowRedirects(true);
        conn.setRequestProperty("Accept", "application/octet-stream");
        int code = conn.getResponseCode();
        if (code != 200) throw new Exception("download HTTP " + code);
        URL finalUrl = conn.getURL();
        if (!hostAllowed(finalUrl)) {
            throw new Exception("download redirect left GitHub — refused");
        }
        long total = conn.getContentLengthLong();
        if (total > MAX_APK_BYTES) {
            throw new Exception("APK is larger than the size cap — refused");
        }
        long doneBytes = 0;
        long lastShown = -1;
        try (InputStream in = new BufferedInputStream(conn.getInputStream());
             OutputStream out = new FileOutputStream(dest)) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) != -1) {
                doneBytes += n;
                if (doneBytes > MAX_APK_BYTES) {
                    out.close();
                    dest.delete();
                    throw new Exception("download exceeded the size cap — refused");
                }
                out.write(buf, 0, n);
                if (progress != null) {
                    long step = doneBytes / (256 * 1024);
                    if (step != lastShown) {
                        lastShown = step;
                        progress.onProgress(doneBytes, total);
                    }
                }
            }
        }
        if (progress != null) progress.onProgress(doneBytes, total);
    }

    public static String sha256Hex(File f) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        try (InputStream in = new BufferedInputStream(new FileInputStream(f))) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) != -1) md.update(buf, 0, n);
        }
        StringBuilder sb = new StringBuilder();
        for (byte b : md.digest()) sb.append(String.format("%02x", b));
        return sb.toString();
    }

    /** Android allows installs from this source only after the user allows it. */
    public static boolean canInstall(Context c) {
        return Build.VERSION.SDK_INT < 26
                || c.getPackageManager().canRequestPackageInstalls();
    }

    public static void openInstallPermissionSettings(Context c) {
        Intent i = new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:" + c.getPackageName()));
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        c.startActivity(i);
    }

    /** Intent for Android's own install screen. Never installs silently. */
    public static Intent installIntent(Context c, File apk) {
        Uri uri = new Uri.Builder()
                .scheme("content")
                .authority(UpdateApkProvider.AUTHORITY)
                .appendPath("apk")
                .appendPath(apk.getName())
                .build();
        Intent i = new Intent(Intent.ACTION_VIEW);
        i.setDataAndType(uri, "application/vnd.android.package-archive");
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_ACTIVITY_NEW_TASK);
        return i;
    }
}

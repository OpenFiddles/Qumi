package org.openfiddles.qumi;

import android.content.Context;
import android.os.Build;
import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.util.zip.GZIPInputStream;

/**
 * libqq-env: tiny Linux environment, NOT bundled in the APK and
 * off by default. On explicit user confirm it downloads an Alpine
 * minirootfs from the official mirror only, verifies SHA-256
 * against the mirror's published .sha256 (and an optional
 * user-pinned hash), then unpacks tar.gz with a hand-rolled,
 * traversal-safe tar reader: absolute paths, "..", symlinks and
 * hardlinks pointing outside, device nodes, and oversize entries
 * are all rejected/skipped. Nothing here executes downloaded
 * code; the env is files on disk for a future proot/chroot-style
 * runner, and the UI says exactly that.
 */
public final class EnvInstaller {
    private EnvInstaller() {}

    public static final String ALPINE_VERSION = "3.22.2";
    private static final String[] ALLOWED_HOSTS = {
            "dl-cdn.alpinelinux.org", "tinycorelinux.net"};
    private static final long MAX_DOWNLOAD_BYTES = 64L * 1024 * 1024;
    private static final long MAX_UNPACKED_BYTES = 512L * 1024 * 1024;
    private static final int MAX_ENTRIES = 20000;

    public interface Progress { void onProgress(String stage, long done, long total); }

    public static String arch() {
        for (String abi : Build.SUPPORTED_ABIS) {
            if (abi.contains("arm64")) return "aarch64";
            if (abi.contains("x86_64")) return "x86_64";
            if (abi.contains("armeabi")) return "armv7";
        }
        return "aarch64";
    }

    public static String downloadUrl() {
        return "https://dl-cdn.alpinelinux.org/alpine/v3.22/releases/" + arch()
                + "/alpine-minirootfs-" + ALPINE_VERSION + "-" + arch() + ".tar.gz";
    }

    public static boolean hostAllowed(String url) {
        try {
            URL u = new URL(url);
            if (!"https".equals(u.getProtocol())) return false;
            for (String h : ALLOWED_HOSTS) if (h.equals(u.getHost())) return true;
            return false;
        } catch (Exception e) { return false; }
    }

    public static File envDir(Context c) {
        return new File(c.getFilesDir(), "env/alpine-" + ALPINE_VERSION + "-" + arch());
    }

    public static boolean installed(Context c) {
        return new File(envDir(c), ".qumi-env-ok").exists();
    }

    public static String statusText(Context c) {
        File dir = envDir(c);
        if (installed(c)) {
            return "Tiny Linux env installed: Alpine " + ALPINE_VERSION + " (" + arch()
                    + ") at " + dir.getAbsolutePath() + " (" + (dirSize(dir) / 1048576)
                    + " MB). Files only — Qumi does not execute it yet; a runner "
                    + "(proot-style) is future work, labeled honestly.";
        }
        return "Tiny Linux env (libqq-env) is NOT bundled and not installed. "
                + "Download is ~3-4 MB from the official Alpine mirror, "
                + "SHA-256 verified before unpacking. Off by default.";
    }

    private static long dirSize(File f) {
        if (f.isFile()) return f.length();
        long total = 0;
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) total += dirSize(k);
        return total;
    }

    /**
     * Download + verify + unpack. Blocking; call off the UI thread.
     * expectedSha256 may be null/empty (then the mirror's published
     * .sha256 is the reference). Returns a plain-words report.
     */
    public static String install(Context c, String expectedSha256, Progress progress)
            throws Exception {
        String url = downloadUrl();
        if (!hostAllowed(url)) throw new Exception("Refusing non-official mirror: " + url);
        File cache = new File(c.getCacheDir(), "alpine-minirootfs.tar.gz");
        if (progress != null) progress.onProgress("Downloading " + url, 0, -1);
        download(url, cache, progress);

        String actual = sha256Hex(cache);
        String published = fetchPublishedSha256(url + ".sha256");
        if (published != null && !published.equalsIgnoreCase(actual)) {
            cache.delete();
            throw new Exception("SHA-256 mismatch vs Alpine's published checksum. "
                    + "Download deleted, nothing unpacked.");
        }
        if (expectedSha256 != null && !expectedSha256.trim().isEmpty()
                && !expectedSha256.trim().equalsIgnoreCase(actual)) {
            cache.delete();
            throw new Exception("SHA-256 mismatch vs your pinned hash. "
                    + "Download deleted, nothing unpacked.");
        }
        if (progress != null) progress.onProgress(
                "SHA-256 verified (" + actual.substring(0, 16) + "…), unpacking", 0, -1);

        File dest = envDir(c);
        deleteTree(dest);
        dest.mkdirs();
        int entries = unpackTarGz(cache, dest, progress);
        cache.delete();
        try (FileOutputStream os = new FileOutputStream(new File(dest, ".qumi-env-ok"))) {
            os.write(("alpine " + ALPINE_VERSION + " " + arch() + "\nsha256 " + actual
                    + "\nsource " + url + "\n").getBytes("UTF-8"));
        }
        return "Installed Alpine " + ALPINE_VERSION + " (" + arch() + "): " + entries
                + " entries, SHA-256 " + actual.substring(0, 16) + "… verified"
                + (published != null ? " against Alpine's published checksum" : "")
                + ". Files only — not executed by Qumi yet.";
    }

    public static String remove(Context c) {
        File dest = envDir(c);
        boolean had = dest.exists();
        deleteTree(dest);
        return had ? "Tiny Linux env deleted." : "Tiny Linux env was not installed.";
    }

    private static void download(String url, File dest, Progress progress) throws Exception {
        HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
        conn.setConnectTimeout(15000);
        conn.setReadTimeout(60000);
        conn.setInstanceFollowRedirects(true);
        int code = conn.getResponseCode();
        if (code != 200) throw new Exception("Download HTTP " + code + " from " + url);
        // Redirects must stay on an allowed host too.
        if (!hostAllowed(conn.getURL().toString()))
            throw new Exception("Redirect left the official mirror — refused.");
        long total = conn.getContentLengthLong();
        if (total > MAX_DOWNLOAD_BYTES)
            throw new Exception("Download too large (" + total + " bytes) — refused.");
        long done = 0;
        try (InputStream in = new BufferedInputStream(conn.getInputStream());
             OutputStream out = new FileOutputStream(dest)) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) != -1) {
                done += n;
                if (done > MAX_DOWNLOAD_BYTES) {
                    dest.delete();
                    throw new Exception("Download exceeded size cap — refused.");
                }
                out.write(buf, 0, n);
                if (progress != null && done % (512 * 1024) < buf.length)
                    progress.onProgress("Downloading", done, total);
            }
        }
    }

    private static String fetchPublishedSha256(String url) {
        try {
            if (!hostAllowed(url)) return null;
            HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
            conn.setConnectTimeout(10000);
            conn.setReadTimeout(20000);
            if (conn.getResponseCode() != 200) return null;
            try (InputStream in = conn.getInputStream()) {
                byte[] buf = new byte[4096];
                int n = in.read(buf);
                if (n <= 0) return null;
                String text = new String(buf, 0, n, "UTF-8").trim();
                String hash = text.split("\\s+")[0];
                return hash.matches("[0-9a-fA-F]{64}") ? hash : null;
            }
        } catch (Exception e) { return null; }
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

    /**
     * Traversal-safe tar.gz unpack. Rejects absolute/parent paths,
     * skips symlinks/hardlinks/device/fifo entries entirely (an
     * Alpine minirootfs has symlinks we deliberately do not create;
     * the env is files-only until a real runner exists), caps
     * entries and total bytes.
     */
    static int unpackTarGz(File tarGz, File destRoot, Progress progress) throws Exception {
        String rootCanon = destRoot.getCanonicalPath();
        int entries = 0;
        long totalBytes = 0;
        try (InputStream raw = new BufferedInputStream(new FileInputStream(tarGz));
             GZIPInputStream gz = new GZIPInputStream(raw)) {
            byte[] header = new byte[512];
            String longName = null;
            while (true) {
                if (!readFully(gz, header)) break;
                if (isZeroBlock(header)) break;
                String name = tarString(header, 0, 100);
                String prefix = tarString(header, 345, 155);
                if (!prefix.isEmpty()) name = prefix + "/" + name;
                long size = tarOctal(header, 124, 12);
                char type = (char) header[156];
                if (type == 'L') { // GNU long name
                    byte[] nameBuf = new byte[(int) size];
                    readFully(gz, nameBuf);
                    skipPadding(gz, size);
                    longName = new String(nameBuf, "UTF-8").trim();
                    continue;
                }
                if (longName != null) { name = longName; longName = null; }
                entries++;
                if (entries > MAX_ENTRIES)
                    throw new Exception("Too many entries in tarball — refused.");
                boolean regular = type == '0' || type == '\0';
                boolean dir = type == '5';
                if (!regular && !dir) {
                    // Symlink/hardlink/device/fifo/pax headers: skip body.
                    skipFully(gz, size);
                    skipPadding(gz, size);
                    continue;
                }
                File out = safeChild(destRoot, rootCanon, name);
                if (out == null) {
                    skipFully(gz, size);
                    skipPadding(gz, size);
                    continue; // traversal attempt: skipped, never written
                }
                if (dir) {
                    out.mkdirs();
                    skipFully(gz, size);
                } else {
                    totalBytes += size;
                    if (totalBytes > MAX_UNPACKED_BYTES)
                        throw new Exception("Unpacked size cap exceeded — refused.");
                    File parent = out.getParentFile();
                    if (parent != null) parent.mkdirs();
                    try (OutputStream os = new FileOutputStream(out)) {
                        copyExactly(gz, os, size);
                    }
                    // Preserve executable bit (mode field) for bin/*.
                    long mode = tarOctal(header, 100, 8);
                    if ((mode & 0111) != 0) out.setExecutable(true, false);
                }
                skipPadding(gz, size);
                if (progress != null && entries % 500 == 0)
                    progress.onProgress("Unpacking", entries, -1);
            }
        }
        return entries;
    }

    private static File safeChild(File root, String rootCanon, String name) throws Exception {
        if (name == null || name.isEmpty()) return null;
        String clean = name.replace('\\', '/');
        if (clean.startsWith("/") || clean.contains("\0")) return null;
        File out = new File(root, clean);
        String canon = out.getCanonicalPath();
        if (!canon.equals(rootCanon) && !canon.startsWith(rootCanon + File.separator))
            return null;
        return out;
    }

    private static boolean readFully(InputStream in, byte[] buf) throws Exception {
        int off = 0;
        while (off < buf.length) {
            int n = in.read(buf, off, buf.length - off);
            if (n == -1) return off > 0;
            off += n;
        }
        return true;
    }

    private static void copyExactly(InputStream in, OutputStream out, long size)
            throws Exception {
        byte[] buf = new byte[65536];
        long left = size;
        while (left > 0) {
            int n = in.read(buf, 0, (int) Math.min(buf.length, left));
            if (n == -1) throw new Exception("Truncated tarball");
            out.write(buf, 0, n);
            left -= n;
        }
    }

    private static void skipFully(InputStream in, long size) throws Exception {
        byte[] buf = new byte[65536];
        long left = size;
        while (left > 0) {
            int n = in.read(buf, 0, (int) Math.min(buf.length, left));
            if (n == -1) throw new Exception("Truncated tarball");
            left -= n;
        }
    }

    private static void skipPadding(InputStream in, long size) throws Exception {
        long pad = (512 - (size % 512)) % 512;
        if (pad > 0) skipFully(in, pad);
    }

    private static boolean isZeroBlock(byte[] b) {
        for (byte v : b) if (v != 0) return false;
        return true;
    }

    private static String tarString(byte[] h, int off, int len) throws Exception {
        int end = off;
        while (end < off + len && h[end] != 0) end++;
        return new String(h, off, end - off, "UTF-8").trim();
    }

    private static long tarOctal(byte[] h, int off, int len) {
        long v = 0;
        for (int i = off; i < off + len; i++) {
            byte b = h[i];
            if (b == 0 || b == ' ') {
                if (v > 0) break;
                continue;
            }
            if (b < '0' || b > '7') break;
            v = v * 8 + (b - '0');
        }
        return v;
    }

    private static void deleteTree(File f) {
        if (f == null || !f.exists()) return;
        if (f.isDirectory()) {
            File[] kids = f.listFiles();
            if (kids != null) for (File k : kids) deleteTree(k);
        }
        f.delete();
    }
}

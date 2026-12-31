package org.openfiddles.qumi;

import android.content.Context;
import android.os.StatFs;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Model file list, free-space check, download, cancel and checksum
 * (issue #11).
 *
 * Read-only on her brain data and diary: the only folder this class
 * writes is files/qumi/qq.agent/models (the folder qq already uses for
 * her models). A model file already there is never replaced or deleted
 * unless the caller passes allowReplace=true after a clear yes.
 *
 * Nothing is fetched at launch or in the background. The list comes
 * from the local qq server (GET /api/models, which only reads the
 * GitHub release metadata). A model file downloads only from the
 * download() call made after the person taps once. The one real
 * network call for the file sits in openModelConnection().
 */
public final class ModelManager {
    private ModelManager() {}

    /** One model file Qumi can use. */
    public static final class Entry {
        public String name = "";
        public String url = "";
        public String sha256 = "";
        public boolean sizeKnown = false;
        public long size = 0;
        public boolean onPhone = false;
        public File existing = null;
    }

    /** Result of the list request (metadata only, no model download). */
    public static final class Catalog {
        public String status = "";
        public String line = "";
        public List<Entry> entries = new ArrayList<>();
    }

    public static final class DownloadResult {
        public boolean ok = false;
        public boolean cancelled = false;
        public boolean mismatch = false;
        public File file = null;
        public String line = "";
    }

    public interface Progress {
        void onProgress(long done, long total, boolean totalKnown);
    }

    private static final class Cancelled extends Exception {}

    /** Her brain folder: the one Qumi already uses (files/qumi). */
    public static File brainDir(Context c) {
        return QumiService.dataDir(c);
    }

    /** Folder qq already uses for her models: files/qumi/qq.agent/models. */
    public static File modelsDir(Context c) {
        return new File(new File(brainDir(c), "qq.agent"), "models");
    }

    /** Real free space on the phone's data partition, in bytes. */
    public static long freeBytes(Context c) {
        File dir = brainDir(c);
        if (!dir.exists()) dir.mkdirs();
        try {
            StatFs s = new StatFs(dir.getAbsolutePath());
            return s.getAvailableBytes();
        } catch (Exception e) {
            return 0;
        }
    }

    static String safeName(String name) {
        String n = name == null ? "" : name;
        int slash = Math.max(n.lastIndexOf('/'), n.lastIndexOf('\\'));
        if (slash >= 0) n = n.substring(slash + 1);
        n = n.replaceAll("[^A-Za-z0-9._-]", "-");
        while (n.startsWith(".")) n = n.substring(1);
        if (n.isEmpty()) n = "model";
        if (!n.toLowerCase(Locale.ROOT).endsWith(".gguf")) n = n + ".gguf";
        return n;
    }

    private static String folderName(String fileName) {
        String base = fileName.substring(0, fileName.length() - ".gguf".length());
        return base.isEmpty() ? "model" : base;
    }

    /** Models already on the phone (read-only scan of the models folder). */
    public static List<Entry> installed(Context c) {
        List<Entry> out = new ArrayList<>();
        File dir = modelsDir(c);
        if (!dir.isDirectory()) return out;
        File[] kids = dir.listFiles();
        if (kids == null) return out;
        for (File kid : kids) {
            if (kid.isDirectory()) {
                File manifest = new File(kid, "model.txt");
                if (!manifest.isFile()) continue;
                String name = kid.getName();
                String file = "";
                try {
                    String text = new String(QumiService.readAll(new FileInputStream(manifest)), "UTF-8");
                    for (String line : text.split("\n")) {
                        if (line.startsWith("name=") && line.length() > 5) name = line.substring(5).trim();
                        else if (line.startsWith("file=")) file = line.substring(5).trim();
                    }
                } catch (Exception ignored) {}
                if (file.isEmpty()) continue;
                File f = new File(kid, file);
                if (!f.isFile()) continue;
                Entry e = new Entry();
                e.name = name.isEmpty() ? kid.getName() : name;
                e.sizeKnown = true;
                e.size = f.length();
                e.onPhone = true;
                e.existing = f;
                out.add(e);
            } else if (kid.isFile() && kid.getName().toLowerCase(Locale.ROOT).endsWith(".gguf")) {
                Entry e = new Entry();
                e.name = kid.getName();
                e.sizeKnown = true;
                e.size = kid.length();
                e.onPhone = true;
                e.existing = kid;
                out.add(e);
            }
        }
        out.sort((a, b) -> a.name.compareToIgnoreCase(b.name));
        return out;
    }

    /** Find an existing local model with the same name, or null. */
    public static Entry findExisting(List<Entry> local, String name) {
        if (local == null || name == null) return null;
        for (Entry e : local) {
            if (e.name.equalsIgnoreCase(name)) return e;
        }
        return null;
    }

    /** Ask the local qq server for the published model files (metadata only). */
    public static Catalog fetchCatalog(Context c, List<Entry> local) throws Exception {
        JSONObject o = QumiApi.getJson(c, "/api/models");
        Catalog cat = new Catalog();
        cat.status = o.optString("status", "");
        cat.line = o.optString("line", "");
        if ("no_release".equals(cat.status) || "no_models".equals(cat.status)) {
            cat.line = ModelState.NO_MODEL_LINE;
        }
        JSONArray arr = o.optJSONArray("models");
        if (arr != null) {
            for (int i = 0; i < arr.length(); i++) {
                JSONObject m = arr.getJSONObject(i);
                Entry e = new Entry();
                e.name = m.optString("name", "");
                if (e.name.isEmpty()) continue;
                e.url = m.optString("url", "");
                if (!m.isNull("size")) {
                    e.sizeKnown = true;
                    e.size = m.optLong("size", 0);
                }
                e.sha256 = m.optString("sha256", "");
                Entry ex = findExisting(local, e.name);
                if (ex != null) {
                    e.onPhone = true;
                    e.existing = ex.existing;
                }
                cat.entries.add(e);
            }
        }
        return cat;
    }

    private static void deleteQuiet(File f) {
        if (f != null && f.exists()) f.delete();
    }

    private static boolean allowedUrl(String url) {
        return url != null
                && url.startsWith("https://github.com/OpenFiddles/Qumi/releases/download/");
    }

    /** The one real network call for a model file: open the connection. */
    static HttpURLConnection openModelConnection(String url) throws Exception {
        HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
        conn.setConnectTimeout(15000);
        conn.setReadTimeout(60000);
        conn.setInstanceFollowRedirects(true);
        conn.setRequestProperty("User-Agent", "qumi-android (personal, user-directed)");
        conn.setRequestProperty("Accept", "application/octet-stream");
        return conn;
    }

    private static void writeManifest(File dir, String fileName, Entry e, long bytes) {
        String text = "name=" + folderName(fileName) + "\n"
                + "source=github-release:" + e.url + "\n"
                + "file=" + fileName + "\n"
                + "bytes=" + bytes + "\n"
                + "compressed=false\n"
                + "license=\n";
        try (FileOutputStream os = new FileOutputStream(new File(dir, "model.txt"))) {
            os.write(text.getBytes("UTF-8"));
        } catch (Exception ignored) {}
    }

    /**
     * Download one model file after the person said yes. Blocking; call
     * off the UI thread. Checks free space and size before starting;
     * never starts for an unknown size or a fit fail. Cancel deletes the
     * half file. When a checksum is published it is checked, and a
     * mismatch deletes the file. Never replaces an existing model unless
     * allowReplace is true (set only after a clear yes).
     */
    public static DownloadResult download(Context c, Entry e, boolean allowReplace,
                                          Progress progress, AtomicBoolean cancel) {
        DownloadResult r = new DownloadResult();
        File part = null;
        try {
            if (e == null || !allowedUrl(e.url)) {
                throw new Exception("download link is not an OpenFiddles/Qumi GitHub release link — refused");
            }
            if (!e.sizeKnown) throw new Exception(ModelState.SIZE_UNKNOWN_LINE);
            long free = freeBytes(c);
            ModelState.Check chk = ModelState.check(true, true, e.size, free);
            if (!"ok".equals(chk.status)) throw new Exception(chk.line);
            List<Entry> local = installed(c);
            Entry ex = findExisting(local, e.name);
            if (ex != null && !allowReplace) {
                throw new Exception("a model with this name is already on the phone; replacing it needs a clear yes");
            }
            File dir = modelsDir(c);
            if (!dir.exists() && !dir.mkdirs()) {
                throw new Exception("could not make the models folder in her brain folder");
            }
            String fileName = safeName(e.name);
            File targetDir = new File(dir, folderName(fileName));
            if (!targetDir.exists() && !targetDir.mkdirs()) {
                throw new Exception("could not make the model folder");
            }
            if (cancel != null && cancel.get()) throw new Cancelled();
            part = new File(targetDir, fileName + ".part");
            long bytes = downloadToFile(e.url, part, e.size, progress, cancel);
            if (cancel != null && cancel.get()) throw new Cancelled();

            boolean checksumKnown = e.sha256 != null && !e.sha256.isEmpty();
            if (checksumKnown) {
                String actual = UpdateChecker.sha256Hex(part);
                if (!e.sha256.equalsIgnoreCase(actual)) {
                    deleteQuiet(part);
                    r.mismatch = true;
                    r.line = ModelState.CHECKSUM_MISMATCH_LINE;
                    return r;
                }
            }
            File done = new File(targetDir, fileName);
            // Replace the old file only now, after the new one arrived
            // and (when published) passed its checksum. Clear yes only.
            if (ex != null && ex.existing != null && ex.existing.isFile()) {
                if (!ex.existing.delete()) {
                    deleteQuiet(part);
                    throw new Exception("could not replace the old model file");
                }
            }
            if (done.exists() && !done.delete()) {
                deleteQuiet(part);
                throw new Exception("could not replace the old model file");
            }
            if (!part.renameTo(done)) {
                deleteQuiet(part);
                throw new Exception("could not finish saving the model file");
            }
            writeManifest(targetDir, fileName, e, bytes);
            r.ok = true;
            r.file = done;
            r.line = ModelState.doneLine(e.name, checksumKnown, checksumKnown);
            return r;
        } catch (Cancelled ce) {
            deleteQuiet(part);
            r.cancelled = true;
            r.line = ModelState.DOWNLOAD_CANCELLED_LINE;
            return r;
        } catch (Exception ex) {
            deleteQuiet(part);
            r.ok = false;
            String msg = ex.getMessage() == null ? "unknown error" : ex.getMessage();
            r.line = ModelState.DOWNLOAD_FAILED_LINE + " (" + msg + ")";
            return r;
        }
    }

    /**
     * Stream the file to a .part file with progress and a cancel check.
     * Refuses a redirect that leaves GitHub and a body larger than the
     * published size.
     */
    private static long downloadToFile(String url, File dest, long expected,
                                       Progress progress, AtomicBoolean cancel) throws Exception {
        HttpURLConnection conn = openModelConnection(url);
        int code = conn.getResponseCode();
        if (code != 200) throw new Exception("download HTTP " + code);
        URL finalUrl = conn.getURL();
        String host = finalUrl.getHost() == null ? "" : finalUrl.getHost().toLowerCase(Locale.ROOT);
        if (!"https".equalsIgnoreCase(finalUrl.getProtocol())
                || !(host.equals("github.com") || host.endsWith(".githubusercontent.com"))) {
            throw new Exception("download redirect left GitHub — refused");
        }
        long contentLength = conn.getContentLengthLong();
        long shownTotal = contentLength > 0 ? contentLength : expected;
        boolean totalKnown = shownTotal > 0;
        long done = 0;
        long lastShown = -1;
        try (InputStream in = new BufferedInputStream(conn.getInputStream());
             OutputStream out = new FileOutputStream(dest)) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) != -1) {
                if (cancel != null && cancel.get()) throw new Cancelled();
                done += n;
                if (expected > 0 && done > expected) {
                    throw new Exception("download is larger than the published size — refused");
                }
                out.write(buf, 0, n);
                if (progress != null) {
                    long step = done / (256 * 1024);
                    if (step != lastShown) {
                        lastShown = step;
                        progress.onProgress(done, shownTotal, totalKnown);
                    }
                }
            }
        }
        if (progress != null) progress.onProgress(done, shownTotal, totalKnown);
        return done;
    }
}

package org.openfiddles.qumi;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.provider.DocumentsContract;
import java.io.*;
import java.net.*;
import java.util.*;

/** Foreground service: her server/daemon presence, nudge notifications
 *  when SHE decides, device stats, and consent-first background file
 *  learning (only granted folders / all-access if mom chose it). */
public class QumiService extends Service {
    public static final String ACTION_SCAN = "org.openfiddles.qumi.SCAN_FILES";
    private volatile boolean running = true;
    private long lastNudgeCheck = 0, lastScan = 0;

    @Override public int onStartCommand(Intent i, int flags, int startId) {
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(new NotificationChannel(
                "qumi", "Qumi", NotificationManager.IMPORTANCE_LOW));
            nm.createNotificationChannel(new NotificationChannel(
                "qumi-nudges", "Qumi nudges", NotificationManager.IMPORTANCE_DEFAULT));
        }
        PendingIntent open = PendingIntent.getActivity(this, 0,
            new Intent(this, MainActivity.class),
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder nb = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(this, "qumi")
            : new Notification.Builder(this);
        Notification n = nb
            .setContentTitle("Qumi is awake")
            .setContentText("Her brain lives on this phone only.")
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentIntent(open).setOngoing(true).build();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(1, n, android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else startForeground(1, n);
        if (i != null && ACTION_SCAN.equals(i.getAction())) {
            new Thread(() -> scanFiles(true)).start();
        }
        new Thread(this::loop).start();
        return START_STICKY;
    }

    private void loop() {
        while (running) {
            try {
                writeDeviceStats(this);
                pollAsleep();
                drainPermissionQueue();
                long now = System.currentTimeMillis();
                if (now - lastNudgeCheck > 5 * 60_000) { lastNudgeCheck = now; checkNudge(); }
                SharedPreferences p = prefs(this);
                if (p.getBoolean("learn_files_enabled", false)
                        && !p.getBoolean("learn_paused", false)
                        && now - lastScan > 15 * 60_000) {
                    lastScan = now; scanFiles(false);
                }
                Thread.sleep(60_000);
            } catch (InterruptedException e) { return; }
              catch (Exception ignored) {}
        }
    }

    public static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("qumi", MODE_PRIVATE);
    }
    public static File dataDir(Context c) { return new File(c.getFilesDir(), "qumi"); }
    public static File qqBin(Context c) {
        return new File(c.getApplicationInfo().nativeLibraryDir, "libqq.so");
    }
    public static String runQq(Context c, String... args) throws Exception {
        return runQqInternal(c, true, args);
    }
    /** Same real qq run, but writes nothing into her data folder when
     *  qq exits non-zero (no crash.log entry). Used by read-only checks
     *  and backups, where exit 1 is an honest report, not a crash. */
    public static String runQqReadOnly(Context c, String... args) throws Exception {
        return runQqInternal(c, false, args);
    }
    private static String runQqInternal(Context c, boolean logFailure, String... args) throws Exception {
        String[] cmd = new String[args.length + 3];
        cmd[0] = qqBin(c).getAbsolutePath();
        System.arraycopy(args, 0, cmd, 1, args.length);
        cmd[cmd.length - 2] = "--data-dir";
        cmd[cmd.length - 1] = dataDir(c).getAbsolutePath();
        ProcessBuilder pb = new ProcessBuilder(cmd).redirectErrorStream(true);
        pb.environment().put("QQ_DEVICE_STATS",
            new File(dataDir(c), "device.json").getAbsolutePath());
        pb.environment().put("QQ_CRASH_LOG",
            new File(dataDir(c), "crash.log").getAbsolutePath());
        java.lang.Process proc = pb.start();
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        try (InputStream in = proc.getInputStream()) {
            byte[] buf = new byte[8192]; int n;
            while ((n = in.read(buf)) != -1) bos.write(buf, 0, n);
        }
        int code = proc.waitFor();
        String out = bos.toString("UTF-8");
        if (code != 0 && logFailure) {
            // Native crash evidence for Settings (panic/OOM/abort).
            try (FileOutputStream fos = new FileOutputStream(
                    new File(dataDir(c), "crash.log"), true)) {
                String tail = out.length() > 2000 ? out.substring(out.length() - 2000) : out;
                fos.write(("qq " + joinArgs(args) + " exit=" + code
                    + " unix=" + (System.currentTimeMillis()/1000) + "\n"
                    + tail + "\n").getBytes("UTF-8"));
            } catch (Exception ignored) {}
        }
        return out;
    }

    private void checkNudge() {
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                   != PackageManager.PERMISSION_GRANTED) return;
        try {
            HttpURLConnection c = (HttpURLConnection)
                new URL("http://127.0.0.1:7777/api/nudge").openConnection();
            c.setConnectTimeout(2000); c.setReadTimeout(2000);
            String tok = prefs(this).getString("lan_token", "");
            if (tok != null && !tok.isEmpty()) c.setRequestProperty("X-QQ-Token", tok);
            if (c.getResponseCode() != 200) return;
            String body = new String(readAll(c.getInputStream()), "UTF-8");
            // {"nudge":"fragment"|null,...} — only notify when she chose.
            int at = body.indexOf("\"nudge\":\"");
            if (at < 0) return;
            int start = at + 9, end = body.indexOf('"', start);
            if (end <= start) return;
            String fragment = body.substring(start, end);
            notify(2, "Qumi", fragment, "qumi-nudges");
        } catch (Exception ignored) {}
    }

    private void notify(int id, String title, String text, String channel) {
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                   != PackageManager.PERMISSION_GRANTED) return;
        PendingIntent open = PendingIntent.getActivity(this, id,
            new Intent(this, MainActivity.class),
            PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder nb = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(this, channel)
            : new Notification.Builder(this);
        Notification n = nb
            .setContentTitle(title).setContentText(text)
            .setStyle(new Notification.BigTextStyle().bigText(text))
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentIntent(open).setAutoCancel(true).build();
        getSystemService(NotificationManager.class).notify(id, n);
    }

    /** Consent-first file learning. OFF unless mom enabled it in
     *  Settings; limited = only SAF folders she picked; all = whole
     *  storage only with All Files Access granted. Sensitive names
     *  are skipped by qq learn-files even with all access. */
    public void scanFiles(boolean manual) {
        SharedPreferences p = prefs(this);
        if (!manual && (!p.getBoolean("learn_files_enabled", false)
                || p.getBoolean("learn_paused", false))) return;
        PowerManager pm = getSystemService(PowerManager.class);
        PowerManager.WakeLock wl = pm.newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK, "qumi:file-learning");
        wl.acquire(10 * 60_000L);
        try {
            String mode = effectiveLearnMode(this);
            String summary;
            if ("all".equals(mode)) {
                if (!allFilesAccessGranted(this)) {
                    summary = "All access not granted yet — grant it in Settings, "
                        + "or switch to Limited and pick a folder.";
                } else {
                    summary = runQq(this, "learn-files",
                        Environment.getExternalStorageDirectory().getAbsolutePath());
                }
            } else {
                summary = scanLimitedFolders(p);
            }
            p.edit().putLong("last_scan", System.currentTimeMillis())
                .putString("last_scan_summary", summary.trim()).apply();
            notify(3, "Qumi read some files", summary.trim(), "qumi-nudges");
        } catch (Exception e) {
            prefs(this).edit().putString("last_scan_summary",
                "file learning stopped: " + e.getMessage()).apply();
        } finally {
            if (wl.isHeld()) wl.release();
        }
    }


    /** All-files access actually granted right now (API 30+ manager
     *  check; legacy storage permission below that). */
    public static boolean allFilesAccessGranted(Context c) {
        if (Build.VERSION.SDK_INT >= 30) return Environment.isExternalStorageManager();
        return c.checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE)
            == PackageManager.PERMISSION_GRANTED;
    }
    /** Effective file-learning mode. BUG FIX: granting All Files
     *  Access in system Settings (or returning from that screen) used
     *  to leave learn_mode="limited" with no picked folders, so scans
     *  kept demanding "pick a folder". Now: if all-files access is
     *  granted and the user has not explicitly chosen Limited since,
     *  the mode is "all" — no folder needed. An explicit Limited tap
     *  (learn_mode_user_set) is always respected for privacy. */
    public static String effectiveLearnMode(Context c) {
        SharedPreferences p = prefs(c);
        String mode = p.getString("learn_mode", "limited");
        if (!"all".equals(mode) && allFilesAccessGranted(c)
                && !p.getBoolean("learn_mode_user_set", false)) {
            p.edit().putString("learn_mode", "all").apply();
            return "all";
        }
        return mode;
    }
    private static String joinArgs(String[] args) {
        StringBuilder sb = new StringBuilder();
        for (String a : args) { if (sb.length() > 0) sb.append(' '); sb.append(a); }
        return sb.toString();
    }

    // ---- Train-from-permissions: asleep-or-forced gate only ----
    /** Queued permission text trains ONLY while Qumi is asleep
     *  (qumi_asleep, polled from /api/stats) or the user forced it
     *  (force_perm_train toggle in Settings). Never while awake. */
    public static boolean canTrainFromPermissions(Context c) {
        SharedPreferences p = prefs(c);
        return p.getBoolean("perm_train_enabled", false)
            && (p.getBoolean("qumi_asleep", false)
                || p.getBoolean("force_perm_train", false));
    }
    /** Append capped, source-tagged text to the on-device queue.
     *  Callers must already check their per-source opt-in toggle. */
    public static synchronized void queuePermissionText(Context c, String source, String text) {
        try {
            if (text == null) return;
            String clean = text.replaceAll("\\s+", " ").trim();
            if (clean.length() > 500) clean = clean.substring(0, 500);
            if (clean.isEmpty()) return;
            File dir = dataDir(c); dir.mkdirs();
            File q = new File(dir, "permission-inbox.txt");
            if (q.exists() && q.length() > 64 * 1024) return; // cap; drop new
            try (FileOutputStream os = new FileOutputStream(q, true)) {
                os.write(("[" + source + "] " + clean + "\n").getBytes("UTF-8"));
            }
        } catch (Exception ignored) {}
    }
    private void drainPermissionQueue() {
        try {
            if (!canTrainFromPermissions(this)) return;
            File q = new File(dataDir(this), "permission-inbox.txt");
            if (!q.exists() || q.length() == 0) return;
            String body = new String(readAll(new FileInputStream(q)), "UTF-8");
            HttpURLConnection c = (HttpURLConnection)
                new URL("http://127.0.0.1:7777/api/train").openConnection();
            c.setRequestMethod("POST"); c.setDoOutput(true);
            c.setConnectTimeout(3000); c.setReadTimeout(10000);
            c.setRequestProperty("Content-Type", "text/plain");
            String tok = prefs(this).getString("lan_token", "");
            if (tok != null && !tok.isEmpty()) c.setRequestProperty("X-QQ-Token", tok);
            try (OutputStream os = c.getOutputStream()) { os.write(body.getBytes("UTF-8")); }
            if (c.getResponseCode() == 200) q.delete();
        } catch (Exception ignored) {}
    }
    /** She decides sleep; we only observe. Loose parse so server-side
     *  field naming (sleeping/asleep) can land without breaking this. */
    private void pollAsleep() {
        try {
            HttpURLConnection c = (HttpURLConnection)
                new URL("http://127.0.0.1:7777/api/stats").openConnection();
            c.setConnectTimeout(1500); c.setReadTimeout(1500);
            String tok = prefs(this).getString("lan_token", "");
            if (tok != null && !tok.isEmpty()) c.setRequestProperty("X-QQ-Token", tok);
            if (c.getResponseCode() != 200) return;
            String body = new String(readAll(c.getInputStream()), "UTF-8")
                .toLowerCase(Locale.ROOT);
            boolean asleep = body.contains("\"sleeping\":true")
                || body.contains("\"asleep\":true")
                || body.contains("\"state\":\"sleeping\"")
                || body.contains("\"state\":\"asleep\"");
            prefs(this).edit().putBoolean("qumi_asleep", asleep).apply();
        } catch (Exception ignored) {}
    }

    private String scanLimitedFolders(SharedPreferences p) throws Exception {
        Set<String> folders = p.getStringSet("learn_folders", new HashSet<>());
        if (folders.isEmpty()) return "No folders granted yet — pick one in Settings.";
        File inbox = new File(getCacheDir(), "learn-inbox");
        inbox.mkdirs();
        Set<String> learned = new HashSet<>(
            p.getStringSet("learned_file_keys", new HashSet<>()));
        int copied = 0;
        for (String tree : folders) {
            copied += copyTree(Uri.parse(tree), inbox, learned, 20 - copied);
            if (copied >= 20) break;
        }
        p.edit().putStringSet("learned_file_keys", learned).apply();
        if (copied == 0) return "No new text files in granted folders.";
        String out = runQq(this, "learn-files", inbox.getAbsolutePath());
        long total = p.getLong("files_learned_total", 0) + copied;
        p.edit().putLong("files_learned_total", total).apply();
        return out;
    }

    private int copyTree(Uri treeUri, File inbox, Set<String> learned, int cap) {
        int copied = 0;
        try {
            String rootId = DocumentsContract.getTreeDocumentId(treeUri);
            copied += copyChildren(treeUri, rootId, inbox, learned, cap, 0);
        } catch (Exception ignored) {}
        return copied;
    }
    private int copyChildren(Uri treeUri, String parentId, File inbox,
                             Set<String> learned, int cap, int depth) {
        if (cap <= 0 || depth > 6) return 0;
        int copied = 0;
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentId);
        String[] cols = {DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED};
        try (Cursor cur = getContentResolver().query(children, cols, null, null, null)) {
            if (cur == null) return 0;
            while (cur.moveToNext() && copied < cap) {
                String id = cur.getString(0), name = cur.getString(1), mime = cur.getString(2);
                long size = cur.isNull(3) ? -1 : cur.getLong(3);
                long mtime = cur.isNull(4) ? 0 : cur.getLong(4);
                if (name == null || name.startsWith(".")) continue;
                String lower = name.toLowerCase(Locale.ROOT);
                if (lower.contains("password") || lower.contains("secret")
                        || lower.contains("credential") || lower.contains("token")
                        || lower.contains("wallet") || lower.endsWith(".env")
                        || lower.endsWith(".pem") || lower.endsWith(".key")) continue;
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                    copied += copyChildren(treeUri, id, inbox, learned, cap - copied, depth + 1);
                    continue;
                }
                if (!lower.matches(".*\\.(txt|md|markdown|json|csv|log|rs|py|js|ts|html|css|toml|yaml|yml|xml|ini|sh|java|kt)$")) continue;
                if (size <= 0 || size > 2 * 1024 * 1024) continue;
                String key = id + "|" + mtime + "|" + size;
                if (learned.contains(key)) continue;
                Uri doc = DocumentsContract.buildDocumentUriUsingTree(treeUri, id);
                File dest = new File(inbox, Math.abs(key.hashCode()) + "-" + name);
                try (InputStream in = getContentResolver().openInputStream(doc);
                     OutputStream out = new FileOutputStream(dest)) {
                    byte[] buf = new byte[8192]; int n;
                    while ((n = in.read(buf)) != -1) out.write(buf, 0, n);
                } catch (Exception e) { continue; }
                learned.add(key);
                copied++;
            }
        } catch (Exception ignored) {}
        return copied;
    }

    public static void writeDeviceStats(Context c) {
        try {
            Intent bat = c.registerReceiver(null,
                new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            int level = bat != null ? bat.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) : -1;
            int scale = bat != null ? bat.getIntExtra(BatteryManager.EXTRA_SCALE, 100) : 100;
            int status = bat != null ? bat.getIntExtra(BatteryManager.EXTRA_STATUS, -1) : -1;
            boolean charging = status == BatteryManager.BATTERY_STATUS_CHARGING
                || status == BatteryManager.BATTERY_STATUS_FULL;
            boolean usageAccess = false; long usageMs = -1;
            try {
                AppOpsManager ops = c.getSystemService(AppOpsManager.class);
                usageAccess = ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS,
                    android.os.Process.myUid(), c.getPackageName()) == AppOpsManager.MODE_ALLOWED;
                if (usageAccess) {
                    android.app.usage.UsageStatsManager usm =
                        c.getSystemService(android.app.usage.UsageStatsManager.class);
                    long now = System.currentTimeMillis();
                    usageMs = 0;
                    List<android.app.usage.UsageStats> stats = usm.queryUsageStats(
                        android.app.usage.UsageStatsManager.INTERVAL_DAILY, now - 86400000L, now);
                    if (stats != null) for (android.app.usage.UsageStats u : stats)
                        usageMs += u.getTotalTimeInForeground();
                }
            } catch (Exception ignored) {}
            ActivityManager am = c.getSystemService(ActivityManager.class);
            ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
            am.getMemoryInfo(mi);
            String json = "{\"battery_pct\":" + (level >= 0 ? level * 100 / scale : -1)
                + ",\"charging\":" + charging
                + ",\"usage_foreground_ms_24h\":" + usageMs
                + ",\"usage_access\":" + usageAccess
                + ",\"ram_available_mb\":" + (mi.availMem / 1048576)
                + ",\"ram_total_mb\":" + (mi.totalMem / 1048576)
                + ",\"updated_unix\":" + (System.currentTimeMillis() / 1000) + "}";
            File dir = dataDir(c); dir.mkdirs();
            try (FileOutputStream os = new FileOutputStream(new File(dir, "device.json"))) {
                os.write(json.getBytes("UTF-8"));
            }
        } catch (Exception ignored) {}
    }
    static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        byte[] buf = new byte[8192]; int n;
        while ((n = in.read(buf)) != -1) bos.write(buf, 0, n);
        return bos.toByteArray();
    }
    @Override public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        System.gc();
    }
    @Override public void onTaskRemoved(Intent rootIntent) {
        // Restart foreground presence with a short delay (backoff
        // handled by MainActivity server watcher).
        try {
            Intent restart = new Intent(this, QumiService.class);
            PendingIntent pi = PendingIntent.getService(this, 7, restart,
                PendingIntent.FLAG_ONE_SHOT | PendingIntent.FLAG_IMMUTABLE);
            AlarmManager am = getSystemService(AlarmManager.class);
            am.set(AlarmManager.ELAPSED_REALTIME_WAKEUP,
                SystemClock.elapsedRealtime() + 5000, pi);
        } catch (Exception ignored) {}
        super.onTaskRemoved(rootIntent);
    }
    @Override public void onDestroy() { running = false; super.onDestroy(); }
    @Override public IBinder onBind(Intent i) { return null; }
}

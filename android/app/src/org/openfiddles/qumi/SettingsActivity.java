package org.openfiddles.qumi;
import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.*;
import android.net.Uri;
import android.os.*;
import android.provider.*;
import android.view.Gravity;
import android.view.View;
import android.widget.*;
import java.io.*;
import java.net.*;
import java.util.*;

/** Separate Settings screen so chat stays clean. Every permission is
 *  explained, requested only on tap, denied = feature off. */
public class SettingsActivity extends Activity {
    private LinearLayout root;
    private TextView status;
    private UpdateChecker.Status updateStatus;
    private UpdateChecker.DownloadResult updateDownload;
    private TextView updateLineView;
    private TextView updateProgressView;
    private Button updateActionButton;
    private boolean updateCheckStarted = false;
    private OfflineLine offlineLine;
    private ModelManager.Catalog modelCatalog;
    private String modelStatusLine = "";
    private String modelProgressLine = "";
    private boolean modelDownloading = false;
    private java.util.concurrent.atomic.AtomicBoolean modelCancel;
    private TextView modelProgressView;
    // Screen-reader progress throttle: spoken at start, every 10%, and end.
    private int updateLastSpokenPercent = -1;
    private int modelLastSpokenPercent = -1;
    // Network came back after a skipped check: run one real check, no loop.
    private final ConnectivityWatcher.Listener netListener = line -> runOnUiThread(() -> {
        if (line == null && updateStatus != null && "offline".equals(updateStatus.status)) {
            startCheck();
        }
    });
    private static final int REQ_FOLDER = 20, REQ_EXPORT = 21, REQ_IMPORT = 22, REQ_CAMERA = 23;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        ScrollView scroll = new ScrollView(this);
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(16), dp(16), dp(16), dp(24));
        root.setBackgroundColor(Appearance.background(this));
        scroll.addView(root);
        setContentView(scroll);
        offlineLine = new OfflineLine(this);
        build();
    }
    @Override protected void onResume() {
        super.onResume();
        QumiCrashHandler.setScreen("Settings");
        offlineLine.start();
        ConnectivityWatcher.add(netListener);
        build();
    }
    @Override protected void onPause() {
        super.onPause();
        offlineLine.stop();
        ConnectivityWatcher.remove(netListener);
    }

    private int dp(int v) {
        return A11yState.touchPx(v, getResources().getDisplayMetrics().density);
    }
    private TextView title(String s) {
        TextView t = new TextView(this); t.setText(s); t.setTextSize(26);
        t.setTypeface(Typeface.DEFAULT_BOLD); t.setTextColor(Appearance.text(this));
        t.setPadding(0, dp(24), 0, dp(8)); root.addView(t); return t;
    }
    private TextView note(String s) {
        TextView t = new TextView(this); t.setText(s); t.setTextSize(14);
        t.setTextColor(Appearance.muted(this)); t.setPadding(0, dp(4), 0, dp(8)); root.addView(t); return t;
    }
    private Button btn(String s, Runnable r) {
        Button b = new Button(this); b.setText(s); b.setAllCaps(false);
        // Spoken label is the plain button text unless set explicitly.
        b.setContentDescription(s);
        b.setTextSize(16); // sp: grows with the phone font scale
        b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        b.setOnClickListener(v -> r.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(8), 0, dp(8)); b.setLayoutParams(lp); root.addView(b); return b;
    }
    private Switch toggle(String s, boolean on, java.util.function.Consumer<Boolean> r) {
        Switch sw = new Switch(this); sw.setText(s); sw.setChecked(on);
        sw.setTextSize(16);
        sw.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        sw.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        sw.setOnCheckedChangeListener((v, checked) -> r.accept(checked));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(6), 0, dp(6)); sw.setLayoutParams(lp);
        root.addView(sw); return sw;
    }
    private boolean has(String p) {
        return checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED;
    }
    private boolean usageAccess() {
        AppOpsManager ops = getSystemService(AppOpsManager.class);
        return ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS,
            android.os.Process.myUid(), getPackageName()) == AppOpsManager.MODE_ALLOWED;
    }
    private SharedPreferences prefs() { return QumiService.prefs(this); }

    private void build() {
        root.removeAllViews();
        offlineLine.attach(root, 0);
        title("Qumi Settings");
        status = note("");
        SharedPreferences p = prefs();
        buildAppearance(p);
        buildUpdate();
        buildModel();
        btn("Restart the guide", () -> startActivity(new Intent(this, FirstRunActivity.class)
            .putExtra(FirstRunActivity.EXTRA_RESTART, true)));
        note("Runs the hello, brain folder, permissions and QBits steps again "
            + "from the start. Nothing is turned on unless you choose it.");
        buildLan(p);

        title("Permissions — all optional");
        note("Denied = that feature off. Qumi still works.");
        btn("Notifications (her nudges): " + onOff(Build.VERSION.SDK_INT < 33
                || has(Manifest.permission.POST_NOTIFICATIONS)), () -> {
            if (Build.VERSION.SDK_INT >= 33)
                requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 30);
        });
        btn("Usage access (feel device tiredness): " + onOff(usageAccess()),
            () -> startActivity(new Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)));
        btn("Contacts (know your people, on-device only): " + onOff(has(Manifest.permission.READ_CONTACTS)),
            () -> requestPermissions(new String[]{Manifest.permission.READ_CONTACTS}, 31));
        btn("Microphone (voice): " + onOff(has(Manifest.permission.RECORD_AUDIO)),
            () -> requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, 32));
        btn("Camera (vision bits): " + onOff(has(Manifest.permission.CAMERA)),
            () -> requestPermissions(new String[]{Manifest.permission.CAMERA}, 33));
        btn("Photos/files (upload training): " + onOff(has(Manifest.permission.READ_MEDIA_IMAGES)),
            () -> requestPermissions(new String[]{Manifest.permission.READ_MEDIA_IMAGES}, 34));
        btn("Battery: let her stay awake in background", () -> {
            try {
                startActivity(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                    Uri.parse("package:" + getPackageName())));
            } catch (Exception e) {
                startActivity(new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
            }
        });

        title("Learn from my files");
        note("OFF by default. She only pokes around folders you grant. "
            + "Sensitive names (passwords, keys, .env, wallets) are always skipped, "
            + "even with all access. Turning this off stops it immediately; "
            + "what she already learned stays until you reset/export.");
        toggle("Learn from my files (background)", p.getBoolean("learn_files_enabled", false),
            v -> { p.edit().putBoolean("learn_files_enabled", v).apply(); build(); });
        // BUG FIX: granted All Files Access = no folder needed, even
        // if it was granted in system Settings. Explicit Limited tap
        // is still respected (learn_mode_user_set).
        String mode = QumiService.effectiveLearnMode(this);
        boolean allGranted = QumiService.allFilesAccessGranted(this);
        note("Mode: " + mode + ("all".equals(mode)
            ? (allGranted
                ? " — All access granted. No folder to pick; Scan now reads whole storage text files. "
                  + "Sensitive names still skipped. (All Files Access is restricted on Play Store; sideload fine.)"
                : " — whole storage, but All access is not granted yet. Grant it below, "
                  + "or switch to Limited and pick a folder.")
            : " — only folders you pick (limited access)."
              + (allGranted ? " All access is granted but you chose Limited, so she stays in picked folders." : "")));
        btn("Use Limited access (picked folders)", () -> {
            p.edit().putString("learn_mode", "limited")
                .putBoolean("learn_mode_user_set", true).apply(); build();
        });
        if (!"all".equals(mode) || !allGranted) {
            btn("Pick a folder for her to learn from", () -> {
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                startActivityForResult(i, REQ_FOLDER);
            });
        }
        Set<String> folders = p.getStringSet("learn_folders", new HashSet<>());
        for (String f : folders) {
            btn("Remove folder: " + Uri.decode(f), () -> {
                Set<String> set = new HashSet<>(p.getStringSet("learn_folders", new HashSet<>()));
                set.remove(f);
                try { getContentResolver().releasePersistableUriPermission(
                    Uri.parse(f), Intent.FLAG_GRANT_READ_URI_PERMISSION); } catch (Exception ignored) {}
                p.edit().putStringSet("learn_folders", set).apply(); build();
            });
        }
        btn("Use All access (whole storage)" + (allGranted ? " — granted" : ""), () -> {
            p.edit().putString("learn_mode", "all")
                .putBoolean("learn_mode_user_set", false)
                .putBoolean("learn_files_enabled", true).apply();
            if (Build.VERSION.SDK_INT >= 30 && !Environment.isExternalStorageManager()) {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                        Uri.parse("package:" + getPackageName())));
                } catch (Exception e) {
                    startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                }
            } else if (Build.VERSION.SDK_INT < 30 && !has(Manifest.permission.READ_EXTERNAL_STORAGE)) {
                requestPermissions(new String[]{Manifest.permission.READ_EXTERNAL_STORAGE}, 35);
            }
            build();
        });
        note("All access granted: " + allGranted);
        toggle("Pause file learning", p.getBoolean("learn_paused", false),
            v -> p.edit().putBoolean("learn_paused", v).apply());
        btn("Scan now", () -> {
            Intent s = new Intent(this, QumiService.class);
            s.setAction(QumiService.ACTION_SCAN);
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(s); else startService(s);
            toast("She is reading granted files in the background…");
        });
        long last = p.getLong("last_scan", 0);
        note("Last scan: " + (last == 0 ? "never" : new Date(last).toString())
            + "\nFiles learned total: " + p.getLong("files_learned_total", 0)
            + "\n" + p.getString("last_scan_summary", ""));

        buildSensitive(p);
        title("QBits siblings");
        note("Off by default; only if you enable them here / in setup.");
        toggle("QBits enabled", qbitsEnabled(), v -> {
            try {
                File cfg = new File(QumiService.dataDir(this), ".qumi-config");
                String text = cfg.exists() ? new String(read(cfg), "UTF-8") : "";
                text = text.replaceAll("(?m)^qbits_enabled=.*$", "").trim();
                try (FileOutputStream os = new FileOutputStream(cfg)) {
                    os.write((text + "\nqbits_enabled=" + v + "\n").getBytes("UTF-8"));
                }
                toast("QBits " + (v ? "enabled — spawn in chat/CLI" : "disabled, their data kept"));
            } catch (Exception e) { toast("QBits toggle failed: " + e.getMessage()); }
        });

        title("Teach her people & vision");
        btn("Teach contacts (names only, explicit tap)", this::teachContacts);
        btn("Camera: let her see a photo", () -> {
            if (!has(Manifest.permission.CAMERA)) {
                requestPermissions(new String[]{Manifest.permission.CAMERA}, 33); return;
            }
            startActivityForResult(new Intent(MediaStore.ACTION_IMAGE_CAPTURE), REQ_CAMERA);
        });

        title("Background & server");
        toggle("Background daemon (nudges, file learning, boot restart)",
            p.getBoolean("daemon_enabled", true), v -> {
                p.edit().putBoolean("daemon_enabled", v).apply();
                if (v) startService(new Intent(this, QumiService.class));
                else stopService(new Intent(this, QumiService.class));
            });
        btn("Start background service", () -> {
            Intent s = new Intent(this, QumiService.class);
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(s); else startService(s);
            toast("Qumi background service started");
        });
        btn("Stop background service", () -> {
            stopService(new Intent(this, QumiService.class));
            toast("Background stopped; chat server restarts on app open");
        });

        title("Her data");
        btn("Export .neurons", () -> {
            Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            i.setType("application/octet-stream");
            i.putExtra(Intent.EXTRA_TITLE, "qumi.neurons");
            startActivityForResult(i, REQ_EXPORT);
        });
        btn("Import .neurons", () -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.setType("*/*");
            startActivityForResult(i, REQ_IMPORT);
        });

        title("Body & device");
        note(deviceText());
        btn("Refresh body/device stats", () -> {
            QumiService.writeDeviceStats(this); build();
        });

        title("Crash log (native qq)");
        note("Last qq stderr / panic / exit evidence. If she died, "
            + "this says why — OOM kill, panic, or clean exit.");
        note(crashLogText());
        btn("Refresh crash log", this::build);
        btn("Clear crash log", () -> {
            try {
                new File(QumiService.dataDir(this), "crash.log").delete();
                new File(QumiService.dataDir(this), "qq-stderr.log").delete();
            } catch (Exception ignored) {}
            build();
        });

        new SettingsExtra(this, root, this::build).buildAll();

        title("About");
        note("Qumi 1.0.0 RC · self-human-model · Rust brain on this phone only\n"
            + birthdayText());
        btn("Back to chat", this::finish);
    }

    private void buildAppearance(SharedPreferences p) {
        title("Appearance");
        note(Appearance.describe(this)
            + " Solid Ember, no liquid glass on phone. "
            + "Material You = dynamic color from your wallpaper (Android 12+); "
            + "otherwise the Ember baby-sky/soft-orange palette. Sleep turns "
            + "the UI purple/blue with stars — she decides when.");
        for (String m : new String[]{"system", "light", "dark"})
            btn("Mode: " + m + (m.equals(Appearance.mode(this)) ? " (current)" : ""),
                () -> { p.edit().putString("appearance_mode", m).apply(); recreate(); });
        for (String a : new String[]{"dynamic", "ember", "sky", "grape", "mint"})
            btn("Accent: " + a + ("dynamic".equals(a)
                    ? (Appearance.dynamicAvailable() ? " (Material You)" : " (needs Android 12+)") : "")
                    + (a.equals(Appearance.accentName(this)) ? " (current)" : ""),
                () -> { p.edit().putString("appearance_accent", a).apply(); recreate(); });
    }
    private void buildUpdate() {
        title("Update");
        note("Checks GitHub Releases from OpenFiddles/Qumi. Qumi never installs "
            + "silently: Android always shows its own install screen and you tap Install. "
            + "Her brain and diary are not touched.");
        updateLineView = note(updateStatus == null
            ? "Installed build: " + UpdateChecker.installedVersion(this)
              + ". Checking GitHub Releases…"
            : updateStatus.line);
        updateLineView.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        Button check = btn("Check GitHub for updates", this::checkUpdate);
        check.setContentDescription(A11yState.LABEL_CHECK_UPDATE);
        updateProgressView = note(updateDownload != null && !updateDownload.line.isEmpty()
            ? updateDownload.line : "");
        updateProgressView.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        boolean showAction = updateStatus != null && updateStatus.newer();
        updateActionButton = btn("Download update", this::updateAction);
        updateActionButton.setContentDescription(A11yState.LABEL_DOWNLOAD_UPDATE);
        updateActionButton.setVisibility(showAction ? View.VISIBLE : View.GONE);
        if (showAction) {
            if (updateDownload != null && updateDownload.ok
                    && updateDownload.file != null && updateDownload.file.isFile()) {
                updateActionButton.setText("Install update");
                updateActionButton.setContentDescription(A11yState.LABEL_INSTALL_UPDATE);
            } else {
                updateActionButton.setText("Download update (" + updateStatus.apkName + ")");
                updateActionButton.setContentDescription(A11yState.LABEL_DOWNLOAD_UPDATE);
            }
        }
        if (updateStatus == null && !updateCheckStarted) {
            updateCheckStarted = true;
            startCheck();
        }
    }

    private void checkUpdate() {
        updateProgressView.setText("Checking GitHub Releases…");
        startCheck();
    }

    private void startCheck() {
        if (!ConnectivityWatcher.isOnline(this)) {
            // Offline: say the check was skipped. No request, no retry loop.
            UpdateChecker.Status st = new UpdateChecker.Status();
            st.installed = UpdateChecker.installedVersion(this);
            st.status = "offline";
            st.line = OfflineState.UPDATE_SKIPPED_LINE;
            updateStatus = st;
            updateDownload = null;
            build();
            return;
        }
        new Thread(() -> {
            UpdateChecker.Status st = UpdateChecker.check(this);
            runOnUiThread(() -> {
                updateStatus = st;
                updateDownload = null;
                build();
                // Speak plainly when a newer update is found (issue #12).
                String found = A11yState.updateFoundAnnouncement(st.newer(), st.newest);
                if (found != null) root.announceForAccessibility(found);
            });
        }, "qumi-update-check").start();
    }

    private void updateAction() {
        if (updateStatus == null || !updateStatus.newer()) return;
        if (updateDownload != null && updateDownload.ok
                && updateDownload.file != null && updateDownload.file.isFile()) {
            if (!UpdateChecker.canInstall(this)) {
                updateProgressView.setText("Android must allow Qumi to install apps. "
                    + "Turn on \"Allow from this source\", then come back and tap Install update.");
                try {
                    UpdateChecker.openInstallPermissionSettings(this);
                } catch (Exception e) {
                    toast("Open Android Settings > Apps > Special access > Install unknown apps > Qumi");
                }
                return;
            }
            try {
                startActivity(UpdateChecker.installIntent(this, updateDownload.file));
                updateProgressView.setText("Android's install screen is open. "
                    + "Qumi never installs silently — you tap Install.");
            } catch (Exception e) {
                updateProgressView.setText("Could not open the Android install screen: "
                    + e.getMessage());
            }
            return;
        }
        final UpdateChecker.Status st = updateStatus;
        updateLastSpokenPercent = -1;
        updateActionButton.setEnabled(false);
        updateActionButton.setText("Downloading…");
        updateActionButton.setContentDescription(A11yState.LABEL_DOWNLOAD_UPDATE);
        updateProgressView.setText("Starting download of " + st.apkName + "…");
        new Thread(() -> {
            UpdateChecker.DownloadResult res = UpdateChecker.downloadApk(this, st, (done, total) -> {
                String p = total > 0
                    ? "Downloading " + st.apkName + ": " + (done * 100 / total)
                      + "% (" + (done / 1024) + " / " + (total / 1024) + " KB)"
                    : "Downloading " + st.apkName + ": " + (done / 1024) + " KB";
                runOnUiThread(() -> {
                    updateProgressView.setText(p);
                    int pct = total > 0 ? (int) Math.min(100, done * 100 / total) : -1;
                    boolean finished = total > 0 && done >= total;
                    if (pct >= 0 && A11yState.shouldSpeakProgress(
                            updateLastSpokenPercent, pct, finished)) {
                        updateLastSpokenPercent = pct;
                        updateProgressView.announceForAccessibility(
                                A11yState.updateProgressAnnouncement(done, total));
                    }
                });
            });
            runOnUiThread(() -> {
                updateDownload = res;
                if (updateActionButton != null) {
                    updateActionButton.setEnabled(true);
                    updateActionButton.setText(res.ok ? "Install update" : "Download update ("
                        + st.apkName + ")");
                    updateActionButton.setContentDescription(res.ok
                        ? A11yState.LABEL_INSTALL_UPDATE : A11yState.LABEL_DOWNLOAD_UPDATE);
                }
                if (updateProgressView != null) updateProgressView.setText(res.line);
            });
        }, "qumi-update-download").start();
    }

    private void buildModel() {
        title("Model");
        note("Model files Qumi can use. A model goes in the folder Qumi already uses "
            + "for her brain (qq.agent/models). Her .neurons data and diary are never "
            + "touched. Nothing downloads on its own: you tap once to say yes.");
        long free = ModelManager.freeBytes(this);
        note(ModelState.freeSpaceLine(free));
        java.util.List<ModelManager.Entry> local = ModelManager.installed(this);
        if (local.isEmpty()) {
            note("No model is on the phone yet.");
        } else {
            for (ModelManager.Entry m : local) {
                note("On the phone: " + ModelState.itemLine(m.name, m.sizeKnown, m.size, true));
            }
        }
        if (!modelStatusLine.isEmpty()) {
            TextView st = note(modelStatusLine);
            st.setTextColor(Appearance.accent(this));
            st.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        }
        Button load = btn("Show model files Qumi can use", this::loadModels);
        load.setContentDescription(A11yState.LABEL_SHOW_MODELS);
        load.setEnabled(!modelDownloading);
        if (modelCatalog != null && !modelCatalog.entries.isEmpty()) {
            for (ModelManager.Entry e : modelCatalog.entries) {
                note(ModelState.itemLine(e.name, e.sizeKnown, e.size, e.onPhone));
                long freeNow = ModelManager.freeBytes(this);
                ModelState.Check chk = ModelState.check(
                    ConnectivityWatcher.isOnline(this), e.sizeKnown, e.size, freeNow);
                if (!"ok".equals(chk.status)) {
                    note(chk.line);
                } else {
                    note(ModelState.fitLine(e.sizeKnown, e.size, freeNow));
                    if (!modelDownloading) {
                        final ModelManager.Entry entry = e;
                        Button modelBtn = btn((e.onPhone ? "Replace " : "Download ") + e.name
                            + " (" + ModelState.formatBytes(e.size) + ")",
                            () -> askDownload(entry));
                        // Spoken label is plain words, not the file name (issue #12).
                        modelBtn.setContentDescription(e.onPhone
                            ? A11yState.LABEL_MODEL_REPLACE : A11yState.LABEL_MODEL_DOWNLOAD);
                    }
                }
            }
        }
        if (!modelProgressLine.isEmpty() || modelDownloading) {
            modelProgressView = note(modelProgressLine);
            modelProgressView.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        }
        if (modelDownloading) {
            Button cancel = btn("Cancel download", () -> {
                if (modelCancel != null) modelCancel.set(true);
                modelProgressLine = "Cancelling…";
                if (modelProgressView != null) modelProgressView.setText(modelProgressLine);
            });
            cancel.setContentDescription(A11yState.LABEL_CANCEL_MODEL_DOWNLOAD);
        }
    }

    private void loadModels() {
        if (modelDownloading) return;
        if (!ConnectivityWatcher.isOnline(this)) {
            modelStatusLine = ModelState.NO_NETWORK_LINE;
            build();
            return;
        }
        modelStatusLine = "Checking for published model files…";
        build();
        new Thread(() -> {
            ModelManager.Catalog cat;
            try {
                cat = ModelManager.fetchCatalog(this, ModelManager.installed(this));
            } catch (Exception e) {
                cat = new ModelManager.Catalog();
                cat.status = "failed";
                cat.line = "Could not read the model list: " + e.getMessage();
            }
            final ModelManager.Catalog result = cat;
            runOnUiThread(() -> {
                if (isFinishing()) return;
                modelCatalog = result;
                modelStatusLine = result.line.isEmpty() ? ModelState.NO_MODEL_LINE : result.line;
                build();
            });
        }, "qumi-model-list").start();
    }

    private void askDownload(ModelManager.Entry entry) {
        if (modelDownloading) return;
        if (!ConnectivityWatcher.isOnline(this)) {
            modelStatusLine = ModelState.NO_NETWORK_LINE;
            build();
            return;
        }
        long free = ModelManager.freeBytes(this);
        ModelState.Check chk = ModelState.check(true, entry.sizeKnown, entry.size, free);
        if (!"ok".equals(chk.status)) {
            modelStatusLine = chk.line;
            build();
            return;
        }
        if (entry.onPhone) {
            new AlertDialog.Builder(this)
                .setTitle("Replace the model already on the phone?")
                .setMessage(entry.name + " is already in her brain folder. Replace deletes "
                    + "the old file only after the new copy arrives and passes its check. "
                    + "Cancel keeps the old model.")
                .setPositiveButton("Replace", (d, w) -> doDownload(entry, true))
                .setNegativeButton("Cancel", null).show();
            return;
        }
        doDownload(entry, false);
    }

    private void doDownload(ModelManager.Entry entry, boolean allowReplace) {
        if (modelDownloading) return;
        if (!ConnectivityWatcher.isOnline(this)) {
            modelStatusLine = ModelState.NO_NETWORK_LINE;
            build();
            return;
        }
        long free = ModelManager.freeBytes(this);
        ModelState.Check chk = ModelState.check(true, entry.sizeKnown, entry.size, free);
        if (!"ok".equals(chk.status)) {
            modelStatusLine = chk.line;
            build();
            return;
        }
        modelDownloading = true;
        modelCancel = new java.util.concurrent.atomic.AtomicBoolean(false);
        modelLastSpokenPercent = -1;
        modelStatusLine = "";
        modelProgressLine = ModelState.progressLine(entry.name, 0, entry.size, entry.size > 0);
        build();
        final java.util.concurrent.atomic.AtomicBoolean cancel = modelCancel;
        new Thread(() -> {
            ModelManager.DownloadResult res = ModelManager.download(this, entry, allowReplace,
                (done, total, totalKnown) -> {
                    String line = ModelState.progressLine(entry.name, done, total, totalKnown);
                    runOnUiThread(() -> {
                        if (isFinishing()) return;
                        modelProgressLine = line;
                        if (modelProgressView != null) {
                            modelProgressView.setText(line);
                            int pct = totalKnown && total > 0
                                ? (int) Math.min(100, done * 100 / total) : -1;
                            boolean finished = totalKnown && total > 0 && done >= total;
                            if (pct >= 0 && A11yState.shouldSpeakProgress(
                                    modelLastSpokenPercent, pct, finished)) {
                                modelLastSpokenPercent = pct;
                                modelProgressView.announceForAccessibility(
                                    A11yState.progressAnnouncement(done, total, totalKnown));
                            }
                        }
                    });
                }, cancel);
            runOnUiThread(() -> {
                if (isFinishing()) return;
                modelDownloading = false;
                modelCancel = null;
                modelProgressLine = "";
                modelStatusLine = res.line;
                if (modelCatalog != null) {
                    java.util.List<ModelManager.Entry> now = ModelManager.installed(this);
                    for (ModelManager.Entry e : modelCatalog.entries) {
                        ModelManager.Entry ex = ModelManager.findExisting(now, e.name);
                        e.onPhone = ex != null;
                        e.existing = ex == null ? null : ex.existing;
                    }
                }
                build();
                // The download result is spoken plainly (issue #12).
                if (res.line != null && !res.line.isEmpty()) {
                    root.announceForAccessibility(res.line);
                }
            });
        }, "qumi-model-download").start();
    }

    private void buildLan(SharedPreferences p) {
        title("Local network dashboard");
        note("Her server binds all addresses (0.0.0.0) with a token gate, "
            + "so other devices on your trusted Wi-Fi can open the dashboard. "
            + "Plain HTTP is not encrypted — trusted network only. "
            + "Changing this restarts her server next app open.");
        toggle("LAN dashboard on (all addresses + token)",
            p.getBoolean("lan_enabled", true),
            v -> { p.edit().putBoolean("lan_enabled", v).apply(); build(); });
        note("Dashboard URL: " + QumiServer.lanDashboardUrl(this));
        btn("Copy dashboard URL", () -> {
            android.content.ClipboardManager cm =
                getSystemService(android.content.ClipboardManager.class);
            if (cm != null) cm.setPrimaryClip(ClipData.newPlainText(
                "Qumi dashboard", QumiServer.lanDashboardUrl(this)));
            toast("Dashboard URL copied");
        });
        btn("Open Live page here (native)", () -> {
            Intent i = new Intent(this, MainActivity.class);
            startActivity(i);
        });
    }
    /** Plain-words warning first, system request only after tap+confirm.
     *  Everything here is OFF by default. */
    private void warnThen(String title, String warning, Runnable go) {
        new AlertDialog.Builder(this).setTitle(title).setMessage(warning
            + "\n\nOnly enable this in the official OpenFiddles build. "
            + "Unofficial versions could be spies — your choice, your responsibility. "
            + "Qumi keeps this on-device; turning it off stops it.")
            .setPositiveButton("I understand, continue", (d, w) -> go.run())
            .setNegativeButton("Cancel", null).show();
    }
    private boolean termuxInstalled() {
        try { getPackageManager().getPackageInfo("com.termux", 0); return true; }
        catch (Exception e) { return false; }
    }
    private void buildSensitive(SharedPreferences p) {
        title("Sensitive permissions — all off by default");
        note("WARNING: only install Qumi from official OpenFiddles. "
            + "Unofficial versions could use these to spy on you. "
            + "Each one below explains itself and asks only when you tap. "
            + "Granting in Android is separate from letting her learn from it.");
        toggle("Train from permissions (only while she sleeps, or forced below)",
            p.getBoolean("perm_train_enabled", false),
            v -> p.edit().putBoolean("perm_train_enabled", v).apply());
        toggle("Force permission training now (instead of waiting for sleep)",
            p.getBoolean("force_perm_train", false),
            v -> p.edit().putBoolean("force_perm_train", v).apply());
        note("She is currently " + (p.getBoolean("qumi_asleep", false) ? "asleep" : "awake")
            + " (she decides sleep herself). Queued permission text trains "
            + "only asleep-or-forced, never while awake.");

        btn("Read notifications: " + onOff(notifListenerOn()), () ->
            warnThen("Read notifications",
                "Qumi could read notification titles/text from other apps. "
                + "That can include messages and codes. Android will ask you to allow notification access.",
                () -> startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))));
        toggle("Learn from notifications (queued, asleep/forced only)",
            p.getBoolean("perm_learn_notifications", false),
            v -> p.edit().putBoolean("perm_learn_notifications", v).apply());

        btn("Default assistant (replace Google Assistant)", () ->
            warnThen("Default assistant",
                "Android will ask whether Qumi should be your default assistant app. "
                + "You can switch back anytime in system Settings.",
                this::requestAssistantRole));

        btn("See screen content (accessibility): " + onOff(accessibilityOn()), () ->
            warnThen("See screen content",
                "Accessibility can see a lot. This build's stub only notices which app is open "
                + "and does NOT read screen text. Android will ask you to enable it in Accessibility Settings.",
                () -> startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))));
        toggle("Learn from screen/app context (queued, asleep/forced only)",
            p.getBoolean("perm_learn_screen", false),
            v -> p.edit().putBoolean("perm_learn_screen", v).apply());
        toggle("Learn from screen TEXT (separate opt-in, queued asleep/forced)",
            p.getBoolean("perm_learn_screen_text", false),
            v -> p.edit().putBoolean("perm_learn_screen_text", v).apply());
        note("Screen text: password fields skipped, capped + throttled. "
            + "This is the spyware-shaped capability — official build only.");

        if (termuxInstalled()) {
            btn("Run commands in Termux: " + onOff(has("com.termux.permission.RUN_COMMAND")), () ->
                warnThen("Run commands in Termux",
                    "Termux is installed. Qumi could ask Termux to run commands, which can do "
                    + "almost anything on your phone. Termux also needs allow-external-apps=true "
                    + "in its own config. Only allow if you trust this build completely.",
                    () -> requestPermissions(new String[]{"com.termux.permission.RUN_COMMAND"}, 50)));
        } else {
            note("Termux run-commands: Termux is not installed, so this is not offered.");
        }

        btn("Health (Health Connect steps/heart/sleep)", () ->
            warnThen("Health status",
                "Qumi could read steps, heart rate, and sleep from Health Connect. "
                + "Health data is sensitive; it stays on-device here.",
                this::requestHealth));

        btn("Call log read: " + onOff(has(Manifest.permission.READ_CALL_LOG)), () ->
            warnThen("Call log",
                "Qumi could see who you called and when.",
                () -> requestPermissions(new String[]{Manifest.permission.READ_CALL_LOG}, 51)));
        btn("SMS read: " + onOff(has(Manifest.permission.READ_SMS)), () ->
            warnThen("Read SMS",
                "Qumi could read your text messages, including sign-in codes. Very sensitive.",
                () -> requestPermissions(new String[]{Manifest.permission.READ_SMS}, 52)));
        btn("SMS draft (opens your SMS app, you press send)", () ->
            warnThen("SMS draft",
                "Qumi opens your SMS app with a draft you review and send "
                + "yourself. Qumi never sends SMS by itself, and never "
                + "premium SMS. No SEND_SMS grant is needed for a draft.",
                () -> {
                    try { startActivity(AssistantActions.smsDraftIntent("", "")); }
                    catch (Exception e) { toast("No SMS app found"); }
                }));
        btn("Device admin: " + onOff(deviceAdminOn()), () ->
            warnThen("Device admin",
                "Device admin makes Qumi harder to uninstall. This build declares no lock, "
                + "wipe, or password policies. Android will ask you to activate it.",
                () -> {
                    Intent i = new Intent(android.app.admin.DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN);
                    i.putExtra(android.app.admin.DevicePolicyManager.EXTRA_DEVICE_ADMIN,
                        new ComponentName(this, QumiDeviceAdminReceiver.class));
                    i.putExtra(android.app.admin.DevicePolicyManager.EXTRA_ADD_EXPLANATION,
                        "Optional. No lock/wipe policies. Off unless you activate it.");
                    startActivity(i);
                }));
        btn("Location: " + onOff(has(Manifest.permission.ACCESS_FINE_LOCATION)
                || has(Manifest.permission.ACCESS_COARSE_LOCATION)), () ->
            warnThen("Location",
                "Qumi could know where the phone is. Choose precise or approximate in Android's prompt.",
                () -> requestPermissions(new String[]{
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION}, 54)));
    }
    private boolean notifListenerOn() {
        String flat = Settings.Secure.getString(getContentResolver(),
            "enabled_notification_listeners");
        return flat != null && flat.contains(getPackageName());
    }
    private boolean accessibilityOn() {
        String flat = Settings.Secure.getString(getContentResolver(),
            Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        return flat != null && flat.contains(getPackageName());
    }
    private boolean deviceAdminOn() {
        try {
            android.app.admin.DevicePolicyManager dpm =
                getSystemService(android.app.admin.DevicePolicyManager.class);
            return dpm != null && dpm.isAdminActive(
                new ComponentName(this, QumiDeviceAdminReceiver.class));
        } catch (Exception e) { return false; }
    }
    private void requestAssistantRole() {
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                android.app.role.RoleManager rm = getSystemService(android.app.role.RoleManager.class);
                if (rm != null && rm.isRoleAvailable(android.app.role.RoleManager.ROLE_ASSISTANT)
                        && !rm.isRoleHeld(android.app.role.RoleManager.ROLE_ASSISTANT)) {
                    startActivityForResult(
                        rm.createRequestRoleIntent(android.app.role.RoleManager.ROLE_ASSISTANT), 55);
                    return;
                }
                toast(rm != null && rm.isRoleHeld(android.app.role.RoleManager.ROLE_ASSISTANT)
                    ? "Qumi already holds the assistant role"
                    : "Assistant role not available for Qumi on this Android yet — "
                      + "pick her in Settings > Default apps > Assist app if listed.");
                return;
            }
        } catch (Exception e) { toast("Assistant role request failed: " + e.getMessage()); return; }
        try { startActivity(new Intent(Settings.ACTION_VOICE_INPUT_SETTINGS)); }
        catch (Exception e) { toast("Open Settings > Default apps > Assist app"); }
    }
    private void requestHealth() {
        // Health Connect runtime permissions (Android 14+). Older
        // Android / no Health Connect: open its settings if present.
        if (Build.VERSION.SDK_INT >= 34) {
            requestPermissions(new String[]{
                "android.permission.health.READ_STEPS",
                "android.permission.health.READ_HEART_RATE",
                "android.permission.health.READ_SLEEP"}, 56);
            return;
        }
        try {
            Intent i = new Intent("android.health.connect.action.HEALTH_CONNECT_SETTINGS");
            startActivity(i);
        } catch (Exception e) {
            toast("Health Connect is not available on this Android version");
        }
    }
    private String onOff(boolean b) { return b ? "ON" : "off — tap to grant"; }
    private boolean qbitsEnabled() {
        try {
            File cfg = new File(QumiService.dataDir(this), ".qumi-config");
            return cfg.exists() && new String(read(cfg), "UTF-8").contains("qbits_enabled=true");
        } catch (Exception e) { return false; }
    }
    private String birthdayText() {
        try {
            File f = new File(QumiService.dataDir(this), ".qumi");
            if (f.exists()) {
                for (String line : new String(read(f), "UTF-8").split("\n"))
                    if (line.contains("birthday")) return line.trim();
            }
        } catch (Exception ignored) {}
        return "birthday recorded at setup";
    }
    private String deviceText() {
        try {
            File f = new File(QumiService.dataDir(this), "device.json");
            return f.exists() ? new String(read(f), "UTF-8") : "no device stats yet";
        } catch (Exception e) { return "device stats unavailable"; }
    }
    private static byte[] read(File f) throws IOException {
        try (InputStream in = new FileInputStream(f)) { return QumiService.readAll(in); }
    }
    private void teachContacts() {
        if (!has(Manifest.permission.READ_CONTACTS)) {
            requestPermissions(new String[]{Manifest.permission.READ_CONTACTS}, 31); return;
        }
        new Thread(() -> {
            try {
                StringBuilder sb = new StringBuilder();
                try (Cursor cur = getContentResolver().query(
                        ContactsContract.Contacts.CONTENT_URI,
                        new String[]{ContactsContract.Contacts.DISPLAY_NAME},
                        null, null, null)) {
                    int n = 0;
                    while (cur != null && cur.moveToNext() && n < 200) {
                        String name = cur.getString(0);
                        if (name != null && !name.trim().isEmpty()) {
                            sb.append(name.trim()).append(" is a person I know. ");
                            n++;
                        }
                    }
                }
                if (sb.length() == 0) { toast("No contacts found"); return; }
                HttpURLConnection c = (HttpURLConnection)
                    new URL("http://127.0.0.1:7777/api/train").openConnection();
                c.setRequestMethod("POST"); c.setDoOutput(true);
                c.setRequestProperty("Content-Type", "text/plain");
                String tok = prefs().getString("lan_token", "");
                if (tok != null && !tok.isEmpty()) c.setRequestProperty("X-QQ-Token", tok);
                try (OutputStream os = c.getOutputStream()) {
                    os.write(sb.toString().getBytes("UTF-8"));
                }
                toast("Taught her your people (names only, stayed on device): HTTP "
                    + c.getResponseCode());
            } catch (Exception e) { toast("Contacts teach failed: " + e.getMessage()); }
        }).start();
    }
    @Override protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req == 71) {
            // MediaProjection consent result -> real H.264 stream.
            if (ScreenStreamService.startWithConsent(this, res, data)) {
                toast("Screen streaming started: " + ScreenStreamService.streamUrl(this)
                        + " Stop it from the notification.");
            } else {
                toast(ScreenStreamService.lastError());
            }
            build();
            return;
        }
        if (res != RESULT_OK || data == null) return;
        if (req == REQ_FOLDER && data.getData() != null) {
            Uri uri = data.getData();
            try {
                getContentResolver().takePersistableUriPermission(uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (Exception ignored) {}
            Set<String> s = new HashSet<>(
                prefs().getStringSet("learn_folders", new HashSet<>()));
            s.add(uri.toString());
            prefs().edit().putStringSet("learn_folders", s)
                .putBoolean("learn_files_enabled", true)
                .putString("learn_mode", "limited")
                .putBoolean("learn_mode_user_set", true).apply();
            toast("Folder granted. She can learn from it in the background.");
            build();
            return;
        }
        if (req == REQ_CAMERA && data.getExtras() != null) {
            Bitmap bmp = (Bitmap) data.getExtras().get("data");
            if (bmp == null) return;
            new Thread(() -> {
                try {
                    File ppm = new File(getCacheDir(), "qumi-see.ppm");
                    try (FileOutputStream os = new FileOutputStream(ppm)) {
                        os.write(("P6\n" + bmp.getWidth() + " " + bmp.getHeight() + "\n255\n")
                            .getBytes("UTF-8"));
                        for (int y = 0; y < bmp.getHeight(); y++)
                            for (int x = 0; x < bmp.getWidth(); x++) {
                                int px = bmp.getPixel(x, y);
                                os.write(new byte[]{(byte) Color.red(px),
                                    (byte) Color.green(px), (byte) Color.blue(px)});
                            }
                    }
                    toast("Qumi sees: " + QumiService.runQq(this, "see", ppm.getAbsolutePath()).trim());
                } catch (Exception e) { toast("Vision failed: " + e.getMessage()); }
            }).start();
            return;
        }
        if (data.getData() == null) return;
        Uri uri = data.getData();
        new Thread(() -> {
            try {
                if (req == REQ_EXPORT) {
                    File tmp = new File(getCacheDir(), "qumi.neurons");
                    if (tmp.exists()) tmp.delete();
                    String out = QumiService.runQq(this, "export", tmp.getAbsolutePath());
                    try (InputStream in = new FileInputStream(tmp);
                         OutputStream os = getContentResolver().openOutputStream(uri)) {
                        byte[] buf = new byte[8192]; int n;
                        while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                    }
                    toast("Exported her .neurons. " + out.trim());
                } else if (req == REQ_IMPORT) {
                    File tmp = new File(getCacheDir(), "import.neurons");
                    try (InputStream in = getContentResolver().openInputStream(uri);
                         OutputStream os = new FileOutputStream(tmp)) {
                        byte[] buf = new byte[8192]; int n;
                        while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                    }
                    toast("Imported. " + QumiService.runQq(this,
                        "import", tmp.getAbsolutePath(), "--force").trim()
                        + " Reopen chat to restart her server.");
                }
            } catch (Exception e) { toast("That did not work: " + e.getMessage()); }
        }).start();
    }
    private void toast(String m) {
        runOnUiThread(() -> Toast.makeText(this, m, Toast.LENGTH_LONG).show());
    }

    private String crashLogText() {
        StringBuilder sb = new StringBuilder();
        for (String name : new String[]{"crash.log", "qq-stderr.log", "recovery-report.txt"}) {
            File f = new File(QumiService.dataDir(this), name);
            if (!f.exists()) continue;
            try {
                String text = new String(read(f), "UTF-8");
                if (text.length() > 3000) text = "…" + text.substring(text.length() - 3000);
                sb.append("— ").append(name).append(" —\n").append(text).append("\n");
            } catch (Exception ignored) {}
        }
        return sb.length() == 0 ? "No crashes logged. She is healthy." : sb.toString();
    }
}

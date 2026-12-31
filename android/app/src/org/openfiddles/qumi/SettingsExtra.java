package org.openfiddles.qumi;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;

/** v0.8 Settings sections shared by the Java Settings screen (the
 *  Compose Settings screen mirrors these): server token options,
 *  CPU cores, bundled-tools choice, the new warned permission
 *  stubs with 10-warning ignore consent, and the deep-hidden
 *  ADB / wireless debugging / Shizuku pairing section.
 *
 *  Safety lines that never move: nothing here bypasses Android.
 *  Pairing codes are typed by the user into Android/Shizuku
 *  themselves; Qumi only shows instructions and opens the right
 *  system screens. Premium SMS is declared only, never sent. */
public final class SettingsExtra {
    private final Activity a;
    private final LinearLayout root;
    private final Runnable rebuild;
    private int versionTaps = 0;
    private boolean showToken = false;

    public SettingsExtra(Activity a, LinearLayout root, Runnable rebuild) {
        this.a = a; this.root = root; this.rebuild = rebuild;
    }

    private SharedPreferences prefs() { return QumiService.prefs(a); }
    private int dp(int v) {
        return A11yState.touchPx(v, a.getResources().getDisplayMetrics().density);
    }
    private void title(String s) {
        TextView t = new TextView(a); t.setText(s); t.setTextSize(22);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextColor(Appearance.text(a));
        t.setPadding(0, dp(24), 0, dp(8)); root.addView(t);
    }
    private void note(String s) {
        TextView t = new TextView(a); t.setText(s); t.setTextSize(14);
        t.setTextColor(Appearance.muted(a));
        t.setPadding(0, dp(4), 0, dp(8)); root.addView(t);
    }
    private Button btn(String s, Runnable r) {
        Button b = new Button(a); b.setText(s); b.setAllCaps(false);
        b.setContentDescription(s);
        b.setTextSize(16); // sp: grows with the phone font scale
        b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        b.setOnClickListener(v -> r.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(8), 0, dp(8)); b.setLayoutParams(lp);
        root.addView(b); return b;
    }
    private void toast(String m) { Toast.makeText(a, m, Toast.LENGTH_LONG).show(); }

    public void buildAll() {
        buildAssistant();
        buildTrain();
        buildEnvDashboard();
        buildToken();
        buildCpuAndTools();
        buildNewPermissions();
        buildHiddenAdb();
    }

    private EditText input(String hint) {
        EditText e = new EditText(a);
        e.setHint(hint);
        e.setTextColor(Appearance.text(a));
        root.addView(e);
        return e;
    }

    private Switch toggleRow(String label, String prefKey) {
        Switch sw = new Switch(a);
        sw.setText(label);
        sw.setChecked(prefs().getBoolean(prefKey, false));
        sw.setTextSize(16);
        sw.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        sw.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        sw.setOnCheckedChangeListener((v, checked) ->
                prefs().edit().putBoolean(prefKey, checked).apply());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(6), 0, dp(6)); sw.setLayoutParams(lp);
        root.addView(sw);
        return sw;
    }

    // ---- assistant actions: stream, bubble, reminders, reads ----
    private void buildAssistant() {
        title("Assistant actions");
        note("Real actions, each gated by Android's grant + your opt-in. "
                + "Off by default. Qumi never bypasses a denial.");

        note("Screen streaming (H.264): " + (ScreenStreamService.isRunning()
                ? "RUNNING — " + ScreenStreamService.streamUrl(a)
                : "off. Android asks consent every session; default is "
                  + "this-phone-only, LAN needs the toggle + token."));
        if (!ScreenStreamService.lastError().isEmpty())
            note(ScreenStreamService.lastError());
        btn(ScreenStreamService.isRunning() ? "Stop screen streaming"
                : "Start screen streaming (Android consent)", () -> {
            if (ScreenStreamService.isRunning()) {
                ScreenStreamService.stop(a);
                toast("Streaming stopped");
                rebuild.run();
                return;
            }
            warnThen("Screen streaming",
                    "Android will ask to share your screen. Qumi encodes it "
                    + "as H.264 and serves it at " + ScreenStreamService.streamUrl(a)
                    + " — play it with ffplay/VLC. Stop anytime from the "
                    + "notification. Nothing is recorded to disk.",
                    () -> {
                        try {
                            android.media.projection.MediaProjectionManager mpm =
                                    a.getSystemService(android.media.projection.MediaProjectionManager.class);
                            a.startActivityForResult(mpm.createScreenCaptureIntent(), 71);
                        } catch (Exception e) {
                            toast("Screen streaming unavailable: " + e.getMessage());
                        }
                    });
        });
        toggleRow("Stream to LAN too (token required, trusted Wi-Fi only)", "stream_lan");
        btn("Copy stream URL", () -> {
            ClipboardManager cm = a.getSystemService(ClipboardManager.class);
            if (cm != null) cm.setPrimaryClip(ClipData.newPlainText(
                    "Qumi stream", ScreenStreamService.streamUrl(a)));
            toast("Stream URL copied (contains its token — treat like a password)");
        });

        note("Floating bubble: " + (BubbleService.isRunning() ? "floating"
                : BubbleService.canDraw(a) ? "allowed, not floating"
                : "draw-over-apps not granted"));
        btn(BubbleService.isRunning() ? "Hide floating bubble" : "Show floating bubble",
                () -> {
            if (BubbleService.isRunning()) {
                BubbleService.stop(a); rebuild.run(); return;
            }
            if (!BubbleService.canDraw(a)) {
                warnThen("Draw over other apps",
                        "Android will open special-access Settings. The bubble "
                        + "only opens Qumi; it reads/captures nothing. Unofficial "
                        + "builds could abuse overlay — official build only.",
                        () -> {
                            try {
                                a.startActivity(new Intent(
                                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                                        Uri.parse("package:" + a.getPackageName())));
                            } catch (Exception e) { toast("Overlay settings unavailable"); }
                        });
                return;
            }
            BubbleService.start(a);
            toast("Qumi is floating. Tap her to talk, long-press to hide.");
            rebuild.run();
        });

        title("Reminders & alarms");
        note("Exact alarms: " + (AssistantActions.canExactAlarm(a)
                ? "granted — reminders fire on the minute."
                : "not granted — reminders fire approximately (grant in "
                  + "More permissions below for exact)."));
        EditText label = input("Reminder label (e.g. drink water)");
        EditText minutes = input("In how many minutes? (e.g. 30)");
        minutes.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        btn("Set reminder", () -> {
            try {
                long mins = Long.parseLong(minutes.getText().toString().trim());
                String text = label.getText().toString().trim();
                toast(AssistantActions.scheduleReminder(a,
                        System.currentTimeMillis() + mins * 60_000,
                        text.isEmpty() ? "Reminder" : text));
                rebuild.run();
            } catch (Exception e) { toast("Minutes must be a number"); }
        });
        for (AssistantActions.Reminder r : AssistantActions.reminders(a)) {
            btn("Cancel: " + r.label + " · " + new java.util.Date(r.atMillis)
                    + (r.exact ? " (exact)" : " (approx)"),
                    () -> { toast(AssistantActions.cancelReminder(a, r.id)); rebuild.run(); });
        }

        title("Read-only assistant reads (opt-in)");
        note("Each read needs BOTH its toggle here and Android's grant "
                + "(Sensitive permissions in full Settings). Read-only: "
                + "Qumi never sends SMS, and never premium SMS.");
        toggleRow("Assistant may read SMS (read-only)", "assistant_read_sms");
        btn("Show recent texts", () -> showText("Recent texts",
                AssistantActions.smsSummary(a, 10)));
        toggleRow("Assistant may read call log (read-only)", "assistant_read_calls");
        btn("Show recent calls", () -> showText("Recent calls",
                AssistantActions.callLogSummary(a, 10)));
        toggleRow("Assistant may read active notifications", "assistant_read_notifications");
        btn("Show active notifications", () -> showText("Notifications",
                QumiNotificationListener.activeSummary(a, 10)));
        toggleRow("Learn from screen TEXT (accessibility, queued asleep/forced)",
                "perm_learn_screen_text");
        note("Screen text is the spyware-shaped one: only with accessibility "
                + "enabled in Android Settings AND this toggle. Password fields "
                + "are skipped, text is capped/throttled, training only asleep/forced.");
        btn("Where am I? (one location fix, tap-only)", () ->
                AssistantActions.locationOnce(a, text -> a.runOnUiThread(() ->
                        showText("Location", text))));
        if (AssistantActions.termuxInstalled(a)) {
            EditText cmd = input("Termux command (you type it, visible session)");
            btn("Run in Termux", () ->
                    showText("Termux", AssistantActions.runInTermux(a,
                            cmd.getText().toString())));
        } else {
            note("Termux is not installed, so run-commands are not offered.");
        }
    }

    private void showText(String title, String body) {
        new AlertDialog.Builder(a).setTitle(title).setMessage(body)
                .setPositiveButton("OK", null).show();
    }

    // ---- Train A / B / C ----
    private void buildTrain() {
        title("Train her");
        note("A: corpus text · B: user:/qumi: expected pairs · "
                + "C: scrape one page you explicitly agree to. "
                + "Epochs 1-20. Progress + cancel below; she has caps "
                + "and session budgets, she does not suffer.");
        EditText epochs = input("Epochs (1-20, default 1)");
        epochs.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        EditText textA = input("A: paste corpus text (sentences she learns from)");
        textA.setMinLines(3);
        btn("Train A (corpus)", () -> trainAsync("A", () ->
                QumiApi.trainReport(QumiApi.trainA(a,
                        textA.getText().toString(), epochsOf(epochs)))));
        EditText textB = input("B: user: hi\nqumi: hello friend (one pair per 2 lines)");
        textB.setMinLines(3);
        btn("Train B (pairs)", () -> trainAsync("B", () ->
                QumiApi.trainReport(QumiApi.trainB(a,
                        textB.getText().toString(), epochsOf(epochs)))));
        EditText urlC = input("C: https:// page to scrape + train");
        btn("Train C (scrape, consent first)", () -> {
            String url = urlC.getText().toString().trim();
            new AlertDialog.Builder(a).setTitle("Scrape this exact page?")
                    .setMessage("Qumi will fetch " + url + " and learn from its "
                            + "text. Only agree for pages you have the right to "
                            + "use. This consent is for this one page, this once.")
                    .setPositiveButton("I agree, scrape it", (d, w) ->
                            trainAsync("C", () -> QumiApi.trainReport(
                                    QumiApi.trainC(a, url, true))))
                    .setNegativeButton("Cancel", null).show();
        });
        btn("Training status", () -> trainAsync("status", () ->
                QumiApi.trainReport(QumiApi.trainStatus(a))));
        btn("Cancel training", () -> trainAsync("cancel", () ->
                QumiApi.trainReport(QumiApi.trainCancel(a))));
    }

    private int epochsOf(EditText e) {
        try { return Integer.parseInt(e.getText().toString().trim()); }
        catch (Exception ex) { return 1; }
    }

    private interface TrainCall { String run() throws Exception; }

    private void trainAsync(String which, TrainCall call) {
        toast("Training " + which + "…");
        new Thread(() -> {
            String out;
            try { out = call.run(); }
            catch (Exception e) { out = "Train " + which + " failed: " + e.getMessage(); }
            String msg = out;
            a.runOnUiThread(() -> showText("Train " + which, msg));
        }).start();
    }

    // ---- libqq-env + bundled dashboard ----
    private void buildEnvDashboard() {
        title("Tiny Linux env (libqq-env)");
        note(EnvInstaller.statusText(a));
        note("Source (official mirror only): " + EnvInstaller.downloadUrl()
                + " — SHA-256 checked against Alpine's published checksum "
                + "before unpacking; unpack rejects path traversal, symlinks, "
                + "and device nodes. Not bundled, off by default, files only.");
        EditText pin = input("Optional pinned SHA-256 (blank = Alpine's published)");
        btn(EnvInstaller.installed(a) ? "Reinstall tiny Linux env" : "Download tiny Linux env",
                () -> new AlertDialog.Builder(a)
                        .setTitle("Download tiny Linux env?")
                        .setMessage("Downloads ~3-4 MB from dl-cdn.alpinelinux.org, "
                                + "verifies SHA-256, unpacks into app storage. "
                                + "Qumi does not execute it yet.")
                        .setPositiveButton("Download + verify", (d, w) -> {
                            toast("Downloading env…");
                            new Thread(() -> {
                                String out;
                                try {
                                    out = EnvInstaller.install(a,
                                            pin.getText().toString(),
                                            (stage, done, total) -> {});
                                } catch (Exception e) {
                                    out = "Env install failed: " + e.getMessage();
                                }
                                String msg = out;
                                a.runOnUiThread(() -> { showText("Tiny Linux env", msg); rebuild.run(); });
                            }).start();
                        })
                        .setNegativeButton("Cancel", null).show());
        if (EnvInstaller.installed(a))
            btn("Delete tiny Linux env", () -> { toast(EnvInstaller.remove(a)); rebuild.run(); });

        title("Standalone dashboard");
        note(DashboardRunner.statusText(a));
        if (DashboardRunner.bundled(a)) {
            btn(DashboardRunner.isRunning() ? "Stop dashboard" : "Start dashboard", () -> {
                if (DashboardRunner.isRunning()) toast(DashboardRunner.stop());
                else new Thread(() -> {
                    String out = DashboardRunner.start(a);
                    a.runOnUiThread(() -> { showText("Dashboard", out); rebuild.run(); });
                }).start();
                rebuild.run();
            });
            btn("Copy dashboard URL", () -> {
                ClipboardManager cm = a.getSystemService(ClipboardManager.class);
                if (cm != null) cm.setPrimaryClip(ClipData.newPlainText(
                        "Qumi dashboard", DashboardRunner.url(a)));
                toast("Dashboard URL copied");
            });
        }
        note("Session restore: " + new ChatStore(a).restoreReport());
    }

    // ---- server token: show / rotate / off (with warnings) ----
    private void buildToken() {
        SharedPreferences p = prefs();
        title("Server token (LAN dashboard)");
        boolean lan = p.getBoolean("lan_enabled", true);
        String tok = QumiServer.token(a);
        note(lan
            ? "Anyone on your Wi-Fi who has this token can talk to Qumi "
              + "and open her dashboard. Treat it like a password. "
              + "Plain HTTP, trusted network only."
            : "LAN is OFF: her server is on this phone only and there "
              + "is no token. Turning LAN on creates a fresh token.");
        if (lan) {
            note("Token: " + (tok.isEmpty() ? "(created when her server starts)"
                    : showToken ? tok : "••••••••" + tok.substring(Math.max(0, tok.length() - 4))));
            btn(showToken ? "Hide token" : "Show token", () -> { showToken = !showToken; rebuild.run(); });
            btn("Copy token", () -> {
                ClipboardManager cm = a.getSystemService(ClipboardManager.class);
                if (cm != null) cm.setPrimaryClip(ClipData.newPlainText("Qumi token", tok));
                toast("Token copied — paste it only where you trust");
            });
            btn("Rotate token now (restart her server)", () ->
                new AlertDialog.Builder(a)
                    .setTitle("Rotate token?")
                    .setMessage("Her server restarts and makes a brand-new token. "
                        + "Every old dashboard link stops working immediately. "
                        + "Her brain/memory is not touched.")
                    .setPositiveButton("Rotate", (d, w) -> {
                        p.edit().putBoolean("server_restart_requested", true)
                                .putString("lan_token", "").apply();
                        toast("Token will rotate when you go back to chat");
                    })
                    .setNegativeButton("Cancel", null).show());
            btn("Turn LAN + token OFF (phone only)", () ->
                new AlertDialog.Builder(a)
                    .setTitle("Turn LAN off?")
                    .setMessage("Warning: the dashboard on your other devices "
                        + "will stop working. Qumi keeps working on this phone. "
                        + "There is no safe 'LAN without a token' mode — without "
                        + "a token, anyone on your Wi-Fi could talk to her, so "
                        + "Qumi refuses to offer that.")
                    .setPositiveButton("Turn LAN off", (d, w) -> {
                        p.edit().putBoolean("lan_enabled", false)
                                .putBoolean("server_restart_requested", true).apply();
                        rebuild.run();
                    })
                    .setNegativeButton("Keep LAN on", null).show());
        } else {
            btn("Turn LAN on (creates a token)", () ->
                new AlertDialog.Builder(a)
                    .setTitle("Turn LAN on?")
                    .setMessage("Her server will listen on your Wi-Fi with a "
                        + "random token. Anyone with the token can talk to her. "
                        + "Trusted network only.")
                    .setPositiveButton("Turn LAN on", (d, w) -> {
                        p.edit().putBoolean("lan_enabled", true)
                                .putBoolean("server_restart_requested", true).apply();
                        rebuild.run();
                    })
                    .setNegativeButton("Cancel", null).show());
        }
    }

    // ---- CPU cores + bundled tools choice ----
    private void buildCpuAndTools() {
        SharedPreferences p = prefs();
        title("Performance & tools");
        int cores = Runtime.getRuntime().availableProcessors();
        int chosen = p.getInt("cpu_cores", 0);
        note("This phone reports " + cores + " CPU cores. Qumi uses "
                + (chosen == 0 ? "all of them" : chosen + " of them")
                + ". Fewer cores = cooler/slower; more = faster/hotter. "
                + "Applies next server start (QQ_CPU_CORES env for qq).");
        for (int n : new int[]{0, 1, 2, 4, 8}) {
            if (n > cores) continue;
            btn("CPU cores: " + (n == 0 ? "all (" + cores + ")" : n)
                    + (chosen == n ? " (current)" : ""), () -> {
                p.edit().putInt("cpu_cores", n)
                        .putBoolean("server_restart_requested", true).apply();
                rebuild.run();
            });
        }
        boolean termux = installed("com.termux");
        String tools = p.getString("tools_mode", termux ? "termux" : "none");
        note("Extra tools (ffmpeg / browser / node) for future skills. "
                + "Honest state: they are NOT bundled inside this APK yet "
                + "(that would add hundreds of MB). Choose where Qumi "
                + "should look when a skill needs them:");
        btn("Tools: bundled with Qumi (not in this APK yet — download later)"
                + ("bundled".equals(tools) ? " (current)" : ""), () -> {
            p.edit().putString("tools_mode", "bundled").apply(); rebuild.run();
            toast("Bundled tools are not in this build yet — nothing was downloaded");
        });
        btn("Tools: use Termux " + (termux ? "(installed ✓)" : "(not installed)")
                + ("termux".equals(tools) ? " (current)" : ""), () -> {
            p.edit().putString("tools_mode", "termux").apply(); rebuild.run();
            if (!termux) toast("Termux is not installed — install it from F-Droid, "
                    + "then pkg install ffmpeg nodejs");
        });
        btn("Tools: none" + ("none".equals(tools) ? " (current)" : ""), () -> {
            p.edit().putString("tools_mode", "none").apply(); rebuild.run();
        });
        if (termux) note("Termux detected. In Termux: pkg install ffmpeg nodejs. "
                + "Qumi still needs the Termux RUN_COMMAND permission above "
                + "before she can ask Termux to run anything.");
    }

    private boolean installed(String pkg) {
        try { a.getPackageManager().getPackageInfo(pkg, 0); return true; }
        catch (Exception e) { return false; }
    }

    // ---- new permissions: warned stubs + ignore consent ----
    private void buildNewPermissions() {
        title("More permissions — off by default, warned stubs");
        note("Qumi is an assistant, almost all-in-one — so each "
                + "permission exists for a named assistant feature "
                + "(shown under it), off by default and warned. "
                + "Denied = that feature off, Qumi still works. "
                + "Pointless ones (premium SMS, VR) were cut.");
        for (PermissionCatalog.Spec s : PermissionCatalog.specs()) {
            boolean granted = PermissionCatalog.granted(a, s);
            boolean locked = PermissionCatalog.ignoreLocked(a, s.id);
            btn(s.label + ": " + (granted ? "ON (Android granted)"
                    : "off") + (s.ageGatedTeenPlus ? " · teen+" : "")
                    + (locked ? " · warnings ignored (locked)" : ""), () -> {
                if (locked) { requestPermission(s); return; }
                warnThen(s.label, s.why, () -> requestPermission(s));
            });
            note("  For: " + s.assistantFeature);
            if (!locked) {
                btn("  Ignore warnings for " + s.label + "…", () -> ignoreFlow(s, 1));
            } else {
                note("  Warnings for " + s.label + " are locked-ignored. "
                        + (granted ? "Android granted it, so the feature may run."
                                   : "Android has NOT granted it, so the feature "
                                     + "is still OFF. Ignore never bypasses Android."));
            }
        }
    }

    private void warnThen(String title, String warning, Runnable go) {
        new AlertDialog.Builder(a).setTitle(title).setMessage(warning
                + "\n\nOnly enable this in the official OpenFiddles build. "
                + "Unofficial versions could be spies — your choice, your "
                + "responsibility. Turning it off in Android stops it.")
                .setPositiveButton("I understand, continue", (d, w) -> go.run())
                .setNegativeButton("Cancel", null).show();
    }

    private void requestPermission(PermissionCatalog.Spec s) {
        if ("screen_stream".equals(s.id)) {
            // MediaProjection: Android's own per-session consent.
            // Capture can never start without this dialog; the
            // result starts ScreenStreamService (H.264 encoder).
            try {
                android.media.projection.MediaProjectionManager mpm =
                        a.getSystemService(android.media.projection.MediaProjectionManager.class);
                a.startActivityForResult(mpm.createScreenCaptureIntent(), 71);
                toast("Android will ask to share your screen. "
                        + "Streaming starts only if you allow it.");
            } catch (Exception e) {
                toast("Screen streaming unavailable: " + e.getMessage());
            }
            return;
        }
        Intent i = PermissionCatalog.requestIntent(a, s);
        if (i != null) {
            try { a.startActivity(i); }
            catch (Exception e) { toast("That system screen is not available on this Android"); }
            return;
        }
        if (s.permission != null) {
            if (Build.VERSION.SDK_INT >= 23)
                a.requestPermissions(new String[]{s.permission}, 70);
            return;
        }
        toast(s.label + " is a declared stub in this build — nothing to grant yet");
    }

    /** Ten escalating dialogs; only the tenth locks ignore-enabled. */
    private void ignoreFlow(PermissionCatalog.Spec s, int step) {
        new AlertDialog.Builder(a)
                .setTitle("Ignore warnings — " + s.label)
                .setMessage(PermissionCatalog.escalatingWarning(s, step))
                .setPositiveButton(step >= PermissionCatalog.IGNORE_WARNINGS
                        ? "I understand — lock it" : "Continue (" + step + "/10)",
                        (d, w) -> {
                            boolean locked = PermissionCatalog
                                    .confirmIgnoreWarning(a, s.id);
                            if (locked) {
                                toast(PermissionCatalog.granted(a, s)
                                    ? "Warnings locked-ignored; Android granted "
                                      + s.label + ", feature may run"
                                    : "Warnings locked-ignored, but Android has "
                                      + "not granted " + s.label
                                      + " — feature stays OFF");
                                rebuild.run();
                            } else {
                                ignoreFlow(s, step + 1);
                            }
                        })
                .setNegativeButton("Stop — keep warnings", null)
                .show();
    }

    // ---- deep-hidden ADB / wireless / Shizuku ----
    private void buildHiddenAdb() {
        boolean revealed = prefs().getBoolean("adb_section_revealed", false)
                || versionTaps >= 7;
        title("About this build");
        btn("Qumi 1.0.0 RC · native Material 3 · tap 7 times for developer pairing",
                () -> {
                    versionTaps++;
                    if (versionTaps >= 7) {
                        prefs().edit().putBoolean("adb_section_revealed", true).apply();
                        toast("Developer pairing section unlocked below");
                    }
                    rebuild.run();
                });
        if (!revealed) return;
        title("Developer pairing (ADB / Shizuku) — hidden on purpose");
        note("This is for Alyshia/developers only. Qumi never bypasses "
                + "Android security: pairing happens in Android's own "
                + "Wireless debugging screen or in Shizuku, with a code "
                + "YOU type there. Qumi cannot pair itself, grant itself "
                + "permissions, or run shell commands from this screen. "
                + "Anyone who pairs a device can control this phone — "
                + "only pair computers you own.");
        note(DeepMenu.statusText(a));
        note(DeepMenu.pairingInstructions());
        btn("Open Developer options", () -> openSettings(
                Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS));
        btn("Open Wireless debugging settings", () -> {
            // No public constant; this action exists on Android 11+.
            Intent i = new Intent("android.settings.WIRELESS_DEBUGGING_SETTINGS");
            try { a.startActivity(i); }
            catch (Exception e) { openSettings(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS); }
        });
        boolean shizuku = DeepMenu.shizukuInstalled(a);
        if (shizuku) {
            btn("Open Shizuku (pair there)", () -> {
                Intent i = a.getPackageManager()
                        .getLaunchIntentForPackage("moe.shizuku.privileged.api");
                if (i != null) a.startActivity(i);
                else toast("Could not open Shizuku");
            });
        }
        EditText code = new EditText(a);
        code.setHint("Pairing code shown by Android (for your notes only)");
        code.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        root.addView(code);
        btn("Save pairing code note (stays on this phone, never sent)", () -> {
            String v = code.getText().toString().trim();
            if (v.length() < 6) { toast("Pairing codes are 6 digits"); return; }
            // Stored masked-length only in UI; value kept in private
            // prefs for the user's own reference, never transmitted.
            prefs().edit().putString("adb_pairing_code_note", v).apply();
            toast("Saved locally. Type this code into Android/adb yourself — "
                    + "Qumi does not use it to bypass pairing.");
            code.setText("");
        });
        String saved = prefs().getString("adb_pairing_code_note", "");
        if (saved != null && !saved.isEmpty())
            note("A pairing code note is saved on this phone ("
                    + saved.length() + " digits, hidden). Codes expire "
                    + "quickly; Android shows a fresh one each time.");
        btn("Hide this section again", () -> {
            prefs().edit().putBoolean("adb_section_revealed", false)
                    .remove("adb_pairing_code_note").apply();
            versionTaps = 0;
            rebuild.run();
        });
    }

    private void openSettings(String action) {
        try { a.startActivity(new Intent(action)); }
        catch (Exception e) {
            try { a.startActivity(new Intent(Settings.ACTION_SETTINGS)); }
            catch (Exception ignored) { toast("Settings unavailable"); }
        }
    }
}

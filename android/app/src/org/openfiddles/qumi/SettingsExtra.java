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
    private void title(String s) {
        TextView t = new TextView(a); t.setText(s); t.setTextSize(22);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextColor(Appearance.text(a));
        t.setPadding(0, 40, 0, 10); root.addView(t);
    }
    private void note(String s) {
        TextView t = new TextView(a); t.setText(s); t.setTextSize(14);
        t.setTextColor(Appearance.muted(a));
        t.setPadding(0, 4, 0, 12); root.addView(t);
    }
    private Button btn(String s, Runnable r) {
        Button b = new Button(a); b.setText(s); b.setAllCaps(false);
        b.setMinHeight(110); b.setOnClickListener(v -> r.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, 6, 0, 6); b.setLayoutParams(lp);
        root.addView(b); return b;
    }
    private void toast(String m) { Toast.makeText(a, m, Toast.LENGTH_LONG).show(); }

    public void buildAll() {
        buildToken();
        buildCpuAndTools();
        buildNewPermissions();
        buildHiddenAdb();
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
            // No permission to grant in advance; capture can never
            // start without this dialog, and this build captures
            // no frames yet (encoder not built) — consent only.
            try {
                android.media.projection.MediaProjectionManager mpm =
                        a.getSystemService(android.media.projection.MediaProjectionManager.class);
                a.startActivityForResult(mpm.createScreenCaptureIntent(), 71);
                toast("Android will ask to share your screen. "
                        + "Streaming encoder is not built yet — "
                        + "no frames are captured or sent in this build.");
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
        btn("Qumi 0.8.0 · native Material 3 · tap 7 times for developer pairing",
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
        note("Wireless debugging pairing, step by step:\n"
                + "1. Open Developer options (button below). If it is not "
                + "there: Settings > About phone > tap Build number 7 times.\n"
                + "2. Turn on Wireless debugging.\n"
                + "3. Tap 'Pair device with pairing code' — Android shows "
                + "an IP:port and a 6-digit code.\n"
                + "4. On your computer: adb pair <ip:port> and type the code.\n"
                + "5. Then: adb connect <ip:port from the main Wireless "
                + "debugging screen>.");
        btn("Open Developer options", () -> openSettings(
                Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS));
        btn("Open Wireless debugging settings", () -> {
            // No public constant; this action exists on Android 11+.
            Intent i = new Intent("android.settings.WIRELESS_DEBUGGING_SETTINGS");
            try { a.startActivity(i); }
            catch (Exception e) { openSettings(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS); }
        });
        boolean shizuku = installed("moe.shizuku.privileged.api");
        note("Shizuku " + (shizuku ? "is installed." : "is not installed.")
                + " Shizuku lets apps use system APIs with your permission, "
                + "started via wireless debugging pairing inside Shizuku "
                + "itself. Qumi does not bundle or start Shizuku.");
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

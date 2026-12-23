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
import android.widget.*;
import java.io.*;
import java.net.*;
import java.util.*;

/** Separate Settings screen so chat stays clean. Every permission is
 *  explained, requested only on tap, denied = feature off. */
public class SettingsActivity extends Activity {
    private LinearLayout root;
    private TextView status;
    private static final int REQ_FOLDER = 20, REQ_EXPORT = 21, REQ_IMPORT = 22, REQ_CAMERA = 23;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        ScrollView scroll = new ScrollView(this);
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(48, 48, 48, 64);
        root.setBackgroundColor(0xFFFFF7F0);
        scroll.addView(root);
        setContentView(scroll);
        build();
    }
    @Override protected void onResume() { super.onResume(); build(); }

    private TextView title(String s) {
        TextView t = new TextView(this); t.setText(s); t.setTextSize(26);
        t.setTypeface(Typeface.DEFAULT_BOLD); t.setTextColor(0xFF1D2B3A);
        t.setPadding(0, 36, 0, 12); root.addView(t); return t;
    }
    private TextView note(String s) {
        TextView t = new TextView(this); t.setText(s); t.setTextSize(14);
        t.setTextColor(0xFF5F7488); t.setPadding(0, 4, 0, 12); root.addView(t); return t;
    }
    private Button btn(String s, Runnable r) {
        Button b = new Button(this); b.setText(s); b.setAllCaps(false);
        b.setMinHeight(120); b.setOnClickListener(v -> r.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, 6, 0, 6); b.setLayoutParams(lp); root.addView(b); return b;
    }
    private Switch toggle(String s, boolean on, java.util.function.Consumer<Boolean> r) {
        Switch sw = new Switch(this); sw.setText(s); sw.setChecked(on);
        sw.setTextSize(16); sw.setMinHeight(120);
        sw.setOnCheckedChangeListener((v, checked) -> r.accept(checked));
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
        title("Qumi Settings");
        status = note("");
        SharedPreferences p = prefs();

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
        String mode = p.getString("learn_mode", "limited");
        note("Mode: " + mode + ("all".equals(mode)
            ? " — whole storage text files. Note: All Files Access is restricted "
              + "on the Play Store; sideloading Qumi is fine."
            : " — only folders you pick (limited access)."));
        btn("Use Limited access (picked folders)", () -> {
            p.edit().putString("learn_mode", "limited").apply(); build();
        });
        btn("Pick a folder for her to learn from", () -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
            startActivityForResult(i, REQ_FOLDER);
        });
        Set<String> folders = p.getStringSet("learn_folders", new HashSet<>());
        for (String f : folders) {
            btn("Remove folder: " + Uri.decode(f), () -> {
                Set<String> s = new HashSet<>(p.getStringSet("learn_folders", new HashSet<>()));
                s.remove(f);
                try { getContentResolver().releasePersistableUriPermission(
                    Uri.parse(f), Intent.FLAG_GRANT_READ_URI_PERMISSION); } catch (Exception ignored) {}
                p.edit().putStringSet("learn_folders", s).apply(); build();
            });
        }
        btn("Use All access (whole storage)", () -> {
            p.edit().putString("learn_mode", "all").apply();
            if (Build.VERSION.SDK_INT >= 30 && !Environment.isExternalStorageManager()) {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                        Uri.parse("package:" + getPackageName())));
                } catch (Exception e) {
                    startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                }
            }
            build();
        });
        note("All access granted: " + (Build.VERSION.SDK_INT >= 30
            && Environment.isExternalStorageManager()));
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

        title("About");
        note("Qumi 0.6.0 · self-human-model · Rust brain on this phone only\n"
            + birthdayText());
        btn("Back to chat", this::finish);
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
                .putString("learn_mode", "limited").apply();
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
}

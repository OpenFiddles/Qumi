package org.openfiddles.qumi;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;
import android.Manifest;
import android.app.AlertDialog;
import android.app.AppOpsManager;
import android.content.pm.PackageManager;


import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Qumi Android shell. The brain is the bundled Rust `qq` binary
 * (lib/arm64-v8a/libqq.so, the executable-in-jniLibs trick so Android
 * extracts it executable). This activity starts `qq serve` on localhost
 * with her data in app-private storage, then shows her own chat website
 * in a WebView. No cloud, no account: she lives on this phone.
 */
public class MainActivity extends Activity {
    private static final int PORT = 7777;
    private static final int REQ_EXPORT = 1;
    private static final int REQ_IMPORT = 2;

    private WebView web;
    private TextView status;
    private LinearLayout splash;
    private ValueCallback<Uri[]> fileCallback;
    private static final int REQ_FILE = 3;
    private volatile boolean serverUp = false;
    private Process qqProcess;
    private File dataDir;
    private File qqBin;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        dataDir = new File(getFilesDir(), "qumi");
        if (!dataDir.exists()) dataDir.mkdirs();
        qqBin = new File(getApplicationInfo().nativeLibraryDir, "libqq.so");

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xFFDFF2FE);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(36, 18, 24, 10);
        // Android 16 edge-to-edge: pad for status/nav bars ourselves.
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            int top, bottom;
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                top = bars.top; bottom = bars.bottom;
            } else {
                top = insets.getSystemWindowInsetTop();
                bottom = insets.getSystemWindowInsetBottom();
            }
            bar.setPadding(36, 18 + top, 24, 10);
            root.setPadding(0, 0, 0, bottom);
            return insets;
        });

        TextView title = new TextView(this);
        title.setText("Qumi");
        title.setTextColor(0xFF1D2B3A);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextSize(24);
        bar.addView(title, new LinearLayout.LayoutParams(0,
                LinearLayout.LayoutParams.WRAP_CONTENT, 1f));

        Button gearBtn = new Button(this);
        gearBtn.setText("Settings");
        stylePill(gearBtn, Color.WHITE, 0xFF1D2B3A);
        gearBtn.setOnClickListener(v ->
            startActivity(new Intent(this, SettingsActivity.class)));
        bar.addView(gearBtn);
        root.addView(bar);

        status = new TextView(this);
        status.setText("Waking Qumi up...");
        status.setTextColor(0xFF5F7488);
        status.setPadding(36, 0, 36, 8);
        root.addView(status);

        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(false);
        s.setTextZoom(100);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        s.setSupportZoom(false);
        if (Build.VERSION.SDK_INT >= 29) s.setForceDark(WebSettings.FORCE_DARK_OFF);
        web.setLayerType(View.LAYER_TYPE_HARDWARE, null);
        web.setBackgroundColor(0xFFDFF2FE);
        web.setWebViewClient(new WebViewClient());
        web.addJavascriptInterface(new Object() {
            @android.webkit.JavascriptInterface
            public void openSettings() {
                runOnUiThread(() -> startActivity(
                    new Intent(MainActivity.this, SettingsActivity.class)));
            }
            @android.webkit.JavascriptInterface
            public void startMic() {
                runOnUiThread(() -> {
                    if (checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                            != PackageManager.PERMISSION_GRANTED) {
                        requestPermissions(
                            new String[]{Manifest.permission.RECORD_AUDIO}, 40);
                        return;
                    }
                    Intent i = new Intent(
                        android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
                    i.putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                        android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
                    try { startActivityForResult(i, 41); }
                    catch (Exception e) { toast("Speech input unavailable: " + e.getMessage()); }
                });
            }
        }, "QumiNative");
        web.setWebChromeClient(new WebChromeClient() {
            // GUI training file upload must work in WebView.
            @Override
            public boolean onShowFileChooser(WebView view,
                    ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (fileCallback != null) fileCallback.onReceiveValue(null);
                fileCallback = callback;
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                i.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{
                        "text/*", "application/json", "application/octet-stream"});
                try {
                    startActivityForResult(i, REQ_FILE);
                    return true;
                } catch (Exception e) {
                    fileCallback = null;
                    return false;
                }
            }
        });
        root.addView(web, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));

        // Splash/loading overlay until qq serve actually responds.
        splash = new LinearLayout(this);
        splash.setOrientation(LinearLayout.VERTICAL);
        splash.setGravity(Gravity.CENTER);
        GradientDrawable bg = new GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{0xFFDFF2FE, 0xFFFFF7F0});
        splash.setBackground(bg);
        TextView big = new TextView(this);
        big.setText("Qumi.");
        big.setTextSize(44);
        big.setTypeface(Typeface.DEFAULT_BOLD);
        big.setTextColor(0xFF1D2B3A);
        big.setGravity(Gravity.CENTER);
        splash.addView(big);
        TextView sub = new TextView(this);
        sub.setText("waking her up…");
        sub.setTextColor(0xFF5F7488);
        sub.setGravity(Gravity.CENTER);
        splash.addView(sub);
        android.widget.FrameLayout frame = new android.widget.FrameLayout(this);
        frame.addView(root);
        frame.addView(splash, new android.widget.FrameLayout.LayoutParams(
                android.widget.FrameLayout.LayoutParams.MATCH_PARENT,
                android.widget.FrameLayout.LayoutParams.MATCH_PARENT));
        setContentView(frame);
        registerPredictiveBack();
        startQumi();
        watchServer();
        writeDeviceStats();
        new Thread(() -> { while (!isFinishing()) {
            try { Thread.sleep(60000); } catch (InterruptedException e) { return; }
            writeDeviceStats();
        }}).start();
        // Foreground service keeps her server alive; notification explains.
        try {
            Intent svc = new Intent(this, QumiService.class);
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(svc);
            else startService(svc);
        } catch (Exception ignored) {}
    }

    private void startQumi() {
        new Thread(() -> {
            try {
                if (!new File(dataDir, ".qumi").exists()) {
                    runQq("setup");
                }
                ProcessBuilder pb = new ProcessBuilder(
                        qqBin.getAbsolutePath(), "serve",
                        "--port", String.valueOf(PORT),
                        "--data-dir", dataDir.getAbsolutePath());
                pb.environment().put("QQ_DEVICE_STATS",
                        new File(dataDir, "device.json").getAbsolutePath());
                pb.redirectErrorStream(true);
                pb.directory(dataDir);
                qqProcess = pb.start();
                // Drain output so her pipe never blocks.
                new Thread(() -> {
                    try {
                        byte[] buf = new byte[4096];
                        InputStream in = qqProcess.getInputStream();
                        while (in.read(buf) != -1) { /* discard */ }
                    } catch (IOException ignored) {}
                }).start();

                for (int i = 0; i < 50; i++) {
                    if (ping()) {
                        runOnUiThread(() -> {
                            status.setText("Qumi is awake, on this phone only.");
                            serverUp = true;
                            if (splash != null) splash.setVisibility(View.GONE);
                            web.loadUrl("http://127.0.0.1:" + PORT + "/");
                        });
                        return;
                    }
                    Thread.sleep(200);
                }
                runOnUiThread(() -> status.setText(
                        "Qumi did not wake up. Her binary: " + qqBin.getAbsolutePath()));
            } catch (Exception e) {
                runOnUiThread(() -> status.setText("Could not start Qumi: " + e.getMessage()));
            }
        }).start();
    }

    private boolean ping() {
        try {
            HttpURLConnection c = (HttpURLConnection)
                    new URL("http://127.0.0.1:" + PORT + "/").openConnection();
            c.setConnectTimeout(500);
            c.setReadTimeout(500);
            return c.getResponseCode() == 200;
        } catch (Exception e) {
            return false;
        }
    }

    private String runQq(String... args) throws IOException, InterruptedException {
        String[] cmd = new String[args.length + 3];
        cmd[0] = qqBin.getAbsolutePath();
        System.arraycopy(args, 0, cmd, 1, args.length);
        cmd[cmd.length - 2] = "--data-dir";
        cmd[cmd.length - 1] = dataDir.getAbsolutePath();
        Process p = new ProcessBuilder(cmd).redirectErrorStream(true).start();
        String out = new String(readAll(p.getInputStream()), "UTF-8");
        p.waitFor();
        return out;
    }

    private static byte[] readAll(InputStream in) throws IOException {
        java.io.ByteArrayOutputStream bos = new java.io.ByteArrayOutputStream();
        byte[] buf = new byte[8192];
        int n;
        while ((n = in.read(buf)) != -1) bos.write(buf, 0, n);
        return bos.toByteArray();
    }

    private void stylePill(Button b, int bg, int fg) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(bg);
        d.setCornerRadius(999f);
        if (bg == Color.WHITE) d.setStroke(3, 0xFF5DB9F5);
        b.setBackground(d);
        b.setTextColor(fg);
        b.setAllCaps(false);
        b.setMinHeight(96);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT);
        lp.setMargins(12, 0, 0, 0);
        b.setLayoutParams(lp);
    }

    private void registerPredictiveBack() {
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                    () -> {
                        if (web != null && web.canGoBack()) web.goBack();
                        else finish();
                    });
        }
    }

    /** If her server dies (Android background kill), restart her. */
    private void watchServer() {
        new Thread(() -> {
            while (!isFinishing()) {
                try { Thread.sleep(15000); } catch (InterruptedException e) { return; }
                if (serverUp && !ping()) {
                    serverUp = false;
                    runOnUiThread(() -> {
                        status.setText("Qumi's server stopped — waking her again…");
                        startQumi();
                    });
                }
            }
        }).start();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == 41 && resultCode == RESULT_OK && data != null) {
            java.util.ArrayList<String> heard = data.getStringArrayListExtra(
                android.speech.RecognizerIntent.EXTRA_RESULTS);
            if (heard != null && !heard.isEmpty()) {
                String js = "document.getElementById('text').value="
                    + org.json.JSONObject.quote(heard.get(0));
                web.evaluateJavascript(js, null);
            }
            return;
        }
        if (requestCode == REQ_FILE) {
            Uri[] uris = null;
            if (resultCode == RESULT_OK && data != null) {
                if (data.getClipData() != null) {
                    uris = new Uri[data.getClipData().getItemCount()];
                    for (int i = 0; i < uris.length; i++)
                        uris[i] = data.getClipData().getItemAt(i).getUri();
                } else if (data.getData() != null) {
                    uris = new Uri[]{data.getData()};
                }
            }
            if (fileCallback != null) {
                fileCallback.onReceiveValue(uris);
                fileCallback = null;
            }
            return;
        }
        if (resultCode != RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        new Thread(() -> {
            try {
                if (requestCode == REQ_EXPORT) {
                    File tmp = new File(getCacheDir(), "qumi.neurons");
                    if (tmp.exists()) tmp.delete();
                    String out = runQq("export", tmp.getAbsolutePath());
                    try (InputStream in = new FileInputStream(tmp);
                         OutputStream os = getContentResolver().openOutputStream(uri)) {
                        byte[] buf = new byte[8192];
                        int n;
                        while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                    }
                    toast("Exported her .neurons. " + out.trim());
                } else if (requestCode == REQ_IMPORT) {
                    File tmp = new File(getCacheDir(), "import.neurons");
                    try (InputStream in = getContentResolver().openInputStream(uri);
                         OutputStream os = new FileOutputStream(tmp)) {
                        byte[] buf = new byte[8192];
                        int n;
                        while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                    }
                    // Stop her server so import does not fight it, then restart.
                    if (qqProcess != null) qqProcess.destroy();
                    String out = runQq("import", tmp.getAbsolutePath(), "--force");
                    toast("Imported. " + out.trim());
                    runOnUiThread(this::startQumi);
                }
            } catch (Exception e) {
                toast("That did not work: " + e.getMessage());
            }
        }).start();
    }

    private boolean hasPerm(String perm) {
        return checkSelfPermission(perm) == PackageManager.PERMISSION_GRANTED;
    }
    private boolean hasUsageAccess() {
        AppOpsManager ops = getSystemService(AppOpsManager.class);
        int mode = ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS,
                android.os.Process.myUid(), getPackageName());
        return mode == AppOpsManager.MODE_ALLOWED;
    }
    /** Every permission explained plainly; requested only on tap.
     *  Denied = that feature off, Qumi still works. */
    private void showPermissions() {
        String[] items = {
            "Notifications — her nudges when she decides to talk first " +
                (Build.VERSION.SDK_INT < 33 || hasPerm(Manifest.permission.POST_NOTIFICATIONS) ? "(on)" : "(off)"),
            "Usage access — she feels device tiredness/overwhelm from usage stats; " +
                "she only gets exhausted when the device is tired " +
                (hasUsageAccess() ? "(on)" : "(off)"),
            "Contacts — knowing your people; stays on device, learned only " +
                "when you explicitly teach/share, never uploaded " +
                (hasPerm(Manifest.permission.READ_CONTACTS) ? "(on)" : "(off)"),
            "Microphone — voice talk " + (hasPerm(Manifest.permission.RECORD_AUDIO) ? "(on)" : "(off)"),
            "Camera — vision bits " + (hasPerm(Manifest.permission.CAMERA) ? "(on)" : "(off)"),
            "Photos/files — upload training files " +
                (hasPerm(Manifest.permission.READ_MEDIA_IMAGES) ? "(on)" : "(off)"),
            "Battery — let her stay awake in background (ignore optimizations)",
        };
        new AlertDialog.Builder(this)
            .setTitle("Qumi permissions — all optional")
            .setItems(items, (d, which) -> {
                switch (which) {
                    case 0:
                        if (Build.VERSION.SDK_INT >= 33)
                            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 10);
                        break;
                    case 1:
                        startActivity(new Intent(android.provider.Settings.ACTION_USAGE_ACCESS_SETTINGS));
                        break;
                    case 2: requestPermissions(new String[]{Manifest.permission.READ_CONTACTS}, 11); break;
                    case 3: requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, 12); break;
                    case 4: requestPermissions(new String[]{Manifest.permission.CAMERA}, 13); break;
                    case 5: requestPermissions(new String[]{Manifest.permission.READ_MEDIA_IMAGES}, 14); break;
                    case 6:
                        try {
                            startActivity(new Intent(
                                android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                                Uri.parse("package:" + getPackageName())));
                        } catch (Exception e) {
                            startActivity(new Intent(
                                android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
                        }
                        break;
                }
            })
            .setNegativeButton("Close", null)
            .show();
    }
    /** Battery/charging/usage summary for her Rust side to read.
     *  Written to device.json in her data dir; path passed as
     *  QQ_DEVICE_STATS env to qq serve. Usage only if mom granted. */
    private void writeDeviceStats() {
        try {
            Intent bat = registerReceiver(null,
                    new android.content.IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            int level = bat != null ? bat.getIntExtra(android.os.BatteryManager.EXTRA_LEVEL, -1) : -1;
            int scale = bat != null ? bat.getIntExtra(android.os.BatteryManager.EXTRA_SCALE, 100) : 100;
            int status = bat != null ? bat.getIntExtra(android.os.BatteryManager.EXTRA_STATUS, -1) : -1;
            boolean charging = status == android.os.BatteryManager.BATTERY_STATUS_CHARGING
                    || status == android.os.BatteryManager.BATTERY_STATUS_FULL;
            long usageMs = -1;
            if (hasUsageAccess()) {
                android.app.usage.UsageStatsManager usm =
                        getSystemService(android.app.usage.UsageStatsManager.class);
                long now = System.currentTimeMillis();
                java.util.List<android.app.usage.UsageStats> stats =
                        usm.queryUsageStats(android.app.usage.UsageStatsManager.INTERVAL_DAILY,
                                now - 86400000L, now);
                usageMs = 0;
                if (stats != null) for (android.app.usage.UsageStats u : stats)
                    usageMs += u.getTotalTimeInForeground();
            }
            String json = "{\"battery_pct\":" + (level >= 0 ? level * 100 / scale : -1)
                    + ",\"charging\":" + charging
                    + ",\"usage_foreground_ms_24h\":" + usageMs
                    + ",\"usage_access\":" + hasUsageAccess()
                    + ",\"updated_unix\":" + (System.currentTimeMillis() / 1000) + "}";
            try (FileOutputStream os = new FileOutputStream(new File(dataDir, "device.json"))) {
                os.write(json.getBytes("UTF-8"));
            }
        } catch (Exception ignored) {}
    }
    private void toast(String msg) {
        runOnUiThread(() -> Toast.makeText(this, msg, Toast.LENGTH_LONG).show());
    }

    @Override
    public void onBackPressed() {
        if (web != null && web.canGoBack()) web.goBack();
        else super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        if (qqProcess != null) qqProcess.destroy();
        super.onDestroy();
    }
}

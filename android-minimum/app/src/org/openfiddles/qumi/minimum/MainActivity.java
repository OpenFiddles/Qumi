package org.openfiddles.qumi.minimum;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/**
 * Qumi Minimum: the WebView edition for older/weaker phones.
 * Full-featured because it shows qq's complete web UI (chat, Live,
 * Train, Diary, QBits, dashboard) served by the same bundled Rust
 * qq binary — nothing is cut, the shell is just tiny. Slim bar,
 * no huge header. Separate package (…qumi.minimum) so it can sit
 * beside the main app without overwriting her brain; move her
 * with Export/Import .neurons.
 *
 * minSdk floor is 26 today: libqq.so is built with the API-26 NDK
 * clang, so installing below 26 would exec-fail her brain. The
 * Java here is API-24-ready (guarded calls); lowering the floor
 * needs a libqq-minimum rebuild (see README).
 */
public class MainActivity extends Activity {
    private static final int PORT = 7778; // beside main app's 7777
    private static final int REQ_EXPORT = 1, REQ_IMPORT = 2, REQ_FILE = 3;

    private WebView web;
    private TextView status;
    private ValueCallback<Uri[]> fileCallback;
    private Process qqProcess;
    private File dataDir, qqBin;
    private volatile String token = "";

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        dataDir = new File(getFilesDir(), "qumi");
        if (!dataDir.exists()) dataDir.mkdirs();
        qqBin = new File(getApplicationInfo().nativeLibraryDir, "libqq.so");

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xFFDFF2FE);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(8), dp(4), dp(8), dp(4));
        bar.setMinimumHeight(dp(52));
        TextView title = new TextView(this);
        title.setText("Qumi Minimum");
        title.setTextSize(18);
        title.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        title.setTextColor(0xFF1D2B3A);
        bar.addView(title, new LinearLayout.LayoutParams(0, -2, 1f));
        bar.addView(barButton("Export", v -> {
            Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            i.setType("application/octet-stream");
            i.putExtra(Intent.EXTRA_TITLE, "qumi.neurons");
            startActivityForResult(i, REQ_EXPORT);
        }));
        bar.addView(barButton("Import", v -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.setType("*/*");
            startActivityForResult(i, REQ_IMPORT);
        }));
        bar.addView(barButton("Reload", v -> startQumi()));
        root.addView(bar);

        status = new TextView(this);
        status.setText("Waking Qumi up…");
        status.setTextSize(12);
        status.setTextColor(0xFF5F7488);
        status.setPadding(dp(16), 0, dp(16), dp(2));
        root.addView(status);

        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(false);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        web.setWebViewClient(new WebViewClient());
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view,
                    ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (fileCallback != null) fileCallback.onReceiveValue(null);
                fileCallback = callback;
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                try { startActivityForResult(i, REQ_FILE); return true; }
                catch (Exception e) { fileCallback = null; return false; }
            }
        });
        root.addView(web, new LinearLayout.LayoutParams(-1, 0, 1f));
        setContentView(root);
        // Session restore: WebView history/page state survives
        // rotation and process death where Android lets it; her
        // brain/chat sessions themselves live in qq storage.
        if (saved != null) {
            android.os.Bundle webState = saved.getBundle("webview");
            if (webState != null) web.restoreState(webState);
        }
        startQumi();
    }

    private int dp(int v) { return (int) (v * getResources().getDisplayMetrics().density); }

    private Button barButton(String label, View.OnClickListener r) {
        Button b = new Button(this);
        b.setText(label); b.setAllCaps(false);
        b.setMinHeight(dp(48));
        b.setOnClickListener(r);
        return b;
    }

    private void startQumi() {
        new Thread(() -> {
            try {
                if (ping()) { load(); return; }
                if (!new File(dataDir, ".qumi").exists()) runQq("setup");
                List<String> args = new ArrayList<>();
                args.add(qqBin.getAbsolutePath()); args.add("serve");
                args.add("--port"); args.add(String.valueOf(PORT));
                // Minimum edition: localhost only, no LAN/token —
                // smallest attack surface for old phones.
                args.add("--local");
                args.add("--data-dir"); args.add(dataDir.getAbsolutePath());
                ProcessBuilder pb = new ProcessBuilder(args);
                pb.redirectErrorStream(true);
                pb.directory(dataDir);
                qqProcess = pb.start();
                drain(qqProcess);
                for (int i = 0; i < 60; i++) {
                    if (ping()) { load(); return; }
                    Thread.sleep(200);
                }
                runOnUiThread(() -> status.setText(
                        "Qumi did not wake up. Her binary: " + qqBin.getAbsolutePath()));
            } catch (Exception e) {
                // Older qq builds may not know --local; retry plain
                // serve (LAN+token) and capture the token.
                try { startWithLan(); }
                catch (Exception e2) {
                    runOnUiThread(() -> status.setText(
                            "Could not start Qumi: " + e2.getMessage()));
                }
            }
        }).start();
    }

    private void startWithLan() throws Exception {
        List<String> args = new ArrayList<>();
        args.add(qqBin.getAbsolutePath()); args.add("serve");
        args.add("--port"); args.add(String.valueOf(PORT));
        args.add("--lan");
        args.add("--data-dir"); args.add(dataDir.getAbsolutePath());
        ProcessBuilder pb = new ProcessBuilder(args);
        pb.redirectErrorStream(true);
        pb.directory(dataDir);
        qqProcess = pb.start();
        drain(qqProcess);
        for (int i = 0; i < 60; i++) {
            if (ping()) { load(); return; }
            Thread.sleep(200);
        }
        throw new Exception("server did not respond");
    }

    private void drain(Process proc) {
        new Thread(() -> {
            try {
                InputStream in = proc.getInputStream();
                byte[] buf = new byte[4096]; int n;
                StringBuilder seen = new StringBuilder();
                while ((n = in.read(buf)) != -1) {
                    seen.append(new String(buf, 0, n, "UTF-8"));
                    int ti = seen.indexOf("token: ");
                    if (ti >= 0) {
                        int end = seen.indexOf("\n", ti);
                        if (end > ti) token = seen.substring(ti + 7, end).trim();
                    }
                    if (seen.length() > 8192) seen.delete(0, seen.length() - 4096);
                }
            } catch (Exception ignored) {}
        }).start();
    }

    private boolean ping() {
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(
                    "http://127.0.0.1:" + PORT + "/api/stats"
                    + (token.isEmpty() ? "" : "?token=" + token)).openConnection();
            c.setConnectTimeout(600); c.setReadTimeout(600);
            int code = c.getResponseCode();
            return code == 200 || code == 401;
        } catch (Exception e) { return false; }
    }

    private void load() {
        runOnUiThread(() -> {
            status.setText("Qumi is awake (Minimum edition, this phone only).");
            web.loadUrl("http://127.0.0.1:" + PORT + "/"
                    + (token.isEmpty() ? "" : "?token=" + token));
        });
    }

    private String runQq(String... args) throws Exception {
        String[] cmd = new String[args.length + 3];
        cmd[0] = qqBin.getAbsolutePath();
        System.arraycopy(args, 0, cmd, 1, args.length);
        cmd[cmd.length - 2] = "--data-dir";
        cmd[cmd.length - 1] = dataDir.getAbsolutePath();
        Process p = new ProcessBuilder(cmd).redirectErrorStream(true).start();
        StringBuilder sb = new StringBuilder();
        byte[] buf = new byte[8192]; int n;
        InputStream in = p.getInputStream();
        while ((n = in.read(buf)) != -1) sb.append(new String(buf, 0, n, "UTF-8"));
        p.waitFor();
        return sb.toString();
    }

    @Override protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req == REQ_FILE) {
            Uri[] uris = null;
            if (res == RESULT_OK && data != null) {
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
        if (res != RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        new Thread(() -> {
            try {
                if (req == REQ_EXPORT) {
                    File tmp = new File(getCacheDir(), "qumi.neurons");
                    if (tmp.exists()) tmp.delete();
                    String out = runQq("export", tmp.getAbsolutePath());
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
                    if (qqProcess != null) qqProcess.destroy();
                    String out = runQq("import", tmp.getAbsolutePath(), "--force");
                    toast("Imported. " + out.trim());
                    startQumi();
                }
            } catch (Exception e) {
                toast("That did not work: " + e.getMessage());
            }
        }).start();
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        if (web != null) {
            Bundle webState = new Bundle();
            web.saveState(webState);
            out.putBundle("webview", webState);
        }
    }

    @Override public void onConfigurationChanged(
            android.content.res.Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        // Landscape/portrait: keep the same WebView + page (no
        // reload, no lost chat scroll). The qq web UI is responsive;
        // the slim bar stays slim in both orientations.
        if (status != null) status.setVisibility(
                newConfig.orientation
                        == android.content.res.Configuration.ORIENTATION_LANDSCAPE
                        ? View.GONE : View.VISIBLE);
    }

    @Override public void onBackPressed() {
        if (web != null && web.canGoBack()) web.goBack();
        else super.onBackPressed();
    }

    @Override protected void onDestroy() {
        if (qqProcess != null) qqProcess.destroy();
        super.onDestroy();
    }

    private void toast(String msg) {
        runOnUiThread(() -> Toast.makeText(this, msg, Toast.LENGTH_LONG).show());
    }
}

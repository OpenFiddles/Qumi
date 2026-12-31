package org.openfiddles.qumi;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.List;
import java.util.Random;

/**
 * Qumi Android, v0.8 native UI. NO WebView in the main UI and no
 * huge header: a slim 52dp top bar, chat bubbles, bottom navigation
 * in portrait / navigation rail in landscape. This Java activity is
 * the always-buildable fallback (aapt2+javac+d8); the Jetpack
 * Compose Material 3 / Material You build lives in ../compose and
 * shares QumiServer/QumiApi/ChatStore/PermissionCatalog with this
 * file, same package + brain. Chat sessions persist and restore
 * via ChatStore. Sleep state (from /api/stats, she decides) turns
 * the UI purple/blue with stars.
 */
public class MainActivity extends Activity {
    private static final int REQ_EXPORT = 1, REQ_IMPORT = 2, REQ_FILE = 3, REQ_MIC = 41;

    private ChatStore store;
    private ChatStore.Session session;
    private String target = "qumi";
    private boolean sleeping = false;
    private boolean serverUp = false;
    private String page = "chat";

    private LinearLayout root, messagesBox, drawer, navBox;
    private ScrollView messagesScroll;
    private TextView status, titleView;
    private EditText input;
    private View scrim, starField;
    private boolean drawerOpen = false;
    private TextView streamingBubble;
    private CrashCard crashCard;
    private OfflineLine offlineLine;

    private int bg() { return sleeping ? Appearance.sleepBackground() : Appearance.background(this); }
    private int surface() { return sleeping ? Appearance.sleepSurface() : Appearance.surface(this); }
    private int fg() { return sleeping ? Appearance.sleepText() : Appearance.text(this); }
    private int accent() { return sleeping ? Appearance.sleepAccent() : Appearance.accent(this); }
    private int dp(int v) { return A11yState.touchPx(v, getResources().getDisplayMetrics().density); }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        QumiCrashHandler.setScreen("Main");
        // First run on a fresh install: greet, explain, and let the person
        // choose. The "first-run" marker is in the app's own preferences,
        // so a second launch (and an install-over update) skips this.
        if (FirstRunState.needsGuide(new FirstRunPrefs(this))) {
            startActivity(new Intent(this, FirstRunActivity.class));
            finish();
            return;
        }
        store = new ChatStore(this);
        session = store.current();
        target = session.target;
        crashCard = CrashCard.load(this);
        offlineLine = new OfflineLine(this);
        buildUi();
        registerBack();
        QumiServer.ensureStarted(this, (s, up) -> runOnUiThread(() -> {
            status.setText(s); serverUp = up;
            if (up) { pollSleep(); refreshDrawerLists(); }
        }));
        try {
            Intent svc = new Intent(this, QumiService.class);
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(svc);
            else startService(svc);
        } catch (Exception ignored) {}
        QumiService.writeDeviceStats(this);
        watchServer();
        new Thread(() -> { while (!isFinishing()) {
            try { Thread.sleep(20000); } catch (InterruptedException e) { return; }
            pollSleep();
        }}).start();
    }

    @Override protected void onResume() {
        super.onResume();
        QumiCrashHandler.setScreen("Main");
        // Token rotate / LAN toggle in Settings requests a restart.
        if (QumiService.prefs(this).getBoolean("server_restart_requested", false)) {
            QumiService.prefs(this).edit().putBoolean("server_restart_requested", false).apply();
            QumiServer.restart(this, (s, up) -> runOnUiThread(() -> {
                status.setText(s); serverUp = up;
            }));
        }
        buildUi(); // appearance / sleep / orientation may have changed
        if (offlineLine != null) offlineLine.start();
    }

    @Override protected void onPause() {
        super.onPause();
        if (offlineLine != null) offlineLine.stop();
    }

    private boolean landscape() {
        return getResources().getConfiguration().orientation
                == Configuration.ORIENTATION_LANDSCAPE;
    }

    private void buildUi() {
        FrameLayout frame = new FrameLayout(this);
        root = new LinearLayout(this);
        root.setOrientation(landscape() ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        root.setBackgroundColor(bg());

        LinearLayout main = new LinearLayout(this);
        main.setOrientation(LinearLayout.VERTICAL);
        main.setBackgroundColor(bg());

        // Slim top bar (52dp) — the old huge WebView header is gone.
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(8), dp(4), dp(8), dp(4));
        bar.setMinimumHeight(dp(52));
        bar.addView(barButton("☰", A11yState.LABEL_MENU, v -> toggleDrawer(!drawerOpen)));
        titleView = new TextView(this);
        titleView.setText(titleText());
        titleView.setTextSize(19);
        titleView.setTypeface(Typeface.DEFAULT_BOLD);
        titleView.setTextColor(fg());
        bar.addView(titleView, new LinearLayout.LayoutParams(0, -2, 1f));
        bar.addView(barButton("＋", A11yState.LABEL_NEW_CHAT, v -> newChat()));
        bar.addView(barButton("Mini", A11yState.LABEL_MINI, v -> enterPip()));
        bar.addView(barButton("⚙", A11yState.LABEL_SETTINGS, v ->
                startActivity(new Intent(this, SettingsActivity.class))));
        main.addView(bar);
        // Plain offline line, same quiet look as the top bar (issue #10).
        if (offlineLine != null) offlineLine.attach(main, main.indexOfChild(bar) + 1);

        status = new TextView(this);
        status.setText(serverUp ? "Qumi is awake." : "Waking Qumi up…");
        status.setTextSize(12);
        status.setTextColor(Appearance.muted(this));
        status.setPadding(dp(16), dp(4), dp(16), dp(4));
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        main.addView(status);

        FrameLayout content = new FrameLayout(this);
        starField = new StarField(this);
        starField.setVisibility(sleeping ? View.VISIBLE : View.GONE);
        content.addView(starField, new FrameLayout.LayoutParams(-1, -1));
        messagesScroll = new ScrollView(this);
        messagesBox = new LinearLayout(this);
        messagesBox.setOrientation(LinearLayout.VERTICAL);
        messagesBox.setPadding(dp(12), dp(8), dp(12), dp(8));
        messagesScroll.addView(messagesBox);
        content.addView(messagesScroll, new FrameLayout.LayoutParams(-1, -1));
        main.addView(content, new LinearLayout.LayoutParams(-1, 0, 1f));

        // Input row: mic, text, upload, send.
        LinearLayout inputRow = new LinearLayout(this);
        inputRow.setOrientation(LinearLayout.HORIZONTAL);
        inputRow.setGravity(Gravity.CENTER_VERTICAL);
        inputRow.setPadding(dp(8), dp(6), dp(8), dp(8));
        inputRow.addView(barButton("🎤", A11yState.LABEL_MIC, v -> startMic()));
        input = new EditText(this);
        input.setHint(sleeping ? "She is sleeping… you can still leave words"
                : "Talk to " + ("qumi".equals(target) ? "Qumi" : target) + "…");
        input.setTextColor(fg());
        input.setHintTextColor(Appearance.muted(this));
        GradientDrawable inBg = new GradientDrawable();
        inBg.setColor(surface()); inBg.setCornerRadius(dp(24));
        inBg.setStroke(dp(1), accent());
        input.setBackground(inBg);
        input.setPadding(dp(16), dp(10), dp(16), dp(10));
        inputRow.addView(input, new LinearLayout.LayoutParams(0, -2, 1f));
        inputRow.addView(barButton("＋📄", A11yState.LABEL_UPLOAD, v -> pickTrainFile()));
        Button send = barButton("Send", A11yState.LABEL_SEND, v -> send());
        send.setTextColor(Color.WHITE);
        GradientDrawable sendBg = new GradientDrawable();
        sendBg.setColor(accent()); sendBg.setCornerRadius(dp(24));
        send.setBackground(sendBg);
        inputRow.addView(send);
        main.addView(inputRow);

        // Navigation: rail in landscape/wide, bottom bar in portrait.
        navBox = new LinearLayout(this);
        navBox.setBackgroundColor(surface());
        if (landscape()) {
            navBox.setOrientation(LinearLayout.VERTICAL);
            navBox.setPadding(dp(6), dp(64), dp(6), dp(6));
            addNav("💬\nChat", "chat"); addNav("💓\nLive", "live");
            addNav("🧩\nQBits", "qbits"); addNav("⚙\nSettings", "settings");
            root.addView(navBox, new LinearLayout.LayoutParams(-2, -1));
            root.addView(main, new LinearLayout.LayoutParams(0, -1, 1f));
        } else {
            navBox.setOrientation(LinearLayout.HORIZONTAL);
            navBox.setPadding(0, dp(2), 0, dp(2));
            addNav("💬 Chat", "chat"); addNav("💓 Live", "live");
            addNav("🧩 QBits", "qbits"); addNav("⚙ Settings", "settings");
            root.addView(main, new LinearLayout.LayoutParams(-1, 0, 1f));
            // Wrap height so large text is never cut off (issue #12).
            root.addView(navBox, new LinearLayout.LayoutParams(-1, -2));
        }
        frame.addView(root);

        scrim = new View(this);
        scrim.setBackgroundColor(0x66000000);
        scrim.setVisibility(View.GONE);
        scrim.setOnClickListener(v -> toggleDrawer(false));
        frame.addView(scrim, new FrameLayout.LayoutParams(-1, -1));
        drawer = buildDrawer();
        frame.addView(drawer, new FrameLayout.LayoutParams(dp(300), -1, Gravity.START));
        drawer.post(() -> drawer.setTranslationX(-dp(320)));
        // Crash recovery card from the last run, above everything else.
        if (crashCard != null && !crashCard.isDismissed()) {
            crashCard.attach(this, frame);
        }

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
            root.setPadding(0, top, 0, bottom);
            return insets;
        });
        setContentView(frame);
        renderMessages();
        if ("live".equals(page)) showLive();
        if ("qbits".equals(page)) showQBits();
    }

    /** Picture-in-picture mini Qumi (handy while streaming). */
    private void enterPip() {
        if (Build.VERSION.SDK_INT < 26) { toast("PiP needs Android 8+"); return; }
        try {
            android.app.PictureInPictureParams.Builder b =
                    new android.app.PictureInPictureParams.Builder();
            b.setAspectRatio(new android.util.Rational(3, 4));
            enterPictureInPictureMode(b.build());
        } catch (Exception e) {
            toast("PiP unavailable here (check Settings > Apps > Qumi > PiP)");
        }
    }

    @Override public void onUserLeaveHint() {
        super.onUserLeaveHint();
        // While streaming, leaving shrinks her to PiP instead of
        // vanishing — only if the user left that pref on (default on
        // only matters during a consent-started stream).
        if (ScreenStreamService.isRunning()
                && QumiService.prefs(this).getBoolean("pip_while_streaming", true)) {
            enterPip();
        }
    }

    @Override public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        buildUi(); // portrait bottom bar <-> landscape rail, chat kept
    }

    private String titleText() {
        String who = "qumi".equals(target) ? "Qumi" : target;
        return who + (sleeping ? "  🌙 sleeping" : "");
    }

    private Button barButton(String label, String spoken, View.OnClickListener r) {
        Button b = new Button(this);
        b.setText(label); b.setAllCaps(false);
        // Spoken label in plain words for icon-only buttons (issue #12).
        b.setContentDescription(spoken);
        b.setTextColor(fg());
        b.setBackgroundColor(Color.TRANSPARENT);
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        b.setOnClickListener(r);
        return b;
    }

    private void addNav(String label, String id) {
        Button b = new Button(this);
        b.setText(label); b.setAllCaps(false); b.setTextSize(13);
        b.setContentDescription(A11yState.navLabel(id));
        b.setTextColor(id.equals(page) ? accent() : fg());
        b.setTypeface(id.equals(page) ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        b.setBackgroundColor(Color.TRANSPARENT);
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        b.setOnClickListener(v -> {
            if ("settings".equals(id)) {
                startActivity(new Intent(this, SettingsActivity.class));
                return;
            }
            page = id; buildUi();
        });
        if (landscape()) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
            lp.setMargins(0, dp(2), 0, dp(2));
            navBox.addView(b, lp);
        } else {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1f);
            lp.setMargins(dp(2), 0, dp(2), 0);
            navBox.addView(b, lp);
        }
    }

    // ---- chat ----

    private void renderMessages() {
        if (messagesBox == null) return;
        messagesBox.removeAllViews();
        if (session.messages.isEmpty()) {
            TextView hello = new TextView(this);
            hello.setText(sleeping
                    ? "🌙 She decided to sleep. Purple night, stars out. "
                      + "Words you leave will be here when she wakes."
                    : "Say hi. She learns little by little — yes / no / good / bad teach her.");
            hello.setTextColor(Appearance.muted(this));
            hello.setPadding(dp(8), dp(16), dp(8), dp(16));
            messagesBox.addView(hello);
        }
        for (ChatStore.Message m : session.messages) addBubble(m.role, m.text);
        scrollToBottom();
    }

    private boolean animateNextBubble = false;

    private TextView addBubble(String role, String text) {
        boolean mine = "you".equals(role);
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(16);
        t.setTextColor(mine ? Color.WHITE : fg());
        // Screen readers say who spoke the bubble.
        t.setContentDescription((mine ? "You said: " : "Qumi said: ") + text);
        t.setPadding(dp(14), dp(10), dp(14), dp(10));
        GradientDrawable d = new GradientDrawable();
        d.setColor(mine ? accent() : surface());
        d.setCornerRadius(dp(20));
        if (!mine) d.setStroke(dp(1), accent());
        t.setBackground(d);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
        lp.gravity = mine ? Gravity.END : Gravity.START;
        lp.setMargins(dp(4), dp(4), dp(4), dp(4));
        // Cap bubble width so landscape does not stretch edge to edge.
        t.setMaxWidth((int) (getResources().getDisplayMetrics().widthPixels * 0.82));
        messagesBox.addView(t, lp);
        if (animateNextBubble) {
            animateNextBubble = false;
            t.setAlpha(0f);
            t.setScaleX(0.85f); t.setScaleY(0.85f);
            t.setTranslationY(dp(14));
            t.animate().alpha(1f).scaleX(1f).scaleY(1f).translationY(0)
                    .setDuration(380)
                    .setInterpolator(new android.view.animation.OvershootInterpolator(1.6f))
                    .start();
        }
        return t;
    }

    private void scrollToBottom() {
        if (messagesScroll != null)
            messagesScroll.post(() -> messagesScroll.fullScroll(View.FOCUS_DOWN));
    }

    private void send() {
        String text = input.getText().toString().trim();
        if (text.isEmpty()) return;
        input.setText("");
        page = "chat";
        store.append(session.id, "you", text);
        animateNextBubble = true;
        addBubble("you", text);
        animateNextBubble = true;
        streamingBubble = addBubble(target, "…");
        scrollToBottom();
        final String who = target;
        final TextView bubble = streamingBubble;
        new Thread(() -> {
            QumiApi.SayResult r = QumiApi.say(this, who, text, partial ->
                    runOnUiThread(() -> { bubble.setText(partial); scrollToBottom(); }));
            runOnUiThread(() -> {
                if (r.error != null) {
                    bubble.setText("She could not answer: " + r.error
                            + " (is her server awake?)");
                    return;
                }
                bubble.setText(r.reply.isEmpty() ? "…" : r.reply);
                store.append(session.id, who, r.reply);
                status.setText(r.streamed
                        ? "Streamed live from qq."
                        : "Reply via /api/say (no streaming endpoint answered — "
                          + "endpoint yet — tokens revealed locally, labeled).");
                pollSleep();
            });
        }).start();
    }

    private void newChat() {
        session = store.newSession(target);
        page = "chat";
        buildUi();
    }

    private void startMic() {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, 40);
            return;
        }
        Intent i = new Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
        i.putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
        try { startActivityForResult(i, REQ_MIC); }
        catch (Exception e) { toast("Speech input unavailable: " + e.getMessage()); }
    }

    private void pickTrainFile() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("*/*");
        i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        i.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{
                "text/*", "application/json", "application/octet-stream"});
        try { startActivityForResult(i, REQ_FILE); }
        catch (Exception e) { toast("File picker unavailable"); }
    }

    // ---- Live / QBits pages (native, no WebView) ----

    private void showLive() {
        messagesBox.removeAllViews();
        TextView head = new TextView(this);
        head.setText("Live stats — real values from qq /api/stats");
        head.setTextSize(18); head.setTypeface(Typeface.DEFAULT_BOLD);
        head.setTextColor(fg());
        messagesBox.addView(head);
        Button refresh = new Button(this);
        refresh.setText("Refresh stats");
        refresh.setContentDescription(A11yState.LABEL_REFRESH_STATS);
        refresh.setAllCaps(false);
        refresh.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        refresh.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        refresh.setOnClickListener(v -> showLive());
        LinearLayout.LayoutParams refreshLp = new LinearLayout.LayoutParams(-1, -2);
        refreshLp.setMargins(0, dp(6), 0, dp(6));
        messagesBox.addView(refresh, refreshLp);
        // Tiny glance chip: Drop #72's counts-only line via
        // /api/tiny (solid Ember, baby sky blue + softened
        // orange, no liquid glass). No chunk names/paths;
        // tapping copies the line for a widget/notes.
        TextView tinyChip = new TextView(this);
        tinyChip.setText("🐣 Loading her tiny glance…");
        tinyChip.setTextColor(0xFF2E9BE6); // baby sky blue
        tinyChip.setTextSize(14);
        GradientDrawable tinyBg = new GradientDrawable();
        tinyBg.setColor(surface());
        tinyBg.setCornerRadius(dp(16));
        tinyBg.setStroke(dp(1), 0xFFF07840); // softened fiery orange
        tinyChip.setBackground(tinyBg);
        tinyChip.setPadding(dp(12), dp(8), dp(12), dp(8));
        tinyChip.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        tinyChip.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        tinyChip.setGravity(Gravity.CENTER_VERTICAL);
        tinyChip.setContentDescription(A11yState.LABEL_TINY);
        LinearLayout.LayoutParams tinyLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT);
        tinyLp.setMargins(0, dp(6), 0, dp(6));
        tinyChip.setLayoutParams(tinyLp);
        messagesBox.addView(tinyChip);
        StatsChartView chart = new StatsChartView(this);
        messagesBox.addView(chart);
        TextView t = new TextView(this);
        t.setText("Loading her live stats…");
        t.setTextColor(fg()); t.setTextSize(15);
        messagesBox.addView(t);
        // Hubs mini-card: her most-connected chunks as solid-Ember
        // chips (baby sky blue text, softened orange border — no
        // liquid glass). Read-only link facts, not favorites;
        // tapping a chip copies the chunk name to teach around it.
        TextView hubsHead = new TextView(this);
        hubsHead.setText("🕸 Hub chunks — most-connected words (facts, not favorites)");
        hubsHead.setTextSize(16); hubsHead.setTypeface(Typeface.DEFAULT_BOLD);
        hubsHead.setTextColor(fg());
        messagesBox.addView(hubsHead);
        LinearLayout hubsBox = new LinearLayout(this);
        hubsBox.setOrientation(LinearLayout.VERTICAL);
        messagesBox.addView(hubsBox);
        TextView hubsNote = new TextView(this);
        hubsNote.setText("Loading hub chunks…");
        hubsNote.setTextColor(Appearance.muted(this)); hubsNote.setTextSize(14);
        hubsBox.addView(hubsNote);
        // Sizes mini-card: counts-only storage by kind (solid
        // Ember, baby sky blue + softened orange, no liquid
        // glass). No paths/names, never deletes — trimming is
        // Alyshia's explicit choice, .neurons backup first.
        TextView sizesHead = new TextView(this);
        sizesHead.setText("📦 Her home by kind — counts only, nothing deleted");
        sizesHead.setTextSize(16); sizesHead.setTypeface(Typeface.DEFAULT_BOLD);
        sizesHead.setTextColor(fg());
        messagesBox.addView(sizesHead);
        TextView sizesNote = new TextView(this);
        sizesNote.setText("Loading sizes…");
        sizesNote.setTextColor(Appearance.muted(this)); sizesNote.setTextSize(14);
        messagesBox.addView(sizesNote);
        new Thread(() -> {
            try {
                JSONObject s = QumiApi.getJson(this, "/api/stats");
                StatsHistory.record(this, s);
                runOnUiThread(() -> chart.setData(s, StatsHistory.points(this)));
                // Tiny loads separately: a tiny failure never breaks stats.
                try {
                    String tiny = QumiApi.getJson(this, "/api/tiny")
                            .optString("tiny");
                    runOnUiThread(() -> {
                        tinyChip.setText("🐣 " + tiny);
                        tinyChip.setContentDescription(A11yState.LABEL_TINY + ". " + tiny);
                        tinyChip.setOnClickListener(v -> copy(tiny, "Tiny glance copied"));
                    });
                } catch (Exception tinyErr) {
                    runOnUiThread(() -> tinyChip.setText(
                            "Tiny glance unavailable: " + tinyErr.getMessage()));
                }
                // Hubs load separately: a hubs failure never breaks stats.
                try {
                    JSONArray hubs = QumiApi.getJson(this, "/api/hubs")
                            .optJSONArray("hubs");
                    runOnUiThread(() -> {
                        hubsBox.removeAllViews();
                        if (hubs == null || hubs.length() == 0) {
                            TextView n = new TextView(this);
                            n.setText("No hub chunks yet — teach her a few linked words and they'll show up here.");
                            n.setTextColor(Appearance.muted(this)); n.setTextSize(14);
                            hubsBox.addView(n);
                            return;
                        }
                        for (int i = 0; i < hubs.length(); i++) {
                            JSONObject h = hubs.optJSONObject(i);
                            if (h == null) continue;
                            String name = h.optString("name");
                            TextView chip = new TextView(this);
                            chip.setText("🕸 " + name + " · " + h.optLong("neighbors")
                                    + " neighbors · strength " + fmt(h.optDouble("strength"))
                                    + " · seen " + h.optLong("seen"));
                            chip.setTextColor(0xFF2E9BE6); // baby sky blue
                            chip.setTextSize(15);
                            GradientDrawable chipBg = new GradientDrawable();
                            chipBg.setColor(surface());
                            chipBg.setCornerRadius(dp(16));
                            chipBg.setStroke(dp(1), 0xFFF07840); // softened fiery orange
                            chip.setBackground(chipBg);
                            chip.setPadding(dp(12), dp(8), dp(12), dp(8));
                            chip.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
                            chip.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
                            chip.setGravity(Gravity.CENTER_VERTICAL);
                            chip.setContentDescription(A11yState.LABEL_COPY_CHUNK + ": "
                                    + chip.getText().toString());
                            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                                    LinearLayout.LayoutParams.MATCH_PARENT,
                                    LinearLayout.LayoutParams.WRAP_CONTENT);
                            lp.setMargins(0, dp(6), 0, dp(6));
                            chip.setLayoutParams(lp);
                            chip.setOnClickListener(v -> copy(name, "Chunk copied"));
                            hubsBox.addView(chip);
                        }
                    });
                } catch (Exception hubsErr) {
                    runOnUiThread(() -> hubsNote.setText(
                            "Hub chunks unavailable: " + hubsErr.getMessage()));
                }
                // Sizes load separately: a sizes failure never breaks stats.
                try {
                    JSONObject sizes = QumiApi.getJson(this, "/api/sizes");
                    JSONArray kinds = sizes.optJSONArray("kinds");
                    StringBuilder sz = new StringBuilder();
                    if (kinds != null) {
                        for (int i = 0; i < kinds.length(); i++) {
                            JSONObject k = kinds.optJSONObject(i);
                            if (k == null) continue;
                            sz.append(k.optString("kind")).append(": ")
                              .append(k.optLong("files")).append(" file(s) · ")
                              .append(k.optString("human")).append("\n");
                        }
                    }
                    sz.append("total: ").append(sizes.optLong("total_files"))
                      .append(" file(s) · ").append(sizes.optString("total_human"))
                      .append("\nTrimming is your choice — export a .neurons backup first.");
                    String sizesText = sz.toString();
                    runOnUiThread(() -> sizesNote.setText(sizesText));
                } catch (Exception sizesErr) {
                    runOnUiThread(() -> sizesNote.setText(
                            "Sizes unavailable: " + sizesErr.getMessage()));
                }
                StringBuilder sb = new StringBuilder();
                sb.append(sleeping ? "🌙 Sleeping (she decided)\n" : "☀ Awake\n");
                sb.append("Stage: ").append(s.optString("stage")).append(" · age ")
                  .append(s.optString("age")).append("\n");
                sb.append("Chunks: ").append(s.optLong("chunks"))
                  .append(" · associations: ").append(s.optLong("associations"))
                  .append(" · exchanges: ").append(s.optLong("exchanges")).append("\n");
                sb.append("Mood ").append(fmt(s.optDouble("mood")))
                  .append(" · curiosity ").append(fmt(s.optDouble("curiosity")))
                  .append(" · energy ").append(fmt(s.optDouble("energy"))).append("\n");
                sb.append("Heartbeat ").append(fmt(s.optDouble("heartbeat_bpm")))
                  .append(" bpm · confidence ").append(fmt(s.optDouble("confidence"))).append("\n");
                sb.append("Last decision: ").append(s.optString("last_decision")).append("\n");
                sb.append("Roles: ").append(s.optString("roles")).append("\n");
                sb.append("\nLAN dashboard (other devices):\n")
                  .append(QumiServer.lanDashboardUrl(this))
                  .append("\nTap to copy. Plain HTTP + token, trusted network only.");
                runOnUiThread(() -> {
                    t.setText(sb.toString());
                    t.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
                    t.setContentDescription(A11yState.LABEL_COPY_DASHBOARD);
                    t.setOnClickListener(v -> copy(QumiServer.lanDashboardUrl(this),
                            "Dashboard URL copied"));
                });
            } catch (Exception e) {
                runOnUiThread(() -> t.setText("Stats unavailable: " + e.getMessage()));
            }
        }).start();
    }

    private String fmt(double d) { return String.format(java.util.Locale.US, "%.2f", d); }

    private void showQBits() {
        messagesBox.removeAllViews();
        TextView head = new TextView(this);
        head.setText("QBits — sibling brains, opt-in only");
        head.setTextSize(18); head.setTypeface(Typeface.DEFAULT_BOLD);
        head.setTextColor(fg());
        messagesBox.addView(head);
        Button create = new Button(this);
        create.setText("＋ Create a QBit");
        create.setContentDescription(A11yState.LABEL_CREATE_QBIT);
        create.setAllCaps(false);
        create.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        create.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        create.setOnClickListener(v -> createQBitDialog());
        LinearLayout.LayoutParams createLp = new LinearLayout.LayoutParams(-1, -2);
        createLp.setMargins(0, dp(6), 0, dp(6));
        messagesBox.addView(create, createLp);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        messagesBox.addView(list);
        new Thread(() -> {
            boolean enabled = QumiApi.qbitsEnabled(this);
            List<QumiApi.QBitInfo> qbits = QumiApi.qbits(this);
            runOnUiThread(() -> {
                if (!enabled) {
                    TextView n = new TextView(this);
                    n.setText("QBits are OFF. Enable them in Settings first "
                            + "(they are opt-in only, never automatic).");
                    n.setTextColor(Appearance.muted(this));
                    list.addView(n);
                    return;
                }
                Button qumiBtn = new Button(this);
                qumiBtn.setText("💬 Talk to Qumi");
                qumiBtn.setContentDescription(A11yState.LABEL_TALK_QUMI);
                qumiBtn.setAllCaps(false);
                qumiBtn.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
                qumiBtn.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
                qumiBtn.setOnClickListener(v -> switchTarget("qumi"));
                LinearLayout.LayoutParams qLp = new LinearLayout.LayoutParams(-1, -2);
                qLp.setMargins(0, dp(6), 0, dp(6));
                list.addView(qumiBtn, qLp);
                if (qbits.isEmpty()) {
                    TextView n = new TextView(this);
                    n.setText("No QBits yet — create one above.");
                    n.setTextColor(Appearance.muted(this));
                    list.addView(n);
                }
                for (QumiApi.QBitInfo q : qbits) {
                    Button b = new Button(this);
                    b.setText("🧩 " + q.name + " · " + q.chunks + " chunks · "
                            + q.exchanges + " exchanges · mood " + fmt(q.mood));
                    b.setAllCaps(false);
                    b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
                    b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
                    b.setOnClickListener(v -> switchTarget(q.name));
                    LinearLayout.LayoutParams bLp = new LinearLayout.LayoutParams(-1, -2);
                    bLp.setMargins(0, dp(6), 0, dp(6));
                    list.addView(b, bLp);
                }
            });
        }).start();
    }

    private void switchTarget(String who) {
        target = who;
        // Reuse the newest session for this target, else start one.
        ChatStore.Session found = null;
        for (ChatStore.Session s : store.sessions())
            if (who.equals(s.target)) { found = s; break; }
        session = found != null ? found : store.newSession(who);
        store.select(session.id);
        page = "chat";
        buildUi();
    }

    private void createQBitDialog() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        EditText name = new EditText(this);
        name.setHint("QBit name (e.g. pip)");
        EditText topic = new EditText(this);
        topic.setHint("Seed topic chunk (optional, blank = blank sibling)");
        box.addView(name); box.addView(topic);
        new AlertDialog.Builder(this)
                .setTitle("Create a QBit")
                .setMessage("A small sibling brain with its own memory. "
                        + "Only works if QBits are enabled in Settings; "
                        + "creating never overwrites an existing sibling.")
                .setView(box)
                .setPositiveButton("Create", (d, w) -> {
                    String n = name.getText().toString().trim();
                    if (n.isEmpty()) { toast("Give the QBit a name first"); return; }
                    new Thread(() -> {
                        try {
                            String out = QumiApi.createQBit(this, n,
                                    topic.getText().toString());
                            runOnUiThread(() -> { toast(out.trim()); showQBits(); });
                        } catch (Exception e) {
                            runOnUiThread(() -> toast("QBit create failed: " + e.getMessage()));
                        }
                    }).start();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    // ---- drawer: recent chats + QBits + data ----

    private LinearLayout drawerList;
    private LinearLayout buildDrawer() {
        LinearLayout d = new LinearLayout(this);
        d.setOrientation(LinearLayout.VERTICAL);
        d.setBackgroundColor(surface());
        d.setPadding(dp(16), dp(24), dp(16), dp(16));
        TextView h = new TextView(this);
        h.setText("Qumi");
        h.setTextSize(24); h.setTypeface(Typeface.DEFAULT_BOLD);
        h.setTextColor(accent());
        d.addView(h);
        TextView sub = new TextView(this);
        sub.setText(Appearance.describe(this));
        sub.setTextSize(12); sub.setTextColor(Appearance.muted(this));
        d.addView(sub);
        ScrollView scroll = new ScrollView(this);
        drawerList = new LinearLayout(this);
        drawerList.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(drawerList);
        d.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1f));
        refreshDrawerLists();
        return d;
    }

    private void refreshDrawerLists() {
        if (drawerList == null) return;
        runOnUiThread(() -> {
            drawerList.removeAllViews();
            drawerItem(drawerList, "＋ New chat", () -> { toggleDrawer(false); newChat(); });
            TextView rh = new TextView(this);
            rh.setText("Recent chats");
            rh.setTypeface(Typeface.DEFAULT_BOLD); rh.setTextColor(fg());
            rh.setPadding(0, dp(14), 0, dp(4));
            drawerList.addView(rh);
            for (ChatStore.Session s : store.sessions()) {
                String label = ("qumi".equals(s.target) ? "💬 " : "🧩 " + s.target + " · ")
                        + s.title;
                drawerItem(drawerList, label, () -> {
                    session = s; target = s.target; store.select(s.id);
                    page = "chat"; toggleDrawer(false); buildUi();
                });
            }
            TextView qh = new TextView(this);
            qh.setText("QBits");
            qh.setTypeface(Typeface.DEFAULT_BOLD); qh.setTextColor(fg());
            qh.setPadding(0, dp(14), 0, dp(4));
            drawerList.addView(qh);
            drawerItem(drawerList, "🧩 QBits menu (create / open)", () -> {
                page = "qbits"; toggleDrawer(false); buildUi();
            });
            Button export = drawerItem(drawerList, "Export .neurons", () -> {
                toggleDrawer(false);
                Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                i.setType("application/octet-stream");
                i.putExtra(Intent.EXTRA_TITLE, "qumi.neurons");
                startActivityForResult(i, REQ_EXPORT);
            });
            export.setContentDescription(A11yState.LABEL_EXPORT);
            Button importBtn = drawerItem(drawerList, "Import .neurons", () -> {
                toggleDrawer(false);
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.setType("*/*");
                startActivityForResult(i, REQ_IMPORT);
            });
            importBtn.setContentDescription(A11yState.LABEL_IMPORT);
            TextView lan = new TextView(this);
            lan.setText("LAN dashboard:\n" + QumiServer.lanDashboardUrl(this)
                    + "\nTap to copy. Trusted network only.");
            lan.setTextSize(12); lan.setTextColor(Appearance.muted(this));
            lan.setPadding(dp(8), dp(14), dp(8), dp(14));
            lan.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
            lan.setContentDescription(A11yState.LABEL_COPY_DASHBOARD);
            lan.setOnClickListener(v -> copy(QumiServer.lanDashboardUrl(this),
                    "Dashboard URL copied"));
            drawerList.addView(lan);
        });
    }

    private Button drawerItem(LinearLayout parent, String label, Runnable r) {
        Button b = new Button(this);
        b.setText(label); b.setAllCaps(false);
        b.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        b.setTextColor(fg());
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(bg()); bg.setCornerRadius(dp(16));
        b.setBackground(bg);
        b.setMinHeight(dp(52));
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(6), 0, dp(6));
        b.setLayoutParams(lp);
        b.setOnClickListener(v -> r.run());
        parent.addView(b);
        return b;
    }

    private void toggleDrawer(boolean open) {
        drawerOpen = open;
        if (drawer == null) return;
        if (scrim != null) scrim.setVisibility(open ? View.VISIBLE : View.GONE);
        drawer.animate().translationX(open ? 0 : -dp(320)).setDuration(280)
                .setInterpolator(t -> 1f - (float) Math.pow(1f - t, 3)).start();
    }

    // ---- sleep / watchdog ----

    private void pollSleep() {
        new Thread(() -> {
            boolean s = QumiApi.sleeping(this);
            QumiService.prefs(this).edit().putBoolean("qumi_asleep", s).apply();
            if (s != sleeping) runOnUiThread(() -> { sleeping = s; buildUi(); });
        }).start();
    }

    private void watchServer() {
        new Thread(() -> {
            int backoff = 5;
            while (!isFinishing()) {
                try { Thread.sleep(15000); } catch (InterruptedException e) { return; }
                if (serverUp && !QumiServer.ping(this)) {
                    serverUp = false;
                    int wait = backoff;
                    backoff = Math.min(60, backoff * 2);
                    runOnUiThread(() -> status.setText(
                            "Qumi's server stopped — waking her again in " + wait + "s…"));
                    try { Thread.sleep(wait * 1000L); } catch (InterruptedException e) { return; }
                    if (!isFinishing()) QumiServer.ensureStarted(this, (s, up) ->
                            runOnUiThread(() -> { status.setText(s); serverUp = up; }));
                } else if (serverUp) backoff = 5;
            }
        }).start();
    }

    // ---- activity results: mic, train files, export/import ----

    @Override protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (res != RESULT_OK || data == null) return;
        if (req == REQ_MIC) {
            java.util.ArrayList<String> heard = data.getStringArrayListExtra(
                    android.speech.RecognizerIntent.EXTRA_RESULTS);
            if (heard != null && !heard.isEmpty() && input != null)
                input.setText(heard.get(0));
            return;
        }
        if (req == REQ_FILE) {
            java.util.List<Uri> uris = new java.util.ArrayList<>();
            if (data.getClipData() != null) {
                for (int i = 0; i < data.getClipData().getItemCount(); i++)
                    uris.add(data.getClipData().getItemAt(i).getUri());
            } else if (data.getData() != null) uris.add(data.getData());
            trainFromUris(uris);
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
                    String out = QumiService.runQq(this, "import",
                            tmp.getAbsolutePath(), "--force");
                    toast("Imported. " + out.trim() + " Restarting her server…");
                    QumiServer.restart(this, (s, up) ->
                            runOnUiThread(() -> { status.setText(s); serverUp = up; }));
                }
            } catch (Exception e) {
                toast("That did not work: " + e.getMessage());
            }
        }).start();
    }

    /** Chunked file training: 256KB slices cut at sentence
     *  boundaries, POSTed piece by piece; whole file never in RAM. */
    private void trainFromUris(java.util.List<Uri> uris) {
        if (uris.isEmpty()) return;
        status.setText("Training from " + uris.size() + " file(s)…");
        new Thread(() -> {
            int done = 0;
            for (Uri uri : uris) {
                try (InputStream in = getContentResolver().openInputStream(uri)) {
                    if (in == null) continue;
                    byte[] buf = new byte[256 * 1024];
                    String carry = "";
                    int n;
                    while ((n = in.read(buf)) != -1) {
                        String text = carry + new String(buf, 0, n, "UTF-8");
                        int cut = Math.max(text.lastIndexOf(". "),
                                Math.max(text.lastIndexOf("\n"), text.lastIndexOf("! ")));
                        String send = cut > 0 ? text.substring(0, cut + 1) : text;
                        carry = cut > 0 ? text.substring(cut + 1) : "";
                        postTrain(send);
                    }
                    if (!carry.trim().isEmpty()) postTrain(carry);
                    done++;
                    final int d = done;
                    runOnUiThread(() -> status.setText(
                            "Trained " + d + "/" + uris.size() + " file(s)."));
                } catch (Exception e) {
                    toast("Training file failed: " + e.getMessage());
                }
            }
            final int total = done;
            runOnUiThread(() -> status.setText("Training done. She learned from "
                    + total + " file(s)."));
        }).start();
    }

    private void postTrain(String text) throws Exception {
        java.net.HttpURLConnection c = (java.net.HttpURLConnection)
                new java.net.URL(QumiServer.baseUrl() + "/api/train").openConnection();
        c.setRequestMethod("POST"); c.setDoOutput(true);
        c.setRequestProperty("Content-Type", "text/plain");
        String tok = QumiServer.token(this);
        if (!tok.isEmpty()) c.setRequestProperty("X-QQ-Token", tok);
        try (OutputStream os = c.getOutputStream()) {
            os.write(text.getBytes("UTF-8"));
        }
        if (c.getResponseCode() != 200)
            throw new Exception("train HTTP " + c.getResponseCode());
    }

    private void registerBack() {
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                    () -> {
                        if (drawerOpen) toggleDrawer(false);
                        else if (!"chat".equals(page)) { page = "chat"; buildUi(); }
                        else finish();
                    });
        }
    }

    @Override public void onBackPressed() {
        if (drawerOpen) { toggleDrawer(false); return; }
        if (!"chat".equals(page)) { page = "chat"; buildUi(); return; }
        super.onBackPressed();
    }

    private void copy(String text, String toastMsg) {
        ClipboardManager cm = getSystemService(ClipboardManager.class);
        if (cm != null) cm.setPrimaryClip(ClipData.newPlainText("Qumi", text));
        toast(toastMsg);
    }

    private void toast(String msg) {
        runOnUiThread(() -> Toast.makeText(this, msg, Toast.LENGTH_LONG).show());
    }

    /** Purple/blue sleep star field (drawn, no image assets).
     *  Stars twinkle slowly while she sleeps. */
    static final class StarField extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float[][] stars = new float[110][4];
        StarField(android.content.Context c) {
            super(c);
            Random r = new Random(42);
            for (int i = 0; i < stars.length; i++) {
                stars[i][0] = r.nextFloat();
                stars[i][1] = r.nextFloat();
                stars[i][2] = 1f + r.nextFloat() * 2.5f;
                stars[i][3] = r.nextFloat() * 6.28f; // twinkle phase
            }
        }
        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            long now = System.currentTimeMillis();
            for (float[] s : stars) {
                double tw = 0.55 + 0.45 * Math.sin(now / 700.0 + s[3]);
                paint.setColor(0xFFFFFF | ((int) (tw * 220) << 24));
                canvas.drawCircle(s[0] * getWidth(), s[1] * getHeight(),
                        (float) (s[2] * (0.8 + 0.3 * tw)), paint);
            }
            if (getVisibility() == VISIBLE) postInvalidateDelayed(90);
        }
    }
}

package org.openfiddles.qumi;

import android.app.Activity;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;

/** Crash recovery card (issue #9). Shown above everything else on the
 *  first screen when the last run left a crash note. Read-only on her
 *  brain and diary: the data line runs the real `qq verify` command on
 *  her live data and the button runs the real `qq backup` command.
 *  The crash note is cleared when the card is dismissed with
 *  "Start Qumi", so one crash shows at most one card. */
public final class CrashCard {
    private final File file;
    private final CrashState.CrashInfo info;

    private boolean dismissed = false;
    private boolean verifyStarted = false, verifyDone = false;
    private String verifyText = "";
    private boolean backupRunning = false, backupDone = false;
    private String backupText = "";
    private View attachedView = null;

    private CrashCard(File file, CrashState.CrashInfo info) {
        this.file = file;
        this.info = info;
    }

    /** Null when there is no crash note. A malformed note still gives a
     *  card with an honest "could not be read" line. Read-only. */
    public static CrashCard load(Context c) {
        File f = new File(c.getFilesDir(), CrashState.FILE_NAME);
        if (!f.isFile()) return null;
        return new CrashCard(f, CrashState.parse(readSmall(f)));
    }

    private static String readSmall(File f) {
        try (FileInputStream in = new FileInputStream(f)) {
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            byte[] buf = new byte[1024];
            int total = 0, n;
            while (total < 4096 && (n = in.read(buf)) != -1) {
                int take = Math.min(n, 4096 - total);
                bos.write(buf, 0, take);
                total += take;
            }
            return bos.toString("UTF-8");
        } catch (Exception e) {
            return null;
        }
    }

    private static int dp(Activity a, int v) {
        return A11yState.touchPx(v, a.getResources().getDisplayMetrics().density);
    }

    public boolean isDismissed() {
        return dismissed;
    }

    /** Adds the card at the top of host, above everything else in it. */
    public boolean attach(final Activity a, FrameLayout host) {
        if (dismissed || host == null) return false;
        if (attachedView != null) {
            ViewGroup parent = (ViewGroup) attachedView.getParent();
            if (parent != null) parent.removeView(attachedView);
        }

        LinearLayout card = new LinearLayout(a);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(a, 16), dp(a, 14), dp(a, 16), dp(a, 14));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Appearance.surface(a));
        bg.setCornerRadius(dp(a, 16));
        bg.setStroke(dp(a, 1), Appearance.accent(a));
        card.setBackground(bg);
        card.setElevation(dp(a, 8));
        card.setClickable(true);

        TextView title = new TextView(a);
        title.setText(CrashState.HEADLINE);
        title.setTextSize(18);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(Appearance.text(a));
        title.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        card.addView(title);

        String detailText = info == null ? CrashState.unreadable() : CrashState.detail(info);
        TextView what = new TextView(a);
        what.setText(detailText);
        what.setContentDescription(CrashState.HEADLINE + ". " + detailText);
        what.setTextSize(15);
        what.setTextColor(Appearance.text(a));
        what.setPadding(0, dp(a, 6), 0, dp(a, 6));
        card.addView(what);

        final TextView data = new TextView(a);
        data.setTextSize(15);
        data.setTextColor(Appearance.text(a));
        data.setPadding(0, dp(a, 4), 0, dp(a, 4));
        data.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        data.setText(verifyDone ? verifyText : "Checking her data…");
        card.addView(data);

        final TextView backup = new TextView(a);
        backup.setTextSize(15);
        backup.setTextColor(Appearance.text(a));
        backup.setPadding(0, dp(a, 4), 0, dp(a, 4));
        backup.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        if (backupText.isEmpty()) backup.setVisibility(View.GONE);
        else {
            backup.setText(backupText);
            backup.setContentDescription(backupText);
        }
        card.addView(backup);

        LinearLayout row = new LinearLayout(a);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setPadding(0, dp(a, 8), 0, 0);

        final Button save = new Button(a);
        save.setText("Save a backup");
        save.setContentDescription(A11yState.LABEL_SAVE_BACKUP);
        save.setAllCaps(false);
        save.setTextSize(15);
        save.setMinHeight(dp(a, A11yState.MIN_TOUCH_DP));
        save.setMinWidth(dp(a, A11yState.MIN_TOUCH_DP));
        save.setTextColor(Appearance.text(a));
        GradientDrawable sbg = new GradientDrawable();
        sbg.setColor(Appearance.surface(a));
        sbg.setCornerRadius(dp(a, 12));
        sbg.setStroke(dp(a, 1), Appearance.accent(a));
        save.setBackground(sbg);
        save.setEnabled(!backupRunning && !backupDone);
        LinearLayout.LayoutParams saveLp = new LinearLayout.LayoutParams(0, -2, 1f);
        saveLp.setMargins(0, 0, dp(a, 8), 0);
        row.addView(save, saveLp);

        Button start = new Button(a);
        start.setText("Start Qumi");
        start.setContentDescription(A11yState.LABEL_START_QUMI);
        start.setAllCaps(false);
        start.setTextSize(15);
        start.setMinHeight(dp(a, A11yState.MIN_TOUCH_DP));
        start.setMinWidth(dp(a, A11yState.MIN_TOUCH_DP));
        start.setTextColor(0xFFFFFFFF);
        GradientDrawable pbg = new GradientDrawable();
        pbg.setColor(Appearance.accent(a));
        pbg.setCornerRadius(dp(a, 12));
        start.setBackground(pbg);
        start.setOnClickListener(v -> {
            dismissed = true;
            attachedView = null;
            ViewGroup parent = (ViewGroup) card.getParent();
            if (parent != null) parent.removeView(card);
            try {
                file.delete();
            } catch (Exception ignored) {}
        });
        row.addView(start, new LinearLayout.LayoutParams(0, -2, 1f));
        card.addView(row);

        final Context app = a.getApplicationContext();

        if (!verifyStarted) {
            verifyStarted = true;
            new Thread(() -> {
                String line;
                try {
                    String out = QumiService.runQqReadOnly(app, "verify");
                    line = CrashState.verifyLine(out);
                } catch (Exception e) {
                    line = CrashState.verifyError(e.getMessage());
                }
                final String fLine = line;
                a.runOnUiThread(() -> {
                    verifyDone = true;
                    verifyText = fLine;
                    data.setText(fLine);
                    data.setContentDescription(fLine);
                });
            }, "qumi-crash-verify").start();
        }

        save.setOnClickListener(v -> {
            if (backupRunning || backupDone) return;
            backupRunning = true;
            save.setEnabled(false);
            backupText = "Making a backup…";
            backup.setVisibility(View.VISIBLE);
            backup.setText(backupText);
            new Thread(() -> {
                String line;
                try {
                    String out = QumiService.runQqReadOnly(app, "backup");
                    line = CrashState.backupLine(out);
                } catch (Exception e) {
                    line = CrashState.backupError(e.getMessage());
                }
                final String fLine = line;
                a.runOnUiThread(() -> {
                    backupRunning = false;
                    backupDone = fLine.startsWith("Backup done");
                    backupText = fLine;
                    backup.setVisibility(View.VISIBLE);
                    backup.setText(fLine);
                    backup.setContentDescription(fLine);
                    save.setEnabled(!backupDone);
                });
            }, "qumi-crash-backup").start();
        });

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.TOP;
        lp.setMargins(dp(a, 8), dp(a, 8), dp(a, 8), dp(a, 8));
        host.addView(card, lp);
        card.bringToFront();
        attachedView = card;
        // Announce the crash card when it appears (issue #12).
        final String announce = A11yState.crashAnnouncement(info);
        card.post(() -> card.announceForAccessibility(announce));
        return true;
    }
}

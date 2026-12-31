package org.openfiddles.qumi;

import android.app.Activity;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * One small plain line at the top of a screen for the offline state
 * (issue #10). It shows the line from ConnectivityWatcher and hides
 * itself when there is nothing to say. No pop-up, no dialog.
 *
 * Issue #12: the line has a spoken label, wraps for large text, and
 * its state is announced when it appears or changes (offline line on,
 * back online), never repeated while it stays the same.
 */
public final class OfflineLine {
    private final Activity activity;
    private TextView view;
    private final A11yState.Announcer announcer = new A11yState.Announcer();
    private final ConnectivityWatcher.Listener listener = this::apply;

    public OfflineLine(Activity a) {
        this.activity = a;
    }

    private int dp(int v) {
        return A11yState.touchPx(v, activity.getResources().getDisplayMetrics().density);
    }

    /** Adds the line at index in parent (small line, same quiet look as the top bar). */
    public View attach(LinearLayout parent, int index) {
        TextView t = new TextView(activity);
        t.setTextSize(13); // sp: grows with the phone font scale
        t.setTextColor(Appearance.muted(activity));
        t.setPadding(dp(16), dp(8), dp(16), dp(8));
        t.setGravity(Gravity.CENTER_VERTICAL);
        t.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        t.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        t.setVisibility(View.GONE);
        view = t;
        parent.addView(t, Math.min(Math.max(index, 0), parent.getChildCount()));
        apply(ConnectivityWatcher.currentLine(activity));
        return t;
    }

    /** Watch the network while this screen is on. */
    public void start() {
        ConnectivityWatcher.install(activity);
        ConnectivityWatcher.add(listener);
    }

    /** Stop watching when the screen goes away. */
    public void stop() {
        ConnectivityWatcher.remove(listener);
    }

    private void apply(final String line) {
        if (activity.isFinishing() || activity.isDestroyed()) return;
        activity.runOnUiThread(() -> {
            TextView t = view;
            if (t == null) return;
            if (line == null || line.isEmpty()) {
                announcer.clear();
                t.setVisibility(View.GONE);
            } else {
                t.setText(line);
                t.setContentDescription(line);
                t.setVisibility(View.VISIBLE);
                String speak = announcer.changed(A11yState.offlineAnnouncement(line));
                if (speak != null) t.announceForAccessibility(speak);
            }
        });
    }
}

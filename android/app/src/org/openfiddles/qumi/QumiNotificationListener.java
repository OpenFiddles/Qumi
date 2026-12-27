package org.openfiddles.qumi;
import android.app.Notification;
import android.os.Bundle;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;

/** Optional, OFF by default. Android only binds this after the user
 *  grants notification access in system Settings (tapped from Qumi
 *  Settings, after a plain-words warning). Even then nothing is
 *  recorded unless the in-app "learn from notifications" toggle is on,
 *  and queued text is only trained on while Qumi is asleep or the
 *  user forces it (QumiService.canTrainFromPermissions). */
public class QumiNotificationListener extends NotificationListenerService {
    private static volatile QumiNotificationListener instance;

    @Override public void onListenerConnected() { instance = this; }
    @Override public void onListenerDisconnected() { instance = null; }

    /** Assistant summary of currently active notifications. Only
     *  works when Android granted notification access AND the
     *  in-app opt-in is on; otherwise says so plainly. */
    public static String activeSummary(android.content.Context c, int limit) {
        if (!QumiService.prefs(c).getBoolean("assistant_read_notifications", false))
            return "Notification reading is off (opt-in toggle in Settings).";
        QumiNotificationListener self = instance;
        if (self == null)
            return "Android has not granted Qumi notification access. "
                    + "Grant it in Settings > Sensitive permissions (warned) first.";
        try {
            StatusBarNotification[] active = self.getActiveNotifications();
            if (active == null || active.length == 0)
                return "No active notifications right now.";
            StringBuilder sb = new StringBuilder("Active notifications:\n");
            int n = 0;
            for (StatusBarNotification sbn : active) {
                if (n >= limit) break;
                if (c.getPackageName().equals(sbn.getPackageName())) continue;
                Bundle ex = sbn.getNotification().extras;
                CharSequence title = ex.getCharSequence(Notification.EXTRA_TITLE);
                CharSequence text = ex.getCharSequence(Notification.EXTRA_TEXT);
                sb.append("• ").append(sbn.getPackageName()).append(": ")
                  .append(title == null ? "" : title + " — ")
                  .append(text == null ? "" : text).append("\n");
                n++;
            }
            return sb.toString();
        } catch (Exception e) {
            return "Notification summary failed: " + e.getMessage();
        }
    }

    @Override public void onNotificationPosted(StatusBarNotification sbn) {
        try {
            if (sbn == null || getPackageName().equals(sbn.getPackageName())) return;
            if (!QumiService.prefs(this).getBoolean("perm_learn_notifications", false)) return;
            Bundle ex = sbn.getNotification().extras;
            CharSequence title = ex.getCharSequence(Notification.EXTRA_TITLE);
            CharSequence text = ex.getCharSequence(Notification.EXTRA_TEXT);
            if (text == null) return;
            String line = sbn.getPackageName() + ": "
                + (title == null ? "" : title + " — ") + text;
            QumiService.queuePermissionText(this, "notification", line);
        } catch (Exception ignored) {}
    }
}

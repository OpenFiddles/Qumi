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

package org.openfiddles.qumi;
import android.accessibilityservice.AccessibilityService;
import android.view.accessibility.AccessibilityEvent;

/** Optional, OFF by default, stub on purpose. Android only binds this
 *  after the user enables it in system Accessibility Settings (tapped
 *  from Qumi Settings, after a plain-words warning). The config does
 *  NOT retrieve window content (canRetrieveWindowContent=false): only
 *  app package + event type are queued, and only if the in-app toggle
 *  is on. Reading actual screen text is a future, separately-consented
 *  step — not silently enabled here. */
public class QumiAccessibilityService extends AccessibilityService {
    @Override public void onAccessibilityEvent(AccessibilityEvent event) {
        try {
            if (event == null || event.getPackageName() == null) return;
            if (getPackageName().contentEquals(event.getPackageName())) return;
            if (!QumiService.prefs(this).getBoolean("perm_learn_screen", false)) return;
            if (event.getEventType() != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) return;
            QumiService.queuePermissionText(this, "screen",
                "opened app " + event.getPackageName());
        } catch (Exception ignored) {}
    }
    @Override public void onInterrupt() {}
}

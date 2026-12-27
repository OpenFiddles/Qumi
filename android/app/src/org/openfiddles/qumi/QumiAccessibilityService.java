package org.openfiddles.qumi;
import android.accessibilityservice.AccessibilityService;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import java.util.ArrayDeque;

/** Optional, OFF by default. Android only binds this after the user
 *  enables it in system Accessibility Settings (tapped from Qumi
 *  Settings, after a plain-words warning). Two separate opt-ins:
 *   - perm_learn_screen: queue "opened app <package>" only.
 *   - perm_learn_screen_text: ALSO read visible screen text.
 *  The config declares canRetrieveWindowContent=true because
 *  Android requires it in the config before text can ever be read;
 *  the code still reads NO text unless the second toggle is on.
 *  Queued text trains only while she sleeps or forced. This is
 *  exactly the capability spyware abuses — hence warnings, off by
 *  default, and unofficial-build warnings in Settings. */
public class QumiAccessibilityService extends AccessibilityService {
    private long lastTextAt = 0;
    private String lastTextHash = "";

    @Override public void onAccessibilityEvent(AccessibilityEvent event) {
        try {
            if (event == null || event.getPackageName() == null) return;
            if (getPackageName().contentEquals(event.getPackageName())) return;
            android.content.SharedPreferences p = QumiService.prefs(this);
            boolean learnApp = p.getBoolean("perm_learn_screen", false);
            boolean learnText = p.getBoolean("perm_learn_screen_text", false);
            if (!learnApp && !learnText) return;
            if (event.getEventType() != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED
                    && event.getEventType() != AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
                return;
            if (learnApp
                    && event.getEventType() == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) {
                QumiService.queuePermissionText(this, "screen",
                        "opened app " + event.getPackageName());
            }
            if (learnText) {
                long now = System.currentTimeMillis();
                if (now - lastTextAt < 10_000) return; // throttle hard
                lastTextAt = now;
                String text = visibleText();
                if (text.isEmpty()) return;
                String hash = String.valueOf(text.hashCode());
                if (hash.equals(lastTextHash)) return;
                lastTextHash = hash;
                QumiService.queuePermissionText(this, "screen-text",
                        event.getPackageName() + ": " + text);
            }
        } catch (Exception ignored) {}
    }

    /** Visible text from the active window, capped. Only called
     *  when the screen-text opt-in is on. Password fields skipped. */
    private String visibleText() {
        AccessibilityNodeInfo root = getRootInActiveWindow();
        if (root == null) return "";
        StringBuilder sb = new StringBuilder();
        ArrayDeque<AccessibilityNodeInfo> stack = new ArrayDeque<>();
        stack.push(root);
        int visited = 0;
        while (!stack.isEmpty() && visited < 400 && sb.length() < 480) {
            AccessibilityNodeInfo node = stack.pop();
            visited++;
            if (node.isPassword()) continue;
            CharSequence t = node.getText();
            if (t != null && t.length() > 0) {
                if (sb.length() > 0) sb.append(" · ");
                sb.append(t);
            }
            for (int i = node.getChildCount() - 1; i >= 0; i--) {
                AccessibilityNodeInfo child = node.getChild(i);
                if (child != null) stack.push(child);
            }
        }
        return sb.toString().trim();
    }

    @Override public void onInterrupt() {}
}

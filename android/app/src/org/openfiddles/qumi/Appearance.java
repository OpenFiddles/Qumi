package org.openfiddles.qumi;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.os.Build;

/** Native appearance (v0.8): the whole main UI is native now
 *  (Compose Material 3 / Material You, or this Java fallback with
 *  the same palette). Dynamic color on Android 12+ via the
 *  system_accent1 palette, else Ember baby-sky + softened orange.
 *  Solid colors only — no liquid glass on phone. Sleep state gets
 *  a purple/blue night palette with stars drawn by the UI. */
public final class Appearance {
    private Appearance() {}
    public static SharedPreferences prefs(Context c) { return QumiService.prefs(c); }
    /** "system" | "light" | "dark" */
    public static String mode(Context c) { return prefs(c).getString("appearance_mode", "system"); }
    /** "dynamic" | "ember" | "sky" | "grape" | "mint" */
    public static String accentName(Context c) { return prefs(c).getString("appearance_accent", "dynamic"); }
    public static boolean dynamicAvailable() { return Build.VERSION.SDK_INT >= 31; }
    public static boolean isDark(Context c) {
        String m = mode(c);
        if ("dark".equals(m)) return true;
        if ("light".equals(m)) return false;
        int night = c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return night == Configuration.UI_MODE_NIGHT_YES;
    }
    public static int accent(Context c) {
        String a = accentName(c);
        if ("dynamic".equals(a) && dynamicAvailable()) {
            try {
                return c.getColor(isDark(c)
                    ? android.R.color.system_accent1_200
                    : android.R.color.system_accent1_600);
            } catch (Exception ignored) {}
        }
        switch (a) {
            case "sky": return 0xFF2E9BE6;
            case "grape": return 0xFF7B5CD6;
            case "mint": return 0xFF1FA37A;
            default: return 0xFFF07840; // softened fiery Ember orange
        }
    }
    public static int background(Context c) { return isDark(c) ? 0xFF141A22 : 0xFFDFF2FE; }
    public static int surface(Context c) { return isDark(c) ? 0xFF1E2733 : 0xFFFFFFFF; }
    public static int text(Context c) { return isDark(c) ? 0xFFF2F6FA : 0xFF1D2B3A; }
    public static int muted(Context c) { return isDark(c) ? 0xFFA9BCCB : 0xFF5F7488; }
    public static String describe(Context c) {
        return "Native Material 3: " + mode(c) + " mode, accent " + accentName(c)
            + (dynamicAvailable() ? " (Material You dynamic color, Android 12+)"
                                  : " (Material You needs Android 12+; Ember palette fallback)")
            + ". No WebView in the main UI.";
    }
    // Sleep theme: deep purple/blue night (stars drawn by the UI).
    public static int sleepBackground() { return 0xFF141033; }
    public static int sleepSurface() { return 0xFF241B4D; }
    public static int sleepAccent() { return 0xFF9D8CFF; }
    public static int sleepText() { return 0xFFEDE9FF; }
    public static boolean materialYou(Context c) {
        return "dynamic".equals(accentName(c)) && dynamicAvailable();
    }
}

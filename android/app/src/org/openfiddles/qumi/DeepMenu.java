package org.openfiddles.qumi;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.provider.Settings;

/**
 * ADB / Shizuku deep menu helpers. Honest scope: Qumi can detect
 * Shizuku, read Android's own developer-settings flags, and open
 * the right system screens. Qumi cannot pair itself, cannot grant
 * itself permissions, and does not bundle the Shizuku API library
 * (so "Shizuku running/binder alive" is checked the only way an
 * app without the API can: package presence + letting the user
 * open Shizuku, where pairing/starting actually happens).
 * No bypasses, ever.
 */
public final class DeepMenu {
    private DeepMenu() {}

    public static final String SHIZUKU_PKG = "moe.shizuku.privileged.api";

    public static boolean shizukuInstalled(Context c) {
        try { c.getPackageManager().getPackageInfo(SHIZUKU_PKG, 0); return true; }
        catch (Exception e) { return false; }
    }

    public static String shizukuVersion(Context c) {
        try {
            PackageInfo pi = c.getPackageManager().getPackageInfo(SHIZUKU_PKG, 0);
            return pi.versionName == null ? "?" : pi.versionName;
        } catch (Exception e) { return null; }
    }

    public static boolean devOptionsOn(Context c) {
        try {
            return Settings.Global.getInt(c.getContentResolver(),
                    Settings.Global.DEVELOPMENT_SETTINGS_ENABLED, 0) == 1;
        } catch (Exception e) { return false; }
    }

    public static boolean adbOn(Context c) {
        try {
            return Settings.Global.getInt(c.getContentResolver(),
                    Settings.Global.ADB_ENABLED, 0) == 1;
        } catch (Exception e) { return false; }
    }

    /** Wireless debugging flag (Android 11+; key may be absent). */
    public static Boolean wirelessDebuggingOn(Context c) {
        if (Build.VERSION.SDK_INT < 30) return null;
        try {
            int v = Settings.Global.getInt(c.getContentResolver(), "adb_wifi_enabled", -1);
            return v < 0 ? null : v == 1;
        } catch (Exception e) { return null; }
    }

    public static String statusText(Context c) {
        StringBuilder sb = new StringBuilder();
        sb.append("Developer options: ").append(devOptionsOn(c) ? "ON" : "off")
          .append(" · USB debugging (adb): ").append(adbOn(c) ? "ON" : "off");
        Boolean wifi = wirelessDebuggingOn(c);
        sb.append(" · Wireless debugging: ")
          .append(wifi == null ? "unknown (check in Developer options)"
                  : wifi ? "ON" : "off");
        sb.append("\nShizuku: ");
        if (shizukuInstalled(c)) {
            sb.append("installed (v").append(shizukuVersion(c)).append("). ")
              .append("Open Shizuku to start/pair it — Qumi has no Shizuku API "
                      + "library bundled, so she cannot use its binder or check "
                      + "whether its server is running from here.");
        } else {
            sb.append("not installed. Qumi does not bundle or download Shizuku; "
                    + "get it from its official source if you want it.");
        }
        sb.append("\nPairing always happens in Android/Shizuku with a code YOU "
                + "type there. Qumi cannot pair itself or grant itself anything.");
        return sb.toString();
    }

    public static Intent devOptionsIntent() {
        return new Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS);
    }

    /** Wireless debugging settings (Android 11+ action; caller
     *  falls back to Developer options if it does not resolve). */
    public static Intent wirelessDebuggingIntent() {
        return new Intent("android.settings.WIRELESS_DEBUGGING_SETTINGS");
    }

    public static Intent shizukuLaunchIntent(Context c) {
        return c.getPackageManager().getLaunchIntentForPackage(SHIZUKU_PKG);
    }

    public static String pairingInstructions() {
        return "Wireless debugging pairing, step by step:\n"
                + "1. Open Developer options (button below). Missing? "
                + "Settings > About phone > tap Build number 7 times.\n"
                + "2. Turn on Wireless debugging.\n"
                + "3. Tap 'Pair device with pairing code' — Android shows "
                + "an IP:port and a 6-digit code.\n"
                + "4. On your computer: adb pair <ip:port> and type the code.\n"
                + "5. Then: adb connect <ip:port from the main Wireless "
                + "debugging screen>.\n"
                + "For Shizuku without a computer: open Shizuku > Start via "
                + "Wireless debugging > Pairing, and type the code from "
                + "Android's pairing screen into Shizuku's notification.";
    }
}

package org.openfiddles.qumi;

import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.util.ArrayList;
import java.util.List;

/** v0.8 permission catalog: every new capability is a declared,
 *  OFF-by-default, warned stub. Nothing here grants anything by
 *  itself — Android's own prompt / system Settings is always the
 *  gate, denial means the feature stays off, and Qumi never
 *  bypasses an Android denial.
 *
 *  "Ignore permission warnings" consent: a user may silence the
 *  in-app warnings for one permission only after TEN escalating
 *  warning dialogs. After the tenth, the ignore switch is
 *  locked-enabled (it cannot be toggled back in-app) — but the
 *  feature itself still only works if Android actually granted
 *  the permission. Locked ignore + Android denial = still off. */
public final class PermissionCatalog {
    private PermissionCatalog() {}

    public static final int IGNORE_WARNINGS = 10;

    public static final class Spec {
        public final String id, label, why, permission; // permission may be null (intent-only)
        public final String settingsAction; // special-access Settings action, may be null
        public final boolean ageGatedTeenPlus;
        /** The assistant feature this permission exists for. Every
         *  entry must name one — no permission without a purpose.
         *  Pointless ones (premium SMS, VR helper) were cut. */
        public final String assistantFeature;
        public Spec(String id, String label, String why, String permission,
                    String settingsAction, boolean ageGatedTeenPlus,
                    String assistantFeature) {
            this.id = id; this.label = label; this.why = why;
            this.permission = permission; this.settingsAction = settingsAction;
            this.ageGatedTeenPlus = ageGatedTeenPlus;
            this.assistantFeature = assistantFeature;
        }

        /** One plain sentence for the first-run guide: what it does for her. */
        public String firstRunWhy() {
            switch (id) {
                case "screen_stream": return "I can see your screen while you share it, so I can help with what is on it.";
                case "notifications": return "I can send you a reminder or a nudge when I have something to say.";
                case "files": return "I can look at photos or files you pick, so I can learn from them.";
                case "mic": return "You can talk to me with your voice when you tap the microphone.";
                case "camera": return "I can look at a photo you take, so I can see what you show me.";
                case "email": return "I can open your mail app with a draft for you to check and send.";
                case "car": return "I can show a small Qumi screen in Android Auto when you drive.";
                case "body_sensors": return "I can feel your heart rate so I can check how you are doing.";
                case "activity": return "I can tell when you walk or move, so I can keep my nudges quiet.";
                case "overlay": return "A small Qumi bubble can float over other apps and open me when you tap it.";
                case "modes": return "I can stay quiet when your phone is in Focus or Do Not Disturb mode.";
                case "media_output": return "I can pick which speaker or headphones my voice plays on.";
                case "pip": return "I can stay in a small window while you use another app.";
                case "install_apps": return "I can hand my own update to Android's install screen for you.";
                case "alarms": return "I can set reminders at an exact time instead of a rough time.";
                case "fullscreen_notif": return "I can show an urgent alert across the whole screen, like a call.";
                case "wifi": return "I can see Wi-Fi state so I can explain the local dashboard link.";
                default: return assistantFeature;
            }
        }

        /** One plain sentence for the first-run guide: what it costs the person. */
        public String firstRunCost() {
            switch (id) {
                case "screen_stream": return "Android asks you every time, and your screen is recorded while you share it.";
                case "notifications": return "My reminders and alerts can interrupt you.";
                case "files": return "I can see the photos and files you allow, so pick only what you want to share.";
                case "mic": return "I can hear what you say while the microphone is on.";
                case "camera": return "I can use the camera only when you tap, but a photo can show private things.";
                case "email": return "I cannot read your inbox: you still check and send each message yourself.";
                case "car": return "It is a stub in this build, and Android Auto must also approve the app.";
                case "body_sensors": return "Heart data is very private, and this is only for people aged 13 or older.";
                case "activity": return "It shows your daily movement, and this is only for people aged 13 or older.";
                case "overlay": return "A floating window can trick taps or watch your screen, so Android hides it in special access.";
                case "modes": return "It lets me see and one day change your quiet-mode settings, and it is a stub now.";
                case "media_output": return "It may only work on some phones, and it is a stub now.";
                case "pip": return "Android controls this in its own settings, so nothing is granted here.";
                case "install_apps": return "Android always asks you to confirm each install, but this lets Qumi offer installs.";
                case "alarms": return "Your phone may wake at that exact minute, which uses a little battery.";
                case "fullscreen_notif": return "It can take over your whole screen, and it is a stub now.";
                case "wifi": return "It shows nearby Wi-Fi names on newer Android, and no scanning runs in this build now.";
                default: return why;
            }
        }
    }

    public static List<Spec> specs() {
        List<Spec> out = new ArrayList<>();
        out.add(new Spec("screen_stream", "Screen streaming (MediaProjection)",
            "Share/stream your screen to Qumi so she can see what you "
            + "see and help on-screen, like a real assistant. Android "
            + "shows its own screen-capture consent every session; "
            + "nothing is captured without it, and the system "
            + "recording indicator stays visible. The H.264 encoder "
            + "streams to this phone only by default (LAN is a separate "
            + "toggle + token), with a Stop action in the notification.",
            null, null, false,
            "Screen-streaming assistant: she sees your screen (with per-session consent) and helps"));
        out.add(new Spec("notifications", "Notifications",
            "Her nudges and assistant alerts when she decides to talk "
            + "first. Android 13+ asks; denied = no nudges.",
            "android.permission.POST_NOTIFICATIONS", null, false,
            "Assistant nudges, reminders, and alerts"));
        out.add(new Spec("files", "Photos/files (on tap)",
            "Pick files/photos for her to learn from or look at. "
            + "System picker works without this; the permission only "
            + "widens media access when you tap grant.",
            "android.permission.READ_MEDIA_IMAGES", null, false,
            "Assistant learns from / looks at files you share"));
        out.add(new Spec("mic", "Microphone (on tap)",
            "Voice talk with your assistant. Only while you tap mic; "
            + "no always-listening in this build.",
            "android.permission.RECORD_AUDIO", null, false,
            "Voice assistant input"));
        out.add(new Spec("camera", "Camera (on tap)",
            "Let her see a photo you take for her (vision bits). "
            + "Only on tap; no background camera.",
            "android.permission.CAMERA", null, false,
            "Vision assistant: show her what you see"));
        out.add(new Spec("email", "Email (read/send via your mail app)",
            "Android has no email permission to grant an app like Qumi. "
            + "This stub only opens your mail app with a draft you review "
            + "and send yourself. Qumi cannot read your inbox.",
            null, null, false, "Assistant drafts email in your mail app; you review and send"));
        out.add(new Spec("car", "Android Auto / car",
            "Lets a future Qumi car screen show on Android Auto and read "
            + "basic car state. Stub only in this build; Android Auto "
            + "also has to approve the app category.",
            "android.car.permission.CAR_SPEED", null, false, "Driving-mode assistant on Android Auto"));
        out.add(new Spec("body_sensors", "Body sensors",
            "Heart-rate and similar body sensors, so she can feel how "
            + "you are doing. Very personal health data, on-device only. "
            + "Age gate: teen+ only — do not enable for a child account.",
            "android.permission.BODY_SENSORS", null, true, "Assistant health context (heart rate) so she can check on you"));
        out.add(new Spec("activity", "Physical activity",
            "Step/activity recognition so she knows if you are moving. "
            + "On-device only. Age gate: teen+ only.",
            "android.permission.ACTIVITY_RECOGNITION", null, true, "Assistant knows if you are walking/moving; quieter nudges"));
        out.add(new Spec("overlay", "Draw over other apps",
            "A floating Qumi bubble over other apps. This can also be "
            + "abused to spy or trick taps, which is why Android hides "
            + "it in special-access Settings. The bubble itself only "
            + "opens Qumi; it reads and captures nothing.",
            "android.permission.SYSTEM_ALERT_WINDOW",
            Settings.ACTION_MANAGE_OVERLAY_PERMISSION, false, "Floating Qumi bubble assistant over other apps"));
        out.add(new Spec("modes", "Modes / Do Not Disturb access",
            "Lets Qumi respect (and one day request) Focus/DND modes so "
            + "she stays quiet when you do. Android asks in special "
            + "Settings. Stub only.",
            "android.permission.ACCESS_NOTIFICATION_POLICY",
            Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS, false, "Assistant respects Focus/Do Not Disturb modes"));
        out.add(new Spec("media_output", "Media output control",
            "Choose which speaker/headphones her voice uses. Stub only; "
            + "Android may only grant this to system/media apps.",
            "android.permission.MEDIA_CONTENT_CONTROL", null, false, "Assistant voice goes to the speaker/headphones you pick"));
        out.add(new Spec("pip", "Picture-in-picture",
            "Keep a small Qumi window while you use other apps. No "
            + "runtime permission exists for PiP; Android controls it "
            + "per-app in Settings. Use the PiP button in chat (handy "
            + "while screen streaming).",
            null, "android.settings.PICTURE_IN_PICTURE_SETTINGS", false, "Mini Qumi assistant window while you use other apps"));
        out.add(new Spec("install_apps", "Install unknown apps",
            "Lets Qumi hand an APK (like her own update) to Android's "
            + "installer. Android always shows its own confirmation; "
            + "Qumi can never install silently. Off unless you allow "
            + "it in special-access Settings.",
            "android.permission.REQUEST_INSTALL_PACKAGES",
            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, false, "Assistant hands her own updates to Android's installer"));
        out.add(new Spec("alarms", "Exact alarms",
            "Wake-up/reminder alarms at an exact time. Android 12+ "
            + "asks in special-access Settings. Without it reminders "
            + "still fire, just approximately — and Qumi says so.",
            "android.permission.SCHEDULE_EXACT_ALARM",
            "android.settings.REQUEST_SCHEDULE_EXACT_ALARM", false, "Assistant reminders/alarms at an exact time"));
        out.add(new Spec("fullscreen_notif", "Full-screen notifications",
            "Incoming-call-style full-screen alerts for urgent nudges. "
            + "Android 14+ grants this sparingly. Stub only.",
            "android.permission.USE_FULL_SCREEN_INTENT",
            "android.settings.MANAGE_APP_USE_FULL_SCREEN_INTENT", false, "Urgent assistant alerts (call-style) only"));
        out.add(new Spec("wifi", "Wi-Fi state / nearby Wi-Fi",
            "See Wi-Fi state (and, on Android 13+, nearby Wi-Fi "
            + "devices) so the LAN dashboard can explain itself. "
            + "Stub only; no scanning runs in this build.",
            Build.VERSION.SDK_INT >= 33
                ? "android.permission.NEARBY_WIFI_DEVICES"
                : "android.permission.ACCESS_WIFI_STATE", null, false, "Assistant hosts/explains the LAN dashboard on your Wi-Fi"));
        return out;
    }

    public static boolean granted(Context c, Spec s) {
        if (s.permission == null) return false; // intent-only stubs
        if ("overlay".equals(s.id))
            return Build.VERSION.SDK_INT < 23 || Settings.canDrawOverlays(c);
        if ("install_apps".equals(s.id))
            return Build.VERSION.SDK_INT < 26
                    || c.getPackageManager().canRequestPackageInstalls();
        if ("alarms".equals(s.id) && Build.VERSION.SDK_INT >= 31) {
            android.app.AlarmManager am =
                    c.getSystemService(android.app.AlarmManager.class);
            return am != null && am.canScheduleExactAlarms();
        }
        if ("modes".equals(s.id)) {
            android.app.NotificationManager nm =
                    c.getSystemService(android.app.NotificationManager.class);
            return nm != null && nm.isNotificationPolicyAccessGranted();
        }
        return c.checkSelfPermission(s.permission) == PackageManager.PERMISSION_GRANTED;
    }

    /** Intent that asks Android (never Qumi) for this capability. */
    public static Intent requestIntent(Context c, Spec s) {
        if ("email".equals(s.id)) {
            Intent i = new Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:"));
            i.putExtra(Intent.EXTRA_SUBJECT, "From Qumi (you review and send)");
            return i;
        }
        if (s.settingsAction != null) {
            Intent i = new Intent(s.settingsAction);
            // Per-app variants take a package: URI; harmless if ignored
            // by the generic list screens.
            try { i.setData(Uri.parse("package:" + c.getPackageName())); }
            catch (Exception ignored) {}
            return i;
        }
        return null; // runtime permission: caller uses requestPermissions
    }

    // ---- ignore-warnings consent (10 escalating dialogs) ----

    private static SharedPreferences prefs(Context c) { return QumiService.prefs(c); }

    public static boolean ignoreLocked(Context c, String id) {
        return prefs(c).getBoolean("perm_ignore_locked_" + id, false);
    }
    public static int ignoreCount(Context c, String id) {
        return prefs(c).getInt("perm_ignore_count_" + id, 0);
    }
    /** Record one confirmed warning. Returns true when the tenth
     *  confirmation locks ignore-enabled. */
    public static boolean confirmIgnoreWarning(Context c, String id) {
        int n = ignoreCount(c, id) + 1;
        boolean locked = n >= IGNORE_WARNINGS;
        prefs(c).edit().putInt("perm_ignore_count_" + id, n)
                .putBoolean("perm_ignore_locked_" + id, locked).apply();
        return locked;
    }
    /** Feature may run only when Android granted it. Ignore-lock
     *  silences warnings; it never substitutes for a grant. */
    public static boolean featureActive(Context c, Spec s) {
        return granted(c, s);
    }

    public static String escalatingWarning(Spec s, int step) {
        String[] levels = {
            "Warning 1 of 10: " + s.label + " is off by default for a reason. " + s.why,
            "Warning 2 of 10: silencing warnings does not grant anything. Android still decides.",
            "Warning 3 of 10: if Android denied " + s.label + ", it stays OFF even after all 10 warnings.",
            "Warning 4 of 10: unofficial Qumi builds could abuse this. Only continue on the official OpenFiddles build.",
            "Warning 5 of 10: halfway. You can stop now and nothing changes.",
            "Warning 6 of 10: after warning 10 this ignore switch locks ON in the app. It cannot be toggled back here.",
            "Warning 7 of 10: locked ignore only silences Qumi's own warnings. Android's prompts and denials still apply in full.",
            "Warning 8 of 10: " + (s.ageGatedTeenPlus
                ? "This one is age-gated teen+. Do not enable it for a child."
                : "Think about who else uses this phone before continuing."),
            "Warning 9 of 10: last chance to back out with no change.",
            "Warning 10 of 10: final confirmation. Ignore-warnings for " + s.label
                + " will lock enabled. The feature itself works ONLY if Android granted it.",
        };
        return levels[Math.max(0, Math.min(step - 1, levels.length - 1))];
    }
}

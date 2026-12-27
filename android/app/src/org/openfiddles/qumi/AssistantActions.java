package org.openfiddles.qumi;

import android.Manifest;
import android.app.AlarmManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.CallLog;
import android.provider.Telephony;
import org.json.JSONArray;
import org.json.JSONObject;
import java.util.ArrayList;
import java.util.List;

/**
 * Real assistant actions, each gated by Android's own grant and an
 * in-app opt-in, all OFF by default:
 *  - alarms/reminders via AlarmManager (exact only if Android
 *    granted SCHEDULE_EXACT_ALARM; otherwise inexact + honest note)
 *  - location on tap only (single fix, never background tracking)
 *  - SMS / call log READ-ONLY summaries. There is deliberately no
 *    send path here and no premium-SMS path anywhere in Qumi.
 *  - Termux RUN_COMMAND intent, only when Termux is installed AND
 *    its permission was granted; command text is user-typed.
 * Training use of anything read here still goes through the
 * asleep-or-forced queue (QumiService.queuePermissionText) and
 * only when the matching learn toggle is on.
 */
public final class AssistantActions {
    private AssistantActions() {}

    // ---------- alarms / reminders ----------

    public static final class Reminder {
        public int id; public long atMillis; public String label; public boolean exact;
    }

    private static JSONArray remindersJson(Context c) {
        try {
            return new JSONArray(QumiService.prefs(c).getString("reminders", "[]"));
        } catch (Exception e) { return new JSONArray(); }
    }

    private static void saveReminders(Context c, JSONArray arr) {
        QumiService.prefs(c).edit().putString("reminders", arr.toString()).apply();
    }

    public static List<Reminder> reminders(Context c) {
        List<Reminder> out = new ArrayList<>();
        JSONArray arr = remindersJson(c);
        long now = System.currentTimeMillis();
        for (int i = 0; i < arr.length(); i++) {
            JSONObject o = arr.optJSONObject(i);
            if (o == null) continue;
            Reminder r = new Reminder();
            r.id = o.optInt("id"); r.atMillis = o.optLong("at");
            r.label = o.optString("label", "Reminder"); r.exact = o.optBoolean("exact");
            if (r.atMillis > now - 60_000) out.add(r);
        }
        return out;
    }

    public static boolean canExactAlarm(Context c) {
        if (Build.VERSION.SDK_INT < 31) return true;
        AlarmManager am = c.getSystemService(AlarmManager.class);
        return am != null && am.canScheduleExactAlarms();
    }

    /** Schedule a reminder. Returns a plain-words result. */
    public static String scheduleReminder(Context c, long atMillis, String label) {
        if (atMillis <= System.currentTimeMillis())
            return "That time is already past — pick a future time.";
        int id = (int) (System.currentTimeMillis() % 1_000_000) + 1000;
        boolean exact = canExactAlarm(c);
        AlarmManager am = c.getSystemService(AlarmManager.class);
        PendingIntent pi = reminderIntent(c, id, label);
        try {
            if (exact) {
                am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, pi);
            } else {
                // Android has not granted exact alarms: inexact window,
                // and we say so instead of pretending precision.
                am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, pi);
            }
        } catch (SecurityException e) {
            return "Android refused the alarm: " + e.getMessage()
                    + " Grant Exact alarms in Settings > More permissions.";
        }
        JSONArray arr = remindersJson(c);
        try {
            arr.put(new JSONObject().put("id", id).put("at", atMillis)
                    .put("label", label).put("exact", exact));
        } catch (Exception ignored) {}
        saveReminders(c, arr);
        return "Reminder set for " + new java.util.Date(atMillis)
                + (exact ? " (exact alarm)." : " (approximate — exact-alarm "
                + "permission is off, Android may shift it a few minutes).");
    }

    public static String cancelReminder(Context c, int id) {
        AlarmManager am = c.getSystemService(AlarmManager.class);
        am.cancel(reminderIntent(c, id, ""));
        JSONArray arr = remindersJson(c);
        JSONArray kept = new JSONArray();
        for (int i = 0; i < arr.length(); i++) {
            JSONObject o = arr.optJSONObject(i);
            if (o != null && o.optInt("id") != id) kept.put(o);
        }
        saveReminders(c, kept);
        return "Reminder cancelled.";
    }

    private static PendingIntent reminderIntent(Context c, int id, String label) {
        Intent i = new Intent(c, AlarmReceiver.class);
        i.setAction("org.openfiddles.qumi.REMINDER");
        i.putExtra("id", id);
        i.putExtra("label", label == null ? "Reminder" : label);
        return PendingIntent.getBroadcast(c, id, i,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    /** Fires the reminder notification. Also re-arms nothing:
     *  reminders are one-shot by design. */
    public static class AlarmReceiver extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent intent) {
            String label = intent.getStringExtra("label");
            int id = intent.getIntExtra("id", 61);
            android.app.NotificationManager nm =
                    c.getSystemService(android.app.NotificationManager.class);
            if (Build.VERSION.SDK_INT >= 26) {
                nm.createNotificationChannel(new android.app.NotificationChannel(
                        "qumi-reminders", "Qumi reminders",
                        android.app.NotificationManager.IMPORTANCE_HIGH));
            }
            PendingIntent open = PendingIntent.getActivity(c, id,
                    new Intent(c, MainActivity.class),
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
            android.app.Notification.Builder nb = Build.VERSION.SDK_INT >= 26
                    ? new android.app.Notification.Builder(c, "qumi-reminders")
                    : new android.app.Notification.Builder(c);
            android.app.Notification n = nb
                    .setContentTitle("Qumi reminder")
                    .setContentText(label == null ? "Reminder" : label)
                    .setStyle(new android.app.Notification.BigTextStyle()
                            .bigText(label == null ? "Reminder" : label))
                    .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
                    .setContentIntent(open)
                    .setAutoCancel(true)
                    .build();
            if (Build.VERSION.SDK_INT < 33
                    || c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                            == PackageManager.PERMISSION_GRANTED) {
                nm.notify(6000 + (id % 1000), n);
            }
            // Drop it from the stored list.
            JSONArray arr = remindersJson(c);
            JSONArray kept = new JSONArray();
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o != null && o.optInt("id") != id) kept.put(o);
            }
            saveReminders(c, kept);
        }
    }

    // ---------- location on tap ----------

    public interface LocationCallback { void onLocation(String text); }

    /** Single fix, only when tapped and permission already granted.
     *  Never starts background tracking. */
    public static void locationOnce(Context c, LocationCallback cb) {
        boolean fine = c.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)
                == PackageManager.PERMISSION_GRANTED;
        boolean coarse = c.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION)
                == PackageManager.PERMISSION_GRANTED;
        if (!fine && !coarse) {
            cb.onLocation("Location permission is off. Grant it in "
                    + "Settings > Sensitive permissions first — Qumi never "
                    + "tracks in the background, this is tap-only.");
            return;
        }
        LocationManager lm = c.getSystemService(LocationManager.class);
        String provider = fine && lm.isProviderEnabled(LocationManager.GPS_PROVIDER)
                ? LocationManager.GPS_PROVIDER
                : (lm.isProviderEnabled(LocationManager.NETWORK_PROVIDER)
                        ? LocationManager.NETWORK_PROVIDER : LocationManager.PASSIVE_PROVIDER);
        try {
            Location last = lm.getLastKnownLocation(provider);
            if (last != null && System.currentTimeMillis() - last.getTime() < 5 * 60_000) {
                cb.onLocation(describe(last));
                return;
            }
            lm.requestSingleUpdate(provider, new LocationListener() {
                @Override public void onLocationChanged(Location loc) {
                    cb.onLocation(describe(loc));
                }
                @Override public void onProviderDisabled(String p) {
                    cb.onLocation("Location provider " + p + " is off in Android Settings.");
                }
                @Override public void onProviderEnabled(String p) {}
                @Override public void onStatusChanged(String p, int s, Bundle e) {}
            }, null);
            cb.onLocation("Asking " + provider + " for one fix…");
        } catch (SecurityException e) {
            cb.onLocation("Android refused location: " + e.getMessage());
        }
    }

    private static String describe(Location loc) {
        return String.format(java.util.Locale.US,
                "Location: %.5f, %.5f (±%.0f m, %s). Tap-only fix, not tracked.",
                loc.getLatitude(), loc.getLongitude(),
                loc.hasAccuracy() ? loc.getAccuracy() : -1f, loc.getProvider());
    }

    // ---------- SMS / call log: read-only, opt-in ----------

    /** Recent SMS summary. Requires READ_SMS grant + opt-in toggle.
     *  Read-only: Qumi has no SMS send path in this class, and
     *  premium SMS is never sent by Qumi at all. */
    public static String smsSummary(Context c, int limit) {
        if (!QumiService.prefs(c).getBoolean("assistant_read_sms", false))
            return "SMS reading is off (opt-in toggle in Settings).";
        if (c.checkSelfPermission(Manifest.permission.READ_SMS)
                != PackageManager.PERMISSION_GRANTED)
            return "Android has not granted READ_SMS. Grant it in "
                    + "Settings > Sensitive permissions (warned) first.";
        StringBuilder sb = new StringBuilder("Recent texts (read-only):\n");
        try (Cursor cur = c.getContentResolver().query(
                Telephony.Sms.CONTENT_URI,
                new String[]{Telephony.Sms.ADDRESS, Telephony.Sms.BODY,
                        Telephony.Sms.DATE, Telephony.Sms.TYPE},
                null, null, Telephony.Sms.DATE + " DESC")) {
            int n = 0;
            while (cur != null && cur.moveToNext() && n < limit) {
                String addr = cur.getString(0);
                String body = cur.getString(1);
                if (body != null && body.length() > 120) body = body.substring(0, 120) + "…";
                sb.append("• ").append(addr == null ? "?" : addr)
                  .append(": ").append(body == null ? "" : body).append("\n");
                n++;
            }
            if (n == 0) sb.append("(none found)\n");
        } catch (Exception e) {
            return "SMS read failed: " + e.getMessage();
        }
        sb.append("Qumi cannot send SMS from here, and never sends premium SMS.");
        return sb.toString();
    }

    public static String callLogSummary(Context c, int limit) {
        if (!QumiService.prefs(c).getBoolean("assistant_read_calls", false))
            return "Call-log reading is off (opt-in toggle in Settings).";
        if (c.checkSelfPermission(Manifest.permission.READ_CALL_LOG)
                != PackageManager.PERMISSION_GRANTED)
            return "Android has not granted READ_CALL_LOG. Grant it in "
                    + "Settings > Sensitive permissions (warned) first.";
        StringBuilder sb = new StringBuilder("Recent calls (read-only):\n");
        try (Cursor cur = c.getContentResolver().query(
                CallLog.Calls.CONTENT_URI,
                new String[]{CallLog.Calls.NUMBER, CallLog.Calls.CACHED_NAME,
                        CallLog.Calls.DATE, CallLog.Calls.DURATION, CallLog.Calls.TYPE},
                null, null, CallLog.Calls.DATE + " DESC")) {
            int n = 0;
            while (cur != null && cur.moveToNext() && n < limit) {
                String who = cur.getString(1);
                if (who == null || who.isEmpty()) who = cur.getString(0);
                int type = cur.getInt(4);
                String kind = type == CallLog.Calls.INCOMING_TYPE ? "in"
                        : type == CallLog.Calls.OUTGOING_TYPE ? "out"
                        : type == CallLog.Calls.MISSED_TYPE ? "missed" : "?";
                sb.append("• ").append(kind).append(" ").append(who == null ? "?" : who)
                  .append(" · ").append(new java.util.Date(cur.getLong(2)))
                  .append(" · ").append(cur.getLong(3)).append("s\n");
                n++;
            }
            if (n == 0) sb.append("(none found)\n");
        } catch (Exception e) {
            return "Call-log read failed: " + e.getMessage();
        }
        return sb.toString();
    }

    // ---------- Termux ----------

    public static boolean termuxInstalled(Context c) {
        try { c.getPackageManager().getPackageInfo("com.termux", 0); return true; }
        catch (Exception e) { return false; }
    }

    public static boolean termuxRunGranted(Context c) {
        return c.checkSelfPermission("com.termux.permission.RUN_COMMAND")
                == PackageManager.PERMISSION_GRANTED;
    }

    /** Ask Termux to run a user-typed command via its documented
     *  RUN_COMMAND intent. Only when Termux exists and granted;
     *  Termux additionally needs allow-external-apps=true in its
     *  own config, which Qumi cannot set. Output opens in Termux
     *  (background=false) so the user sees exactly what ran. */
    public static String runInTermux(Context c, String commandLine) {
        if (!termuxInstalled(c))
            return "Termux is not installed, so this is not offered. "
                    + "Install Termux from F-Droid if you want it.";
        if (!termuxRunGranted(c))
            return "Termux RUN_COMMAND permission is not granted. "
                    + "Grant it in Settings > Sensitive permissions first.";
        String cmd = commandLine == null ? "" : commandLine.trim();
        if (cmd.isEmpty()) return "Type a command first.";
        Intent i = new Intent("com.termux.RUN_COMMAND");
        i.setClassName("com.termux", "com.termux.app.RunCommandService");
        i.putExtra("com.termux.RUN_COMMAND_PATH", "/data/data/com.termux/files/usr/bin/bash");
        i.putExtra("com.termux.RUN_COMMAND_ARGUMENTS", new String[]{"-lc", cmd});
        i.putExtra("com.termux.RUN_COMMAND_WORKDIR", "/data/data/com.termux/files/home");
        i.putExtra("com.termux.RUN_COMMAND_BACKGROUND", false);
        i.putExtra("com.termux.RUN_COMMAND_SESSION_ACTION", "0");
        try {
            if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(i);
            else c.startService(i);
            return "Sent to Termux (visible session): " + cmd
                    + "\nIf nothing happens, set allow-external-apps=true in "
                    + "~/.termux/termux.properties inside Termux.";
        } catch (Exception e) {
            return "Termux refused: " + e.getMessage()
                    + " (allow-external-apps may be off in Termux).";
        }
    }

    /** Open the system SMS app with a draft the user reviews.
     *  This is the only "send" shape Qumi offers: user presses send. */
    public static Intent smsDraftIntent(String number, String body) {
        Intent i = new Intent(Intent.ACTION_SENDTO,
                Uri.parse("smsto:" + (number == null ? "" : number)));
        if (body != null) i.putExtra("sms_body", body);
        return i;
    }
}

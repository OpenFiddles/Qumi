package org.openfiddles.qumi;

import android.animation.ValueAnimator;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.PixelFormat;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.IBinder;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowManager;
import android.view.animation.OvershootInterpolator;
import android.widget.TextView;
import android.widget.Toast;

/**
 * Floating Qumi bubble (draw-over-other-apps). OFF by default:
 * Android's special-access grant (Settings.canDrawOverlays) is
 * the gate, requested from Settings with a warning first. Tap =
 * open Qumi, drag = move (springs to the nearest edge),
 * long-press = close the bubble. The foreground notification
 * says she is floating and offers Stop. The bubble itself reads
 * nothing and captures nothing — it is just a shortcut.
 */
public class BubbleService extends Service {
    public static final String ACTION_STOP = "org.openfiddles.qumi.BUBBLE_STOP";
    private static volatile boolean running = false;
    private WindowManager wm;
    private TextView bubble;
    private WindowManager.LayoutParams params;

    public static boolean isRunning() { return running; }
    public static boolean canDraw(Context c) {
        return Build.VERSION.SDK_INT < 23 || Settings.canDrawOverlays(c);
    }

    public static boolean start(Context c) {
        if (!canDraw(c)) return false;
        Intent i = new Intent(c, BubbleService.class);
        if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(i);
        else c.startService(i);
        QumiService.prefs(c).edit().putBoolean("bubble_enabled", true).apply();
        return true;
    }

    public static void stop(Context c) {
        QumiService.prefs(c).edit().putBoolean("bubble_enabled", false).apply();
        Intent i = new Intent(c, BubbleService.class);
        i.setAction(ACTION_STOP);
        try { c.startService(i); } catch (Exception ignored) {}
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_STOP.equals(intent.getAction())) {
            stopSelf();
            return START_NOT_STICKY;
        }
        if (!canDraw(this)) { stopSelf(); return START_NOT_STICKY; }
        if (running) return START_STICKY;
        startForegroundNote();
        showBubble();
        running = true;
        return START_STICKY;
    }

    private void startForegroundNote() {
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(new NotificationChannel(
                    "qumi-bubble", "Qumi bubble", NotificationManager.IMPORTANCE_LOW));
        }
        Intent stopIntent = new Intent(this, BubbleService.class);
        stopIntent.setAction(ACTION_STOP);
        PendingIntent stopPi = PendingIntent.getService(this, 51, stopIntent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder nb = Build.VERSION.SDK_INT >= 26
                ? new Notification.Builder(this, "qumi-bubble")
                : new Notification.Builder(this);
        Notification n = nb.setContentTitle("Qumi is floating")
                .setContentText("Tap her bubble to talk. Long-press the bubble to hide her.")
                .setSmallIcon(android.R.drawable.ic_dialog_info)
                .setOngoing(true)
                .addAction(new Notification.Action.Builder(null, "Hide bubble", stopPi).build())
                .build();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(51, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else startForeground(51, n);
    }

    private int dp(int v) {
        return (int) (v * getResources().getDisplayMetrics().density);
    }

    private void showBubble() {
        wm = getSystemService(WindowManager.class);
        bubble = new TextView(this);
        bubble.setText("Q");
        bubble.setTextSize(24);
        bubble.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        bubble.setTextColor(0xFFFFFFFF);
        bubble.setGravity(Gravity.CENTER);
        GradientDrawable bg = new GradientDrawable();
        bg.setShape(GradientDrawable.OVAL);
        bg.setColor(Appearance.accent(this));
        bg.setStroke(dp(2), 0xFFFFFFFF);
        bubble.setBackground(bg);
        bubble.setContentDescription("Qumi bubble. Tap to open Qumi, long-press to hide.");

        int type = Build.VERSION.SDK_INT >= 26
                ? WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
                : WindowManager.LayoutParams.TYPE_PHONE;
        params = new WindowManager.LayoutParams(
                dp(60), dp(60), type,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                PixelFormat.TRANSLUCENT);
        params.gravity = Gravity.TOP | Gravity.START;
        params.x = QumiService.prefs(this).getInt("bubble_x", dp(16));
        params.y = QumiService.prefs(this).getInt("bubble_y", dp(240));
        wm.addView(bubble, params);

        // Spring pop-in.
        bubble.setScaleX(0.3f); bubble.setScaleY(0.3f); bubble.setAlpha(0f);
        bubble.animate().scaleX(1f).scaleY(1f).alpha(1f).setDuration(420)
                .setInterpolator(new OvershootInterpolator(2.2f)).start();

        bubble.setOnTouchListener(new View.OnTouchListener() {
            private float downX, downY;
            private int startX, startY;
            private long downAt;
            private boolean moved;
            @Override public boolean onTouch(View v, MotionEvent e) {
                switch (e.getAction()) {
                    case MotionEvent.ACTION_DOWN:
                        downX = e.getRawX(); downY = e.getRawY();
                        startX = params.x; startY = params.y;
                        downAt = System.currentTimeMillis(); moved = false;
                        return true;
                    case MotionEvent.ACTION_MOVE: {
                        int dx = (int) (e.getRawX() - downX);
                        int dy = (int) (e.getRawY() - downY);
                        if (Math.abs(dx) + Math.abs(dy) > dp(10)) moved = true;
                        if (moved) {
                            params.x = startX + dx;
                            params.y = startY + dy;
                            try { wm.updateViewLayout(bubble, params); }
                            catch (Exception ignored) {}
                        }
                        return true;
                    }
                    case MotionEvent.ACTION_UP: {
                        long held = System.currentTimeMillis() - downAt;
                        if (!moved && held > 600) {
                            Toast.makeText(BubbleService.this,
                                    "Bubble hidden. Turn it back on in Settings.",
                                    Toast.LENGTH_SHORT).show();
                            stop(BubbleService.this);
                            return true;
                        }
                        if (!moved) {
                            Intent open = new Intent(BubbleService.this, MainActivity.class);
                            open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                                    | Intent.FLAG_ACTIVITY_SINGLE_TOP);
                            startActivity(open);
                            return true;
                        }
                        snapToEdge();
                        return true;
                    }
                    default:
                        return false;
                }
            }
        });
    }

    /** Spring (overshoot) snap to the nearest screen edge. */
    private void snapToEdge() {
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int targetX = (params.x + dp(30) < screenW / 2) ? dp(8) : screenW - dp(68);
        int targetY = Math.max(dp(40), Math.min(params.y, screenH - dp(120)));
        ValueAnimator anim = ValueAnimator.ofFloat(0f, 1f);
        final int fromX = params.x, fromY = params.y;
        anim.setDuration(380);
        anim.setInterpolator(new OvershootInterpolator(1.4f));
        anim.addUpdateListener(a -> {
            float t = (Float) a.getAnimatedValue();
            params.x = Math.round(fromX + (targetX - fromX) * t);
            params.y = Math.round(fromY + (targetY - fromY) * t);
            try { wm.updateViewLayout(bubble, params); } catch (Exception ignored) {}
        });
        anim.start();
        QumiService.prefs(this).edit()
                .putInt("bubble_x", targetX).putInt("bubble_y", targetY).apply();
    }

    @Override public void onDestroy() {
        running = false;
        if (bubble != null && wm != null) {
            try { wm.removeView(bubble); } catch (Exception ignored) {}
        }
        bubble = null;
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent i) { return null; }
}

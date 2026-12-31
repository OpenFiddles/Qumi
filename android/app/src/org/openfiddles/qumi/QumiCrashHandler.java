package org.openfiddles.qumi;

import android.content.Context;
import android.os.Looper;

import java.io.File;
import java.io.FileOutputStream;

/** Writes one small crash line (time, error type, last screen name)
 *  when the main thread dies, then hands the error to Android's own
 *  handler so the normal crash dialog still shows. Nothing is hidden
 *  and nothing is sent anywhere. */
public final class QumiCrashHandler {
    private static volatile String screen = "Main";
    private static volatile boolean installed = false;

    private QumiCrashHandler() {}

    /** Last screen that was in front. Crash note uses this name. */
    public static void setScreen(String name) {
        if (name != null) {
            String n = name.trim();
            if (!n.isEmpty()) screen = n;
        }
    }

    public static String screen() {
        return screen;
    }

    /** Installs once per process. Safe to call from QumiApp.onCreate. */
    public static void install(Context context) {
        if (installed) return;
        installed = true;
        final Context app = context.getApplicationContext();
        final Thread.UncaughtExceptionHandler previous =
                Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, error) -> {
            try {
                if (thread == Looper.getMainLooper().getThread()) {
                    String type = error == null ? "UnknownError"
                            : error.getClass().getSimpleName();
                    if (type == null || type.isEmpty()) type = "UnknownError";
                    String line = CrashState.formatLine(
                            System.currentTimeMillis(), type, screen);
                    File f = new File(app.getFilesDir(), CrashState.FILE_NAME);
                    try (FileOutputStream os = new FileOutputStream(f)) {
                        os.write((line + "\n").getBytes("UTF-8"));
                    }
                }
            } catch (Throwable ignored) {
                // Never hide or replace the real error.
            }
            if (previous != null) previous.uncaughtException(thread, error);
        });
    }
}

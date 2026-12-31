package org.openfiddles.qumi;

import android.app.Application;

/** Installs the crash note handler before any screen or service runs. */
public class QumiApp extends Application {
    @Override public void onCreate() {
        super.onCreate();
        QumiCrashHandler.install(this);
        ConnectivityWatcher.install(this);
    }
}

package org.openfiddles.qumi;

import android.content.Context;
import android.content.SharedPreferences;

/** SharedPreferences adapter for the pure-Java FirstRunState. */
final class FirstRunPrefs implements FirstRunState.Store {
    private final SharedPreferences p;

    FirstRunPrefs(Context c) {
        p = QumiService.prefs(c);
    }

    @Override public boolean getBoolean(String key, boolean fallback) {
        return p.getBoolean(key, fallback);
    }

    @Override public void putBoolean(String key, boolean value) {
        p.edit().putBoolean(key, value).apply();
    }

    @Override public String getString(String key, String fallback) {
        return p.getString(key, fallback);
    }

    @Override public void putString(String key, String value) {
        p.edit().putString(key, value).apply();
    }
}

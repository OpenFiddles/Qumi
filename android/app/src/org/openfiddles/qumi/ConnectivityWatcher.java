package org.openfiddles.qumi;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;

import java.util.concurrent.CopyOnWriteArrayList;

/**
 * The one connectivity listener for the app (issue #10). Installed once
 * from QumiApp; every screen shares it, so there is no second copy of
 * the network logic.
 *
 * It uses Android's own default network callback (ACCESS_NETWORK_STATE,
 * already in the manifest). No polling loop, no retry loop, no wake
 * lock, no network request of its own. It only reads the phone's real
 * network state and tells listeners which plain line to show.
 */
public final class ConnectivityWatcher {
    /** line is the line to show, or null when the line should be hidden. */
    public interface Listener {
        void onLine(String line);
    }

    private static final OfflineState.Banner banner = new OfflineState.Banner();
    private static final CopyOnWriteArrayList<Listener> listeners =
            new CopyOnWriteArrayList<>();
    private static final Handler mainHandler = new Handler(Looper.getMainLooper());
    private static ConnectivityManager cm;
    private static boolean installed = false;

    private static final Runnable HIDE = new Runnable() {
        @Override public void run() {
            publish(banner.tick(SystemClock.elapsedRealtime()));
        }
    };

    private ConnectivityWatcher() {}

    /** Install the shared callback once. Safe to call again. */
    public static synchronized void install(Context ctx) {
        if (installed) return;
        Context app = ctx.getApplicationContext();
        cm = (ConnectivityManager) app.getSystemService(Context.CONNECTIVITY_SERVICE);
        installed = true;
        if (cm == null) return;
        apply(onlineNow());
        try {
            cm.registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
                @Override public void onAvailable(Network network) {
                    apply(onlineNow());
                }
                @Override public void onLost(Network network) {
                    apply(onlineNow());
                }
                @Override public void onCapabilitiesChanged(Network network,
                        NetworkCapabilities caps) {
                    apply(onlineNow());
                }
            });
        } catch (Exception ignored) {
            // No callback on this phone: isOnline still reads the live state.
        }
    }

    /** Real state of the phone right now: usable network or not. */
    private static boolean onlineNow() {
        if (cm == null) return true; // cannot ask Android: never claim offline
        try {
            Network n = cm.getActiveNetwork();
            if (n == null) return false;
            NetworkCapabilities caps = cm.getNetworkCapabilities(n);
            return caps != null
                    && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                    && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED);
        } catch (Exception e) {
            return true;
        }
    }

    /** True when the phone has a usable network right now. */
    public static boolean isOnline(Context c) {
        if (c != null) install(c);
        return cm == null || onlineNow();
    }

    /** Line that belongs on screen right now, or null for hidden. */
    public static String currentLine(Context c) {
        if (c != null) install(c);
        return banner.current(SystemClock.elapsedRealtime());
    }

    private static void apply(boolean online) {
        String line = banner.onNetwork(online, SystemClock.elapsedRealtime());
        mainHandler.removeCallbacks(HIDE);
        if (OfflineState.BACK_ONLINE_LINE.equals(line)) {
            mainHandler.postDelayed(HIDE, OfflineState.BACK_ONLINE_MS);
        }
        publish(line);
    }

    private static void publish(final String line) {
        mainHandler.post(() -> {
            for (Listener l : listeners) l.onLine(line);
        });
    }

    /** Add a listener; it gets the current line once on the main thread. */
    public static void add(final Listener l) {
        if (l == null) return;
        listeners.add(l);
        mainHandler.post(() -> {
            if (listeners.contains(l)) {
                l.onLine(banner.current(SystemClock.elapsedRealtime()));
            }
        });
    }

    public static void remove(Listener l) {
        if (l != null) listeners.remove(l);
    }
}

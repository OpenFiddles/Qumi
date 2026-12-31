package org.openfiddles.qumi;

/**
 * Pure-Java wording and banner state for the offline line (issue #10).
 * No Android imports, so the desktop JDK test runs it directly.
 *
 * The line says plainly that the phone is offline and what still works
 * without a network. The banner shows the offline line while there is
 * no usable network, a short "back online" line when the network comes
 * back, then hides itself. Times come from the caller (monotonic
 * millis), so the test needs no network and no wall clock.
 */
public final class OfflineState {
    private OfflineState() {}

    /** One plain line for the top of the app when there is no usable network. */
    public static final String OFFLINE_LINE =
            "Qumi is offline. Talking to her, her memory, her diary and the backups still work.";

    /** One plain line for a few seconds after the network comes back. */
    public static final String BACK_ONLINE_LINE = "Qumi is back online.";

    /** Update check line when the phone is offline: skipped, not stuck. */
    public static final String UPDATE_SKIPPED_LINE =
            "Qumi update check: offline, so I cannot check for a release right now.";

    /** How long the "back online" line stays before it hides itself. */
    public static final long BACK_ONLINE_MS = 3000;

    /**
     * Null when a real update check may run; the skipped line when the
     * phone has no usable network. Nothing is queued for later.
     */
    public static String updateSkipLine(boolean online) {
        return online ? null : UPDATE_SKIPPED_LINE;
    }

    /** Banner state: offline line, short back-online line, then hidden. */
    public static final class Banner {
        private boolean known = false;
        private boolean online = true;
        private boolean showingBackOnline = false;
        private long backOnlineUntil = 0;

        /** Apply one real network state event. Returns the line to show, or null. */
        public synchronized String onNetwork(boolean nowOnline, long nowMs) {
            boolean wasKnown = known;
            boolean wasOnline = online;
            known = true;
            online = nowOnline;
            if (!nowOnline) {
                showingBackOnline = false;
                backOnlineUntil = 0;
                return OFFLINE_LINE;
            }
            if (wasKnown && !wasOnline) {
                showingBackOnline = true;
                backOnlineUntil = nowMs + BACK_ONLINE_MS;
                return BACK_ONLINE_LINE;
            }
            return current(nowMs);
        }

        /** Time-based update: hides the back-online line when its time is up. */
        public synchronized String tick(long nowMs) {
            if (showingBackOnline && nowMs >= backOnlineUntil) {
                showingBackOnline = false;
            }
            return current(nowMs);
        }

        /** Line to show right now, or null for hidden. */
        public synchronized String current(long nowMs) {
            if (!known) return null;
            if (!online) return OFFLINE_LINE;
            if (showingBackOnline && nowMs < backOnlineUntil) return BACK_ONLINE_LINE;
            return null;
        }
    }
}

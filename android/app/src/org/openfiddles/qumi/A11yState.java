package org.openfiddles.qumi;

/**
 * Pure-Java screen-reader labels, state announcements, touch-target
 * checks and scaled text sizes for issue #12. No Android imports, so
 * the desktop JDK test (A11yStateTest) runs it directly.
 *
 * Every label says what the thing does in plain words. No label reads
 * as a file name or a code word. Every touch target is at least 48dp
 * by 48dp. Text sizes are in sp so the phone font scale grows them.
 */
public final class A11yState {
    private A11yState() {}

    /** Smallest allowed touch target, in dp. */
    public static final int MIN_TOUCH_DP = 48;

    // ---- main screen: top bar, input row, navigation ----
    public static final String LABEL_MENU = "Open the menu";
    public static final String LABEL_NEW_CHAT = "Start a new chat";
    public static final String LABEL_MINI = "Show Qumi in a small floating window";
    public static final String LABEL_SETTINGS = "Open settings";
    public static final String LABEL_MIC = "Talk to Qumi with your voice";
    public static final String LABEL_UPLOAD = "Share a file with Qumi to learn from";
    public static final String LABEL_SEND = "Send your message";
    public static final String LABEL_NAV_CHAT = "Chat tab";
    public static final String LABEL_NAV_LIVE = "Live stats tab";
    public static final String LABEL_NAV_QBITS = "QBits tab";
    public static final String LABEL_NAV_SETTINGS = "Settings tab";

    // ---- drawer and pages ----
    public static final String LABEL_EXPORT = "Export her brain as a backup file";
    public static final String LABEL_IMPORT = "Import her brain from a backup file";
    public static final String LABEL_DRAWER_QBITS = "Open the QBits menu";
    public static final String LABEL_REFRESH_STATS = "Refresh her live stats";
    public static final String LABEL_TINY = "Copy her tiny glance";
    public static final String LABEL_COPY_CHUNK = "Copy this chunk name";
    public static final String LABEL_COPY_DASHBOARD = "Copy the LAN dashboard link";
    public static final String LABEL_CREATE_QBIT = "Create a QBit";
    public static final String LABEL_TALK_QUMI = "Talk to Qumi";

    // ---- crash card ----
    public static final String LABEL_SAVE_BACKUP = "Save a backup of her data";
    public static final String LABEL_START_QUMI = "Start Qumi and close this message";

    // ---- first-run guide ----
    public static final String LABEL_FIRST_START = "Start the setup";
    public static final String LABEL_FIRST_SKIP = "Skip the setup for now";
    public static final String LABEL_FIRST_USE_DEFAULT = "Use the default brain folder";
    public static final String LABEL_FIRST_CHOOSE_FOLDER = "Choose a brain folder";
    public static final String LABEL_FIRST_USE_FOLDER = "Use the chosen brain folder";
    public static final String LABEL_FIRST_TURN_ON = "Ask Android to turn this on";
    public static final String LABEL_FIRST_NEXT = "Go to the next step";
    public static final String LABEL_FIRST_SKIP_PERMISSION =
            "Skip this permission and leave it off";
    public static final String LABEL_FIRST_KEEP_QBITS_OFF =
            "Go to the next step and keep QBits off";
    public static final String LABEL_FIRST_OPEN_QUMI = "Finish setup and open Qumi";

    // ---- update card ----
    public static final String LABEL_CHECK_UPDATE = "Check GitHub for a Qumi update";
    public static final String LABEL_DOWNLOAD_UPDATE = "Download the Qumi update";
    public static final String LABEL_INSTALL_UPDATE =
            "Open Android's install screen for the update";

    // ---- model card ----
    public static final String LABEL_SHOW_MODELS = "Show model files Qumi can use";
    public static final String LABEL_MODEL_DOWNLOAD = "Download this model to the phone";
    public static final String LABEL_MODEL_REPLACE = "Replace this model on the phone";
    public static final String LABEL_CANCEL_MODEL_DOWNLOAD = "Cancel the model download";

    // ---- diary search and mood picker (issue #14) ----
    public static final String LABEL_DIARY_SEARCH = "Type words to search her diary";
    public static final String LABEL_DIARY_SEARCH_ACTION = "Search her diary for these words";
    public static final String LABEL_DIARY_REFRESH = "Refresh her newest diary lines";
    public static final String LABEL_DIARY_MOOD_LOW = "Show diary days with low mood";
    public static final String LABEL_DIARY_MOOD_MID = "Show diary days with mid mood";
    public static final String LABEL_DIARY_MOOD_HIGH = "Show diary days with high mood";

    // ---- restored chat and draft (issue #15) ----
    public static final String LABEL_CLEAR_DRAFT = "Clear the saved draft text";

    // ---- folded thinking card (issue #16) ----
    public static final String LABEL_THINKING_OPEN =
            "Qumi's thinking, folded. Tap to open it.";
    public static final String LABEL_THINKING_FOLD =
            "Qumi's thinking, open. Tap to fold it.";

    // ---- read a reply out loud (issue #17) ----
    public static final String LABEL_SPEAK_REPLY = "Read this reply out loud";
    public static final String LABEL_STOP_SPEAK = "Stop reading this reply";
    public static final String LABEL_TTS_SETTINGS =
            "Open the phone's text to speech settings";

    // ---- copy a reply with one tap (issue #18) ----
    public static final String LABEL_COPY_REPLY = "Copy this reply";

    // ---- past chats list (issue #19) ----
    public static final String LABEL_NAV_CHATS = "Chats tab";
    public static final String LABEL_CHATS = "Open the list of past chats";
    public static final String LABEL_OPEN_CHAT = "Open this chat";
    public static final String LABEL_DELETE_CHAT = "Delete this chat";

    // ---- search past chats (issue #20) ----
    public static final String LABEL_CHATS_SEARCH = "Search your past chats";

    // ---- pin a chat to the top (issue #21) ----
    public static final String LABEL_PIN_CHAT = "Pin this chat to the top";
    public static final String LABEL_UNPIN_CHAT = "Unpin this chat";

    private static final String[] ALL_LABELS = {
            LABEL_MENU, LABEL_NEW_CHAT, LABEL_MINI, LABEL_SETTINGS, LABEL_MIC,
            LABEL_UPLOAD, LABEL_SEND, LABEL_NAV_CHAT, LABEL_NAV_LIVE, LABEL_NAV_QBITS,
            LABEL_NAV_SETTINGS, LABEL_EXPORT, LABEL_IMPORT, LABEL_DRAWER_QBITS,
            LABEL_REFRESH_STATS, LABEL_TINY, LABEL_COPY_CHUNK, LABEL_COPY_DASHBOARD,
            LABEL_CREATE_QBIT, LABEL_TALK_QUMI, LABEL_SAVE_BACKUP, LABEL_START_QUMI,
            LABEL_FIRST_START, LABEL_FIRST_SKIP, LABEL_FIRST_USE_DEFAULT,
            LABEL_FIRST_CHOOSE_FOLDER, LABEL_FIRST_USE_FOLDER, LABEL_FIRST_TURN_ON,
            LABEL_FIRST_NEXT, LABEL_FIRST_SKIP_PERMISSION, LABEL_FIRST_KEEP_QBITS_OFF,
            LABEL_FIRST_OPEN_QUMI, LABEL_CHECK_UPDATE, LABEL_DOWNLOAD_UPDATE,
            LABEL_INSTALL_UPDATE, LABEL_SHOW_MODELS, LABEL_MODEL_DOWNLOAD,
            LABEL_MODEL_REPLACE, LABEL_CANCEL_MODEL_DOWNLOAD,
            LABEL_DIARY_SEARCH, LABEL_DIARY_SEARCH_ACTION, LABEL_DIARY_REFRESH,
            LABEL_DIARY_MOOD_LOW, LABEL_DIARY_MOOD_MID, LABEL_DIARY_MOOD_HIGH,
            LABEL_CLEAR_DRAFT, LABEL_THINKING_OPEN, LABEL_THINKING_FOLD,
            LABEL_SPEAK_REPLY, LABEL_STOP_SPEAK, LABEL_TTS_SETTINGS, LABEL_COPY_REPLY,
            LABEL_NAV_CHATS, LABEL_CHATS, LABEL_OPEN_CHAT, LABEL_DELETE_CHAT,
            LABEL_CHATS_SEARCH, LABEL_PIN_CHAT, LABEL_UNPIN_CHAT
    };

    /** Every spoken label this app sets on a control. */
    public static String[] allLabels() {
        return ALL_LABELS.clone();
    }

    /**
     * True when a label is plain words a person can hear: short, no
     * file extensions, no path separators and no code punctuation.
     */
    public static boolean isPlainLabel(String s) {
        if (s == null) return false;
        String t = s.trim();
        if (t.length() < 4 || t.length() > 80) return false;
        if (t.contains("_") || t.contains("/") || t.contains("\\")) return false;
        String lower = t.toLowerCase(java.util.Locale.US);
        for (String bad : new String[]{".gguf", ".apk", ".json", ".txt", ".so", ".neurons"}) {
            if (lower.contains(bad)) return false;
        }
        for (int i = 0; i < t.length(); i++) {
            char c = t.charAt(i);
            if (!(Character.isLetterOrDigit(c) || c == ' ' || c == '\''
                    || c == ',' || c == '.' || c == '-')) {
                return false;
            }
        }
        return true;
    }

    /** Spoken label for a bottom or side navigation tab. */
    public static String navLabel(String id) {
        if ("chat".equals(id)) return LABEL_NAV_CHAT;
        if ("live".equals(id)) return LABEL_NAV_LIVE;
        if ("chats".equals(id)) return LABEL_NAV_CHATS;
        if ("qbits".equals(id)) return LABEL_NAV_QBITS;
        if ("settings".equals(id)) return LABEL_NAV_SETTINGS;
        return "Tab";
    }

    /** Spoken label for a first-run guide button, from its visible text. */
    public static String firstRunLabel(String visible) {
        if (visible == null) return "";
        if (visible.equals("Start")) return LABEL_FIRST_START;
        if (visible.equals("Skip for now")) return LABEL_FIRST_SKIP;
        if (visible.equals("Use the default")) return LABEL_FIRST_USE_DEFAULT;
        if (visible.equals("Choose a folder") || visible.equals("Choose another folder")) {
            return LABEL_FIRST_CHOOSE_FOLDER;
        }
        if (visible.equals("Use this folder")) return LABEL_FIRST_USE_FOLDER;
        if (visible.startsWith("Turn on")) return LABEL_FIRST_TURN_ON;
        if (visible.equals("Next")) return LABEL_FIRST_NEXT;
        if (visible.startsWith("Skip —")) return LABEL_FIRST_SKIP_PERMISSION;
        if (visible.startsWith("Next — keep QBits off")) return LABEL_FIRST_KEEP_QBITS_OFF;
        if (visible.equals("Open Qumi")) return LABEL_FIRST_OPEN_QUMI;
        return visible;
    }

    // ---- announcements when an important state changes ----

    /**
     * Speaks a line once when it changes. Returns the text to announce,
     * or null when the same text was already announced (so the phone
     * does not repeat itself).
     */
    public static final class Announcer {
        private String last = "";

        public synchronized String changed(String text) {
            if (text == null) return null;
            String t = text.trim();
            if (t.isEmpty()) return null;
            if (t.equals(last)) return null;
            last = t;
            return t;
        }

        public synchronized void clear() {
            last = "";
        }
    }

    /** The line to speak for the offline state; null when hidden. */
    public static String offlineAnnouncement(String shownLine) {
        if (shownLine == null) return null;
        String t = shownLine.trim();
        return t.isEmpty() ? null : t;
    }

    /**
     * True when a download progress change is worth speaking: the first
     * report, every 10 percent step, and the finish. Keeps the screen
     * reader from reading every small byte jump.
     */
    public static boolean shouldSpeakProgress(int lastPercent, int percent, boolean done) {
        if (done) return true;
        if (percent < 0) return false;
        if (percent >= 100) return true;
        if (lastPercent < 0) return true;
        return percent - lastPercent >= 10;
    }

    /** One short spoken line for model download progress. */
    public static String progressAnnouncement(long doneBytes, long totalBytes,
                                             boolean totalKnown) {
        if (totalKnown && totalBytes > 0) {
            long pct = Math.min(100, doneBytes * 100 / totalBytes);
            return "Model download: " + pct + " percent";
        }
        return "Model download: " + ModelState.formatBytes(doneBytes) + " done";
    }

    /** One short spoken line for the update download progress. */
    public static String updateProgressAnnouncement(long doneBytes, long totalBytes) {
        if (totalBytes > 0) {
            long pct = Math.min(100, doneBytes * 100 / totalBytes);
            return "Qumi update download: " + pct + " percent";
        }
        return "Qumi update download: " + ((doneBytes + 1023) / 1024) + " kilobytes done";
    }

    /** Spoken line when the crash recovery card is shown. */
    public static String crashAnnouncement(CrashState.CrashInfo info) {
        String detail = info == null ? CrashState.unreadable() : CrashState.detail(info);
        return CrashState.HEADLINE + ". " + detail;
    }

    /** Spoken line when a newer update is found; null when there is none. */
    public static String updateFoundAnnouncement(boolean newer, String newest) {
        if (!newer) return null;
        String v = newest == null ? "" : newest.trim();
        if (v.isEmpty()) {
            return "Qumi update found. A newer version is ready to download.";
        }
        return "Qumi update found. Version " + v + " is ready to download.";
    }

    // ---- touch targets and scaled text ----

    /** Pixels for a size in dp, rounded up so a 48dp target is never 47. */
    public static int touchPx(int dp, float density) {
        return (int) Math.ceil(dp * density);
    }

    /** Smallest allowed touch target, in pixels for this phone. */
    public static int minTouchPx(float density) {
        return touchPx(MIN_TOUCH_DP, density);
    }

    /** True when a real measured target meets 48dp by 48dp. */
    public static boolean meetsTouchTarget(int widthPx, int heightPx, float density) {
        int min = minTouchPx(density);
        return widthPx >= min && heightPx >= min;
    }

    /** Pixels for a text size in sp; grows with the phone font scale. */
    public static float spPx(float sp, float scaledDensity) {
        return sp * scaledDensity;
    }
}

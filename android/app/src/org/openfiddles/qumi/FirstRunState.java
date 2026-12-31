package org.openfiddles.qumi;

import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.Locale;
import java.util.Set;

/** Pure-Java state for the first-run guide. No Android imports here,
 *  so android/test/org/openfiddles/qumi/FirstRunStateTest can compile
 *  and run on a desktop JDK as part of android/build-apk.sh.
 *
 *  The marker lives in the app's own SharedPreferences (via
 *  FirstRunPrefs), so a fresh install runs the guide and an
 *  install-over update does not. */
public final class FirstRunState {
    private FirstRunState() {}

    /** Exact marker key in Qumi's SharedPreferences. */
    public static final String MARKER_KEY = "first-run";
    public static final String BRAIN_FOLDER_KEY = "first_run_brain_folder";

    /** QBits are never enabled by the guide. */
    public static boolean defaultQbitsOn() { return false; }

    /** Small storage adapter so tests do not need Android. */
    public interface Store {
        boolean getBoolean(String key, boolean fallback);
        void putBoolean(String key, boolean value);
        String getString(String key, String fallback);
        void putString(String key, String value);
    }

    /** Fresh install: no marker yet. */
    public static boolean needsGuide(Store s) {
        return !s.getBoolean(MARKER_KEY, false);
    }

    /** Restart from Settings asks for the guide even when done. */
    public static boolean needsGuide(Store s, boolean restart) {
        return restart || needsGuide(s);
    }

    public static boolean isDone(Store s) {
        return s.getBoolean(MARKER_KEY, false);
    }

    public static void markDone(Store s) {
        s.putBoolean(MARKER_KEY, true);
    }

    public static String brainFolder(Store s, String fallback) {
        return s.getString(BRAIN_FOLDER_KEY, fallback);
    }

    public static void setBrainFolder(Store s, String folder) {
        s.putString(BRAIN_FOLDER_KEY, folder);
    }

    /** Accessibility, notification access and device admin never get
     *  turned on from the guide, even if a caller asks. */
    public static boolean restrictedPermission(String id) {
        return "accessibility".equals(id)
                || "notification_access".equals(id)
                || "notification_listener".equals(id)
                || "device_admin".equals(id);
    }

    /** True for a .neurons export or one of Qumi's brain state files. */
    public static boolean isBrainFileName(String name) {
        if (name == null) return false;
        String n = name.toLowerCase(Locale.US);
        return n.equals(".neurons") || n.endsWith(".neurons")
                || n.equals(".qumi") || n.equals(".qumi-config")
                || n.equals(".quphonics") || n.equals(".quknowledge")
                || n.equals(".qumath") || n.equals(".quthink")
                || n.contains("brain");
    }

    /** Only these brain state files may be copied from a picked folder. */
    public static boolean isBrainStateFileName(String name) {
        if (name == null) return false;
        String n = name.toLowerCase(Locale.US);
        return n.equals(".qumi") || n.equals(".qumi-config")
                || n.equals(".quphonics") || n.equals(".quknowledge")
                || n.equals(".qumath") || n.equals(".quthink");
    }

    public static String formatSize(long bytes) {
        if (bytes < 1024) return bytes + " B";
        double kb = bytes / 1024.0;
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb);
        double mb = kb / 1024.0;
        if (mb < 1024) return String.format(Locale.US, "%.1f MB", mb);
        return String.format(Locale.US, "%.1f GB", mb / 1024.0);
    }

    /** What the person chose during this run of the guide.
     *  Every permission starts off: the set is empty until the person
     *  taps to ask Android. Skipping never adds anything. */
    public static final class Choices {
        private final Set<String> chosen = new LinkedHashSet<>();

        public boolean isChosenOn(String id) {
            return chosen.contains(id);
        }

        /** Returns false for restricted capabilities; the guide never
         *  turns accessibility, notification access or device admin on. */
        public boolean chooseOn(String id) {
            if (id == null || restrictedPermission(id)) return false;
            chosen.add(id);
            return true;
        }

        /** Skipping leaves the permission off. */
        public void skip(String id) {
            // Deliberately records nothing.
        }

        /** The person chose to keep QBits off. No enable method exists. */
        public boolean qbitsOff() { return true; }

        public Set<String> chosenIds() {
            return Collections.unmodifiableSet(chosen);
        }
    }
}

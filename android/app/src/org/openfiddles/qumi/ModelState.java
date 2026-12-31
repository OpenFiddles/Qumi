package org.openfiddles.qumi;

/**
 * Pure-Java wording and checks for the model download card (issue #11).
 * No Android imports, so the desktop JDK test runs it directly.
 *
 * Every state has one plain line. Sizes and checksums are only called
 * known when they really are; otherwise the line says so.
 */
public final class ModelState {
    private ModelState() {}

    /** One plain line for each honest state. */
    public static final String NO_NETWORK_LINE =
            "No network. Qumi cannot download a model right now.";
    public static final String NO_MODEL_LINE =
            "No model is published yet.";
    public static final String SIZE_UNKNOWN_LINE =
            "Size is not known, so Qumi cannot check whether it fits.";
    public static final String NO_SPACE_LINE =
            "There is not enough free space for this model.";
    public static final String DOWNLOAD_FAILED_LINE =
            "Download failed. The part file was deleted.";
    public static final String DOWNLOAD_CANCELLED_LINE =
            "Download cancelled. The half file was deleted.";
    public static final String CHECKSUM_MISMATCH_LINE =
            "Checksum mismatch. The file does not match the published checksum, so Qumi deleted it.";

    /** One honest line when the download finished. Never claims good without a check. */
    public static String doneLine(String name, boolean checksumKnown, boolean matches) {
        if (!checksumKnown) {
            return "Download done. " + name + " is on the phone. "
                    + "No checksum is published, so it was not checked.";
        }
        if (matches) {
            return "Download done. " + name
                    + " is on the phone and its SHA-256 matches the published checksum.";
        }
        return CHECKSUM_MISMATCH_LINE;
    }

    /** True when a known size fits in the free space. Unknown size never fits. */
    public static boolean fits(boolean sizeKnown, long sizeBytes, long freeBytes) {
        return sizeKnown && sizeBytes >= 0 && freeBytes >= sizeBytes;
    }

    /** "12.3 GB", "45.6 MB", "789 KB" or "512 B". */
    public static String formatBytes(long bytes) {
        if (bytes < 0) return "size not known";
        if (bytes < 1024) return bytes + " B";
        double kb = bytes / 1024.0;
        if (kb < 1024) return oneDecimal(kb) + " KB";
        double mb = kb / 1024.0;
        if (mb < 1024) return oneDecimal(mb) + " MB";
        return oneDecimal(mb / 1024.0) + " GB";
    }

    private static String oneDecimal(double v) {
        long tenths = Math.round(v * 10.0);
        return (tenths / 10) + "." + (tenths % 10);
    }

    /** Free space line shown before any download. */
    public static String freeSpaceLine(long freeBytes) {
        return "Free space on the phone: " + formatBytes(freeBytes) + ".";
    }

    /** Whether the model fits, in one plain line. */
    public static String fitLine(boolean sizeKnown, long sizeBytes, long freeBytes) {
        if (!sizeKnown) return SIZE_UNKNOWN_LINE;
        if (fits(true, sizeBytes, freeBytes)) {
            return "This model (" + formatBytes(sizeBytes) + ") fits. "
                    + formatBytes(freeBytes) + " free.";
        }
        return "This model needs " + formatBytes(sizeBytes) + " and the phone has "
                + formatBytes(freeBytes) + " free. It does not fit.";
    }

    /** One list line: name, size, and whether it is already on the phone. */
    public static String itemLine(String name, boolean sizeKnown, long sizeBytes,
                                  boolean onPhone) {
        String size = sizeKnown ? formatBytes(sizeBytes) : "size not known";
        return name + " — " + size + " — "
                + (onPhone ? "already on the phone" : "not on the phone");
    }

    /** Result of the pre-download checks. */
    public static final class Check {
        /** ok, offline, size_unknown or no_space. */
        public final String status;
        public final String line;

        Check(String status, String line) {
            this.status = status;
            this.line = line;
        }
    }

    /**
     * Decide whether a download may start. The network check comes from
     * the real phone state; the free space comes from the real phone
     * storage. A download never starts for an unknown size or a fit fail.
     */
    public static Check check(boolean online, boolean sizeKnown, long sizeBytes,
                              long freeBytes) {
        if (!online) return new Check("offline", NO_NETWORK_LINE);
        if (!sizeKnown) return new Check("size_unknown", SIZE_UNKNOWN_LINE);
        if (!fits(true, sizeBytes, freeBytes)) {
            return new Check("no_space", "Not enough free space: this model needs "
                    + formatBytes(sizeBytes) + " and the phone has "
                    + formatBytes(freeBytes) + " free.");
        }
        return new Check("ok", "");
    }

    /** Progress line while the download runs. */
    public static String progressLine(String name, long done, long total, boolean totalKnown) {
        if (totalKnown && total > 0) {
            long pct = Math.min(100, done * 100 / total);
            return "Downloading " + name + ": " + pct + "% ("
                    + formatBytes(done) + " / " + formatBytes(total) + ")";
        }
        return "Downloading " + name + ": " + formatBytes(done);
    }
}

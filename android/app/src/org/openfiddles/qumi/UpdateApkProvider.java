package org.openfiddles.qumi;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.util.List;

/**
 * Tiny read-only file provider for downloaded update APKs. Plain
 * android.jar only (no androidx FileProvider, because this app builds
 * with aapt2 + javac + d8 and no Gradle). Serves only regular files
 * directly inside the app's private files/updates folder, read-only,
 * and only to the installer that was granted the URI permission.
 */
public final class UpdateApkProvider extends ContentProvider {
    public static final String AUTHORITY = "org.openfiddles.qumi.updates";

    private File resolve(Uri uri) throws FileNotFoundException {
        if (uri == null) throw new FileNotFoundException("no uri");
        List<String> segs = uri.getPathSegments();
        if (segs == null || segs.size() != 2 || !"apk".equals(segs.get(0))) {
            throw new FileNotFoundException("unknown update path");
        }
        String name = segs.get(1);
        if (name == null || name.isEmpty() || name.equals(".")
                || name.equals("..") || name.contains("/") || name.contains("\\")) {
            throw new FileNotFoundException("bad update file name");
        }
        File dir = UpdateChecker.updatesDir(getContext());
        File f = new File(dir, name);
        try {
            String dirCanon = dir.getCanonicalPath();
            String fileCanon = f.getCanonicalPath();
            if (!fileCanon.equals(dirCanon + File.separator + name)) {
                throw new FileNotFoundException("path escapes updates folder");
            }
        } catch (java.io.IOException e) {
            throw new FileNotFoundException("could not resolve update file");
        }
        if (!f.isFile()) throw new FileNotFoundException("update file not found");
        return f;
    }

    @Override public boolean onCreate() { return true; }

    @Override public String getType(Uri uri) {
        return "application/vnd.android.package-archive";
    }

    @Override public Cursor query(Uri uri, String[] projection, String selection,
                                  String[] selectionArgs, String sortOrder) {
        try {
            File f = resolve(uri);
            String[] cols = projection != null ? projection
                    : new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
            MatrixCursor cur = new MatrixCursor(cols, 1);
            Object[] row = new Object[cols.length];
            for (int i = 0; i < cols.length; i++) {
                if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) row[i] = f.getName();
                else if (OpenableColumns.SIZE.equals(cols[i])) row[i] = f.length();
                else row[i] = null;
            }
            cur.addRow(row);
            return cur;
        } catch (Exception e) {
            return null;
        }
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode)
            throws FileNotFoundException {
        if (mode == null || !mode.startsWith("r")) {
            throw new FileNotFoundException("update files are read-only");
        }
        File f = resolve(uri);
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override public Uri insert(Uri uri, ContentValues values) { return null; }

    @Override public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override public int update(Uri uri, ContentValues values, String selection,
                                String[] selectionArgs) {
        return 0;
    }
}

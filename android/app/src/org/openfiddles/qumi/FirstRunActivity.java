package org.openfiddles.qumi;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** First-run guide (issue #8): hello, her brain folder, each permission in
 *  PermissionCatalog one at a time, QBits (left off), then a summary and
 *  the "first-run" marker. Plain native views, solid colors, same look as
 *  Settings. Nothing is enabled on its own: every permission starts off,
 *  skipping leaves it off, and Android (never Qumi) is the only gate. */
public class FirstRunActivity extends Activity {
    public static final String EXTRA_RESTART = "restart_guide";
    private static final int REQ_FOLDER = 82, REQ_PERM = 81;
    private static final int STEP_HELLO = 0, STEP_BRAIN = 1;
    private static final String RESTRICTED_NOTE =
            "Accessibility, notification access and device admin are not in this guide. "
            + "They stay off.";

    private LinearLayout root;
    private FrameLayout frame;
    private CrashCard crashCard;
    private OfflineLine offlineLine;
    private List<PermissionCatalog.Spec> specs = new ArrayList<>();
    private final FirstRunState.Choices choices = new FirstRunState.Choices();
    private int step = STEP_HELLO;
    private boolean busy = false;

    // Brain step state. The working brain always stays in Qumi's own
    // private folder; choosing a folder can bring in a brain file from it.
    private String brainPath = "";
    private String brainError = "";
    private String brainNote = "";
    private Uri chosenTree = null;
    private String chosenLabel = "";
    private List<FoundFile> chosenFound = new ArrayList<>();

    private static final class FoundFile {
        final String name;
        final Uri uri;
        final long size;
        FoundFile(String name, Uri uri, long size) {
            this.name = name; this.uri = uri; this.size = size;
        }
        boolean isNeurons() {
            return name != null && name.toLowerCase(Locale.US).endsWith(".neurons");
        }
    }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        specs = PermissionCatalog.specs();
        brainPath = QumiService.dataDir(this).getAbsolutePath();
        ScrollView scroll = new ScrollView(this);
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(20);
        root.setPadding(pad, pad, pad, dp(28));
        root.setBackgroundColor(Appearance.background(this));
        scroll.addView(root);
        frame = new FrameLayout(this);
        frame.addView(scroll);
        setContentView(frame);
        crashCard = CrashCard.load(this);
        offlineLine = new OfflineLine(this);
        boolean restart = getIntent() != null
                && getIntent().getBooleanExtra(EXTRA_RESTART, false);
        if (!FirstRunState.needsGuide(new FirstRunPrefs(this), restart)) {
            openMain();
            return;
        }
        render();
    }

    @Override protected void onResume() {
        super.onResume();
        QumiCrashHandler.setScreen("First run");
        if (root != null && !isFinishing() && !busy) render();
        if (offlineLine != null) offlineLine.start();
    }

    @Override protected void onPause() {
        super.onPause();
        if (offlineLine != null) offlineLine.stop();
    }

    @Override protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req == REQ_FOLDER) {
            if (res == RESULT_OK && data != null && data.getData() != null) {
                inspectTree(data.getData());
            }
            return;
        }
    }

    @Override public void onRequestPermissionsResult(int req, String[] perms, int[] results) {
        super.onRequestPermissionsResult(req, perms, results);
        render(); // show Android's real answer, never an assumed one
    }

    @Override public void onBackPressed() {
        if (busy) return;
        if (step > STEP_HELLO) {
            step--;
            render();
            return;
        }
        finishGuide(); // same as Skip for now: leave the guide seen
    }

    private int dp(int v) {
        return A11yState.touchPx(v, getResources().getDisplayMetrics().density);
    }

    private int firstPermStep() { return 2; }
    private int qbitsStep() { return 2 + specs.size(); }
    private int doneStep() { return 3 + specs.size(); }

    private void nextStep() {
        step++;
        brainError = "";
        render();
    }

    private void finishGuide() {
        FirstRunState.markDone(new FirstRunPrefs(this));
        openMain();
    }

    private void openMain() {
        Intent i = new Intent(this, MainActivity.class);
        i.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP);
        startActivity(i);
        finish();
    }

    // ---- rendering ----

    private void render() {
        if (root == null) return;
        root.removeAllViews();
        if (offlineLine != null) offlineLine.attach(root, 0);
        int total = doneStep() + 1;
        header("Qumi setup · " + Math.min(step + 1, total) + " of " + total);
        if (step == STEP_HELLO) renderHello();
        else if (step == STEP_BRAIN) renderBrain();
        else if (step < qbitsStep()) renderPermission(step - firstPermStep());
        else if (step == qbitsStep()) renderQBits();
        else renderDone();
        // Crash recovery card from the last run, above everything else.
        if (frame != null && crashCard != null && !crashCard.isDismissed()) {
            crashCard.attach(this, frame);
        }
    }

    private void header(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(13);
        t.setTextColor(Appearance.muted(this));
        t.setPadding(0, 0, 0, dp(10));
        root.addView(t);
    }

    private void title(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(25);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextColor(Appearance.text(this));
        t.setPadding(0, dp(4), 0, dp(10));
        root.addView(t);
    }

    private LinearLayout card() {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setPadding(dp(16), dp(14), dp(16), dp(14));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Appearance.surface(this));
        bg.setCornerRadius(dp(16));
        bg.setStroke(dp(1), Appearance.accent(this));
        c.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, 0, 0, dp(12));
        c.setLayoutParams(lp);
        root.addView(c);
        return c;
    }

    private TextView text(LinearLayout parent, String s, int size, int color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(size);
        t.setTextColor(color);
        t.setPadding(0, dp(4), 0, dp(6));
        parent.addView(t);
        return t;
    }

    private Button button(String label, Runnable r) {
        Button b = new Button(this);
        b.setText(label);
        // Spoken label in plain words (issue #12).
        b.setContentDescription(A11yState.firstRunLabel(label));
        b.setAllCaps(false);
        b.setTextSize(16); // sp: grows with the phone font scale
        b.setMinHeight(dp(A11yState.MIN_TOUCH_DP));
        b.setMinWidth(dp(A11yState.MIN_TOUCH_DP));
        b.setTextColor(Appearance.text(this));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Appearance.surface(this));
        bg.setCornerRadius(dp(12));
        bg.setStroke(dp(1), Appearance.accent(this));
        b.setBackground(bg);
        b.setOnClickListener(v -> {
            if (!busy) r.run();
        });
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.setMargins(0, dp(6), 0, dp(6));
        root.addView(b, lp);
        return b;
    }

    private Button primaryButton(String label, Runnable r) {
        Button b = button(label, r);
        b.setTextColor(0xFFFFFFFF);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Appearance.accent(this));
        bg.setCornerRadius(dp(12));
        b.setBackground(bg);
        return b;
    }

    private void note(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(13);
        t.setTextColor(Appearance.muted(this));
        t.setPadding(0, dp(8), 0, dp(4));
        root.addView(t);
    }

    // ---- step 1: hello ----

    private void renderHello() {
        title("Hello, I'm Qumi");
        LinearLayout c = card();
        text(c, "I belong to Qumio AI.", 17, Appearance.text(this));
        text(c, "My memories live in a folder on this phone that you own.",
                17, Appearance.text(this));
        text(c, "In a few short steps I will show you where my brain lives, "
                + "what I would like to use, and what each choice costs you. "
                + "Every choice starts off.", 15, Appearance.muted(this));
        primaryButton("Start", () -> { step = STEP_BRAIN; render(); });
        button("Skip for now", this::finishGuide);
    }

    // ---- step 2: her brain folder ----

    private void renderBrain() {
        title("My brain folder");
        LinearLayout c = card();
        text(c, "My memories live in a folder on this phone that you own. "
                + "My working brain stays in my own private folder.", 16, Appearance.text(this));
        text(c, "Default folder:\n" + brainPath, 14, Appearance.text(this));
        List<FoundFile> found;
        if (chosenTree != null) {
            text(c, "Chosen folder:\n" + chosenLabel, 14, Appearance.text(this));
            found = chosenFound;
            foundLine(c, found);
        } else {
            found = scanFileDir(new File(brainPath));
            foundLine(c, found);
        }
        if (!brainError.isEmpty()) {
            TextView e = text(c, brainError, 15, 0xFFB3261E);
            e.setTypeface(Typeface.DEFAULT_BOLD);
            e.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        }
        if (!brainNote.isEmpty()) {
            TextView n = text(c, brainNote, 15, Appearance.accent(this));
            n.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        }

        if (busy) {
            note("Working…");
            return;
        }

        if (chosenTree != null) {
            boolean adoptable = false;
            for (FoundFile f : found) {
                if (f.isNeurons() || FirstRunState.isBrainStateFileName(f.name)) {
                    adoptable = true;
                    break;
                }
            }
            if (adoptable) {
                primaryButton("Use this folder", this::adoptChosenTree);
            } else {
                note("That folder has no brain file I can use yet. "
                        + "Pick another folder, or use the default.");
            }
            button("Choose another folder", this::pickFolder);
            button("Use the default", this::chooseDefault);
        } else {
            primaryButton("Use the default", this::chooseDefault);
            button("Choose a folder", this::pickFolder);
        }
    }

    private void foundLine(LinearLayout c, List<FoundFile> found) {
        if (found.isEmpty()) {
            text(c, "I found no .neurons or brain file there yet.", 15,
                    Appearance.muted(this));
            return;
        }
        StringBuilder sb = new StringBuilder("I found:");
        for (FoundFile f : found) {
            sb.append("\n• ").append(f.name).append(" — ")
              .append(FirstRunState.formatSize(f.size));
        }
        text(c, sb.toString(), 15, Appearance.text(this));
    }

    /** Read-only look at the app folder. Missing folder is "nothing found",
     *  not a success and not an error. Never creates anything. */
    private List<FoundFile> scanFileDir(File dir) {
        List<FoundFile> out = new ArrayList<>();
        try {
            if (!dir.exists()) return out;
            if (!dir.isDirectory() || !dir.canRead()) {
                brainError = "I cannot read the default folder. Pick another folder.";
                return out;
            }
            File[] files = dir.listFiles();
            if (files == null) {
                brainError = "I cannot read the default folder. Pick another folder.";
                return out;
            }
            for (File f : files) {
                if (f.isFile() && FirstRunState.isBrainFileName(f.getName())) {
                    out.add(new FoundFile(f.getName(), Uri.fromFile(f), f.length()));
                }
            }
        } catch (Exception e) {
            brainError = "I cannot read the default folder. Pick another folder.";
        }
        return out;
    }

    private void chooseDefault() {
        FirstRunState.setBrainFolder(new FirstRunPrefs(this), brainPath);
        brainNote = "";
        nextStep();
    }

    private void pickFolder() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try {
            startActivityForResult(i, REQ_FOLDER);
        } catch (Exception e) {
            brainError = "This phone has no folder picker. Use the default folder.";
            render();
        }
    }

    private void inspectTree(Uri tree) {
        ContentResolver cr = getContentResolver();
        try {
            try {
                cr.takePersistableUriPermission(tree,
                        Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (Exception ignored) {}
            String docId = DocumentsContract.getTreeDocumentId(tree);
            Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, docId);
            List<FoundFile> found = new ArrayList<>();
            try (Cursor c = cr.query(children, new String[]{
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_MIME_TYPE,
                    DocumentsContract.Document.COLUMN_SIZE},
                    null, null, null)) {
                if (c == null) throw new Exception("cannot query folder");
                while (c.moveToNext()) {
                    String id = c.getString(0);
                    String name = c.getString(1);
                    String mime = c.getString(2);
                    if (mime != null
                            && DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) continue;
                    if (!FirstRunState.isBrainFileName(name)) continue;
                    long size = c.isNull(3) ? -1 : c.getLong(3);
                    Uri child = DocumentsContract.buildDocumentUriUsingTree(tree, id);
                    if (size < 0) size = countBytes(cr, child);
                    found.add(new FoundFile(name, child, size));
                }
            }
            chosenTree = tree;
            chosenLabel = Uri.decode(tree.getLastPathSegment());
            if (chosenLabel == null || chosenLabel.isEmpty()) chosenLabel = tree.toString();
            chosenFound = found;
            brainError = "";
            brainNote = "";
        } catch (Exception e) {
            // Never fake a success. Say plainly and let them pick again.
            chosenTree = null;
            chosenFound = new ArrayList<>();
            brainError = "I cannot read that folder. Pick another folder, or use the default.";
        }
        render();
    }

    private long countBytes(ContentResolver cr, Uri uri) throws Exception {
        long total = 0;
        try (InputStream in = cr.openInputStream(uri)) {
            if (in == null) throw new Exception("cannot open file");
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) != -1) total += n;
        }
        return total;
    }

    private void adoptChosenTree() {
        if (chosenTree == null || busy) return;
        FoundFile neurons = null;
        List<FoundFile> states = new ArrayList<>();
        for (FoundFile f : chosenFound) {
            if (f.isNeurons() && neurons == null) neurons = f;
            else if (FirstRunState.isBrainStateFileName(f.name)) states.add(f);
        }
        if (neurons == null && states.isEmpty()) {
            brainError = "I found no brain file I can use in that folder. Pick another folder.";
            render();
            return;
        }
        final FoundFile useNeurons = neurons;
        final List<FoundFile> useStates = states;
        busy = true;
        brainError = "";
        render();
        new Thread(() -> {
            String noteText;
            String err = null;
            try {
                File dataDir = QumiService.dataDir(this);
                if (useNeurons != null) {
                    // Bring a .neurons export in through the real qq binary.
                    File tmp = new File(getCacheDir(), "first-run-import.neurons");
                    try (InputStream in = getContentResolver()
                                .openInputStream(useNeurons.uri);
                         OutputStream os = new FileOutputStream(tmp)) {
                        if (in == null) throw new Exception("cannot open " + useNeurons.name);
                        byte[] buf = new byte[8192];
                        int n;
                        while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                    }
                    if (!dataDir.exists() && !dataDir.mkdirs())
                        throw new Exception("cannot make her folder");
                    QumiService.runQq(this, "setup");
                    String out = QumiService.runQq(this,
                            "import", tmp.getAbsolutePath(), "--force");
                    tmp.delete();
                    if (!out.contains("imported Qumi:"))
                        throw new Exception(out.trim().isEmpty()
                                ? "import gave no answer" : out.trim());
                    noteText = "Brought in her brain from " + useNeurons.name + ".";
                } else {
                    // Copy brain state files into her private folder only
                    // after the person said yes.
                    if (!dataDir.exists() && !dataDir.mkdirs())
                        throw new Exception("cannot make her folder");
                    for (FoundFile f : useStates) {
                        if (!FirstRunState.isBrainStateFileName(f.name)) continue;
                        File dst = new File(dataDir, f.name);
                        try (InputStream in = getContentResolver().openInputStream(f.uri);
                             OutputStream os = new FileOutputStream(dst)) {
                            if (in == null) throw new Exception("cannot open " + f.name);
                            byte[] buf = new byte[8192];
                            int n;
                            while ((n = in.read(buf)) != -1) os.write(buf, 0, n);
                        }
                    }
                    noteText = "Brought in her brain files from the chosen folder.";
                }
            } catch (Exception e) {
                err = "That folder did not work: " + e.getMessage()
                        + ". Pick another folder, or use the default.";
                noteText = null;
            }
            final String fNote = noteText, fErr = err;
            runOnUiThread(() -> {
                busy = false;
                if (fErr != null) {
                    brainError = fErr;
                    render();
                    return;
                }
                FirstRunState.setBrainFolder(new FirstRunPrefs(this),
                        chosenTree != null ? chosenTree.toString() : brainPath);
                brainNote = fNote;
                int keepStep = step;
                step = firstPermStep(); // permission steps follow the brain step
                // Keep the chosen title out of the next step; summary only
                // says the working folder and the note.
                chosenTree = null;
                chosenFound = new ArrayList<>();
                if (step != keepStep) nextStepRenderPermissionNote(fNote);
            });
        }, "qumi-first-run-brain").start();
    }

    private void nextStepRenderPermissionNote(String noteText) {
        // render() draws permissions; keep the note via a one-line toast-free
        // field only for the Done summary.
        brainNote = noteText;
        render();
    }

    // ---- step 3: each permission, one at a time ----

    private void renderPermission(int index) {
        if (index < 0 || index >= specs.size()) { renderDone(); return; }
        final PermissionCatalog.Spec s = specs.get(index);
        title("What I would like");
        LinearLayout c = card();
        text(c, s.label, 19, Appearance.text(this));
        text(c, "What it does for you:\n" + s.firstRunWhy(), 15, Appearance.text(this));
        text(c, "What it costs you:\n" + s.firstRunCost(), 15, Appearance.text(this));
        if (s.ageGatedTeenPlus) {
            text(c, "Only for people aged 13 or older.", 14, Appearance.muted(this));
        }
        boolean granted = PermissionCatalog.granted(this, s);
        boolean asked = choices.isChosenOn(s.id);
        String status;
        if (granted) status = "Android says: this is ON.";
        else if (asked) status = "Android says: this is still off.";
        else status = "This is off.";
        TextView statusView = text(c, status, 15, granted ? Appearance.accent(this)
                : Appearance.muted(this));
        statusView.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        if (s.permission == null && s.settingsAction == null) {
            text(c, "There is nothing to grant for this one here. "
                    + "You can use it later in Settings.", 14, Appearance.muted(this));
        }
        note(RESTRICTED_NOTE);
        note("Nothing turns on unless you ask Android. Skipping leaves it off.");

        if (!granted && canAsk(s)) {
            primaryButton("Turn on — ask Android", () -> askAndroid(s));
        }
        if (granted) {
            button("Next", this::nextStep);
            note("You can change this later in Settings.");
        } else {
            button("Skip — leave it off", () -> {
                choices.skip(s.id);
                nextStep();
            });
        }
    }

    private boolean canAsk(PermissionCatalog.Spec s) {
        if (FirstRunState.restrictedPermission(s.id)) return false;
        if (s.permission != null) return true;
        return s.settingsAction != null;
    }

    private void askAndroid(PermissionCatalog.Spec s) {
        // Only records that the person chose to ask. Android is the gate.
        if (!choices.chooseOn(s.id)) return;
        Intent i = PermissionCatalog.requestIntent(this, s);
        if (i != null) {
            try {
                startActivity(i); // the card above already said why first
            } catch (Exception e) {
                toast("That Android screen is not available here. It stays off.");
            }
            return;
        }
        if (s.permission != null) {
            try {
                requestPermissions(new String[]{s.permission}, REQ_PERM);
            } catch (Exception e) {
                toast("Android could not ask for this. It stays off.");
            }
        }
    }

    // ---- step 4: QBits ----

    private void renderQBits() {
        title("QBits");
        LinearLayout c = card();
        text(c, "QBits are small sibling brains. They let you make a separate "
                + "Qumi with its own memory.", 16, Appearance.text(this));
        text(c, "QBits are OFF now, and this guide leaves them off. "
                + "You can turn them on later in Settings if you want them.",
                16, Appearance.text(this));
        note("They stay off unless you choose them yourself.");
        primaryButton("Next — keep QBits off", this::nextStep);
    }

    // ---- step 5: done / summary ----

    private void renderDone() {
        title("You're all set");
        LinearLayout c = card();
        text(c, "Brain folder:\n" + brainPath, 15, Appearance.text(this));
        if (!brainNote.isEmpty()) text(c, brainNote, 14, Appearance.muted(this));
        text(c, "Permissions:\n" + permissionSummary(), 15, Appearance.text(this));
        text(c, "QBits: off.", 15, Appearance.text(this));
        text(c, "Accessibility, notification access and device admin: off.",
                15, Appearance.text(this));
        note("You can change any of these later in Settings. "
                + "Restart this guide from Settings if you want to see it again.");
        primaryButton("Open Qumi", this::finishGuide);
    }

    private String permissionSummary() {
        List<String> on = new ArrayList<>();
        List<String> off = new ArrayList<>();
        for (PermissionCatalog.Spec s : specs) {
            if (!choices.isChosenOn(s.id)) continue;
            if (PermissionCatalog.granted(this, s)) on.add(s.label);
            else off.add(s.label);
        }
        if (on.isEmpty() && off.isEmpty()) {
            return "None chosen. Every permission stays off.";
        }
        StringBuilder sb = new StringBuilder();
        if (!on.isEmpty()) sb.append("On in Android: ").append(join(on, ", "));
        if (!off.isEmpty()) {
            if (sb.length() > 0) sb.append("\n");
            sb.append("Asked but still off: ").append(join(off, ", "));
        }
        sb.append("\nAll other permissions stay off.");
        return sb.toString();
    }

    private static String join(List<String> list, String sep) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < list.size(); i++) {
            if (i > 0) sb.append(sep);
            sb.append(list.get(i));
        }
        return sb.toString();
    }

    private void toast(String m) {
        runOnUiThread(() -> Toast.makeText(this, m, Toast.LENGTH_LONG).show());
    }
}

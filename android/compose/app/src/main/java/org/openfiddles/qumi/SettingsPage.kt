@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package org.openfiddles.qumi

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Compose Settings (Material 3). Mirrors SettingsExtra (Java):
 * appearance (light/dark/Material You/accent), server token
 * show/rotate/off-with-warning, CPU cores, bundled-tools choice,
 * new warned permission stubs with 10-warning ignore consent, and
 * the deep-hidden ADB/wireless/Shizuku pairing section. The full
 * legacy settings (file learning, sensitive permissions, export)
 * stay in the Java SettingsActivity, one tap away.
 *
 * Nothing here bypasses Android: pairing codes are typed by the
 * user into Android/Shizuku. Premium SMS/VR were cut.
 */
@Composable
fun SettingsPage(activity: MainActivity, onAppearance: (String, String) -> Unit) {
    val context = LocalContext.current
    val prefs = remember { QumiService.prefs(context) }
    var tick by remember { mutableStateOf(0) }
    fun refresh() { tick++ }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Settings", style = androidx.compose.material3.MaterialTheme.typography.headlineMedium,
            fontWeight = FontWeight.Bold)
        @Suppress("UNUSED_EXPRESSION") tick // re-read prefs on refresh

        Section("Appearance")
        Text(Appearance.describe(context))
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf("system" to "System", "light" to "Light", "dark" to "Dark").forEach { (m, label) ->
                FilterChip(
                    selected = Appearance.mode(context) == m,
                    onClick = {
                        prefs.edit().putString("appearance_mode", m).apply()
                        onAppearance(m, Appearance.accentName(context)); refresh()
                    },
                    label = { Text(label) },
                    modifier = Modifier.heightIn(min = 48.dp))
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf("dynamic" to "Material You", "ember" to "Ember",
                   "sky" to "Sky", "grape" to "Grape", "mint" to "Mint").forEach { (a, label) ->
                FilterChip(
                    selected = Appearance.accentName(context) == a,
                    onClick = {
                        prefs.edit().putString("appearance_accent", a).apply()
                        onAppearance(Appearance.mode(context), a); refresh()
                    },
                    label = { Text(label) },
                    modifier = Modifier.heightIn(min = 48.dp))
            }
        }
        if (!Appearance.dynamicAvailable())
            Text("Material You dynamic color needs Android 12+; Ember palette is used instead.")
        OutlinedButton(
            onClick = {
                val i = Intent(context, FirstRunActivity::class.java)
                i.putExtra(FirstRunActivity.EXTRA_RESTART, true)
                context.startActivity(i)
            },
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .semantics { contentDescription = "Restart the setup guide" },
        ) { Text("Restart the setup guide") }

        UpdateSection(activity)
        DoctorSection(activity)
        AssistantSection(activity, ::refresh)
        TrainSection(context)
        EnvDashboardSection(context, ::refresh)
        TokenSection(context, ::refresh)
        CpuToolsSection(context, ::refresh)
        PermissionsSection(activity, ::refresh)
        HiddenAdbSection(context, ::refresh)

        ModelDownloadSection(activity)
        Section("Models (sideload from the phone)")
        ModelsSection(activity)

        Section("Everything else")
        Text("File learning, sensitive permissions, QBits toggle, " +
            "export/import .neurons, crash log:")
        Button(onClick = {
            context.startActivity(Intent(context, SettingsActivity::class.java))
        }) { Text("Open full Settings") }
        Text("Qumi 0.9.0 · native Material 3 · no WebView in the main UI")
    }
}

@Composable
private fun Section(title: String) {
    Text(title, fontWeight = FontWeight.Bold,
        style = androidx.compose.material3.MaterialTheme.typography.titleLarge,
        modifier = Modifier.padding(top = 16.dp))
}

/**
 * Doctor card: read-only, path-free facts from qq /api/doctor
 * (brain size, link check counts, file permissions, background
 * learning, QBits, RAM). Link check is counts only — no chunk
 * names — and nothing here auto-fixes a problem link.
 * Reporting only — nothing here fixes, chmods, or changes anything
 * silently; any fix stays Alyshia's explicit choice.
 */
@Composable
private fun DoctorSection(activity: MainActivity) {
    val context = LocalContext.current
    var doctor by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf("") }
    var tick by remember { mutableStateOf(0) }
    LaunchedEffect(tick) {
        Thread {
            try {
                val s = QumiApi.getJson(context, "/api/doctor")
                activity.runOnUiThread { doctor = s.optString("doctor"); error = "" }
            } catch (e: Exception) {
                activity.runOnUiThread {
                    error = "Doctor unavailable right now (${e.message}). " +
                        "Her server may still be starting — tap Refresh doctor."
                }
            }
        }.start()
    }
    Section("Doctor")
    Text("Plain facts about her brain and settings. Read-only — " +
        "nothing is fixed or changed for you.")
    Button(onClick = { tick++ }) { Text("Refresh doctor") }
    if (error.isNotEmpty()) Text(error)
    val d = doctor
    when {
        d == null && error.isEmpty() -> Text("Checking on her…")
        d != null && d.isBlank() -> Text("No doctor facts yet.")
        d != null -> Surface(
            shape = RoundedCornerShape(16.dp),
            color = MaterialTheme.colorScheme.surfaceVariant,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                d.split("\n").filter { it.isNotBlank() }.forEach { line ->
                    Text("• $line")
                }
            }
        }
    }
}

@Composable
private fun TokenSection(context: Context, refresh: () -> Unit) {
    val prefs = QumiService.prefs(context)
    val lan = prefs.getBoolean("lan_enabled", true)
    val tok = QumiServer.token(context)
    var show by remember { mutableStateOf(false) }
    var confirm by remember { mutableStateOf<String?>(null) }
    Section("Server token (LAN dashboard)")
    Text(if (lan) "Anyone on your Wi-Fi with this token can talk to Qumi. " +
            "Treat it like a password. Plain HTTP, trusted network only."
        else "LAN is OFF: phone only, no token. Turning LAN on creates a fresh token.")
    if (lan) {
        Text("Token: " + when {
            tok.isEmpty() -> "(created when her server starts)"
            show -> tok
            else -> "••••••••" + tok.takeLast(4)
        })
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { show = !show }) { Text(if (show) "Hide" else "Show token") }
            Button(onClick = {
                val cm = context.getSystemService(ClipboardManager::class.java)
                cm?.setPrimaryClip(ClipData.newPlainText("Qumi token", tok))
                Toast.makeText(context, "Token copied", Toast.LENGTH_SHORT).show()
            }) { Text("Copy") }
        }
        Button(onClick = { confirm = "rotate" }) { Text("Rotate token now (restart server)") }
        Button(onClick = { confirm = "off" }) { Text("Turn LAN + token OFF (phone only)") }
    } else {
        Button(onClick = { confirm = "on" }) { Text("Turn LAN on (creates a token)") }
    }
    when (confirm) {
        "rotate" -> ConfirmDialog("Rotate token?",
            "Her server restarts with a brand-new token; old dashboard " +
                "links die immediately. Her brain is not touched.",
            onYes = {
                prefs.edit().putBoolean("server_restart_requested", true)
                    .putString("lan_token", "").apply()
                QumiServer.restart(context, null); confirm = null; refresh()
            }, onNo = { confirm = null })
        "off" -> ConfirmDialog("Turn LAN off?",
            "Warning: dashboard on other devices stops working. There is " +
                "no safe 'LAN without a token' mode — anyone on your Wi-Fi " +
                "could talk to her — so Qumi refuses to offer that.",
            onYes = {
                prefs.edit().putBoolean("lan_enabled", false)
                    .putBoolean("server_restart_requested", true).apply()
                QumiServer.restart(context, null); confirm = null; refresh()
            }, onNo = { confirm = null })
        "on" -> ConfirmDialog("Turn LAN on?",
            "Her server will listen on your Wi-Fi with a random token. " +
                "Trusted network only.",
            onYes = {
                prefs.edit().putBoolean("lan_enabled", true)
                    .putBoolean("server_restart_requested", true).apply()
                QumiServer.restart(context, null); confirm = null; refresh()
            }, onNo = { confirm = null })
    }
}

@Composable
private fun ConfirmDialog(title: String, body: String, onYes: () -> Unit, onNo: () -> Unit) {
    AlertDialog(onDismissRequest = onNo, title = { Text(title) }, text = { Text(body) },
        confirmButton = { TextButton(onClick = onYes) { Text("Yes, do it") } },
        dismissButton = { TextButton(onClick = onNo) { Text("Cancel") } })
}

@Composable
private fun CpuToolsSection(context: Context, refresh: () -> Unit) {
    val prefs = QumiService.prefs(context)
    val cores = Runtime.getRuntime().availableProcessors()
    val chosen = prefs.getInt("cpu_cores", 0)
    Section("Performance & tools")
    Text("This phone reports $cores CPU cores. Qumi uses " +
        (if (chosen == 0) "all of them" else "$chosen of them") +
        ". Applies next server start (QQ_CPU_CORES).")
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        listOf(0, 1, 2, 4, 8).filter { it <= cores }.forEach { n ->
            FilterChip(selected = chosen == n, onClick = {
                prefs.edit().putInt("cpu_cores", n)
                    .putBoolean("server_restart_requested", true).apply()
                refresh()
            }, label = { Text(if (n == 0) "all" else "$n") },
                modifier = Modifier.heightIn(min = 48.dp))
        }
    }
    val termux = remember {
        try { context.packageManager.getPackageInfo("com.termux", 0); true }
        catch (e: Exception) { false }
    }
    val tools = prefs.getString("tools_mode", if (termux) "termux" else "none")
    Text("Extra tools (ffmpeg / browser / node): NOT bundled in this APK " +
        "yet (hundreds of MB). Choose where Qumi should look:")
    listOf(
        "bundled" to "Bundled with Qumi (not in this APK yet)",
        "termux" to "Use Termux ${if (termux) "(installed ✓)" else "(not installed)"}",
        "none" to "None",
    ).forEach { (id, label) ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = tools == id, onCheckedChange = {
                prefs.edit().putString("tools_mode", id).apply(); refresh()
            })
            Text(label, Modifier.padding(start = 8.dp))
        }
    }
    if (termux) Text("In Termux: pkg install ffmpeg nodejs. Qumi still needs " +
        "the Termux RUN_COMMAND permission before asking Termux to run anything.")
}

@Composable
private fun PermissionsSection(activity: MainActivity, refresh: () -> Unit) {
    val context = LocalContext.current
    var warnSpec by remember { mutableStateOf<PermissionCatalog.Spec?>(null) }
    var ignoreSpec by remember { mutableStateOf<PermissionCatalog.Spec?>(null) }
    var ignoreStep by remember { mutableStateOf(1) }
    Section("More permissions — off by default, warned stubs")
    Text("Each permission exists for a named assistant feature (shown " +
        "under it). Denied = feature off. Ignore-warnings takes " +
        "10 escalating confirmations and then locks — and still only works " +
        "if Android actually granted the permission.")
    PermissionCatalog.specs().forEach { s ->
        val granted = PermissionCatalog.granted(context, s)
        val locked = PermissionCatalog.ignoreLocked(context, s.id)
        Button(
            onClick = { if (locked) requestPermission(activity, s) else warnSpec = s },
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp),
        ) {
            Text("${s.label}: ${if (granted) "ON (Android granted)" else "off"}" +
                (if (s.ageGatedTeenPlus) " · teen+" else "") +
                (if (locked) " · warnings ignored (locked)" else ""))
        }
        Text("For: ${s.assistantFeature}")
        if (!locked) {
            TextButton(onClick = { ignoreSpec = s; ignoreStep = 1 }) {
                Text("Ignore warnings for ${s.label}…")
            }
        } else {
            Text(if (granted) "Warnings locked-ignored; Android granted it."
                else "Warnings locked-ignored, but Android has NOT granted " +
                    "it — feature stays OFF. Ignore never bypasses Android.")
        }
    }
    warnSpec?.let { s ->
        AlertDialog(onDismissRequest = { warnSpec = null },
            title = { Text(s.label) },
            text = { Text(s.why + "\n\nOnly enable in the official OpenFiddles " +
                "build. Unofficial versions could be spies.") },
            confirmButton = { TextButton(onClick = {
                warnSpec = null; requestPermission(activity, s)
            }) { Text("I understand, continue") } },
            dismissButton = { TextButton(onClick = { warnSpec = null }) { Text("Cancel") } })
    }
    ignoreSpec?.let { s ->
        AlertDialog(onDismissRequest = { ignoreSpec = null },
            title = { Text("Ignore warnings — ${s.label}") },
            text = { Text(PermissionCatalog.escalatingWarning(s, ignoreStep)) },
            confirmButton = { TextButton(onClick = {
                val locked = PermissionCatalog.confirmIgnoreWarning(context, s.id)
                if (locked) {
                    Toast.makeText(context,
                        if (PermissionCatalog.granted(context, s))
                            "Warnings locked-ignored; feature may run"
                        else "Warnings locked-ignored, but Android has not " +
                            "granted it — feature stays OFF",
                        Toast.LENGTH_LONG).show()
                    ignoreSpec = null; refresh()
                } else ignoreStep++
            }) { Text(if (ignoreStep >= 10) "I understand — lock it"
                      else "Continue ($ignoreStep/10)") } },
            dismissButton = { TextButton(onClick = { ignoreSpec = null }) {
                Text("Stop — keep warnings") } })
    }
}

private fun requestPermission(activity: MainActivity, s: PermissionCatalog.Spec) {
    if (s.id == "screen_stream") {
        // MediaProjection per-session consent; result starts the
        // real H.264 ScreenStreamService (MainActivity.onActivityResult).
        try {
            val mpm = activity.getSystemService(
                android.media.projection.MediaProjectionManager::class.java)
            activity.startActivityForResult(mpm.createScreenCaptureIntent(), 71)
            Toast.makeText(activity,
                "Android will ask to share your screen. Streaming " +
                    "starts only if you allow it.",
                Toast.LENGTH_LONG).show()
        } catch (e: Exception) {
            Toast.makeText(activity, "Screen streaming unavailable: ${e.message}",
                Toast.LENGTH_SHORT).show()
        }
        return
    }
    val intent = PermissionCatalog.requestIntent(activity, s)
    if (intent != null) {
        try { activity.startActivity(intent) }
        catch (e: Exception) {
            Toast.makeText(activity, "That system screen is unavailable here",
                Toast.LENGTH_SHORT).show()
        }
        return
    }
    if (s.permission != null) {
        activity.requestPermissions(arrayOf(s.permission), 70)
        return
    }
    Toast.makeText(activity, "${s.label} is a declared stub — nothing to grant yet",
        Toast.LENGTH_SHORT).show()
}

@Composable
private fun HiddenAdbSection(context: Context, refresh: () -> Unit) {
    val prefs = QumiService.prefs(context)
    var taps by remember { mutableStateOf(0) }
    val revealed = prefs.getBoolean("adb_section_revealed", false) || taps >= 7
    Section("About this build")
    Button(
        onClick = {
            taps++
            if (taps >= 7) {
                prefs.edit().putBoolean("adb_section_revealed", true).apply()
                Toast.makeText(context, "Developer pairing section unlocked below",
                    Toast.LENGTH_SHORT).show()
            }
            refresh()
        },
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp),
    ) { Text("Qumi 0.9.0 · native Material 3 · tap 7 times for developer pairing") }
    if (!revealed) return
    Section("Developer pairing (ADB / Shizuku) — hidden on purpose")
    Text(DeepMenu.statusText(context))
    Text("Developers only. Qumi never bypasses Android security: pairing " +
        "happens in Android's Wireless debugging screen or in Shizuku, " +
        "with a code YOU type there. Anyone who pairs can control this " +
        "phone — only pair computers you own.\n\n" +
        "1. Open Developer options (below). Missing? Settings > About " +
        "phone > tap Build number 7 times.\n" +
        "2. Turn on Wireless debugging.\n" +
        "3. 'Pair device with pairing code' shows IP:port + 6-digit code.\n" +
        "4. On your computer: adb pair <ip:port>, type the code.\n" +
        "5. adb connect <ip:port from the main Wireless debugging screen>.")
    Button(onClick = { openSettings(context, Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS) }) {
        Text("Open Developer options")
    }
    Button(onClick = {
        try { context.startActivity(Intent("android.settings.WIRELESS_DEBUGGING_SETTINGS")) }
        catch (e: Exception) {
            openSettings(context, Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS)
        }
    }) { Text("Open Wireless debugging settings") }
    val shizuku = remember {
        try { context.packageManager.getPackageInfo("moe.shizuku.privileged.api", 0); true }
        catch (e: Exception) { false }
    }
    Text("Shizuku ${if (shizuku) "is installed" else "is not installed"}. " +
        "Pairing/starting happens inside Shizuku itself; Qumi does not " +
        "bundle or start it.")
    if (shizuku) {
        Button(onClick = {
            val i = context.packageManager
                .getLaunchIntentForPackage("moe.shizuku.privileged.api")
            if (i != null) context.startActivity(i)
        }) { Text("Open Shizuku (pair there)") }
    }
    var code by remember { mutableStateOf("") }
    OutlinedTextField(code, { code = it },
        label = { Text("Pairing code shown by Android (your notes only)") })
    Button(onClick = {
        if (code.trim().length < 6) {
            Toast.makeText(context, "Pairing codes are 6 digits", Toast.LENGTH_SHORT).show()
        } else {
            prefs.edit().putString("adb_pairing_code_note", code.trim()).apply()
            code = ""
            Toast.makeText(context,
                "Saved locally, never sent. Type it into Android/adb yourself.",
                Toast.LENGTH_LONG).show()
            refresh()
        }
    }) { Text("Save pairing code note (on this phone only)") }
    val saved = prefs.getString("adb_pairing_code_note", "") ?: ""
    if (saved.isNotEmpty())
        Text("A pairing code note is saved (${saved.length} digits, hidden). " +
            "Codes expire quickly.")
    Button(onClick = {
        prefs.edit().putBoolean("adb_section_revealed", false)
            .remove("adb_pairing_code_note").apply()
        taps = 0; refresh()
    }) { Text("Hide this section again") }
}

private fun openSettings(context: Context, action: String) {
    try { context.startActivity(Intent(action)) }
    catch (e: Exception) {
        try { context.startActivity(Intent(Settings.ACTION_SETTINGS)) }
        catch (ignored: Exception) {}
    }
}

@Composable
private fun AssistantSection(activity: MainActivity, refresh: () -> Unit) {
    val context = LocalContext.current
    val prefs = QumiService.prefs(context)
    var dialog by remember { mutableStateOf<Pair<String, String>?>(null) }
    Section("Assistant actions")
    Text("Real actions, each gated by Android's grant + your opt-in. " +
        "Off by default. Qumi never bypasses a denial.")
    Text("Screen streaming (H.264): " + if (ScreenStreamService.isRunning())
            "RUNNING — " + ScreenStreamService.streamUrl(context)
        else "off. Android asks consent every session; this-phone-only " +
            "by default, LAN needs the toggle + token.")
    if (ScreenStreamService.lastError().isNotEmpty())
        Text(ScreenStreamService.lastError())
    Button(onClick = {
        if (ScreenStreamService.isRunning()) {
            ScreenStreamService.stop(context); refresh()
        } else {
            try {
                val mpm = activity.getSystemService(
                    android.media.projection.MediaProjectionManager::class.java)
                activity.startActivityForResult(mpm.createScreenCaptureIntent(), 71)
            } catch (e: Exception) {
                Toast.makeText(context, "Streaming unavailable: ${e.message}",
                    Toast.LENGTH_SHORT).show()
            }
        }
    }) {
        Text(if (ScreenStreamService.isRunning()) "Stop screen streaming"
             else "Start screen streaming (Android consent)")
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Switch(checked = prefs.getBoolean("stream_lan", false), onCheckedChange = {
            prefs.edit().putBoolean("stream_lan", it).apply(); refresh()
        })
        Text("Stream to LAN too (token required)", Modifier.padding(start = 8.dp))
    }
    Button(onClick = {
        val cm = context.getSystemService(ClipboardManager::class.java)
        cm?.setPrimaryClip(ClipData.newPlainText("Qumi stream",
            ScreenStreamService.streamUrl(context)))
        Toast.makeText(context, "Stream URL copied (has its token)",
            Toast.LENGTH_SHORT).show()
    }) { Text("Copy stream URL") }

    Text("Floating bubble: " + when {
        BubbleService.isRunning() -> "floating"
        BubbleService.canDraw(context) -> "allowed, not floating"
        else -> "draw-over-apps not granted"
    })
    Button(onClick = {
        when {
            BubbleService.isRunning() -> { BubbleService.stop(context); refresh() }
            !BubbleService.canDraw(context) -> {
                try {
                    context.startActivity(Intent(
                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                        android.net.Uri.parse("package:" + context.packageName)))
                } catch (e: Exception) {
                    Toast.makeText(context, "Overlay settings unavailable",
                        Toast.LENGTH_SHORT).show()
                }
            }
            else -> { BubbleService.start(context); refresh() }
        }
    }) {
        Text(if (BubbleService.isRunning()) "Hide floating bubble"
             else "Show floating bubble")
    }

    Section("Reminders & alarms")
    Text("Exact alarms: " + if (AssistantActions.canExactAlarm(context))
            "granted — reminders fire on the minute."
        else "not granted — reminders fire approximately.")
    var label by remember { mutableStateOf("") }
    var minutes by remember { mutableStateOf("") }
    OutlinedTextField(label, { label = it }, label = { Text("Reminder label") })
    OutlinedTextField(minutes, { minutes = it },
        label = { Text("In how many minutes?") })
    Button(onClick = {
        val mins = minutes.trim().toLongOrNull()
        if (mins == null) {
            Toast.makeText(context, "Minutes must be a number", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(context, AssistantActions.scheduleReminder(context,
                System.currentTimeMillis() + mins * 60_000,
                label.ifBlank { "Reminder" }), Toast.LENGTH_LONG).show()
            refresh()
        }
    }) { Text("Set reminder") }
    AssistantActions.reminders(context).forEach { r ->
        Button(onClick = {
            Toast.makeText(context, AssistantActions.cancelReminder(context, r.id),
                Toast.LENGTH_SHORT).show(); refresh()
        }) {
            Text("Cancel: ${r.label} · ${java.util.Date(r.atMillis)}" +
                if (r.exact) " (exact)" else " (approx)")
        }
    }

    Section("Read-only assistant reads (opt-in)")
    Text("Each read needs its toggle AND Android's grant. Read-only: " +
        "Qumi never sends SMS, and never premium SMS.")
    listOf(
        "assistant_read_sms" to "Assistant may read SMS (read-only)",
        "assistant_read_calls" to "Assistant may read call log (read-only)",
        "assistant_read_notifications" to "Assistant may read active notifications",
        "perm_learn_screen_text" to "Learn from screen TEXT (queued asleep/forced)",
    ).forEach { (key, text) ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = prefs.getBoolean(key, false), onCheckedChange = {
                prefs.edit().putBoolean(key, it).apply(); refresh()
            })
            Text(text, Modifier.padding(start = 8.dp))
        }
    }
    Button(onClick = { dialog = "Recent texts" to AssistantActions.smsSummary(context, 10) }) {
        Text("Show recent texts")
    }
    Button(onClick = { dialog = "Recent calls" to AssistantActions.callLogSummary(context, 10) }) {
        Text("Show recent calls")
    }
    Button(onClick = {
        dialog = "Notifications" to QumiNotificationListener.activeSummary(context, 10)
    }) { Text("Show active notifications") }
    Button(onClick = {
        AssistantActions.locationOnce(context) { text ->
            activity.runOnUiThread { dialog = "Location" to text }
        }
    }) { Text("Where am I? (one fix, tap-only)") }
    if (AssistantActions.termuxInstalled(context)) {
        var cmd by remember { mutableStateOf("") }
        OutlinedTextField(cmd, { cmd = it },
            label = { Text("Termux command (you type it)") })
        Button(onClick = {
            dialog = "Termux" to AssistantActions.runInTermux(context, cmd)
        }) { Text("Run in Termux") }
    } else {
        Text("Termux is not installed, so run-commands are not offered.")
    }
    dialog?.let { (title, body) ->
        AlertDialog(onDismissRequest = { dialog = null },
            title = { Text(title) }, text = { Text(body) },
            confirmButton = {
                TextButton(onClick = { dialog = null }) { Text("OK") }
            })
    }
}

@Composable
private fun TrainSection(context: Context) {
    var epochs by remember { mutableStateOf("") }
    var textA by remember { mutableStateOf("") }
    var textB by remember { mutableStateOf("") }
    var urlC by remember { mutableStateOf("") }
    var confirmC by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf<Pair<String, String>?>(null) }
    fun epochsOf() = epochs.trim().toIntOrNull() ?: 1
    fun run(which: String, call: () -> String) {
        Toast.makeText(context, "Training $which…", Toast.LENGTH_SHORT).show()
        Thread {
            val out = try { call() }
                catch (e: Exception) { "Train $which failed: ${e.message}" }
            (context as? android.app.Activity)?.runOnUiThread {
                dialog = "Train $which" to out
            }
        }.start()
    }
    Section("Train her")
    Text("A: corpus text · B: user:/qumi: pairs · C: scrape one page " +
        "you explicitly agree to. Epochs 1-20.")
    OutlinedTextField(epochs, { epochs = it }, label = { Text("Epochs (1-20)") })
    OutlinedTextField(textA, { textA = it },
        label = { Text("A: corpus text") }, minLines = 3)
    Button(onClick = {
        run("A") { QumiApi.trainReport(QumiApi.trainA(context, textA, epochsOf())) }
    }) { Text("Train A (corpus)") }
    OutlinedTextField(textB, { textB = it },
        label = { Text("B: user: hi / qumi: hello friend pairs") }, minLines = 3)
    Button(onClick = {
        run("B") { QumiApi.trainReport(QumiApi.trainB(context, textB, epochsOf())) }
    }) { Text("Train B (pairs)") }
    OutlinedTextField(urlC, { urlC = it },
        label = { Text("C: https:// page to scrape + train") })
    Button(onClick = { confirmC = true }) { Text("Train C (scrape, consent first)") }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = {
            run("status") { QumiApi.trainReport(QumiApi.trainStatus(context)) }
        }) { Text("Status") }
        Button(onClick = {
            run("cancel") { QumiApi.trainReport(QumiApi.trainCancel(context)) }
        }) { Text("Cancel training") }
    }
    if (confirmC) {
        AlertDialog(onDismissRequest = { confirmC = false },
            title = { Text("Scrape this exact page?") },
            text = { Text("Qumi will fetch $urlC and learn from its text. " +
                "Only agree for pages you have the right to use. " +
                "This consent is for this one page, this once.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmC = false
                    val url = urlC.trim()
                    run("C") { QumiApi.trainReport(QumiApi.trainC(context, url, true)) }
                }) { Text("I agree, scrape it") }
            },
            dismissButton = {
                TextButton(onClick = { confirmC = false }) { Text("Cancel") }
            })
    }
    dialog?.let { (title, body) ->
        AlertDialog(onDismissRequest = { dialog = null },
            title = { Text(title) }, text = { Text(body) },
            confirmButton = {
                TextButton(onClick = { dialog = null }) { Text("OK") }
            })
    }
}

@Composable
private fun EnvDashboardSection(context: Context, refresh: () -> Unit) {
    var pin by remember { mutableStateOf("") }
    var dialog by remember { mutableStateOf<Pair<String, String>?>(null) }
    Section("Tiny Linux env (libqq-env)")
    Text(EnvInstaller.statusText(context))
    Text("Official mirror only: " + EnvInstaller.downloadUrl() +
        " — SHA-256 verified before unpacking; unpack rejects " +
        "traversal/symlinks/devices. Not bundled, files only.")
    OutlinedTextField(pin, { pin = it },
        label = { Text("Optional pinned SHA-256") })
    Button(onClick = {
        Toast.makeText(context, "Downloading env…", Toast.LENGTH_SHORT).show()
        Thread {
            val out = try {
                EnvInstaller.install(context, pin) { _, _, _ -> }
            } catch (e: Exception) { "Env install failed: ${e.message}" }
            (context as? android.app.Activity)?.runOnUiThread {
                dialog = "Tiny Linux env" to out; refresh()
            }
        }.start()
    }) {
        Text(if (EnvInstaller.installed(context)) "Reinstall tiny Linux env"
             else "Download tiny Linux env")
    }
    if (EnvInstaller.installed(context)) {
        Button(onClick = {
            Toast.makeText(context, EnvInstaller.remove(context),
                Toast.LENGTH_SHORT).show(); refresh()
        }) { Text("Delete tiny Linux env") }
    }
    Section("Standalone dashboard")
    Text(DashboardRunner.statusText(context))
    if (DashboardRunner.bundled(context)) {
        Button(onClick = {
            if (DashboardRunner.isRunning()) {
                Toast.makeText(context, DashboardRunner.stop(),
                    Toast.LENGTH_SHORT).show(); refresh()
            } else {
                Thread {
                    val out = DashboardRunner.start(context)
                    (context as? android.app.Activity)?.runOnUiThread {
                        dialog = "Dashboard" to out; refresh()
                    }
                }.start()
            }
        }) {
            Text(if (DashboardRunner.isRunning()) "Stop dashboard"
                 else "Start dashboard")
        }
    }
    Text("Session restore: " + ChatStore(context).restoreReport())
    dialog?.let { (title, body) ->
        AlertDialog(onDismissRequest = { dialog = null },
            title = { Text(title) }, text = { Text(body) },
            confirmButton = {
                TextButton(onClick = { dialog = null }) { Text("OK") }
            })
    }
}

/**
 * Update card (issue #7): real GitHub check through her local qq
 * server, real APK download with progress, real hand-off to Android's
 * own install screen. Offline skips plainly and never fakes a result.
 */
@Composable
private fun UpdateSection(activity: MainActivity) {
    val context = LocalContext.current
    var status by remember { mutableStateOf<UpdateChecker.Status?>(null) }
    var checking by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var progress by remember { mutableStateOf(0f) }
    var progressLine by remember { mutableStateOf("") }
    var spokenLine by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<UpdateChecker.DownloadResult?>(null) }

    Section("Update")
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant,
            contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
    ) {
        Column(
            Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Installed build: ${UpdateChecker.installedVersion(context)}",
                style = MaterialTheme.typography.bodyMedium)
            if (message.isNotEmpty()) {
                Text(
                    message,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            if (spokenLine.isNotEmpty()) {
                Text(
                    spokenLine,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            if (progressLine.isNotEmpty()) {
                Text(progressLine, style = MaterialTheme.typography.bodySmall)
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            Button(
                onClick = {
                    checking = true
                    message = "Checking GitHub for a newer Qumi…"
                    result = null
                    Thread {
                        val st = UpdateChecker.check(context)
                        activity.runOnUiThread {
                            checking = false
                            status = st
                            message = st.line
                        }
                    }.start()
                },
                enabled = !checking && !downloading,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .semantics { contentDescription = A11yState.LABEL_CHECK_UPDATE },
            ) { Text(if (checking) "Checking…" else "Check for updates") }

            val st = status
            val done = result
            if (done != null && done.ok && done.file != null) {
                Button(
                    onClick = {
                        val file = done.file ?: return@Button
                        if (!UpdateChecker.canInstall(context)) {
                            UpdateChecker.openInstallPermissionSettings(context)
                            Toast.makeText(context,
                                "Allow installs from Qumi, then come back and tap Install again.",
                                Toast.LENGTH_LONG).show()
                        } else {
                            try {
                                context.startActivity(UpdateChecker.installIntent(context, file))
                            } catch (e: Exception) {
                                Toast.makeText(context,
                                    "Android's install screen is unavailable: ${e.message}",
                                    Toast.LENGTH_LONG).show()
                            }
                        }
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_INSTALL_UPDATE },
                ) { Text("Install update") }
            } else if (st != null && st.newer()) {
                Button(
                    onClick = {
                        if (downloading) return@Button
                        downloading = true
                        progress = 0f
                        spokenLine = ""
                        progressLine = "Starting the update download…"
                        val snap = st
                        Thread {
                            var lastPct = -1
                            val res = UpdateChecker.downloadApk(context, snap) { d, t ->
                                activity.runOnUiThread {
                                    if (t > 0) progress = (d.toFloat() / t).coerceIn(0f, 1f)
                                    val pct = if (t > 0) (d * 100 / t).toInt().coerceAtMost(100) else -1
                                    progressLine = if (t > 0)
                                        "Downloading update: $pct% ($d / $t bytes)"
                                    else "Downloading update: $d bytes"
                                    if (pct >= 0 && A11yState.shouldSpeakProgress(
                                            lastPct, pct, d >= t && t > 0)) {
                                        lastPct = pct
                                        spokenLine = A11yState.updateProgressAnnouncement(d, t)
                                    }
                                }
                            }
                            activity.runOnUiThread {
                                downloading = false
                                progressLine = ""
                                spokenLine = ""
                                result = res
                                message = res.line
                            }
                        }.start()
                    },
                    enabled = !downloading,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_DOWNLOAD_UPDATE },
                ) { Text(if (downloading) "Downloading…" else "Download update") }
            }
        }
    }
}

/**
 * Model download card (issue #11, Material 3): real list from her qq
 * server, free-space check first, one real download on tap, progress
 * and cancel, checksum check when published. Never touches her brain
 * data or diary.
 */
@Composable
private fun ModelDownloadSection(activity: MainActivity) {
    val context = LocalContext.current
    var free by remember { mutableStateOf(ModelManager.freeBytes(context)) }
    var local by remember { mutableStateOf(ModelManager.installed(context)) }
    var statusLine by remember { mutableStateOf("") }
    var catalog by remember { mutableStateOf<ModelManager.Catalog?>(null) }
    var loading by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var progress by remember { mutableStateOf(0f) }
    var progressLine by remember { mutableStateOf("") }
    var spokenLine by remember { mutableStateOf("") }
    var cancelFlag by remember { mutableStateOf<AtomicBoolean?>(null) }
    var confirmReplace by remember { mutableStateOf<ModelManager.Entry?>(null) }

    fun startDownload(entry: ModelManager.Entry, allowReplace: Boolean) {
        if (downloading) return
        if (!ConnectivityWatcher.isOnline(context)) {
            statusLine = ModelState.NO_NETWORK_LINE
            return
        }
        val freeNow = ModelManager.freeBytes(context)
        val chk = ModelState.check(true, entry.sizeKnown, entry.size, freeNow)
        if (chk.status != "ok") {
            statusLine = chk.line
            free = freeNow
            return
        }
        downloading = true
        spokenLine = ""
        progress = 0f
        progressLine = ModelState.progressLine(entry.name, 0, entry.size, entry.size > 0)
        val flag = AtomicBoolean(false)
        cancelFlag = flag
        Thread {
            var lastPct = -1
            val res = ModelManager.download(context, entry, allowReplace,
                ModelManager.Progress { done, total, totalKnown ->
                    activity.runOnUiThread {
                        if (totalKnown && total > 0) {
                            progress = (done.toFloat() / total).coerceIn(0f, 1f)
                        }
                        progressLine = ModelState.progressLine(entry.name, done, total, totalKnown)
                        val pct = if (totalKnown && total > 0)
                            (done * 100 / total).toInt().coerceAtMost(100) else -1
                        val finished = totalKnown && total > 0 && done >= total
                        if (pct >= 0 && A11yState.shouldSpeakProgress(lastPct, pct, finished)) {
                            lastPct = pct
                            spokenLine = A11yState.progressAnnouncement(done, total, totalKnown)
                        }
                    }
                }, flag)
            activity.runOnUiThread {
                downloading = false
                cancelFlag = null
                progressLine = ""
                spokenLine = ""
                statusLine = res.line
                local = ModelManager.installed(context)
                free = ModelManager.freeBytes(context)
            }
        }.start()
    }

    Section("Model")
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant,
            contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
    ) {
        Column(
            Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Model files Qumi can use. A model goes in the folder Qumi " +
                "already uses for her brain (qq.agent/models). Her .neurons data " +
                "and diary are never touched. Nothing downloads on its own: you " +
                "tap once to say yes.")
            Text(ModelState.freeSpaceLine(free), style = MaterialTheme.typography.bodyMedium)
            if (local.isEmpty()) {
                Text("No model is on the phone yet.", style = MaterialTheme.typography.bodyMedium)
            } else {
                local.forEach { m ->
                    Text("On the phone: " + ModelState.itemLine(m.name, m.sizeKnown, m.size, true),
                        style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (statusLine.isNotEmpty()) {
                Text(
                    statusLine,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            Button(
                onClick = {
                    if (downloading || loading) return@Button
                    if (!ConnectivityWatcher.isOnline(context)) {
                        statusLine = ModelState.NO_NETWORK_LINE
                        return@Button
                    }
                    loading = true
                    statusLine = "Checking for published model files…"
                    Thread {
                        val cat = try {
                            ModelManager.fetchCatalog(context, ModelManager.installed(context))
                        } catch (e: Exception) {
                            ModelManager.Catalog().apply {
                                status = "failed"
                                line = "Could not read the model list: ${e.message}"
                            }
                        }
                        activity.runOnUiThread {
                            loading = false
                            catalog = cat
                            statusLine = cat.line.ifEmpty { ModelState.NO_MODEL_LINE }
                            local = ModelManager.installed(context)
                            free = ModelManager.freeBytes(context)
                        }
                    }.start()
                },
                enabled = !downloading && !loading,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .semantics { contentDescription = A11yState.LABEL_SHOW_MODELS },
            ) { Text(if (loading) "Checking…" else "Show model files Qumi can use") }

            val cat = catalog
            if (cat != null) {
                cat.entries.forEach { e ->
                    val onPhone = ModelManager.findExisting(local, e.name) != null
                    Text(ModelState.itemLine(e.name, e.sizeKnown, e.size, onPhone),
                        style = MaterialTheme.typography.bodyMedium)
                    val chk = ModelState.check(
                        ConnectivityWatcher.isOnline(context), e.sizeKnown, e.size, free)
                    if (chk.status != "ok") {
                        Text(chk.line, style = MaterialTheme.typography.bodySmall)
                    } else {
                        Text(ModelState.fitLine(e.sizeKnown, e.size, free),
                            style = MaterialTheme.typography.bodySmall)
                        if (!downloading) {
                            Button(
                                onClick = {
                                    if (onPhone) confirmReplace = e
                                    else startDownload(e, false)
                                },
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 48.dp)
                                    .semantics {
                                        contentDescription = if (onPhone)
                                            A11yState.LABEL_MODEL_REPLACE
                                        else A11yState.LABEL_MODEL_DOWNLOAD
                                    },
                            ) {
                                Text((if (onPhone) "Replace " else "Download ") +
                                    e.name + " (" + ModelState.formatBytes(e.size) + ")")
                            }
                        }
                    }
                }
            }
            if (downloading) {
                if (spokenLine.isNotEmpty()) {
                    Text(
                        spokenLine,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier
                            .fillMaxWidth()
                            .semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                if (progressLine.isNotEmpty()) {
                    Text(progressLine, style = MaterialTheme.typography.bodySmall)
                }
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedButton(
                    onClick = {
                        cancelFlag?.set(true)
                        progressLine = "Cancelling…"
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_CANCEL_MODEL_DOWNLOAD },
                ) { Text("Cancel download") }
            }
        }
    }

    confirmReplace?.let { entry ->
        AlertDialog(
            onDismissRequest = { confirmReplace = null },
            title = { Text("Replace this model?") },
            text = { Text("A model with this name is already on the phone. " +
                "The old file is deleted only after the new copy arrives and " +
                "passes its check.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmReplace = null
                    startDownload(entry, true)
                }) { Text("Yes, replace it") }
            },
            dismissButton = {
                TextButton(onClick = { confirmReplace = null }) { Text("Cancel") }
            },
        )
    }
}

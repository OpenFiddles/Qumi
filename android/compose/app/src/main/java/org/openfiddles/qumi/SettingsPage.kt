package org.openfiddles.qumi

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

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
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("system", "light", "dark").forEach { m ->
                FilterChip(
                    selected = Appearance.mode(context) == m,
                    onClick = {
                        prefs.edit().putString("appearance_mode", m).apply()
                        onAppearance(m, Appearance.accentName(context)); refresh()
                    },
                    label = { Text(m) })
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("dynamic" to "Material You", "ember" to "Ember",
                   "sky" to "Sky", "grape" to "Grape", "mint" to "Mint").forEach { (a, label) ->
                FilterChip(
                    selected = Appearance.accentName(context) == a,
                    onClick = {
                        prefs.edit().putString("appearance_accent", a).apply()
                        onAppearance(Appearance.mode(context), a); refresh()
                    },
                    label = { Text(label) })
            }
        }
        if (!Appearance.dynamicAvailable())
            Text("Material You dynamic color needs Android 12+; Ember palette is used instead.")

        TokenSection(context, ::refresh)
        CpuToolsSection(context, ::refresh)
        PermissionsSection(activity, ::refresh)
        HiddenAdbSection(context, ::refresh)

        Section("Everything else")
        Text("File learning, sensitive permissions, QBits toggle, " +
            "export/import .neurons, crash log:")
        Button(onClick = {
            context.startActivity(Intent(context, SettingsActivity::class.java))
        }) { Text("Open full Settings") }
        Text("Qumi 0.8.0 · native Material 3 · no WebView in the main UI")
    }
}

@Composable
private fun Section(title: String) {
    Text(title, fontWeight = FontWeight.Bold,
        style = androidx.compose.material3.MaterialTheme.typography.titleLarge,
        modifier = Modifier.padding(top = 16.dp))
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
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(0, 1, 2, 4, 8).filter { it <= cores }.forEach { n ->
            FilterChip(selected = chosen == n, onClick = {
                prefs.edit().putInt("cpu_cores", n)
                    .putBoolean("server_restart_requested", true).apply()
                refresh()
            }, label = { Text(if (n == 0) "all" else "$n") })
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
        Button(onClick = {
            if (locked) requestPermission(activity, s) else warnSpec = s
        }) {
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
        // MediaProjection per-session consent; encoder not built
        // yet, so no frames are captured or sent in this build.
        try {
            val mpm = activity.getSystemService(
                android.media.projection.MediaProjectionManager::class.java)
            activity.startActivityForResult(mpm.createScreenCaptureIntent(), 71)
            Toast.makeText(activity,
                "Android will ask to share your screen. Streaming " +
                    "encoder is not built yet — nothing is captured.",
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
    Button(onClick = {
        taps++
        if (taps >= 7) {
            prefs.edit().putBoolean("adb_section_revealed", true).apply()
            Toast.makeText(context, "Developer pairing section unlocked below",
                Toast.LENGTH_SHORT).show()
        }
        refresh()
    }) { Text("Qumi 0.8.0 · native Material 3 · tap 7 times for developer pairing") }
    if (!revealed) return
    Section("Developer pairing (ADB / Shizuku) — hidden on purpose")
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

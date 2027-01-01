package org.openfiddles.qumi

import android.app.Activity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File

/**
 * One small plain line at the top of the screen for the offline state
 * (issue #10). Reads the real shared ConnectivityWatcher; announces
 * itself through the polite live region (issue #12). Wraps at large
 * text and keeps a 48dp minimum height.
 */
@Composable
fun OfflineBanner() {
    val context = LocalContext.current
    var line by remember { mutableStateOf(ConnectivityWatcher.currentLine(context) ?: "") }
    DisposableEffect(Unit) {
        val listener = ConnectivityWatcher.Listener { l -> line = l ?: "" }
        ConnectivityWatcher.install(context)
        ConnectivityWatcher.add(listener)
        onDispose { ConnectivityWatcher.remove(listener) }
    }
    if (line.isEmpty()) return
    Surface(
        color = MaterialTheme.colorScheme.secondaryContainer,
        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(
            text = line,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .padding(horizontal = 16.dp, vertical = 10.dp)
                .semantics {
                    liveRegion = LiveRegionMode.Polite
                    contentDescription = line
                },
        )
    }
}

private fun readSmallCrashNote(f: File): String? {
    return try {
        if (!f.isFile) null else f.readText().take(4096)
    } catch (e: Exception) {
        null
    }
}

/**
 * Crash recovery card (issue #9) in Material 3. Shows when the last
 * run left a crash note. Read-only on her brain and diary: the data
 * line runs the real `qq verify` command and the button runs the real
 * `qq backup` command. "Start Qumi" dismisses the card and deletes the
 * crash file, so one crash shows at most one card. The card announces
 * itself when it appears (issue #12).
 */
@Composable
fun CrashRecoveryCard(activity: Activity) {
    val context = LocalContext.current
    val view = LocalView.current
    val file = remember { File(context.filesDir, CrashState.FILE_NAME) }
    var present by remember { mutableStateOf(file.isFile) }
    var info by remember { mutableStateOf<CrashState.CrashInfo?>(null) }
    var loaded by remember { mutableStateOf(false) }
    var verifyText by remember { mutableStateOf("Checking her data…") }
    var backupText by remember { mutableStateOf("") }
    var backupRunning by remember { mutableStateOf(false) }
    var backupDone by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        if (!present) return@LaunchedEffect
        val text = readSmallCrashNote(file)
        info = CrashState.parse(text)
        loaded = true
        val announce = A11yState.crashAnnouncement(info)
        view.post { view.announceForAccessibility(announce) }
        val app = context.applicationContext
        Thread {
            val line = try {
                CrashState.verifyLine(QumiService.runQqReadOnly(app, "verify"))
            } catch (e: Exception) {
                CrashState.verifyError(e.message)
            }
            activity.runOnUiThread { verifyText = line }
        }.start()
    }

    if (!present || !loaded) return
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(8.dp),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surface,
            contentColor = MaterialTheme.colorScheme.onSurface,
        ),
        elevation = CardDefaults.cardElevation(defaultElevation = 6.dp),
    ) {
        Column(
            Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                CrashState.HEADLINE,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
            Text(
                if (info == null) CrashState.unreadable() else CrashState.detail(info),
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(
                verifyText,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
            if (backupText.isNotEmpty()) {
                Text(
                    backupText,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    onClick = {
                        if (backupRunning || backupDone) return@OutlinedButton
                        backupRunning = true
                        backupText = "Making a backup…"
                        val app = context.applicationContext
                        Thread {
                            val line = try {
                                CrashState.backupLine(QumiService.runQqReadOnly(app, "backup"))
                            } catch (e: Exception) {
                                CrashState.backupError(e.message)
                            }
                            activity.runOnUiThread {
                                backupRunning = false
                                backupDone = line.startsWith("Backup done")
                                backupText = line
                            }
                        }.start()
                    },
                    enabled = !backupRunning && !backupDone,
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_SAVE_BACKUP },
                ) { Text("Save a backup") }
                Button(
                    onClick = {
                        present = false
                        try { file.delete() } catch (ignored: Exception) {}
                    },
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_START_QUMI },
                ) { Text("Start Qumi") }
            }
        }
    }
}

/** Small labeled secondary action used across Compose pages (48dp min). */
@Composable
fun QumiOutlinedAction(
    text: String,
    label: String,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    OutlinedButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier
            .heightIn(min = 48.dp)
            .semantics { contentDescription = label },
    ) { Text(text) }
}

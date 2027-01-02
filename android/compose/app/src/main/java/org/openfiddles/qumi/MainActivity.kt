package org.openfiddles.qumi

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateFloat
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.File
import kotlin.random.Random

/**
 * Qumi 1.0.0 RC — maximum native Android: Jetpack Compose Material 3 /
 * Material You (official BOM + material3 + dynamic color), NO
 * WebView in the main UI, slim top bar (the old huge WebView
 * header is gone), bottom navigation in portrait and a
 * NavigationRail in landscape/wide. Shares QumiServer/QumiApi/
 * ChatStore with the Java fallback build; same package and brain.
 */
class MainActivity : ComponentActivity() {
    /** One shared text waiting to land in the message box (issue #13). */
    val incomingShare = mutableStateOf<ShareState.Result?>(null)

    /** Restored chat snapshot read once at start (issue #15). */
    var resumeSnapshot: ChatResumeState.Snapshot? = null
        private set

    /** Set by the Compose chat so the activity can save what is on screen. */
    var snapshotProvider: (() -> ChatResumeState.Snapshot?)? = null

    /** Set by the Compose chat so closing or leaving the app stops
     *  reading a reply out loud (issue #17). */
    var speakerStop: (() -> Unit)? = null

    /** Read the restored snapshot once, then let live screen state replace it. */
    fun takeResumeSnapshot(): ChatResumeState.Snapshot? {
        val s = resumeSnapshot
        resumeSnapshot = null
        return s
    }

    companion object {
        const val KEY_CHAT_RESUME = "qumi_chat_resume_v1"
    }

    /** Small resume file in the app's own files folder (issue #15). */
    private fun saveResumeSnapshot() {
        val snap = snapshotProvider?.invoke() ?: return
        ChatResumeState.save(filesDir, snap)
    }

    override fun onStop() {
        super.onStop()
        speakerStop?.invoke()
        saveResumeSnapshot()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        val snap = snapshotProvider?.invoke()
        if (snap != null) outState.putString(KEY_CHAT_RESUME, ChatResumeState.encode(snap))
    }

    /** Null when this is not a supported text/plain share. Never sends. */
    private fun shareFromIntent(intent: Intent?): ShareState.Result? {
        if (intent == null || intent.action != Intent.ACTION_SEND) return null
        val r = ShareState.fromShare(intent.type,
            intent.getCharSequenceExtra(Intent.EXTRA_TEXT))
        return if (r.accepted) r else null
    }

    private fun savePendingShare(r: ShareState.Result) {
        QumiService.prefs(this).edit()
            .putString("share_pending_text", r.text)
            .putBoolean("share_pending_trimmed", r.trimmed)
            .putString("share_pending_note", r.note)
            .apply()
    }

    private fun takePendingShare(): ShareState.Result? {
        val p = QumiService.prefs(this)
        if (!p.contains("share_pending_text")) return null
        val text = p.getString("share_pending_text", "") ?: ""
        val trimmed = p.getBoolean("share_pending_trimmed", false)
        val note = p.getString("share_pending_note", "") ?: ""
        p.edit().remove("share_pending_text").remove("share_pending_trimmed")
            .remove("share_pending_note").apply()
        return ShareState.Result(true, text, trimmed, note)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val share = shareFromIntent(intent)
        // Fresh install: the first-run guide opens before the main screen.
        // A share that arrives before the guide is kept for when it ends.
        if (FirstRunState.needsGuide(FirstRunPrefs(this))) {
            if (share != null) savePendingShare(share)
            startActivity(Intent(this, FirstRunActivity::class.java))
            finish()
            return
        }
        if (share != null) incomingShare.value = share
        else takePendingShare()?.let { incomingShare.value = it }
        // Restore the saved chat and typed text (issue #15). Instance
        // state covers a rotation or process death; the small file in
        // the app folder covers a cold start after Android closed us.
        val blob = savedInstanceState?.getString(KEY_CHAT_RESUME)
        val saved = if (blob != null) ChatResumeState.decode(blob)
                    else ChatResumeState.load(filesDir)
        resumeSnapshot = ChatResumeState.guard(saved)
        try {
            val svc = Intent(this, QumiService::class.java)
            if (android.os.Build.VERSION.SDK_INT >= 26) startForegroundService(svc)
            else startService(svc)
        } catch (ignored: Exception) {}
        QumiService.writeDeviceStats(this)
        setContent { QumiApp(this) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        // Warm app: a second share replaces the draft and opens Chat.
        val r = shareFromIntent(intent) ?: return
        incomingShare.value = r
    }

    @Deprecated("startActivityForResult for MediaProjection consent")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == 71) {
            // MediaProjection consent -> real H.264 stream service.
            val ok = ScreenStreamService.startWithConsent(this, resultCode, data)
            android.widget.Toast.makeText(this,
                if (ok) "Screen streaming started: " + ScreenStreamService.streamUrl(this)
                else ScreenStreamService.lastError(),
                android.widget.Toast.LENGTH_LONG).show()
        }
    }

    fun enterPip() {
        if (android.os.Build.VERSION.SDK_INT < 26) return
        try {
            val params = android.app.PictureInPictureParams.Builder()
                .setAspectRatio(android.util.Rational(3, 4)).build()
            enterPictureInPictureMode(params)
        } catch (e: Exception) {
            android.widget.Toast.makeText(this,
                "PiP unavailable here (check Settings > Apps > Qumi > PiP)",
                android.widget.Toast.LENGTH_SHORT).show()
        }
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (ScreenStreamService.isRunning() &&
            QumiService.prefs(this).getBoolean("pip_while_streaming", true)) {
            enterPip()
        }
    }

    override fun onResume() {
        super.onResume()
        QumiCrashHandler.setScreen("Chat")
        if (QumiService.prefs(this).getBoolean("server_restart_requested", false)) {
            QumiService.prefs(this).edit()
                .putBoolean("server_restart_requested", false).apply()
            QumiServer.restart(this, null)
        }
    }
}

private data class Msg(val role: String, val text: String, val think: String = "")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QumiApp(activity: MainActivity) {
    val context = LocalContext.current
    val prefs = remember { QumiService.prefs(context) }
    var mode by remember { mutableStateOf(Appearance.mode(context)) }
    var accent by remember { mutableStateOf(Appearance.accentName(context)) }
    var sleeping by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("Waking Qumi up…") }
    var page by remember { mutableStateOf("chat") }
    var splash by remember { mutableStateOf(true) }
    // Restored chat and typed text (issue #15): read once, then let the
    // saved snapshot be replaced by live changes on screen.
    val resume = remember { activity.takeResumeSnapshot() }
    val store = remember { ChatStore(context) }
    val restoredSession = remember {
        resume?.let { r -> store.sessions().firstOrNull { it.id == r.sessionId } }
    }
    val initialSession = remember {
        (restoredSession ?: store.current()).also { if (restoredSession != null) store.select(it.id) }
    }
    var session by remember { mutableStateOf(initialSession) }
    var target by remember {
        mutableStateOf(resume?.target?.takeIf { it.isNotBlank() } ?: session.target)
    }
    // Past chats page (issue #19). The real chats live in ChatStore /
    // chat-ui-v1.json; ChatsState only holds the page state.
    val chats = remember { ChatsState() }
    var chatsTick by remember { mutableStateOf(0) }
    fun refreshChats() {
        chats.reload(store.sessions().map { s ->
            ChatsState.Chat(s.id, s.title, s.target, s.updated, s.pinned,
                s.messages.map { ChatsState.Message(it.role, it.text) })
        }, session.id)
        chatsTick++
    }
    LaunchedEffect(Unit) { refreshChats() }
    LaunchedEffect(page) { if (page == "chats") refreshChats() }
    val resumeMsgs = resume?.messages?.takeIf { it.isNotEmpty() }?.map { Msg(it.role, it.text) }
    val messages = remember {
        mutableStateListOf<Msg>().apply {
            addAll(resumeMsgs ?: session.messages.map { Msg(it.role, it.text) })
        }
    }
    var input by remember { mutableStateOf(resume?.draft ?: "") }
    var resumeLines by remember { mutableStateOf(ChatResumeState.lines(resume, true)) }
    var streaming by remember { mutableStateOf<String?>(null) }
    var recentTick by remember { mutableStateOf(0) }
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    // Read her replies out loud with the phone's own voice (issue #17).
    val speaker = remember { Speaker(context) }
    var speakingId by remember { mutableStateOf("") }
    var noVoice by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        speaker.onPlayingChanged = { id -> speakingId = id }
        speaker.onNoVoice = { noVoice = true; speakingId = "" }
    }
    DisposableEffect(Unit) {
        activity.speakerStop = { speaker.stopAll() }
        onDispose { speaker.release() }
    }
    // Leaving the chat stops the reading.
    LaunchedEffect(page) { if (page != "chat") speaker.stopAll() }
    // Copy a reply with one tap (issue #18). The plain copied line
    // hides by itself after a few seconds.
    val copyState = remember { CopyState() }
    var copyLine by remember { mutableStateOf("") }
    var copyTick by remember { mutableStateOf(0) }
    LaunchedEffect(copyTick) {
        if (copyLine.isEmpty()) return@LaunchedEffect
        delay(CopyState.HIDE_AFTER_MS)
        copyLine = copyState.line(android.os.SystemClock.uptimeMillis())
    }

    // Shared text from another app (issue #13): it only lands in the
    // message box and opens Chat. Qumi never sends it by herself and
    // makes no network call because of it.
    val incoming = activity.incomingShare.value
    LaunchedEffect(incoming) {
        val share = incoming ?: return@LaunchedEffect
        page = "chat"
        input = share.text
        val line = ShareState.statusLine(share)
        if (line.isNotEmpty()) status = line
        activity.incomingShare.value = null
    }

    // Voice input: Android's own speech recognizer (asks for RECORD_AUDIO
    // first; denial = voice stays off, typing still works).
    val micLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == android.app.Activity.RESULT_OK) {
            val heard = result.data?.getStringArrayListExtra(
                android.speech.RecognizerIntent.EXTRA_RESULTS)
            if (!heard.isNullOrEmpty()) input = heard[0]
        }
    }
    val micPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            try {
                micLauncher.launch(Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                    .putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                        android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM))
            } catch (e: Exception) {
                status = "Speech input is not available on this phone."
            }
        } else {
            status = "Microphone permission is off, so voice input stays off."
        }
    }
    fun startMic() {
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                != PackageManager.PERMISSION_GRANTED) {
            status = "Android will ask for the microphone."
            micPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
            return
        }
        try {
            micLauncher.launch(Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                    android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM))
        } catch (e: Exception) {
            status = "Speech input is not available on this phone."
        }
    }

    // Upload a text file: real training through qq /api/train in slices,
    // the same endpoint as the Java app. Nothing is sent anywhere else.
    val uploadLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        status = "Training from the picked file…"
        Thread {
            try {
                val text = context.contentResolver.openInputStream(uri)
                    ?.use { it.readBytes().toString(Charsets.UTF_8) } ?: ""
                if (text.isBlank()) {
                    activity.runOnUiThread {
                        status = "That file is empty, so nothing was learned."
                    }
                    return@Thread
                }
                var at = 0
                var chunks = 0L
                while (at < text.length) {
                    var end = minOf(at + 64 * 1024, text.length)
                    if (end < text.length) {
                        val nl = text.lastIndexOf('\n', end)
                        val dot = text.lastIndexOf(". ", end)
                        val cut = maxOf(nl, dot)
                        if (cut > at) end = cut + 1
                    }
                    val part = text.substring(at, end)
                    at = end
                    if (part.isNotBlank()) {
                        val r = QumiApi.postText(context, "/api/train?epochs=1", part)
                        chunks += r.optLong("chunks_learned")
                    }
                    val frac = at * 100 / text.length
                    activity.runOnUiThread { status = "Training from the file… $frac%" }
                }
                activity.runOnUiThread {
                    status = "Training done. She learned $chunks chunks from the file."
                }
            } catch (e: Exception) {
                activity.runOnUiThread {
                    status = "Training from the file failed: ${e.message}"
                }
            }
        }.start()
    }

    // Export / import .neurons through Android's own file picker.
    val exportLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        status = "Saving her brain backup…"
        Thread {
            try {
                val tmp = File(context.cacheDir, "export.neurons")
                val out = QumiService.runQq(context, "export", tmp.absolutePath)
                context.contentResolver.openOutputStream(uri)?.use { os ->
                    tmp.inputStream().use { it.copyTo(os) }
                } ?: throw Exception("could not open the chosen file")
                tmp.delete()
                activity.runOnUiThread {
                    status = "Backup saved. " + out.trim()
                }
            } catch (e: Exception) {
                activity.runOnUiThread {
                    status = "Backup could not be saved: ${e.message}"
                }
            }
        }.start()
    }
    val importLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        status = "Importing the backup…"
        Thread {
            try {
                val tmp = File(context.cacheDir, "import.neurons")
                context.contentResolver.openInputStream(uri)?.use { ins ->
                    tmp.outputStream().use { os -> ins.copyTo(os) }
                } ?: throw Exception("could not open the chosen file")
                val out = QumiService.runQq(context, "import", tmp.absolutePath, "--force")
                tmp.delete()
                activity.runOnUiThread {
                    status = "Imported. " + out.trim() + " Restarting her server…"
                }
                QumiServer.restart(context, null)
            } catch (e: Exception) {
                activity.runOnUiThread {
                    status = "Import failed: ${e.message}"
                }
            }
        }.start()
    }

    // Keep the activity able to save the live chat screen when Android
    // sends Qumi to the background or closes it (issue #15).
    SideEffect {
        activity.snapshotProvider = {
            ChatResumeState.Snapshot(
                session.id, target, input, false,
                messages.map { ChatResumeState.Msg(it.role, it.text) },
            )
        }
    }

    fun clearSavedDraft() {
        // Only the draft goes: the saved chat history (ChatStore), her
        // diary and her brain folder are not touched by this action.
        input = ""
        ChatResumeState.clearDraftFile(context.filesDir)
        resumeLines = listOf(ChatResumeState.CLEARED_LINE)
    }

    fun loadSession(s: ChatStore.Session) {
        // Clearing or switching the chat stops the reading (issue #17).
        speaker.stopAll()
        session = s; target = s.target; store.select(s.id)
        chats.setQuery("")
        messages.clear(); messages.addAll(s.messages.map { Msg(it.role, it.text) })
        page = "chat"; recentTick++
        refreshChats()
    }
    fun newChat(who: String = target) = loadSession(store.newSession(who))

    LaunchedEffect(Unit) {
        QumiServer.ensureStarted(context) { s, up ->
            activity.runOnUiThread {
                status = s
                // If a restore happened while the server is not ready,
                // say so plainly and keep the saved text in the box.
                if (!up && resume != null && resume.draft.isNotEmpty()
                    && !resumeLines.contains(ChatResumeState.SERVER_WAITING_LINE)) {
                    resumeLines = resumeLines + ChatResumeState.SERVER_WAITING_LINE
                }
            }
        }
        while (true) {
            delay(15000)
            Thread {
                val s = QumiApi.sleeping(context)
                prefs.edit().putBoolean("qumi_asleep", s).apply()
                activity.runOnUiThread { sleeping = s }
            }.start()
        }
    }

    LaunchedEffect(Unit) { delay(1100); splash = false }
    QumiTheme(mode = mode, accent = accent, sleeping = sleeping) {
        if (splash) {
            Box(Modifier.fillMaxSize()
                    .background(MaterialTheme.colorScheme.background),
                contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    QumiLogo(size = 140.dp)
                    Text("Qumi", style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.Bold)
                    Text("0.9.9", style = MaterialTheme.typography.bodyMedium)
                }
            }
            return@QumiTheme
        }
        Box(Modifier.fillMaxSize()) {
        ModalNavigationDrawer(
            drawerState = drawerState,
            drawerContent = {
                ModalDrawerSheet {
                    QumiLogo(size = 64.dp, modifier = Modifier.padding(16.dp, 16.dp, 16.dp, 4.dp))
                    Text("Qumi", style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp))
                    Text(Appearance.describe(context),
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp))
                    NavigationDrawerItem(
                        label = { Text("＋ New chat") }, selected = false,
                        onClick = { scope.launch { drawerState.close() }; newChat() },
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
                    NavigationDrawerItem(
                        label = { Text("🗂 Chats") }, selected = page == "chats",
                        onClick = { scope.launch { drawerState.close() }; page = "chats" },
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp)
                            .semantics { contentDescription = A11yState.LABEL_CHATS })
                    Text("Recent chats", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    // recentTick read so the list refreshes after changes
                    val sessions = remember(recentTick, session.id) { store.sessions() }
                    LazyColumn(Modifier.weight(1f, fill = false)) {
                        items(sessions) { s ->
                            NavigationDrawerItem(
                                label = { Text((if (s.target == "qumi") "💬 " else "🧩 ${s.target} · ") + s.title) },
                                selected = s.id == session.id,
                                onClick = { scope.launch { drawerState.close() }; loadSession(s) },
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp))
                        }
                    }
                    Text("Her windows", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    listOf("dreams" to "🌙 Dreams", "diary" to "📔 Diary",
                           "train" to "🌱 Train", "live" to "💓 Live stats").forEach { (id, label) ->
                        NavigationDrawerItem(
                            label = { Text(label) }, selected = page == id,
                            onClick = { scope.launch { drawerState.close() }; page = id },
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp))
                    }
                    Text("QBits", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    NavigationDrawerItem(
                        label = { Text("🧩 QBits menu (create / open)") },
                        selected = page == "qbits",
                        onClick = { scope.launch { drawerState.close() }; page = "qbits" },
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp))
                    Text("Models", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    NavigationDrawerItem(
                        label = { Text("🧠 Models (sideload GGUF)") },
                        selected = page == "models",
                        onClick = { scope.launch { drawerState.close() }; page = "models" },
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp))
                    Text("Backup", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    NavigationDrawerItem(
                        label = { Text("Export .neurons") }, selected = false,
                        onClick = {
                            scope.launch { drawerState.close() }
                            exportLauncher.launch("qumi-export.neurons")
                        },
                        modifier = Modifier
                            .padding(horizontal = 12.dp, vertical = 2.dp)
                            .semantics { contentDescription = A11yState.LABEL_EXPORT })
                    NavigationDrawerItem(
                        label = { Text("Import .neurons") }, selected = false,
                        onClick = {
                            scope.launch { drawerState.close() }
                            importLauncher.launch(arrayOf("*/*"))
                        },
                        modifier = Modifier
                            .padding(horizontal = 12.dp, vertical = 2.dp)
                            .semantics { contentDescription = A11yState.LABEL_IMPORT })
                    Text("LAN dashboard:\n${QumiServer.lanDashboardUrl(context)}\nTrusted network only.",
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(16.dp))
                }
            },
        ) {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val wide = maxWidth > 600.dp
                Row(Modifier.fillMaxSize()) {
                    if (wide) {
                        NavigationRail {
                            listOf("chat" to "Chat", "chats" to "Chats", "live" to "Live",
                                   "diary" to "Diary", "train" to "Train",
                                   "settings" to "Settings").forEach { (id, label) ->
                                val icon = when (id) {
                                    "chat" -> "💬"
                                    "chats" -> "🗂"
                                    "live" -> "💓"
                                    "diary" -> "📔"
                                    "train" -> "🌱"
                                    else -> "⚙"
                                }
                                NavigationRailItem(
                                    selected = page == id,
                                    onClick = { page = id },
                                    icon = { Text(icon,
                                        modifier = Modifier.clearAndSetSemantics { }) },
                                    label = { Text(label, maxLines = 1,
                                        overflow = TextOverflow.Ellipsis) },
                                    modifier = Modifier.semantics {
                                        contentDescription = A11yState.navLabel(id)
                                    })
                            }
                        }
                    }
                    Scaffold(
                        modifier = Modifier.weight(1f),
                        topBar = {
                            // Slim Material 3 top app bar — no huge header.
                            TopAppBar(
                                title = {
                                    Text((if (target == "qumi") "Qumi" else target) +
                                        if (sleeping) "  🌙 sleeping" else "",
                                        style = MaterialTheme.typography.titleLarge,
                                        fontWeight = FontWeight.Bold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis)
                                },
                                navigationIcon = {
                                    IconButton(
                                        onClick = { scope.launch { drawerState.open() } },
                                        modifier = Modifier.semantics {
                                            contentDescription = A11yState.LABEL_MENU
                                        },
                                    ) {
                                        Text("☰", style = MaterialTheme.typography.titleLarge,
                                            modifier = Modifier.clearAndSetSemantics { })
                                    }
                                },
                                actions = {
                                    TextButton(
                                        onClick = { activity.enterPip() },
                                        modifier = Modifier
                                            .heightIn(min = 48.dp)
                                            .semantics { contentDescription = A11yState.LABEL_MINI },
                                    ) { Text("Mini") }
                                    TextButton(
                                        onClick = { newChat() },
                                        modifier = Modifier
                                            .heightIn(min = 48.dp)
                                            .semantics { contentDescription = A11yState.LABEL_NEW_CHAT },
                                    ) { Text("New") }
                                },
                                colors = TopAppBarDefaults.topAppBarColors(
                                    containerColor = MaterialTheme.colorScheme.surface),
                            )
                        },
                        bottomBar = {
                            if (!wide) {
                                NavigationBar {
                                    listOf("chat" to "Chat", "chats" to "Chats",
                                           "live" to "Live", "diary" to "Diary",
                                           "train" to "Train", "settings" to "Settings").forEach { (id, label) ->
                                        val icon = when (id) {
                                            "chat" -> "💬"
                                            "chats" -> "🗂"
                                            "live" -> "💓"
                                            "diary" -> "📔"
                                            "train" -> "🌱"
                                            else -> "⚙"
                                        }
                                        NavigationBarItem(
                                            selected = page == id,
                                            onClick = { page = id },
                                            icon = { Text(icon,
                                                modifier = Modifier.clearAndSetSemantics { }) },
                                            label = { Text(label, maxLines = 1,
                                                overflow = TextOverflow.Ellipsis) },
                                            modifier = Modifier.semantics {
                                                contentDescription = A11yState.navLabel(id)
                                            })
                                    }
                                }
                            }
                        },
                    ) { padding ->
                        Box(Modifier.fillMaxSize().padding(padding)
                                .background(MaterialTheme.colorScheme.background)) {
                            if (sleeping) StarField(Modifier.fillMaxSize())
                            Column(Modifier.fillMaxSize()) {
                                OfflineBanner()
                                Text(status, style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.7f),
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 16.dp, vertical = 4.dp)
                                        .semantics { liveRegion = LiveRegionMode.Polite })
                                when (page) {
                                    "chats" -> ChatsPage(
                                        chatsState = chats,
                                        currentId = session.id,
                                        tick = chatsTick,
                                        onNewChat = { newChat() },
                                        onOpen = { id ->
                                            val found = store.sessions().firstOrNull { it.id == id }
                                            if (found != null) loadSession(found)
                                        },
                                        onAskDelete = { id ->
                                            chats.askDelete(id); chatsTick++
                                        },
                                        onCancelDelete = {
                                            chats.refuseDelete(); chatsTick++
                                        },
                                        onSearchChanged = { chatsTick++ },
                                        onTogglePin = { id ->
                                            val before = store.sessions()
                                                .firstOrNull { it.id == id }?.pinned ?: false
                                            val saved = store.setPinned(id, !before)
                                            chats.confirmPin(id, saved)
                                            refreshChats()
                                        },
                                        onConfirmDelete = { id ->
                                            val wasCurrent = id == session.id
                                            val ok = store.deleteSession(id)
                                            chats.confirmDelete(id, ok)
                                            if (ok && wasCurrent) loadSession(store.current())
                                            refreshChats()
                                        },
                                    )
                                    "live" -> LivePage(activity)
                                    "dreams" -> DreamsPage(activity)
                                    "diary" -> DiaryPage(activity)
                                    "train" -> TrainPage(activity)
                                    "qbits" -> QBitsPage(activity) { who ->
                                        val found = store.sessions().firstOrNull { it.target == who }
                                        if (found != null) loadSession(found) else newChat(who)
                                    }
                                    "models" -> ModelsPage(activity)
                                    "settings" -> SettingsPage(activity,
                                        onAppearance = { m, a -> mode = m; accent = a })
                                    else -> ChatPage(
                                        messages = messages,
                                        streaming = streaming,
                                        sleeping = sleeping,
                                        target = target,
                                        input = input,
                                        onInput = { input = it },
                                        resumeLines = resumeLines,
                                        draftPresent = input.isNotEmpty(),
                                        onClearDraft = { clearSavedDraft() },
                                        onMic = { startMic() },
                                        onUpload = {
                                            try { uploadLauncher.launch(arrayOf("text/*", "application/json", "*/*")) }
                                            catch (e: Exception) { status = "File picker is unavailable." }
                                        },
                                        speakingId = speakingId,
                                        noVoice = noVoice,
                                        onSpeak = { id, text ->
                                            speaker.tap(id, text)
                                            speakingId = speaker.state.playingId()
                                            noVoice = !speaker.state.isVoiceAvailable()
                                        },
                                        onOpenTtsSettings = {
                                            try {
                                                context.startActivity(
                                                    Intent(SpeakState.SETTINGS_ACTION))
                                            } catch (e: Exception) {
                                                status = "Could not open the phone's text to speech settings."
                                            }
                                        },
                                        copyLine = copyLine,
                                        onCopy = { id, text ->
                                            if (copyState.tap(id, text) == CopyState.Action.COPY) {
                                                val now = android.os.SystemClock.uptimeMillis()
                                                if (ReplyClipboard.copy(context, text)) {
                                                    copyState.copied(now)
                                                } else {
                                                    copyState.refused(now)
                                                }
                                                copyLine = copyState.line(now)
                                                copyTick++
                                            }
                                        },
                                        onSend = {
                                            val text = input.trim()
                                            if (text.isNotEmpty()) {
                                                input = ""
                                                store.append(session.id, "you", text)
                                                messages.add(Msg("you", text))
                                                streaming = "…"
                                                val who = target
                                                Thread {
                                                    val r = QumiApi.say(context, who, text) { partial ->
                                                        activity.runOnUiThread { streaming = partial }
                                                    }
                                                    activity.runOnUiThread {
                                                        streaming = null
                                                        if (r.error != null) {
                                                            messages.add(Msg(who,
                                                                "She could not answer: ${r.error}"))
                                                        } else {
                                                            store.append(session.id, who, r.reply)
                                                            messages.add(Msg(who, r.reply, r.think ?: ""))
                                                            status = if (r.streamed)
                                                                "Streamed live from qq."
                                                            else "Reply via /api/say (this qq build has no " +
                                                                "streaming endpoint yet — tokens revealed " +
                                                                "locally, labeled)."
                                                            recentTick++
                                                        }
                                                    }
                                                }.start()
                                            }
                                        },
                                        modifier = Modifier.weight(1f),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        // Crash recovery card sits above everything else when the last
        // run left a crash note (issue #9).
        Column(
            Modifier
                .align(Alignment.TopCenter)
                .statusBarsPadding()
                .padding(top = 56.dp),
        ) { CrashRecoveryCard(activity) }
        }
    }
}

@Composable
private fun StarField(modifier: Modifier = Modifier) {
    // Purple sleep stars that twinkle (she decided to sleep).
    val stars = remember {
        val r = Random(42)
        List(110) {
            listOf(r.nextFloat(), r.nextFloat(), 1f + r.nextFloat() * 2.5f,
                r.nextFloat() * 6.28f)
        }
    }
    val transition = androidx.compose.animation.core.rememberInfiniteTransition(
        label = "stars")
    val phase by transition.animateFloat(
        initialValue = 0f, targetValue = 6.283f,
        animationSpec = androidx.compose.animation.core.infiniteRepeatable(
            animation = androidx.compose.animation.core.tween(
                4400, easing = androidx.compose.animation.core.LinearEasing),
            repeatMode = androidx.compose.animation.core.RepeatMode.Restart),
        label = "twinkle")
    Canvas(modifier) {
        stars.forEach { (x, y, radius, offset) ->
            val tw = 0.55f + 0.45f * kotlin.math.sin((phase + offset).toDouble()).toFloat()
            drawCircle(Color.White.copy(alpha = 0.85f * tw),
                radius * (0.8f + 0.3f * tw),
                Offset(x * size.width, y * size.height))
        }
    }
}

@Composable
private fun ChatsPage(
    chatsState: ChatsState,
    currentId: String,
    tick: Int,
    onNewChat: () -> Unit,
    onOpen: (String) -> Unit,
    onAskDelete: (String) -> Unit,
    onCancelDelete: () -> Unit,
    onConfirmDelete: (String) -> Unit,
    onSearchChanged: () -> Unit,
    onTogglePin: (String) -> Unit,
) {
    // tick, currentId and the search words are read so the list re-reads
    // after store changes or while the person types (issue #20).
    val query = chatsState.query()
    val rows = remember(tick, currentId, query) { chatsState.matches() }
    val line = remember(tick, rows.size, query) { chatsState.visibleLine() }
    val countText = remember(tick, query) { chatsState.countLine() }
    val asking = remember(tick) { chatsState.isAskingDelete() }
    val ask = remember(tick) { chatsState.pendingDeleteQuestion() }
    Column(
        Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("Chats", style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold)
            Button(
                onClick = onNewChat,
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .semantics { contentDescription = A11yState.LABEL_NEW_CHAT },
            ) { Text("New chat") }
        }
        // Search box at the top, stays visible above the list. Spoken
        // label and 48dp target (issue #12, #20).
        OutlinedTextField(
            value = query,
            onValueChange = { chatsState.setQuery(it); onSearchChanged() },
            singleLine = true,
            label = { Text("Search chats") },
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .semantics { contentDescription = A11yState.LABEL_CHATS_SEARCH },
        )
        // One small line that says how many chats match while searching.
        if (countText.isNotEmpty()) {
            Text(
                countText,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.7f),
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        // Honest lines: no past chats yet, chat deleted, chat could not be deleted,
        // no chat holds the search words, chat pinned, chat unpinned and
        // the pin could not be saved.
        if (line.isNotEmpty()) {
            Text(
                line,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        if (rows.isNotEmpty()) {
            LazyColumn(
                Modifier.weight(1f).fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(rows, key = { it.id }) { c ->
                    val whenText = ChatsState.whenLine(c.updatedMs,
                        System.currentTimeMillis())
                    Row(
                        Modifier.fillMaxWidth()
                            .heightIn(min = ChatsState.MIN_ROW_TOUCH_DP.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Card(
                            onClick = { onOpen(c.id) },
                            shape = RoundedCornerShape(16.dp),
                            modifier = Modifier
                                .weight(1f)
                                .heightIn(min = ChatsState.MIN_ROW_TOUCH_DP.dp)
                                .semantics {
                                    contentDescription = ChatsState.labelOpen() +
                                        ": " + c.title + ", " + whenText +
                                        (if (c.pinned) ", pinned" else "")
                                },
                        ) {
                            Column(
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                            ) {
                                // Small pin mark shows on every pinned row (#21).
                                if (c.pinned) {
                                    Text(
                                        "📌 Pinned",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                }
                                Text(
                                    c.title,
                                    style = MaterialTheme.typography.bodyLarge,
                                    fontWeight = if (c.id == currentId)
                                        FontWeight.Bold else FontWeight.Normal,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    whenText,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onBackground
                                        .copy(alpha = 0.7f),
                                )
                            }
                        }
                        // Pin button, 48dp target. The spoken label names the
                        // chat and says whether it is pinned (#21).
                        IconButton(
                            onClick = { onTogglePin(c.id) },
                            modifier = Modifier
                                .size(48.dp)
                                .semantics {
                                    contentDescription = ChatsState.pinLabel(c.title, c.pinned)
                                },
                        ) {
                            Text(
                                "📌",
                                modifier = Modifier
                                    .alpha(if (c.pinned) 1f else 0.35f)
                                    .clearAndSetSemantics { },
                            )
                        }
                        IconButton(
                            onClick = { onAskDelete(c.id) },
                            modifier = Modifier
                                .size(48.dp)
                                .semantics {
                                    contentDescription = ChatsState.labelDelete()
                                },
                        ) {
                            Text("🗑", modifier = Modifier.clearAndSetSemantics { })
                        }
                    }
                }
            }
        } else {
            Box(Modifier.weight(1f).fillMaxWidth())
        }
    }
    // One plain ask that names the chat before anything is deleted.
    if (asking && ask.isNotEmpty()) {
        AlertDialog(
            onDismissRequest = onCancelDelete,
            title = { Text("Delete this chat?") },
            text = { Text(ask) },
            confirmButton = {
                TextButton(
                    onClick = { onConfirmDelete(chatsState.pendingDeleteId()) },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Delete") }
            },
            dismissButton = {
                TextButton(
                    onClick = onCancelDelete,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Cancel") }
            },
        )
    }
}

@Composable
private fun ChatPage(
    messages: List<Msg>,
    streaming: String?,
    sleeping: Boolean,
    target: String,
    input: String,
    onInput: (String) -> Unit,
    resumeLines: List<String>,
    draftPresent: Boolean,
    onClearDraft: () -> Unit,
    onMic: () -> Unit,
    onUpload: () -> Unit,
    onSend: () -> Unit,
    speakingId: String,
    noVoice: Boolean,
    onSpeak: (String, String) -> Unit,
    onOpenTtsSettings: () -> Unit,
    copyLine: String,
    onCopy: (String, String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxSize().imePadding()) {
        val listState = rememberLazyListState()
        LaunchedEffect(messages.size, streaming) {
            val total = messages.size + if (streaming != null) 1 else 0
            if (total > 0) listState.animateScrollToItem(total - 1)
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.weight(1f).fillMaxWidth().padding(horizontal = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (messages.isEmpty() && streaming == null) {
                item {
                    Text(
                        if (sleeping) "🌙 She decided to sleep. Purple night, stars out. " +
                            "Words you leave will be here when she wakes."
                        else "Say hi. She learns little by little — yes / no / good / bad teach her.",
                        color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.7f),
                        modifier = Modifier.padding(8.dp))
                }
            }
            itemsIndexed(messages) { i, m ->
                androidx.compose.animation.AnimatedVisibility(
                    visible = true,
                    enter = androidx.compose.animation.fadeIn(
                        androidx.compose.animation.core.spring(
                            dampingRatio = 0.55f, stiffness = 320f)) +
                        androidx.compose.animation.scaleIn(
                            initialScale = 0.85f,
                            animationSpec = androidx.compose.animation.core.spring(
                                dampingRatio = 0.5f, stiffness = 300f)) +
                        androidx.compose.animation.slideInVertically(
                            initialOffsetY = { it / 3 },
                            animationSpec = androidx.compose.animation.core.spring(
                                dampingRatio = 0.6f, stiffness = 300f)),
                    modifier = Modifier.animateItem(
                        placementSpec = androidx.compose.animation.core.spring(
                            dampingRatio = 0.7f, stiffness = 260f)),
                ) {
                    val mid = "msg-$i"
                    ReplyItem(m, id = mid, speaking = speakingId == mid,
                        onSpeak = { onSpeak(mid, m.text) },
                        copyable = m.text.isNotBlank(),
                        onCopy = { onCopy(mid, m.text) })
                }
            }
            if (streaming != null) item { Bubble(target, streaming) }
        }
        // No voice installed (issue #17): one plain line and a link to
        // the phone's text to speech settings. Never silent, never crash.
        if (noVoice) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    SpeakState.NO_VOICE_LINE,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier
                        .weight(1f)
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
                TextButton(
                    onClick = onOpenTtsSettings,
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_TTS_SETTINGS },
                ) { Text(SpeakState.SETTINGS_LINK_TEXT) }
            }
        }
        // One short plain line after a copy tap (issue #18): says the
        // reply is copied, or plainly that the copy did not work. It is
        // a live region and hides by itself after a few seconds.
        if (copyLine.isNotEmpty()) {
            Text(
                copyLine,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 2.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        // Plain honest lines after a restore (issue #15): restored,
        // nothing to restore, older text dropped, server waiting.
        resumeLines.forEach { line ->
            Text(
                line,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 2.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        if (draftPresent) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.End,
            ) {
                OutlinedButton(
                    onClick = onClearDraft,
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .semantics { contentDescription = A11yState.LABEL_CLEAR_DRAFT },
                ) { Text("Clear draft") }
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            IconButton(
                onClick = onUpload,
                modifier = Modifier
                    .size(48.dp)
                    .semantics { contentDescription = A11yState.LABEL_UPLOAD },
            ) { Text("📎", modifier = Modifier.clearAndSetSemantics { }) }
            OutlinedTextField(
                value = input,
                onValueChange = onInput,
                placeholder = { Text(if (sleeping) "She is sleeping… leave words"
                    else "Talk to ${if (target == "qumi") "Qumi" else target}…") },
                shape = RoundedCornerShape(24.dp),
                modifier = Modifier.weight(1f),
            )
            IconButton(
                onClick = onMic,
                modifier = Modifier
                    .size(48.dp)
                    .semantics { contentDescription = A11yState.LABEL_MIC },
            ) { Text("🎤", modifier = Modifier.clearAndSetSemantics { }) }
            IconButton(
                onClick = onSend,
                modifier = Modifier
                    .size(48.dp)
                    .semantics { contentDescription = A11yState.LABEL_SEND },
            ) { Text("➤", modifier = Modifier.clearAndSetSemantics { }) }
        }
    }
}

@Composable
private fun ReplyItem(
    m: Msg,
    id: String,
    speaking: Boolean,
    onSpeak: () -> Unit,
    copyable: Boolean,
    onCopy: () -> Unit,
) {
    val mine = m.role == "you"
    val hasThink = !mine && ThinkingState.hasThinking(m.think)
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = if (mine) Alignment.End else Alignment.Start,
    ) {
        // Folded card above her reply (issue #16): only when the reply
        // carries real thinking text. Folded at first, one tap opens or folds.
        if (hasThink) ThinkingCard(m.think)
        if (mine) {
            Bubble(m.role, m.text)
        } else {
            // Speaker next to her reply (issue #17): 48dp target, plain
            // spoken label, reads the reply with the phone's own voice.
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Box(Modifier.weight(1f)) { Bubble(m.role, m.text) }
                IconButton(
                    onClick = onSpeak,
                    modifier = Modifier
                        .size(48.dp)
                        .semantics {
                            contentDescription = SpeakState.labelFor(speaking)
                        },
                ) {
                    Text(
                        if (speaking) "\u23F9" else "\uD83D\uDD0A",
                        modifier = Modifier.clearAndSetSemantics { },
                    )
                }
                // Copy next to the speaker (issue #18): 48dp target,
                // plain spoken label, copies only her reply text. A
                // reply with no text shows no copy button.
                if (copyable) {
                    IconButton(
                        onClick = onCopy,
                        modifier = Modifier
                            .size(48.dp)
                            .semantics {
                                contentDescription = A11yState.LABEL_COPY_REPLY
                            },
                    ) {
                        Text(
                            "\uD83D\uDCCB",
                            modifier = Modifier.clearAndSetSemantics { },
                        )
                    }
                }
            }
        }
        // No thinking text = no card, and one plain line says so.
        if (!mine && !hasThink) {
            Text(
                ThinkingState.noThinkLine(),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.6f),
                modifier = Modifier.padding(start = 8.dp, top = 2.dp),
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ThinkingCard(rawThink: String) {
    val think = ThinkingState.clean(rawThink)
    var folded by remember(think) { mutableStateOf(ThinkingState.startsFolded()) }
    Card(
        onClick = { folded = ThinkingState.toggle(folded) },
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant),
        modifier = Modifier
            .widthIn(max = 560.dp)
            .heightIn(min = ThinkingState.MIN_CARD_TOUCH_DP.dp)
            .semantics { contentDescription = ThinkingState.spokenLabel(folded) },
    ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp)) {
            Row(
                Modifier.heightIn(min = 32.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    if (folded) "\u25B8" else "\u25BE",
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.clearAndSetSemantics { },
                )
                Text(
                    ThinkingState.CARD_TITLE,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                )
            }
            // Read-only plain text, in sp so it follows the phone font scale.
            if (!folded) {
                Text(
                    think,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(top = 6.dp),
                )
            }
        }
    }
}

@Composable
private fun Bubble(role: String, text: String) {
    val mine = role == "you"
    Row(Modifier.fillMaxWidth(),
        horizontalArrangement = if (mine) Arrangement.End else Arrangement.Start) {
        Card(
            shape = RoundedCornerShape(20.dp),
            colors = CardDefaults.cardColors(
                containerColor = if (mine) MaterialTheme.colorScheme.primary
                                 else MaterialTheme.colorScheme.surface),
            modifier = Modifier
                .widthIn(max = 560.dp)
                .clearAndSetSemantics {
                    contentDescription = (if (mine) "You said: " else "${role} said: ") + text
                },
        ) {
            Text(text,
                color = if (mine) MaterialTheme.colorScheme.onPrimary
                        else MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp))
        }
    }
}

@Composable
private fun LivePage(activity: MainActivity) {
    // Real graphs from qq /api/stats (snapshot values) + on-device
    // recorded history (StatsHistory). No fake data: every bar is
    // a value qq reported; history points are snapshots this phone
    // recorded when Live was opened.
    val context = LocalContext.current
    var stats by remember { mutableStateOf<org.json.JSONObject?>(null) }
    var error by remember { mutableStateOf("") }
    var tick by remember { mutableStateOf(0) }
    LaunchedEffect(tick) {
        Thread {
            try {
                val s = QumiApi.getJson(context, "/api/stats")
                StatsHistory.record(context, s)
                activity.runOnUiThread { stats = s; error = "" }
            } catch (e: Exception) {
                activity.runOnUiThread { error = "Stats unavailable: ${e.message}" }
            }
        }.start()
    }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("Live stats", style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold)
        Button(onClick = { tick++ }) { Text("Refresh stats") }
        if (error.isNotEmpty()) Text(error)
        val s = stats
        if (s == null && error.isEmpty()) Text("Loading her live stats…")
        if (s != null) {
            Text((if (s.optBoolean("sleeping")) "🌙 Sleeping (she decided)"
                  else "☀ Awake") +
                " · Stage: ${s.optString("stage")} · age ${s.optString("age")}" +
                "\nLast decision: ${s.optString("last_decision")}" +
                "\nRoles: ${s.optString("roles")}")
            StatsSection("Brain (log scale, exact counts labeled)")
            CountBar("Chunks", s.optLong("chunks"))
            CountBar("Associations", s.optLong("associations"))
            CountBar("Transitions", s.optLong("transitions"))
            CountBar("Compounds", s.optLong("compounds"))
            CountBar("Exchanges", s.optLong("exchanges"))
            CountBar("Sources", s.optLong("sources"))
            CountBar("Prediction errors", s.optLong("prediction_errors"))
            StatsSection("Feelings")
            MoodBar(s.optDouble("mood"))
            UnitBar("Curiosity", s.optDouble("curiosity"))
            UnitBar("Energy", s.optDouble("energy"))
            UnitBar("Hunger", s.optDouble("hunger"))
            UnitBar("Confidence", s.optDouble("confidence"))
            StatsSection("Qu-hormones")
            UnitBar("Dopamine", s.optDouble("qu_dopamine"))
            UnitBar("Serotonin", s.optDouble("qu_serotonin"))
            UnitBar("Cortisol", s.optDouble("qu_cortisol"))
            UnitBar("Melatonin (sleep)", s.optDouble("qu_melatonin"))
            StatsSection("Body")
            StatBar("Heartbeat", "%.0f bpm".format(s.optDouble("heartbeat_bpm")),
                ((s.optDouble("heartbeat_bpm") - 30) / 120.0).coerceIn(0.0, 1.0))
            CountBar("Signals", s.optLong("signals"))
            CountBar("Reflex", s.optLong("reflex"))
            CountBar("Deliberate", s.optLong("deliberate"))
            StatsSection("Chunks history (recorded on this phone)")
            HistoryChart(StatsHistory.points(context))
            Text("LAN dashboard:\n${QumiServer.lanDashboardUrl(context)}\n" +
                "Plain HTTP + token, trusted network only.",
                style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun StatsSection(title: String) {
    Text(title, fontWeight = FontWeight.Bold,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(top = 10.dp))
}

@Composable
private fun CountBar(label: String, value: Long) {
    val frac = if (value <= 0) 0.0
        else (kotlin.math.log10((value + 1).toDouble()) /
            kotlin.math.log10(100001.0)).coerceIn(0.0, 1.0)
    StatBar(label, value.toString(), frac)
}

@Composable
private fun UnitBar(label: String, value: Double) {
    StatBar(label, "%.2f".format(value), value.coerceIn(0.0, 1.0))
}

@Composable
private fun StatBar(label: String, valueText: String, frac: Double) {
    val track = MaterialTheme.colorScheme.surface
    val fill = MaterialTheme.colorScheme.primary
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.widthIn(min = 130.dp, max = 130.dp),
            style = MaterialTheme.typography.bodyMedium)
        Canvas(Modifier.weight(1f).height(14.dp).padding(horizontal = 8.dp)) {
            val h = 14.dp.toPx()
            drawRoundRect(track, size = androidx.compose.ui.geometry.Size(size.width, h),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(h / 2, h / 2))
            if (frac > 0) {
                drawRoundRect(fill,
                    size = androidx.compose.ui.geometry.Size(
                        (size.width * frac).toFloat().coerceAtLeast(h), h),
                    cornerRadius = androidx.compose.ui.geometry.CornerRadius(h / 2, h / 2))
            }
        }
        Text(valueText, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun MoodBar(mood: Double) {
    val track = MaterialTheme.colorScheme.surface
    val fill = if (mood >= 0) MaterialTheme.colorScheme.primary
               else Color(0xFF7B5CD6)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Mood", Modifier.widthIn(min = 130.dp, max = 130.dp),
            style = MaterialTheme.typography.bodyMedium)
        Canvas(Modifier.weight(1f).height(14.dp).padding(horizontal = 8.dp)) {
            val h = 14.dp.toPx()
            drawRoundRect(track, size = androidx.compose.ui.geometry.Size(size.width, h),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(h / 2, h / 2))
            val mid = size.width / 2
            val end = mid + (size.width / 2 * mood.coerceIn(-1.0, 1.0)).toFloat()
            drawRoundRect(fill,
                topLeft = Offset(minOf(mid, end), 0f),
                size = androidx.compose.ui.geometry.Size(
                    kotlin.math.abs(end - mid).coerceAtLeast(2f), h),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(h / 2, h / 2))
        }
        Text("%+.2f".format(mood), style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun HistoryChart(points: List<StatsHistory.Point>) {
    val fill = MaterialTheme.colorScheme.primary
    val track = MaterialTheme.colorScheme.surface
    Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp),
        color = track) {
        Column(Modifier.padding(12.dp)) {
            if (points.size < 2) {
                Text("Open Live a few times over days — her growth line " +
                    "records real snapshots here." +
                    if (points.size == 1) "\n1 point so far: ${points[0].chunks} chunks"
                    else "")
            } else {
                Text("${points.first().chunks} → ${points.last().chunks} chunks · " +
                    "${points.size} snapshots",
                    style = MaterialTheme.typography.bodySmall)
                Canvas(Modifier.fillMaxWidth().height(110.dp).padding(top = 8.dp)) {
                    val chartH = 110.dp.toPx()
                    val max = points.maxOf { it.chunks }.coerceAtLeast(1)
                    val path = androidx.compose.ui.graphics.Path()
                    points.forEachIndexed { i, p ->
                        val px = 10f + (size.width - 20f) * i / (points.size - 1)
                        val py = chartH - 12f - (chartH - 28f) * p.chunks / max
                        if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
                    }
                    drawPath(path, fill,
                        style = androidx.compose.ui.graphics.drawscope.Stroke(
                            width = 2.5.dp.toPx()))
                }
            }
        }
    }
}

@Composable
private fun QBitsPage(activity: MainActivity, onOpen: (String) -> Unit) {
    val context = LocalContext.current
    var enabled by remember { mutableStateOf<Boolean?>(null) }
    var qbits by remember { mutableStateOf<List<QumiApi.QBitInfo>>(emptyList()) }
    var showCreate by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf("") }
    fun refresh() {
        Thread {
            val e = QumiApi.qbitsEnabled(context)
            val list = QumiApi.qbits(context)
            activity.runOnUiThread { enabled = e; qbits = list }
        }.start()
    }
    LaunchedEffect(Unit) { refresh() }
    Column(Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("QBits — sibling brains, opt-in only",
            style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
        if (note.isNotEmpty()) Text(note)
        Button(onClick = { showCreate = true }) { Text("＋ Create a QBit") }
        when (enabled) {
            null -> Text("Loading…")
            false -> Text("QBits are OFF. Enable them in Settings first " +
                "(opt-in only, never automatic).")
            true -> {
                Button(onClick = { onOpen("qumi") }) { Text("💬 Talk to Qumi") }
                if (qbits.isEmpty()) Text("No QBits yet — create one above.")
                qbits.forEach { q ->
                    Button(onClick = { onOpen(q.name) }) {
                        Text("🧩 ${q.name} · ${q.chunks} chunks · ${q.exchanges} exchanges" +
                            " · mood %.2f".format(q.mood))
                    }
                }
            }
        }
    }
    if (showCreate) {
        var name by remember { mutableStateOf("") }
        var topic by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showCreate = false },
            title = { Text("Create a QBit") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("A small sibling brain with its own memory. Only works " +
                        "if QBits are enabled; never overwrites a sibling.")
                    OutlinedTextField(name, { name = it }, label = { Text("Name (e.g. pip)") })
                    OutlinedTextField(topic, { topic = it },
                        label = { Text("Seed topic (optional)") })
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    showCreate = false
                    Thread {
                        val out = try { QumiApi.createQBit(context, name.trim(), topic) }
                            catch (e: Exception) { "QBit create failed: ${e.message}" }
                        activity.runOnUiThread { note = out.trim(); refresh() }
                    }.start()
                }) { Text("Create") }
            },
            dismissButton = {
                TextButton(onClick = { showCreate = false }) { Text("Cancel") }
            },
        )
    }
}

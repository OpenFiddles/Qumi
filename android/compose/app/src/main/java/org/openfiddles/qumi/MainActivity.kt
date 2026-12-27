package org.openfiddles.qumi

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.random.Random

/**
 * Qumi v0.8 — maximum native Android: Jetpack Compose Material 3 /
 * Material You (official BOM + material3 + dynamic color), NO
 * WebView in the main UI, slim top bar (the old huge WebView
 * header is gone), bottom navigation in portrait and a
 * NavigationRail in landscape/wide. Shares QumiServer/QumiApi/
 * ChatStore with the Java fallback build; same package and brain.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        try {
            val svc = Intent(this, QumiService::class.java)
            if (android.os.Build.VERSION.SDK_INT >= 26) startForegroundService(svc)
            else startService(svc)
        } catch (ignored: Exception) {}
        QumiService.writeDeviceStats(this)
        setContent { QumiApp(this) }
    }

    override fun onResume() {
        super.onResume()
        if (QumiService.prefs(this).getBoolean("server_restart_requested", false)) {
            QumiService.prefs(this).edit()
                .putBoolean("server_restart_requested", false).apply()
            QumiServer.restart(this, null)
        }
    }
}

private data class Msg(val role: String, val text: String)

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
    val store = remember { ChatStore(context) }
    var session by remember { mutableStateOf(store.current()) }
    var target by remember { mutableStateOf(session.target) }
    val messages = remember {
        mutableStateListOf<Msg>().apply {
            addAll(session.messages.map { Msg(it.role, it.text) })
        }
    }
    var input by remember { mutableStateOf("") }
    var streaming by remember { mutableStateOf<String?>(null) }
    var recentTick by remember { mutableStateOf(0) }
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()

    fun loadSession(s: ChatStore.Session) {
        session = s; target = s.target; store.select(s.id)
        messages.clear(); messages.addAll(s.messages.map { Msg(it.role, it.text) })
        page = "chat"; recentTick++
    }
    fun newChat(who: String = target) = loadSession(store.newSession(who))

    LaunchedEffect(Unit) {
        QumiServer.ensureStarted(context) { s, _ ->
            activity.runOnUiThread { status = s }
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

    QumiTheme(mode = mode, accent = accent, sleeping = sleeping) {
        ModalNavigationDrawer(
            drawerState = drawerState,
            drawerContent = {
                ModalDrawerSheet {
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
                    Text("QBits", fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp))
                    NavigationDrawerItem(
                        label = { Text("🧩 QBits menu (create / open)") },
                        selected = page == "qbits",
                        onClick = { scope.launch { drawerState.close() }; page = "qbits" },
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp))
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
                            listOf("chat" to "💬", "live" to "💓",
                                   "qbits" to "🧩", "settings" to "⚙").forEach { (id, icon) ->
                                NavigationRailItem(
                                    selected = page == id,
                                    onClick = { page = id },
                                    icon = { Text(icon) },
                                    label = { Text(id.replaceFirstChar { it.uppercase() }) })
                            }
                        }
                    }
                    Scaffold(
                        modifier = Modifier.weight(1f),
                        topBar = {
                            // Slim top bar only — no huge header.
                            TopAppBar(
                                title = {
                                    Text((if (target == "qumi") "Qumi" else target) +
                                        if (sleeping) "  🌙 sleeping" else "",
                                        style = MaterialTheme.typography.titleLarge,
                                        fontWeight = FontWeight.Bold)
                                },
                                navigationIcon = {
                                    TextButton(onClick = { scope.launch { drawerState.open() } }) {
                                        Text("☰", style = MaterialTheme.typography.titleLarge)
                                    }
                                },
                                actions = {
                                    TextButton(onClick = { newChat() }) { Text("＋") }
                                },
                                colors = TopAppBarDefaults.topAppBarColors(
                                    containerColor = MaterialTheme.colorScheme.surface),
                            )
                        },
                        bottomBar = {
                            if (!wide) {
                                NavigationBar {
                                    listOf("chat" to "💬", "live" to "💓",
                                           "qbits" to "🧩", "settings" to "⚙").forEach { (id, icon) ->
                                        NavigationBarItem(
                                            selected = page == id,
                                            onClick = { page = id },
                                            icon = { Text(icon) },
                                            label = { Text(id.replaceFirstChar { it.uppercase() }) })
                                    }
                                }
                            }
                        },
                    ) { padding ->
                        Box(Modifier.fillMaxSize().padding(padding)
                                .background(MaterialTheme.colorScheme.background)) {
                            if (sleeping) StarField(Modifier.fillMaxSize())
                            Column(Modifier.fillMaxSize()) {
                                Text(status, style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.7f),
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 2.dp))
                                when (page) {
                                    "live" -> LivePage(activity)
                                    "qbits" -> QBitsPage(activity) { who ->
                                        val found = store.sessions().firstOrNull { it.target == who }
                                        if (found != null) loadSession(found) else newChat(who)
                                    }
                                    "settings" -> SettingsPage(activity,
                                        onAppearance = { m, a -> mode = m; accent = a })
                                    else -> ChatPage(
                                        messages = messages,
                                        streaming = streaming,
                                        sleeping = sleeping,
                                        target = target,
                                        input = input,
                                        onInput = { input = it },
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
                                                            messages.add(Msg(who, r.reply))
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
    }
}

@Composable
private fun StarField(modifier: Modifier = Modifier) {
    val stars = remember {
        val r = Random(42)
        List(110) { Triple(r.nextFloat(), r.nextFloat(), 1f + r.nextFloat() * 2.5f) }
    }
    Canvas(modifier) {
        stars.forEach { (x, y, radius) ->
            drawCircle(Color.White.copy(alpha = 0.8f), radius,
                Offset(x * size.width, y * size.height))
        }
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
    onSend: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxSize()) {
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
            items(messages) { m -> Bubble(m.role, m.text) }
            if (streaming != null) item { Bubble(target, streaming) }
        }
        Row(
            Modifier.fillMaxWidth().padding(8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = input,
                onValueChange = onInput,
                placeholder = { Text(if (sleeping) "She is sleeping… leave words"
                    else "Talk to ${if (target == "qumi") "Qumi" else target}…") },
                shape = RoundedCornerShape(24.dp),
                modifier = Modifier.weight(1f),
            )
            Button(onClick = onSend, shape = RoundedCornerShape(24.dp)) { Text("Send") }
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
            modifier = Modifier.widthIn(max = 560.dp),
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
    val context = LocalContext.current
    var text by remember { mutableStateOf("Loading her live stats…") }
    LaunchedEffect(Unit) {
        Thread {
            val body = try {
                val s = QumiApi.getJson(context, "/api/stats")
                buildString {
                    append(if (s.optBoolean("sleeping")) "🌙 Sleeping (she decided)\n" else "☀ Awake\n")
                    append("Stage: ${s.optString("stage")} · age ${s.optString("age")}\n")
                    append("Chunks: ${s.optLong("chunks")} · associations: " +
                        "${s.optLong("associations")} · exchanges: ${s.optLong("exchanges")}\n")
                    append("Mood %.2f · curiosity %.2f · energy %.2f\n".format(
                        s.optDouble("mood"), s.optDouble("curiosity"), s.optDouble("energy")))
                    append("Heartbeat %.1f bpm · confidence %.2f\n".format(
                        s.optDouble("heartbeat_bpm"), s.optDouble("confidence")))
                    append("Last decision: ${s.optString("last_decision")}\n")
                    append("Roles: ${s.optString("roles")}\n\n")
                    append("LAN dashboard:\n${QumiServer.lanDashboardUrl(context)}\n" +
                        "Plain HTTP + token, trusted network only.")
                }
            } catch (e: Exception) { "Stats unavailable: ${e.message}" }
            activity.runOnUiThread { text = body }
        }.start()
    }
    Surface(Modifier.fillMaxSize().padding(16.dp), shape = RoundedCornerShape(20.dp),
        color = MaterialTheme.colorScheme.surface) {
        Text(text, style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.padding(16.dp))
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
                        Text("🧩 ${q.name} · ${q.chunks} chunks · ${q.exchanges} exchanges")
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

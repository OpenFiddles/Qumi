@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package org.openfiddles.qumi

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import android.net.Uri

// Qumi 0.9.0 — restored windows. Dreams / Diary / Train lived in
// the qq dashboard + Java fallback but were dropped from the
// Compose rewrite (nav was only Chat/Live/QBits/Settings).
// These pages read the real qq APIs: /api/dreams, /api/diary,
// /api/hours (Diary hours mini-card, counts only),
// /api/train/status + POST /api/train. No fake data.

@Composable
fun WindowCard(icon: String, title: String, subtitle: String,
               colors: List<Color>, content: @Composable ColumnScope.() -> Unit) {
    Card(shape = RoundedCornerShape(28.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
        elevation = CardDefaults.cardElevation(defaultElevation = 3.dp),
        modifier = Modifier.fillMaxWidth()) {
        Column {
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                .background(Brush.horizontalGradient(colors)).padding(18.dp)) {
                Column {
                    Text("$icon  $title", style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.Bold, color = Color.White)
                    Text(subtitle, style = MaterialTheme.typography.bodyMedium,
                        color = Color.White.copy(alpha = 0.9f))
                }
            }
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp),
                content = content)
        }
    }
}

private val DreamColors = listOf(Color(0xFF3B2A7A), Color(0xFF7B5CD6), Color(0xFF6EC3FF))
private val DiaryColors = listOf(Color(0xFFF07840), Color(0xFFFF9E66), Color(0xFF7FC8F8))
private val TrainColors = listOf(Color(0xFF1FA37A), Color(0xFF2E9BE6), Color(0xFF7FC8F8))

@Composable
fun DreamsPage(activity: MainActivity) {
    val context = LocalContext.current
    var dreams by remember { mutableStateOf<List<Pair<List<String>, String>>?>(null) }
    var error by remember { mutableStateOf("") }
    var tick by remember { mutableStateOf(0) }
    LaunchedEffect(tick) {
        Thread {
            try {
                val arr = QumiApi.getJson(context, "/api/dreams").optJSONArray("dreams")
                val list = mutableListOf<Pair<List<String>, String>>()
                if (arr != null) for (i in 0 until arr.length()) {
                    val d = arr.optJSONObject(i) ?: continue
                    val pieces = d.optJSONArray("pieces")
                    val ps = mutableListOf<String>()
                    if (pieces != null) for (j in 0 until pieces.length()) ps.add(pieces.optString(j))
                    list.add(ps to d.optString("score"))
                }
                activity.runOnUiThread { dreams = list; error = "" }
            } catch (e: Exception) {
                activity.runOnUiThread { error = "Dreams unavailable: ${e.message}" }
            }
        }.start()
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        WindowCard("🌙", "Dreams", "She dreams when she decides to sleep. Tap a dream to open it.", DreamColors) {
            Button(onClick = { tick++ }, shape = RoundedCornerShape(20.dp)) { Text("Refresh dreams") }
            if (error.isNotEmpty()) Text(error)
            val ds = dreams
            when {
                ds == null && error.isEmpty() -> Text("Loading her dreams…")
                ds != null && ds.isEmpty() ->
                    Text("No dreams logged yet — she dreams when she decides to sleep. 🌙")
                ds != null -> ds.forEachIndexed { i, (pieces, score) ->
                    var open by remember(i, pieces) { mutableStateOf(i == ds.lastIndex) }
                    Surface(shape = RoundedCornerShape(20.dp),
                        color = MaterialTheme.colorScheme.background,
                        modifier = Modifier.fillMaxWidth().clickable { open = !open }) {
                        Column(Modifier.padding(14.dp)) {
                            Text("${if (open) "▾" else "▸"} Dream ${i + 1} · ${pieces.size} pieces · brain did $score",
                                fontWeight = FontWeight.Bold)
                            AnimatedVisibility(open, enter = fadeIn() + expandVertically()) {
                                Text(pieces.joinToString(" → "),
                                    style = MaterialTheme.typography.bodyLarge,
                                    modifier = Modifier.padding(top = 8.dp))
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun DiaryPage(activity: MainActivity) {
    val context = LocalContext.current
    var diary by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf("") }
    // Hours mini-card facts from /api/hours (counts only, UTC).
    // Null = not loaded yet; empty list = no episodes yet.
    var hours by remember { mutableStateOf<List<Pair<Int, Int>>?>(null) }
    var hoursHead by remember { mutableStateOf("") }
    var hoursError by remember { mutableStateOf("") }
    var tick by remember { mutableStateOf(0) }
    // Diary search box + mood picker (issue #14). The search calls the
    // real /api/diary/search route, which reuses the same matching and
    // mood bands as `qq diary --search` and `--mood`. Read-only: a
    // search never writes a diary line or changes her brain.
    var searchText by remember { mutableStateOf("") }
    var mood by remember { mutableStateOf(DiarySearchState.MOOD_NONE) }
    var searchMode by remember { mutableStateOf(false) }
    var searching by remember { mutableStateOf(false) }
    var searchNote by remember { mutableStateOf("") }
    var searchCounts by remember { mutableStateOf("") }
    var searchTooMany by remember { mutableStateOf("") }
    var searchHits by remember { mutableStateOf<List<String>?>(null) }
    var searchTick by remember { mutableStateOf(0) }

    LaunchedEffect(tick) {
        Thread {
            try {
                val s = QumiApi.getJson(context, "/api/diary")
                activity.runOnUiThread { diary = s.optString("diary"); error = "" }
            } catch (e: Exception) {
                activity.runOnUiThread { error = "Diary unavailable: ${e.message}" }
            }
            try {
                val h = QumiApi.getJson(context, "/api/hours")
                val arr = h.optJSONArray("hours")
                val list = mutableListOf<Pair<Int, Int>>()
                if (arr != null) for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    list.add(o.optInt("hour_utc") to o.optInt("episodes"))
                }
                val busiest = h.optJSONArray("busiest_hours_utc")
                val busiestText = if (busiest == null || busiest.length() == 0) ""
                    else (0 until busiest.length()).joinToString(", ") {
                        "%02d:00".format(busiest.optInt(it)) }
                val head = if (h.optInt("episodes") == 0) ""
                    else "${h.optInt("episodes")} episodes across " +
                        "${h.optInt("active_hours")} UTC hours · busiest $busiestText UTC"
                activity.runOnUiThread { hours = list; hoursHead = head; hoursError = "" }
            } catch (e: Exception) {
                activity.runOnUiThread { hoursError = "Hours unavailable: ${e.message}" }
            }
        }.start()
    }

    fun runDiarySearch() {
        val words = searchText
        val picked = mood
        if (!DiarySearchState.hasFilter(words, picked)) {
            // Empty search and no mood: back to the newest lines as before.
            searchMode = false
            searching = false
            searchNote = ""
            searchCounts = ""
            searchTooMany = ""
            searchHits = null
            tick++
            return
        }
        val offline = ConnectivityWatcher.currentLine(context) == OfflineState.OFFLINE_LINE
        searchMode = true
        searchTooMany = ""
        searchCounts = ""
        searchHits = null
        if (offline) {
            searching = false
            searchNote = DiarySearchState.offlineLine()
            return
        }
        searching = true
        searchNote = DiarySearchState.searchingLine(words)
        val path = DiarySearchState.queryPath(words, picked)
        Thread {
            try {
                val s = QumiApi.getJson(context, path)
                val arr = s.optJSONArray("hits")
                val hits = mutableListOf<String>()
                if (arr != null) for (i in 0 until arr.length()) {
                    hits.add(arr.optString(i))
                }
                val searched = s.optInt("lines_searched", 0)
                val matched = s.optInt("lines_matched", 0)
                val shown = s.optInt("shown", hits.size)
                val counts = DiarySearchState.countsLine(searched, matched)
                val tooMany = DiarySearchState.tooManyLine(matched, shown)
                activity.runOnUiThread {
                    searching = false
                    searchMode = true
                    searchCounts = counts
                    searchHits = hits
                    searchTooMany = tooMany
                    searchNote = if (matched == 0) DiarySearchState.NO_MATCH_LINE else ""
                }
            } catch (e: Exception) {
                val stillOffline =
                    ConnectivityWatcher.currentLine(context) == OfflineState.OFFLINE_LINE
                activity.runOnUiThread {
                    searching = false
                    searchMode = true
                    searchHits = null
                    searchCounts = ""
                    searchTooMany = ""
                    searchNote = DiarySearchState.errorLine(stillOffline, e.message)
                }
            }
        }.start()
    }

    LaunchedEffect(searchTick) {
        if (searchTick == 0) return@LaunchedEffect
        runDiarySearch()
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        // Hours mini-card: her episode rhythm as labeled facts.
        // No streaks, no guilt, no forced schedule — she decides
        // what her hours mean. Solid Ember family colors.
        WindowCard("🕐", "Her hours",
            "When episodes happened, by UTC hour. Just facts — no streaks, no schedule.",
            listOf(Color(0xFF7FC8F8), Color(0xFFF07840))) {
            if (hoursError.isNotEmpty()) Text(hoursError)
            val hs = hours
            when {
                hs == null && hoursError.isEmpty() -> Text("Counting her hours…")
                hs != null && hs.isEmpty() ->
                    Text("No episodes yet — talk with her and her hours appear here. 🕐")
                hs != null -> {
                    if (hoursHead.isNotEmpty())
                        Text(hoursHead, fontWeight = FontWeight.Bold)
                    hs.forEach { (hour, count) ->
                        Text("%02d:00 UTC · %d episode%s".format(
                            hour, count, if (count == 1) "" else "s"))
                    }
                }
            }
        }
        WindowCard("📔", "Diary", "Her growth, in labeled facts — chunks, mood, firsts.", DiaryColors) {
            Button(onClick = {
                if (searchMode) { searchTick++ } else { tick++ }
            }, shape = RoundedCornerShape(20.dp),
                modifier = Modifier.heightIn(min = 48.dp).semantics {
                    contentDescription = A11yState.LABEL_DIARY_REFRESH
                }) { Text(if (searchMode) "Refresh search" else "Refresh diary") }
            OutlinedTextField(
                value = searchText,
                onValueChange = { searchText = it },
                label = { Text("Search her diary") },
                placeholder = { Text("Words to find in old days") },
                singleLine = true,
                shape = RoundedCornerShape(20.dp),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { searchTick++ }),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics {
                    contentDescription = A11yState.LABEL_DIARY_SEARCH
                },
            )
            Button(onClick = { searchTick++ }, shape = RoundedCornerShape(20.dp),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics {
                    contentDescription = A11yState.LABEL_DIARY_SEARCH_ACTION
                }) { Text("Search her diary") }
            Text("Mood", style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.Bold)
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                listOf(DiarySearchState.MOOD_LOW, DiarySearchState.MOOD_MID,
                    DiarySearchState.MOOD_HIGH).forEach { m ->
                    FilterChip(
                        selected = mood == m,
                        onClick = {
                            mood = DiarySearchState.toggleMood(mood, m)
                            searchTick++
                        },
                        label = { Text(DiarySearchState.moodLabel(m)) },
                        modifier = Modifier.heightIn(min = 48.dp).semantics {
                            contentDescription = DiarySearchState.moodA11yLabel(m)
                        },
                    )
                }
            }
            if (searchMode) {
                if (searching || searchNote.isNotEmpty()) {
                    Text(searchNote, style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.fillMaxWidth().semantics {
                            liveRegion = LiveRegionMode.Polite
                        })
                }
                if (searchCounts.isNotEmpty()) {
                    Text(searchCounts, fontWeight = FontWeight.Bold,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.fillMaxWidth().semantics {
                            liveRegion = LiveRegionMode.Polite
                        })
                }
                if (searchTooMany.isNotEmpty()) {
                    Text(searchTooMany, style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.fillMaxWidth().semantics {
                            liveRegion = LiveRegionMode.Polite
                        })
                }
                val hits = searchHits
                if (hits != null) {
                    hits.forEach { line ->
                        Surface(shape = RoundedCornerShape(16.dp),
                            color = MaterialTheme.colorScheme.background,
                            modifier = Modifier.fillMaxWidth()) {
                            Text(line, style = MaterialTheme.typography.bodyLarge,
                                modifier = Modifier.padding(12.dp))
                        }
                    }
                }
            } else {
                if (error.isNotEmpty()) Text(error)
                val d = diary
                when {
                    d == null && error.isEmpty() -> Text("Opening her diary…")
                    d != null && d.isBlank() -> Text("Diary is empty so far — talk with her and it grows.")
                    d != null -> d.split("\n").filter { it.isNotBlank() }.forEach { line ->
                        Surface(shape = RoundedCornerShape(16.dp),
                            color = MaterialTheme.colorScheme.background,
                            modifier = Modifier.fillMaxWidth()) {
                            Text(line, style = MaterialTheme.typography.bodyLarge,
                                modifier = Modifier.padding(12.dp))
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun TrainPage(activity: MainActivity) {
    val context = LocalContext.current
    var text by remember { mutableStateOf("") }
    var epochs by remember { mutableStateOf("1") }
    var status by remember { mutableStateOf("Teach her gently — small text, she digests it.") }
    var running by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        while (true) {
            Thread {
                try {
                    val s = QumiApi.getJson(context, "/api/train/status")
                    val r = s.optBoolean("running")
                    activity.runOnUiThread {
                        running = r
                        if (r) status = "Training… ${s.optLong("sentences")} sentences · " +
                            "${s.optLong("chunks_learned")} chunks · " +
                            "${s.optLong("new_associations")} new associations"
                    }
                } catch (ignored: Exception) {}
            }.start()
            delay(2000)
        }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        WindowCard("🌱", "Train", "Option A: paste text she learns from. No harsh training.", TrainColors) {
            OutlinedTextField(text, { text = it },
                label = { Text("Text for Qumi to learn") },
                placeholder = { Text("The sky is blue. Cats sleep warm…") },
                shape = RoundedCornerShape(20.dp),
                modifier = Modifier.fillMaxWidth().heightIn(min = 140.dp))
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(epochs, { epochs = it.filter { c -> c.isDigit() } },
                    label = { Text("Epochs 1-20") }, shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth())
                Button(enabled = !running && text.isNotBlank(),
                    shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth(),
                    onClick = {
                        val e = (epochs.toIntOrNull() ?: 1).coerceIn(1, 20)
                        val body = text; running = true; status = "Training…"
                        Thread {
                            try {
                                val s = QumiApi.postText(context, "/api/train?epochs=$e", body)
                                activity.runOnUiThread {
                                    running = false
                                    status = "Done: ${s.optLong("sentences")} sentences, " +
                                        "${s.optLong("chunks_learned")} chunks — ${s.optString("stop_reason")}"
                                }
                            } catch (ex: Exception) {
                                activity.runOnUiThread { running = false; status = "Stopped: ${ex.message}" }
                            }
                        }.start()
                    }) { Text(if (running) "Training…" else "Teach her") }
                if (running) OutlinedButton(shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth(), onClick = {
                    Thread {
                        try { QumiApi.postText(context, "/api/train/cancel", "") } catch (ignored: Exception) {}
                        activity.runOnUiThread { status = "Cancelling… she stops cleanly and says why" }
                    }.start()
                }) { Text("Cancel") }
            }
            if (running) LinearProgressIndicator(Modifier.fillMaxWidth())
            Text(status, style = MaterialTheme.typography.bodyLarge)
            Text("Pairs, file upload and consent-scrape live in the LAN dashboard Train tab.",
                style = MaterialTheme.typography.bodySmall)
        }
        DatasetImportCard(activity)
    }
}

@Composable
private fun DatasetImportCard(activity: MainActivity) {
    // Dataset import: pick -> preview -> confirm -> gentle chunked
    // train. Nothing is imported until Teach is tapped. Text-like
    // files only (.txt/.md/.jsonl/.csv); binary refused honestly.
    val context = LocalContext.current
    var name by remember { mutableStateOf("") }
    var body by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("Pick a dataset file — you preview it first, nothing imports automatically.") }
    var importing by remember { mutableStateOf(false) }
    var progress by remember { mutableStateOf(0f) }
    var cancel by remember { mutableStateOf(false) }
    val lines = remember(body) { if (body.isEmpty()) 0 else body.count { it == '\n' } + 1 }
    val pairLines = remember(body) { body.lineSequence().count { it.contains(" => ") || it.contains('\t') } }
    val usePairs = lines > 0 && pairLines > lines / 2
    val picker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        note = "Reading preview…"
        Thread {
            try {
                val raw = context.contentResolver.openInputStream(uri)?.use {
                    it.readBytes()
                } ?: throw Exception("could not open file")
                val cap = 5 * 1024 * 1024
                val truncated = raw.size > cap
                val slice = if (truncated) raw.copyOf(cap) else raw
                if (slice.any { it == 0.toByte() }) throw Exception(
                    "That looks binary — dataset import takes text (.txt/.md/.jsonl/.csv) only.")
                var text = String(slice, Charsets.UTF_8)
                val fname = uri.lastPathSegment ?: "dataset"
                if (fname.endsWith(".jsonl", true) || text.trimStart().startsWith("{")) {
                    // Extract text/prompt+completion fields; keep raw
                    // lines that do not parse, labeled in preview.
                    text = text.lineSequence().map { line ->
                        try {
                            val o = org.json.JSONObject(line)
                            listOf("text", "prompt", "completion", "question", "answer")
                                .map { o.optString(it) }.filter { it.isNotBlank() }
                                .joinToString(" ").ifBlank { line }
                        } catch (e: Exception) { line }
                    }.joinToString("\n")
                }
                activity.runOnUiThread {
                    name = fname; body = text
                    note = "Preview ready" + if (truncated) " — file over 5 MB, first 5 MB only (labeled, rest not imported)." else "."
                }
            } catch (e: Exception) {
                activity.runOnUiThread { note = "Import preview failed: ${e.message}" }
            }
        }.start()
    }
    WindowCard("📦", "Dataset import", "Pick a file, preview it, then teach her gently in slices.", TrainColors) {
        Button(enabled = !importing, shape = RoundedCornerShape(20.dp),
            onClick = { picker.launch(arrayOf("text/*", "application/json", "*/*")) }) {
            Text("Pick dataset file")
        }
        Text(note, style = MaterialTheme.typography.bodyLarge)
        if (body.isNotEmpty()) {
            Text("$name · ${body.length} chars · ~$lines lines" +
                if (usePairs) " · looks like pairs ($pairLines) → pairs training"
                else " · plain text training",
                fontWeight = FontWeight.Bold)
            Surface(shape = RoundedCornerShape(16.dp),
                color = MaterialTheme.colorScheme.background,
                modifier = Modifier.fillMaxWidth()) {
                Text(body.lineSequence().take(8).joinToString("\n"),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(12.dp))
            }
            Text("Preview = first 8 lines. Sensitive files: check before teaching — " +
                "what she learns stays in her brain.", style = MaterialTheme.typography.bodySmall)
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(enabled = !importing, shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth(), onClick = {
                    importing = true; cancel = false; progress = 0f
                    val full = body; val pairs = usePairs
                    Thread {
                        var sent = 0L; var chunks = 0L; var why = ""; var at = 0
                        try {
                            while (at < full.length && !cancel) {
                                var end = minOf(at + 32768, full.length)
                                if (end < full.length) {
                                    val cut = full.lastIndexOf('\n', end)
                                    if (cut > at) end = cut + 1
                                }
                                val part = full.substring(at, end); at = end
                                if (part.isNotBlank()) {
                                    val r = QumiApi.postText(context,
                                        if (pairs) "/api/train/pairs?epochs=1" else "/api/train?epochs=1", part)
                                    sent += r.optLong("sentences") + r.optLong("pairs")
                                    chunks += r.optLong("chunks_learned")
                                    why = r.optString("stop_reason")
                                    if (why.startsWith("limit-")) { why += " — stopped the rest so she can digest"; break }
                                }
                                val frac = at.toFloat() / full.length
                                activity.runOnUiThread { progress = frac }
                            }
                            activity.runOnUiThread {
                                importing = false
                                note = (if (cancel) "Import stopped — " else "Dataset imported — ") +
                                    "$sent sentences/pairs, $chunks chunks learned. $why"
                            }
                        } catch (e: Exception) {
                            activity.runOnUiThread { importing = false; note = "Import stopped: ${e.message}" }
                        }
                    }.start()
                }) { Text(if (importing) "Importing…" else "Teach her this dataset") }
                if (importing) OutlinedButton(shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth(),
                    onClick = { cancel = true }) { Text("Cancel import") }
                if (!importing) OutlinedButton(shape = RoundedCornerShape(20.dp),
                    modifier = Modifier.fillMaxWidth(),
                    onClick = { body = ""; name = ""; note = "Preview cleared, nothing imported." }) {
                    Text("Clear preview")
                }
            }
            if (importing) LinearProgressIndicator(progress = { progress },
                modifier = Modifier.fillMaxWidth())
        }
    }
}

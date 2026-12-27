package org.openfiddles.qumi

import android.app.ActivityManager
import android.content.Context
import android.net.Uri
import android.os.StatFs
import android.provider.OpenableColumns
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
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
import java.io.BufferedInputStream
import java.io.File
import java.io.InputStream

/**
 * Models (1.0.0 RC): sideload a GGUF helper model by file picker.
 *
 * Honest scope: this REGISTERS a model file (checks it, copies it
 * into app storage). Registering is NOT inference — Qumi does not
 * run this model yet, and she stays herself either way. The RAM /
 * KV numbers are estimates for deciding if a file is sensible on
 * this phone, not promises.
 */

private enum class Verdict { OK, TIGHT, TOO_MUCH }

private data class GgufInfo(
    val version: Long,
    val tensorCount: Long,
    val metadataCount: Long,
    val name: String?,
    val architecture: String?,
    val contextLength: Long?,
    val blockCount: Long?,
    val embeddingLength: Long?,
    val headCount: Long?,
    val headCountKv: Long?,
    val keyLength: Long?,
    val metadataTruncated: Boolean,
)

private data class PickedModel(
    val uri: Uri,
    val displayName: String,
    val sizeBytes: Long, // -1 if the provider would not say
    val info: GgufInfo?,
    val error: String?,
)

private val CONTEXT_STEPS = listOf(512, 1024, 2048, 4096, 8192, 16384, 32768)

@Composable
fun ModelsPage(activity: MainActivity) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) { ModelsContent(activity) }
}

/** Same content without its own scroll, for embedding in Settings. */
@Composable
fun ModelsSection(activity: MainActivity) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        ModelsContent(activity)
    }
}

@Composable
private fun ModelsContent(activity: MainActivity) {
    val context = LocalContext.current
    var picked by remember { mutableStateOf<PickedModel?>(null) }
    var busy by remember { mutableStateOf("") }
    var contextIdx by remember { mutableStateOf(3) } // 4096
    var force by remember { mutableStateOf(false) }
    var confirmCopy by remember { mutableStateOf(false) }
    var listTick by remember { mutableStateOf(0) }

    val launcher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        busy = "Reading GGUF header…"
        picked = null; force = false
        Thread {
            val result = inspectPicked(context, uri)
            activity.runOnUiThread {
                picked = result; busy = ""
                val modelCtx = result.info?.contextLength
                if (modelCtx != null) {
                    val target = minOf(modelCtx, 4096L)
                    contextIdx = CONTEXT_STEPS.indexOfLast { it <= target }
                        .coerceAtLeast(0)
                }
            }
        }.start()
    }

    Text("Models — sideload a GGUF helper",
        style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
    QumiLogo(size = 72.dp)
    Text("Pick a .gguf file and Qumi checks whether it fits this phone " +
        "before copying anything. Registering a model is NOT inference: " +
        "she does not run it yet — this only stores the file safely for " +
        "when a runtime lands. Qumi stays herself either way.")
    Button(onClick = { launcher.launch(arrayOf("*/*")) }) {
        Text("Pick a .gguf model file…")
    }
    if (busy.isNotEmpty()) Text(busy)

    val p = picked
    if (p != null) {
        Text(p.displayName, fontWeight = FontWeight.Bold)
        Text("File size: " + if (p.sizeBytes >= 0) fmtBytes(p.sizeBytes)
             else "provider did not report a size")
        if (p.error != null) {
            Text("⚠ ${p.error}")
            Text("Nothing was copied.")
        } else if (p.info != null) {
            val info = p.info
            Text("GGUF v${info.version} · ${info.tensorCount} tensors · " +
                "${info.metadataCount} metadata entries" +
                if (info.metadataTruncated) " (metadata scan capped; " +
                    "some fields below may be missing)" else "")
            info.name?.let { Text("Model name: $it") }
            info.architecture?.let { Text("Architecture: $it") }
            info.contextLength?.let { Text("Trained context: $it tokens") }
            info.blockCount?.let { Text("Layers: $it") }

            val ctxTokens = CONTEXT_STEPS[contextIdx]
            Text("Context to use: $ctxTokens tokens" +
                (info.contextLength?.let {
                    if (ctxTokens > it) " (above its trained $it — quality may drop)"
                    else ""
                } ?: ""))
            Slider(
                value = contextIdx.toFloat(),
                onValueChange = { contextIdx = it.toInt().coerceIn(0, CONTEXT_STEPS.lastIndex) },
                valueRange = 0f..CONTEXT_STEPS.lastIndex.toFloat(),
                steps = CONTEXT_STEPS.size - 2,
            )
            val kv = kvEstimateBytes(info, ctxTokens)
            Text("KV cache at $ctxTokens tokens: ≈ ${fmtBytes(kv)} " +
                "(estimate, fp16 K+V" +
                (if (kvIsFallback(info)) ", rough fallback — header lacked " +
                    "layer/head sizes" else "") + ")")

            val ram = deviceRam(context)
            val free = freeStorage(context)
            val needed = neededRamBytes(p.sizeBytes, kv)
            val verdict = verdictFor(needed, ram.first, p.sizeBytes, free)
            Text("This phone: ${fmtBytes(ram.first)} RAM total, " +
                "${fmtBytes(ram.second)} available now · " +
                "${fmtBytes(free)} storage free")
            Text("Estimated RAM while running: ≈ ${fmtBytes(needed)} " +
                "(estimate: weights + KV + ~512 MB overhead)")
            Text(when (verdict) {
                Verdict.OK -> "✅ Verdict: Ok — should fit comfortably."
                Verdict.TIGHT -> "🟠 Verdict: Tight — may work, but Android " +
                    "will squeeze other apps and it could get killed."
                Verdict.TOO_MUCH -> "⛔ Verdict: Too much — likely to OOM / " +
                    "be killed" +
                    if (p.sizeBytes > free) ", and it does not even fit in " +
                        "free storage." else " on this phone."
            }, fontWeight = FontWeight.Bold)

            if (verdict == Verdict.TOO_MUCH && p.sizeBytes in 0..free) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = force, onCheckedChange = { force = it })
                    Text("I understand the warning — copy it anyway (force)",
                        Modifier.padding(start = 4.dp))
                }
            }
            val canCopy = busy.isEmpty() && p.sizeBytes in 0..free &&
                (verdict != Verdict.TOO_MUCH || force)
            Button(onClick = { confirmCopy = true }, enabled = canCopy) {
                Text("Copy into Qumi (files/models)…")
            }
            if (p.sizeBytes > free)
                Text("Copy blocked: not enough free storage, force cannot fix that.")
            if (p.sizeBytes < 0)
                Text("Copy blocked: unknown file size, cannot check storage first.")
        }
    }

    if (confirmCopy && p != null) {
        AlertDialog(
            onDismissRequest = { confirmCopy = false },
            title = { Text("Copy this model into Qumi?") },
            text = {
                Text("${p.displayName} (${fmtBytes(p.sizeBytes)}) will be copied " +
                    "to app storage (files/models) with context " +
                    "${CONTEXT_STEPS[contextIdx]}. This registers the file only — " +
                    "it does not start inference.")
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmCopy = false
                    busy = "Copying… keep Qumi open."
                    val toCopy = p; val ctxTokens = CONTEXT_STEPS[contextIdx]
                    Thread {
                        val out = copyModel(context, toCopy, ctxTokens) { done, total ->
                            activity.runOnUiThread {
                                busy = "Copying… ${fmtBytes(done)}" +
                                    if (total > 0) " / ${fmtBytes(total)}" else ""
                            }
                        }
                        activity.runOnUiThread {
                            busy = ""; listTick++
                            Toast.makeText(context, out, Toast.LENGTH_LONG).show()
                        }
                    }.start()
                }) { Text("Yes, copy it") }
            },
            dismissButton = {
                TextButton(onClick = { confirmCopy = false }) { Text("Cancel") }
            },
        )
    }

    Text("Sideloaded models", fontWeight = FontWeight.Bold,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(top = 12.dp))
    @Suppress("UNUSED_EXPRESSION") listTick // refresh after copy/delete
    val models = remember(listTick) { sideloadedModels(context) }
    if (models.isEmpty()) {
        Text("None yet. A copied model will be listed here.")
    } else {
        val prefs = QumiService.prefs(context)
        models.forEach { f ->
            val savedCtx = prefs.getInt("model_context_" + f.name, 0)
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween) {
                Text("🧠 ${f.name}\n${fmtBytes(f.length())}" +
                    if (savedCtx > 0) " · context $savedCtx" else "",
                    Modifier.weight(1f))
                TextButton(onClick = {
                    if (f.delete()) {
                        prefs.edit().remove("model_context_" + f.name).apply()
                        listTick++
                    }
                }) { Text("Delete") }
            }
        }
        Text("Listed = stored on this phone. Not running yet.",
            style = MaterialTheme.typography.bodySmall)
    }
}

// ---- device numbers -------------------------------------------------

private fun deviceRam(context: Context): Pair<Long, Long> {
    val am = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
    val mi = ActivityManager.MemoryInfo()
    am.getMemoryInfo(mi)
    return mi.totalMem to mi.availMem
}

private fun freeStorage(context: Context): Long =
    try { StatFs(context.filesDir.absolutePath).availableBytes }
    catch (e: Exception) { 0L }

private fun modelsDir(context: Context): File =
    File(context.filesDir, "models").apply { mkdirs() }

private fun sideloadedModels(context: Context): List<File> =
    modelsDir(context).listFiles { f ->
        f.isFile && f.name.endsWith(".gguf", ignoreCase = true)
    }?.sortedBy { it.name.lowercase() } ?: emptyList()

// ---- estimates / verdict --------------------------------------------

private fun kvIsFallback(info: GgufInfo): Boolean =
    info.blockCount == null || (info.headCountKv == null && info.headCount == null) ||
        (info.keyLength == null &&
            (info.embeddingLength == null || info.headCount == null))

/** KV cache bytes estimate: 2 (K and V) * layers * kvHeads * headDim
 *  * 2 bytes (fp16) * tokens. Falls back to a rough per-layer guess
 *  when the header does not carry the shapes; always an estimate. */
private fun kvEstimateBytes(info: GgufInfo, tokens: Int): Long {
    val layers = info.blockCount
    val kvHeads = info.headCountKv ?: info.headCount
    val headDim = info.keyLength
        ?: if (info.embeddingLength != null && info.headCount != null &&
               info.headCount > 0) info.embeddingLength / info.headCount else null
    val perToken = if (layers != null && kvHeads != null && headDim != null)
        2L * layers * kvHeads * headDim * 2L
    else
        // Rough fallback: ~0.25 MB per 1k tokens per layer-ish scale,
        // floored so small models still show a nonzero estimate.
        maxOf(64L * 1024, (layers ?: 24L) * 8L * 1024)
    return perToken * tokens
}

private fun neededRamBytes(fileSize: Long, kvBytes: Long): Long =
    if (fileSize < 0) kvBytes + 512L * 1024 * 1024
    else fileSize + kvBytes + 512L * 1024 * 1024

private fun verdictFor(needed: Long, totalRam: Long, fileSize: Long, free: Long): Verdict {
    if (fileSize > free) return Verdict.TOO_MUCH
    if (totalRam <= 0) return Verdict.TIGHT
    return when {
        needed <= totalRam * 55 / 100 -> Verdict.OK
        needed <= totalRam * 80 / 100 -> Verdict.TIGHT
        else -> Verdict.TOO_MUCH
    }
}

private fun fmtBytes(bytes: Long): String = when {
    bytes < 0 -> "?"
    bytes < 1024 -> "$bytes B"
    bytes < 1024L * 1024 -> "%.1f KB".format(bytes / 1024.0)
    bytes < 1024L * 1024 * 1024 -> "%.1f MB".format(bytes / (1024.0 * 1024))
    else -> "%.2f GB".format(bytes / (1024.0 * 1024 * 1024))
}

// ---- picking / copying ----------------------------------------------

private fun inspectPicked(context: Context, uri: Uri): PickedModel {
    var name = "model.gguf"
    var size = -1L
    try {
        context.contentResolver.query(uri, null, null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val ni = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val si = c.getColumnIndex(OpenableColumns.SIZE)
                if (ni >= 0) c.getString(ni)?.let { name = it }
                if (si >= 0 && !c.isNull(si)) size = c.getLong(si)
            }
        }
    } catch (ignored: Exception) {}
    return try {
        val input = context.contentResolver.openInputStream(uri)
            ?: return PickedModel(uri, name, size, null, "Could not open that file.")
        input.use { stream ->
            val info = parseGgufHeader(BufferedInputStream(stream, 64 * 1024))
            PickedModel(uri, name, size, info, null)
        }
    } catch (e: Exception) {
        PickedModel(uri, name, size, null,
            e.message ?: "That does not look like a GGUF file.")
    }
}

private fun copyModel(
    context: Context,
    picked: PickedModel,
    contextTokens: Int,
    onProgress: (Long, Long) -> Unit,
): String {
    val safeName = picked.displayName
        .replace(Regex("[^A-Za-z0-9._-]"), "_")
        .let { if (it.endsWith(".gguf", true)) it else "$it.gguf" }
    val dir = modelsDir(context)
    val dest = File(dir, safeName)
    val part = File(dir, "$safeName.part")
    return try {
        val input = context.contentResolver.openInputStream(picked.uri)
            ?: return "Copy failed: could not reopen the picked file."
        var done = 0L
        input.use { stream ->
            part.outputStream().use { out ->
                val buf = ByteArray(256 * 1024)
                while (true) {
                    val n = stream.read(buf)
                    if (n < 0) break
                    out.write(buf, 0, n); done += n
                    if (done % (16L * 1024 * 1024) < buf.size)
                        onProgress(done, picked.sizeBytes)
                }
            }
        }
        if (picked.sizeBytes > 0 && done != picked.sizeBytes) {
            part.delete()
            return "Copy failed: got ${fmtBytes(done)}, expected " +
                "${fmtBytes(picked.sizeBytes)}. Partial file removed."
        }
        if (dest.exists()) dest.delete()
        if (!part.renameTo(dest)) {
            part.delete()
            return "Copy failed: could not move the file into place."
        }
        QumiService.prefs(context).edit()
            .putInt("model_context_" + dest.name, contextTokens).apply()
        "Registered ${dest.name} (${fmtBytes(dest.length())}, context " +
            "$contextTokens). Stored only — not running yet."
    } catch (e: Exception) {
        part.delete()
        "Copy failed: ${e.message}. Partial file removed."
    }
}

// ---- minimal GGUF header parser -------------------------------------
// Layout (little-endian): magic "GGUF", u32 version, u64 tensor
// count, u64 metadata KV count, then KVs: string key (u64 len +
// bytes), u32 value type, value. We only keep the handful of keys
// the picker shows; everything else is skipped with hard caps so a
// hostile/huge header cannot OOM the app.

private class GgufReader(private val input: InputStream) {
    var scanned: Long = 0
        private set

    private fun readFully(buf: ByteArray): Boolean {
        var off = 0
        while (off < buf.size) {
            val n = input.read(buf, off, buf.size - off)
            if (n < 0) return false
            off += n; scanned += n
        }
        return true
    }

    fun bytes(n: Int): ByteArray? {
        val buf = ByteArray(n)
        return if (readFully(buf)) buf else null
    }

    fun u32(): Long? {
        val b = bytes(4) ?: return null
        return (b[0].toLong() and 0xFF) or ((b[1].toLong() and 0xFF) shl 8) or
            ((b[2].toLong() and 0xFF) shl 16) or ((b[3].toLong() and 0xFF) shl 24)
    }

    fun u64(): Long? {
        val b = bytes(8) ?: return null
        var v = 0L
        for (i in 7 downTo 0) v = (v shl 8) or (b[i].toLong() and 0xFF)
        return v
    }

    fun skip(n: Long): Boolean {
        var left = n
        val buf = ByteArray(8192)
        while (left > 0) {
            val want = minOf(left, buf.size.toLong()).toInt()
            val read = input.read(buf, 0, want)
            if (read < 0) return false
            left -= read; scanned += read
        }
        return true
    }

    fun string(maxLen: Long): String? {
        val len = u64() ?: return null
        if (len < 0 || len > maxLen) return null
        val b = bytes(len.toInt()) ?: return null
        return String(b, Charsets.UTF_8)
    }
}

private fun parseGgufHeader(input: InputStream): GgufInfo {
    val r = GgufReader(input)
    val magic = r.bytes(4) ?: throw IllegalArgumentException("File is too small to be GGUF.")
    if (String(magic, Charsets.US_ASCII) != "GGUF")
        throw IllegalArgumentException("Not a GGUF file (bad magic). Pick a .gguf model.")
    val version = r.u32() ?: throw IllegalArgumentException("Truncated GGUF header.")
    if (version < 1 || version > 3)
        throw IllegalArgumentException("Unsupported GGUF version $version (expected 1-3).")
    val tensorCount = r.u64() ?: throw IllegalArgumentException("Truncated GGUF header.")
    val kvCount = r.u64() ?: throw IllegalArgumentException("Truncated GGUF header.")
    if (tensorCount < 0 || kvCount < 0 || kvCount > 100_000)
        throw IllegalArgumentException("Implausible GGUF header counts — refusing to parse.")

    val wantedStrings = setOf("general.name", "general.architecture")
    val wantedInts = setOf(
        "context_length", "block_count", "embedding_length",
        "attention.head_count", "attention.head_count_kv",
        "attention.key_length",
    )
    val strings = mutableMapOf<String, String>()
    val ints = mutableMapOf<String, Long>()
    var truncated = false

    var i = 0L
    while (i < kvCount) {
        // Cap total metadata scan (tokenizer arrays can be huge).
        if (r.scanned > 96L * 1024 * 1024) { truncated = true; break }
        val key = r.string(4096)
        if (key == null) { truncated = true; break }
        val type = r.u32()
        if (type == null) { truncated = true; break }
        val suffix = key.substringAfter('.', key)
        val keepString = key in wantedStrings
        val keepInt = suffix in wantedInts
        val ok = readGgufValue(r, type) { stringValue, intValue ->
            if (keepString && stringValue != null) strings[key] = stringValue
            if (keepInt && intValue != null) ints[suffix] = intValue
        }
        if (!ok) { truncated = true; break }
        i++
    }

    return GgufInfo(
        version = version,
        tensorCount = tensorCount,
        metadataCount = kvCount,
        name = strings["general.name"],
        architecture = strings["general.architecture"],
        contextLength = ints["context_length"],
        blockCount = ints["block_count"],
        embeddingLength = ints["embedding_length"],
        headCount = ints["attention.head_count"],
        headCountKv = ints["attention.head_count_kv"],
        keyLength = ints["attention.key_length"],
        metadataTruncated = truncated,
    )
}

/** Reads one metadata value; reports string/int payloads via [sink].
 *  Returns false on truncation/implausible sizes. */
private fun readGgufValue(
    r: GgufReader,
    type: Long,
    sink: (String?, Long?) -> Unit,
): Boolean {
    return when (type) {
        0L, 1L, 7L -> { // u8 / i8 / bool
            val b = r.bytes(1) ?: return false
            sink(null, (b[0].toLong() and 0xFF)); true
        }
        2L, 3L -> { // u16 / i16
            val b = r.bytes(2) ?: return false
            sink(null, (b[0].toLong() and 0xFF) or ((b[1].toLong() and 0xFF) shl 8)); true
        }
        4L, 5L, 6L -> { // u32 / i32 / f32
            val v = r.u32() ?: return false
            sink(null, v); true
        }
        8L -> { // string
            val s = r.string(1024 * 1024) ?: return false
            sink(s, null); true
        }
        9L -> { // array: elem type + count + elements
            val elemType = r.u32() ?: return false
            val count = r.u64() ?: return false
            if (count < 0 || count > 10_000_000) return false
            var j = 0L
            while (j < count) {
                if (r.scanned > 96L * 1024 * 1024) return false
                if (!readGgufValue(r, elemType) { _, _ -> }) return false
                j++
            }
            true
        }
        10L, 11L, 12L -> { // u64 / i64 / f64
            val v = r.u64() ?: return false
            sink(null, v); true
        }
        else -> false
    }
}

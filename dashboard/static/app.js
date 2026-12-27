"use strict";
// Token stays in sessionStorage only (gone when the tab closes), never in a URL.
const tokenInput = document.getElementById("token");
tokenInput.value = sessionStorage.getItem("qumi-dash-token") || "";
const statusEl = document.getElementById("status");

async function api(path, options = {}) {
  const headers = Object.assign({}, options.headers || {},
    { "X-Qumi-Token": tokenInput.value });
  const res = await fetch(path, Object.assign({}, options, { headers }));
  if (!res.ok) throw new Error((await res.text()).slice(0, 200));
  return res;
}
const apiJson = async (path, options) => (await api(path, options)).json();
const esc = (s) => String(s).replace(/[&<>"']/g,
  (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function showSection(name) {
  document.querySelectorAll("main section").forEach((s) =>
    s.hidden = s.dataset.section !== name);
  document.querySelectorAll("nav button").forEach((b) =>
    b.classList.toggle("active", b.textContent === name));
}

async function refresh() {
  try {
    const [devices, stats, files, dreams, diary, host, settings] = await Promise.all([
      apiJson("/api/devices"), apiJson("/api/stats"), apiJson("/api/files"),
      apiJson("/api/dreams"), apiJson("/api/diary"), apiJson("/api/host"),
      apiJson("/api/settings"),
    ]);
    statusEl.textContent = "connected ✓";
    document.getElementById("devices").innerHTML = devices.devices.length
      ? devices.devices.map((d) =>
          `<li>${esc(d.name)} (${esc(d.kind)}) — last seen ${new Date(d.last_seen_unix * 1000).toLocaleString()}</li>`).join("")
      : "<li>No devices registered yet.</li>";
    document.getElementById("files").innerHTML = files.files.length
      ? files.files.map((f) =>
          `<li>${esc(f.path)} (${f.bytes} B) <button data-dl="${esc(f.path)}">Download</button></li>`).join("")
      : "<li>Share folder is empty.</li>";
    document.querySelectorAll("[data-dl]").forEach((b) => b.onclick = async () => {
      const res = await api("/api/files/download?path=" + encodeURIComponent(b.dataset.dl));
      const url = URL.createObjectURL(await res.blob());
      const a = document.createElement("a");
      a.href = url; a.download = b.dataset.dl.split("/").pop(); a.click();
      URL.revokeObjectURL(url);
    });
    document.getElementById("stats").textContent = JSON.stringify(stats, null, 2);
    const max = Math.max(stats.shared_bytes, stats.train_inbox_bytes, 1);
    document.getElementById("stats-bars").innerHTML =
      [["Shared bytes", stats.shared_bytes], ["Train inbox bytes", stats.train_inbox_bytes],
       ["Devices ×1000", stats.devices * 1000]]
        .map(([label, v]) =>
          `<div>${esc(label)}: ${v}</div><div class="bar" style="width:${Math.max(2, 100 * v / max)}%"></div>`)
        .join("");
    document.getElementById("dreams").textContent = dreams.dreams || "(no dreams recorded yet)";
    document.getElementById("diary").textContent = diary.diary || "(diary is empty)";
    document.getElementById("host").textContent =
      JSON.stringify(host, null, 2);
    document.querySelectorAll("input[name=tools]").forEach((r) =>
      r.checked = r.value === settings.tools);
    document.getElementById("tools-hint").textContent = settings.tools_hint;
  } catch (e) {
    statusEl.textContent = "not connected: " + e.message;
  }
}

fetch("/api/sections").then((r) => r.json()).then(({ sections }) => {
  const nav = document.getElementById("sections");
  sections.forEach((name) => {
    const b = document.createElement("button");
    b.textContent = name;
    b.onclick = () => showSection(name);
    nav.appendChild(b);
  });
  showSection(sections[0]);
});

document.getElementById("save-token").onclick = () => {
  sessionStorage.setItem("qumi-dash-token", tokenInput.value);
  refresh();
};
document.getElementById("register-device").onsubmit = async (e) => {
  e.preventDefault();
  const fd = new FormData(e.target);
  await apiJson("/api/devices/register", { method: "POST",
    body: JSON.stringify({ name: fd.get("name"), kind: fd.get("kind") || "browser" }) });
  refresh();
};
document.getElementById("upload-btn").onclick = async () => {
  const f = document.getElementById("upload-file").files[0];
  if (!f) return;
  await apiJson("/api/files/upload?path=" + encodeURIComponent(f.name),
    { method: "POST", body: await f.arrayBuffer() });
  refresh();
};
document.getElementById("train-btn").onclick = async () => {
  const text = document.getElementById("train-text").value;
  const r = await apiJson("/api/train", { method: "POST", body: text });
  statusEl.textContent = `queued ${r.queued_bytes} bytes for qq train`;
  refresh();
};
document.getElementById("save-tools").onclick = async () => {
  const choice = document.querySelector("input[name=tools]:checked").value;
  await apiJson("/api/settings/tools", { method: "POST", body: JSON.stringify({ tools: choice }) });
  refresh();
};
document.getElementById("env-plan").onclick = async () => {
  document.getElementById("env-plan-out").textContent =
    JSON.stringify(await apiJson("/api/env/plan?distro=alpine&arch=aarch64&version=3.22.2"), null, 2);
};
document.getElementById("stream-cmd").onclick = async () => {
  const platform = document.getElementById("stream-platform").value;
  try {
    const r = await apiJson("/api/stream/ffmpeg-command?platform=" + encodeURIComponent(platform));
    document.getElementById("stream-out").textContent = r.argv.join(" ") + "\n\n" + r.note;
  } catch (e) {
    document.getElementById("stream-out").textContent = e.message;
  }
};
if (tokenInput.value) refresh();

// ---- chat (streaming NDJSON from qq via dashboard proxy) ----
document.getElementById("chat-form").onsubmit = async (e) => {
  e.preventDefault();
  const input = e.target.elements.text;
  const text = input.value.trim();
  if (!text) return;
  input.value = "";
  const log = document.getElementById("chat-log");
  const mine = document.createElement("div");
  mine.textContent = "You: " + text;
  log.appendChild(mine);
  const hers = document.createElement("div");
  hers.textContent = "Qumi: ";
  log.appendChild(hers);
  try {
    const res = await api("/api/chat/stream", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text }),
    });
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let buf = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buf += decoder.decode(value, { stream: true });
      const lines = buf.split("\n");
      buf = lines.pop();
      for (const line of lines) {
        if (!line.trim()) continue;
        const ev = JSON.parse(line);
        if (ev.type === "token") hers.textContent += ev.text + " ";
        else if (ev.type === "think") {
          const t = document.createElement("div");
          t.className = "think";
          t.textContent = "💭 " + ev.text;
          log.appendChild(t);
        } else if (ev.type === "done" && ev.reply) {
          hers.textContent = "Qumi: " + ev.reply;
        } else if (ev.error) {
          hers.textContent = "Error: " + ev.error;
        }
      }
    }
  } catch (err) {
    hers.textContent = "Could not reach her host: " + err.message;
  }
};

// ---- commands / jobs ----
async function refreshQueues() {
  try {
    const [commands, jobs] = await Promise.all([apiJson("/api/commands"), apiJson("/api/jobs")]);
    const render = (items) => items.length
      ? items.map((i) => `<li>#${i.id} ${esc(i.kind)} → ${esc(i.device || "any")} [${esc(i.status)}] ${esc(i.result || "")}</li>`).join("")
      : "<li>Nothing queued.</li>";
    document.getElementById("commands").innerHTML = render(commands.commands);
    document.getElementById("jobs").innerHTML = render(jobs.jobs);
  } catch (_) { /* not connected yet */ }
}
document.getElementById("command-form").onsubmit = async (e) => {
  e.preventDefault();
  const fd = new FormData(e.target);
  await apiJson("/api/commands", { method: "POST", body: JSON.stringify({
    device: fd.get("device"), kind: fd.get("kind"), payload: fd.get("payload") || "" }) });
  refreshQueues();
};
document.getElementById("job-form").onsubmit = async (e) => {
  e.preventDefault();
  const fd = new FormData(e.target);
  await apiJson("/api/jobs", { method: "POST", body: JSON.stringify({
    kind: fd.get("kind"), payload: fd.get("payload") || "" }) });
  refreshQueues();
};

// ---- statistics graph (real samples) ----
async function drawStatsGraph() {
  try {
    const { samples } = await apiJson("/api/stats/history");
    const canvas = document.getElementById("stats-graph");
    const ctx = canvas.getContext("2d");
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (samples.length < 2) {
      ctx.fillText("Graph fills in as statistics are sampled (Connect/refresh).", 8, 20);
    } else {
      const series = [
        ["shared_bytes", "#5db9f5"], ["train_bytes", "#ff8f4d"], ["jobs_done", "#7dd87d"],
      ];
      for (const [key, color] of series) {
        const max = Math.max(...samples.map((s) => s[key]), 1);
        ctx.strokeStyle = color;
        ctx.beginPath();
        samples.forEach((s, i) => {
          const x = 8 + (canvas.width - 16) * i / (samples.length - 1);
          const y = canvas.height - 12 - (canvas.height - 32) * s[key] / max;
          i ? ctx.lineTo(x, y) : ctx.moveTo(x, y);
        });
        ctx.stroke();
        ctx.fillStyle = color;
        ctx.fillText(key, 8, 14 + 14 * series.findIndex(([k]) => k === key));
      }
    }
    const svg = await (await api("/api/stats.svg")).text();
    document.getElementById("stats-svg").innerHTML = svg;
  } catch (_) { /* not connected yet */ }
}

// ---- settings: qq endpoint, tools, env, webtek, stream consent ----
document.getElementById("save-qq").onclick = async () => {
  await apiJson("/api/settings/qq", { method: "POST",
    body: JSON.stringify({ qq_endpoint: document.getElementById("qq-endpoint").value }) });
  refreshExtras();
};
document.getElementById("save-webtek").onclick = async () => {
  await apiJson("/api/settings/webtek", { method: "POST",
    body: JSON.stringify({ webtek_url: document.getElementById("webtek-url").value }) });
  refreshExtras();
};
document.getElementById("env-enabled").onchange = async (e) => {
  await apiJson("/api/settings/env", { method: "POST",
    body: JSON.stringify({ enabled: e.target.checked }) });
};
document.getElementById("env-install").onclick = async () => {
  const out = document.getElementById("env-plan-out");
  const plan = await apiJson("/api/env/plan?distro=alpine&arch=aarch64&version=3.22.2");
  if (!confirm("Download + verify + install from:\n" + plan.url)) return;
  out.textContent = "downloading + verifying checksum…";
  try {
    const r = await apiJson("/api/env/install", { method: "POST", body: JSON.stringify({
      distro: "alpine", arch: "aarch64", version: "3.22.2", confirm: true }) });
    out.textContent = JSON.stringify(r, null, 2);
  } catch (err) { out.textContent = err.message; }
};
document.getElementById("stream-consent").onchange = async (e) => {
  await apiJson("/api/settings/stream-consent", { method: "POST",
    body: JSON.stringify({ enabled: e.target.checked }) });
};
let streamAbort = null;
document.getElementById("stream-start").onclick = async () => {
  const platform = document.getElementById("stream-platform").value;
  await apiJson("/api/stream/start", { method: "POST",
    body: JSON.stringify({ platform, consent: true }) });
  // Fetch MJPEG with the token header, parse JPEG frames, show latest.
  streamAbort = new AbortController();
  const res = await api("/api/stream/screen", { signal: streamAbort.signal });
  const reader = res.body.getReader();
  const img = document.getElementById("stream-view");
  let buf = new Uint8Array(0);
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    const merged = new Uint8Array(buf.length + value.length);
    merged.set(buf); merged.set(value, buf.length);
    buf = merged;
    // Find last complete JPEG (FFD8..FFD9) in buffer.
    let start = -1, end = -1;
    for (let i = 0; i + 1 < buf.length; i++) {
      if (buf[i] === 0xff && buf[i + 1] === 0xd8) start = i;
      if (buf[i] === 0xff && buf[i + 1] === 0xd9 && start >= 0) end = i + 2;
    }
    if (start >= 0 && end > start) {
      const frame = buf.slice(start, end);
      const old = img.src;
      img.src = URL.createObjectURL(new Blob([frame], { type: "image/jpeg" }));
      if (old.startsWith("blob:")) URL.revokeObjectURL(old);
      buf = buf.slice(end);
    }
    if (buf.length > 4 * 1024 * 1024) buf = buf.slice(buf.length - 1024 * 1024);
  }
};
document.getElementById("stream-stop").onclick = async () => {
  if (streamAbort) streamAbort.abort();
  await apiJson("/api/stream/stop", { method: "POST", body: "{}" });
};

// ---- training management ----
document.getElementById("train-forward").onclick = async () => {
  const el = document.getElementById("train-status");
  el.textContent = "training on her host… (qq caps apply)";
  try {
    el.textContent = JSON.stringify(await apiJson("/api/train/forward", { method: "POST", body: "{}" }), null, 2);
  } catch (err) { el.textContent = err.message; }
  refresh();
};
document.getElementById("train-cancel").onclick = async () => {
  document.getElementById("train-status").textContent =
    JSON.stringify(await apiJson("/api/train/cancel", { method: "POST", body: "{}" }));
};

// ---- models (sideloaded GGUF list + path fit check) ----
function modelLine(m) {
  const a = m.assessment || {};
  const g = m.gguf;
  const facts = g
    ? `GGUF v${g.version} · ${esc(g.architecture || "?")} · ${g.tensor_count} tensors · ${g.total_params} params` +
      (g.context_length ? ` · ctx ${g.context_length}` : "") +
      (g.vocab_size ? ` · vocab ${g.vocab_size}` : "")
    : esc(m.gguf_error || "no header facts");
  const qq = a.qq_runnable === null || a.qq_runnable === undefined
    ? "qq runnability unknown"
    : a.qq_runnable ? "qq can run it (tiny llama)" : "qq cannot run it: " + esc((a.qq_reasons || []).join("; "));
  return `<li><strong>${esc(m.name)}</strong> (${esc(m.file)}, ${m.bytes} B` +
    `${m.manifest_present ? "" : ", no manifest"}${m.compressed ? ", compressed" : ""}` +
    `${m.file_present ? "" : ", FILE MISSING"})<br>${facts}<br>` +
    `Fit: <strong>${esc(a.fit || "Unknown")}</strong> (est. ${a.estimated_bytes} B` +
    `${a.budget_bytes ? " vs RAM budget " + a.budget_bytes + " B" : ""}) · ${qq}</li>`;
}
async function refreshModels() {
  try {
    const r = await apiJson("/api/models");
    document.getElementById("models-dir").textContent =
      "Models folder: " + r.models_dir + (r.models_dir_exists ? "" : " (does not exist yet)") +
      " · RAM: " + (r.ram.budget_bytes ? r.ram.budget_bytes + " B budget" : "unknown") +
      " (" + r.ram.source + ")";
    document.getElementById("models").innerHTML = r.models.length
      ? r.models.map(modelLine).join("")
      : "<li>No sideloaded models yet — qq model add &lt;file.gguf&gt;, or drop a .gguf in the models folder.</li>";
  } catch (_) { /* not connected yet */ }
}
document.getElementById("model-check-form").onsubmit = async (e) => {
  e.preventDefault();
  const fd = new FormData(e.target);
  const out = document.getElementById("model-check-out");
  const body = { path: fd.get("path") };
  const gib = parseFloat(fd.get("ram_gib"));
  if (gib > 0) body.ram_bytes = Math.round(gib * 1024 * 1024 * 1024);
  try {
    const r = await apiJson("/api/models/check", { method: "POST", body: JSON.stringify(body) });
    const g = r.gguf, a = r.assessment;
    out.textContent =
      `${r.path} (${r.file_bytes} B)\n` +
      `GGUF v${g.version} · ${g.architecture || "?"}${g.name ? " · " + g.name : ""} · ${g.tensor_count} tensors · ${g.total_params} params\n` +
      `ctx ${g.context_length ?? "?"} · dim ${g.embedding_length ?? "?"} · layers ${g.block_count ?? "?"} · vocab ${g.vocab_size ?? "?"}\n` +
      `types: ${g.tensor_types.map((t) => t.type + "×" + t.tensors).join(", ")}\n` +
      `Fit: ${a.fit} (est. ${a.estimated_bytes} B vs RAM budget ${a.budget_bytes ?? "unknown"} B)\n` +
      a.reasons.map((x) => "- " + x).join("\n") + "\n" +
      (a.qq_runnable ? "qq can run it (tiny llama)." : "qq cannot run it: " + (a.qq_reasons || []).join("; "));
  } catch (err) {
    out.textContent = "Check failed: " + err.message;
  }
};

async function refreshExtras() {
  try {
    const [settings, tools, health, webtek, inbox, tstatus] = await Promise.all([
      apiJson("/api/settings"), apiJson("/api/tools"), apiJson("/api/qq/health"),
      apiJson("/api/webtek/status"), apiJson("/api/train/inbox"),
      apiJson("/api/train/status").catch((e) => ({ error: e.message })),
    ]);
    document.getElementById("qq-endpoint").value = settings.qq_endpoint || "";
    document.getElementById("webtek-url").value = settings.webtek_url || "";
    document.getElementById("env-enabled").checked = !!settings.env_installer_enabled;
    document.getElementById("stream-consent").checked = !!settings.stream_consent_enabled;
    document.getElementById("qq-health").textContent =
      health.reachable ? "qq host reachable ✓" : "qq host not reachable (" + (health.error || health.qq_status) + ")";
    document.getElementById("tools-list").innerHTML = tools.tools.map((t) =>
      `<li>${esc(t.name)}: ${t.found ? "✓" : "✗"} ${esc(t.resolved)} ${esc(t.version)}</li>`).join("");
    document.getElementById("webtek-status").textContent = JSON.stringify(webtek, null, 2);
    document.getElementById("train-status").textContent =
      "inbox: " + inbox.bytes + " bytes, " + inbox.lines + " lines\nqq train: " + JSON.stringify(tstatus);
  } catch (_) { /* not connected yet */ }
  refreshQueues();
  drawStatsGraph();
  refreshModels();
}
const _refresh = refresh;
refresh = async () => { await _refresh(); await refreshExtras(); };
if (tokenInput.value) refreshExtras();

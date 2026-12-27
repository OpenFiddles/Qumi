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

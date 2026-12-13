const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const TAG = /\{\/?[^{}\s]+\/?\}/g;
let rows = [];

const status = (t) => { $("status").textContent = t; };

// Source text with tags as chips; DOM nodes only, never innerHTML.
function sourceCell(text) {
  const td = document.createElement("td");
  for (const part of text.split(/(\{\/?[^{}\s]+\/?\})/)) {
    if (!part) continue;
    if (/^\{\/?[^{}\s]+\/?\}$/.test(part)) {
      const s = document.createElement("span");
      s.className = "tag";
      s.textContent = part;
      td.append(s);
    } else td.append(part);
  }
  return td;
}

function render(r, tr) {
  tr.replaceChildren();
  tr.dataset.id = r.id;
  tr.className = r.locked ? "locked" : "";
  const id = document.createElement("td");
  id.className = "id";
  id.textContent = r.id;
  const tgt = document.createElement("td");
  tgt.className = "tgt";
  const ta = document.createElement("textarea");
  ta.value = r.target;
  ta.readOnly = r.locked;
  ta.setAttribute("aria-label", "Target " + r.id);
  ta.dataset.saved = r.target;
  ta.addEventListener("focus", () => {
    document.querySelector("tr.current")?.classList.remove("current");
    tr.classList.add("current");
    currentId = r.id;
    showPanels(r.id);
  });
  ta.addEventListener("blur", () => commit(ta, r.id, false));
  tgt.append(ta);
  const st = document.createElement("td");
  st.className = "st s-" + r.state;
  st.textContent = r.state + (r.locked ? " (locked)" : "");
  const pct = document.createElement("td");
  pct.className = "pct";
  pct.textContent = r.match_pct == null ? "" : r.match_pct + "%";
  tr.append(id, sourceCell(r.source), tgt, st, pct);
}

let matches = [];
let currentId = null;

const el = (tag, text, cls) => {
  const e = document.createElement(tag);
  if (text != null) e.textContent = text;
  if (cls) e.className = cls;
  return e;
};

async function showPanels(id) {
  matches = [];
  let p;
  try { p = await invoke("panels", { id }); } catch (e) { status(String(e)); return; }
  if (id !== currentId) return;
  matches = p.matches;
  $("tm").replaceChildren(...p.matches.map((m, k) => {
    const li = el("li");
    li.append(el("span", m.score + "% ", "score"), el("kbd", "Ctrl+" + (k + 1)), " ");
    const src = el("div");
    for (const d of m.diff) src.append(el("span", d.text, d.kind === "added" ? "add" : d.kind === "removed" ? "del" : ""), " ");
    li.append(src, el("div", m.target));
    return li;
  }));
  $("terms").replaceChildren(...p.terms.map((t) => {
    const li = el("li", t.source + " = " + t.targets.join(", "), t.forbidden ? "bad" : "");
    if (t.forbidden_targets.length) li.append(el("span", " (not: " + t.forbidden_targets.join(", ") + ")", "bad"));
    return li;
  }));
  $("qa").replaceChildren(...p.issues.map((q) =>
    el("li", q.message + (q.suggestion ? " Suggestion: " + q.suggestion : ""), q.severity)));
}

const rowEl = (id) => document.querySelector(`tr[data-id="${CSS.escape(id)}"]`);

function update(r) {
  const i = rows.findIndex((x) => x.id === r.id);
  if (i >= 0) rows[i] = r;
  const tr = rowEl(r.id);
  if (tr) render(r, tr);
}

let pending = Promise.resolve(true);

// The one write path. Marks the text as written first, so the blur fired when the row
// re-renders does not write it again (as a draft over a confirm).
function commit(ta, id, confirm) {
  if (!confirm && ta.value === ta.dataset.saved) return pending;
  ta.dataset.saved = ta.value;
  const text = ta.value;
  pending = pending.then(async () => {
    try {
      update(await invoke("set_target", { id, text, confirm }));
      if (id === currentId) showPanels(id);
      return true;
    } catch (e) {
      status(String(e));
      return false;
    }
  });
  return pending;
}

function focusRow(i) {
  const r = rows[i];
  if (!r) return;
  const ta = rowEl(r.id)?.querySelector("textarea");
  ta?.focus();
  ta?.scrollIntoView({ block: "nearest" });
}

function showProjects(on) {
  $("projects").hidden = !on;
  $("work").hidden = on;
  if (on) loadRecent();
}

async function loadRecent(list) {
  try { list = list || await invoke("recent_list"); } catch (e) { status(String(e)); return; }
  $("norecent").hidden = list.length > 0;
  $("recent").replaceChildren(...list.map((r) => {
    const tr = el("tr");
    const name = el("td", r.path + (r.missing ? " (file not found)" : ""), r.missing ? "gone" : "");
    const prog = Object.entries(r.progress).map(([k, n]) => n + " " + k).join(", ");
    const act = el("td");
    const o = el("button", "Open");
    o.disabled = r.missing;
    o.addEventListener("click", () => open(r.path));
    const x = el("button", "Remove");
    x.addEventListener("click", async () => {
      try { loadRecent(await invoke("recent_remove", { path: r.path })); } catch (e) { status(String(e)); }
    });
    act.append(o, " ", x);
    tr.append(name, el("td", r.format), el("td", prog), act);
    return tr;
  }));
}

async function open(path) {
  if (!path) return;
  $("path").value = path;
  status("Opening " + path + " ...");
  try {
    rows = await invoke("open", { path });
    const body = $("rows");
    body.replaceChildren();
    for (const r of rows) {
      const tr = document.createElement("tr");
      render(r, tr);
      body.append(tr);
    }
    showProjects(false);
    // Privacy line in the title bar (architecture 8).
    invoke("privacy").then((p) =>
      window.__TAURI__.window.getCurrentWindow().setTitle("Twofold - " + path.split(/[\\/]/).pop() + " - " + p)
    ).catch((e) => status(String(e)));
    status(path + ": " + rows.length + " segments");
    showDrafts();
    focusRow(rows.findIndex((r) => !r.locked && r.state !== "confirmed"));
  } catch (e) {
    status(String(e));
  }
}

async function save() {
  const ta = document.activeElement;
  if (ta?.tagName === "TEXTAREA") await commit(ta, ta.closest("tr").dataset.id, false);
  await pending;
  try { status(await invoke("save")); } catch (e) { status(String(e)); }
}

document.addEventListener("keydown", async (e) => {
  const ta = document.activeElement?.tagName === "TEXTAREA" ? document.activeElement : null;
  const id = ta?.closest("tr")?.dataset.id;
  const i = rows.findIndex((r) => r.id === id);
  if (e.ctrlKey && e.key === "s") { e.preventDefault(); save(); return; }
  if (e.ctrlKey && e.shiftKey && (e.key === "Z" || e.key === "z")) {
    e.preventDefault();
    try {
      const rs = await invoke("undo");
      rs.forEach(update);
      if (rs.length) { focusRow(rows.findIndex((x) => x.id === rs[0].id)); showDrafts(); } else status("Nothing to undo");
    } catch (err) { status(String(err)); }
    return;
  }
  if (e.key === "F8" && ta && i >= 0) {
    e.preventDefault();
    await commit(ta, id, false);
    const next = await invoke("next_issue", { id }).catch((err) => status(String(err)));
    if (next) focusRow(rows.findIndex((r) => r.id === next)); else if (next === null) status("No QA issues");
    return;
  }
  if (!ta || i < 0 || rows[i].locked) return;
  if (e.ctrlKey && e.key >= "1" && e.key <= "5") {
    e.preventDefault();
    const m = matches[Number(e.key) - 1];
    if (m) ta.value = m.target;
    return;
  }
  if (e.ctrlKey && e.key === "Enter") {
    e.preventDefault();
    if (await commit(ta, id, true)) {
      const next = rows.findIndex((r, j) => j > i && !r.locked && r.state !== "confirmed");
      focusRow(next >= 0 ? next : i);
    }
  } else if (e.ctrlKey && e.key === "Insert") {
    e.preventDefault();
    ta.value = rows[i].source;
  } else if (e.ctrlKey && (e.key === "t" || e.key === "T")) {
    // Insert the first source tag the target does not have yet, at the cursor.
    e.preventDefault();
    const have = ta.value.match(TAG) || [];
    const tag = (rows[i].source.match(TAG) || []).find((t) => {
      const k = have.indexOf(t);
      if (k >= 0) { have.splice(k, 1); return false; }
      return true;
    });
    if (tag) ta.setRangeText(tag, ta.selectionStart, ta.selectionEnd, "end");
  }
});

// Agent panel: estimate first, then run; drafts are accepted or rejected by the human.
async function showDrafts() {
  let ds;
  try { ds = await invoke("agent_drafts"); } catch { return; }
  $("drafts").replaceChildren(...ds.map((r) => {
    const li = el("li"), lab = el("label"), cb = el("input");
    cb.type = "checkbox";
    cb.value = r.id;
    lab.append(cb, el("span", r.id + ": " + r.target));
    li.append(lab);
    return li;
  }));
}

async function decide(cmd, all) {
  const ids = [...$("drafts").querySelectorAll("input")].filter((c) => all || c.checked).map((c) => c.value);
  if (!ids.length) return;
  try {
    const rs = await invoke(cmd, cmd === "accept" ? { ids, confirm: true } : { ids });
    rs.forEach(update);
    status((cmd === "accept" ? "Accepted " : "Rejected ") + rs.length + " draft(s)");
  } catch (e) { status(String(e)); }
  showDrafts();
}

$("estimate").addEventListener("click", async () => {
  try {
    const e = await invoke("agent_estimate");
    $("agent").textContent = e.segments + " segment(s) to " + e.provider + " (" +
      (e.sends_text_out ? "text leaves this machine" : "local") + "), about " + e.chars +
      " characters / " + e.tokens + " tokens; " + e.from_memory + " from memory.";
    $("run").hidden = false;
  } catch (e) { $("agent").textContent = String(e); }
});
$("run").addEventListener("click", async () => {
  $("run").hidden = true;
  $("agent").textContent = "Running...";
  // The session is busy until the run ends: block the editor instead of freezing on it.
  $("work").inert = $("open").inert = true;
  try {
    const rs = await invoke("agent_run");
    rs.forEach(update);
    $("agent").textContent = rs.length + " draft(s) written.";
  } catch (e) { $("agent").textContent = String(e); }
  $("work").inert = $("open").inert = false;
  showDrafts();
});
$("accept").addEventListener("click", () => decide("accept", false));
$("acceptAll").addEventListener("click", () => decide("accept", true));
$("reject").addEventListener("click", () => decide("reject", false));
window.__TAURI__.event.listen("agent-progress", (e) => {
  $("agent").textContent = "Running... " + e.payload[0] + " / " + e.payload[1];
});

$("open").addEventListener("submit", (e) => { e.preventDefault(); open($("path").value.trim()); });
$("save").addEventListener("click", save);
$("showProjects").addEventListener("click", () => showProjects($("projects").hidden));
window.__TAURI__.webview.getCurrentWebview().onDragDropEvent((e) => {
  // Busy during an agent run: open would wait on the session.
  if (e.payload.type === "drop" && e.payload.paths.length && !$("work").inert) open(e.payload.paths[0]);
});
invoke("start_path").then((p) => (p ? open(p) : showProjects(true)));

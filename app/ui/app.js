const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

// Text with {id} / {/id} / {id/} tags shown as tag chips; built with DOM nodes, never innerHTML.
function cell(text) {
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

async function open(path) {
  if (!path) return;
  $("path").value = path;
  $("status").textContent = "Opening " + path + " ...";
  try {
    const rows = await invoke("load_segments", { path });
    const body = $("rows");
    body.replaceChildren();
    for (const r of rows) {
      const tr = document.createElement("tr");
      if (r.locked) tr.className = "locked";
      const id = document.createElement("td");
      id.className = "id";
      id.textContent = r.id;
      const st = document.createElement("td");
      st.className = "st s-" + r.state;
      st.textContent = r.state + (r.locked ? " (locked)" : "");
      const pct = document.createElement("td");
      pct.className = "pct";
      pct.textContent = r.match_pct == null ? "" : r.match_pct + "%";
      tr.append(id, cell(r.source), cell(r.target), st, pct);
      body.append(tr);
    }
    $("status").textContent = path + ": " + rows.length + " segments (read-only)";
  } catch (e) {
    $("status").textContent = String(e);
  }
}

$("open").addEventListener("submit", (e) => { e.preventDefault(); open($("path").value.trim()); });
window.__TAURI__.webview.getCurrentWebview().onDragDropEvent((e) => {
  if (e.payload.type === "drop" && e.payload.paths.length) open(e.payload.paths[0]);
});
invoke("start_path").then(open);

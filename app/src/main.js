// Picker window: shows what the menu DLL sent (picker://open), offers options (S03), runs the chosen conversion
// and shows progress per file (S04).
import "../../replica/design/tokens.css";
import "../../replica/design/components.css";
import "./app.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { mount } from "../../replica/design/picker.js";

const $ = (id) => document.getElementById(id);
const picker = $("picker");
const search = $("search");
const list = $("choices");
let state = "idle"; // idle | choosing | options | working | done | failed
let current = null; // last picker://open payload

const hide = () => { state = "idle"; invoke("picker_hide"); };

/** Lets the native window hug the content (the CSS caps it at the picker max height). */
function fit() {
  requestAnimationFrame(() => invoke("picker_fit", { height: picker.getBoundingClientRect().height }));
}

function el(tag, attrs = {}, text) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  if (text !== undefined) node.textContent = text; // file and preset names are untrusted: never innerHTML
  return node;
}

// Which options make sense for a target (the backend ignores the rest anyway).
const QUALITY = new Set(["JPG", "WebP", "AVIF", "MP4", "MOV", "M4V", "MKV", "3GP", "WebM", "MP3", "PDF", "MergePDF"]);
const SIZE = new Set(["JPG", "PNG", "WebP", "AVIF", "GIF", "TIFF", "BMP", "ICO", "PDF", "MergePDF",
  "MP4", "MOV", "MKV", "WebM", "AVI", "WMV", "M4V", "FLV", "MPEG", "3GP"]);
const hasOptions = (id) => QUALITY.has(id) || SIZE.has(id);

function render(choices) {
  let n = 0;
  list.replaceChildren(...choices.groups.map((g) => {
    const labelId = `g${n++}`;
    const grid = el("div", { class: "group__grid" });
    for (const c of g.items) {
      const fav = choices.favorites.includes(c.id);
      const tile = el("div", {
        class: "tile", role: "option", id: `t${n++}`, "aria-selected": "false",
        "data-id": c.id, "data-label": c.label, "data-hint": c.hint,
        "aria-label": [c.label, c.hint, fav && "Favorit"].filter(Boolean).join(", "),
      });
      if (fav) tile.append(el("span", { class: "tile__fav", "aria-hidden": "true" }));
      tile.append(el("span", { class: "tile__name" }, c.label), el("span", { class: "tile__hint" }, c.hint || " "));
      if (hasOptions(c.id)) {
        const gear = el("button", { class: "tile__gear", type: "button", tabindex: "-1", "aria-label": `Optionen für ${c.label}` });
        gear.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/></svg>';
        tile.append(gear);
      }
      grid.append(tile);
    }
    const group = el("div", { role: "group", "aria-labelledby": labelId });
    group.append(el("p", { class: "group__label", id: labelId }, g.label), grid);
    return group;
  }));
}

// ---------- S03 options ----------
let optionsFor = null; // { id, label }
let qualityTouched = false;

function showChoose(show) {
  $("search-box").hidden = !show;
  list.hidden = !show;
  $("panel").hidden = show;
}

function openOptions(id) {
  const tile = list.querySelector(`[data-id="${CSS.escape(id)}"]`);
  optionsFor = { id, label: tile?.dataset.label ?? id };
  state = "options";
  qualityTouched = false;
  $("panel-title").textContent = `Optionen für ${optionsFor.label}`;
  $("row-quality").hidden = !QUALITY.has(id);
  $("row-size").hidden = !SIZE.has(id);
  $("quality").value = "80";
  $("quality-label").textContent = "Qualität: Standard";
  $("size").value = "";
  $("fav").checked = current.favorites.includes(id);
  $("as-preset").checked = false;
  $("row-name").hidden = true;
  $("preset-name").value = "";
  $("panel-error").hidden = true;
  showChoose(false);
  (QUALITY.has(id) ? $("quality") : SIZE.has(id) ? $("size") : $("fav")).focus();
  fit();
}

function closeOptions() {
  state = "choosing";
  showChoose(true);
  search.focus();
  fit();
}

function panelParams() {
  const params = {};
  if (qualityTouched && !$("row-quality").hidden) params.quality = Number($("quality").value);
  if ($("size").value && !$("row-size").hidden) params.scalePct = Number($("size").value);
  return params;
}

$("quality").addEventListener("input", () => {
  qualityTouched = true;
  $("quality-label").textContent = `Qualität: ${$("quality").value}`;
});
$("as-preset").addEventListener("change", () => {
  $("row-name").hidden = !$("as-preset").checked;
  if ($("as-preset").checked) $("preset-name").focus();
  fit();
});
$("fav").addEventListener("change", async () => {
  current.favorites = await invoke("favorite_toggle", { choice: optionsFor.id });
});
$("back").addEventListener("click", closeOptions);
$("go").addEventListener("click", async () => {
  const params = panelParams();
  if ($("as-preset").checked) {
    try {
      await invoke("preset_save", { name: $("preset-name").value, target: optionsFor.id, params, inputExts: current.exts });
    } catch (e) {
      $("panel-error").textContent = String(e);
      $("panel-error").hidden = false;
      $("preset-name").setAttribute("aria-invalid", "true");
      $("preset-name").focus();
      fit();
      return;
    }
  }
  start(optionsFor.id, params);
});
$("panel").addEventListener("keydown", (e) => {
  if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeOptions(); }
});

// ---------- S04 progress ----------
let rows = []; // { li, st, bar, state, name }
let total = 0;
let outputs = [];
let autoHide = null;

async function start(choice, params) {
  state = "working";
  showChoose(true);
  $("choose").hidden = true;
  $("work").hidden = false;
  $("error").hidden = true;
  $("rows").replaceChildren();
  $("summary").textContent = "Wird konvertiert …";
  $("cancel").hidden = false;
  $("cancel").disabled = false;
  $("close").hidden = true;
  $("log").hidden = true;
  $("reveal").hidden = true;
  fit();
  try {
    await invoke("convert", { choice, params: Object.keys(params).length ? params : null });
  } catch (e) {
    fail(String(e));
  }
}

function fail(message) {
  state = "failed";
  $("summary").textContent = "Das hat nicht geklappt";
  $("error").textContent = message;
  $("error").hidden = false;
  finishButtons(true);
}

function finishButtons(problem) {
  $("cancel").hidden = true;
  $("close").hidden = false;
  $("log").hidden = !problem;
  $("reveal").hidden = outputs.length === 0;
  $("close").focus();
  fit();
}

const STATE_TEXT = { done: "fertig", skipped: "übersprungen", failed: "Fehler", cancelled: "abgebrochen" };

function summary() {
  const n = (s) => rows.filter((r) => r.state === s).length;
  const finished = rows.filter((r) => r.state !== "running" && r.state !== "queued").length;
  return state === "working" ? `${finished} von ${total} fertig` : [
    n("done") && `${n("done")} fertig`, n("skipped") && `${n("skipped")} übersprungen`,
    n("failed") && `${n("failed")} mit Fehler`, n("cancelled") && `${n("cancelled")} abgebrochen`,
  ].filter(Boolean).join(", ");
}

const api = mount(picker, {
  onChoose: (id, { options }) => {
    if (options && hasOptions(id)) openOptions(id);
    else start(id, {});
  },
  onClose: hide,
});

listen("picker://open", ({ payload }) => {
  clearTimeout(autoHide);
  current = payload;
  state = "choosing";
  hadFocus = false; // only a real focus event counts (a hidden WebView can still report hasFocus() = true)
  picker.classList.toggle("picker--still", !payload.animations);
  $("title").textContent = payload.title;
  $("meta").textContent = payload.meta;
  $("choose").hidden = false;
  $("work").hidden = true;
  showChoose(true);
  search.value = "";
  render(payload);
  api.filter();
  search.focus();
  fit();
});

listen("job://start", ({ payload }) => {
  total = payload.rows.length;
  outputs = [];
  rows = payload.rows.map((name, i) => {
    const li = el("li", { class: "prow" });
    const label = el("span", { class: "prow__name", id: `row${i}`, title: name }, name);
    const st = el("span", { class: "prow__state" }, "wartet");
    const bar = el("progress", { max: "1", "aria-labelledby": `row${i}` }); // no value = waiting (indeterminate)
    li.append(label, st, bar);
    return { li, st, bar, state: "queued", name };
  });
  $("rows").replaceChildren(...rows.map((r) => r.li));
  $("summary").textContent = summary();
  fit();
});

listen("job://row", ({ payload: { index, state: s, p, message } }) => {
  const r = rows[index];
  if (!r) return;
  r.state = s;
  r.li.className = `prow ${s === "done" ? "prow--done" : s === "failed" ? "prow--failed" : ""}`;
  if (s === "running") {
    r.bar.value = p;
    r.st.textContent = `${Math.round(p * 100)} %`;
    if (p === 0) r.li.scrollIntoView({ block: "nearest" });
  } else {
    r.bar.value = s === "cancelled" ? 0 : 1;
    r.st.textContent = s === "skipped" && message ? message : STATE_TEXT[s] ?? s;
    if (message) r.li.title = message;
  }
  $("summary").textContent = summary();
});

listen("job://done", ({ payload }) => {
  outputs = payload.outputs;
  const problem = payload.failed > 0;
  state = problem ? "failed" : "done";
  $("summary").textContent = summary() || "Nichts zu tun";
  if (problem) {
    const first = rows.find((r) => r.state === "failed");
    $("error").textContent = first.li.title; // already "name: reason" (jobs::convert_one)
    $("error").hidden = false;
  }
  finishButtons(problem);
  // Success closes itself like a menu (after time to click "Im Ordner zeigen"); problems stay until read.
  if (!problem && payload.cancelled === 0) autoHide = setTimeout(() => { if (state === "done") hide(); }, 4000);
});
// Pointing at or tabbing into the finished window keeps it open.
for (const ev of ["pointerenter", "focusin"]) picker.addEventListener(ev, () => { if (state === "done") clearTimeout(autoHide); });

$("cancel").addEventListener("click", () => {
  $("cancel").disabled = true;
  $("summary").textContent = "Wird abgebrochen …";
  invoke("job_cancel");
});
$("log").addEventListener("click", () => invoke("log_open"));
$("reveal").addEventListener("click", () => { if (outputs[0]) invoke("reveal", { path: outputs[0] }); hide(); });
$("close").addEventListener("click", hide);
$("open-settings").addEventListener("click", () => { state = "idle"; invoke("settings_open"); });
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !["choosing", "options"].includes(state)) hide();
});
// Like a menu: clicking elsewhere closes the picker while choosing; a running job keeps going in the background.
// Only after it really had focus: if Windows refuses the foreground, the picker must stay visible to be clicked,
// not flash and vanish.
let hadFocus = false;
window.addEventListener("focus", () => { hadFocus = true; });
window.addEventListener("blur", () => { if (["choosing", "options"].includes(state) && hadFocus) hide(); });

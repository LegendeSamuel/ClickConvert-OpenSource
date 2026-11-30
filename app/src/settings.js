// Settings window (S09/S10): presets, favourites, recent list, aurora motion, log folder.
import "../../replica/design/tokens.css";
import "../../replica/design/components.css";
import "./settings.css";
import { invoke } from "@tauri-apps/api/core";

const $ = (id) => document.getElementById(id);

function el(tag, attrs = {}, text) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  if (text !== undefined) node.textContent = text; // preset names are user input: never innerHTML
  return node;
}

function say(text) {
  $("status").textContent = text;
}

function row(label, detail, button, onClick) {
  const li = el("li");
  const text = el("div");
  text.append(el("span", { class: "list__name" }, label), el("span", { class: "list__detail" }, detail));
  const b = el("button", { class: "btn", type: "button", "aria-label": `${button}: ${label}` }, button);
  b.addEventListener("click", onClick);
  li.append(text, b);
  return li;
}

async function load() {
  const [settings, presets] = await Promise.all([invoke("settings_get"), invoke("presets_list")]);
  const names = new Map([["MergePDF", "Eine PDF aus mehreren Bildern"], ["Extract", "Entpacken"],
    ...presets.map((p) => [`preset:${p.id}`, p.name])]);
  const describe = (p) => [p.target, p.params.quality && `Qualität ${p.params.quality}`, p.params.scalePct && `${p.params.scalePct} %`,
    `für ${p.inputExts.join(", ")}`].filter(Boolean).join(" · ");

  $("presets").replaceChildren(...presets.map((p) => row(p.name, describe(p), "Löschen", async () => {
    await invoke("preset_delete", { id: p.id });
    say(`Preset „${p.name}“ gelöscht`);
    load();
  })));
  $("presets-empty").hidden = presets.length > 0;

  $("favorites").replaceChildren(...settings.favorites.map((f) => row(names.get(f) ?? f, f.startsWith("preset:") ? "Preset" : "Format", "Entfernen", async () => {
    await invoke("favorite_toggle", { choice: f });
    say("Favorit entfernt");
    load();
  })));
  $("favorites-empty").hidden = settings.favorites.length > 0;

  $("recent").textContent = settings.recent.length ? settings.recent.map((r) => names.get(r) ?? r).join(", ") : "Leer.";
  $("recent-clear").disabled = settings.recent.length === 0;
  $("animations").checked = settings.animations;
}

$("recent-clear").addEventListener("click", async () => { await invoke("recent_clear"); say("Liste geleert"); load(); });
$("animations").addEventListener("change", async (e) => {
  await invoke("animations_set", { on: e.target.checked });
  say(e.target.checked ? "Aurora bewegt sich" : "Aurora steht still");
});
$("log").addEventListener("click", () => invoke("log_open"));
// Re-read when the window comes back (presets may have been added in the picker meanwhile).
window.addEventListener("focus", load);
load().catch((e) => say(`Konnte Einstellungen nicht laden: ${e}`));

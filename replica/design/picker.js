// Picker behaviour: type-to-filter + spatial arrow keys over format tiles, focus stays in the search field
// (combobox + aria-activedescendant). Pure helpers are exported for picker.test.mjs; mount() wires the DOM.

/** Matches a choice by id, label or hint, case-insensitive; empty query matches everything. */
export function matches(choice, query) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [choice.id, choice.label, choice.hint ?? ""].some((s) => s.toLowerCase().includes(q));
}

const TOLERANCE = 1;
const WEIGHT = 2;

/**
 * Next rect in a direction, edge-based: a candidate counts only if its near edge is at or past the current far edge.
 * Candidates overlapping on the perpendicular axis win (smallest gap, then centre offset); otherwise gap + 2 * offset.
 * Returns the index into `rects`, or -1 (caller must then not preventDefault).
 */
export function nearest(cur, rects, dir) {
  const horizontal = dir === "left" || dir === "right";
  const gapOf = (r) =>
    dir === "right" ? r.left - cur.right : dir === "left" ? cur.left - r.right
      : dir === "down" ? r.top - cur.bottom : cur.top - r.bottom;
  const overlap = (r) => (horizontal ? r.top < cur.bottom && r.bottom > cur.top : r.left < cur.right && r.right > cur.left);
  const offset = (r) =>
    horizontal ? Math.abs((r.top + r.bottom) / 2 - (cur.top + cur.bottom) / 2)
      : Math.abs((r.left + r.right) / 2 - (cur.left + cur.right) / 2);

  let best = -1, bestAligned = false, bestScore = Infinity, bestTie = Infinity;
  rects.forEach((r, i) => {
    const gap = gapOf(r);
    if (gap < -TOLERANCE || r === cur) return;
    const aligned = overlap(r);
    const score = aligned ? gap : gap + WEIGHT * offset(r);
    const tie = offset(r);
    const better = aligned && !bestAligned
      || aligned === bestAligned && (score < bestScore || score === bestScore && tie < bestTie);
    if (better) { best = i; bestAligned = aligned; bestScore = score; bestTie = tie; }
  });
  return best;
}

const KEYS = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };

/** Wires one picker root. onChoose(id, {options}) fires on Enter/click; onClose() on Esc. */
export function mount(root, { onChoose = () => {}, onClose = () => {} } = {}) {
  const input = root.querySelector('[role="combobox"]');
  const listbox = root.querySelector('[role="listbox"]');
  const empty = root.querySelector(".choices__empty");
  const tiles = () => [...listbox.querySelectorAll('[role="option"]')].filter((t) => t.checkVisibility());

  const setActive = (tile) => {
    listbox.querySelectorAll('[aria-selected="true"]').forEach((t) => t.setAttribute("aria-selected", "false"));
    if (!tile) { input.removeAttribute("aria-activedescendant"); return; }
    tile.setAttribute("aria-selected", "true");
    input.setAttribute("aria-activedescendant", tile.id);
    tile.scrollIntoView({ block: "nearest", inline: "nearest" });
  };
  const active = () => listbox.querySelector('[aria-selected="true"]');

  const filter = () => {
    const q = input.value;
    listbox.querySelectorAll('[role="option"]').forEach((t) => {
      t.hidden = !matches({ id: t.dataset.id, label: t.dataset.label ?? "", hint: t.dataset.hint }, q);
    });
    listbox.querySelectorAll('[role="group"]').forEach((g) => { g.hidden = !g.querySelector('[role="option"]:not([hidden])'); });
    const visible = tiles();
    if (empty) { empty.hidden = visible.length > 0; empty.querySelector("q").textContent = q; }
    if (!visible.includes(active())) setActive(visible[0]);
  };

  const choose = (tile, withOptions) => {
    if (!tile || tile.getAttribute("aria-disabled") === "true") return;
    onChoose(tile.dataset.id, { options: withOptions });
  };

  input.addEventListener("input", filter);
  input.addEventListener("keydown", (e) => {
    if (e.isComposing || e.defaultPrevented) return;
    if (e.key === "Escape") { e.preventDefault(); onClose(); return; }
    if (e.key === "Enter") { e.preventDefault(); choose(active(), e.altKey); return; }
    const dir = KEYS[e.key];
    if (!dir || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    // ←/→ edit the text unless the caret sits at the end of the query
    if ((dir === "left" || dir === "right") && input.value && input.selectionStart !== input.value.length) return;
    const list = tiles();
    const cur = active();
    if (!cur) { if (list[0]) { e.preventDefault(); setActive(list[0]); } return; }
    const rects = list.map((t) => t.getBoundingClientRect());
    const i = nearest(cur.getBoundingClientRect(), rects, dir);
    if (i < 0) return;
    e.preventDefault();
    setActive(list[i]);
  });
  listbox.addEventListener("click", (e) => {
    const gear = e.target.closest(".tile__gear");
    const tile = e.target.closest('[role="option"]');
    if (!tile) return;
    setActive(tile);
    choose(tile, Boolean(gear));
    input.focus();
  });

  filter();
  return { filter, setActive };
}

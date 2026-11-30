// node replica/design/picker.test.mjs
import assert from "node:assert/strict";
import { matches, nearest } from "./picker.js";

const r = (left, top, w = 80, h = 56) => ({ left, top, right: left + w, bottom: top + h });
// 4 x 2 grid, gap 8, plus a lone tile in a second group further down
const grid = [r(0, 0), r(88, 0), r(176, 0), r(264, 0), r(0, 64), r(88, 64), r(176, 64), r(264, 64), r(0, 160)];

assert.equal(nearest(grid[0], grid, "right"), 1);
assert.equal(nearest(grid[1], grid, "down"), 5);
assert.equal(nearest(grid[5], grid, "up"), 1);
assert.equal(nearest(grid[3], grid, "right"), -1, "edge: no candidate, browser keeps native behaviour");
assert.equal(nearest(grid[6], grid, "down"), 8, "no aligned tile below: weighted fallback reaches next group");
assert.equal(nearest(grid[0], grid, "left"), -1);

assert.ok(matches({ id: "PNG", label: "PNG", hint: "verlustfrei" }, "png"));
assert.ok(matches({ id: "MP3", label: "MP3", hint: "nur Ton" }, "ton"));
assert.ok(matches({ id: "JPG", label: "JPG" }, "  "));
assert.ok(!matches({ id: "JPG", label: "JPG", hint: "klein" }, "webp"));

console.log("picker: ok");

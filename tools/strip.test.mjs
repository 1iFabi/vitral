import assert from "node:assert/strict";
import { arrange, restore, settle, START, START_SECOND } from "../src/strip-logic.js";
const W = 2560, dock = [1060, 1500], w = { music: 228, clock: 118, menu: 354 };
const home = arrange(START, w, W, dock);
assert.deepEqual(home, { menu: 2188, clock: 2062, music: 1826 });
assert.deepEqual(arrange(START, { ...w, music: 0 }, W, dock), { menu: 2188, clock: 2062 });
assert.equal(arrange(START, w, 1366, [463, 903]), null); // no room: two rows
assert.deepEqual(settle(START, home, w, W, dock), START);
// music to the left of the dock, near the edge: it snaps
let s = settle(START, { ...home, music: 25 }, w, W, dock);
assert.deepEqual(s, { left: [{ id: "music", gap: 18 }], right: [{ id: "menu", gap: 18 }, { id: "clock", gap: 8 }] });
assert.equal(arrange(s, w, W, dock).music, 18);
// free in the middle of the left side, and it stays there when the clock is moved
s = settle(s, { ...arrange(s, w, W, dock), music: 400 }, w, W, dock);
assert.equal(arrange(s, w, W, dock).music, 400);
// the dock grows over it: it moves away, and comes back after
assert.equal(arrange(s, w, W, [500, 2000])?.music, 264);
assert.equal(arrange(s, w, W, dock).music, 400);
// dropped on the dock: beside it
assert.equal(arrange(settle(START, { ...home, music: 1100 }, w, W, dock), w, W, dock).music, 824);
// dropped on another pill: they change places without overlapping
const swap = arrange(settle(START, { ...home, clock: 2420 }, w, W, dock), w, W, dock);
assert.deepEqual(swap, { clock: 2424, menu: 2062, music: 1826 });
// a hidden pill keeps its side
const quiet = settle(s, arrange(s, { ...w, music: 0 }, W, dock), { ...w, music: 0 }, W, dock);
assert.deepEqual(quiet.left.map((p) => p.id), ["music"]);
assert.equal(restore("{broken"), START);
assert.equal(restore(null), START);
assert.equal(restore('{"left":[],"right":[{"id":"menu","gap":18}]}'), START);
assert.deepEqual(restore(JSON.stringify(s)), s);
// a laptop at 125 % as the second screen: music on the left, clock and two tray icons on the right
assert.deepEqual(arrange(START_SECOND, { music: 228, clock: 118, menu: 78 }, 1536, [447, 1089]), { music: 18, clock: 1400, menu: 1314 });
assert.deepEqual(arrange(START_SECOND, { music: 0, clock: 118, menu: 0 }, 1536, [447, 1089]), { clock: 1400 });
assert.equal(restore(null, START_SECOND), START_SECOND);
console.log("strip ok");

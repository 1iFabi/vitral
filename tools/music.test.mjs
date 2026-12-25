import assert from "node:assert/strict";
import { coverColor } from "../src/cover-color.js";
import { lineAt, parseLrc } from "../src/lyrics.js";
const px = (...list) => list.flatMap(([n, r, g, b]) => Array(n).fill([r, g, b, 255]).flat());
assert.equal(coverColor(px([100, 20, 20, 20], [50, 128, 130, 128])), "#808080"); // black and white: a grey palette
assert.equal(coverColor(px([100, 14, 20, 46])), "#0e142e"); // dark, but blue
assert.equal(coverColor(px([90, 10, 10, 10], [10, 200, 30, 30])), "#c81e1e");
assert.equal(coverColor(px([40, 30, 60, 220], [10, 220, 200, 30])), "#1e3cdc");
const l = parseLrc("[ar:Someone]\n[00:10.50] one\n[01:02.00][00:20.00] again\n[00:30.00]\n");
assert.deepEqual(l.map((x) => [x.at, x.words]), [[10.5, "one"], [20, "again"], [30, ""], [62, "again"]]);
assert.deepEqual([lineAt(l, 0), lineAt(l, 10.5), lineAt(l, 25), lineAt(l, 99)], [-1, 0, 1, 3]);
assert.deepEqual(parseLrc(undefined), []);
console.log("music ok");

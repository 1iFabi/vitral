import assert from "node:assert/strict";
import { find, match } from "../src/search-logic.js";
assert.deepEqual(match("Música de fondo", "MUSICA fo"), [[0, 6], [10, 12]]);
assert.deepEqual(match("Visual Studio Code", "code stu"), [[7, 10], [14, 18]]);
assert.equal(match("Brave", "brx"), null);
assert.deepEqual(match("Brave", ""), []);
assert.deepEqual(match("banana", "ana nan"), [[1, 5]]); // overlapping words join
const items = ["Discord", "Disk Cleanup", "Windows Discovery", "Radisson"].map((name) => ({ name, key: name })).concat({ name: "Display", key: "d", setting: true });
const names = (q, uses) => find(items, q, uses).map((r) => r.item.name);
assert.deepEqual(names("dis"), ["Discord", "Disk Cleanup", "Windows Discovery", "Radisson", "Display"]);
assert.deepEqual(names("", { Radisson: 2 }), ["Radisson", "Discord", "Disk Cleanup", "Windows Discovery"]);
console.log("search ok");

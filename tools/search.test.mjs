import assert from "node:assert/strict";
import { docked, dockPath, find, match } from "../src/search-logic.js";
assert.deepEqual(match("Música de fondo", "MUSICA fo"), [[0, 6], [10, 12]]);
assert.deepEqual(match("Visual Studio Code", "code stu"), [[7, 10], [14, 18]]);
assert.equal(match("Brave", "brx"), null);
assert.deepEqual(match("Brave", ""), []);
assert.deepEqual(match("banana", "ana nan"), [[1, 5]]); // overlapping words join
const items = ["Discord", "Disk Cleanup", "Windows Discovery", "Radisson"].map((name) => ({ name, key: name })).concat({ name: "Display", key: "d", setting: true });
const names = (q, uses) => find(items, q, uses).map((r) => r.item.name);
assert.deepEqual(names("dis"), ["Discord", "Disk Cleanup", "Windows Discovery", "Radisson", "Display"]);
assert.deepEqual(names("", { Radisson: 2 }), ["Radisson", "Discord", "Disk Cleanup", "Windows Discovery"]);
const app = (path, target, umid = null) => ({ path, target, umid });
const git = app("C:\\m\\Git.lnk", "C:\\Git\\git.exe"), cmd = app("C:\\m\\Dev.lnk", "C:\\Windows\\System32\\cmd.exe"), one = app("C:\\m\\A.lnk", "C:\\X\\x.exe"), two = app("C:\\m\\B.lnk", "c:\\x\\X.exe"), brave = app("C:\\m\\Brave.lnk", "C:\\b.exe", "Brave"), store = app("", null, "Store!App");
const apps = [git, cmd, one, two, brave, store];
assert.deepEqual(apps.map((a) => dockPath(a, apps)), [git.target, cmd.path, one.path, two.path, brave.path, ""]);
const dock = { left: [{ type: "Plugin" }], center: [{ type: "AppOrFile", id: 1, umid: "Brave", path: "C:\\other.lnk" }, { type: "AppOrFile", id: 2, umid: null, path: "c:\\git\\GIT.exe" }], right: [] };
assert.deepEqual([brave, git, store, one].map((a) => docked(a, dock)?.id), [1, 2, undefined, undefined]);
console.log("search ok");

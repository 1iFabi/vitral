import assert from "node:assert/strict";
import { believe, covered, maximisedOn as f, parseSong, playerWindow } from "../src/status-logic.js";
const w = (id, monitor, at, o) => ({ id, monitor, lastForegroundAt: at, isZoomed: false, isIconic: false, isFullscreen: false, ...o });
const max = { isZoomed: true };
assert.equal(f("main", []), null);
assert.equal(f("main", [w(1, "main", 1)]), null);
assert.equal(f("main", [w(1, "main", 1, { isZoomed: true, isIconic: true })]), null);
assert.equal(f("main", [w(1, "main", 1), w(2, "laptop", 2, max)]), null);
assert.equal(f("laptop", [w(1, "main", 1), w(2, "laptop", 2, max)]), 2);
assert.equal(f("main", [w(1, "main", 1, max), w(2, "main", 3)]), 1); // a small window in front
assert.equal(f("main", [w(1, "main", 1, max), w(2, "main", 3, max)]), 2);
assert.equal(f("main", [w(1, "main", 1, max), w(2, "main", 3, { isFullscreen: true })]), null);
const v = (id, umid, title, at, path = "C:\\x\\app.exe") => ({ id, umid, title, lastForegroundAt: at, process: { path } });
const open = [v(1, "Brave", "Song - YouTube - Brave", 1), v(2, "Brave", "Mail - Brave", 5), v(3, "Spotify!Spotify", "Spotify", 9), v(4, null, "VLC", 2, "C:\\VLC\\vlc.exe"), v(5, "Braveheart", "Song", 10)];
const pw = (umid, title) => playerWindow({ umid, title }, open)?.id;
assert.equal(pw("Brave", "Song"), 1);
assert.equal(pw("Brave", "Other tab"), 2);
assert.equal(pw("Brave", ""), 2);
assert.equal(pw("Spotify!Spotify", "Song"), 3);
assert.equal(pw("vlc.exe", "x"), 4);
assert.equal(pw("Gone", "Song"), undefined);
assert.equal(covered("main", []), false);
assert.equal(covered("main", [w(1, "main", 1, max), w(2, "main", 3, { isFullscreen: true })]), true);
assert.equal(covered("main", [w(1, "main", 4), w(2, "main", 3, { isFullscreen: true }), w(3, "laptop", 9, { isFullscreen: true })]), false);
// Spotify says "playing" to Windows for 20 s after a pause, and keeps the old title after a change
const T = 1766600000000, ft = (ms) => (ms + 11644473600000) * 1e4;
const sp = { umid: "SpotifyAB.X!Spotify", title: "Old", author: "A", thumbnail: "old.png", playing: true, timeline: { position: 50e9, end: 200e9, lastUpdatedTime: ft(T) } };
const say = (playing, since, turned, title = "Old", cover = "") => parseSong([T + 9000, +playing, since, turned, "A", title, cover].join("\n"));
const told = (song, now = T + 9000) => believe([sp], song, now)[0], at = (x) => [x.timeline.position / 1e9, Math.round(x.timeline.lastUpdatedTime / 1e4 - 11644473600000 - T)];
const paused = told(say(false, T + 3000, 0));
assert.deepEqual([paused.playing, at(paused), paused.thumbnail], [false, [53, 3000], "old.png"]); // stopped 3 s after the last report
assert.deepEqual(at(told(say(false, T - 1000, 0))), [50, 0]); // reported since: as it says
assert.deepEqual(at(told(say(true, T + 4000, 0))), [50, 4000]); // went on: counts from there
const next = told(say(true, 0, T + 2000, "New"));
assert.deepEqual([next.title, next.thumbnail, next.timeline.end, at(next)], ["New", null, 0, [0, 2000]]); // never the old cover with the new title
assert.equal(told(say(true, 0, T + 2000, "New", "c.jpg")).thumbnail, "c.jpg");
assert.equal(told(say(false, 0, 0), T + 15000), sp); // the program is closed: Seelen's word
assert.equal(told(parseSong(undefined)), sp);
assert.equal(believe([{ ...sp, umid: "Brave" }], say(false, 0, 0), T + 9000)[0].playing, true);
console.log("status ok");

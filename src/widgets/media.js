import { invoke, SeelenCommand, SeelenEvent, Settings, subscribe } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { boot, icon, root } from "../common.js";
import { coverColor } from "../cover-color.js";
import { fetchLyrics, lineAt } from "../lyrics.js";
import { openPlayer } from "../open-player.js";
import { followPlayers } from "../song.js";
import { currentPlayer } from "../status-logic.js";

root.innerHTML = `<div class="cover">${icon("music_note", 84)}<img alt="" hidden><div class="lyrics" hidden><b></b><span></span></div></div>
  <div class="title ellipsis"></div><div class="artist dim ellipsis"></div><canvas data-nodrag></canvas><div class="times dim"><span></span><span></span></div>
  <div class="ctl"><button data-do="MediaPrev" aria-label="Anterior">${icon("skip_previous", 24)}</button><button class="play" data-do="MediaTogglePlayPause" aria-label="Reproducir o pausar"></button><button data-do="MediaNext" aria-label="Siguiente">${icon("skip_next", 24)}</button></div>
  <div class="vol" data-nodrag><button aria-label="Silenciar"></button><input type="range" min="0" max="100" aria-label="Volumen"><button class="opt" data-opt="color" title="Colores de la carátula">${icon("palette", 18)}</button><button class="opt" data-opt="lyrics" title="Letra en vivo">${icon("lyrics", 18)}</button></div>`;
const $ = (s) => root.querySelector(s), cv = $("canvas"), ctx = cv.getContext("2d"), img = $("img"), [tPos, tLen] = root.querySelectorAll(".times span");
let ready = false, p = null, es = true, base = 0, stamp = 0, amp = 0, drag = null, cover = "";

const length = () => Math.max(0, (p?.timeline.end ?? 0) / 1e9); // a live stream reports a negative one
const position = () => (p ? Math.max(0, Math.min(length(), base + (p.playing ? (Date.now() - stamp) / 1000 : 0))) : 0);
const fmt = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function update(players) {
  p = currentPlayer(players);
  if (p) {
    base = p.timeline.position / 1e9;
    // lastUpdatedTime is a Windows FILETIME; players that never set it report a nonsense date
    const t = p.timeline.lastUpdatedTime / 1e4 - 11644473600000;
    stamp = t <= Date.now() && Date.now() - t < 6 * 3600e3 ? t : Date.now();
  }
  draw();
}
function draw() {
  $(".title").textContent = p ? p.title || (es ? "Pista desconocida" : "Unknown track") : es ? "Nada sonando" : "Nothing playing";
  $(".artist").textContent = p ? p.author : es ? "Pon algo y aparece aquí" : "Start something and it lands here";
  const c = p?.thumbnail ? tauri.core.convertFileSrc(p.thumbnail) + `?v=${encodeURIComponent(p.title + p.author)}` : "";
  if (c !== cover) { cover = c; img.hidden = !c; if (c) img.src = c; else img.removeAttribute("src"); paint(); }
  sing();
  $(".play").innerHTML = icon(p?.playing ? "pause" : "play_arrow", 26);
  const a = p?.availableControls;
  $("[data-do=MediaPrev]").disabled = !a?.previous;
  $("[data-do=MediaNext]").disabled = !a?.next;
  $(".play").disabled = !p;
  drawVolume();
}
// Two switches of this widget, on until the user turns them off
const on = (k) => localStorage.getItem("vitral-" + k) !== "off";
function drawOptions() { for (const b of root.querySelectorAll(".opt")) b.setAttribute("aria-pressed", on(b.dataset.opt)); }
root.addEventListener("click", (e) => {
  const k = e.target.closest("[data-opt]")?.dataset.opt;
  if (!k) return;
  localStorage.setItem("vitral-" + k, on(k) ? "off" : "on");
  drawOptions();
  if (k === "color") paint(); else { song = null; sing(); }
});

// Colours of the cover: the theme's main colour follows the song, and goes back to the user's own when off or silent
const THEME = "@ifabi/vitral", SEED = "--vitral-seed";
let painting = Promise.resolve();
function paint() { painting = painting.then(paintNow).catch((e) => { console.error(e); localStorage.setItem("vitral-color", "off"); drawOptions(); }); } // e.g. the permission was refused
async function paintNow() {
  if (!ready) return;
  let color = null;
  if (cover && on("color")) {
    const c = new OffscreenCanvas(48, 48).getContext("2d");
    c.drawImage(await createImageBitmap(await (await fetch(cover)).blob()), 0, 0, 48, 48);
    color = coverColor(c.getImageData(0, 0, 48, 48).data);
  }
  const wrote = localStorage.getItem("vitral-seed-song");
  if (!color && !wrote) return;
  const settings = await Settings.getAsync(), vars = (settings.inner.byTheme[THEME] ??= {}), now = vars[SEED] ?? "";
  if (now !== wrote) localStorage.setItem("vitral-seed-own", now); // the user picked it in the settings
  const next = color ?? localStorage.getItem("vitral-seed-own") ?? "";
  if (next !== now) {
    if (next) vars[SEED] = next; else delete vars[SEED];
    await settings.save(); // Seelen asks the user for permission the first time
  }
  if (color) localStorage.setItem("vitral-seed-song", color); else localStorage.removeItem("vitral-seed-song");
}

// Lyrics, only for music apps: a browser's title can be any video
const box = $(".lyrics"), [nowLine, nextLine] = box.children, known = new Map();
let song = null, lines = [], line = null, waiting = 0;
function sing() {
  const wanted = on("lyrics") && p?.title && p.author && length() && !/brave|chrome|edge|firefox|opera|vivaldi|browser/i.test(p.owner.name) ? `${p.author}\n${p.title}` : "";
  if (wanted === song) return;
  song = wanted; lines = known.get(song) ?? []; line = null;
  clearTimeout(waiting);
  if (!song || known.has(song)) return;
  const { author, title } = p;
  waiting = setTimeout(async () => { // skipping through songs asks for none of them
    try { known.set(wanted, await fetchLyrics(author, title, length())); } catch (e) { console.error(e); return; }
    if (song === wanted) { lines = known.get(wanted); line = null; }
  }, 900);
}
function drawLyrics() {
  const i = lines.length ? lineAt(lines, position() + 0.2) : null;
  if (i === line && box.hidden === !lines.length) return;
  line = i;
  box.hidden = !lines.length;
  if (i === null) return;
  nowLine.textContent = lines[i]?.words || "♪";
  nextLine.textContent = lines[i + 1]?.words ?? "";
}

// The general volume of Windows, the same one as in the bar: one control decides
const slider = $(".vol input"), mute = $(".vol button");
let outputs = [], target = null, held = 0, queued = null;
function drawVolume() {
  target = outputs.find((d) => d.isDefaultMultimedia) ?? null;
  $(".vol").hidden = !target;
  if (!target) return;
  if (Date.now() > held) slider.value = Math.round(target.volume * 100);
  slider.style.setProperty("--v", `${slider.value}%`);
  mute.innerHTML = icon(target.muted || slider.value === "0" ? "volume_off" : "volume_up", 20);
}
function setVolume(v) {
  if (!target) return;
  slider.value = v;
  held = Date.now() + 400; // Windows echoes older levels back while it moves
  drawVolume();
  queued ??= setTimeout(() => {
    queued = null;
    invoke(SeelenCommand.SetVolumeLevel, { deviceId: target.id, sessionId: null, level: slider.value / 100 }).catch(console.error);
  }, 30);
}
slider.addEventListener("input", () => setVolume(+slider.value));
mute.addEventListener("click", () => target && invoke(SeelenCommand.MediaToggleMute, { deviceId: target.id, sessionId: null }).catch(console.error));
root.addEventListener("wheel", (e) => { e.preventDefault(); setVolume(+slider.value - Math.sign(e.deltaY) * 4); }, { passive: false });

img.onerror = () => { img.hidden = true; };

// WaveSeek.qml: a sine over the played part that dies out at both ends, a flat rail after it
const smooth = (t) => { t = Math.max(0, Math.min(1, t)); return t * t * (3 - 2 * t); };
function wave() {
  const W = cv.clientWidth, H = 22, k = devicePixelRatio * (parseFloat(root.style.zoom) || 1);
  if (cv.width !== Math.round(W * k)) { cv.width = Math.round(W * k); cv.height = Math.round(H * k); }
  const css = getComputedStyle(root), accent = css.getPropertyValue("--lc-accent"), ink = css.getPropertyValue("--ink");
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, W, H);
  const len = length(), pos = drag ?? (len ? position() / len : 0), inset = 8, mid = H / 2, L = 26;
  const hx = inset + (W - inset * 2) * pos, end = hx - 8, shift = ((Date.now() % 600000) / 1000) * L * 0.5;
  amp += ((p?.playing ? (drag === null ? 3.5 : 4.5) : 0) - amp) * 0.2;
  ctx.lineCap = ctx.lineJoin = "round"; ctx.lineWidth = 4;
  if (end - inset > 4) {
    ctx.strokeStyle = accent; ctx.beginPath();
    for (let x = inset; x <= end; x++) ctx.lineTo(x, mid + Math.sin(((x - shift) / L) * Math.PI * 2) * amp * Math.min(smooth((x - inset) / (L * 1.4)), smooth((end - x) / (L * 1.4))));
    ctx.stroke();
  }
  const te = W - inset - 8;
  if (te - (hx + 8) > 4) { ctx.globalAlpha = 0.16; ctx.strokeStyle = ink; ctx.beginPath(); ctx.moveTo(hx + 8, mid); ctx.lineTo(te, mid); ctx.stroke(); }
  ctx.fillStyle = accent; ctx.globalAlpha = pos > 0.97 ? 0 : 0.55;
  ctx.beginPath(); ctx.arc(W - inset - 2, mid, 2, 0, 7); ctx.fill(); ctx.globalAlpha = 1;
  ctx.beginPath(); ctx.roundRect(hx - 2, mid - 7, 4, 14, 2); ctx.fill();
  tPos.textContent = fmt(pos * len); tLen.textContent = len ? fmt(len) : "";
}
let last = 0;
function loop(t) {
  // 30 fps while it moves, twice a second while paused
  if (t - last > (p?.playing || drag !== null || amp > 0.05 ? 32 : 500)) { last = t; wave(); drawLyrics(); }
  requestAnimationFrame(loop);
}
const at = (e) => { const r = cv.getBoundingClientRect(), i = (8 / cv.clientWidth) * r.width; return Math.max(0, Math.min(1, (e.clientX - r.left - i) / (r.width - i * 2))); };
cv.addEventListener("pointerdown", (e) => { if (p?.availableControls.seek && length()) { drag = at(e); cv.setPointerCapture(e.pointerId); } });
cv.addEventListener("pointermove", (e) => { if (drag !== null) drag = at(e); });
cv.addEventListener("pointercancel", () => { drag = null; });
cv.addEventListener("pointerup", () => {
  if (drag === null || !p) return;
  base = drag * length(); stamp = Date.now(); drag = null;
  invoke(SeelenCommand.MediaSeek, { id: p.umid, position: Math.round(base * 1e9) }).catch(console.error);
});
root.addEventListener("click", (e) => {
  const b = e.target.closest("[data-do]");
  if (b && p) invoke(SeelenCommand[b.dataset.do], { id: p.umid }).catch(console.error);
});
draw();
boot({ w: 288, h: 471, zoom: 0.8, x: -84, y: 501, onDouble: () => openPlayer(p).catch(console.error) }, (_, l) => { es = l.startsWith("es"); draw(); }).then(async () => {
  await subscribe(SeelenEvent.MediaOutputs, (e) => { outputs = e.payload; drawVolume(); });
  outputs = (await invoke(SeelenCommand.GetMediaDevices))[1];
  const told = followPlayers(update);
  await subscribe(SeelenEvent.MediaSessions, (e) => told(e.payload));
  told(await invoke(SeelenCommand.GetMediaSessions));
  requestAnimationFrame(loop);
  ready = true;
  drawOptions();
  paint();
});

// App search laid out like rofi's "drun" mode (github.com/davatorium/rofi, MIT): a line to type in and a list below.
import { IconPackManager, invoke, SeelenCommand, SeelenEvent, Settings, subscribe, Widget } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { esc, icon, root } from "../common.js";
import { docked, dockPath, find, openWindow } from "../search-logic.js";

const W = 520, H = 448, ROWS = 9; // the size never changes: Vitral Glass measures the shape once
const SETTINGS_APP = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
const widget = Widget.getCurrent();
root.innerHTML = `<div class="bar"><input type="text" role="combobox" aria-expanded="true" aria-controls="list" spellcheck="false" autocomplete="off"><span class="count"></span></div>
<div class="body"><div id="list" role="listbox"></div><div class="scroll"><i></i></div></div>
<div class="power"></div>`;
const input = root.querySelector("input"), list = root.querySelector("#list"), count = root.querySelector(".count"), thumb = root.querySelector(".scroll i"), foot = root.querySelector(".power");

let es = false, apps = [], settings = null, rows = [], at = 0, top = 0, empty = "";
const uses = JSON.parse(localStorage.getItem("vitral-search-uses") ?? "{}");
const icons = await IconPackManager.create(), asked = new Set();
await icons.onChange(() => draw());

function image({ path, umid, power }) {
  if (power) return `<i class="tile">${icon(POWER[power].icon, 22)}</i>`;
  const found = icons.getIcon({ path, umid }), src = found && (found.dark || found.base), key = path + umid;
  if (!src && !asked.has(key)) { asked.add(key); IconPackManager.requestIconExtraction({ path, umid }).catch(console.error); }
  return `<i class="tile">${src ? `<img src="${esc(src)}" alt="">` : ""}</i>`;
}
function name({ item, spots }) {
  let out = "", from = 0;
  for (const [a, b] of spots) { out += esc(item.name.slice(from, a)) + `<u>${esc(item.name.slice(a, b))}</u>`; from = b; }
  return out + esc(item.name.slice(from));
}
function draw() {
  top = Math.max(0, Math.min(Math.max(at - ROWS + 1, Math.min(top, at)), rows.length - ROWS));
  list.innerHTML = rows.slice(top, top + ROWS).map((r, i) => `<div role="option" id="row${top + i}" data-i="${top + i}" aria-selected="${top + i === at}">${image(r.item)}<span class="ellipsis">${name(r)}</span></div>`).join("") || `<p>${empty}</p>`;
  input.setAttribute("aria-activedescendant", "row" + at);
  count.textContent = `${rows.length}/${apps.length + (input.value.trim() ? (settings?.length ?? 0) + orders.length : 0)}`;
  thumb.hidden = rows.length <= ROWS;
  thumb.style.cssText = `height:${(ROWS / rows.length) * 100}%;top:${(top / rows.length) * 100}%`;
}
function search() { rows = find([...apps, ...(settings ?? []), ...orders], input.value, uses); at = top = 0; draw(); }
function go(i) { at = Math.max(0, Math.min(i, rows.length - 1)); draw(); }
async function open(i) {
  const item = rows[i]?.item;
  if (!item) return;
  if (item.power) return ask(item.power);
  await widget.hide(); // before the app comes forward: hiding gives the focus back to the last one
  const w = !item.setting && openWindow(item, await invoke(SeelenCommand.GetUserAppWindows).catch(() => []), apps);
  if (!w) return launch(item);
  used(item);
  invoke(SeelenCommand.WegToggleWindowState, { id: w.id, wasFocused: false }).catch(() => launch(item)); // Seelen asks the user for permission the first time
}
function used(item) {
  uses[item.key] = (uses[item.key] ?? 0) + 1;
  localStorage.setItem("vitral-search-uses", JSON.stringify(uses));
}
function launch(item) {
  used(item);
  invoke(SeelenCommand.OpenFile, { path: item.open }).catch(console.error);
}

// Lock, sleep, restart and shut down, under the list and as results. All but the lock ask first, over the whole of the screens
const POWER = {
  lock: { icon: "lock", run: SeelenCommand.Lock, es: ["Bloquear"], en: ["Lock"] },
  suspend: { icon: "bedtime", run: SeelenCommand.Suspend, es: ["Suspender", "¿Suspender el PC?", "Tus programas quedan abiertos."], en: ["Sleep", "Put the PC to sleep?", "Your programs stay open."] },
  restart: { icon: "restart_alt", run: SeelenCommand.Restart, es: ["Reiniciar", "¿Reiniciar el PC?", "Guarda tu trabajo antes: se cierran tus programas.", "Reiniciando…"], en: ["Restart", "Restart the PC?", "Save your work first: your programs will close.", "Restarting…"] },
  shutdown: { icon: "power_settings_new", run: SeelenCommand.Shutdown, es: ["Apagar", "¿Apagar el PC?", "Guarda tu trabajo antes: se cierran tus programas.", "Apagando…"], en: ["Shut down", "Shut down the PC?", "Save your work first: your programs will close.", "Shutting down…"] },
};
let orders = [], asking = null;
const words = (k) => POWER[k][es ? "es" : "en"];
const scene = document.body.appendChild(Object.assign(document.createElement("div"), { className: "scene", hidden: true }));
function drawPower() {
  foot.innerHTML = Object.keys(POWER).map((k) => `<button data-power="${k}" tabindex="-1" title="${words(k)[0]}" aria-label="${words(k)[0]}">${icon(POWER[k].icon, 24)}</button>`).join("");
}
foot.addEventListener("click", (e) => { const k = e.target.closest("[data-power]")?.dataset.power; if (k) ask(k); });
// from here and not in the CSS: Seelen's Extreme performance mode cuts every animation written there
const still = matchMedia("(prefers-reduced-motion: reduce)");
const move = (el, frames, options) => (still.matches ? null : el.animate(frames, options).finished);
async function ask(k) {
  if (k === "lock") { await widget.hide(); return invoke(POWER[k].run).catch(console.error); }
  asking = k;
  const [m, screens] = await monitor(), { LOCALAPPDATA } = await invoke(SeelenCommand.GetUserEnvs);
  const left = Math.min(...screens.map((s) => s.position.x)), top = Math.min(...screens.map((s) => s.position.y));
  const right = Math.max(...screens.map((s) => s.position.x + s.size.width)), bottom = Math.max(...screens.map((s) => s.position.y + s.size.height));
  const box = ({ position: p, size: z }) => `left:${((p.x - left) / (right - left)) * 100}%;top:${((p.y - top) / (bottom - top)) * 100}%;width:${(z.width / (right - left)) * 100}%;height:${(z.height / (bottom - top)) * 100}%`;
  // the lock screen's own picture (glass/src/wall.rs); without it the theme's colour stays
  const wall = tauri.core.convertFileSrc(`${LOCALAPPDATA}\\Packages\\Microsoft.LockApp_cw5n1h2txyewy\\LocalState\\vitral-blur.jpg`) + `?v=${Date.now()}`;
  await new Promise((r) => { const i = new Image(); i.onload = i.onerror = r; i.src = wall; });
  const [verb, question, note] = words(k);
  scene.innerHTML = screens.map((s) => `<div class="wall" style="${box(s)}"><img src="${esc(wall)}" alt="" onerror="this.remove()"></div>`).join("")
    + `<div class="ask" role="alertdialog" aria-labelledby="question" aria-describedby="note" style="${box(m)};font-size:${(m.size.height / 1080 / (bottom - top)) * 1600}vh">
      <div class="sign">${icon(POWER[k].icon, "100%")}</div><h1 id="question">${question}</h1><p id="note">${note}</p>
      <div class="answers"><button data-answer="no">${es ? "Cancelar" : "Cancel"}</button><button class="yes" data-answer="yes">${verb}</button></div></div>`;
  await move(root, { opacity: 0 }, 90);
  root.hidden = true; // Windows moves the window before it is painted again: it must be clear by then
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  await widget.setPosition({ left, top, right, bottom });
  scene.hidden = false;
  for (const el of scene.querySelector(".ask").children) move(el, { opacity: [0, 1], transform: ["translateY(0.75em) scale(0.97)", "none"] }, { duration: 360, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
  move(scene, { opacity: [0, 1] }, { duration: 240, easing: "ease-out" }); // fades in over the launcher's glass, which Vitral Glass keeps meanwhile
  scene.querySelector("button").focus(); // Enter by mistake cancels
}
async function close() {
  await widget.hide();
  asking = null;
  scene.hidden = true;
  root.hidden = false;
  await place(); // ready for the next time
  await place(); // back on a screen with another scale, Windows changed the size it was given
}
async function obey() {
  const k = asking, busy = words(k)[3];
  if (!busy) { await close(); return invoke(POWER[k].run).catch(console.error); }
  scene.querySelector(".ask").classList.add("busy");
  scene.querySelector("h1").textContent = busy;
  move(scene.querySelector(".sign"), { rotate: ["0turn", "1turn"] }, { duration: 1400, iterations: Infinity, pseudoElement: "::after" });
  await invoke(POWER[k].run).catch((e) => { console.error(e); close(); });
  setTimeout(() => asking && close(), 15000); // a program may have stopped it
}
scene.addEventListener("click", (e) => {
  if (scene.querySelector(".busy")) return;
  const answer = e.target.closest("[data-answer]")?.dataset.answer;
  if (answer === "yes") obey(); else if (answer || !e.target.closest(".sign, h1, p")) close();
});

input.addEventListener("input", search);
addEventListener("keydown", (e) => {
  if (asking) {
    const [no, yes] = scene.querySelectorAll("button");
    if (scene.querySelector(".busy")) e.preventDefault();
    else if (e.key === "Escape") close();
    else if (["Tab", "ArrowLeft", "ArrowRight"].includes(e.key)) { e.preventDefault(); (document.activeElement === no ? yes : no)?.focus(); }
    return;
  }
  const step = { ArrowDown: 1, ArrowUp: -1, PageDown: ROWS, PageUp: -ROWS, Tab: e.shiftKey ? -1 : 1 }[e.key];
  if (step) go(Math.abs(step) === 1 && rows.length ? (at + step + rows.length) % rows.length : at + step); // round the ends, like rofi
  else if (e.key === "Enter") open(at);
  else if (e.key === "Escape") widget.hide();
  else return;
  e.preventDefault();
});
list.addEventListener("click", (e) => { const row = e.target.closest("[data-i]"); if (row) open(+row.dataset.i); });
list.addEventListener("mousemove", (e) => { const i = +e.target.closest("[data-i]")?.dataset.i; if (i >= 0 && i !== at && (e.movementX || e.movementY)) go(i); });
root.addEventListener("wheel", (e) => go(at + Math.sign(e.deltaY)), { passive: true });
root.addEventListener("mousedown", (e) => { if (e.target !== input) e.preventDefault(); }); // the cursor stays in the line

// right click, or the menu key on the marked row: what can be done with an app
const MENU = "vitral-search-menu", menuId = crypto.randomUUID();
let chosen = null;
async function menu(app) {
  const pinned = docked(app, await invoke(SeelenCommand.StateGetWegItems))?.pinned;
  chosen = app;
  const row = (key, icon, spanish, english) => ({ type: "Item", key, icon, label: es ? spanish : english, callbackEvent: MENU });
  await invoke(SeelenCommand.TriggerContextMenu, { forwardTo: null, menu: { identifier: menuId, items: [
    row("open", "IoOpenOutline", "Abrir", "Open"),
    row("admin", "MdOutlineAdminPanelSettings", "Ejecutar como administrador", "Run as administrator"),
    ...(app.path ? [row("reveal", "MdOutlineMyLocation", "Abrir ubicación del archivo", "Open file location")] : []), // Windows keeps the Store's apps closed
    { type: "Separator" },
    ...(pinned ? [] : [row("pin", "RiPushpinLine", "Anclar al dock", "Pin to the dock"), { type: "Separator" }]),
    row("remove", "RiDeleteBinLine", "Desinstalar (abre Configuración)", "Uninstall (opens Settings)"),
  ] } });
}
const actions = {
  open: launch,
  admin: (app) => invoke(SeelenCommand.Run, { program: app.path || app.open, args: null, workingDir: null, elevated: true }),
  reveal: (app) => invoke(SeelenCommand.SelectFileOnExplorer, { path: app.target || app.path }),
  pin: (app) => invoke(SeelenCommand.WegPinItem, { path: dockPath(app, apps), umid: app.umid }),
  remove: () => invoke(SeelenCommand.OpenFile, { path: "ms-settings:appsfeatures" }),
};
await widget.webview.listen(MENU, async ({ payload }) => {
  if (!chosen) return;
  widget.hide();
  await actions[payload.key]?.(chosen);
});
addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const row = e.target.closest?.("[data-i]"), i = row ? +row.dataset.i : e.button === 2 ? -1 : at, app = rows[i]?.item;
  if (!app || app.setting) return;
  go(i);
  menu(app).catch(console.error);
});

const load = (items) => {
  apps = items.filter((i) => !/uninstall|desinstalar/i.test(i.display_name) && !/\\desktop\.ini$/i.test(i.path)).map((i) => ({ name: i.display_name, path: i.path, umid: i.umid, target: i.target, key: i.umid || i.path.toLowerCase(), open: i.umid ? `shell:AppsFolder\\${i.umid}` : i.path }));
  search();
};
await subscribe(SeelenEvent.StartMenuItemsChanged, ({ payload }) => load(payload));
const speak = (s) => {
  es = (s.language || navigator.language).startsWith("es");
  input.placeholder = es ? "Escribe para filtrar" : "Type to filter";
  input.ariaLabel = es ? "Buscar aplicaciones" : "Search apps";
  empty = es ? "Sin resultados" : "No results";
  orders = Object.keys(POWER).map((k) => ({ name: words(k)[0], key: "power-" + k, power: k, setting: true }));
  drawPower();
};
speak(await Settings.getAsync());
await Settings.onChange(speak);

const fit = () => { root.style.zoom = innerWidth / W || 1; };
addEventListener("resize", fit);
async function monitor() { // the one with the mouse, and all of them
  const [mouse, screens] = await Promise.all([tauri.window.cursorPosition(), tauri.window.availableMonitors()]);
  return [screens.find(({ position: p, size: s }) => mouse.x >= p.x && mouse.x < p.x + s.width && mouse.y >= p.y && mouse.y < p.y + s.height) ?? screens[0], screens];
}
async function place() { // the middle of the screen with the mouse
  const [m] = await monitor();
  const k = Math.max(m.scaleFactor, m.size.height / 1080), w = Math.round(W * k), h = Math.round(H * k);
  const left = Math.round(m.position.x + (m.size.width - w) / 2), y = Math.round(m.position.y + (m.size.height - h) / 2);
  await widget.setPosition({ left, top: y, right: left + w, bottom: y + h });
}
await widget.init({ hideOnFocusLoss: true });
await widget.window.setFocusable(true);
widget.onTrigger(async () => {
  if (await widget.window.isVisible()) return widget.hide();
  input.value = "";
  asking = null;
  scene.hidden = true;
  root.hidden = false;
  search();
  await place();
  await widget.show();
  await widget.focus();
  input.focus();
  settings ??= (await invoke(SeelenCommand.SystemEnumSettings).catch(() => [])).map((s) => ({ name: s.title, umid: SETTINGS_APP, key: s.target + s.title, open: s.target, setting: true }));
  if (input.value) search();
});
load(await invoke(SeelenCommand.GetStartMenuItems));
await place();
fit();
await widget.ready({ show: false });

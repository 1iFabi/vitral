// App search laid out like rofi's "drun" mode (github.com/davatorium/rofi, MIT): a line to type in and a list below.
import { IconPackManager, invoke, SeelenCommand, SeelenEvent, Settings, subscribe, Widget } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { esc, root } from "../common.js";
import { find } from "../search-logic.js";

const W = 520, H = 396, ROWS = 9; // the size never changes: Vitral Glass measures the shape once
const SETTINGS_APP = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
const widget = Widget.getCurrent();
root.innerHTML = `<div class="bar"><input type="text" role="combobox" aria-expanded="true" aria-controls="list" spellcheck="false" autocomplete="off"><span class="count"></span></div>
<div class="body"><div id="list" role="listbox"></div><div class="scroll"><i></i></div></div>`;
const input = root.querySelector("input"), list = root.querySelector("#list"), count = root.querySelector(".count"), thumb = root.querySelector(".scroll i");

let apps = [], settings = null, rows = [], at = 0, top = 0, empty = "";
const uses = JSON.parse(localStorage.getItem("vitral-search-uses") ?? "{}");
const icons = await IconPackManager.create(), asked = new Set();
await icons.onChange(() => draw());

function image({ path, umid }) {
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
  count.textContent = `${rows.length}/${apps.length + (input.value.trim() ? settings?.length ?? 0 : 0)}`;
  thumb.hidden = rows.length <= ROWS;
  thumb.style.cssText = `height:${(ROWS / rows.length) * 100}%;top:${(top / rows.length) * 100}%`;
}
function search() { rows = find([...apps, ...(settings ?? [])], input.value, uses); at = top = 0; draw(); }
function go(i) { at = Math.max(0, Math.min(i, rows.length - 1)); draw(); }
function open(i) {
  const item = rows[i]?.item;
  if (!item) return;
  widget.hide();
  uses[item.key] = (uses[item.key] ?? 0) + 1;
  localStorage.setItem("vitral-search-uses", JSON.stringify(uses));
  invoke(SeelenCommand.OpenFile, { path: item.open }).catch(console.error);
}

input.addEventListener("input", search);
addEventListener("keydown", (e) => {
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

const load = (items) => {
  apps = items.filter((i) => !/uninstall|desinstalar/i.test(i.display_name)).map((i) => ({ name: i.display_name, path: i.path, umid: i.umid, key: i.umid || i.path.toLowerCase(), open: i.umid ? `shell:AppsFolder\\${i.umid}` : i.path }));
  search();
};
await subscribe(SeelenEvent.StartMenuItemsChanged, ({ payload }) => load(payload));
const speak = (s) => {
  const es = (s.language || navigator.language).startsWith("es");
  input.placeholder = es ? "Escribe para filtrar" : "Type to filter";
  input.ariaLabel = es ? "Buscar aplicaciones" : "Search apps";
  empty = es ? "Sin resultados" : "No results";
};
speak(await Settings.getAsync());
await Settings.onChange(speak);

const fit = () => { root.style.zoom = innerWidth / W || 1; };
addEventListener("resize", fit);
async function place() { // the middle of the screen with the mouse
  const [mouse, screens] = await Promise.all([tauri.window.cursorPosition(), tauri.window.availableMonitors()]);
  const m = screens.find(({ position: p, size: s }) => mouse.x >= p.x && mouse.x < p.x + s.width && mouse.y >= p.y && mouse.y < p.y + s.height) ?? screens[0];
  const k = Math.max(m.scaleFactor, m.size.height / 1080), w = Math.round(W * k), h = Math.round(H * k);
  const left = Math.round(m.position.x + (m.size.width - w) / 2), y = Math.round(m.position.y + (m.size.height - h) / 2);
  await widget.setPosition({ left, top: y, right: left + w, bottom: y + h });
}
await widget.init({ hideOnFocusLoss: true });
await widget.window.setFocusable(true);
widget.onTrigger(async () => {
  if (await widget.window.isVisible()) return widget.hide();
  input.value = "";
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

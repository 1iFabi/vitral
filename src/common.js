import { invoke, SeelenCommand, Settings, Widget } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { ICONS, SHAPES } from "./generated.js";

export const root = document.getElementById("root");

/** Lucid's Shapes.svg(): Catmull-Rom through the sampled radii. */
export function shapePath(name, size) {
  const r = SHAPES[name], n = r.length, c = size / 2;
  const p = r.map((v, i) => { const a = (i / n) * 2 * Math.PI; return [c + c * v * Math.cos(a), c + c * v * Math.sin(a)]; });
  const f = (v) => v.toFixed(2);
  let d = `M${f(p[0][0])} ${f(p[0][1])}`;
  for (let j = 0; j < n; j++) {
    const a = p[(j - 1 + n) % n], b = p[j], e = p[(j + 1) % n], g = p[(j + 2) % n];
    d += `C${f(b[0] + (e[0] - a[0]) / 6)} ${f(b[1] + (e[1] - a[1]) / 6)} ${f(e[0] - (g[0] - b[0]) / 6)} ${f(e[1] - (g[1] - b[1]) / 6)} ${f(e[0])} ${f(e[1])}`;
  }
  return d + "Z";
}
export const icon = (name, size) => `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="currentColor" aria-hidden="true"><path d="${ICONS[name]}"/></svg>`;
export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

const FAMILY = { calendar: ["Calendario", "Calendar"], clock: ["Reloj", "Clock"], weather: ["Clima", "Weather"], media: ["Música", "Music"], visualiser: ["Visualizador", "Visualiser"] };

/** Right click: remove this widget, bring others back, open the settings. */
async function setupMenu(widget) {
  const event = "vitral-menu";
  const identifier = crypto.randomUUID(), submenu = crypto.randomUUID();
  await widget.webview.listen(event, async ({ payload: { key, checked } }) => {
    if (key === "settings") return invoke(SeelenCommand.TriggerWidget, { payload: { id: "@seelen/settings", customArgs: { route: "/theme?" + new URLSearchParams({ id: "@ifabi/vitral" }) } } });
    const settings = await Settings.getAsync(), { byWidget } = settings.inner;
    byWidget[key] = { ...byWidget[key], enabled: checked ?? false };
    await settings.save(); // Seelen asks the user for permission the first time
  });
  addEventListener("contextmenu", async (e) => {
    e.preventDefault();
    const { byWidget, language } = (await Settings.getAsync()).inner;
    const t = (es, en) => ((language || navigator.language).startsWith("es") ? es : en);
    const item = (key, label, rest) => ({ type: "Item", key, label, callbackEvent: event, ...rest });
    await invoke(SeelenCommand.TriggerContextMenu, {
      forwardTo: null,
      menu: { identifier, items: [
        item(widget.id, t("Quitar este widget", "Remove this widget"), { icon: "IoTrashOutline", danger: true }),
        { type: "Submenu", identifier: submenu, icon: "CgExtensionAdd", label: "Widgets", items: Object.entries(FAMILY).map(([k, names]) => {
          const id = `@ifabi/vitral-${k}`;
          return item(id, t(...names), { checked: byWidget[id]?.enabled ?? false });
        }) },
        { type: "Separator" },
        item("settings", t("Cambiar colores", "Change colors"), { icon: "IoColorPaletteOutline" }),
      ] },
    });
  });
}

/**
 * w/h: the card's size in Lucid's own units. zoom/x/y: where the reference desktop puts it on a
 * 1920x1080 screen; negative x/y count from the right/bottom edge.
 */
export async function boot({ w, h, zoom = 1, x, y, full = false, onDouble }, onConfig) {
  const widget = Widget.self;
  const fit = () => {
    const z = Math.min(innerWidth / w, innerHeight / h) || 1;
    root.style.zoom = z;
    root.style.width = `${innerWidth / z}px`;
    root.style.height = `${innerHeight / z}px`;
  };
  if (!full) { addEventListener("resize", fit); fit(); }
  await widget.init({ saveAndRestoreLastRect: false, disableCssAnimations: false });

  let home;
  const m = await tauri.window.primaryMonitor();
  if (m) {
    const k = m.size.height / 1080;
    const W = full ? m.size.width : Math.round(w * zoom * k), H = Math.round(h * zoom * k);
    let left = m.position.x + Math.round(x < 0 ? m.size.width + x * k - W : x * k);
    let top = m.position.y + Math.round(y < 0 ? m.size.height + y * k - H : y * k);
    home = { x: left, y: top };
    const saved = full ? null : JSON.parse(localStorage.getItem("vitral-pos"));
    if (saved) {
      const cx = saved.x + W / 2, cy = saved.y + H / 2;
      const seen = (await tauri.window.availableMonitors()).some(({ position: p, size: z }) => cx > p.x && cx < p.x + z.width && cy > p.y && cy < p.y + z.height);
      if (seen) ({ x: left, y: top } = saved); // its monitor may be unplugged
    }
    const place = () => widget.setPosition({ left, top, right: left + W, bottom: top + H });
    await place();
    if (full) { // Windows pushes it up when the dock reserves its strip
      let tries = 0;
      widget.onMoved((e) => { if ((e.payload ?? e).y !== top && tries++ < 10) place(); });
    }
  }
  if (!full) {
    // the lib's own persistence (2.9.0) reads e.payload, but its onMoved already hands over the payload
    let timer;
    widget.onMoved((e) => {
      const { x, y } = e.payload ?? e;
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (x === home?.x && y === home?.y) localStorage.removeItem("vitral-pos");
        else localStorage.setItem("vitral-pos", JSON.stringify({ x, y }));
      }, 400);
    });
  }
  if (full) await widget.window.setIgnoreCursorEvents(true);
  else {
    await setupMenu(widget);
    let last = null;
    addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || e.target.closest("button, [data-nodrag]")) return void (last = null);
      // dragging swallows the browser's own dblclick
      const double = onDouble && last && e.timeStamp - last.timeStamp < 500 && Math.hypot(e.screenX - last.screenX, e.screenY - last.screenY) < 6;
      last = double ? null : e;
      if (double) onDouble(); else widget.window.startDragging();
    });
  }
  const apply = async (s) => onConfig?.(s.getCurrentWidgetConfig(), s.language || navigator.language);
  const settings = await Settings.getAsync();
  await apply(settings);
  await Settings.onChange(apply);
  await widget.ready();
}

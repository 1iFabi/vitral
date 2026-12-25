import { invoke, SeelenCommand, SeelenEvent, Settings, subscribe, Widget } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { startAudio } from "../audio.js";
import { putNames } from "../dock-names.js";
import { crashed, turn } from "../recover-logic.js";
import { startStatus } from "../status.js";

// microsoft-ui-xaml#9990: an app creating a WinUI 3 window drops every always-on-top window below the normal
// ones, although they keep the flag. Setting it again after each change of focus brings the bar and dock back.
const BAR = "@seelen/fancy-toolbar", NAMES = [BAR, "@seelen/weg", "@ifabi/vitral-ontop"];
const widgetId = (label) => atob(label.replaceAll("-", "+").replaceAll("_", "/")).split("?")[0]; // labels are base64url
let busy = false;
async function raise() {
  if (busy) return;
  busy = true;
  try {
    // Vitral Glass sees the real order and lifts only what sank; from here it takes a drop first, and the icons blink
    const [at] = String(await invoke(SeelenCommand.ReadFile, { filename: "glass" }).catch(() => 0)).split(" ");
    if (Date.now() / 1000 - at < 5) return;
    for (const w of await tauri.window.getAllWindows()) {
      if (!NAMES.includes(widgetId(w.label))) continue;
      await w.setAlwaysOnTop(false); // tauri ignores a value it already has
      await w.setAlwaysOnTop(true);
    }
  } finally { busy = false; }
}
await Widget.self.init();
await Widget.self.window.setFocusable(false); // a click must not take the focus from the app
await startStatus();
await Widget.self.ready({ show: false });

// Seelen builds a popup on its first click and destroys it 30 s after it closes, so nearly every click waits for
// a new webview. Tauri skips a close request that somebody listens to, and dismissing a trigger that is still
// pending leaves the popup loaded without ever showing it.
const POPUPS = ["@seelen/calendar-popup", "@ifabi/vitral-media-popup", "@seelen/quick-settings", "@ifabi/vitral-user-menu", "@seelen/notifications", "@seelen/system-tray", "@seelen/network-popup", "@seelen/bluetooth-popup"];
const label = (id) => btoa(id).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function warm(id) {
  if ((await tauri.window.getAllWindows()).some((w) => w.label === label(id))) return;
  await invoke(SeelenCommand.TriggerWidget, { payload: { id } });
  await invoke(SeelenCommand.DismissWidget, { id });
}
async function preload() {
  for (const id of POPUPS) { await warm(id).catch(console.error); await sleep(700); }
}

// Like Windows: only the main screen has the bar. The others get the dock (install.mjs) and the clock (status.js).
async function setRoles(monitors) {
  if (!monitors.some((m) => m.isPrimary && m.id === Widget.self.decoded.monitorId)) return;
  const settings = await Settings.getAsync();
  let changed = false;
  for (const m of monitors) {
    const { byWidget } = (settings.inner.monitorsV3[m.id] ??= { byWidget: {}, byWorkspace: {}, wallpaperCollection: null });
    if ((byWidget[BAR]?.enabled ?? true) === m.isPrimary) continue;
    byWidget[BAR] = { ...byWidget[BAR], enabled: m.isPrimary };
    changed = true;
  }
  if (changed) await settings.save(); // Seelen asks the user for permission the first time
}

// When a screen goes and comes back at once, Seelen may build its bar before the old one is gone, fail
// (WebviewLabelAlreadyExists) and never try again. Switching it off and on in that screen's settings makes a new one.
let mending = false, tries = 0;
async function mend() {
  if (mending) return;
  mending = true;
  try {
    while (tries < 3) {
      await sleep(3000); // the old window may still be closing
      const lost = crashed(await invoke(SeelenCommand.DebugGetWidgetsStatuses), Widget.self.window.label);
      if (!lost.length) return void (tries = 0);
      tries++;
      for (const on of [false, true]) {
        const settings = await Settings.getAsync();
        turn(settings.inner, lost, on);
        await settings.save(); // Seelen asks the user for permission the first time
        await sleep(1000);
      }
    }
  } finally { mending = false; }
}

// The dock names the app under the mouse at once (weg.css). Seelen's own label would come later on top of it: closed here
let labelled = false;
async function name(dock) {
  const settings = await Settings.getAsync(), lang = settings.inner.language;
  const plugins = new Map((await invoke(SeelenCommand.StateGetPlugins)).map((p) => [p.id, p.metadata.displayName]));
  const text = (t) => (typeof t === "string" ? t : t?.[lang] || t?.en);
  const items = [...dock.left, ...dock.center, ...dock.right];
  labelled = settings.inner.byWidget["@seelen/weg"]?.position === "Bottom" && !items.some((i) => i.type === "Media"); // a song has only Seelen's
  if (putNames((settings.inner.byTheme["@ifabi/vitral"] ??= {}), items.map((i) => ({ id: i.id, name: i.displayName ?? text(plugins.get(i.plugin)) })))) await settings.save();
}
const TIP = "@seelen/tooltip";
async function nameDock() {
  await subscribe(SeelenEvent.WegItemsChanged, ({ payload }) => { name(payload).catch(console.error); });
  await tauri.event.listen(SeelenEvent.WidgetTriggered, ({ payload }) => {
    if (!labelled || !payload.customArgs?.show || payload.alignY !== "End") return; // only what is at the bottom opens upwards
    // it ignores this while it is still opening, about 15 ms; the theme keeps it unseen for the first 120
    for (const ms of [60, 250]) setTimeout(() => invoke(SeelenCommand.TriggerWidget, { payload: { id: TIP, customArgs: { show: false } } }).catch(console.error), ms);
  }, { target: { kind: "WebviewWindow", label: label(TIP) } });
  await name(await invoke(SeelenCommand.StateGetWegItems));
}

// There is a copy of this widget per screen; what serves every screen runs once, on the main one.
let leading = false;
async function lead(monitors) {
  if (leading || !monitors.some((m) => m.isPrimary && m.id === Widget.self.decoded.monitorId)) return;
  leading = true;
  await startAudio();
  nameDock().catch(console.error);
  for (const id of POPUPS) await tauri.event.listen("tauri://close-requested", () => {}, { target: { kind: "WebviewWindow", label: label(id) } });
  setTimeout(preload, 3000); // after the bar and dock
  setInterval(refreshCalendar, 60000);
  let front = null;
  await subscribe(SeelenEvent.GlobalFocusChanged, ({ payload }) => { // it also comes for every step of a window being dragged and every new title: raising then is a flicker
    if (payload.id === front || payload.exe?.toLowerCase().endsWith("seelen-ui.exe")) return;
    front = payload.id;
    raise().catch(console.error); // a bar may close meanwhile
  });
  await raise().catch(console.error);
}
// the calendar works out "today" only when it loads
let day = new Date().getDate();
async function refreshCalendar() {
  if (new Date().getDate() === day) return;
  const w = (await tauri.window.getAllWindows()).find((x) => x.label === label(POPUPS[0]));
  if (w) { if (await w.isVisible()) return; await w.destroy(); }
  day = new Date().getDate();
  setTimeout(() => warm(POPUPS[0]).catch(console.error), 2000);
}

await subscribe(SeelenEvent.SystemMonitorsChanged, ({ payload }) => { lead(payload); setRoles(payload).catch(console.error); });
const screens = await invoke(SeelenCommand.SystemGetMonitors);
await lead(screens);
await setRoles(screens);
await subscribe(SeelenEvent.WidgetDebugInfoChanged, ({ payload }) => { if (crashed(payload, Widget.self.window.label).length) mend().catch(console.error); });
mend().catch(console.error); // it may have failed before this widget loaded

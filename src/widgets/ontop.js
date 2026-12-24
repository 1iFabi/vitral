import { invoke, SeelenCommand, SeelenEvent, Settings, subscribe, Widget } from "@seelen-ui/lib";
import * as tauri from "@seelen-ui/lib/tauri";
import { startAudio } from "../audio.js";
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

// There is a copy of this widget per screen; what serves every screen runs once, on the main one.
let leading = false;
async function lead(monitors) {
  if (leading || !monitors.some((m) => m.isPrimary && m.id === Widget.self.decoded.monitorId)) return;
  leading = true;
  await startAudio();
  for (const id of POPUPS) await tauri.event.listen("tauri://close-requested", () => {}, { target: { kind: "WebviewWindow", label: label(id) } });
  setTimeout(preload, 3000); // after the bar and dock
  setInterval(refreshCalendar, 60000);
  await subscribe(SeelenEvent.GlobalFocusChanged, ({ payload }) => { if (!payload.exe?.toLowerCase().endsWith("seelen-ui.exe")) raise().catch(console.error); /* a bar may close meanwhile */ });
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

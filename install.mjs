// node install.mjs            back up Seelen's settings, install dist/ and apply the Vitral layout
// node install.mjs --glass    same, for use with glass/ (Vitral Glass) open
// node install.mjs --restore  put everything back as it was before the first install
import { execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const S = join(process.env.APPDATA, "com.seelen.seelen-ui"), B = join(import.meta.dirname, "backup"), D = join(import.meta.dirname, "dist");
const APP = "C:/Program Files/Seelen/Seelen UI/";
const TB = "data/seelen-fancy-toolbar/state.yml", DOCK = "data/seelen-weg/state.yml", FILES = ["settings.json", TB, DOCK];
const KINDS = { themes: ["vitral"], widgets: ["calendar", "clock", "weather", "media", "visualiser", "ontop", "media-popup", "user-menu", "search"].map((n) => "vitral-" + n), plugins: ["workspaces", "user", "system", "media", "clock", "volume", "battery", "launcher"].map((n) => "vitral-" + n) };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const running = () => execFileSync("tasklist", ["/FI", "IMAGENAME eq seelen-ui.exe", "/NH"]).toString().includes("seelen-ui.exe");
const restore = process.argv.includes("--restore");
if (restore && !existsSync(B)) throw new Error("No backup folder: nothing to restore");

if (running()) {
  execFileSync(APP + "slu.exe", ["quit"]);
  for (let i = 0; running(); i++) { if (i > 40) throw new Error("Seelen did not close; nothing was changed"); await sleep(500); }
}
try {
  if (restore) {
    for (const f of FILES) cpSync(join(B, f), join(S, f));
    for (const [kind, names] of Object.entries(KINDS)) for (const n of names) rmSync(join(S, kind, n), { recursive: true, force: true });
  } else {
    if (!existsSync(B)) for (const f of FILES) { mkdirSync(join(B, f, ".."), { recursive: true }); cpSync(join(S, f), join(B, f)); }
    const hadSystem = existsSync(join(S, "plugins/vitral-system"));
    for (const [kind, names] of Object.entries(KINDS)) for (const n of names) {
      rmSync(join(S, kind, n), { recursive: true, force: true });
      cpSync(join(D, kind, n), join(S, kind, n), { recursive: true });
    }
    const s = JSON.parse(readFileSync(join(S, "settings.json"), "utf8"));
    const first = !s.activeThemes.includes("@ifabi/vitral");
    s.activeThemes = ["@default/theme", "@ifabi/vitral"];
    s.dateFormat = "h:mm A | ddd D";
    Object.assign((s.byWidget["@seelen/fancy-toolbar"] ??= {}), { enabled: true, position: "Top", itemSize: 20, padding: 8, margin: 10, hideMode: "OnOverlap", delayToHide: 2147483647 });
    Object.assign((s.byWidget["@seelen/weg"] ??= {}), { enabled: true, position: "Bottom", margin: 0, showEndTask: true, pinnedItemsVisibility: "Always", temporalItemsVisibility: "All", hideMode: "Never" });
    // ^ the bar floats over maximised windows and waits 24 days before hiding; "Never" reserves a strip of the screen for the dock
    s.byWidget["@seelen/apps-menu"] = { ...s.byWidget["@seelen/apps-menu"], enabled: false }; // vitral-search takes its place; it indexes the whole Desktop at every start
    s.byWidget["@seelen/weg-preview"] ??= { enabled: false }; // the dock shows only the zoom and the name; turned on again, it stays on
    if (!s.unstableOptimizations) { // one process for every widget: far less memory
      const web = (n) => join(process.env.LOCALAPPDATA, "com.seelen.seelen-ui", n, "EBWebView/Default/Local Storage");
      // it uses another data folder; bring the widget positions along
      if (existsSync(web("gpu")) && !existsSync(web("gpu-unstable"))) cpSync(web("gpu"), web("gpu-unstable"), { recursive: true });
      s.unstableOptimizations = true;
    }
    s.suspendOnGameMode = false; // it unloads the whole UI, and loads it again, around every full screen app
    if (process.argv.includes("--glass")) (s.byTheme["@ifabi/vitral"] ??= {})["--vitral-live-glass"] = "1"; // the dock leaves its glass to the Vitral Glass program
    for (const n of KINDS.widgets) s.byWidget["@ifabi/" + n] ??= { enabled: true }; // a removed widget stays removed
    writeFileSync(join(S, "settings.json"), JSON.stringify(s, null, 2));
    const list = (ids) => ids.map((i) => `- '${i}'\n`).join("");
    if (first) writeFileSync(join(S, TB), `isReorderDisabled: true\nleft:\n${list(["@ifabi/vitral-user", "@ifabi/vitral-system", "@ifabi/vitral-media"])}center:\n${list(["@ifabi/vitral-clock"])}right:\n${list(["@seelen/tb-system-tray", "@seelen/tb-notifications", "@seelen/tb-network-popup", "@seelen/tb-bluetooth-popup", "@ifabi/vitral-volume", "@ifabi/vitral-battery", "@seelen/tb-quick-settings"])}`);
    const bar = readFileSync(join(S, TB), "utf8");
    if (!bar.includes("@ifabi/vitral-user")) writeFileSync(join(S, TB), bar.replace("@ifabi/vitral-workspaces", "@ifabi/vitral-user")); // the picture took its place
    const now = readFileSync(join(S, TB), "utf8");
    if (!hadSystem && !now.includes("@ifabi/vitral-system")) writeFileSync(join(S, TB), now.replace(/^(\s*- ).*@ifabi\/vitral-user.*$/m, "$&\n$1'@ifabi/vitral-system'")); // once: if the user takes it off, it stays off
    writeFileSync(join(S, DOCK), readFileSync(join(S, DOCK), "utf8").replace("'@default/weg-start-menu'", "'@ifabi/vitral-launcher'"));
  }
} finally {
  spawn("explorer.exe", [(APP + "seelen-ui.exe").replaceAll("/", "\\")], { detached: true, stdio: "ignore" }).unref();
}
console.log(restore ? "restored" : "installed");

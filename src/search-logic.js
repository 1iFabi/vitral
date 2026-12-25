// rofi's "normal" matching: every word typed must appear somewhere in the name. Upper case and accents do not count.
export const fold = (s) => [...s].map((c) => c.normalize("NFD")[0].toLowerCase()).join("");

/** Where each typed word is in the name, as merged [from, to] pairs; null when one is missing. */
export function match(name, query) {
  const text = fold(name), spots = [];
  for (const word of fold(query).split(/\s+/).filter(Boolean)) {
    const inner = text.indexOf(word), start = (" " + text).indexOf(" " + word); // the start of a word before its middle
    if (inner < 0) return null;
    const at = start < 0 ? inner : start;
    spots.push([at, at + word.length]);
  }
  spots.sort((a, b) => a[0] - b[0]);
  return spots.reduce((v, s) => { const last = v.at(-1); if (last && s[0] <= last[1]) last[1] = Math.max(last[1], s[1]); else v.push([...s]); return v; }, []);
}

/** Apps first, then by how well the name matches, how often it was opened and the alphabet. Settings only show when searched. */
export function find(items, query, uses = {}) {
  const typed = query.trim(), rows = [];
  for (const item of items) {
    if (item.setting && !typed) continue;
    const spots = match(item.name, typed);
    if (!spots) continue;
    const at = spots[0]?.[0] ?? 0;
    rows.push({ item, spots, rank: (item.setting ? 3 : 0) + (at === 0 ? 0 : item.name[at - 1] === " " ? 1 : 2) });
  }
  return rows.sort((a, b) => a.rank - b.rank || (uses[b.item.key] ?? 0) - (uses[a.item.key] ?? 0) || a.item.name.localeCompare(b.item.name));
}

/** What the dock keeps of an app. It groups windows with no app id by their program, so there the program and not its shortcut,
 *  unless the shortcut may carry what makes it a different app (Windows' own consoles, or two shortcuts to one program). */
export function dockPath({ umid, path, target }, apps) {
  const own = !umid && /\.exe$/i.test(target ?? "") && !/^[a-z]:\\windows\\/i.test(target);
  return own && apps.filter((a) => a.target?.toLowerCase() === target.toLowerCase()).length === 1 ? target : path;
}

/** The dock's item of an app, if it is there: the dock's own rule, by app id or else by path. */
export function docked(app, dock) {
  const paths = [app.path, app.target].filter(Boolean).map((p) => p.toLowerCase());
  return [...dock.left, ...dock.center, ...dock.right].find((i) => i.type === "AppOrFile" && (i.umid && app.umid ? i.umid === app.umid : paths.includes(i.path.toLowerCase())));
}

/** The window of an app that is already open, the last one used; null when it has none (closed, or only in the tray). */
export function openWindow(app, windows, apps) {
  const id = app.umid?.toLowerCase(), exe = dockPath({ ...app, umid: null }, apps).toLowerCase(), name = fold(app.name);
  const own = windows.filter((w) => {
    const u = w.umid?.toLowerCase(), path = w.process.path?.toLowerCase() ?? "";
    if (/\.url$/i.test(app.path)) return path.includes("\\steamapps\\") && fold(w.title).startsWith(name); // a Steam game's shortcut says nothing of its program
    if (id && u) return u === id || (u.startsWith(id + ".") && !u.includes("_crx_")); // "Brave.Profile1", but not a web page installed as an app
    return !!path && path === exe;
  });
  return own.sort((a, b) => b.lastForegroundAt - a.lastForegroundAt)[0] ?? null;
}

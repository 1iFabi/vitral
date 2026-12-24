export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** Something in full screen covers this screen. */
export function covered(monitorId, windows) {
  return !!windows.filter((w) => w.monitor === monitorId && !w.isIconic).sort((a, b) => b.lastForegroundAt - a.lastForegroundAt)[0]?.isFullscreen;
}

/** The maximised window the pills float over on this screen; none while something is full screen in front. */
export function maximisedOn(monitorId, windows) {
  const here = windows.filter((w) => w.monitor === monitorId && !w.isIconic).sort((a, b) => b.lastForegroundAt - a.lastForegroundAt);
  return here[0]?.isFullscreen ? null : here.find((w) => w.isZoomed)?.id ?? null;
}

/** Same choice as the media widget: what plays now, else Windows' current player. */
export const currentPlayer = (players) => players.find((x) => x.playing && x.default) || players.find((x) => x.playing) || players.find((x) => x.default) || players[0] || null;

/** The window of the app that plays; of several (a browser), the one showing it, else the last one used. */
export function playerWindow({ umid, title }, windows) {
  const id = umid.toLowerCase();
  const own = windows.filter((w) => {
    const u = w.umid?.toLowerCase() ?? "";
    return u === id || u.startsWith(id + ".") || w.process.path?.toLowerCase().endsWith("\\" + id); // "Brave.Profile1"; classic apps play as "name.exe"
  });
  const shows = (w) => !!title && w.title.includes(title);
  return own.sort((a, b) => shows(b) - shows(a) || b.lastForegroundAt - a.lastForegroundAt)[0] ?? null;
}

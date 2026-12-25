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

/** What Vitral Glass wrote about Spotify (glass/src/song.rs). */
export function parseSong(text) {
  const [at, playing, since, turned, author, title, cover] = String(text ?? "").split("\n");
  return +at ? { at: +at, playing: playing === "1", since: +since, turned: +turned, author, title, cover: cover || null } : null;
}

const EPOCH = 11644473600000; // a Windows FILETIME counts from 1601
/** Seelen's players, with Spotify's as Vitral Glass sees it: Spotify tells Windows its pauses and songs up to 20 s late. */
export function believe(players, song, now = Date.now()) {
  if (!song || now - song.at > 5000) return players; // Vitral Glass or Spotify is closed
  return players.map((p) => {
    if (!/^spotify/i.test(p.umid)) return p;
    let { position, end, lastUpdatedTime } = p.timeline, told = lastUpdatedTime / 1e4 - EPOCH;
    if (told < song.turned) [position, end, told] = [0, 0, song.turned]; // still the last song's
    if (told < song.since) { // it stopped or went on after that
      if (!song.playing) position += (song.since - told) * 1e6;
      told = song.since;
    }
    return {
      ...p, playing: song.playing, timeline: { ...p.timeline, position, end, lastUpdatedTime: (told + EPOCH) * 1e4 },
      ...(song.title && { title: song.title, author: song.author, thumbnail: song.cover ?? (song.title === p.title ? p.thumbnail : null) }),
    };
  });
}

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

/** "[mm:ss.xx] words" lines, by time in seconds. */
export function parseLrc(text) {
  const lines = [];
  for (const row of (text || "").split("\n")) {
    const words = row.replace(/\[[^\]]*\]/g, "").trim();
    for (const [, m, s] of row.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)) lines.push({ at: m * 60 + +s, words });
  }
  return lines.sort((a, b) => a.at - b.at);
}
/** Index of the line being sung, -1 before the first. */
export const lineAt = (lines, t) => lines.findLastIndex((l) => l.at <= t);

const API = "https://lrclib.net/api/";
/** Sends artist, title and length to lrclib.net. Lines, or [] when it has none in time with the song. */
export async function fetchLyrics(artist, title, seconds) {
  const ask = async (path, query) => {
    const r = await fetch(API + path + "?" + new URLSearchParams(query), { signal: AbortSignal.timeout(15000) });
    if (r.status === 404) return null;
    if (!r.ok) throw new Error(`lrclib ${r.status}`);
    return r.json();
  };
  const exact = await ask("get", { artist_name: artist, track_name: title, duration: Math.round(seconds) });
  if (exact?.syncedLyrics) return parseLrc(exact.syncedLyrics);
  const plain = title.replace(/\s*[([-].*$/, "") || title; // "(feat. X)", "- Remastered"
  const others = (await ask("search", { artist_name: artist.split(/,|&/)[0].trim(), track_name: plain })) ?? [];
  const near = others.filter((x) => x.syncedLyrics && Math.abs(x.duration - seconds) < 4).sort((a, b) => Math.abs(a.duration - seconds) - Math.abs(b.duration - seconds))[0];
  return parseLrc(near?.syncedLyrics);
}

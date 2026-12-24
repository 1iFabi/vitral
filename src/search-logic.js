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

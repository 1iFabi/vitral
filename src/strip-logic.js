// Where each pill goes in the strip beside the dock. A side is a list from the screen's edge inwards; `gap` is the
// room before each pill, so when one grows, shrinks or hides the rest follow.
export const EDGE = 18, GAP = 8, SNAP = 14;
export const START = { left: [], right: [{ id: "menu", gap: EDGE }, { id: "clock", gap: GAP }, { id: "music", gap: GAP }] };
// A secondary screen has no bar and always shows them: music on one side, clock and tray icons on the other, so a laptop has room.
export const START_SECOND = { left: [{ id: "music", gap: EDGE }], right: [{ id: "clock", gap: EDGE }, { id: "menu", gap: GAP }] };
const least = (i) => (i ? GAP : EDGE);

/** x of every pill with a width, or null when a side is too short for its pills. `dock`: its left and right. */
export function arrange(state, widths, width, dock) {
  const xs = {};
  for (const side of ["left", "right"]) {
    const pills = state[side].filter((p) => widths[p.id]), gaps = pills.map((p, i) => Math.max(least(i), p.gap));
    let over = gaps.reduce((a, b) => a + b, 0) + pills.reduce((a, p) => a + widths[p.id], 0) - (side === "left" ? dock[0] : width - dock[1]) + GAP;
    if (pills.length) for (let i = pills.length - 1; i >= 0 && over > 0; i--) { // the dock grew: close the gaps nearest to it first
      const take = Math.min(over, gaps[i] - least(i));
      gaps[i] -= take; over -= take;
    }
    if (pills.length && over > 0) return null;
    let at = 0;
    pills.forEach((p, i) => {
      at += gaps[i];
      xs[p.id] = side === "left" ? at : width - at - widths[p.id];
      at += widths[p.id];
    });
  }
  return xs;
}

/** The new state after the user drops a pill: `xs` is where everything is on screen now. */
export function settle(state, xs, widths, width, dock) {
  const next = { left: [], right: [] }, middle = (dock[0] + dock[1]) / 2;
  const far = (side, id) => (side === "left" ? xs[id] : width - xs[id] - widths[id]);
  for (const side of ["left", "right"]) {
    const ids = Object.keys(xs).filter((id) => (xs[id] + widths[id] / 2 < middle) === (side === "left"));
    ids.sort((a, b) => far(side, a) + widths[a] / 2 - far(side, b) - widths[b] / 2);
    let at = 0;
    ids.forEach((id, i) => {
      let gap = Math.max(least(i), far(side, id) - at);
      if (gap - least(i) < SNAP) gap = least(i);
      next[side].push({ id, gap });
      at += gap + widths[id];
    });
    for (const p of state[side]) if (!(p.id in xs)) next[side].push({ id: p.id, gap: GAP }); // hidden now, e.g. nothing plays
  }
  return next;
}

/** What was saved, if it still names every pill once. */
export function restore(text, start = START) {
  try {
    const s = JSON.parse(text), all = [...s.left, ...s.right];
    if (all.map((p) => p.id).sort().join() === "clock,menu,music" && all.every((p) => Number.isFinite(p.gap))) return s;
  } catch { /* nothing saved, or damaged */ }
  return start;
}

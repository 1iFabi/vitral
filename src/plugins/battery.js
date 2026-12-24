if (!batteries.length) return null;
const level = Math.round(batteries.reduce((n, b) => n + b.percentage, 0) / batteries.length);
return Group({
  style: { display: "grid", placeItems: "center", height: "17px", padding: "0 7px", borderRadius: "6px", fontSize: "0.85em", lineHeight: 1, fontWeight: 800, color: "var(--lc-on-accent)", backgroundColor: level <= 20 ? "#ff8a80" : "var(--lc-accent)" },
  content: String(level),
});

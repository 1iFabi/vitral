const ring = (usage) => {
  const n = Math.round(Math.min(100, Math.max(0, usage)));
  return Group({
    style: { display: "flex", alignItems: "center", gap: "6px" },
    content: [
      Group({
        style: { width: "16px", height: "16px", borderRadius: "50%", backgroundImage: "conic-gradient(var(--lc-accent) " + n + "%, color-mix(in oklch, currentColor 22%, transparent) 0)", maskImage: "radial-gradient(closest-side, transparent 68%, #000 72%)" },
        content: "",
      }),
      Group({ style: { minWidth: "2.3em" }, content: n + "%" }), // the music beside it must not move with every digit
    ],
  });
};
return Group({
  style: { display: "flex", alignItems: "center", gap: "10px", fontVariantNumeric: "tabular-nums" },
  content: [
    cores.length ? ring(cores.reduce((sum, c) => sum + c.usage, 0) / cores.length) : null,
    gpus.length ? ring(Math.max(...gpus.map((g) => g.usage))) : null, // a laptop has two: the busiest one
  ],
});

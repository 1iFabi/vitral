// the global date format is "h:mm A | ddd D"; any other format is shown as it is
const [time, day] = date.split(" | ");
if (!day) return date;
const [clock, half] = time.split(" ");
const parts = day.split(" ");
const number = parts.pop();
return Group({
  style: { display: "flex", alignItems: "center", gap: "5px", fontVariantNumeric: "tabular-nums" },
  content: [
    Group({ style: { fontWeight: 800 }, content: clock }),
    half ? Group({ style: { fontWeight: 500, opacity: 0.7 }, content: half }) : null,
    Group({ style: { opacity: 0.6 }, content: "•" }),
    parts.join(" "),
    Group({ style: { color: "var(--lc-label)", fontWeight: 800 }, content: number }),
  ],
});

const ctx = canvas.getContext("2d"), u = canvas.width / 24;
ctx.strokeStyle = "__ACCENT__";
ctx.lineWidth = 1.5 * u;
for (const x of [5, 13.5]) for (const y of [5, 13.5]) {
  ctx.beginPath();
  ctx.roundRect(x * u, y * u, 5.5 * u, 5.5 * u, 1.4 * u);
  ctx.stroke();
}

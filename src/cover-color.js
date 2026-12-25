/** The strongest colour of a picture (RGBA bytes) as #rrggbb; plain grey when it has none. */
export function coverColor(data) {
  const bins = Array.from({ length: 24 }, () => [0, 0, 0, 0]);
  let vivid = 0;
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b] = [data[i], data[i + 1], data[i + 2]], max = Math.max(r, g, b), c = max - Math.min(r, g, b);
    if (c < 24) continue; // the noise of a black and white photo
    vivid++;
    const h = (max === r ? (g - b) / c + 6 : max === g ? (b - r) / c + 2 : (r - g) / c + 4) % 6, bin = bins[Math.floor(h * 4) % 24];
    bin[0] += r * c; bin[1] += g * c; bin[2] += b * c; bin[3] += c;
  }
  if (vivid < data.length / 4 / 40) return "#808080";
  const top = bins.reduce((a, b) => (b[3] > a[3] ? b : a));
  return "#" + top.slice(0, 3).map((v) => Math.round(v / top[3]).toString(16).padStart(2, "0")).join("");
}

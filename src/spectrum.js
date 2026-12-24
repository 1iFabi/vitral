/** Bar levels 0..1 from mono PCM samples: Hann window, radix-2 FFT, log-spaced bands. */
export function spectrum(samples, bars, rate = 48000) {
  const n = 1 << Math.floor(Math.log2(samples.length || 1));
  if (n < 64) return new Array(bars).fill(0);
  const re = new Float64Array(n), im = new Float64Array(n);
  for (let i = 0, j = 0; i < n; i++) {
    re[j] = samples[i] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / (n - 1)));
    let b = n >> 1;
    while (j & b) { j ^= b; b >>= 1; }
    j |= b;
  }
  for (let s = 2; s <= n; s <<= 1) {
    const h = s / 2;
    for (let k = 0; k < h; k++) {
      const c = Math.cos((-2 * Math.PI * k) / s), d = Math.sin((-2 * Math.PI * k) / s);
      for (let i = k; i < n; i += s) {
        const r = re[i + h] * c - im[i + h] * d, m = re[i + h] * d + im[i + h] * c;
        re[i + h] = re[i] - r; im[i + h] = im[i] - m; re[i] += r; im[i] += m;
      }
    }
  }
  const mag = (f) => { // linear interpolation between bins: the lowest bars are narrower than one
    const i = Math.min(n / 2 - 2, Math.floor(f)), t = f - i;
    return Math.hypot(re[i], im[i]) * (1 - t) + Math.hypot(re[i + 1], im[i + 1]) * t;
  };
  const lo = 45, hi = 14000, out = [];
  for (let b = 0; b < bars; b++) {
    const f0 = (lo * (hi / lo) ** (b / bars) * n) / rate, f1 = (lo * (hi / lo) ** ((b + 1) / bars) * n) / rate;
    let peak = mag(f0);
    for (let i = Math.ceil(f0); i <= f1; i++) peak = Math.max(peak, mag(i));
    // music falls off towards the treble, so the top bands get up to 18 dB back
    const db = 20 * Math.log10((peak * 4) / n + 1e-9) + (18 * b) / bars;
    out.push(Math.max(0, Math.min(1, (db + 58) / 52)));
  }
  return out;
}

import assert from "node:assert";
import { spectrum } from "../src/spectrum.js";
const bars = 160, tone = (f, a = 0.5) => Array.from({ length: 2048 }, (_, i) => a * Math.sin((2 * Math.PI * f * i) / 48000));
for (const f of [100, 440, 1000, 5000]) {
  const s = spectrum(tone(f), bars), top = Math.max(...s), at = s.map((v, i) => [v, i]).filter(([v]) => v === top).map(([, i]) => i);
  const want = (bars * Math.log(f / 45)) / Math.log(14000 / 45);
  assert(at.some((i) => Math.abs(i - want) < 14), `${f} Hz peaks at ${at}, expected near ${want.toFixed(0)}`);
}
assert(spectrum(new Array(2048).fill(0), bars).every((v) => v === 0), "silence is flat");
assert.equal(spectrum([], bars).length, bars);
console.log("spectrum ok");

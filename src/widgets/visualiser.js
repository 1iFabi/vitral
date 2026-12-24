import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import { boot, root } from "../common.js";
import { spectrum } from "../spectrum.js";

root.innerHTML = "<canvas></canvas>";
const cv = root.firstChild, ctx = cv.getContext("2d");
let slot = 12, target = [], level = [], heard = 0, running = false, last = 0, loud = 0;

function frame(t) {
  const alive = Date.now() - heard < 4000;
  root.classList.toggle("on", alive);
  if (!alive && level.every((v) => v < 0.004)) { ctx.clearRect(0, 0, cv.width, cv.height); running = false; return; }
  requestAnimationFrame(frame);
  if (t - last < 32) return;
  last = t;
  const k = devicePixelRatio, W = Math.round(cv.clientWidth * k), H = Math.round(cv.clientHeight * k);
  if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
  ctx.clearRect(0, 0, W, H);
  ctx.fillStyle = getComputedStyle(root).getPropertyValue("--lc-accent");
  ctx.beginPath();
  const s = W / target.length, w = Math.max(1, Math.round(s * 0.42));
  target.forEach((v, i) => {
    const now = level[i] ?? 0, goal = alive ? v : 0;
    level[i] = now + (goal - now) * (goal > now ? 0.55 : 0.18);
    const h = Math.max(w * 1.6, level[i] * H);
    ctx.roundRect(Math.round(i * s + (s - w) / 2), H - h, w, h, w / 2);
  });
  ctx.fill();
}
boot({ w: 1920, h: 118, x: 0, y: -0.001, full: true }, (cfg) => { slot = { wide: 18, normal: 12, fine: 9 }[cfg.density] ?? 12; }).then(async () => {
  await subscribe(SeelenEvent.MediaWaveform, ({ payload }) => {
    const bars = Math.max(24, Math.round(innerWidth / slot));
    if (level.length !== bars) level = new Array(bars).fill(0);
    const peak = payload.samples.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
    if (peak < 0.0005) return;
    loud = Math.max(peak, loud * 0.99); // auto gain: quiet players fill the bars too
    heard = Date.now();
    target = spectrum(payload.samples.map((v) => (v * 0.7) / loud), bars);
    if (!running) { running = true; requestAnimationFrame(frame); }
  });
  await invoke(SeelenCommand.GetMediaWaveform); // Seelen only opens the audio capture once somebody asks
});

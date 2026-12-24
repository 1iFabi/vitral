import { boot, esc, root, shapePath } from "../common.js";
import { WEATHER } from "../generated.js";

// WeatherSource.qml: WMO code -> Material symbol, and its wording
const symbol = (c, night) => c === 0 ? (night ? "clear_night" : "clear_day") : c <= 3 ? (night ? "partly_cloudy_night" : "partly_cloudy_day")
  : c <= 48 ? "foggy" : c <= 67 ? "rainy" : c <= 77 ? "weather_snowy" : c <= 82 ? "rainy" : c <= 86 ? "weather_snowy" : "thunderstorm";
const WORDS = [[0, "Despejado", "Clear"], [1, "Mayormente despejado", "Mostly clear"], [2, "Parcialmente nublado", "Partly cloudy"], [3, "Nublado", "Overcast"], [48, "Niebla", "Fog"], [57, "Llovizna", "Drizzle"], [67, "Lluvia", "Rain"], [77, "Nieve", "Snow"], [82, "Chubascos", "Showers"], [86, "Nevadas", "Snow showers"], [99, "Tormenta", "Thunderstorm"]];
let cfg = {}, lang = "es", report = null, error = false, timer, run = 0;
root.className = "tonal";

function draw() {
  const es = lang.startsWith("es"), word = report && WORDS.find((x) => report.code <= x[0]);
  const sym = report ? symbol(report.code, !report.day) : "cloud";
  const parts = WEATHER[sym].map(([role, d], i, all) => `<path class="${role}" d="${d}" style="animation-delay:${role === "flake" ? -3 * i / all.length : role === "drop" ? -1.2 * i / all.length : 0}s"/>`).join("");
  const desc = word ? word[es ? 1 : 2] : error ? (es ? "Clima no disponible" : "Weather unavailable") : (es ? "Buscando clima" : "Fetching weather");
  root.innerHTML = `<div class="sky"><svg class="shape" viewBox="0 0 60 60"><path d="${shapePath("cookie9", 60)}"/></svg>
    <svg class="ico ${sym === "clear_day" ? "spin" : sym === "clear_night" ? "rock" : ""}" viewBox="0 0 24 24">${parts}</svg></div>
    <div class="txt"><div class="temp round">${report ? Math.round(report.temp) + "°" : "–"}</div><div class="desc dim ellipsis" title="${esc(report?.place)}">${esc(desc)}</div></div>`;
}
async function get(url) {
  const r = await fetch(url, { signal: AbortSignal.timeout(15000) });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.json();
}
async function refresh() {
  const id = ++run;
  clearTimeout(timer);
  try {
    const g = await get(`https://geocoding-api.open-meteo.com/v1/search?count=1&name=${encodeURIComponent(cfg.city)}`);
    const p = g.results?.[0];
    if (!p) throw new Error("city not found");
    const f = await get(`https://api.open-meteo.com/v1/forecast?latitude=${p.latitude}&longitude=${p.longitude}&current=temperature_2m,weather_code,is_day${cfg.units === "f" ? "&temperature_unit=fahrenheit" : ""}`);
    if (id !== run) return; // the city changed meanwhile
    report = { temp: f.current.temperature_2m, code: f.current.weather_code, day: f.current.is_day === 1, place: p.name };
    error = false;
  } catch (e) {
    if (id !== run) return;
    console.warn("vitral weather:", e);
    error = true; // an old reading stays up
  }
  draw();
  timer = setTimeout(refresh, error ? 60000 : 20 * 60000);
}
draw();
boot({ w: 196, h: 96, zoom: 1.224, x: 108, y: 368 }, (c, l) => {
  const changed = c.city !== cfg.city || c.units !== cfg.units;
  cfg = c; lang = l;
  if (changed) { report = null; refresh(); }
  draw();
});

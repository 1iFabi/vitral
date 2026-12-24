import { boot, root, shapePath } from "../common.js";
// ClockWidget.qml, variant "analog", on its own 212 grid
const C = 106, R = C - 12;
let seconds = false;
root.className = "tonal";
function build() {
  let dots = "";
  for (let i = 0; i < 12; i++) {
    if (i === 3) continue; // the date window sits here
    const a = (i / 12) * 2 * Math.PI, big = i % 3 === 0;
    dots += `<circle class="dot${big ? " big" : ""}" r="${big ? 3.5 : 2}" cx="${C + Math.sin(a) * (R - 16)}" cy="${C - Math.cos(a) * (R - 16)}"/>`;
  }
  root.innerHTML = `<svg viewBox="0 0 212 212" role="img"><path class="face" transform="translate(12 12)" d="${shapePath("cookie12", R * 2)}"/>${dots}
    <rect class="win" x="${C + R - 22 - 28}" y="${C - 11}" width="28" height="22" rx="8"/><text class="round" x="${C + R - 36}" y="${C + 0.5}"></text>
    <line class="hour" x1="${C}" x2="${C}" y1="${C}" y2="${C - R * 0.52 + 11}"/><line class="min" x1="${C}" x2="${C}" y1="${C}" y2="${C - R * 0.8 + 6}"/>
    <circle class="hub" cx="${C}" cy="${C}" r="7"/><circle class="sec" r="5" cx="${C}" cy="${C - R + 3}" fill="var(--lc-accent)"/></svg>`;
}
build();
const $ = (s) => root.querySelector(s);
function tick() {
  const n = new Date(), h = n.getHours(), m = n.getMinutes(), s = n.getSeconds();
  $(".hour").setAttribute("transform", `rotate(${((h % 12) + m / 60) * 30} ${C} ${C})`);
  $(".min").setAttribute("transform", `rotate(${(m + s / 60) * 6} ${C} ${C})`);
  $(".sec").setAttribute("transform", `rotate(${s * 6} ${C} ${C})`);
  $(".sec").style.display = seconds ? "" : "none";
  $("text").textContent = n.getDate();
}
setInterval(tick, 1000);
boot({ w: 212, h: 212, x: -93, y: 272 }, (cfg) => { seconds = cfg.seconds === true; tick(); });

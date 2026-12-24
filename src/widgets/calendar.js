import { boot, icon, root, shapePath } from "../common.js";
let lang = "es", offset = 0, mondayFirst = true, drawn = "";

function draw() {
  const now = new Date(), first = new Date(now.getFullYear(), now.getMonth() + offset, 1);
  const lead = (first.getDay() + (mondayFirst ? 6 : 0)) % 7;
  const day = (i) => new Date(first.getFullYear(), first.getMonth(), 1 - lead + i);
  let cells = "";
  for (let i = 0; i < 7; i++) {
    const d = day(i);
    cells += `<div class="wd ${d.getDay() % 6 ? "dim" : "we"}">${d.toLocaleDateString(lang, { weekday: "narrow" })}</div>`;
  }
  for (let i = 0; i < 42; i++) {
    const d = day(i), today = d.toDateString() === now.toDateString();
    cells += `<div class="d${d.getMonth() !== first.getMonth() ? " other" : ""}${today ? " today" : ""}">${today ? `<svg viewBox="0 0 38 38"><path d="${shapePath("pentagon", 38)}"/></svg>` : ""}${d.getDate()}</div>`;
  }
  root.innerHTML = `<div class="month"><div class="head"><b>${first.toLocaleDateString(lang, { month: "long" })}</b><span class="dim">${first.getFullYear()}</span>
    <div class="nav">${offset ? `<button data-go="0" aria-label="Hoy">${icon("today", 18)}</button>` : ""}<button data-go="-1" aria-label="Mes anterior">${icon("chevron_left", 20)}</button><button data-go="1" aria-label="Mes siguiente">${icon("chevron_right", 20)}</button></div></div>
    <div class="grid">${cells}</div></div>`;
  drawn = now.toDateString();
}
root.addEventListener("click", (e) => {
  const b = e.target.closest("[data-go]");
  if (b) { offset = +b.dataset.go ? offset + +b.dataset.go : 0; draw(); }
});
setInterval(() => { if (drawn !== new Date().toDateString()) draw(); }, 30000);
boot({ w: 300, h: 306, zoom: 0.8, x: 108, y: 110 }, (cfg, l) => { lang = l; mondayFirst = cfg.mondayFirst !== false; draw(); });

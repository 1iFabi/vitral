// Clock, music and system menu as glass pills at the bottom right of a screen covered by a maximised window.
// With no maximised window the bar shows them at the top, so these hide. A secondary screen has no bar: like Windows,
// it always gets the clock; also the music and the tray icons the user keeps out of the tray.
import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
import { core } from "@seelen-ui/lib/tauri";
import { ICONS } from "./generated.js";
import { followPlayers } from "./song.js";
import { covered, currentPlayer, esc, maximisedOn } from "./status-logic.js";
import { arrange, EDGE, restore, settle, START, START_SECOND } from "./strip-logic.js";

const RIGHT = 18, BOTTOM = 48, BESIDE_DOCK = 8, SHADOW = 14; // CSS px; SHADOW is the room around the pills, as in ontop.css
const NATIVE_ICONS = ["7820ae73", "7820ae74", "7820ae75"].map((x) => x + "-23e3-4229-82c1-e41cb67d5b9c"); // volume, network, battery
const icon = (name, size = 20) => `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="currentColor" aria-hidden="true"><path d="${ICONS[name]}"/></svg>`;
const es = navigator.language.startsWith("es"), t = (a, b) => (es ? a : b);
const button = (attrs, name, body) => `<button ${attrs} title="${esc(name)}" aria-label="${esc(name)}">${body}</button>`;

export async function startStatus() {
  const widget = Widget.self, root = document.getElementById("root"), data = {};
  root.innerHTML = '<div class="pill music" hidden></div><div class="pill clock"></div><div class="pill menu"></div>';
  const [music, clock, menu] = root.children, shown = new Map();
  let monitor = null, app = null, output = null, player = null, rect = "", visible = false;

  const strip = () => screen.availHeight < screen.height; // maximised windows end above the dock
  const bottomGap = () => (app && !strip() ? BOTTOM : BESIDE_DOCK);

  // In the strip the pills lie along its whole length, each where the user left it. The window then covers the dock
  // too, so it lets the mouse through except over a pill.
  const PILLS = { music, clock, menu };
  let pillsAt = START, dock = null, drag = null, dragged = false, solid = null, told = null, telling = Promise.resolve(), left = 0;
  const second = () => !!monitor && !monitor.isPrimary;
  const home = () => (second() ? START_SECOND : START), saved = () => (second() ? "vitral-pills-2" : "vitral-pills");
  const across = () => monitor.rect.right / monitor.scaleFactor - monitor.rect.left / monitor.scaleFactor;
  const inRow = () => root.classList.contains("row");
  const dockAt = () => dock ?? [across() / 2 - 240, across() / 2 + 240];
  const widths = () => ({ music: music.hidden ? 0 : 228, clock: 118, menu: menu.offsetWidth });
  function resize() {
    root.classList.toggle("second", second());
    if (second()) root.classList.toggle("row", strip()); // outside the row its menu is hidden and has no width
    const w = widths(), xs = strip() && (second() || (app && w.menu)) ? arrange(pillsAt, w, across(), dockAt()) : null;
    root.classList.toggle("row", !!xs);
    if (!xs) {
      for (const p of root.children) p.style.left = "";
      return through(false);
    }
    if (drag?.moving) return;
    for (const [id, p] of Object.entries(PILLS)) p.style.left = `${xs[id] ?? 0}px`;
    tell(xs, w);
  }
  function tell(xs, w) { // Vitral Glass draws there
    const text = Object.keys(xs).map((id) => `${xs[id]},${w[id]}`).join(";");
    if (text === told) return;
    told = text;
    telling = telling.then(() => invoke(SeelenCommand.WriteFile, { filename: second() ? `pills_${monitor.rect.left}_${monitor.rect.top}` : "pills", content: text })).catch(console.error); // one at a time: the last one must win
  }
  function through(yes) {
    if (solid !== !yes) { solid = !yes; widget.window.setIgnoreCursorEvents(yes); }
  }
  function overPill(x, y) {
    const k = monitor.scaleFactor, at = [(x - left) / k, y / k - (monitor.rect.bottom / k - BESIDE_DOCK - 40)];
    return [...root.children].some((p) => p.offsetWidth && at[0] >= p.offsetLeft && at[0] < p.offsetLeft + p.offsetWidth && at[1] >= 0 && at[1] < 40);
  }
  root.addEventListener("pointerdown", (e) => {
    const pill = e.target.closest(".pill");
    dragged = false;
    if (e.button === 0 && pill && inRow()) drag = { pill, from: e.clientX, x: pill.offsetLeft, moving: false };
  });
  root.addEventListener("pointermove", (e) => {
    if (!drag) return;
    if (!drag.moving) {
      if (Math.abs(e.clientX - drag.from) < 6) return;
      drag.moving = dragged = true;
      drag.pill.setPointerCapture(e.pointerId);
      drag.pill.classList.add("drag"); // it wears its own glass meanwhile
      const xs = here();
      delete xs[drag.pill.classList[1]];
      tell(xs, widths());
    }
    drag.pill.style.left = `${Math.min(across() - EDGE - drag.pill.offsetWidth, Math.max(EDGE, drag.x + e.clientX - drag.from))}px`;
  });
  const here = () => Object.fromEntries(Object.entries(PILLS).filter(([, p]) => p.offsetWidth).map(([id, p]) => [id, p.offsetLeft]));
  function drop(e) {
    if (!drag) return;
    const { pill, moving } = drag, w = widths();
    drag = null;
    if (!moving) return;
    pill.classList.remove("drag");
    const next = settle(pillsAt, here(), w, across(), dockAt());
    if (e.type === "pointerup" && arrange(next, w, across(), dockAt())) { // else that side has no room for it: back it goes
      pillsAt = next;
      localStorage.setItem(saved(), JSON.stringify(next));
    }
    resize();
  }
  root.addEventListener("pointerup", drop);
  root.addEventListener("pointercancel", drop);
  addEventListener("dragstart", (e) => e.preventDefault());

  function show(pill, parts) {
    if (pill.matches(":active")) return; // replacing a pressed button would lose its click
    const old = shown.get(pill) ?? [];
    shown.set(pill, parts);
    pill.hidden = !parts.length;
    while (pill.children.length > parts.length) pill.lastChild.remove();
    parts.forEach((html, i) => { // only what changed: some tray icons change every second
      if (html === old[i]) return;
      const now = pill.children[i], next = document.createRange().createContextualFragment(html).firstChild;
      if (!now) return pill.append(next);
      const was = now.querySelector("img"), img = next.querySelector("img");
      if (was && img) { was.src = img.src; img.replaceWith(was); } // keeps the old picture until the new one has loaded
      now.replaceWith(next);
    });
  }
  function drawClock() {
    const now = new Date(), h = now.getHours(), day = now.toLocaleDateString(navigator.language, { weekday: "short" }).replace(/\.?$/, es ? "." : "");
    show(clock, [`<button data-open="calendar-popup" title="${now.toLocaleDateString(navigator.language, { dateStyle: "full" })}"><b>${h % 12 || 12}:${String(now.getMinutes()).padStart(2, "0")}</b><span class="day">${day} ${now.getDate()}</span></button>`]);
  }
  (function tick() { drawClock(); setTimeout(tick, 60000 - (Date.now() % 60000) + 50); })();
  function drawMusic() {
    player = currentPlayer(data.players ?? []);
    if (!player) return show(music, []);
    const name = [player.author, player.title].filter(Boolean).join(" - ");
    const cover = player.thumbnail ? `<img src="${esc(`${core.convertFileSrc(player.thumbnail)}?v=${encodeURIComponent(name)}`)}" alt="">` : icon("music_note");
    show(music, [button('class="song" data-open="media-popup"', name, `${cover}<span>${esc(player.title || name)}</span>`), button('class="play" data-play', player.playing ? t("Pausar", "Pause") : t("Reproducir", "Play"), icon(player.playing ? "pause" : "play_arrow", 18))]);
  }

  function draw() {
    const { tray = [], notifications = [], mode, adapters = [], online, bluetooth = [], devices = [[], []], batteries = [] } = data;
    output = devices[1].find((d) => d.isDefaultMultimedia);
    const wifi = adapters.find((a) => a.isDefault)?.type === "IEEE80211", n = notifications.length;
    const level = batteries.length ? Math.round(batteries.reduce((s, b) => s + b.percentage, 0) / batteries.length) : null;
    const icons = tray.filter((i) => i.isVisible && i.isPromoted && i.iconPath && !NATIVE_ICONS.includes(i.guid)).map((i) => {
      const src = esc(`${core.convertFileSrc(i.iconPath)}?v=${i.iconImageHash}`);
      return button(`data-tray="${esc(i.sessionId)}"`, i.tooltip, i.isGlyph ? `<div class="mask" style="--i:url('${src}')"></div>` : `<img src="${src}" alt="">`);
    });
    show(menu, second() ? icons : [
      ...icons,
      button('data-open="system-tray"', t("Bandeja", "Tray"), icon("expand_less")),
      button('data-open="notifications"', t("Notificaciones", "Notifications"), icon(mode && mode !== "All" ? "snooze" : "notifications") + (n ? `<span class="badge">${n > 99 ? "99+" : n}</span>` : "")),
      button('data-open="network-popup"', t("Red", "Network"), icon(!online ? "wifi_off" : wifi ? "wifi" : "lan")),
      button('data-open="bluetooth-popup"', "Bluetooth", icon(bluetooth.some((d) => d.connected) ? "bluetooth_connected" : "bluetooth")),
      output ? button('class="vol" data-open="media-popup"', t("Volumen", "Volume"), icon(output.muted ? "volume_off" : "volume_up") + `<span>${Math.round(output.volume * 100)}</span>`) : "",
      level === null ? "" : button("data-power", t("Batería", "Battery"), `<div class="battery${level <= 20 ? " low" : ""}">${level}</div>`),
      button('data-open="quick-settings"', t("Ajustes rápidos", "Quick settings"), icon("tune")),
    ].filter(Boolean));
  }

  async function place() {
    if (!monitor) return;
    const k = monitor.scaleFactor, { right, bottom } = monitor.rect;
    const w = inRow() ? right - monitor.rect.left : Math.ceil((root.offsetWidth + 2 * SHADOW) * k), h = Math.ceil((root.offsetHeight + 2 * SHADOW) * k);
    const x = right - (inRow() ? 0 : Math.round((RIGHT - SHADOW) * k)), y = bottom - Math.round((bottomGap() - SHADOW) * k);
    left = x - w;
    if (rect === (rect = [x, y, w, h].join())) return;
    fits();
    const mine = rect, set = () => widget.setPosition({ left: x - w, top: y - h, right: x, bottom: y });
    await set();
    setTimeout(async () => { // Windows rescales it on its way to a screen with another scale
      if (rect !== mine) return;
      await set();
      root.style.visibility = "";
    }, 400);
  }
  // Windows pushes it up when the dock reserves its strip again, as after a game in full screen
  let pushed;
  widget.onMoved((e) => {
    clearTimeout(pushed);
    pushed = setTimeout(() => {
      const [, y, , h] = rect.split(",").map(Number);
      if (rect && (e.payload ?? e).y !== y - h) { rect = ""; place(); }
    }, 300);
  });
  // Out of sight while the window is still too narrow for the pills
  function fits() { root.style.visibility = !inRow() && innerWidth + 1 < root.offsetWidth + SHADOW ? "hidden" : ""; }
  addEventListener("resize", fits);
  const grown = new ResizeObserver(() => { if (monitor) { resize(); place(); } }); // the menu's width follows the tray's icons
  for (const el of [root, music, menu]) grown.observe(el);

  function tint() {
    const c = data.colors?.[app];
    if (!c) return document.documentElement.style.removeProperty("--window-gradient");
    const { r, g, b } = c.bottom.at(-2); // near the pill; the side edges can carry Windows' accent border
    document.documentElement.style.setProperty("--window-gradient", `linear-gradient(rgb(${r} ${g} ${b}) 0 0)`);
  }

  // Vitral Glass (glass/) stamps this file while it draws the real glass under the pills: when, and each screen's dock: "left,top,dock's left,dock's right"
  async function live() {
    const [at, ...docks] = visible ? String(await invoke(SeelenCommand.ReadFile, { filename: "glass" }).catch(() => 0)).split(" ") : [0];
    const [, , l, r] = docks.map((d) => d.split(",").map(Number)).find(([x, y]) => x === monitor?.rect.left && y === monitor.rect.top) ?? [];
    if (r > l && dock?.join() !== [l, r].map((v) => v / monitor.scaleFactor).join()) {
      dock = [l, r].map((v) => v / monitor.scaleFactor);
      resize();
      place();
    }
    document.documentElement.classList.toggle("live", Date.now() / 1000 - at < 5);
  }
  setInterval(live, 700);

  async function update() {
    const was = monitor?.isPrimary;
    monitor = data.monitors?.find((m) => m.id === widget.decoded.monitorId) ?? null;
    if (monitor && monitor.isPrimary !== was) { // each kind of screen has its own pills and places
      pillsAt = restore(localStorage.getItem(saved()), home());
      told = null;
      draw();
    }
    app = monitor && maximisedOn(monitor.id, data.windows ?? []);
    const wanted = !!app || (!!monitor && !monitor.isPrimary && !covered(monitor.id, data.windows ?? []));
    if (wanted) { tint(); resize(); await place(); }
    if (wanted === visible) return;
    visible = wanted;
    await live();
    await (visible ? widget.show() : widget.hide()); // not window.show(): the theme keeps [data-widget-hidden] blank
  }

  addEventListener("pointerup", () => setTimeout(() => { draw(); drawMusic(); drawClock(); }));
  root.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b || !monitor || dragged) return;
    if (b.dataset.tray) return invoke(SeelenCommand.SendSystemTrayIconAction, { id: b.dataset.tray, action: "LeftClick" });
    if ("play" in b.dataset) return invoke(SeelenCommand.MediaTogglePlayPause, { id: player.umid });
    if ("power" in b.dataset) return invoke(SeelenCommand.OpenFile, { path: "ms-settings:powersleep" });
    // over its button; the ones by the edge keep the pills' margin (half a panel is some 150 px)
    const k = monitor.scaleFactor, r = b.getBoundingClientRect(), at = left + (r.left + r.width / 2) * k, room = (RIGHT + 150) * k;
    const [alignX, x] = monitor.rect.right - at < room ? ["End", monitor.rect.right - RIGHT * k] : at - monitor.rect.left < room ? ["Start", monitor.rect.left + RIGHT * k] : ["Center", at];
    invoke(SeelenCommand.TriggerWidget, { payload: {
      id: (b.dataset.open === "media-popup" ? "@ifabi/vitral-" : "@seelen/") + b.dataset.open, alignX, alignY: "End",
      desiredPosition: { x: Math.round(x), y: Math.round(monitor.rect.bottom - (bottomGap() + root.offsetHeight + 8) * k) },
    } });
  });
  const tray = (action) => (e) => {
    const id = e.target.closest("[data-tray]")?.dataset.tray;
    if (id) invoke(SeelenCommand.SendSystemTrayIconAction, { id, action });
  };
  root.addEventListener("dblclick", tray("LeftDoubleClick"));
  root.addEventListener("auxclick", (e) => e.button === 1 && tray("MiddleClick")(e));
  const HOME = "vitral-pills-home";
  await widget.webview.listen(HOME, () => { localStorage.removeItem(saved()); pillsAt = home(); resize(); });
  addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (e.target.closest("[data-tray]") || !inRow() || pillsAt === home()) return tray("RightClick")(e);
    invoke(SeelenCommand.TriggerContextMenu, { forwardTo: null, menu: { identifier: crypto.randomUUID(), items: [
      { type: "Item", key: "home", label: t("Volver a su lugar", "Put the pills back"), icon: "IoReturnUpBack", callbackEvent: HOME },
    ] } });
  });
  root.addEventListener("wheel", (e) => {
    if (!output || !e.target.closest(".vol")) return;
    output.volume = Math.min(1, Math.max(0, output.volume - Math.sign(e.deltaY) * 0.02));
    invoke(SeelenCommand.SetVolumeLevel, { deviceId: output.id, level: output.volume, sessionId: null });
    draw();
  }, { passive: true });

  await subscribe(SeelenEvent.GlobalMouseMove, ({ payload: [x, y] }) => { if (visible && inRow() && !drag) through(!overPill(x, y)); });

  const C = SeelenCommand, E = SeelenEvent;
  const follow = async (key, command, event, then) => {
    await subscribe(event, ({ payload }) => { data[key] = payload; then(); });
    data[key] ??= await invoke(command).catch(console.error);
  };
  const heard = followPlayers((players) => { data.players = players; drawMusic(); }, () => visible);
  await Promise.all([
    follow("tray", C.GetSystemTrayIcons, E.SystemTrayChanged, draw),
    follow("notifications", C.GetNotifications, E.Notifications, draw),
    follow("mode", C.GetNotificationsMode, E.NotificationsModeChanged, draw),
    follow("adapters", C.GetNetworkAdapters, E.NetworkAdapters, draw),
    follow("online", C.GetNetworkInternetConnection, E.NetworkInternetConnection, draw),
    follow("bluetooth", C.GetBluetoothDevices, E.BluetoothDevicesChanged, draw),
    follow("devices", C.GetMediaDevices, E.MediaDevices, draw),
    follow("batteries", C.GetBatteries, E.BatteriesStatus, draw),
    follow("seelenPlayers", C.GetMediaSessions, E.MediaSessions, () => heard(data.seelenPlayers)),
    follow("monitors", C.SystemGetMonitors, E.SystemMonitorsChanged, () => { rect = ""; update(); }),
    follow("windows", C.GetUserAppWindows, E.UserAppWindowsChanged, update),
    follow("colors", C.GetUserAppWindowsColors, E.UserAppWindowsColorsChanged, () => visible && tint()),
  ]);
  heard(data.seelenPlayers ?? []);
  draw();
  drawMusic();
  await update();
  document.fonts.ready.then(place);
}

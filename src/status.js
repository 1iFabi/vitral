// Clock, music and system menu as glass pills at the bottom right of a screen covered by a maximised window.
// With no maximised window the bar shows them at the top, so these hide. A secondary screen has no bar: like Windows,
// it only gets the clock, and always.
import { invoke, SeelenCommand, SeelenEvent, subscribe, Widget } from "@seelen-ui/lib";
import { core } from "@seelen-ui/lib/tauri";
import { ICONS } from "./generated.js";
import { covered, currentPlayer, esc, maximisedOn } from "./status-logic.js";

const RIGHT = 18, BOTTOM = 48, BESIDE_DOCK = 8, SHADOW = 14; // CSS px; SHADOW is the room around the pills, as in ontop.css
const NATIVE_ICONS = ["7820ae73", "7820ae74", "7820ae75"].map((x) => x + "-23e3-4229-82c1-e41cb67d5b9c"); // volume, network, battery
const icon = (name, size = 20) => `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="currentColor" aria-hidden="true"><path d="${ICONS[name]}"/></svg>`;
const es = navigator.language.startsWith("es"), t = (a, b) => (es ? a : b);
const button = (attrs, name, body) => `<button ${attrs} title="${esc(name)}" aria-label="${esc(name)}">${body}</button>`;

export async function startStatus() {
  const widget = Widget.self, root = document.getElementById("root"), data = {};
  root.innerHTML = '<div class="pill music" hidden></div><div class="pill clock"></div><div class="pill menu"></div><button class="tab" data-mini></button>';
  const [music, clock, menu, tab] = root.children, shown = new Map();
  let monitor = null, app = null, output = null, player = null, rect = "", visible = false;

  let small = localStorage.getItem("vitral-hidden") === "1"; // hidden over every app until the user opens the tab
  tab.innerHTML = icon("chevron_left", 16);
  tab.title = tab.ariaLabel = t("Mostrar", "Show");
  const bottomGap = () => (app ? BOTTOM : BESIDE_DOCK);
  function resize() {
    root.classList.toggle("second", !monitor.isPrimary);
    root.classList.toggle("mini", monitor.isPrimary && !!app && small);
  }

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
    show(menu, [
      ...tray.filter((i) => i.isVisible && i.isPromoted && i.iconPath && !NATIVE_ICONS.includes(i.guid)).map((i) => {
        const src = esc(`${core.convertFileSrc(i.iconPath)}?v=${i.iconImageHash}`);
        return button(`data-tray="${esc(i.sessionId)}"`, i.tooltip, i.isGlyph ? `<div class="mask" style="--i:url('${src}')"></div>` : `<img src="${src}" alt="">`);
      }),
      button('data-open="system-tray"', t("Bandeja", "Tray"), icon("expand_less")),
      button('data-open="notifications"', t("Notificaciones", "Notifications"), icon(mode && mode !== "All" ? "snooze" : "notifications") + (n ? `<span class="badge">${n > 99 ? "99+" : n}</span>` : "")),
      button('data-open="network-popup"', t("Red", "Network"), icon(!online ? "wifi_off" : wifi ? "wifi" : "lan")),
      button('data-open="bluetooth-popup"', "Bluetooth", icon(bluetooth.some((d) => d.connected) ? "bluetooth_connected" : "bluetooth")),
      output ? button('class="vol" data-open="media-popup"', t("Volumen", "Volume"), icon(output.muted ? "volume_off" : "volume_up") + `<span>${Math.round(output.volume * 100)}</span>`) : "",
      level === null ? "" : button("data-power", t("Batería", "Battery"), `<div class="battery${level <= 20 ? " low" : ""}">${level}</div>`),
      button('data-open="quick-settings"', t("Ajustes rápidos", "Quick settings"), icon("tune")),
      button("data-mini", t("Ocultar", "Hide"), icon("chevron_right")),
    ].filter(Boolean));
  }

  async function place() {
    if (!monitor) return;
    const k = monitor.scaleFactor, { right, bottom } = monitor.rect;
    const w = Math.ceil((root.offsetWidth + (root.classList.contains("mini") ? 1 : 2) * SHADOW) * k), h = Math.ceil((root.offsetHeight + 2 * SHADOW) * k);
    const x = right - (root.classList.contains("mini") ? 0 : Math.round((RIGHT - SHADOW) * k)), y = bottom - Math.round((bottomGap() - SHADOW) * k);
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
  // Out of sight while the window is still too narrow for the pills
  function fits() { root.style.visibility = innerWidth + 1 < root.offsetWidth + SHADOW ? "hidden" : ""; }
  addEventListener("resize", fits);
  new ResizeObserver(place).observe(root);

  function tint() {
    const c = data.colors?.[app];
    if (!c) return document.documentElement.style.removeProperty("--window-gradient");
    const { r, g, b } = c.bottom.at(-2); // near the pill; the side edges can carry Windows' accent border
    document.documentElement.style.setProperty("--window-gradient", `linear-gradient(rgb(${r} ${g} ${b}) 0 0)`);
  }

  // Vitral Glass (glass/) stamps this file while it draws the real glass under the pills
  async function live() {
    const at = visible ? await invoke(SeelenCommand.ReadFile, { filename: "glass" }).catch(() => 0) : 0;
    document.documentElement.classList.toggle("live", Date.now() / 1000 - at < 5);
  }
  setInterval(live, 700);

  async function update() {
    monitor = data.monitors?.find((m) => m.id === widget.decoded.monitorId) ?? null;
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
    if (!b || !monitor) return;
    if (b.dataset.tray) return invoke(SeelenCommand.SendSystemTrayIconAction, { id: b.dataset.tray, action: "LeftClick" });
    if ("mini" in b.dataset) {
      small = !small;
      localStorage.setItem("vitral-hidden", small ? "1" : "0");
      resize();
      return place();
    }
    if ("play" in b.dataset) return invoke(SeelenCommand.MediaTogglePlayPause, { id: player.umid });
    if ("power" in b.dataset) return invoke(SeelenCommand.OpenFile, { path: "ms-settings:powersleep" });
    const k = monitor.scaleFactor;
    invoke(SeelenCommand.TriggerWidget, { payload: {
      id: (b.dataset.open === "media-popup" ? "@ifabi/vitral-" : "@seelen/") + b.dataset.open, alignX: "End", alignY: "End",
      desiredPosition: { x: Math.round(monitor.rect.right - RIGHT * k), y: Math.round(monitor.rect.bottom - (bottomGap() + root.offsetHeight + 8) * k) },
    } });
  });
  const tray = (action) => (e) => {
    const id = e.target.closest("[data-tray]")?.dataset.tray;
    if (id) invoke(SeelenCommand.SendSystemTrayIconAction, { id, action });
  };
  root.addEventListener("dblclick", tray("LeftDoubleClick"));
  root.addEventListener("auxclick", (e) => e.button === 1 && tray("MiddleClick")(e));
  addEventListener("contextmenu", (e) => { e.preventDefault(); tray("RightClick")(e); });
  root.addEventListener("wheel", (e) => {
    if (!output || !e.target.closest(".vol")) return;
    output.volume = Math.min(1, Math.max(0, output.volume - Math.sign(e.deltaY) * 0.02));
    invoke(SeelenCommand.SetVolumeLevel, { deviceId: output.id, level: output.volume, sessionId: null });
    draw();
  }, { passive: true });

  const C = SeelenCommand, E = SeelenEvent;
  const follow = async (key, command, event, then) => {
    await subscribe(event, ({ payload }) => { data[key] = payload; then(); });
    data[key] ??= await invoke(command).catch(console.error);
  };
  await Promise.all([
    follow("tray", C.GetSystemTrayIcons, E.SystemTrayChanged, draw),
    follow("notifications", C.GetNotifications, E.Notifications, draw),
    follow("mode", C.GetNotificationsMode, E.NotificationsModeChanged, draw),
    follow("adapters", C.GetNetworkAdapters, E.NetworkAdapters, draw),
    follow("online", C.GetNetworkInternetConnection, E.NetworkInternetConnection, draw),
    follow("bluetooth", C.GetBluetoothDevices, E.BluetoothDevicesChanged, draw),
    follow("devices", C.GetMediaDevices, E.MediaDevices, draw),
    follow("batteries", C.GetBatteries, E.BatteriesStatus, draw),
    follow("players", C.GetMediaSessions, E.MediaSessions, drawMusic),
    follow("monitors", C.SystemGetMonitors, E.SystemMonitorsChanged, () => { rect = ""; update(); }),
    follow("windows", C.GetUserAppWindows, E.UserAppWindowsChanged, update),
    follow("colors", C.GetUserAppWindowsColors, E.UserAppWindowsColorsChanged, () => visible && tint()),
  ]);
  draw();
  drawMusic();
  await update();
  document.fonts.ready.then(place);
}

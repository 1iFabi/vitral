//! Quick settings: separate pieces of glass that hang from the status island. And the icons of the tray.
use super::bar::{battery_glyph, battery_word, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use vitral_compose::{Align, TextStyle};
use vitral_core::date::{clock, minutes, Date};
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};
use vitral_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;
const TRAY_COLS: usize = 8;

fn tray(st: &State) -> Vec<usize> {
    st.tray.iter().enumerate().filter(|(_, i)| i.available()).map(|(i, _)| i).collect()
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

/// Take an icon out of the tray, or put it back.
pub fn toggle_pin(st: &State, key: &String) -> Act {
    let mut v = st.out_of_tray();
    let n = v.len();
    v.retain(|k| k != key);
    if v.len() == n {
        v.push(key.clone());
    }
    Act::Set(Rc::new(move |cfg| cfg.bar.tray_pins = Some(v.clone())))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect, size: f32) {
    let tip = tray_label(ui.st, i);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(size, size));
}
fn brightness(st: &State, ctx: Ctx) -> Option<&vitral_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(vitral_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(vitral_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

/// How high the top of a piece is at most, which is all there is of a closed one.
pub const HEAD: f32 = 54.0;
const CLOSED: f32 = 262.0;
const OPEN: f32 = 400.0;
const TOOL: f32 = 46.0;
/// How many networks are seen at once.
const NETWORKS: usize = 5;
/// When an evening and a night without messages are over.
const EVENING: i64 = 20 * 60;
const MORNING: i64 = 8 * 60;

/// Low screens leave more for the piece that is open.
fn head(ctx: Ctx) -> f32 {
    if ctx.h < 800.0 { 44.0 } else { HEAD }
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    if let Quick::Only(b) = q {
        let (w, h) = bead_size(st, ctx, b, true);
        return (w, h.min(ctx.h - 24.0));
    }
    let h = match q {
        Quick::Hidden => PAD * 2.0 - 4.0 + 28.0 + 4.0 + tray(st).len().div_ceil(TRAY_COLS).max(1) as f32 * 42.0,
        Quick::Tray(_) => (PAD * 2.0 + 48.0 + tray(st).len().max(1) as f32 * 46.0).min(500.0),
        // Shown in pieces, each with a size of its own.
        Quick::Main | Quick::Open(_) | Quick::Only(_) => 0.0,
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let mut a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Main | Quick::Open(_) => {}
        Quick::Only(b) => {
            let (st, ctx) = (ui.st, ui.ctx);
            let mut a = ui.p.area();
            // The same icon stands for the cable where there is no Wi-Fi.
            let name = if b == Bead::Wifi && st.net.wifi.is_none() { tr("Network") } else { bead_name(b) };
            let (value, warn) = value(st, ctx, b);
            let r = a.cut_top(head(ctx));
            heading(ui, r, glyph(st, b), name, &value, warn);
            a.cut_bottom(PAD);
            ui.out.body = Some((a.inset(PAD, 0.0), length(st, ctx, b)));
        }
        Quick::Hidden => {
            if tray(ui.st).is_empty() {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            }
            background(ui, &mut a);
        }
        Quick::Tray(hidden) => {
            let mut h = a.cut_top(36.0);
            a.cut_top(12.0);
            ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(if hidden { What::Quick(Quick::Hidden) } else { What::Settings(Page::Islands) }));
            h.cut_left(8.0);
            ui.text(tr("Show on the bar"), h, 15.0, 600, ui.c.text);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
    }
}

// The pieces.

/// All of them and where each one goes.
pub fn column(st: &State, ctx: Ctx, from: Rect, open: Option<Bead>) -> Vec<(Bead, Rect)> {
    let sizes = Bead::ALL.map(|b| bead_size(st, ctx, b, open == Some(b)));
    let (pieces, rest) = sizes.split_at(Bead::PIECES);
    let (switches, tools) = rest.split_at(Bead::SWITCHES);
    let open = Bead::ALL.iter().position(|b| Some(*b) == open);
    Bead::ALL.into_iter().zip(crate::layout::column(ctx, from, pieces, &[switches, tools], open)).collect()
}

pub fn bead_name(b: Bead) -> &'static str {
    match b {
        Bead::Sound => tr("Sound"),
        Bead::Light => tr("Display light"),
        Bead::Net => tr("Connection"),
        Bead::Power => tr("Power"),
        Bead::Quiet => tr("Quiet"),
        Bead::Saver => tr("Energy saver"),
        Bead::Night => tr("Night light"),
        Bead::Shot => tr("Screenshot"),
        Bead::Picker => tr("Colour picker"),
        Bead::Access => tr("Accessibility"),
        Bead::Settings => tr("Vitral settings"),
        Bead::Wifi => "Wi-Fi",
        Bead::Bluetooth => tr("Bluetooth"),
    }
}

/// What a piece changes without being opened.
pub fn level(st: &State, ctx: Ctx, b: Bead) -> Option<(Slide, f32)> {
    match b {
        Bead::Sound if !st.sound.device.is_empty() => Some((Slide::Volume, if st.sound.muted { 0.0 } else { st.sound.volume })),
        Bead::Light => brightness(st, ctx).map(|s| (Slide::Brightness(s.monitor), s.level)),
        _ => None,
    }
}

/// Who is listening, unless the microphone is muted.
fn listener(st: &State) -> Option<String> {
    st.in_use.microphone.first().filter(|_| st.sound.mic != Some(true)).map(|m| st.app_name(m))
}
fn until(st: &State) -> String {
    tr("Until {}").replace("{}", &clock(minutes(st.cfg.alerts.quiet_until), st.h24()))
}

/// For how long it can be quiet, and which of it is so now.
pub fn quiet(st: &State) -> Vec<(String, bool, Change)> {
    let (on, ends) = (st.cfg.alerts.do_not_disturb, st.cfg.alerts.quiet_until);
    let evening = Date::of(st.now).at(EVENING);
    // After midnight, tomorrow is when it gets light.
    let morning = Date::of(st.now - 5 * 3600).at(24 * 60 + MORNING);
    let hour = |t: i64| clock(minutes(t), st.h24());
    let hush = |on: bool, until: i64| -> Change { Rc::new(move |c| c.alerts.hush(on, until)) };
    let mut all = vec![(tr("Off").to_string(), !on, hush(false, 0))];
    let hours = on && ends != 0 && ends != evening && ends != morning;
    all.push((if hours { until(st) } else { tr("For 1 hour").into() }, hours, hush(true, st.now + 3600)));
    if st.now < evening {
        all.push((tr("Until {}").replace("{}", &hour(evening)), on && ends == evening, hush(true, evening)));
    }
    all.push((tr("Until tomorrow at {}").replace("{}", &hour(morning)), on && ends == morning, hush(true, morning)));
    all.push((tr("Until I turn it off").into(), on && ends == 0, hush(true, 0)));
    all
}

/// How things are, in a word or two, and whether that asks for attention.
fn value(st: &State, ctx: Ctx, b: Bead) -> (String, bool) {
    let calm = |s: &str| (s.to_string(), false);
    match b {
        Bead::Sound => match listener(st) {
            Some(app) => (tr("{} hears you").replace("{}", &app), true),
            None if st.sound.device.is_empty() => calm(tr("No output")),
            None if st.sound.muted => calm(tr("Muted")),
            None => calm(&percent(st.sound.volume)),
        },
        Bead::Light => match brightness(st, ctx) {
            Some(s) => calm(&percent(s.level)),
            None => calm(if st.pal.dark { tr("Dark") } else { tr("Light") }),
        },
        Bead::Net | Bead::Wifi if st.net.name.is_empty() => (tr("Not connected").into(), true),
        Bead::Net | Bead::Wifi if !st.net.online => (tr("No internet").into(), true),
        Bead::Net | Bead::Wifi => calm(&st.net.name),
        Bead::Bluetooth => calm(st.net.devices.iter().find(|d| d.connected).map_or("", |d| &d.name)),
        Bead::Power => match &st.battery {
            Some(b) => (battery_word(b).map_or(format!("{}%", b.percent), |s| format!("{}% · {s}", b.percent)), b.percent <= 20 && !b.plugged),
            None => calm(st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("")),
        },
        Bead::Quiet => match &st.cfg.alerts {
            a if a.do_not_disturb && a.quiet_until != 0 => calm(&until(st)),
            a if a.do_not_disturb => calm(tr("Do not disturb")),
            _ if focus(st) => calm(tr("Focus")),
            _ => calm(tr("Messages on")),
        },
        _ => calm(""),
    }
}
fn focus(st: &State) -> bool {
    st.timer.as_ref().is_some_and(|t| t.focus)
}

pub fn bead_size(st: &State, ctx: Ctx, b: Bead, open: bool) -> (f32, f32) {
    match b {
        Bead::Shot | Bead::Picker | Bead::Access | Bead::Settings => (TOOL, TOOL),
        // Two of them are as wide as a piece.
        Bead::Saver | Bead::Night => ((CLOSED - crate::layout::GAP) / 2.0, head(ctx)),
        _ if open => (OPEN, head(ctx) + length(st, ctx, b).min(most(b)) + PAD),
        _ => (CLOSED, head(ctx)),
    }
}

/// How long what is in an open piece is, and how much of that is seen at most: the rest is scrolled to.
fn length(st: &State, ctx: Ctx, b: Bead) -> f32 {
    rows(st, ctx, b).iter().map(|r| r.0).sum()
}
fn most(b: Bead) -> f32 {
    match b {
        // The switch and the networks.
        Bead::Net | Bead::Wifi | Bead::Bluetooth => (1 + NETWORKS) as f32 * 48.0,
        _ => f32::INFINITY,
    }
}

fn glyph(st: &State, b: Bead) -> char {
    match b {
        Bead::Sound => volume_glyph(st),
        Bead::Light => g::SUN,
        Bead::Net | Bead::Wifi => net_glyph(st),
        Bead::Bluetooth => g::BLUETOOTH,
        Bead::Saver => g::LEAF[st.saver as usize],
        Bead::Night => g::NIGHT_LIGHT[(st.night == Some(true)) as usize],
        Bead::Power if st.saver => g::LEAF[0],
        Bead::Power => st.battery.as_ref().map_or(g::SPEED, battery_glyph),
        Bead::Quiet => g::BELL,
        Bead::Shot => g::PICTURE,
        Bead::Picker => g::PICKER,
        Bead::Access => g::ACCESS,
        Bead::Settings => g::SETTINGS,
    }
}
fn heading(ui: &mut Ui, r: Rect, glyph: char, name: &str, value: &str, warn: bool) {
    let c = ui.c;
    let mut t = r.inset(17.0, 0.0);
    ui.p.icon(glyph, t.cut_left(20.0), 17.0, c.text);
    t.cut_left(12.0);
    let wide = ui.p.measure(name, 14.0, 600).ceil() + 2.0;
    ui.text(name, t.cut_left(wide), 14.0, 600, c.text);
    t.cut_left(10.0);
    ui.right(value, t, 13.0, if warn { 600 } else { 400 }, if warn { c.warn } else { c.dim });
}

pub fn bead(ui: &mut Ui, b: Bead, open: bool) {
    let (st, c, ctx) = (ui.st, ui.c, ui.ctx);
    let mut a = ui.p.area();
    let glyph = glyph(st, b);
    let act = match b {
        Bead::Shot => Some(Act::Url("ms-screenclip:".into())),
        Bead::Picker => Some(Act::ColorPicker),
        Bead::Access => Some(Act::Url("ms-settings:easeofaccess".into())),
        Bead::Settings => Some(Act::Open(What::Settings(Page::General))),
        _ => None,
    };
    let name = bead_name(b);
    if let Bead::Saver | Bead::Night = b {
        let (on, act) = if b == Bead::Saver { (st.saver, Act::Saver(!st.saver)) } else { (st.night == Some(true), Act::Night(st.night != Some(true))) };
        let (whole, col) = (a, if on { c.on_accent } else { c.text });
        if on {
            ui.p.fill(whole, whole.h / 2.0, c.accent);
        }
        let mut r = a.inset(14.0, 0.0);
        ui.p.icon(glyph, r.cut_left(20.0), 20.0, col);
        r.cut_left(9.0);
        let high = ui.p.height(name, 13.0, 600, r.w);
        ui.p.text(name, rect(r.x, r.cy() - high / 2.0, r.w, high + 1.0), TextStyle { wrap: true, ..Ui::style(13.0, 600, col, Align::Left) });
        ui.spot(whole, name, whole.h / 2.0, act).role = Role::Toggle(on);
        return;
    }
    if let Some(act) = act {
        ui.p.icon(glyph, a, 17.0, c.text);
        ui.spot(a, name, a.h / 2.0, act).tip = Some(name.into());
        return;
    }
    let (value, warn) = value(st, ctx, b);
    let r = a.cut_top(head(ctx));
    let q = r.h / 2.0;
    if let Some((_, v)) = level(st, ctx, b).filter(|l| !open && l.1 > 0.0) {
        ui.p.fill(rect(r.x, r.y, r.h + (r.w - r.h) * v.min(1.0), r.h), q, c.accent.alpha(0.36));
    }
    heading(ui, r, glyph, name, &value, warn);
    // The one that is open closes with the same click.
    let to = if open { Quick::Main } else { Quick::Open(b) };
    ui.spot(r, &format!("{name}: {value}"), q, Act::Open(What::Quick(to))).role = Role::Toggle(open);
    if open {
        a.cut_bottom(PAD);
        ui.out.body = Some((a.inset(PAD, 0.0), length(st, ctx, b)));
    }
}
pub fn bead_body(ui: &mut Ui, b: Bead) {
    let mut a = ui.p.area();
    for (h, draw) in rows(ui.st, ui.ctx, b) {
        draw(ui, a.cut_top(h));
    }
}

/// A line of an open piece: its height and what is in it, so that the two never disagree.
type Row<'s> = (f32, Box<dyn Fn(&mut Ui, Rect) + 's>);
fn row<'s>(h: f32, draw: impl Fn(&mut Ui, Rect) + 's) -> Row<'s> {
    (h, Box::new(draw))
}
fn label<'s>(t: &'s str) -> Row<'s> {
    row(30.0, move |ui, r| ui.text(t, r.inset(4.0, 0.0), 12.5, 600, ui.c.dim))
}
fn space<'s>() -> Row<'s> {
    row(10.0, |_, _| {})
}
fn switch(ui: &mut Ui, r: Rect, glyph: char, label: &str, on: bool, act: Act) {
    let (r, c) = (r.inset(0.0, 2.0), ui.c);
    ui.p.fill(r, 13.0, c.card);
    ui.toggle(r, 12.0, 13.0, on, label, act);
    let mut a = r.inset(14.0, 0.0);
    ui.p.icon(glyph, a.cut_left(20.0), 16.0, c.text);
    a.cut_left(10.0);
    a.cut_right(50.0);
    ui.text(label, a, 13.0, 600, c.text);
}
/// Links to what Windows keeps for itself.
fn links<'s>(all: Vec<(&'s str, &'static str)>) -> Row<'s> {
    row(36.0, move |ui, r| {
        for (r, (name, url)) in r.columns(all.len(), 8.0).into_iter().zip(&all) {
            ui.button(r, None, name, Kind::Normal, Act::Url((*url).into()));
        }
    })
}

fn rows<'s>(st: &'s State, ctx: Ctx, b: Bead) -> Vec<Row<'s>> {
    let mut v: Vec<Row<'s>> = vec![];
    match b {
        Bead::Sound => {
            let s = &st.sound;
            if !s.device.is_empty() {
                v.push(row(40.0, move |ui, mut r| {
                    let label = if s.muted { tr("Unmute") } else { tr("Mute") };
                    let mute = ui.icon_button(r.cut_right(38.0).center(38.0, 38.0), if s.muted { g::MUTE } else { g::VOLUME[3] }, label, Act::Mute);
                    mute.role = Role::Toggle(s.muted);
                    mute.tip = Some(label.into());
                    r.cut_right(6.0);
                    ui.slider(r.inset(0.0, 1.0), if s.muted { 0.0 } else { s.volume }, Some(volume_glyph(st)), tr("General volume"), Slide::Volume);
                }));
            }
            if let Some(muted) = s.mic {
                v.push(space());
                v.push(row(48.0, move |ui, r| {
                    let name = listener(st).map_or(tr("Microphone").to_string(), |app| format!("{app} {}", tr("is listening")));
                    switch(ui, r, g::MIC, &name, !muted, Act::MuteMic(!muted));
                }));
            }
            v.push(label(tr("Play through")));
            v.extend(s.devices.iter().map(|d| row(44.0, move |ui, r| choice(ui, r.inset(0.0, 2.0), &d.name, d.id == s.device, Act::Output(d.id.clone())))));
            v.push(label(tr("Apps")));
            v.push(row(session_height(st), sessions));
        }
        Bead::Light => {
            for (n, s) in st.screens.iter().enumerate() {
                if st.screens.len() > 1 {
                    v.push(row(30.0, move |ui, r| {
                        let name = if s.monitor == ctx.monitor { tr("This screen").to_string() } else { format!("{} {}", tr("Screen"), n + 1) };
                        ui.text(&name, r.inset(4.0, 0.0), 12.5, 600, ui.c.dim)
                    }));
                }
                v.push(row(38.0, move |ui, r| ui.slider(r, s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor))));
            }
            v.push(label(tr("Appearance")));
            v.push(row(40.0, |ui, r| {
                use vitral_core::config::Theme;
                let set = |t: Theme| Act::Set(Rc::new(move |c| c.look.theme = t));
                let dark = ui.c.dark;
                ui.segments(r, &[(tr("Light").into(), !dark, set(Theme::Light)), (tr("Dark").into(), dark, set(Theme::Dark))]);
            }));
            v.push(space());
            v.push(links(vec![(tr("Night light"), "ms-settings:nightlight")]));
        }
        Bead::Net | Bead::Wifi | Bead::Bluetooth => {
            let n = &st.net;
            let (wifi, bluetooth) = (b != Bead::Bluetooth, b != Bead::Wifi);
            if wifi && !n.wireless && !n.name.is_empty() {
                v.push(row(48.0, move |ui, r| {
                    let mut r = r.inset(12.0, 2.0);
                    ui.p.icon(net_glyph(st), r.cut_left(20.0), 16.0, ui.c.accent);
                    r.cut_left(12.0);
                    two(ui, r, &n.name, if n.online { tr("Connected") } else { tr("No internet") });
                }));
            }
            if let Some(on) = n.wifi.filter(|_| wifi) {
                v.push(row(48.0, move |ui, r| switch(ui, r, g::WIFI[if on { 4 } else { 0 }], "Wi-Fi", on, Act::Wifi(!on))));
                if on {
                    networks(st, &mut v, b == Bead::Wifi);
                }
            }
            if let Some(on) = n.bluetooth.filter(|_| bluetooth) {
                v.push(row(48.0, move |ui, r| switch(ui, r, g::BLUETOOTH, "Bluetooth", on, Act::Bluetooth(!on))));
                if on {
                    v.extend(n.devices.iter().map(|d| {
                        row(48.0, move |ui, r| {
                            let (mut r, c) = (r.inset(12.0, 2.0), ui.c);
                            ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                            r.cut_left(12.0);
                            if let Some(b) = d.battery {
                                ui.right(&format!("{b}%"), r.cut_right(48.0), 12.5, 600, c.dim);
                            }
                            two(ui, r, &d.name, if d.connected { tr("Connected") } else { tr("Paired") });
                        })
                    }));
                }
            }
            v.push(space());
            let mut l = vec![];
            if wifi {
                l.push((tr("Network"), "ms-settings:network"));
            }
            if bluetooth && n.bluetooth.is_some() {
                l.push((tr("Devices"), "ms-settings:bluetooth"));
            }
            if b == Bead::Net {
                l.push((tr("Cast"), "ms-settings-connectabledevices:devicediscovery"));
            }
            v.push(links(l));
        }
        Bead::Power => {
            if let Some(b) = &st.battery {
                v.push(row(64.0, move |ui, r| battery(ui, r, b)));
            }
            if let Some(m) = st.mode {
                v.push(label(tr("Mode")));
                v.push(row(40.0, move |ui, r| {
                    let items = [Mode::Efficiency, Mode::Balanced, Mode::Performance].map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x)));
                    ui.segments(r, &items);
                }));
            }
            if st.plans.len() > 1 {
                v.push(label(tr("Plan")));
                v.extend(st.plans.iter().map(|p| row(42.0, move |ui, r| choice(ui, r.inset(0.0, 2.0), &p.name, p.active, Act::Plan(p.id)))));
            }
            v.push(label("PC"));
            v.push(row(66.0, |ui, r| {
                let ask = |s| Act::Open(What::Menu(Menu::Ask(s)));
                let all = [
                    (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
                    (g::MOON, tr("Sleep"), ask(Session::Sleep)),
                    (g::RESTART, tr("Restart"), ask(Session::Restart)),
                    (g::POWER, tr("Shut down"), ask(Session::ShutDown)),
                ];
                for (r, (gl, l, act)) in r.columns(4, 8.0).into_iter().zip(all) {
                    small(ui, r, gl, l, act);
                }
            }));
            v.push(space());
            v.push(links(vec![(tr("Power settings"), "ms-settings:powersleep")]));
        }
        Bead::Quiet => {
            v.push(label(tr("Do not disturb")));
            v.extend(quiet(st).into_iter().map(|(name, on, set)| row(42.0, move |ui, r| choice(ui, r.inset(0.0, 2.0), &name, on, Act::Set(set.clone())))));
            v.push(label(tr("Focus")));
            v.push(row(36.0, move |ui, mut r| {
                if let Some(t) = st.timer.as_ref().filter(|t| t.focus) {
                    ui.button(r.cut_right(110.0), None, tr("End"), Kind::Normal, Act::TimerStop);
                    let left = vitral_core::date::exact(t.left().as_secs() as i64);
                    return ui.text(&left, r.inset(4.0, 0.0), 15.0, 600, ui.c.text);
                }
                for (r, m) in r.columns(3, 8.0).into_iter().zip([25, 45, 60]) {
                    ui.button(r, None, &format!("{m} min"), Kind::Normal, Act::FocusFor(m)).label = format!("{} {m} min", tr("Focus"));
                }
            }));
        }
        _ => {}
    }
    v
}

/// A name and what is known about it.
fn two(ui: &Ui, r: Rect, name: &str, sub: &str) {
    ui.text(name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, ui.c.text);
    ui.text(sub, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, ui.c.dim);
}

/// `all`, or only the first ones and a way to the rest.
fn networks<'s>(st: &'s State, v: &mut Vec<Row<'s>>, all: bool) {
    let n = &st.net;
    if n.blocked {
        v.push(row(54.0, |ui, r| two(ui, r.inset(4.0, 4.0), tr("Windows hides the network list"), tr("Allow location access for desktop apps"))));
        v.push(links(vec![(tr("Open settings"), "ms-settings:privacy-location")]));
        return;
    }
    // Room for the first ones, so that they do not push the rest away when they come.
    if n.networks.is_empty() {
        v.push(row(3.0 * 48.0, |ui, r| ui.empty(r, g::WIFI[4], tr("Looking for networks…"), "")));
        return;
    }
    for w in n.networks.iter().take(if all { usize::MAX } else { NETWORKS }) {
        v.push(row(48.0, move |ui, r| {
            let (r, c) = (r.inset(0.0, 2.0), ui.c);
            let ask = w.secure && !w.known;
            ui.spot(r, &w.ssid, 12.0, if w.connected { Act::Disconnect } else { Act::Connect(w.ssid.clone(), ask) }).role = Role::Radio(w.connected);
            let mut r = r.inset(12.0, 0.0);
            ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
            r.cut_left(12.0);
            if w.secure {
                ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
            }
            match () {
                _ if w.connected => two(ui, r, &w.ssid, tr("Connected")),
                _ if n.failed.as_deref() == Some(&w.ssid) => two(ui, r, &w.ssid, tr("Could not connect")),
                _ => ui.text(&w.ssid, r, 13.0, 400, c.text),
            }
        }));
        if st.wifi_ask.as_deref() == Some(&w.ssid) {
            v.push(row(46.0, |ui, r| {
                let mut f = r.inset(0.0, 4.0);
                ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                f.cut_right(8.0);
                ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                // It is scrolled to when it comes.
                ui.out.ring = Some((f, 14.0));
            }));
        }
    }
    if !all && n.networks.len() > NETWORKS {
        v.push(row(40.0, |ui, r| {
            ui.button(r.inset(0.0, 2.0), None, tr("All networks"), Kind::Normal, Act::Open(What::Quick(Quick::Only(Bead::Wifi))));
        }));
    }
    v.push(space());
}

fn battery(ui: &mut Ui, r: Rect, b: &vitral_platform::power::Battery) {
    let c = ui.c;
    ui.card(r);
    let mut r = r.inset(16.0, 0.0);
    let ring = r.cut_left(44.0);
    let col = if b.percent <= 20 && !b.plugged { c.bad } else { c.good };
    ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
    r.cut_left(12.0);
    ui.text(&format!("{}%", b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
    let sub = if b.charging {
        tr("Charging").to_string()
    } else if b.plugged {
        tr("Plugged in").to_string()
    } else {
        b.minutes.map_or(tr("On battery").to_string(), |m| format!("{} {}", vitral_core::date::span(m as i64 * 60), tr("left")))
    };
    ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
}

fn small(ui: &mut Ui, r: Rect, glyph: char, label: &str, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 15.0, c.card);
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, c.text);
    ui.center(label, rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0), 10.8, 400, c.dim);
    ui.spot(r, label, 15.0, act);
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

/// The icons of what runs in the background.
fn background(ui: &mut Ui, a: &mut Rect) {
    let icons = tray(ui.st);
    if icons.is_empty() {
        return;
    }
    let mut heading = a.cut_top(28.0).inset(4.0, 0.0);
    let label = tr("Pin icons");
    ui.icon_button(heading.cut_right(28.0).center(28.0, 28.0), g::PIN, label, Act::Open(What::Quick(Quick::Tray(true)))).tip = Some(label.into());
    let hint = tr("Drag one out to pin it");
    let width = ui.p.measure(hint, 11.5, 400) + 10.0;
    ui.right(hint, heading.cut_right(width), 11.5, 400, ui.c.faint);
    ui.text(tr("In the background"), heading, 12.5, 600, ui.c.dim);
    a.cut_top(4.0);
    for row in icons.chunks(TRAY_COLS) {
        for (i, r) in row.iter().zip(a.cut_top(42.0).columns(TRAY_COLS, 0.0)) {
            tray_icon(ui, *i, r.center(38.0, 38.0), 16.0);
            if let Some(s) = ui.out.spots.last_mut() {
                s.drag = Some(ui.st.tray[*i].pin_key.clone());
            }
        }
    }
    a.cut_top(8.0);
}

pub(super) fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    if let Quick::Only(b) = q {
        return bead_body(ui, b);
    }
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if let Quick::Tray(_) = q {
        for i in tray(st) {
            let r = a.cut_top(46.0).inset(0.0, 2.0);
            let key = st.tray[i].pin_key.clone();
            let label = tray_label(st, i);
            let on = st.out_of_tray().contains(&key);
            ui.p.fill(r, 13.0, c.card);
            ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(st, &key));
            let mut row = r.inset(12.0, 0.0);
            ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
            row.cut_left(10.0);
            row.cut_right(54.0);
            ui.text(&label, row, 13.0, 500, c.text);
        }
    }
}

pub(super) fn session_height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * 56.0
}

pub(super) fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for s in &st.sound.sessions {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
        ui.text(&name, top, 12.5, 600, c.text);
        let line = r.cut_top(18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
        let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_says_what_needs_attention() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        st.in_use.microphone = vec!["call.exe".into()];
        st.sound.mic = Some(false);
        assert!(value(&st, ctx, Bead::Sound).1);
        // Nobody hears a muted microphone.
        st.sound.mic = Some(true);
        assert!(!value(&st, ctx, Bead::Sound).1);
        // A PC without radios is offered none.
        let bare = bead_size(&st, ctx, Bead::Net, true).1;
        st.net.wifi = Some(false);
        assert!(bead_size(&st, ctx, Bead::Net, true).1 > bare);
        // However many networks there are, only so many take up room.
        st.net.wifi = Some(true);
        let near = vitral_platform::net::Wifi { ssid: "Near".into(), signal: 50, secure: false, known: false, connected: false, profile: String::new() };
        st.net.networks = vec![near; 30];
        assert_eq!(size(&st, ctx, Quick::Only(Bead::Wifi)).1, HEAD + 6.0 * 48.0 + PAD);
        assert!(length(&st, ctx, Bead::Wifi) > 30.0 * 48.0, "all of them can be scrolled to");
        assert!(length(&st, ctx, Bead::Net) < 10.0 * 48.0);
        assert_eq!(bead_size(&st, ctx, Bead::Net, true).1, HEAD + 6.0 * 48.0 + PAD);
        st.cfg.alerts.hush(true, Date::new(2026, 5, 14).at(EVENING));
        st.cfg.general.clock = vitral_core::config::Clock::H24;
        assert_eq!(value(&st, ctx, Bead::Quiet), ("Until 20:00".to_string(), false));
    }
}

//! The bar: the islands and the pill at rest.
use crate::layout::{self, Edge};
use crate::state::*;
use crate::ui::*;
use vitral_compose::painter::Shared;
use vitral_compose::Align;
use vitral_core::agents::Phase;
use vitral_core::color::{Color, Palette};
use vitral_core::config::{Ai, Count, Detail, DiskShows, Island, Part};
use vitral_core::date::{countdown, minutes, span, Date};
use vitral_core::feeds::Sky;
use vitral_core::i18n::{plural, tr, weekday_short};
use vitral_core::{rect, Rect};
use vitral_platform::media::Cmd;
use vitral_platform::notify::Note;

/// Islands along the top of a screen, and those beside the apps.
pub const H: f32 = 36.0;
pub const STRIP_H: f32 = 40.0;
/// The apps stand on the edge of the screen. Their glass goes on below it, so only its upper corners are round.
pub const DOCK: f32 = 56.0;
const BELOW: f32 = 26.0;
pub const SLOT: f32 = 48.0;
const TILE: f32 = 40.0;
/// Between the apps and what is none, with a line in the middle.
const APART: f32 = 13.0;
/// What a sprite has above and beside its tile, for the number of notifications.
pub const SPILL: f32 = 5.0;
/// How wide the music is, and the clock beside the apps, whatever they say.
const MUSIC_W: f32 = 228.0;
/// And at most, for a line of the song.
const LINE_W: f32 = 460.0;
const LINE: (f32, u16) = (13.5, 650);
/// Its right end: the bars that move with the music, and its keys while the pointer is there.
pub const KEYS: f32 = 92.0;
const CLOCK_W: f32 = 118.0;
/// Things of Windows that stand among the apps.
pub const DESKTOP: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 28.0;
const SHOT_GAP: f32 = 4.0;
pub const SHOT_ROUND: f32 = 8.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
    bar: &'u vitral_core::config::Bar,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    /// As tall as half a tile of the dock, and beside its middle.
    fn apart(&mut self) {
        let ink = self.c.text.alpha(0.2);
        self.add(APART, |ui, r| ui.p.fill(rect(r.cx() - 0.5, 8.0 + TILE / 4.0, 1.0, TILE / 2.0), 0.5, ink));
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| lit(ui, s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
    /// One of the round buttons of the menu, around something `w` wide.
    fn button(&mut self, w: f32, part: Part, label: &str, detail: String, act: Act, draw: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        if !self.bar.has(part) {
            return;
        }
        self.add((w + 10.0).max(30.0), |ui, r| {
            let r = r.center(r.w, 30.0);
            draw(ui, r.center(w, 30.0));
            let s = ui.spot(r, label, 15.0, act);
            s.alt = Off::Part(part).menu();
            s.tip = Some(label.into());
            s.detail = detail;
        });
        self.gap(2.0);
    }
}
/// Letters on glass, with the shade that keeps them readable over anything.
fn lit(ui: &Ui, s: &str, r: Rect, size: f32, weight: u16, col: Color) {
    if ui.c.dark {
        ui.text(s, r.offset(0.0, 1.0), size, weight, Color::BLACK.alpha(0.35));
    }
    ui.text(s, r, size, weight, col);
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    if i == Island::Apps {
        let more = st.tasks_on(ctx.monitor).len() > ctx.apps;
        return (dock_width(st, ctx.apps + more as usize), DOCK + BELOW);
    }
    let h = match st.pill() {
        // Only along the top is there room for two lines.
        Pill::Toast if i == Island::Pill && layout::edge(st, ctx, i) == Edge::Top => 62.0,
        _ => height(st, ctx, i),
    };
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h, bar: &st.cfg.bar };
    island(&mut f, st, ctx, i);
    let w = f.x.ceil();
    let whole = if i == Island::Pill { unrolled(st, sh, ctx, w) } else { None };
    (w, whole.map_or(h, |n| n.h))
}
fn height(st: &State, ctx: Ctx, i: Island) -> f32 {
    if layout::edge(st, ctx, i) == Edge::Top {
        H
    } else {
        STRIP_H
    }
}
/// With that many apps between the launcher and the bin.
pub fn dock_width(st: &State, apps: usize) -> f32 {
    let own = 1 + [Part::Desktop, Part::Bin].into_iter().filter(|p| st.cfg.bar.has(*p)).count();
    let lines = (apps > 0) as usize + st.cfg.bar.has(Part::Bin) as usize;
    16.0 + (apps + own) as f32 * SLOT + lines as f32 * APART
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, super::radius(&What::Island(i), a), whole.1);
        s.alt = match i {
            Island::Pill if st.pill() == Pill::Media => Off::Part(Part::Music).menu(),
            // Not the bar's to take away: these come and go.
            Island::Pill => Act::None,
            _ => Off::Island(i).menu(),
        };
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = (i == Island::Ai && st.cfg.ai.detail == Detail::Rings).then(|| s.detail.clone());
    }
    if st.loose == Some((ctx.monitor, i)) {
        // It can be moved now, and nobody has to guess.
        let (a, ink) = (ui.p.area(), c.accent.mix(Color::WHITE, if c.dark { 0.45 } else { 0.0 }));
        let r = super::radius(&What::Island(i), a);
        ui.p.fill(a, r, ink.alpha(0.2));
        ui.p.stroke(a, r, 2.5, ink);
    }
    let all = ui.p.area();
    if let (Island::Pill, Some(w), Some(t)) = (i, unrolled(st, &sh, ctx, all.w), &st.toast) {
        let n = &t.note;
        let top = layout::edge(st, ctx, i) == Edge::Top;
        face(ui, n, rect(w.face.0, w.face.1, 0.0, 0.0).center(34.0, 34.0), top);
        ui.p.text(heading(n), w.title, vitral_compose::TextStyle { size: 13.5, weight: 600, align: vitral_compose::Align::Left, color: c.text, wrap: true });
        ui.para(&n.body, w.body, 12.5, c.text.alpha(0.8));
        ui.icon_button(rect(all.w - if top { 27.0 } else { 26.0 }, if top { w.face.1 } else { w.line }, 0.0, 0.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
        return;
    }
    let h = if i == Island::Apps { DOCK } else { h };
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h, bar: &st.cfg.bar }, st, ctx, i);
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => format!("{}, {} {}", percent(s.cpu), tr("Graphics"), percent(s.gpu)),
        Island::Clock => vitral_core::i18n::long_date(Date::of(st.now)) + ", " + &st.clock(minutes(st.now)),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {} {}", d.letter, bytes(d.free), tr("free")),
            DiskShows::Activity => format!("{}: {} {}", d.letter, percent(d.busy), tr("active")),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Discord => st.discord.call.iter().flat_map(|c| &c.people).map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// How wide the title and the text may get on the pill, low and along the top.
const LOW: (f32, f32) = (130.0, 190.0);
const HIGH: f32 = 330.0;
pub fn heading(n: &Note) -> &String {
    if n.title.is_empty() { &n.app } else { &n.title }
}
/// Where a click on it leads. Ours lead nowhere, and a click is no reason to lose them.
fn lead(n: &Note, to: &To) -> Option<Act> {
    match to {
        To::Sender if n.aumid.is_empty() && !n.body.is_empty() && vitral_core::color::Color::parse(&n.body).is_none() => None,
        To::Sender => Some(Act::NoteOpen(n.id)),
        To::Thread(id) => Some(Act::Agent(id.clone())),
        To::Update => Some(Act::Open(What::Update)),
        To::File(p) => Some(Act::Reveal(p.clone())),
    }
}
/// Whether the pill has no room for all that it says.
pub fn cut_short(st: &State, sh: &Shared, ctx: Ctx) -> bool {
    let Some(t) = st.toast.as_ref().filter(|_| st.pill() == Pill::Toast) else { return false };
    let (title, body) = (heading(&t.note), t.note.body.replace('\n', " · "));
    let wide = (sh.measure(title, 13.5, 600, None).0, sh.measure(&body, 12.5, 400, None).0);
    let room = if layout::edge(st, ctx, Island::Pill) == Edge::Top { (HIGH, HIGH) } else { LOW };
    wide.0 > room.0 || wide.1 > room.1
}
/// A notice shown whole, on a pill as wide as before. Along the top its first lines stay where they were.
struct Whole {
    /// The middle of the picture and of the first line.
    face: (f32, f32),
    line: f32,
    title: Rect,
    body: Rect,
    h: f32,
}
fn unrolled(st: &State, sh: &Shared, ctx: Ctx, w: f32) -> Option<Whole> {
    if st.unrolled != Some(ctx.monitor) || !cut_short(st, sh, ctx) {
        return None;
    }
    let n = &st.toast.as_ref()?.note;
    let (face, line, x, end) = if layout::edge(st, ctx, Island::Pill) == Edge::Top { ((32.0, 31.0), 21.0, 61.0, 50.0) } else { ((26.0, 26.0), 26.0, 48.0, 46.0) };
    let (room, one) = (w - x - end, |size, weight| sh.measure("X", size, weight, None).1);
    let th = sh.measure(heading(n), 13.5, 600, Some(room)).1;
    let title = rect(x, line - one(13.5, 600) / 2.0, room, th);
    let (top, bh) = (title.bottom() - one(13.5, 600) / 2.0 + 19.0 - one(12.5, 400) / 2.0, if n.body.is_empty() { 0.0 } else { sh.measure(&n.body, 12.5, 400, Some(room)).1 });
    let h = (top + bh + 14.0).ceil().min(420.0);
    Some(Whole { face, line, title, body: rect(x, top, room, (h - 14.0 - top).max(0.0)), h })
}
/// The picture of who says it.
fn face(ui: &mut Ui, n: &Note, r: Rect, top: bool) {
    let (all, swatch, round, bell) = if top { (34.0, 30.0, 9.0, 20.0) } else { (24.0, 22.0, 7.0, 17.0) };
    match vitral_core::color::Color::parse(&n.body) {
        _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(all, all)),
        Some(picked) => ui.p.fill(r.center(swatch, swatch), round, picked),
        None if n.app == vitral_core::APP => super::welcome::mark(ui, r.center(all, all)),
        None => ui.p.icon(g::BELL, r, bell, ui.c.dim),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    lead(&t.note, &t.to).unwrap_or(Act::None),
                )
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map_or(tr("Nothing playing").into(), |t| format!("{} – {}", t.title, t.artist)), Act::Toggle(What::Players)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu if st.cfg.bar.has(Part::Cpu) => w("Processor (CPU)"),
        Island::Cpu => Some((tr("Graphics (GPU)").into(), Act::Toggle(What::Graphics))),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Discord => w("Discord"),
        Island::User => Some((tr("Your folders").to_string(), Act::Toggle(What::User))),
        Island::Gear => Some((tr("Vitral settings").to_string(), Act::Toggle(What::Settings(Page::General)))),
        Island::Clock => Some((tr("Home").to_string(), Act::Toggle(What::Home))),
        Island::Status | Island::Apps => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&vitral_core::usage::Plan, vitral_core::usage::Window)> {
    let seats = vitral_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == vitral_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/s", bytes(v as u64))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == vitral_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
/// What is going on with it, besides how much there is.
pub fn battery_word(b: &vitral_platform::power::Battery) -> Option<&'static str> {
    match () {
        _ if b.charging => Some(tr("Charging")),
        _ if b.plugged => Some(tr("Plugged in")),
        _ => None,
    }
}
pub fn battery_glyph(b: &vitral_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

/// The icons the user keeps out of the tray.
fn beside_the_clock(st: &State) -> impl Iterator<Item = usize> {
    let keys = st.out_of_tray();
    keys.into_iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == key)).collect::<Vec<_>>().into_iter()
}

/// The time, and the day with the dot Spanish puts after a shortened word.
fn hour(st: &State) -> (String, Option<String>, String, String) {
    let day = Date::of(st.now);
    let time = st.clock(minutes(st.now));
    let (h, half) = time.split_once(' ').map_or((time.as_str(), None), |t| (t.0, Some(t.1.to_string())));
    let dot = if vitral_core::i18n::spanish() || vitral_core::i18n::french() { "." } else { "" };
    (h.into(), half, format!("{}{dot}", weekday_short(day.weekday())), day.d.to_string())
}

fn menu(f: &mut Flow, st: &State, second: bool) {
    let c = f.c;
    f.gap(8.0);
    for i in beside_the_clock(st) {
        f.add(30.0, |ui, r| {
            super::quick::tray_icon(ui, i, r.center(30.0, 30.0), 18.0);
            // The program's own menu is one click away, among those in the background.
            if let Some(s) = ui.out.spots.last_mut() {
                s.alt = Off::Tray(st.tray[i].pin_key.clone()).menu();
            }
        });
        f.gap(2.0);
    }
    let icon = |glyph: char| move |ui: &mut Ui, r: Rect| ui.p.icon(glyph, r, 20.0, c.text);
    let quick = |q: Quick| Act::Toggle(What::Quick(q));
    if st.tray.iter().any(|t| t.available()) {
        f.button(20.0, Part::Hidden, tr("In the background"), String::new(), quick(Quick::Hidden), icon(g::EXPAND_LESS));
    }
    if !second {
        if let Some(w) = &st.weather {
            let label = degrees(st, w.temp);
            let (sky, wide) = (sky_glyph(w.sky, w.day), f.sh.measure(&label, 14.0, 700, None).0.ceil() + 1.0);
            f.button(24.0 + wide, Part::Weather, tr("Weather"), label.clone(), Act::Toggle(What::Weather), move |ui, mut r| {
                ui.p.text(sky, r.cut_left(24.0), Ui::style(15.0, 400, c.text, Align::Left));
                lit(ui, &label, r, 14.0, 700, c.text);
            });
        }
        let (n, quiet) = (st.unread(), st.cfg.alerts.do_not_disturb);
        f.button(20.0, Part::Notifications, tr("Notifications"), n.to_string(), Act::Toggle(What::Notes), move |ui, r| {
            ui.p.icon(if quiet { g::SNOOZE } else { g::NOTIFICATIONS }, r, 20.0, c.text);
            if n > 0 {
                let label = n.min(99).to_string();
                let w = (ui.p.measure(&label, 10.0, 800) + 8.0).max(15.0);
                badge(ui, &label, rect(r.cx() + 16.0 - w, r.y, w, 15.0));
            }
        });
        let net = &st.net;
        let glyph = match () {
            _ if net.name.is_empty() => g::WIFI_OFF,
            _ if net.wireless => g::WIFI_ON,
            _ => g::LAN,
        };
        f.button(20.0, Part::Network, tr("Network"), if net.name.is_empty() { tr("Not connected").into() } else { net.name.clone() }, quick(Quick::Only(Bead::Wifi)), icon(glyph));
        if net.bluetooth == Some(true) {
            let on = net.devices.iter().any(|d| d.connected);
            f.button(20.0, Part::Bluetooth, tr("Bluetooth"), String::new(), quick(Quick::Only(Bead::Bluetooth)), icon(if on { g::BLUETOOTH_CONNECTED } else { g::BLUETOOTH_ON }));
        }
        f.button(20.0, Part::Sound, tr("Sound"), percent(st.sound.volume), quick(Quick::Only(Bead::Sound)), icon(if st.sound.muted { g::VOLUME_OFF } else { g::VOLUME_UP }));
        if let Some(b) = &st.battery {
            let label = b.percent.to_string();
            let wide = f.sh.measure(&label, 14.0, 700, None).0.ceil() + 1.0;
            // Each has its own shape, as not everybody tells the colours apart.
            let signs: Vec<char> = [(b.charging, g::CHARGES), (b.plugged && !b.charging, g::PLUG), (st.saver, g::LEAF[1])].into_iter().filter(|s| s.0).map(|s| s.1).collect();
            let col = match () {
                _ if b.percent <= 20 && !b.plugged => c.bad,
                _ if st.saver => c.warn,
                _ if b.plugged => c.good,
                _ => c.text,
            };
            let (level, w) = (b.percent as f32 / 100.0, wide + 32.0 + 16.0 * signs.len() as f32);
            let words = battery_word(b).into_iter().chain(st.saver.then(|| tr("Energy saver")));
            let detail = std::iter::once(percent(level)).chain(words.map(String::from)).collect::<Vec<_>>().join(", ");
            f.button(w, Part::Battery, tr("Battery"), detail, quick(Quick::Only(Bead::Power)), move |ui, mut r| {
                lit(ui, &label, r.cut_left(wide), 14.0, 700, c.text);
                r.cut_left(5.0);
                let cell = r.cut_left(27.0).center(27.0, 14.0);
                let body = rect(cell.x, cell.y, 24.0, 14.0);
                ui.p.stroke(body, 4.5, 1.5, col.alpha(0.6));
                ui.p.fill(rect(body.right() + 1.0, cell.y + 4.5, 2.0, 5.0), 1.0, col.alpha(0.6));
                let inside = body.inset(3.0, 3.0);
                ui.p.fill(rect(inside.x, inside.y, (inside.w * level).max(2.0), inside.h), 2.0, col);
                for s in signs {
                    ui.p.icon(s, r.cut_left(16.0).offset(1.0, 0.0), 16.0, col);
                }
            });
        }
        f.button(20.0, Part::Quick, tr("Quick settings"), String::new(), quick(Quick::Main), icon(g::TUNE));
    }
    if f.x == 8.0 {
        // Nothing left on it.
        f.x = 0.0;
        return;
    }
    f.gap(6.0);
}
/// Who else is in the call, then the user, with a ring while Discord hears them, and their two buttons. Nothing without one.
fn call(f: &mut Flow, st: &State) {
    let Some(call) = &st.discord.call else { return };
    let (c, more) = (f.c, call.others().len() - call.faces().count());
    f.gap((f.h - 24.0) / 2.0);
    for p in call.faces() {
        f.add(24.0, |ui, r| person(ui, p, r.center(24.0, 24.0)));
        f.gap(6.0);
    }
    if more > 0 {
        f.text(&format!("+{more}"), 12.5, 600, c.dim);
        f.gap(6.0);
    }
    if !call.front.is_empty() {
        f.add(7.0, |ui, r| ui.p.fill(rect(r.x, r.cy() - 8.0, 1.0, 16.0), 0.5, c.line));
    }
    let (muted, deaf) = (call.silent(), call.deaf);
    if let Some(me) = call.own() {
        // The button beside it says whether they are silent.
        let me = vitral_core::discord::Person { muted: false, speaks: me.speaks && !muted, ..me.clone() };
        f.add(24.0, |ui, r| person(ui, &me, r.center(24.0, 24.0)));
        f.gap(4.0);
    }
    if f.bar.has(Part::Mute) {
        f.add(28.0, |ui, r| {
            let r = r.center(28.0, 28.0);
            let ink = off(ui, r, muted);
            ui.p.icon(if muted { g::MIC_OFF } else { g::MIC }, r, 15.0, ink);
            let name = if muted { tr("Be heard again") } else { tr("Mute mic") };
            let s = ui.spot(r, name, 14.0, Act::CallMute(!muted));
            (s.role, s.tip) = (Role::Toggle(muted), Some(name.into()));
        });
        f.gap(4.0);
    }
    if f.bar.has(Part::Deafen) {
        f.add(28.0, |ui, r| {
            let r = r.center(28.0, 28.0);
            let ink = off(ui, r, deaf);
            headphones(ui, r, 15.0, deaf, ink);
            let name = if deaf { tr("Hear again") } else { tr("Deafen") };
            let s = ui.spot(r, name, 14.0, Act::CallDeafen(!deaf));
            (s.role, s.tip) = (Role::Toggle(deaf), Some(name.into()));
        });
        f.gap(4.0);
    }
    let share = &st.discord.share;
    let mut round = |glyph, ground: Option<Color>, ink: Color, name: String, act: Act| {
        f.add(28.0, |ui, r| {
            let r = r.center(28.0, 28.0);
            if let Some(g) = ground {
                ui.p.fill(r, 14.0, g);
            }
            ui.p.icon(glyph, r, 15.0, ink);
            ui.spot(r, &name, 14.0, act).tip = Some(name.clone());
        });
        f.gap(4.0);
    };
    // Whoever is seen by others can tell, whatever else is on the island.
    if share.seen() {
        let (name, pale) = if share.busy() { (super::widgets::doing(share), 0.55) } else { (tr("Change or stop sharing"), 1.0) };
        round(g::SCREEN, Some(c.good.alpha(pale)), if c.dark { c.solid } else { Color::WHITE }, name.into(), Act::Toggle(What::Share(false)));
    } else if st.cfg.bar.has(Part::Share) {
        round(g::SCREEN, None, c.text, tr("Share screen").into(), Act::Toggle(What::Share(false)));
    }
    if f.bar.has(Part::Leave) {
        f.add(9.0, |ui, r| ui.p.fill(rect(r.x + 2.0, r.cy() - 8.0, 1.0, 16.0), 0.5, c.line));
        f.add(28.0, |ui, r| {
            let r = r.center(28.0, 28.0);
            ui.p.icon(g::HANG_UP, r, 15.0, c.bad);
            ui.spot(r, tr("Leave the call"), 14.0, Act::CallLeave).tip = Some(tr("Leave the call").into());
        });
        f.gap(4.0);
    }
}
/// The ground of a button of the call that is switched off, and the colour of what is on it.
pub fn off(ui: &Ui, r: Rect, off: bool) -> Color {
    if !off {
        return ui.c.text;
    }
    ui.p.fill(r, r.h / 2.0, ui.c.bad);
    if ui.c.dark { ui.c.solid } else { Color::WHITE }
}
pub fn headphones(ui: &Ui, r: Rect, size: f32, deaf: bool, ink: Color) {
    ui.p.icon(g::HEADPHONES, r, size, ink);
    if deaf {
        // There is no such picture among those of Windows. The gap keeps the line apart from it.
        let (q, w) = (r.center(size, size), size * 0.107);
        ui.p.chart(q.offset(w * 0.75, w * -0.75), &[1.0, 0.0], w, ui.c.bad, false);
        ui.p.chart(q, &[1.0, 0.0], w, ink, false);
    }
}
/// Their picture, or the first letter of the name, with a ring while they speak and a mark if they are silent.
pub fn person(ui: &Ui, p: &vitral_core::discord::Person, r: Rect) {
    let q = r.h / 2.0;
    match ui.st.icon(&p.face).filter(|_| !p.face.is_empty()) {
        Some(b) => ui.p.image(&b, r, q, 1.0),
        None => {
            ui.p.fill(r, q, ui.c.accent);
            let l: String = p.name.chars().next().unwrap_or('?').to_uppercase().collect();
            ui.center(&l, r, r.h * 0.48, 700, ui.c.on_accent);
        }
    }
    if p.speaks {
        ui.p.stroke(r.inset(-2.0, -2.0), q + 2.0, 2.0, ui.c.good);
    }
    if p.muted {
        let m = rect(r.right() - 10.0, r.bottom() - 10.0, 14.0, 14.0);
        let ink = off(ui, m, true);
        if p.deaf {
            headphones(ui, m, 9.0, true, ink);
        } else {
            ui.p.icon(g::MIC_OFF, m, 9.0, ink);
        }
    }
}
fn badge(ui: &Ui, label: &str, r: Rect) {
    ui.p.fill(r, r.h / 2.0, ui.c.accent);
    ui.center(label, r, 10.0, 800, ui.c.on_accent);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => return pill(f, st, ctx),
        Island::Apps => return apps(f, st, ctx),
        Island::Status => return menu(f, st, ctx.monitor != st.main),
        Island::Gear => return f.add(f.h, |ui, r| ui.p.icon(g::SETTINGS, r, 17.0, c.text)),
        Island::Discord => return call(f, st),
        Island::User => {
            return f.add(f.h, |ui, r| {
                let r = r.center(28.0, 28.0);
                match ui.st.face.as_ref().and_then(|p| ui.st.icon(&format!("{}{p}", crate::icons::FACE))) {
                    Some(b) => ui.p.image(&b, r, 14.0, 1.0),
                    None => {
                        ui.p.fill(r, 14.0, c.accent);
                        let initial: String = ui.st.user.chars().next().unwrap_or('V').to_uppercase().collect();
                        ui.center(&initial, r, 14.0, 800, c.on_accent);
                    }
                }
            })
        }
        Island::Clock => {
            let (time, half, week, number) = hour(st);
            if layout::edge(st, ctx, i) != Edge::Top {
                let day = format!("{week} {number}");
                let wide = |s: &str, w| f.sh.measure(s, 14.0, w, None).0.ceil() + 1.0;
                let (a, b) = (wide(&time, 800), wide(&day, 600));
                f.gap(((CLOCK_W - a - 7.0 - b) / 2.0).floor().max(0.0));
                f.text(&time, 14.0, 800, c.text);
                f.gap(7.0);
                f.text(&day, 14.0, 600, c.text.alpha(0.9));
                f.x = CLOCK_W;
                return;
            }
            f.gap(12.0);
            f.sized(&time, &time.replace(|c: char| c.is_ascii_digit(), "0"), 14.0, 800, c.text);
            for (s, weight, col) in [(half.unwrap_or_default(), 500, c.text.alpha(0.7)), ("•".into(), 600, c.text.alpha(0.6)), (week, 600, c.text), (number, 800, c.accent)] {
                if !s.is_empty() {
                    f.gap(4.0);
                    f.text(&s, 14.0, weight, col);
                }
            }
            f.gap(12.0);
            return;
        }
        Island::Cpu => {
            let all = [(Part::Cpu, st.stats.cpu, tr("Processor (CPU)"), "CPU"), (Part::Gpu, st.stats.gpu, tr("Graphics (GPU)"), "GPU")];
            let on: Vec<_> = all.into_iter().filter(|p| f.bar.has(p.0)).collect();
            if on.is_empty() {
                return;
            }
            f.gap(12.0);
            for (n, (part, v, label, short)) in on.iter().copied().enumerate() {
                f.gap(if n > 0 { 12.0 } else { 0.0 });
                let x = f.x;
                f.text(short, 11.0, 700, c.text.alpha(0.72));
                f.gap(6.0);
                f.add(16.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 6.8, 2.4, v, c.accent, c.text.alpha(0.22)));
                f.gap(6.0);
                f.add(32.0, |ui, r| {
                    lit(ui, &percent(v), r, 14.0, 600, c.text);
                    if on.len() > 1 {
                        // Each can go on its own; the last one takes the island with it.
                        let s = ui.spot(rect(x - 5.0, r.y + 4.0, r.right() - x + 7.0, r.h - 8.0), label, 14.0, Act::Toggle(if part == Part::Gpu { What::Graphics } else { What::Widget(i) }));
                        s.tip = Some(label.into());
                        s.detail = percent(v);
                        s.alt = Off::Part(part).menu();
                    }
                });
            }
            f.gap(8.0);
            return;
        }
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.x = 5.0;
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    vitral_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

/// The number of notifications an app has waiting.
fn waiting(st: &State, id: &str) -> usize {
    st.notes.iter().filter(|n| st.sender(n) == id).count()
}
fn tile(ui: &mut Ui, r: Rect, key: &str, draw: Drawn, name: &str, act: Act) {
    let t = rect(r.x + (SLOT - TILE) / 2.0, r.y + 8.0, TILE, TILE);
    ui.out.sprites.push(Sprite { key: key.into(), r: rect(t.x - SPILL, t.y - SPILL, t.w + 2.0 * SPILL, t.h + SPILL), draw, magnify: true });
    let tip = ui.st.cfg.bar.labels.then(|| name.into());
    // The whole slot, so that there is no gap between two of them.
    let s = ui.spot(r, name, 12.0, act);
    s.glow = None;
    s.tip = tip;
    s.pic = Some(key.into());
}
fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let size = st.cfg.bar.icon_size;
    let of_windows = |f: &mut Flow, part: Part, id: &str, name: &str, act: Act| {
        if !f.bar.has(part) {
            return;
        }
        f.add(SLOT, |ui, r| {
            let draw = ui.st.icon(id).map_or_else(|| Drawn::Letter(name.into()), |b| Drawn::Icon(b, size, 0));
            tile(ui, r, id, draw, name, act);
            if let Some(s) = ui.out.spots.last_mut() {
                s.alt = Off::Part(part).menu();
            }
        });
    };
    f.gap(8.0);
    f.add(SLOT, |ui, r| {
        tile(ui, r, START, Drawn::Mark, tr("Start"), Act::Toggle(What::Start));
        if let Some(s) = ui.out.spots.last_mut() {
            s.alt = Act::Open(What::Menu(Menu::Power));
        }
    });
    of_windows(f, Part::Desktop, DESKTOP, tr("Show desktop"), Act::Desktop);
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    if !tasks.is_empty() {
        f.apart();
    }
    for t in &tasks[..n] {
        f.add(SLOT, |ui, r| {
            let name = st.app_name(&t.id);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match st.icon(key) {
                Some(b) => Drawn::Icon(b, size, waiting(st, &t.id)),
                None => Drawn::Letter(name.clone()),
            };
            tile(ui, r, &t.id, draw, &name, Act::App(t.id.clone()));
            let Some(s) = ui.out.spots.last_mut() else { return };
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.drag = Some(t.id.clone());
            if !t.windows.is_empty() {
                s.detail = plural(t.windows.len() as u64, "window", "windows", ["ventana", "ventanas"]);
                let (r, col, under) = running(st, &c, t, r.cx(), DOCK - 5.0);
                // What comes later lies below.
                for (key, r, col) in [("dot", r, col), ("under", r.inset(-1.0, -1.0), under)] {
                    ui.out.sprites.push(Sprite { key: format!("{key}:{}", t.id), r, draw: Drawn::Dot(col), magnify: false });
                }
            }
        });
    }
    if n < tasks.len() {
        f.add(SLOT, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(TILE, TILE), tr("More apps"), 12.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    if f.bar.has(Part::Bin) {
        f.apart();
    }
    of_windows(f, Part::Bin, BIN, tr("Recycle Bin"), Act::Url("shell:RecycleBinFolder".into()));
    f.gap(8.0);
}

/// The line under an app that is open: where, its colour and that of its shadow. Long for the app in front. Never in the
/// colour of the wallpaper, where it would be lost.
pub fn running(st: &State, c: &Palette, t: &vitral_core::tasks::Task, x: f32, y: f32) -> (Rect, Color, Color) {
    let w = if t.windows.contains(&st.active) { 22.0 } else { 10.0 };
    let (ink, under) = if c.dark { (Color::WHITE, Color::BLACK) } else { (c.text, Color::WHITE) };
    (rect(x - w / 2.0, y, w, 4.0), if st.alert(t) { c.warn } else { ink }, under.alpha(0.3))
}

/// How tall the strip with the distances is: the row and a line beside it.
pub const RULER: f32 = 106.0;
/// Says how wide every empty stretch is while an island is moved, and how much is free in either half. `row`: where the
/// islands are in the strip.
pub fn ruler(p: &mut vitral_compose::Painter, st: &State, ctx: Ctx, row: Rect, free: &(Vec<(f32, f32)>, f32, f32), ghost: Option<f32>, k: f32, screen: (i32, i32)) {
    let c = &st.pal;
    let px = |v: f32| (v * k).round() as i32;
    let (ground, letters) = c.label;
    let chip = |s: &str, x: f32, y: f32, on: bool| {
        let w = p.measure(s, 11.5, 700) + 14.0;
        let r = rect(x - w / 2.0, y - 9.5, w, 19.0);
        p.fill(r, 9.5, if on { c.accent } else { ground });
        p.text(s, r, Ui::style(11.5, 700, if on { c.on_accent } else { letters }, Align::Center));
    };
    let half = ctx.w / 2.0;
    p.fill(rect(half - 0.5, 0.0, 1.0, RULER), 0.0, c.accent.alpha(0.55));
    for (l, r) in &free.0 {
        let (l, r) = (*l, *r);
        if r - l < 30.0 {
            continue;
        }
        // Another one just as wide: they shine together.
        let twin = free.0.iter().filter(|g| (px(g.1 - g.0) - px(r - l)).abs() <= 1).count() > 1;
        let ink = if twin { c.accent } else { c.text.alpha(0.6) };
        p.fill(rect(l + 4.0, row.cy() - 0.5, r - l - 8.0, 1.0), 0.0, ink);
        for x in [l + 4.0, r - 5.0] {
            p.fill(rect(x, row.cy() - 5.0, 1.0, 10.0), 0.0, ink);
        }
        chip(&px(r - l).to_string(), (l + r) / 2.0, row.cy(), twin);
    }
    let y = if row.cy() * 2.0 < RULER { row.bottom() + 22.0 } else { row.y - 20.0 };
    // Where this one would be even with the others, and how far that is.
    if let Some(d) = ghost {
        let there = d.abs() < layout::SNAP_EVEN;
        p.stroke(row.offset(d, 0.0), row.h / 2.0, 1.6, if there { c.accent } else { c.text.alpha(0.55) });
        let hint = if there { tr("Symmetric: let go here").to_string() } else { tr("{} px and it is symmetric").replace("{}", &format!("{} {}", if d < 0.0 { "←" } else { "→" }, px(d.abs()))) };
        chip(&hint, (row.cx() + d).clamp(130.0, ctx.w - 130.0), if y > row.y { y + 24.0 } else { y - 24.0 }, there);
    }
    let same = (px(free.1) - px(free.2)).abs() <= 1;
    chip(&format!("{} × {}", screen.0, screen.1), half, y, false);
    chip(&format!("{} {} px", tr("Free on the left:"), px(free.1)), half - 150.0, y, same);
    chip(&format!("{} {} px", tr("Free on the right:"), px(free.2)), half + 150.0, y, same);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State, ctx: Ctx) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (height(st, ctx, Island::Pill) - SHOT_H) / 2.0, w, SHOT_H))
}

/// How wide the music would like to be for the line that is sung.
pub fn line_width(st: &State, sh: &Shared) -> Option<f32> {
    let i = st.line().filter(|_| st.pill() == Pill::Media)?;
    Some((sh.measure(&st.lyrics[i].words, LINE.0, LINE.1, None).0.ceil() + 2.0 + MUSIC_W - 139.0).clamp(MUSIC_W, LINE_W))
}
fn pill(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    // Two lines of small text are a little higher in a lower island.
    let up = (f.h - 46.0) / 2.0;
    match st.pill() {
        // Nothing to say, nothing to see.
        Pill::Idle => {}
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you", ["agente te espera", "agentes te esperan"]),
                _ => plural(n, "agent at work", "agents at work", ["agente trabajando", "agentes trabajando"]),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                ui.text(&title, rect(r.x, up + 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(doing(a.phase), rect(r.x, up + 23.0, r.w, 16.0), 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let (pad, pic) = (6.0, if f.h < STRIP_H { 26.0 } else { 28.0 });
            let Some(t) = &st.track else {
                let (title, sub, up) = (tr("Nothing playing"), tr("Spotify, YouTube and more"), (f.h - 34.0) / 2.0);
                let w = f.sh.measure(title, 13.0, 650, None).0.max(f.sh.measure(sub, 11.0, 500, None).0).ceil() + 2.0;
                f.gap(pad);
                f.add(pic, |ui, r| ui.p.icon(g::MUSIC_NOTE, r.center(pic, pic), 20.0, c.text));
                f.gap(9.0);
                f.add(w, |ui, r| {
                    lit(ui, title, rect(r.x, up + 1.0, r.w, 18.0), 13.0, 650, c.text);
                    lit(ui, sub, rect(r.x, up + 18.0, r.w, 15.0), 11.0, 500, c.text.alpha(0.72));
                });
                f.gap(18.0);
                return;
            };
            f.gap(pad);
            f.add(pic, |ui, r| {
                let r = r.center(pic, pic);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, pic / 2.0, 1.0),
                    None => ui.p.icon(g::MUSIC_NOTE, r, 20.0, c.text),
                }
            });
            f.gap(9.0);
            // The bars give way to the keys, and the island stays as wide as it is.
            let keys = st.keys == Some(ctx.monitor);
            let skip = [(g::SKIP_PREVIOUS, tr("Previous"), t.can_prev, Cmd::Prev), (g::SKIP_NEXT, tr("Next"), t.can_next, Cmd::Next)];
            let end = if keys { 82.0 } else { 28.0 };
            let room = f.ui.as_ref().map_or(MUSIC_W, |ui| ui.p.area().w) - f.x - 8.0 - end - 10.0;
            let up = (f.h - 34.0) / 2.0;
            f.add(room, |ui, r| {
                if let Some(line) = st.line() {
                    let (done, left) = vitral_core::lyrics::sung(&st.lyrics, line, t.now() + super::music::EARLY);
                    let style = Ui::style(LINE.0, LINE.1, c.text.alpha(0.75), Align::Left);
                    ui.out.sung = Some(Sung { r: r.center(r.w, 22.0), line, words: st.lyrics[line].words.clone(), style, color: c.accent, done, ends: std::time::Instant::now() + std::time::Duration::from_secs_f32(left) });
                    return;
                }
                let one = t.artist.is_empty();
                let title = if one { r } else { rect(r.x, up + 1.0, r.w, 18.0) };
                let long = ui.p.measure(&t.title, 13.0, 650) > r.w;
                if long && !keys && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((title, t.title.clone(), Ui::style(13.0, 650, c.text, Align::Left)));
                } else {
                    lit(ui, &t.title, title, 13.0, 650, c.text);
                }
                if !one {
                    lit(ui, &t.artist, rect(r.x, up + 18.0, r.w, 15.0), 11.0, 500, c.text.alpha(0.72));
                }
            });
            f.gap(8.0);
            if !keys {
                f.add(end, |ui, r| ui.out.wave = Some((r.center(end, 18.0), if t.playing { c.accent } else { c.text.alpha(0.45) })));
                f.gap(10.0);
                return;
            }
            let key = |f: &mut Flow, (glyph, label, on, cmd): (char, &'static str, bool, Cmd)| {
                f.add(26.0, |ui, r| {
                    let r = r.center(26.0, 26.0);
                    ui.p.icon(glyph, r, 19.0, if on { c.text } else { c.faint });
                    if on {
                        ui.spot(r, label, 13.0, Act::Media(cmd)).alt = Off::Part(Part::Music).menu();
                    }
                });
            };
            let [before, after] = skip;
            key(f, before);
            f.add(30.0, |ui, r| {
                let r = r.center(28.0, 26.0);
                ui.p.fill(r, 13.0, c.accent);
                let (glyph, label) = if t.playing { (g::PAUSE_ON, tr("Pause")) } else { (g::PLAY_ON, tr("Play")) };
                ui.p.icon(glyph, r, 19.0, c.on_accent);
                ui.spot(r, label, 13.0, Act::Media(Cmd::Toggle)).alt = Off::Part(Part::Music).menu();
            });
            key(f, after);
            f.gap(10.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            if layout::edge(st, ctx, Island::Pill) != Edge::Top {
                // As low as the bar: one line, who and then what.
                let title = if n.title.is_empty() { &n.app } else { &n.title };
                let body = n.body.replace('\n', " · ");
                f.gap(9.0);
                f.add(24.0, |ui, r| face(ui, n, r, false));
                f.gap(9.0);
                let w = f.sh.measure(title, 13.0, 650, None).0.ceil() + 2.0;
                f.add(w.min(LOW.0), |ui, r| lit(ui, title, r, 13.0, 650, c.text));
                if !body.is_empty() {
                    f.gap(7.0);
                    let w = f.sh.measure(&body, 12.5, 400, None).0.ceil() + 2.0;
                    f.add(w.min(LOW.1), |ui, r| lit(ui, &body, r, 12.5, 400, c.text.alpha(0.8)));
                }
                f.gap(6.0);
                f.add(26.0, |ui, r| {
                    ui.icon_button(r.center(26.0, 26.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
                });
                f.gap(7.0);
                return;
            }
            f.gap(16.0);
            f.add(32.0, |ui, r| face(ui, n, r, true));
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, HIGH).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st, ctx)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, up + 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, up + 23.0, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
    #[test]
    fn the_line_under_an_open_app_says_which_is_in_front() {
        use super::{running, Color, Palette, State};
        let mut st = State::new(Default::default(), vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        st.active = 7;
        let task = |w: isize| vitral_core::tasks::Task { id: w.to_string(), windows: vec![w], pinned: false };
        for dark in [true, false] {
            let c = Palette::new(dark, Color::parse("#fb923c").unwrap(), 0.6);
            let (front, ink, _) = running(&st, &c, &task(7), 50.0, 51.0);
            let (other, same, _) = running(&st, &c, &task(8), 50.0, 51.0);
            assert!(front.w > other.w && front.cx() == other.cx());
            assert!(ink == same && ink != c.accent);
            st.attention.insert(8);
            assert!(running(&st, &c, &task(8), 50.0, 51.0).1 == c.warn);
            st.attention.clear();
        }
    }
    #[test]
    fn a_notice_leads_to_who_sent_it() {
        use super::{lead, Act, Note, To};
        let n = |aumid: &str| Note { id: 7, app: "Mail".into(), aumid: aumid.into(), title: String::new(), body: "Click here".into(), at: 0, face: None, link: None };
        assert!(matches!(lead(&n("Mail"), &To::Sender), Some(Act::NoteOpen(7))));
        assert!(lead(&n(""), &To::Sender).is_none());
        assert!(matches!(lead(&n(""), &To::File("a.png".into())), Some(Act::Reveal(_))));
        assert_eq!(super::heading(&n("")), "Mail");
    }
}

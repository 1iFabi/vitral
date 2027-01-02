//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use vitral_core::config::{Count, Island, Seat, Until};
use vitral_core::date::{span, Date, DAY};
use vitral_core::i18n::{capital, plural, tr, weekday, weekday_short};
use vitral_core::usage::{seats, Plan, Window};
use vitral_core::{rect, Rect};
use vitral_platform::media::{Button, Cmd, Player};
use vitral_platform::stats::By;
use vitral_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// What lists the programs that take the most.
const HUNGRY: (f32, f32) = (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0);
/// Somebody in the call.
const CALLER: f32 = 42.0;
pub const DISCORD: &str = "com.squirrel.Discord.Discord";
/// The line that shares the screen, and what stands there while it is shared.
const SHARE: f32 = 38.0;
const SHARED: f32 = 111.0;
/// A screen or a window to choose, with its name, and what is around them.
const TILE: (f32, f32) = (124.0, 96.0);
const TITLE: f32 = 42.0;
const LABEL: f32 = 24.0;
const FOOT: f32 = 50.0;
/// Side by side: more of them if there are so many windows that they would not fit below each other.
fn choice(st: &State, max: f32) -> (usize, f32, f32) {
    let (screens, windows) = (st.views.len(), st.window_goals().len());
    let foot = if st.discord.share.seen() { FOOT } else { 0.0 };
    let high = |cols: usize| PAD * 2.0 + TITLE + (LABEL * 2.0 + 6.0) + (screens.div_ceil(cols) + windows.div_ceil(cols).max(1)) as f32 * TILE.1 + foot;
    let cols = (3..8).find(|c| high(*c) <= max).unwrap_or(8);
    (cols, PAD * 2.0 + cols as f32 * (TILE.0 + 8.0) - 8.0, high(cols).min(max))
}
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Share(_) => {
            let (_, w, h) = choice(st, max);
            (w, h)
        }
        What::Graphics => HUNGRY,
        What::Windows(id) => {
            let n = st.windows_on(id, ctx.monitor).len().max(1);
            let cols = n.min(4) as f32;
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            (cols * 236.0 + 20.0, (n.div_ceil(4) as f32 * 176.0 + 20.0 + keys).min(max))
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => HUNGRY,
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) - 10.0 }).min(max).min(620.0)),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Discord => {
                let people = st.discord.call.as_ref().map_or(1, |c| c.people.len()) as f32 * CALLER;
                let share = if st.discord.share.seen() { SHARED } else { SHARE };
                (350.0, ((PAD * 2.0 + 46.0 + 48.0 + people).min(560.0) + share + 8.0).min(max))
            }
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Share(back) => return choose(ui, a, *back),
        What::Graphics => return work(ui, a, tr("Graphics (GPU)"), st.stats.gpu, &st.gpu, By::Gpu),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, By::Memory);
        }
        Island::Cpu => {
            work(ui, a, tr("Processor (CPU)"), st.stats.cpu, &st.cpu, By::Cpu);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} {} · {} {}", percent(d.busy), tr("active"), bytes(d.free), tr("free")), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::Discord => call(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
                let name = st.app_name(&t.id);
                let s = ui.spot(r, &name, 14.0, Act::App(t.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
                ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
                if !t.windows.is_empty() {
                    let (r, col, _) = super::bar::running(st, &c, t, r.cx(), r.y + 51.0);
                    ui.p.fill(r, 2.0, col);
                }
            }
        }
        _ => {}
    }
}

/// The call: where it is, who is in it and how loud, and what the user can do.
fn call(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(call) = &st.discord.call else { return };
    let mut head = a.cut_top(46.0);
    let foot = a.cut_bottom(38.0);
    a.cut_bottom(8.0);
    let share = a.cut_bottom(if st.discord.share.seen() { SHARED } else { SHARE });
    a.cut_bottom(10.0);
    shared(ui, share);
    let logo = rect(head.x, head.y + 1.0, 32.0, 32.0);
    ui.picture(&IconRef::App(DISCORD.into()), logo);
    ui.spot(logo, tr("Open Discord"), 16.0, Act::Show(DISCORD.into())).tip = Some(tr("Open Discord").into());
    head.cut_left(42.0);
    let name = if call.channel.is_empty() { tr("Call") } else { &call.channel };
    if call.server.is_empty() {
        ui.text(name, rect(head.x, head.y, head.w, 34.0), 15.0, 600, c.text);
    } else {
        ui.text(name, rect(head.x, head.y - 1.0, head.w, 19.0), 15.0, 600, c.text);
        ui.text(&call.server, rect(head.x, head.y + 18.0, head.w, 16.0), 12.0, 400, c.dim);
    }
    ui.out.body = Some((a, call.people.len() as f32 * CALLER));
    let (l, r) = (foot.w - 52.0, 44.0);
    let cells = rect(foot.x, foot.y, l, foot.h).columns(2, 8.0);
    let button = |ui: &mut Ui, r: Rect, on: bool, label: &str, act: Act, icon: &dyn Fn(&Ui, Rect, vitral_core::color::Color)| {
        if !on {
            ui.p.fill(r, r.h / 2.0, c.track);
        }
        let ink = off(ui, r, on);
        let w = ui.p.measure(label, 12.5, 600) + 24.0;
        let mut row = r.center(w.min(r.w - 12.0), r.h);
        icon(ui, row.cut_left(16.0), ink);
        row.cut_left(6.0);
        ui.text(label, row, 12.5, 600, ink);
        ui.spot(r, label, r.h / 2.0, act).role = Role::Toggle(on);
    };
    let (muted, deaf) = (call.silent(), call.deaf);
    button(ui, cells[0], muted, if muted { tr("Be heard again") } else { tr("Mute mic") }, Act::CallMute(!muted), &|ui, r, ink| ui.p.icon(if muted { g::MIC_OFF } else { g::MIC }, r, 15.0, ink));
    button(ui, cells[1], deaf, if deaf { tr("Hear again") } else { tr("Deafen") }, Act::CallDeafen(!deaf), &|ui, r, ink| headphones(ui, r, 15.0, deaf, ink));
    let out = rect(foot.right() - r, foot.y, r, foot.h);
    ui.p.fill(out, out.h / 2.0, c.track);
    ui.p.icon(g::HANG_UP, out, 15.0, c.bad);
    ui.spot(out, tr("Leave the call"), out.h / 2.0, Act::CallLeave).tip = Some(tr("Leave the call").into());
}
/// What is going on with it.
pub fn doing(s: &Sharing) -> &'static str {
    match s {
        Sharing { ends: true, .. } => tr("Stopping…"),
        Sharing { next: Some(_), on: true, .. } => tr("Changing…"),
        Sharing { next: Some(_), .. } => tr("Starting…"),
        _ => tr("Your friends can see it"),
    }
}
/// The button to share the screen, or what is shared.
fn shared(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.discord.share;
    if !s.seen() {
        ui.button(r, Some(g::SCREEN), tr("Share screen"), Kind::Normal, Act::Open(What::Share(true)));
        return;
    }
    ui.p.fill(r, 16.0, c.good.alpha(0.12));
    ui.p.stroke(r, 16.0, 1.0, c.good.alpha(0.35));
    let mut q = r.inset(10.0, 10.0);
    let mut top = q.cut_top(47.0);
    let pic = top.cut_left(84.0);
    top.cut_left(12.0);
    let act = |a: Act| if s.busy() { Act::None } else { a };
    thumb(ui, s.goal(), pic, 8.0);
    ui.spot(pic, tr("Choose something else"), 8.0, act(Act::Open(What::Share(true)))).tip = Some(tr("Choose something else").into());
    ui.text(s.goal().map_or(tr("Your screen"), |g| &g.name), rect(top.x, top.y + 5.0, top.w, 19.0), 13.5, 600, c.text);
    ui.text(doing(s), rect(top.x, top.y + 24.0, top.w, 16.0), 12.0, 400, c.dim);
    q.cut_top(10.0);
    let cells = q.columns(2, 8.0);
    ui.button(cells[0], Some(g::SWAP), tr("Change"), Kind::Normal, act(Act::Open(What::Share(true))));
    end(ui, cells[1]);
}
/// The button that ends it.
fn end(ui: &mut Ui, r: Rect) {
    let busy = ui.st.discord.share.busy();
    ui.p.fill(r, 14.0, ui.c.track);
    ui.center(tr("Stop sharing"), r, 13.0, 600, ui.c.bad.alpha(if busy { 0.5 } else { 1.0 }));
    ui.spot(r, tr("Stop sharing"), 14.0, if busy { Act::None } else { Act::ShareStop });
}
/// The desktop of a screen, or the icon of a program.
fn thumb(ui: &Ui, g: Option<&Goal>, r: Rect, q: f32) {
    let c = ui.c;
    let desktop = g.filter(|g| matches!(g.source, Source::Screen(_))).and_then(|g| ui.st.icon(&g.picture));
    match (desktop, g) {
        (Some(b), _) => ui.p.image(&b, r, q, 1.0),
        (_, Some(g)) if matches!(g.source, Source::Window(_)) => {
            ui.p.fill(r, q, c.track);
            ui.picture(&IconRef::App(g.picture.clone()), r.center(28.0, 28.0));
        }
        _ => {
            ui.p.fill(r, q, c.track);
            ui.p.icon(g::SCREEN, r, 20.0, c.dim);
        }
    }
    ui.p.stroke(r, q, 1.0, c.line);
}
/// The screens and the open programs, to choose what the others see.
fn choose(ui: &mut Ui, mut a: Rect, back: bool) {
    let (st, c) = (ui.st, ui.c);
    let mut head = a.cut_top(TITLE);
    head = rect(head.x, head.y, head.w, 32.0);
    if back {
        ui.icon_button(head.cut_left(32.0), g::BACK, tr("Back"), Act::Open(What::Widget(Island::Discord)));
        head.cut_left(8.0);
    }
    let s = &st.discord.share;
    ui.text(if s.seen() { tr("Choose something else") } else { tr("What do you want to share?") }, head, 15.0, 600, c.text);
    if s.seen() {
        end(ui, a.cut_bottom(FOOT - 12.0));
        a.cut_bottom(12.0);
    }
    let cols = choice(st, ui.ctx.h - 90.0).0;
    let screens: Vec<_> = (1..=st.views.len()).filter_map(|n| st.screen_goal(n)).collect();
    let windows = st.window_goals();
    for (name, goals) in [(tr("Screens"), screens), (tr("Open programs"), windows)] {
        ui.text(name, a.cut_top(LABEL), 12.5, 600, c.dim);
        if goals.is_empty() {
            ui.text(tr("No program has a window open"), a.cut_top(TILE.1).cut_top(24.0), 13.0, 400, c.faint);
        }
        for row in goals.chunks(cols) {
            // shortcut: from some forty windows on a small screen the last are left out; let it scroll if anybody has them.
            if a.h < TILE.1 - 1.0 {
                break;
            }
            for (g, r) in row.iter().zip(a.cut_top(TILE.1).columns(cols, 8.0)) {
                tile(ui, g, rect(r.x, r.y, r.w, r.h - 8.0));
            }
        }
        a.cut_top(6.0);
    }
}
/// What it looks like now, with its name.
fn tile(ui: &mut Ui, g: &Goal, r: Rect) {
    let c = ui.c;
    let s = &ui.st.discord.share;
    let on = s.goal().is_some_and(|o| o.source == g.source);
    let shot = rect(r.x, r.y, r.w, r.h - 20.0);
    thumb(ui, Some(g), shot, 9.0);
    if on {
        ui.p.stroke(shot, 9.0, 2.0, c.good);
    }
    if let Source::Window(h) = g.source {
        ui.out.thumbs.push((h, shot.inset(4.0, 4.0)));
    }
    let mut name = rect(r.x + 2.0, shot.bottom() + 3.0, r.w - 4.0, 17.0);
    if let Source::Window(_) = g.source {
        ui.picture(&IconRef::App(g.picture.clone()), name.cut_left(14.0).center(14.0, 14.0));
        name.cut_left(5.0);
    }
    ui.text(&g.name, name, 12.0, if on { 600 } else { 400 }, c.text);
    let act = if on || s.busy() { Act::None } else { Act::Share(g.source) };
    let s = ui.spot(r, &g.name, 10.0, act);
    (s.role, s.detail) = (Role::Radio(on), if on { tr("Your friends can see it").into() } else { String::new() });
}
/// Those in the call, as many as there are.
fn callers(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    for (i, p) in st.discord.call.iter().flat_map(|c| &c.people).enumerate() {
        let mut r = rect(a.x, a.y + i as f32 * CALLER, a.w, CALLER);
        if !ui.p.sees(r) {
            continue;
        }
        // The ring needs some room at the edge.
        r.cut_left(2.0);
        person(ui, p, r.cut_left(28.0).center(28.0, 28.0));
        r.cut_left(10.0);
        if !p.me {
            let line = r.cut_right(100.0);
            let v = (p.volume / 2.0).clamp(0.0, 1.0);
            let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
            ui.p.fill(b, 3.0, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
            ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
            let s = ui.spot(line.center(line.w, 24.0), &p.name, 0.0, Act::Slide(Slide::Person(p.id.clone())));
            (s.role, s.glow, s.value) = (Role::Slider, None, v);
            r.cut_right(10.0);
        }
        ui.text(&p.name, r, 13.0, 600, c.text);
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}%") } else { format!("{p:.0}%") };
    if vitral_core::i18n::spanish() || vitral_core::i18n::french() {
        s.replace('.', ",")
    } else {
        s
    }
}
/// How hard something works, now and in the last minutes, and for whom.
fn work(ui: &mut Ui, mut a: Rect, name: &str, now: f32, then: &std::collections::VecDeque<f32>, by: By) {
    let c = ui.c;
    title(ui, &mut a, name, "");
    let mut r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    r = r.inset(14.0, 12.0);
    ui.text(&percent(now), r.cut_left(86.0), 26.0, 600, c.text);
    let mut h = vec![0.0; 60usize.saturating_sub(then.len())];
    h.extend(then);
    ui.p.chart(r, &h, 2.0, load_color(&c, now), true);
    top(ui, a, by);
}
fn top(ui: &mut Ui, mut a: Rect, by: By) {
    let (st, c) = (ui.st, ui.c);
    let head = match by {
        By::Memory => tr("Takes the most memory"),
        By::Cpu => tr("Works the hardest"),
        By::Gpu => tr("Draws the most"),
    };
    ui.text(head, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        let much = match by {
            By::Memory => bytes(p.memory),
            By::Cpu => share(p.cpu),
            By::Gpu => share(p.gpu),
        };
        ui.right(&much, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, vitral_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} km/h", w.wind)), (tr("Humidity"), format!("{:.0}%", w.humidity))]) {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, vitral_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { format!("{rain:.0}%") } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, vitral_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: vitral_core::feeds::Sky) -> &'static str {
    use vitral_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {} {}", window_name(w), tr("at this pace runs out in"), span(s)))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Links)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
/// When a limit is back, the way the user wants to be told.
pub fn back(st: &State, at: i64, now: i64) -> String {
    match st.cfg.ai.until {
        Until::Left => format!("{} {}", tr("resets in"), span(at - now)),
        Until::Hour => {
            // One that is back at eight may say 7:59:59.
            let (at, now) = [at + 30, now].map(vitral_platform::util::to_local).into();
            told(at, now, &st.clock(vitral_core::date::minutes(at)))
        }
    }
}
/// Both as the clock of this PC shows them.
fn told(at: i64, now: i64, hour: &str) -> String {
    let d = Date::of(at);
    let s = match d.days() - Date::of(now).days() {
        0 => tr("back today at {}").to_string(),
        1 => tr("back tomorrow at {}").to_string(),
        _ => tr("back on {day} at {}").replace("{day}", &format!("{} {}", vitral_core::i18n::weekday(d.weekday()), d.d)),
    };
    // In Spanish one o'clock is one only.
    s.replace("{}", hour).replace("a las 1:", "a la 1:")
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = format!("{} {}", tr("Last seen"), span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => back(st, w.resets_at, now),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(
            &plural(p.spare as u64, "reset left to use", "resets left to use", ["renovación por usar", "renovaciones por usar"]),
            q.cut_top(LINE),
            12.0,
            400,
            c.dim,
        );
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Islands)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => vitral_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let mut matches = st.players.iter().filter(|p| st.player_app(&p.app) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let rows = list.len().div_ceil(4).max(1);
    let step = ((area.h - 20.0) / rows as f32).min(176.0);
    for (n, w) in list.iter().enumerate() {
        let r = rect(13.0 + (n % 4) as f32 * 236.0, 13.0 + (n / 4) as f32 * step, PREVIEW.0, step - 6.0);
        let on = w.hwnd == st.active;
        if on {
            ui.p.fill(r, 15.0, c.accent.alpha(0.18));
        }
        ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd)).role = Role::Radio(on);
        preview(ui, w, r, true, player);
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if !w.minimized {
        ui.out.thumbs.push((w.hwnd, shot));
    } else if let Some(id) = ui.st.owner.get(&w.hwnd) {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = ui.st.pal.accent;
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
        // The last picture Windows has of it goes over the icon. Of our own there is none.
        if !ui.st.is_own(w.hwnd) {
            ui.out.thumbs.push((w.hwnd, shot));
        }
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        let all: Vec<_> = plans(st).cloned().collect();
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w == What::Widget(Island::Discord) {
        return callers(ui, a);
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = vitral_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_says_at_what_time_it_is_back() {
        // Wednesday the 6th of January 2027, ten in the evening.
        let now = Date::new(2027, 1, 6).at(22 * 60);
        assert_eq!(told(now + 3600, now, "11:00 PM"), "back today at 11:00 PM");
        assert_eq!(told(now + 2 * 3600, now, "0:00"), "back tomorrow at 0:00");
        assert_eq!(told(now + 5 * DAY, now, "22:00"), "back on Monday 11 at 22:00");
    }
    #[test]
    fn what_can_be_shared() {
        let mut st = example();
        // Discord and what is put away are not offered.
        let more = |hwnd, exe: &str, minimized| Win { hwnd, exe: exe.into(), minimized, ..st.wins[0].clone() };
        let more = [more(2, r"C:\Discord\app\Discord.exe", false), more(3, r"C:\Apps\Notes.exe", true)];
        st.wins.extend(more);
        st.owner.extend([(2, "Discord".into()), (3, "Notes".into())]);
        assert_eq!(st.window_goals().iter().map(|g| g.source).collect::<Vec<_>>(), [Source::Window(1)]);
        // However many there are, they fit: side by side if they have to.
        st.views = vec![(0, 0, 10, 10); 2];
        for n in 10..45 {
            st.wins.push(Win { hwnd: n, ..st.wins[0].clone() });
            st.owner.insert(n, "Player".into());
            let (cols, _, h) = choice(&st, 774.0);
            assert!(h < 774.0 && cols <= 8, "{n}: {cols} {h}");
        }
    }

    fn example() -> State {
        let mut st = State::new(Default::default(), vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), title: String::new(), artist: String::new(), cover: None, playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }
}

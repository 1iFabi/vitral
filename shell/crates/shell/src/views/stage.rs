//! What a page of the settings is about, as it is: the user's own bar, islands and panels, painted small by the views
//! that paint them for real. What needs something to show and has nothing yet borrows a made-up day.
use crate::layout;
use crate::render::view;
use crate::state::*;
use crate::ui::*;
use crate::views;
use vitral_compose::{Bitmap, Painter};
use vitral_core::agents::Phase;
use vitral_core::color::Color;
use vitral_core::config::{Agents, Config, Cut, Glass, Hide, Island, Part};
use vitral_core::i18n::{spanish, tr};
use vitral_core::{rect, Rect};
use std::rc::Rc;

const ROUND: f32 = 16.0;

/// Whether the page has it above the list, as wide as the window, or beside it.
pub fn wide(st: &State, p: Page) -> bool {
    match p {
        Page::General | Page::Look | Page::Bar | Page::Islands => !st.cfg.general.only,
        _ => false,
    }
}

pub fn draw(ui: &mut Ui, p: Page, r: Rect) {
    let st = ui.st;
    let cfg = &st.cfg;
    let kept = |v: Vec<Shown>, ui: &mut Ui| pictures(ui, r, v);
    match p {
        Page::General | Page::Look if cfg.general.only => {
            let start = Shown("start", "win-start", tr("Search"), cfg.general.search_key, |c| c.general.search_key ^= true);
            let peek = Shown("peek", "peek-none", tr("A look at files"), cfg.general.peek, |c| c.general.peek ^= true);
            kept(vec![start, peek, Shown("fan", "", tr("Wallpapers"), cfg.general.fan, |c| c.general.fan ^= true)], ui)
        }
        Page::General | Page::Look | Page::Islands => desk(ui, r, 1240.0, p),
        Page::Bar => bar(ui, r),
        Page::Home if cfg.general.only => {
            wall(ui, r);
            if st.weather.is_some() {
                fit(ui, st, &What::Weather, r);
            } else {
                sampled(st, |s| fit(ui, s, &What::Weather, r));
                veil(ui, r);
            }
        }
        Page::Home => {
            wall(ui, r);
            sampled(st, |s| {
                s.month = true;
                fit(ui, s, &What::Home, r)
            });
        }
        Page::Music => {
            wall(ui, r);
            sampled(st, |s| {
                (s.code, s.timer, s.toast) = (None, None, None);
                s.cfg.bar.show(Part::Music, true);
                s.song_tab = if st.cfg.widgets.words || st.cfg.widgets.lyrics { SongTab::Words } else { SongTab::Heard };
                if !st.cfg.widgets.heard {
                    s.heard.clear();
                }
                let mut a = r;
                let ctx = Ctx { apps: 0, monitor: s.main, w: 1240.0, h: 900.0 };
                let what = What::Island(Island::Pill);
                let size = views::size(s, ui.p.shared(), ctx, &what);
                let w = views::bar::line_width(s, ui.p.shared()).unwrap_or(size.0).max(size.0).min(r.w - 24.0);
                piece(ui.p, s, ctx, &what, a.cut_top(size.1 + 24.0).center(w, size.1), &Behind::new(ui, r));
                if !st.cfg.bar.has(Part::Music) {
                    veil(ui, rect(r.x, r.y, r.w, size.1 + 24.0));
                }
                fit(ui, s, &What::Music, a);
            });
        }
        Page::Alerts => alerts(ui, r),
        Page::Search => {
            let files = Shown("files", "files-none", tr("Find files"), cfg.search.files, |c| c.search.files ^= true);
            let peek = Shown("peek", "peek-none", tr("A look at files with the space bar"), cfg.general.peek, |c| c.general.peek ^= true);
            let menu = Shown("menu", "win-menu", tr("Menu of the desktop and folders"), cfg.general.desktop_menu, |c| c.general.desktop_menu ^= true);
            kept(vec![files, peek, menu], ui)
        }
        Page::Tools => {
            let keys = |c| super::caps::combo(cfg.general.combo(c), "+");
            let (copied, fan) = (keys(Cut::Clips), keys(Cut::Walls));
            // It has nothing to show unless what is copied is remembered.
            let turn = |c: &mut Config| {
                let on = c.feeds.clipboard && c.general.clips_key;
                (c.general.clips_key, c.feeds.clipboard) = (!on, c.feeds.clipboard || !on);
            };
            let clips = Shown("clips", "win-clips", &copied, cfg.feeds.clipboard && cfg.general.clips_key, turn);
            let (key, turn): (_, fn(&mut Config)) =
                if cfg.general.only { (cfg.general.search_key, |c| c.general.search_key ^= true) } else { (cfg.general.win_key, |c| c.general.win_key ^= true) };
            let mut v = vec![Shown("start", "win-start", tr("Windows key"), key, turn), Shown("alttab", "win-alttab", "Alt+Tab", cfg.general.alt_tab, |c| c.general.alt_tab ^= true)];
            if !cfg.general.only {
                v.push(Shown("volume", "win-volume", tr("Volume keys"), cfg.general.media_keys, |c| c.general.media_keys ^= true));
            }
            v.push(Shown("fan", "", &fan, cfg.general.fan, |c| c.general.fan ^= true));
            v.push(clips);
            kept(v, ui)
        }
        // Lists, over all the room there is.
        Page::Keys | Page::Links => {}
        Page::Ai => {
            wall(ui, r);
            let what = What::Widget(Island::Ai);
            if st.accounts.is_empty() {
                sampled(st, |s| fit(ui, s, &what, r));
                veil(ui, r);
            } else {
                fit(ui, st, &what, r);
            }
        }
    }
}

/// The made-up day with the colours and the settings of the user.
fn sampled<R>(st: &State, f: impl FnOnce(&mut State) -> R) -> R {
    let mut day = st.sample.borrow_mut();
    let s = day.get_or_insert_with(|| Box::new(crate::render::sample(st)));
    s.cfg = st.cfg.clone();
    (s.pal, s.accent, s.wallpaper) = (st.pal, st.accent, st.wallpaper.clone());
    *s.icons.borrow_mut() = st.icons.borrow().clone();
    let out = f(s);
    st.wanted.borrow_mut().extend(s.wanted.borrow_mut().drain());
    out
}

/// The wallpaper, as sharp as this needs it once it is there.
fn sharp(ui: &Ui) -> Option<Rc<Bitmap>> {
    let small = ui.st.wallpaper.as_ref()?;
    ui.st.icon(&format!("{}{:p}", crate::icons::NOW, Rc::as_ptr(small))).or(Some(small.clone()))
}
fn wall(ui: &mut Ui, r: Rect) {
    match sharp(ui) {
        Some(b) => ui.p.image(&b, r, ROUND, 1.0),
        None => ui.p.fill(r, ROUND, ui.c.well),
    }
}
/// What is behind the glass: the wallpaper out of focus, and where all of it is.
struct Behind(Option<Rc<Bitmap>>, Rect);
impl Behind {
    fn new(ui: &Ui, r: Rect) -> Behind {
        let small = ui.st.wallpaper.clone();
        let soft = small.as_ref().and_then(|b| ui.st.icon(&format!("{}{:p}", crate::icons::SOFT, Rc::as_ptr(b))));
        Behind(soft.or(small).filter(|_| ui.st.cfg.look.glass != Glass::Solid), r)
    }
    /// The same for what is painted in `r`, `k` times as large.
    fn from(&self, r: Rect, k: f32) -> Behind {
        Behind(self.0.clone(), self.1.offset(-r.x, -r.y).scale(1.0 / k))
    }
}
/// It is off.
fn veil(ui: &Ui, r: Rect) {
    ui.p.fill(r, ROUND, ui.c.solid.alpha(0.62));
}

/// One of the pieces on its glass.
fn piece(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect, behind: &Behind) {
    let q = views::radius(w, r);
    for i in (1..=if st.cfg.look.shadow { 7 } else { 0 }).rev() {
        let g = i as f32 * 2.0;
        p.fill(rect(r.x - g, r.y - g + 4.0, r.w + 2.0 * g, r.h + 2.0 * g), q + g, Color::BLACK.alpha(if st.pal.dark { 0.03 } else { 0.012 }));
    }
    match &behind.0 {
        Some(b) => {
            p.image_in(b, behind.1, r, q, 1.0);
            let more = if matches!(w, What::Island(_)) { 0.0 } else { 0.15 };
            let tint = |c: Color| c.alpha((c.a + more).min(1.0));
            p.fill_gradient(r, q, &[(0.0, tint(st.pal.tint.0)), (1.0, tint(st.pal.tint.1))], false);
        }
        None => p.fill(r, q, st.pal.solid),
    }
    p.stroke(r, q, 1.0, st.pal.rim);
    view(p, st, ctx, w, r);
}

/// A panel in the middle of `r`, as large as fits.
fn fit(ui: &mut Ui, st: &State, w: &What, r: Rect) {
    let ctx = Ctx { apps: 8, monitor: st.main, w: 1600.0, h: 1000.0 };
    let (pw, ph) = views::size(st, ui.p.shared(), ctx, w);
    let k = ((r.w - 28.0) / pw).min((r.h - 28.0) / ph).min(1.0);
    let q = r.center(pw * k, ph * k);
    let behind = Behind::new(ui, r).from(q, k);
    ui.p.scaled(q, k, |p| {
        let a = p.area();
        piece(p, st, ctx, w, a, &behind)
    });
}

/// The whole desktop, of a screen `wide` units wide. Its pieces lead to their pages; on the first page they have names.
fn desk(ui: &mut Ui, r: Rect, wide: f32, here: Page) {
    let st = ui.st;
    wall(ui, r);
    // Never larger than life: it is only so high, and its pieces would lie on each other.
    let wide = wide.max(r.w);
    let k = r.w / wide;
    let mut ctx = Ctx { apps: 0, monitor: st.main, w: wide, h: r.h / k };
    st.model.set(true);
    let all = layout::islands(st, ui.p.shared(), &mut ctx, None);
    ui.p.clip(r);
    let behind = Behind::new(ui, r).from(r, k);
    ui.p.scaled(r, k, |p| all.iter().for_each(|(i, q)| piece(p, st, ctx, &What::Island(*i), *q, &behind)));
    ui.p.unclip();
    st.model.set(false);
    let map = here == Page::General;
    let to = |p| Act::Open(What::Settings(p));
    if here != Page::Look {
        ui.spot(r, tr("Appearance"), ROUND, to(Page::Look)).glow = None;
    }
    let at = |q: Rect| rect(r.x + q.x * k, r.y + q.y * k, q.w * k, (q.h * k).min(r.bottom() - r.y - q.y * k));
    let mut tags = vec![(r.cx(), r.y + r.h * 0.52, Page::Look)];
    let mut named = [false; 2];
    // Under what is at the top, over what is at the bottom.
    let beside = |q: Rect| if q.cy() < r.cy() { q.bottom() + 17.0 } else { q.y - 17.0 };
    for (i, q) in &all {
        let q = at(*q);
        let page = match i {
            Island::Pill => Page::Music,
            Island::Apps => Page::Bar,
            Island::Clock => Page::Home,
            Island::Ai => Page::Ai,
            Island::Discord => Page::Links,
            _ => Page::Islands,
        };
        // Nothing leads to where one is already, nor to what is behind it.
        ui.spot(q, super::settings::island_name(*i), q.h / 2.0, if page == here { Act::None } else { to(page) }).glow = (page != here).then_some(q.h / 2.0);
        match i {
            _ if !map => {}
            Island::Pill => tags.push((q.cx(), beside(q), page)),
            Island::Apps => tags.push((q.cx(), q.y - 17.0, page)),
            // One name for those on either side.
            _ if page == Page::Islands => {
                let side = (q.cx() > r.cx()) as usize;
                if !std::mem::replace(&mut named[side], true) {
                    tags.push((q.cx().clamp(r.x + 50.0, r.right() - 50.0), beside(q), page));
                }
            }
            _ => {}
        }
    }
    for (x, y, page) in tags.into_iter().filter(|_| map) {
        let name = super::settings::page(page).1;
        let w = ui.p.measure(name, 12.5, 600) + 22.0;
        let t = rect((x - w / 2.0).round(), (y - 12.0).round(), w, 24.0);
        let (ground, letters) = ui.c.label;
        ui.p.fill(t, 8.0, ground);
        ui.center(name, t, 12.5, 600, letters);
        ui.spot(t, name, 8.0, to(page));
    }
}

/// The dock from up close, and what hides it.
fn bar(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    wall(ui, r);
    ui.p.clip(r);
    let k = 1.2;
    let mut ctx = Ctx { apps: 0, monitor: st.main, w: r.w / k, h: r.h / k };
    st.model.set(true);
    // Alone: this is too narrow for the islands beside it.
    let dock = (st.cfg.general.replace_taskbar && !st.cfg.general.only).then(|| layout::dock(st, ui.p.shared(), &mut ctx, None));
    let behind = Behind::new(ui, r).from(r, k);
    ui.p.scaled(r, k, |p| {
        let c = st.pal;
        // A window, as far down as it goes with this setting.
        let floor = if st.cfg.bar.hide == Hide::Never && st.cfg.bar.reserve_space && dock.is_some() { ctx.h - views::bar::DOCK - 8.0 } else { ctx.h + 20.0 };
        let win = rect(ctx.w * 0.17, 22.0, ctx.w * 0.66, floor - 22.0);
        p.fill(win, 10.0, c.solid.alpha(0.93));
        p.stroke(win, 10.0, 1.0, c.line);
        for i in 0..3 {
            p.circle(win.right() - 16.0 - i as f32 * 15.0, win.y + 14.0, 3.5, c.track);
        }
        for i in 0..5 {
            p.fill(rect(win.x + 20.0, win.y + 34.0 + i as f32 * 17.0, win.w * [0.5, 0.8, 0.72, 0.84, 0.4][i], 6.0), 3.0, c.track);
        }
        let Some(d) = dock else { return };
        // What is left to see of it while it is away.
        let down = if st.cfg.bar.hide == Hide::Never { 0.0 } else { d.h.min(views::bar::DOCK) - 9.0 };
        piece(p, st, ctx, &What::Island(Island::Apps), d.offset(0.0, down), &behind);
    });
    ui.p.unclip();
    st.model.set(false);
}

/// What the pill can say, one below the other, and which of it it says.
fn alerts(ui: &mut Ui, r: Rect) {
    wall(ui, r);
    let st = ui.st;
    let a = &st.cfg.alerts;
    let quiet = a.do_not_disturb;
    let whole = r.inset(14.0, 10.0);
    let cells = [0.0, 1.0, 2.0].map(|n| rect(whole.x, whole.y + n * whole.h / 3.0, whole.w, whole.h / 3.0));
    sampled(st, |s| {
        let soon = std::time::Instant::now() + std::time::Duration::from_secs(3600);
        (s.timer, s.track, s.volume_until) = (None, None, None);
        let ctx = Ctx { apps: 0, monitor: s.main, w: 1240.0, h: 900.0 };
        let what = What::Island(Island::Pill);
        let said: [(_, _, fn(&mut Config)); 3] = [
            (tr("Notifications"), a.in_pill && !quiet, |c| {
                let on = c.alerts.in_pill && !c.alerts.do_not_disturb;
                c.alerts.in_pill = !on;
                if !on {
                    c.alerts.hush(false, 0);
                }
            }),
            (tr("Login codes"), a.codes, |c| c.alerts.codes ^= true),
            (tr("Agents"), a.agents != Agents::Off, |c| c.alerts.agents = if c.alerts.agents == Agents::Off { Agents::Needed } else { Agents::Off }),
        ];
        for (n, (cell, (name, on, turn))) in cells.into_iter().zip(said).enumerate() {
            s.toast = s.notes.first().filter(|_| n == 0).map(|n| Toast { note: n.clone(), until: soon, to: To::Sender });
            let code = s.code.take();
            s.agents = Some(vec![crate::render::agent(if spanish() { "Tema oscuro para los ajustes" } else { "Dark theme for the settings" }, Phase::Question)]);
            let events = std::mem::take(&mut s.events);
            if n == 1 {
                s.code = Some(Code { digits: "482913".into(), from: String::new(), copied: false, until: soon });
            }
            let size = views::size(s, ui.p.shared(), ctx, &what);
            let k = ((cell.w - 8.0) / size.0).min(1.0);
            let mut q = cell.center(cell.w, size.1 * k + 30.0);
            let at = q.cut_top(size.1 * k).center(size.0 * k, size.1 * k);
            let behind = Behind::new(ui, r).from(at, k);
            ui.p.scaled(at, k, |p| {
                let a = p.area();
                piece(p, s, ctx, &what, a, &behind)
            });
            q.cut_top(8.0);
            state(ui, q, name, on);
            if !on {
                veil(ui, rect(r.x, cell.y, r.w, cell.h - 26.0).inset(0.0, 1.0));
            }
            ui.spot(rect(r.x, cell.y, r.w, cell.h).inset(3.0, 3.0), name, ROUND - 3.0, Act::Set(Rc::new(turn))).role = Role::Toggle(on);
            (s.code, s.events, s.toast) = (code, events, None);
        }
        s.agents = None;
    });
}
/// A name with a tick, or with an empty circle.
fn state(ui: &mut Ui, r: Rect, name: &str, on: bool) {
    let w = ui.p.measure(name, 12.5, 600).min(r.w - 50.0) + 40.0;
    let t = r.center(w, 24.0);
    let (ground, letters) = ui.c.label;
    ui.p.fill(t, 12.0, ground);
    if on {
        super::welcome::tick(ui, t.x + 13.0, t.cy(), 7.0, true);
    } else {
        ui.p.ring(t.x + 13.0, t.cy(), 6.0, 1.5, 1.0, letters, letters);
    }
    ui.text(name, rect(t.x + 27.0, t.y, w - 34.0, t.h), 12.5, 600, letters);
}

/// What it is like with it and without it, its name, whether it is on, and what changes that.
struct Shown<'a>(&'static str, &'static str, &'a str, bool, fn(&mut Config));
fn pictures(ui: &mut Ui, r: Rect, all: Vec<Shown>) {
    let gap = 10.0;
    // All of a picture is seen: the words are beside it, or under the only one.
    const SHAPE: f32 = 1.87;
    let alone = all.len() == 1;
    let w = if alone { r.w - 12.0 } else { (((r.h - gap * (all.len() - 1) as f32) / all.len() as f32 - 12.0) * SHAPE).min(r.w * 0.64) };
    let h = w / SHAPE;
    let mut y = r.y;
    for Shown(yes, no, name, on, turn) in all {
        let cell = rect(r.x, y, r.w, h + 12.0 + if alone { 58.0 } else { 0.0 });
        y = cell.bottom() + gap;
        ui.p.fill(cell, ROUND, ui.c.card);
        let q = rect(cell.x + 6.0, cell.y + 6.0, w, h);
        picture(ui, if on || no.is_empty() { yes } else { no }, q, ROUND - 5.0);
        if !on && no.is_empty() {
            veil(ui, q);
        }
        if on {
            ui.p.stroke(cell, ROUND, 1.5, ui.c.accent);
        }
        let mut words = if alone { rect(cell.x + 14.0, q.bottom(), w - 16.0, 64.0) } else { rect(q.right() + 14.0, cell.y, cell.right() - q.right() - 24.0, cell.h) };
        let tall = ui.p.height(name, 13.0, 600, words.w - 28.0);
        words = words.center(words.w, tall + 20.0);
        super::welcome::tick(ui, words.x + 9.0, words.y + 9.0, 9.0, on);
        words.cut_left(28.0);
        let style = vitral_compose::TextStyle { wrap: true, ..Ui::style(13.0, 600, if on { ui.c.text } else { ui.c.dim }, vitral_compose::Align::Left) };
        ui.p.text(name, rect(words.x, words.y, words.w, tall + 1.0), style);
        ui.text(if on { tr("On") } else { tr("Off") }, rect(words.x, words.y + tall + 2.0, words.w, 17.0), 12.0, 400, if on { ui.c.accent } else { ui.c.faint });
        ui.spot(cell, name, ROUND, Act::Set(Rc::new(turn))).role = Role::Toggle(on);
    }
}
/// One of the pictures that came with the program.
pub fn picture(ui: &Ui, pic: &str, r: Rect, round: f32) {
    let own = format!("{pic}-{}", if spanish() { "es" } else { "en" });
    let key = format!("{}{}", crate::icons::SHOW, if crate::icons::comes_with(&own) { &own } else { pic });
    match ui.st.icon(&key) {
        Some(b) => ui.p.image(&b, r, round, 1.0),
        None => ui.p.fill(r, round, ui.c.track),
    }
}

/// The music opening and an app that is being opened: with a bounce and a hop, or without.
pub fn motion(ui: &mut Ui, springy: bool, r: Rect) {
    let st = ui.st;
    wall(ui, r);
    ui.p.clip(r);
    let c = st.pal;
    let s = (r.h * 0.24).round();
    let low = r.bottom() - s - 12.0;
    let full = rect(r.cx() - r.w * 0.32, r.y + 16.0, r.w * 0.64, low - r.y - 38.0);
    ui.p.fill(full, 14.0, c.solid.alpha(0.9));
    if springy {
        // How far it goes before it comes to rest.
        for (by, a) in [(5.0, 0.8), (10.0, 0.4)] {
            ui.p.stroke(full.inset(-by, -by * 0.7), 14.0 + by, 1.5, c.accent.alpha(a));
        }
    } else {
        ui.p.stroke(full, 14.0, 1.0, c.rim);
    }
    let mut q = full.inset(8.0, 7.0);
    let side = q.h.min(q.w * 0.35);
    let art = q.cut_left(side).center(side, side);
    match &st.cover {
        Some((_, b)) => ui.p.image(b, art, 7.0, 1.0),
        None => {
            ui.p.fill(art, 7.0, c.accent);
            ui.p.icon(g::MUSIC_NOTE, art, side * 0.5, c.on_accent);
        }
    }
    q.cut_left(10.0);
    let (title, by) = st.track.as_ref().filter(|t| !t.title.is_empty()).map_or((tr("Music"), ""), |t| (&t.title, &t.artist));
    let words = q.center(q.w, 34.0);
    ui.text(title, rect(words.x, words.y, words.w, 18.0), 12.5, 600, c.text);
    ui.text(by, rect(words.x, words.y + 17.0, words.w, 16.0), 11.0, 400, c.dim);
    let apps: Vec<_> = st.tasks.iter().take(3).map(|t| IconRef::App(t.id.clone())).collect();
    for (n, app) in apps.iter().enumerate() {
        let x = r.cx() + (n as f32 - (apps.len() - 1) as f32 / 2.0) * (s + 8.0) - s / 2.0;
        let hop = if springy && n == 1 { s * 0.42 } else { 0.0 };
        if hop > 0.0 {
            ui.p.fill(rect(x + s * 0.2, low + s - 3.0, s * 0.6, 3.0), 1.5, c.accent);
        }
        ui.picture(app, rect(x, low - hop, s, s));
    }
    ui.p.unclip();
}

/// An island on a bit of wallpaper, for choosing it. Without anything of the user's to show it has something made up.
pub fn island(ui: &mut Ui, i: Island, r: Rect) {
    let st = ui.st;
    // From close by.
    let all = rect(r.x - r.w * 0.6, r.y - r.h * 0.4, r.w * 2.2, r.h * 2.2);
    match sharp(ui) {
        Some(b) => ui.p.image_in(&b, all, r, 12.0, 1.0),
        None => ui.p.fill(r, 12.0, ui.c.well),
    }
    let what = What::Island(i);
    let one = |ui: &mut Ui, s: &State| {
        let ctx = Ctx { apps: 0, monitor: s.main, w: 1240.0, h: 900.0 };
        s.model.set(true);
        let size = views::size(s, ui.p.shared(), ctx, &what);
        let k = ((r.w - 20.0) / size.0.max(1.0)).min(1.0);
        let at = r.center(size.0 * k, size.1 * k);
        let behind = Behind::new(ui, all).from(at, k);
        ui.p.scaled(at, k, |p| {
            let a = p.area();
            piece(p, s, ctx, &what, a, &behind)
        });
        s.model.set(false);
    };
    let empty = match i {
        Island::Github => st.github.is_empty(),
        Island::Ai => st.accounts.is_empty(),
        Island::Discord => st.discord.call.is_none(),
        Island::Memory | Island::Cpu | Island::Disk | Island::Network => st.stats.disks.is_empty(),
        _ => false,
    };
    if empty { sampled(st, |s| one(ui, s)) } else { one(ui, st) }
}

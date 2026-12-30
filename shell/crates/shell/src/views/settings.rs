//! Settings. What a page is about stands there as it is, beside it or under it the list of what can be changed;
//! every change applies at once and shows. The pages are along the bottom.
use super::bar::{limit, utc};
use super::stage;
use crate::state::*;
use crate::ui::{Kind, *};
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::release::Version;
use smooth_core::search::fold;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 960.0;
pub const H: f32 = 700.0;
/// Smaller than this the pages along the bottom would not fit.
pub const LEAST: (f32, f32) = (820.0, 600.0);
/// The upper part, with the name of the page.
pub const HEAD: f32 = 60.0;
const STRIP: f32 = 62.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;
/// How far in the rows stand that belong to another.
const INSIDE: f32 = 22.0;
const GAP: f32 = 12.0;

pub fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::PERSON, tr("Vitral and you")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Islands => (g::EVEN, tr("Islands")),
        Page::Home => (g::HOME, tr("Panel and weather")),
        Page::Music => (g::MUSIC_NOTE, tr("Music")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Search => (g::SEARCH, tr("Search and files")),
        Page::Tools => (g::TOOLS, tr("Tools")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
    }
}
/// What it is called where there is little room.
fn short(p: Page) -> &'static str {
    match p {
        Page::Home => tr("Panel"),
        Page::Search => tr("Search"),
        Page::Ai => tr("AI"),
        _ => page(p).1,
    }
}
/// Without the bar there is nothing to choose about what is on it.
fn there(st: &State, p: Page) -> bool {
    !st.cfg.general.only || !matches!(p, Page::Bar | Page::Islands | Page::Music | Page::Alerts | Page::Ai)
}
/// What is looked for, if anything is.
fn sought(st: &State) -> Option<String> {
    let s = folded(st.draft(Field::Setting).trim());
    (!s.is_empty()).then_some(s)
}
fn folded(s: &str) -> String {
    s.chars().map(fold).collect()
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let st = ui.st;
    let find = sought(st);
    let mut a = ui.p.area();
    strip(ui, a.cut_bottom(STRIP), p, find.is_some());
    let mut a = a.inset(20.0, 14.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::MINIMISE, tr("Minimize"), Act::Minimise);
    head.cut_right(8.0);
    let field = head.cut_right(250.0);
    ui.field(field.center(field.w, 34.0), Field::Setting, tr("Search in the settings"), Some(g::SEARCH), 13.0);
    // Which version this is, as quiet as the page allows. A click says what changed in it.
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    head.cut_right(4.0);
    let q = head.cut_right((ui.p.measure(version, 12.0, 500) + 20.0).ceil());
    let q = q.center(q.w, 26.0);
    let newer = st.update.newer().is_some();
    ui.spot(q, &format!("Vitral {}", env!("CARGO_PKG_VERSION")), 13.0, Act::Toggle(What::Update));
    ui.center(version, q, 12.0, 500, if newer { c.accent } else { c.dim });
    head.cut_left(4.0);
    ui.text(if find.is_some() { tr("Search") } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    if find.is_none() {
        if stage::wide(st, p) {
            let r = a.cut_top((a.h * 0.42).clamp(170.0, 280.0));
            stage::draw(ui, p, r);
            a.cut_top(6.0);
        } else if p != Page::Keys {
            let r = a.cut_left((a.w * 0.44).round());
            stage::draw(ui, p, rect(r.x, r.y, r.w, r.h - 4.0));
            a.cut_left(16.0);
        }
    }
    // Measure the page by laying it out without painting.
    let mut l = List::new(ui, rect(0.0, 0.0, a.w, 1e5), true, p);
    l.all(p);
    let (h, none) = (l.bottom(), l.find.is_some() && !l.headed);
    if none {
        return ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Setting));
    }
    ui.out.body = Some((a, h + 12.0));
}

/// All pages along the bottom, each as wide as its name.
fn strip(ui: &mut Ui, r: Rect, p: Page, finding: bool) {
    let c = ui.c;
    ui.p.fill(rect(r.x + 20.0, r.y, r.w - 40.0, 1.0), 0.0, c.line);
    let pages: Vec<_> = Page::ALL.into_iter().filter(|x| there(ui.st, *x)).map(|x| (x, ui.p.measure(short(x), 11.5, 600))).collect();
    let words: f32 = pages.iter().map(|x| x.1).sum();
    let room = ((r.w - 24.0 - words) / pages.len() as f32).min(34.0);
    let mut x = r.cx() - (words + room * pages.len() as f32) / 2.0;
    for (n, w) in pages {
        let q = rect(x, r.y + 7.0, w + room, r.h - 14.0).inset(1.0, 0.0);
        x += w + room;
        let on = n == p && !finding;
        if on {
            ui.p.fill(q, 12.0, c.card);
            ui.out.ring = Some((q, 12.0));
        }
        ui.spot(q, page(n).1, 12.0, Act::Open(What::Settings(n))).role = Role::Radio(on);
        ui.p.icon(page(n).0, rect(q.x, q.y + 6.0, q.w, 20.0), 16.0, if on { c.accent } else { c.dim });
        ui.center(short(n), rect(q.x, q.y + 27.0, q.w, 16.0), 11.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        if n == Page::General && ui.st.update.newer().is_some() {
            ui.p.circle(q.cx() + 13.0, q.y + 9.0, 3.5, c.accent);
        }
    }
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    List::new(ui, a, false, p).all(p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// Two columns, if there are any: all the room, how far down each has got, and which one `a` is
    /// (2: both together).
    columns: Option<(Rect, [f32; 2], usize)>,
    /// How far in we are. What belongs to a row stays in its column.
    deep: usize,
    /// Only what has these words in it.
    find: Option<String>,
    page: Page,
    /// The section, or the page, is what is looked for: then all of it is shown.
    meant: bool,
    named: bool,
    /// The name of the page is there already.
    headed: bool,
    found: bool,
    /// More words of the next row, and whether it is switched off.
    also: String,
    off: bool,
}

/// A choice that can be seen.
struct Tile<'x> {
    pic: Pic,
    name: &'x str,
    sub: &'x str,
    on: bool,
    act: Act,
}
enum Pic {
    Shown(&'static str),
    Island(Island),
    Motion(bool),
}
/// A round button that is lit while what it stands for is on.
struct Dot<'x> {
    glyph: char,
    name: &'x str,
    tip: &'x str,
    on: bool,
    act: Act,
}

type Pick<'x> = (&'x str, bool, Change);

impl<'u, 'a, 'p> List<'u, 'a, 'p> {
    fn new(ui: &'u mut Ui<'a, 'p>, a: Rect, dry: bool, page: Page) -> Self {
        let find = sought(ui.st);
        let two = find.is_some() || page == Page::Keys || stage::wide(ui.st, page);
        List { ui, a, dry, columns: two.then_some((a, [a.y; 2], 2)), deep: 0, find, page, meant: false, named: false, headed: false, found: false, also: String::new(), off: false }
    }
    /// The page, or whatever is looked for on all of them.
    fn all(&mut self, p: Page) {
        if self.find.is_none() {
            return rows(self, p);
        }
        for p in Page::ALL.into_iter().filter(|p| there(self.ui.st, *p)) {
            (self.page, self.headed) = (p, false);
            self.named = self.has(page(p).1);
            self.meant = self.named;
            let before = self.bottom();
            rows(self, p);
            self.found |= self.bottom() > before;
        }
        self.headed = self.found;
    }
    fn has(&self, s: &str) -> bool {
        self.find.as_ref().is_none_or(|f| folded(s).contains(f.as_str()))
    }
    /// Whether a row with these words is shown. The first of a page brings the name of the page along.
    fn wanted(&mut self, words: &[&str]) -> bool {
        if self.find.is_none() {
            return true;
        }
        if !self.meant && !words.iter().any(|w| self.has(w)) {
            return false;
        }
        if !std::mem::replace(&mut self.headed, true) {
            self.across();
            self.a.cut_top(10.0);
            let mut r = self.a.cut_top(30.0);
            if !self.dry {
                let (gl, name) = page(self.page);
                self.ui.p.icon(gl, r.cut_left(26.0), 15.0, self.ui.c.accent);
                self.ui.text(name, r, 14.0, 600, self.ui.c.text);
            }
        }
        true
    }
    fn bottom(&self) -> f32 {
        self.columns.map_or(self.a.y, |(_, y, n)| if n == 2 { self.a.y } else { y[0].max(y[1]).max(self.a.y) })
    }
    /// How far down the columns have got.
    fn settle(&mut self) {
        let y = self.a.y;
        match &mut self.columns {
            Some((_, all, 2)) => *all = [y; 2],
            Some((_, all, n)) => all[*n] = y,
            None => {}
        }
    }
    /// All the width, below both columns.
    fn across(&mut self) {
        self.settle();
        if let Some((whole, y, n)) = &mut self.columns {
            let to = y[0].max(y[1]);
            *n = 2;
            self.a = rect(whole.x, to, whole.w, whole.bottom() - to);
        }
    }
    /// Go on in the column that has more room left.
    fn place(&mut self) {
        if self.deep > 0 {
            return;
        }
        self.settle();
        let w = self.width();
        if let Some((whole, y, n)) = &mut self.columns {
            *n = (y[1] < y[0]) as usize;
            self.a = rect(whole.x + *n as f32 * (w + GAP), y[*n], w, whole.bottom() - y[*n]);
        }
    }
    /// How wide the next row is.
    fn width(&self) -> f32 {
        match self.columns {
            Some((whole, ..)) if self.deep == 0 => (whole.w - GAP) / 2.0,
            _ => self.a.w,
        }
    }
    fn section(&mut self, s: &str) {
        self.meant = self.find.is_some() && (self.named || self.has(s));
        if self.find.is_some() {
            return;
        }
        self.across();
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.tall(title, sub, ctl, 0.0)
    }
    /// With some room of its own under the words.
    fn tall(&mut self, title: &str, sub: &str, ctl: f32, below: f32) -> Option<Rect> {
        let (also, off) = (std::mem::take(&mut self.also), std::mem::take(&mut self.off));
        if !self.wanted(&[title, sub, &also]) {
            return None;
        }
        self.place();
        if self.deep == 0 && self.ui.p.measure(title, 13.5, 400) > self.a.w - 2.0 * ROW_PAD - ctl - 14.0 {
            self.across();
        }
        let w = self.a.w - 2.0 * ROW_PAD - ctl - 14.0;
        // What does not fit in one line goes on in the next.
        let more = if sub.is_empty() { 0.0 } else { (self.ui.p.shared().measure(sub, 12.0, 400, Some(w)).1 - 18.0).max(0.0) };
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 + more } + below).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, if off { c.card.alpha(c.card.a * 0.5) } else { c.card });
        let ink = if off { c.dim } else { c.text };
        let q = r.inset(ROW_PAD, 0.0);
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h - below), 13.5, 400, ink);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, ink);
            self.ui.para(sub, rect(q.x, q.y + 30.0, w, 18.0 + more), 12.0, c.faint);
        }
        Some(r)
    }
    /// What belongs to the row above, a step further in.
    fn under(&mut self, f: impl FnOnce(&mut Self)) {
        if self.find.is_some() {
            // The row it belongs to may not be there.
            return f(self);
        }
        let (whole, from) = (self.a, self.a.y);
        self.a.cut_left(INSIDE);
        self.deep += 1;
        f(self);
        self.deep -= 1;
        let to = self.a.y;
        self.a = rect(whole.x, to, whole.w, whole.bottom() - to);
        if !self.dry && to > from {
            self.ui.p.fill(rect(whole.x + INSIDE / 2.0 - 1.0, from + 3.0, 2.0, to - from - 6.0), 1.0, self.ui.c.line);
        }
    }
    /// A switch, and what only matters while it is on.
    fn parent(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config), inside: impl FnOnce(&mut Self)) {
        self.toggle(title, sub, on, f);
        if on {
            self.under(inside);
        }
    }
    /// A switch that the picture beside the list is already: the list has it only while something is looked for.
    fn pictured(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        if self.find.is_some() {
            self.toggle(title, sub, on, f);
        }
    }
    /// The same with what only matters while it is on, under its name.
    fn pictured_parent(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config), inside: impl FnOnce(&mut Self)) {
        self.pictured(title, sub, on, f);
        if on {
            let meant = self.meant;
            self.section(title);
            inside(self);
            self.meant = meant;
        }
    }
    /// What an island has on it, as it looks there, and which edge the island is at.
    fn parts(&mut self, i: Island, sub: &str, parts: &[Part]) {
        let st = self.ui.st;
        let dots: Vec<_> = parts
            .iter()
            .map(|&p| {
                let on = st.cfg.bar.has(p);
                Dot { glyph: part_glyph(st, p), name: part_name(p), tip: part_opens(p), on, act: Act::Set(Rc::new(move |c| c.bar.show(p, !on))) }
            })
            .collect();
        let words: Vec<_> = [island_name(i), sub].into_iter().chain(dots.iter().flat_map(|d| [d.name, d.tip])).collect();
        if !self.wanted(&words) {
            return;
        }
        // A few have room beside each other.
        if dots.len() > 4 {
            self.across();
        } else {
            self.place();
        }
        const CELL: (f32, f32) = (96.0, 92.0);
        const HEAD: f32 = 52.0;
        let each = ((self.a.w - 2.0 * ROW_PAD) / CELL.0).floor().max(1.0) as usize;
        let lines = dots.len().div_ceil(each);
        let r = self.a.cut_top(HEAD + lines as f32 * CELL.1 + 10.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let mut head = rect(r.x + ROW_PAD, r.y + 9.0, r.w - 2.0 * ROW_PAD, 32.0);
        if i != Island::Apps && st.cfg.general.replace_taskbar {
            edges(self.ui, i, head.cut_right(EDGES));
        }
        let w = self.ui.p.measure(island_name(i), 13.5, 600);
        self.ui.text(island_name(i), head.cut_left(w + 10.0), 13.5, 600, c.text);
        self.ui.text(sub, head, 12.0, 400, c.faint);
        for (n, d) in dots.iter().enumerate() {
            let q = rect(r.x + ROW_PAD - 8.0 + (n % each) as f32 * CELL.0, r.y + HEAD + (n / each) as f32 * CELL.1, CELL.0, CELL.1 - 4.0);
            let disc = rect(q.cx() - 22.0, q.y + 5.0, 44.0, 44.0);
            self.ui.p.fill(disc, 22.0, if d.on { c.accent } else { c.track });
            self.ui.p.icon(d.glyph, disc, 20.0, if d.on { c.on_accent } else { c.faint });
            let style = smooth_compose::TextStyle { wrap: true, ..Ui::style(11.5, if d.on { 600 } else { 400 }, if d.on { c.text } else { c.faint }, smooth_compose::Align::Center) };
            self.ui.p.text(d.name, rect(q.x + 3.0, disc.bottom() + 5.0, q.w - 6.0, 32.0), style);
            let s = self.ui.spot(q, d.name, 14.0, d.act.clone());
            s.role = Role::Toggle(d.on);
            s.detail = island_name(i).into();
            s.tip = (!d.tip.is_empty()).then(|| d.tip.into());
        }
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        self.off = !on;
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let (w, room) = (w * items.len() as f32, self.width() - 2.0 * ROW_PAD);
        self.also = items.iter().map(|i| i.0).collect::<Vec<_>>().join(" ");
        // Beside the title if all words fit there, else under it.
        let r = if w + self.ui.p.measure(title, 13.5, 400) + 22.0 <= room && (sub.is_empty() || w <= room * 0.62) {
            let Some(q) = self.row(title, sub, w) else { return };
            rect(q.right() - w, q.cy() - 17.0, w, 34.0)
        } else {
            let words: f32 = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600) + 13.0).sum();
            let more = if words + 6.0 > room { 40.0 } else { 0.0 };
            let Some(q) = self.tall(title, sub, 0.0, 40.0 + more).map(|r| r.inset(ROW_PAD, 0.0)) else { return };
            rect(q.x, q.bottom() - 46.0 - more, q.w, 34.0 + more)
        };
        let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
        let from = self.ui.out.spots.len();
        // Too many words for one line: two of them.
        let lines = v.chunks(if r.h > 34.0 { v.len().div_ceil(2) } else { v.len() });
        for (n, some) in lines.enumerate() {
            self.ui.segments(rect(r.x, r.y + n as f32 * 40.0, r.w, 34.0), some);
        }
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    /// How long the messages of an app stay, or without one those of all others. Gives back `more` room at the end of the row.
    fn seconds(&mut self, title: &str, sub: &str, secs: u32, app: &str, more: f32) -> Option<Rect> {
        let mut q = self.row(title, sub, 190.0 + more)?;
        let rest = q.cut_right(more);
        let color = self.ui.c.text;
        self.ui.right(&format!("{secs} s"), q.cut_right(48.0), 12.5, 400, color);
        let v = secs.saturating_sub(Alerts::SECONDS_MIN) as f32 / (Alerts::SECONDS_MAX - Alerts::SECONDS_MIN) as f32;
        self.ui.slider(rect(q.right() - 132.0, q.cy() - 14.0, 132.0, 28.0), v, None, &format!("{}: {title}", tr("For how long")), Slide::Told(app.into()));
        Some(rest)
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.width() - 2.0 * ROW_PAD) * 0.42;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        if self.find.is_some() {
            return;
        }
        if self.deep == 0 {
            self.across();
        }
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
    /// Choices side by side, each with what it looks like. `one`: only one of them can be on.
    fn tiles(&mut self, title: &str, one: bool, all: Vec<Tile>) {
        let words: Vec<_> = std::iter::once(title).chain(all.iter().flat_map(|t| [t.name, t.sub])).collect();
        if !self.wanted(&words) {
            return;
        }
        self.across();
        if !title.is_empty() {
            let r = self.a.cut_top(26.0);
            if !self.dry {
                self.ui.text(title, r.inset(4.0, 0.0), 13.5, 400, self.ui.c.text);
            }
        }
        let most = if self.a.w > 640.0 { 4 } else if all.len() == 3 { 3 } else { 2 };
        for row in all.chunks(most) {
            // Two of them would be giants.
            let w = (self.a.w - GAP * (most.min(all.len()) - 1) as f32) / most.min(all.len()) as f32;
            let sh = self.ui.p.shared();
            let below = row.iter().map(|t| if t.sub.is_empty() { 0.0 } else { sh.measure(t.sub, 12.0, 400, Some(w - 28.0)).1 + 8.0 }).fold(0.0, f32::max);
            let tall = (w * 0.56).min(150.0);
            let r = self.a.cut_top(tall + 40.0 + below + GAP);
            if self.dry {
                continue;
            }
            for (n, t) in row.iter().enumerate() {
                let q = rect(r.x + n as f32 * (w + GAP), r.y, w, r.h - GAP);
                // The list is painted in strips, and each strip has to name all places.
                let s = self.ui.spot(q, t.name, 16.0, t.act.clone());
                s.role = if one { Role::Radio(t.on) } else { Role::Toggle(t.on) };
                s.detail = [title, t.sub].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ");
                if !self.ui.p.sees(q) {
                    continue;
                }
                let c = self.ui.c;
                self.ui.p.fill(q, 16.0, c.card);
                let pic = rect(q.x + 5.0, q.y + 5.0, q.w - 10.0, tall - 5.0);
                match t.pic {
                    Pic::Shown(name) => stage::picture(self.ui, name, pic, 12.0),
                    Pic::Island(i) => stage::island(self.ui, i, pic),
                    Pic::Motion(springy) => stage::motion(self.ui, springy, pic),
                }
                let off = !t.on && !one;
                if off {
                    self.ui.p.fill(pic, 12.0, c.solid.alpha(0.55));
                }
                if t.on {
                    self.ui.p.stroke(q, 16.0, 2.0, c.accent);
                }
                super::welcome::tick(self.ui, q.x + 21.0, q.y + tall + 20.0, 9.0, t.on);
                let mut room = 48.0;
                if let Pic::Island(i) = t.pic {
                    if t.on && self.ui.st.cfg.general.replace_taskbar {
                        room += EDGES;
                        edges(self.ui, i, rect(q.right() - EDGES - 6.0, q.y + tall + 4.0, EDGES, 32.0));
                    }
                }
                self.ui.text(t.name, rect(q.x + 38.0, q.y + tall + 6.0, q.w - room, 28.0), 13.5, if t.on { 600 } else { 400 }, if off { c.dim } else { c.text });
                self.ui.para(t.sub, rect(q.x + 14.0, q.y + tall + 38.0, w - 28.0, below), 12.0, c.faint);
            }
        }
    }
}

/// The two edges an island can be at, the one where it is lit.
const EDGES: f32 = 64.0;
fn edges(ui: &mut Ui, i: Island, r: Rect) {
    let low = ui.st.cfg.bar.below.contains(&i);
    let r = r.center(EDGES, 28.0);
    ui.p.fill(r, 10.0, ui.c.well);
    for (q, glyph, to, name) in [(rect(r.x + 2.0, r.y + 2.0, 30.0, 24.0), g::UP, false, tr("At the top")), (rect(r.x + 32.0, r.y + 2.0, 30.0, 24.0), g::DOWN, true, tr("At the bottom"))] {
        let on = low == to;
        if on {
            ui.p.fill(q, 8.0, ui.c.raised);
        }
        ui.p.icon(glyph, q, 11.0, if on { ui.c.accent } else { ui.c.faint });
        let s = ui.spot(q, name, 8.0, Act::Carry(i, to));
        (s.role, s.detail, s.tip) = (Role::Radio(on), island_name(i).into(), Some(name.into()));
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn trouble(t: smooth_platform::spotify::Trouble) -> &'static str {
    use smooth_platform::spotify::Trouble::*;
    match t {
        No => tr("Spotify said no"),
        Silent => tr("Spotify did not answer"),
        Premium => tr("Spotify asks for Premium for this"),
    }
}
fn part_name(p: Part) -> &'static str {
    match p {
        Part::Music => tr("Music"),
        // No choice any more.
        Part::Previous | Part::Next => "",
        Part::Cpu => tr("Processor use"),
        Part::Gpu => tr("Graphics use"),
        Part::Hidden => tr("In the background"),
        Part::Weather => tr("Weather"),
        Part::Notifications => tr("Notifications"),
        Part::Network => tr("Network and Wi-Fi"),
        Part::Bluetooth => tr("Bluetooth"),
        Part::Sound => tr("Sound"),
        Part::Battery => tr("Battery"),
        Part::Quick => tr("Quick settings"),
        Part::Desktop => tr("Show desktop"),
        Part::Bin => tr("Recycle Bin"),
    }
}
/// As it looks on the bar.
fn part_glyph(st: &State, p: Part) -> char {
    match p {
        Part::Music | Part::Previous | Part::Next => g::MUSIC_NOTE,
        Part::Cpu => g::SPEED,
        Part::Gpu | Part::Desktop => g::SCREEN,
        Part::Hidden => g::EXPAND_LESS,
        Part::Weather => g::SUN,
        Part::Notifications => g::NOTIFICATIONS,
        Part::Network if st.net.online && !st.net.wireless => g::LAN,
        Part::Network => g::WIFI_ON,
        Part::Bluetooth => g::BLUETOOTH_ON,
        Part::Sound => g::VOLUME_UP,
        Part::Battery => g::BATTERY[8],
        Part::Quick => g::TUNE,
        Part::Bin => g::DELETE,
    }
}
/// What a click on it opens, where its name does not say it.
fn part_opens(p: Part) -> &'static str {
    match p {
        Part::Network | Part::Bluetooth | Part::Sound | Part::Battery => tr("Opens alone, without the other quick settings"),
        Part::Quick => tr("Sound, light, connection, power and quiet, each in its own piece"),
        _ => "",
    }
}
pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::User => tr("User"),
        Island::Clock => tr("Clock"),
        Island::Status => tr("System"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Gear => tr("Vitral settings"),
    }
}

/// The ways the islands along the top can share the room.
fn balances() -> [(Balance, &'static str); 4] {
    [(Balance::Free, tr("As I put them")), (Balance::Sides, tr("Alike on both sides")), (Balance::Even, tr("Evenly spread")), (Balance::Center, tr("Together in the middle"))]
}

/// What stands on a page.
fn rows(l: &mut List, p: Page) {
    match p {
        Page::General => general_rows(l),
        Page::Look => look_rows(l),
        Page::Bar => bar_rows(l),
        Page::Islands => islands_rows(l),
        Page::Home => home_rows(l),
        Page::Music => music_rows(l),
        Page::Alerts => alerts_rows(l),
        Page::Search => search_rows(l),
        Page::Tools => tools_rows(l),
        Page::Keys => keys_rows(l),
        Page::Ai => ai_rows(l),
    }
}
fn general_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Basics"));
    l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "English" => Lang::En, "Español" => Lang::Es, "Français" => Lang::Fr));
    l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
    l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, "24 h" => Clock::H24, "12 h" => Clock::H12));
    let what = if cfg.general.only { tr("Only the tools; the Windows taskbar stays") } else { tr("All of Vitral") };
    l.button(what, tr("Opens the installer, to choose again"), tr("Change"), Act::Setup);
    l.section("Windows");
    l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
    l.toggle(tr("Step aside for games"), tr("Hides everything while a game is full screen; only the Windows key still opens the launcher"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
    l.section(smooth_core::APP);
    let u = &st.update;
    let title = format!("{} {}", tr("Version"), Version::own());
    let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
    match (&u.stage, u.newer()) {
        (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
        (_, Some(r)) => l.button(&title, &tr("Vitral {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
        (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
        (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
    }
    l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
    l.button(tr("What is new"), tr("What came with this version, with pictures"), tr("See it"), Act::Open(What::Welcome(super::welcome::NEWS)));
    l.button(tr("Tour of Vitral"), tr("What you can do with it, with pictures"), tr("Open"), Act::Open(What::Welcome(super::welcome::GUIDE)));
    l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
    l.section(tr("Privacy"));
    l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.note(tr("While a song plays, its name goes to lrclib.net to find the lyrics; you can switch that off in Music. Wallhaven is asked for wallpapers only when you open the picker. The rest only if you switch it on: new versions (GitHub), weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub, and the songs to come from Spotify, with your permission. Web searches open in your browser."));
    l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
    l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
}
fn look_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let open = |l: &mut List| l.button("Win+Shift+F", "", tr("Open"), Act::Walls);
    if !cfg.general.only {
        l.section(tr("Wallpapers"));
        l.toggle(tr("Choose wallpapers"), tr("Win+Shift+F opens them like a fan; also in the menu of the desktop"), cfg.general.fan, |c| c.general.fan ^= true);
        if cfg.general.fan {
            l.toggle(tr("Change the wallpaper from the desktop"), tr("A thin line above the apps that opens when you point at it"), cfg.widgets.walls, |c| c.widgets.walls ^= true);
            open(l);
        }
    } else if cfg.general.fan {
        l.section(tr("Wallpapers"));
        open(l);
    }
    l.section(tr("Colours"));
    let theme = |pic, name, t: Theme| Tile { pic: Pic::Shown(pic), name, sub: "", on: cfg.look.theme == t, act: Act::Set(Rc::new(move |c| c.look.theme = t)) };
    l.tiles(tr("Theme"), true, vec![theme("dark", tr("Dark"), Theme::Dark), theme("light", tr("Light"), Theme::Light), theme("auto", tr("Like Windows"), Theme::Auto)]);
    accent(l);
    let glass = |pic, name, sub, t: Glass| Tile { pic: Pic::Shown(pic), name, sub, on: cfg.look.glass == t, act: Act::Set(Rc::new(move |c| c.look.glass = t)) };
    l.tiles(
        tr("Background"),
        true,
        vec![
            glass("glass-liquid", tr("Liquid"), tr("Bends what is behind, like real glass"), Glass::Liquid),
            glass("glass-live", tr("Live"), tr("Blurs what is behind"), Glass::Live),
            glass("glass-wallpaper", tr("Wallpaper"), tr("Always shows the wallpaper; costs less"), Glass::Wallpaper),
            glass("glass-solid", tr("Solid"), tr("One colour, nothing shows through"), Glass::Solid),
        ],
    );
    if cfg.look.glass == Glass::Liquid {
        l.pick(tr("Kind of liquid glass"), tr("The one of now is clearer and shines; the one of before is more tinted"), picks!(cfg.look.liquid, look.liquid; tr("The one of now") => LiquidStyle::Clear, tr("The one of before") => LiquidStyle::Early));
    }
    if cfg.look.light(st.pal.dark).is_some() {
        l.pick(tr("Colour of light glass"), tr("How much of your colour it shows in the light theme"), picks!(cfg.look.light, look.light; tr("White") => LightGlass::White, tr("Soft") => LightGlass::Soft, tr("Intense") => LightGlass::Strong));
    }
    if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
        let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
        l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
    }
    l.section(tr("Letters and size"));
    l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
    l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
    l.section(tr("Motion"));
    let style = |springy: bool, name, sub| {
        let to = if springy { MotionStyle::Springy } else { MotionStyle::Calm };
        Tile { pic: Pic::Motion(springy), name, sub, on: cfg.look.style == to, act: Act::Set(Rc::new(move |c| c.look.style = to)) }
    };
    let all = vec![
        style(true, tr("Springy"), tr("The music opens with a small bounce, icons hop when you open an app and screenshots fly into the pill.")),
        style(false, tr("Calm"), tr("The music and the panels just grow. Nothing bounces, hops or flies.")),
    ];
    l.tiles(tr("Character"), true, all);
    l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
    l.toggle(tr("Scroll long titles"), tr("When the name of the song does not fit in the pill"), cfg.look.marquee, |c| c.look.marquee ^= true);
    if !st.look.animations {
        l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
    }
}
fn bar_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Position"));
    l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
    l.parent(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true, |l| {
        l.pick(
            tr("Open apps"),
            tr("On the bar of each screen"),
            picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
        );
    });
    l.pick(
        tr("Hide by itself"),
        tr("Touch the edge of the screen to bring it back"),
        picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
    );
    l.under(|l| match cfg.bar.hide {
        Hide::Never if !cfg.general.replace_taskbar => l.pick(
            tr("Over a maximised window"),
            tr("They come back with the Windows taskbar, or at the upper edge if that one is always there."),
            picks!(cfg.bar.maximised, bar.maximised; tr("They leave") => Maximised::Aside, tr("It begins below") => Maximised::Below),
        ),
        Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
        Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
        Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
    });
    l.section(tr("Apps"));
    if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
        let size = cfg.bar.icon_size;
        let slider = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
        let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
        l.ui.slider(slider, (size - Bar::ICON_SIZE_MIN) / range, None, tr("App icon size"), Slide::IconSize);
        let color = l.ui.c.text;
        l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
    }
    l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
    l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
    l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
    if !cfg.bar.hidden_apps.is_empty() {
        l.section(tr("Hidden apps"));
    }
    for id in &cfg.bar.hidden_apps {
        let k = id.clone();
        l.button(&st.app_name(id), "", tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
    }
}
fn islands_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.section(tr("Arrangement"));
    if cfg.general.replace_taskbar {
        l.note(tr("Take an island with the mouse and leave it where you want it: at the top, or at the bottom beside the apps. The arrows of each one do the same."));
    } else {
        l.note(tr("With the Windows taskbar at the bottom, the islands stay at the top."));
    }
    // Beside the apps there is nothing to share out.
    if !cfg.general.replace_taskbar || cfg.bar.order.iter().any(|i| *i != Island::Apps && !cfg.bar.below.contains(i)) {
        l.pick(tr("Symmetry"), "", &balances().map(|(b, label)| (label, cfg.bar.balance == b, Rc::new(move |c: &mut Config| c.bar.balance = b) as Change)));
    }
    l.toggle(tr("Keep them where they are"), if cfg.bar.locked { tr("They cannot be dragged by accident") } else { tr("Now they can be dragged") }, cfg.bar.locked, |c| c.bar.locked ^= true);
    l.toggle(tr("Shadows"), tr("The dark edge around islands, panels and menus; without it everything lies flat"), cfg.look.shadow, |c| c.look.shadow ^= true);
    let usual = Config::default().bar.places;
    if !cfg.bar.below.is_empty() || !cfg.bar.places.is_empty() && cfg.bar.places != usual {
        l.button(tr("Islands you moved"), "", tr("Put the islands back"), Act::Set(Rc::new(move |c| (c.bar.places, c.bar.below) = (usual.clone(), vec![]))));
    }
    l.section(tr("Always there"));
    l.note(tr("Right-click anything on the bar to take it off. Here it comes back."));
    l.parts(Island::Pill, tr("Music, notifications, codes and the volume"), &[Part::Music]);
    l.parts(Island::Apps, "", &[Part::Desktop, Part::Bin]);
    l.parts(Island::Status, "", &[Part::Hidden, Part::Weather, Part::Notifications, Part::Network, Part::Bluetooth, Part::Sound, Part::Battery, Part::Quick]);
    l.button(tr("Tray icons"), tr("Which ones always show"), tr("Choose"), Act::Open(What::Quick(Quick::Tray(false))));
    l.section(tr("If you want them"));
    let free = || Island::ALL.iter().copied().filter(|i| !i.fixed());
    let tile = |i: Island| {
        let on = cfg.bar.order.contains(&i);
        Tile { pic: Pic::Island(i), name: island_name(i), sub: "", on, act: Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })) }
    };
    l.tiles("", false, free().map(tile).collect());
    for i in free().filter(|i| cfg.bar.order.contains(i)) {
        if matches!(i, Island::Disk | Island::Ai | Island::Github) {
            l.row(island_name(i), "", 0.0);
        }
        match i {
            Island::Cpu => l.parts(i, "", &[Part::Cpu, Part::Gpu]),
            Island::Disk => l.under(|l| l.pick(tr("It shows"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity))),
            Island::Ai => l.under(|l| {
                l.pick(
                    tr("How much to show"),
                    tr("A click always shows everything"),
                    picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
                );
                l.button(tr("Accounts and numbers"), "", tr("AI limits"), Act::Open(What::Settings(Page::Ai)));
            }),
            Island::Github => l.under(|l| l.field(tr("User name"), tr("Shows public contributions of this user"), Field::Github, "GitHub")),
            _ => {}
        }
    }
}
fn home_rows(l: &mut List) {
    // Without the bar only the weather is of use, on the lock screen and in the search.
    if !l.ui.st.cfg.general.only {
        panel_rows(l);
    }
    weather_rows(l);
}
fn panel_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    let how = match (cfg.bar.order.contains(&Island::Clock), cfg.general.win_key) {
        (true, true) => tr("With a click on the clock, or with Win+N"),
        (true, false) => tr("With a click on the clock"),
        (false, true) => tr("With Win+N"),
        (false, false) => tr("From the search, by its name"),
    };
    l.button(tr("Open the home panel"), how, tr("Open"), Act::Open(What::Home));
    l.section(tr("What the home panel shows"));
    l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
    l.parent(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true, |l| {
        l.pick(tr("Length of the focus"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
    });
    l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
    l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
    l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
    l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
}
fn music_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("On the desktop"));
    l.parent(tr("Music on the desktop"), tr("Drag it to where you want it, on any screen"), cfg.widgets.music, |c| c.widgets.music ^= true, |l| {
        l.pick(tr("Player"), tr("In the liquid one the title fills with colour as the song goes on, and so do the lyrics"), picks!(cfg.widgets.player, widgets.player; tr("Liquid") => Player::Liquid, tr("Classic") => Player::Classic));
        l.toggle(tr("Live lyrics"), tr("Asks lrclib.net for the words of the song"), cfg.widgets.lyrics, |c| c.widgets.lyrics ^= true);
    });
    l.section(tr("In the pill"));
    l.toggle(tr("Lyrics in the island"), tr("The line that is sung takes the place of the title, and fills with colour. It comes from lrclib.net"), cfg.widgets.island, |c| c.widgets.island ^= true);
    l.section(tr("In the panel"));
    l.toggle(tr("Lyrics in the music panel"), tr("Asks lrclib.net for the words of the song"), cfg.widgets.lyrics || cfg.widgets.words, |c| {
        // Over the cover they come along anyway.
        let on = c.widgets.lyrics || c.widgets.words;
        (c.widgets.words, c.widgets.lyrics) = (!on, c.widgets.lyrics && !on);
    });
    l.toggle(tr("Remember what I hear"), tr("The last 100 songs, only on this PC"), cfg.widgets.heard, |c| c.widgets.heard ^= true);
    l.section("Spotify");
    use smooth_platform::spotify::REDIRECT;
    if st.spotify.linked {
        l.button(tr("Spotify is connected"), tr("The music panel shows what comes next"), tr("Disconnect"), Act::SpotifyOut);
    } else {
        l.note(tr("To show what comes next, Spotify asks you to register an app of your own, once. It is free and needs Premium."));
        l.button(tr("1. Create the app"), tr("On Spotify's page; any name will do"), tr("Open"), Act::Url("https://developer.spotify.com/dashboard/create".into()));
        l.button(tr("2. Paste this as Redirect URI, and tick Web API"), REDIRECT, tr("Copy"), Act::Copy(REDIRECT.into()));
        l.field(tr("3. Its Client ID"), tr("Shown on the page of the app"), Field::Spotify, "Client ID");
        let label = if st.spotify.waiting { tr("Waiting for the browser…") } else { tr("Connect") };
        l.button(tr("4. Say yes in the browser"), st.spotify.trouble.map_or("", trouble), label, Act::SpotifyIn);
    }
}
fn alerts_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("In the pill"));
    let quiet = super::quick::quiet(st);
    let quiet: Vec<Pick> = quiet.iter().map(|(name, on, set)| (name.as_str(), *on, set.clone())).collect();
    l.pick(tr("Do not disturb"), tr("The same as “Quiet” in the quick settings; new ones wait in the home panel"), &quiet);
    l.pictured(tr("Show in the pill"), tr("What other programs tell"), cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
    if cfg.feeds.clipboard && cfg.feeds.clipboard_pictures {
        l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
    } else {
        l.button(tr("Screenshots"), tr("Needs “Remember what I copy”, with pictures"), tr("Tools"), Act::Open(What::Settings(Page::Tools)));
    }
    l.seconds(tr("For how long"), tr("Notifications and screenshots"), cfg.alerts.seconds, "", 0.0);
    l.pictured_parent(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true, |l| {
        l.toggle(tr("Copy them without a click"), tr("Whatever was copied before is replaced"), cfg.alerts.code_copy, |c| c.alerts.code_copy ^= true);
    });
    l.section("T3 Code");
    l.pick(
        tr("Agents"),
        if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
        picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
    );
    // Those that are open now, and those that were given a rule before.
    let mut apps: Vec<_> = st.senders.iter().filter(|a| st.is_open(&a.0, &a.1)).cloned().collect();
    for id in cfg.alerts.each.keys().chain(&cfg.alerts.muted) {
        if !apps.iter().any(|a| a.0 == *id) {
            apps.push((id.clone(), st.app_name(id)));
        }
    }
    // Its screenshots are not messages: they have the time of all.
    apps.retain(|a| !(cfg.alerts.shots && a.0.starts_with(smooth_platform::notify::SNIPPING)));
    if cfg.alerts.in_pill {
        l.section(tr("The apps that are open"));
        if apps.is_empty() {
            l.note(tr("None of those that send notifications is open. Open one and it appears here."));
        } else {
            l.note(tr("Move the time of an app and it no longer follows the general one. An app that you hide does not come out in the pill; its notifications stay in the list."));
        }
        for (id, name) in &apps {
            let k = id.clone();
            if cfg.alerts.muted.contains(id) {
                l.button(name, tr("Does not come out in the pill"), tr("Show again"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
                continue;
            }
            let own = cfg.alerts.each.get(id).copied();
            let sub = if own.is_some() { tr("Its own time") } else { tr("The general time") };
            let Some(mut r) = l.seconds(name, sub, own.unwrap_or(cfg.alerts.seconds), id, 68.0) else { continue };
            let hide = l.ui.icon_button(r.cut_right(32.0).center(30.0, 30.0), g::HIDE, tr("Keep out of the pill"), Act::Set(Rc::new(move |c| c.alerts.muted.push(k.clone()))));
            (hide.tip, hide.detail) = (Some(tr("Keep out of the pill").into()), name.clone());
            if own.is_some() {
                let k = id.clone();
                let back = l.ui.icon_button(r.cut_right(32.0).center(30.0, 30.0), g::REFRESH, tr("Back to the general time"), Act::Set(Rc::new(move |c| c.alerts.each.retain(|x, _| *x != k))));
                (back.tip, back.detail) = (Some(tr("Back to the general time").into()), name.clone());
            }
        }
    }
    l.section("Windows");
    if st.notes_denied {
        l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
    }
    l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
}
fn search_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.section(tr("Search"));
    l.pick(
        tr("Search the web with"),
        "",
        picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
    );
    l.pictured(tr("Find files"), tr("By name, on all disks inside this PC; knows new ones within seconds"), cfg.search.files, |c| c.search.files ^= true);
    l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
    if l.find.is_some() {
        l.section(tr("Files and folders"));
    }
    l.pictured_parent(
        tr("A look at files with the space bar"),
        tr("Pick a photo, a video, a PDF or a text on the desktop or in a folder and press space"),
        cfg.general.peek,
        |c| c.general.peek ^= true,
        |l| {
            l.pick(tr("Size of the preview"), "", picks!(cfg.peek.size, peek.size; tr("Small") => PeekSize::Small, tr("Normal") => PeekSize::Normal, tr("Large") => PeekSize::Large));
            l.toggle(tr("Open out of a blur"), "", cfg.peek.blur, |c| c.peek.blur ^= true);
            l.toggle(tr("Videos and songs start by themselves"), "", cfg.peek.play, |c| c.peek.play ^= true);
            l.pick(tr("With sound"), "", picks!(cfg.peek.sound, peek.sound; tr("If nothing else plays") => PeekSound::Free, tr("Always") => PeekSound::Always, tr("Never") => PeekSound::Never));
        },
    );
    l.pictured_parent(tr("Menu of the desktop and folders"), tr("The right button on an empty part, a file or a folder"), cfg.general.desktop_menu, |c| c.general.desktop_menu ^= true, |l| {
        l.pick(tr("Where"), "", picks!(cfg.general.menu_on, general.menu_on; tr("In both") => MenuOn::Everywhere, tr("Desktop") => MenuOn::Desktop, tr("Folders") => MenuOn::Folders));
    });
}
fn tools_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    if cfg.general.only || l.find.is_some() {
        l.section(tr("Taken over from Windows"));
    }
    if cfg.general.only {
        l.pictured(tr("Windows key"), tr("The search, also with Win+S; the Start button opens the menu of Windows"), cfg.general.search_key, |c| c.general.search_key ^= true);
        l.toggle("Ctrl+Shift+Esc", tr("Task Manager"), cfg.general.tasks, |c| c.general.tasks ^= true);
    } else {
        l.pictured(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+B, Win+N, Win+S, Ctrl+Shift+Esc"), cfg.general.win_key, |c| c.general.win_key ^= true);
    }
    l.pictured("Win+Shift+F", tr("Choose wallpapers"), cfg.general.fan, |c| c.general.fan ^= true);
    l.pictured_parent("Alt+Tab", tr("Live window switcher; type to filter, the X or Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true, |l| {
        let sub = match cfg.general.alt_tab_style {
            SwitchStyle::Grid => tr("All windows as pictures, the latest first"),
            SwitchStyle::Live => tr("The chosen one is seen where it is, the others wait below"),
            SwitchStyle::Groups => tr("Tab goes from group to group, up and down within one; a click on a name changes it, and windows can be dragged to another group"),
            SwitchStyle::Glass => tr("The screen breaks into panes, and every pane is an open window"),
        };
        l.pick(
            tr("What it looks like"),
            sub,
            picks!(cfg.general.alt_tab_style, general.alt_tab_style; tr("Side by side") => SwitchStyle::Grid, tr("The real window") => SwitchStyle::Live, tr("In groups") => SwitchStyle::Groups, tr("As stained glass") => SwitchStyle::Glass),
        );
    });
    if !cfg.general.only {
        l.pictured(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
    }
    clips_rows(l);
}
fn clips_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.section(tr("What you copied"));
    l.parent(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true, |l| {
        l.pictured("Win+V", tr("What you copied, with pictures and a search"), cfg.general.clips_key, |c| c.general.clips_key ^= true);
        l.toggle(tr("Pictures too"), tr("The last 60; screenshots need this"), cfg.feeds.clipboard_pictures, |c| c.feeds.clipboard_pictures ^= true);
        l.pick(tr("How many texts and files"), tr("What you pin always stays"), picks!(cfg.feeds.clipboard_kept, feeds.clipboard_kept; "50" => 50, "150" => 150, "500" => 500));
    });
    l.note(tr("It stays on this PC and is never sent anywhere."));
}
fn keys_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.section(tr("All shortcuts"));
    // Only those that work now, as in `take_keys`.
    let k = &cfg.general;
    let whole = k.win_key && !k.only;
    for (k, t, on) in [
        ("Win", tr("Start and search"), whole || k.only && k.search_key),
        ("Win + 1…9", tr("Open or switch to an app on the bar"), whole),
        ("Win + Shift + 1…9", tr("New window of that app"), whole),
        ("Win + A", tr("Quick settings"), whole),
        ("Win + B", tr("Apps in the background"), whole),
        ("Win + N", tr("Home panel"), whole),
        ("Win + V", tr("What you copied"), k.clips_key && cfg.feeds.clipboard),
        ("Win + Shift + F", tr("Choose wallpapers"), k.fan),
        ("Alt + Tab", tr("Switch windows"), k.alt_tab),
        ("Ctrl + Shift + Esc", tr("Task Manager"), (whole || k.only) && k.tasks),
        (tr("Space"), tr("Look at the picked file"), k.peek),
        ("Ctrl + ↵", tr("Open a result as administrator"), true),
        ("Esc", tr("Close"), true),
    ] {
        if !on {
            continue;
        }
        let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
        if let Some(q) = l.row(t, "", w) {
            let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
            l.ui.p.fill(r, 8.0, l.ui.c.track);
            l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
        }
    }
    l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
}
fn weather_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Weather"));
    match &cfg.weather.town {
        Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
        None => {
            l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
            for t in st.towns.iter().take(6) {
                l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
            }
        }
    }
    l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
    l.section(tr("Calendars"));
    for (i, u) in cfg.feeds.calendars.iter().enumerate() {
        l.button(
            &short_url(u),
            tr("Refreshes every half hour"),
            tr("Remove"),
            Act::Set(Rc::new(move |c| {
                if i < c.feeds.calendars.len() {
                    c.feeds.calendars.remove(i);
                }
            })),
        );
    }
    l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
    l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
}
fn ai_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Where the numbers come from"));
    let programs: [(&str, Option<usize>, bool, fn(&mut Config)); 2] =
        [("Orca", st.found.orca, cfg.ai.orca, |c| c.ai.orca ^= true), ("T3 Code", st.found.t3, cfg.ai.t3, |c| c.ai.t3 ^= true)];
    for (name, found, on, change) in programs {
        match found {
            Some(n) => {
                let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["cuenta con límites", "cuentas con límites"]));
                l.toggle(name, &sub, on, change)
            }
            None => {
                l.row(name, tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
            }
        }
    }
    if st.claude_ready {
        l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
    } else {
        l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
    }
    l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
    for (i, s) in cfg.ai.sources.iter().enumerate() {
        let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
        let sub = match st.found.own.get(i) {
            Some(0) => tr("No limits in there").to_string(),
            Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["cuenta con límites", "cuentas con límites"]),
            None => String::new(),
        };
        let gone = s.clone();
        l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
    }
    l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
    l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
    if !st.accounts.is_empty() {
        l.section(tr("Accounts"));
        for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
            let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
            let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
            let to = |s: Seat| -> Change {
                let id = p.id.clone();
                Rc::new(move |c: &mut Config| {
                    c.ai.accounts.insert(id.clone(), s);
                })
            };
            l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
        }
    }
    l.section(tr("How to count"));
    l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
    l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
    l.button(tr("The island on the bar"), if cfg.bar.order.contains(&Island::Ai) { tr("It is on") } else { tr("It is off") }, tr("Islands"), Act::Open(What::Settings(Page::Islands)));
    l.section(tr("Notifications"));
    l.parent(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true, |l| {
        l.pick(tr("From how much used"), "", picks!(cfg.ai.warn_at, ai.warn_at; "75 %" => 75, "90 %" => 90, "95 %" => 95));
    });
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

/// Following the wallpaper comes first, with its name; then what else there is.
fn accent(l: &mut List) {
    let (st, title) = (l.ui.st, tr("Accent"));
    let names = [("", tr("Automatic, from your wallpaper")), ("windows", tr("As in Windows"))];
    if !l.wanted(&[title, names[0].1, names[1].1]) {
        return;
    }
    l.across();
    let wide = names.map(|n| l.ui.p.measure(n.1, 12.5, 600) + 44.0);
    // Beside the names if they fit there, else under them.
    let dots = 31.0 * (COLOURS.len() - 1) as f32;
    let two = wide[0] + wide[1] + 10.0 + dots + 14.0 > l.a.w - 2.0 * ROW_PAD;
    let r = l.a.cut_top(if two { 128.0 } else { 88.0 }).inset(0.0, 3.0);
    if l.dry {
        return;
    }
    let c = l.ui.c;
    l.ui.p.fill(r, ROW_RADIUS, c.card);
    let mut q = r.inset(ROW_PAD, 10.0);
    l.ui.text(title, q.cut_top(20.0), 13.5, 400, c.text);
    q.cut_top(6.0);
    let mut line = q.cut_top(36.0);
    for ((value, name), w) in names.into_iter().zip(wide) {
        let on = st.cfg.look.accent == value;
        let b = line.cut_left(w);
        line.cut_left(6.0);
        l.ui.p.fill(b, 12.0, if on { c.raised } else { c.well });
        if on {
            l.ui.p.stroke(b, 12.0, 2.0, c.accent);
        }
        l.ui.p.circle(b.x + 18.0, b.cy(), 8.5, colour(st, value));
        l.ui.text(name, rect(b.x + 33.0, b.y, b.w - 36.0, b.h), 12.5, if on { 600 } else { 400 }, c.text);
        let s = l.ui.spot(b, name, 12.0, Act::Set(Rc::new(move |c| c.look.accent = value.into())));
        (s.role, s.detail) = (Role::Radio(on), title.into());
    }
    if two {
        line = q.cut_bottom(36.0);
        line.w = dots;
    }
    // Any other, from a wheel that opens beside it.
    any(l.ui, line.cut_right(31.0));
    circles(l.ui, line, &COLOURS[2..]);
}
const COLOURS: [&str; 10] = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
fn colour(st: &State, value: &str) -> smooth_core::color::Color {
    let own = st.look.accent.filter(|_| value == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
    own.or(smooth_core::color::Color::parse(value)).unwrap_or(st.accent)
}
/// The colours to choose from, against the right end of `q`, and the wheel after them.
pub fn swatches(ui: &mut Ui, mut q: Rect) {
    any(ui, q.cut_right(31.0));
    circles(ui, q, &COLOURS)
}
/// The small wheel that opens the large one.
fn any(ui: &mut Ui, w: Rect) {
    let (st, c) = (ui.st, ui.c);
    let own = st.cfg.look.accent.as_str();
    let mine = !COLOURS.contains(&own);
    let w = rect(w.right() - 28.0, w.cy() - 13.0, 26.0, 26.0);
    ui.p.image(&super::menu::wheel_small(st), w.center(20.0, 20.0), 10.0, 1.0);
    if mine {
        ui.p.circle(w.cx(), w.cy(), 5.0, c.solid);
        ui.p.circle(w.cx(), w.cy(), 3.5, colour(st, own));
        ui.p.ring(w.cx(), w.cy(), 12.6, 1.8, 1.0, c.text, c.text);
    }
    let s = ui.spot(w, tr("Any colour"), 13.0, Act::Open(What::Menu(Menu::Colour)));
    (s.role, s.detail, s.tip) = (Role::Radio(mine), tr("Accent").into(), Some(tr("Any colour").into()));
}
fn circles(ui: &mut Ui, q: Rect, choices: &[&'static str]) {
    let (st, c) = (ui.st, ui.c);
    let cur = st.cfg.look.accent.clone();
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        ui.p.circle(r.cx(), r.cy(), 10.0, colour(st, hex));
        if !letter.is_empty() {
            ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn looks_for_words_without_their_accents() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Config::default(), look);
        assert_eq!(sought(&st), None);
        st.drafts.insert(Field::Setting, smooth_core::edit::TextBox::new("  "));
        assert_eq!(sought(&st), None);
        st.drafts.insert(Field::Setting, smooth_core::edit::TextBox::new(" ÍCONO "));
        assert_eq!(sought(&st).as_deref(), Some("icono"));
        assert!(folded("Agrandar íconos").contains("icono"));
    }
    #[test]
    fn every_strip_of_a_page_knows_all_that_can_be_clicked() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap() };
        let gfx = smooth_compose::Gfx::new().unwrap();
        for only in [false, true] {
            let mut cfg = Config::default();
            cfg.only_tools(only);
            let st = State::new(cfg, look);
            for p in Page::ALL.into_iter().filter(|p| there(&st, *p)) {
                let strip = |y: f32| {
                    let mut out = vec![];
                    gfx.offscreen(600, 100, 1.0, |q| {
                        q.inner(rect(0.0, -y, 900.0, 4000.0), |q| {
                            let mut ui = Ui::new(q, &st, Ctx { apps: 0, monitor: 0, w: 1600.0, h: 1000.0 });
                            body(&mut ui, p);
                            out = ui.out.spots.into_iter().map(|s| (s.label, s.r.y)).collect();
                        })
                    })
                    .unwrap();
                    out
                };
                assert!(p == Page::Keys || !strip(0.0).is_empty(), "{}", page(p).1);
                assert_eq!(strip(0.0), strip(3900.0), "{}", page(p).1);
            }
        }
    }
    #[test]
    fn only_the_tools_have_no_pages_about_the_bar() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Config::default(), look);
        assert!(Page::ALL.into_iter().all(|p| there(&st, p)));
        st.cfg.only_tools(true);
        assert_eq!(Page::ALL.into_iter().filter(|p| there(&st, *p)).count(), 6);
    }
}

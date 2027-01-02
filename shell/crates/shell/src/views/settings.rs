//! Settings. What a page is about stands there as it is, beside it or under it the list of what can be changed;
//! every change applies at once and shows. The pages are along the bottom.
use super::bar::{limit, utc};
use super::{stage, tools};
use crate::state::*;
use crate::ui::{Kind, *};
use vitral_core::config::*;
use vitral_core::date::minutes;
use vitral_core::i18n::{plural, tr};
use vitral_core::release::Version;
use vitral_core::search::fold;
use vitral_core::usage::seats;
use vitral_core::{rect, Rect};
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
        Page::Links => (g::LINK, tr("Connections")),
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
    !st.cfg.general.only || !matches!(p, Page::Bar | Page::Islands | Page::Music | Page::Alerts | Page::Ai | Page::Links)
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
    match st.tool.filter(|_| p == Page::Tools && find.is_none()) {
        Some(t) => tools::path(ui, head, t),
        None => ui.text(if find.is_some() { tr("Search") } else { page(p).1 }, head, 20.0, 600, c.text),
    }
    a.cut_top(8.0);
    if find.is_none() {
        if p == Page::Tools {
            let Some(t) = st.tool else { return tools::gallery(ui, a) };
            let r = a.cut_left((a.w * 0.44).round());
            tools::hero(ui, r, t);
            a.cut_left(16.0);
        } else if stage::wide(st, p) {
            let r = a.cut_top((a.h * 0.42).clamp(170.0, 280.0));
            stage::draw(ui, p, r);
            a.cut_top(6.0);
        } else if !matches!(p, Page::Keys | Page::Links) {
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
    /// The picture before the words of the next row.
    pic: Option<&'static str>,
}

/// A choice that can be seen.
struct Tile<'x> {
    pic: Pic,
    name: &'x str,
    sub: &'x str,
    on: bool,
    /// How much shows through it can be chosen, right there once it is the one.
    sheer: bool,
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

/// One thing to do before a service answers: the words, and beside them what it takes.
#[derive(Default)]
struct Step<'x> {
    title: &'x str,
    text: &'x str,
    field: Option<(Field, &'x str, &'x str)>,
    button: Option<(&'x str, Kind, Act)>,
    plan: Option<Plan>,
    trouble: &'x str,
}
/// Where it is on Discord's page.
#[derive(Clone, Copy, PartialEq)]
enum Plan {
    New,
    Id,
    Public,
    Redirect,
}
/// What stands beside the words of a step.
const AID: f32 = 250.0;
const PLAN: f32 = 92.0;

type Pick<'x> = (&'x str, bool, Change);

impl<'u, 'a, 'p> List<'u, 'a, 'p> {
    fn new(ui: &'u mut Ui<'a, 'p>, a: Rect, dry: bool, page: Page) -> Self {
        let find = sought(ui.st);
        let two = find.is_some() || matches!(page, Page::Keys | Page::Links) || stage::wide(ui.st, page);
        List { ui, a, dry, columns: two.then_some((a, [a.y; 2], 2)), deep: 0, find, page, meant: false, named: false, headed: false, found: false, also: String::new(), off: false, pic: None }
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
        let (also, off, pic) = (std::mem::take(&mut self.also), std::mem::take(&mut self.off), std::mem::take(&mut self.pic));
        if !self.wanted(&[title, sub, &also]) {
            return None;
        }
        self.place();
        let ctl = ctl + if pic.is_some() { 50.0 } else { 0.0 };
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
        let mut q = r.inset(ROW_PAD, 0.0);
        if let Some(name) = pic {
            let at = rect(q.x - 2.0, r.y + (r.h - below) / 2.0 - 18.0, 36.0, 36.0);
            stage::picture(self.ui, name, at, 10.0);
            if !crate::icons::comes_with(name) {
                self.ui.p.icon(g::CODE, at, 16.0, ink);
            }
            q.cut_left(50.0);
        }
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
            self.under_name(title, inside);
        }
    }
    /// Some rows under a name, within a section.
    fn under_name(&mut self, name: &str, f: impl FnOnce(&mut Self)) {
        let meant = self.meant;
        self.section(name);
        f(self);
        self.meant = meant;
    }
    /// What an island has on it, as it looks there, and which edge the island is at.
    fn parts(&mut self, i: Island, sub: &str, parts: &[Part]) {
        let dots = self.lit(parts);
        self.dots(i, sub, dots, None);
    }
    fn lit(&self, parts: &[Part]) -> Vec<Dot<'static>> {
        let st = self.ui.st;
        parts
            .iter()
            .map(|&p| {
                let on = st.cfg.bar.has(p);
                Dot { glyph: part_glyph(st, p), name: part_name(p), tip: part_opens(p), on, act: Act::Set(Rc::new(move |c| c.bar.show(p, !on))) }
            })
            .collect()
    }
    /// The same, with whatever can be lit. `more`: a button beside the name.
    fn dots(&mut self, i: Island, sub: &str, dots: Vec<Dot>, more: Option<(&str, Act)>) {
        let st = self.ui.st;
        let words: Vec<_> = [island_name(i), sub].into_iter().chain(dots.iter().flat_map(|d| [d.name, d.tip])).chain(more.as_ref().map(|m| m.0)).collect();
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
            head.cut_right(8.0);
        }
        if let Some((label, act)) = more {
            let w = self.ui.p.measure(label, 13.0, 600) + 28.0;
            self.ui.button(head.cut_right(w).center(w, 28.0), None, label, Kind::Normal, act);
        }
        let w = self.ui.p.measure(island_name(i), 13.5, 600);
        self.ui.text(island_name(i), head.cut_left(w + 10.0), 13.5, 600, c.text);
        self.ui.text(sub, head, 12.0, 400, c.faint);
        for (n, d) in dots.iter().enumerate() {
            let q = rect(r.x + ROW_PAD - 8.0 + (n % each) as f32 * CELL.0, r.y + HEAD + (n / each) as f32 * CELL.1, CELL.0, CELL.1 - 4.0);
            let disc = rect(q.cx() - 22.0, q.y + 5.0, 44.0, 44.0);
            self.ui.p.fill(disc, 22.0, if d.on { c.accent } else { c.track });
            self.ui.p.icon(d.glyph, disc, 20.0, if d.on { c.on_accent } else { c.faint });
            let style = vitral_compose::TextStyle { wrap: true, ..Ui::style(11.5, if d.on { 600 } else { 400 }, if d.on { c.text } else { c.faint }, vitral_compose::Align::Center) };
            self.ui.p.text(d.name, rect(q.x + 3.0, disc.bottom() + 5.0, q.w - 6.0, 32.0), style);
            let s = self.ui.spot(q, d.name, 14.0, d.act.clone());
            s.role = Role::Toggle(d.on);
            s.detail = island_name(i).into();
            s.tip = (!d.tip.is_empty()).then(|| d.tip.into());
        }
    }
    /// What else can be pressed on the tile of an island, and how wide that is.
    fn knobs(&mut self, t: &Tile, q: Rect, tall: f32) -> f32 {
        let Pic::Island(i) = t.pic else { return 0.0 };
        if !t.on {
            return 0.0;
        }
        let mut room = 0.0;
        if self.ui.st.cfg.general.replace_taskbar && !self.ui.st.isles_window {
            room += EDGES;
            edges(self.ui, i, rect(q.right() - EDGES - 6.0, q.y + tall + 4.0, EDGES, 32.0));
        }
        if let Some(needs) = self.options(i) {
            let w = rect(q.right() - room - 36.0, q.y + tall + 5.0, 28.0, 30.0);
            room += 32.0;
            let (name, act) = if i == Island::Discord && needs { (tr("Connections"), Act::Steps(Field::Discord)) } else { (tr("Options"), Act::Open(What::Menu(Menu::Island(i)))) };
            // It wants to be looked at while the island has nothing to show without it.
            self.ui.p.icon(g::SETTINGS, w, 14.0, if needs { self.ui.c.accent } else { self.ui.c.dim });
            let s = self.ui.spot(w, name, 9.0, act);
            (s.detail, s.tip) = (island_name(i).into(), Some(name.into()));
        }
        room
    }
    /// How much shows through the glass that is chosen, in the place of what it says about itself. Whether it is that one.
    fn sheer(&mut self, t: &Tile, q: Rect, tall: f32) -> bool {
        if !(t.on && t.sheer) {
            return false;
        }
        let (v, c) = (self.ui.st.cfg.look.sheer(), self.ui.c);
        let a = rect(q.x + 14.0, q.y + tall + 36.0, q.w - 28.0, 20.0);
        self.ui.text(tr("Transparency"), a, 12.5, 400, c.dim);
        self.ui.right(&format!("{:.0} %", v * 100.0), a, 12.5, 600, c.text);
        self.ui.slider(rect(a.x, a.bottom() + 3.0, a.w, 22.0), v, None, tr("Transparency"), Slide::Sheer);
        true
    }
    /// Whether an island has something to choose, and whether that is still missing.
    fn options(&self, i: Island) -> Option<bool> {
        let st = self.ui.st;
        match i {
            Island::Cpu | Island::Disk | Island::Ai => Some(false),
            Island::Github => Some(st.cfg.feeds.github.is_empty()),
            Island::Discord => Some(!st.discord.linked),
            _ => None,
        }
    }
    /// Discord or Spotify: whether it is connected, and if not how that is done, one step below the other.
    fn service(&mut self, pic: &'static str, name: &str, sub: &str, f: Field, linked: bool, out: Act, steps: &[Step]) {
        let words: Vec<_> = [name, sub].into_iter().chain(steps.iter().flat_map(|s| [s.title, s.text])).collect();
        if !self.wanted(&words) {
            return;
        }
        self.across();
        let st = self.ui.st;
        let open = !linked && st.steps == Some(f);
        let (state, label, act) = match (linked, open) {
            (true, _) => (tr("Connected"), tr("Disconnect"), out),
            (_, true) => (tr("Not linked"), tr("Close the steps"), Act::Steps(f)),
            _ => (tr("Not linked"), tr("See the steps"), Act::Steps(f)),
        };
        let button = self.ui.p.measure(label, 13.0, 600) + 32.0;
        let told = self.ui.p.measure(state, 12.5, 400) + 30.0;
        // How tall each step is.
        let width = self.a.w - 2.0 * ROW_PAD - 42.0 - AID - 16.0;
        let sh = self.ui.p.shared();
        let para = |s: &str| if s.is_empty() { 0.0 } else { sh.measure(s, 12.5, 400, Some(width)).1 };
        let wrong = |s: &Step| s.field.is_some_and(|x| !st.draft(x.0).trim().is_empty() && !app_id(x.0, st.draft(x.0)));
        let aid = |s: &Step| {
            let all = [s.button.is_some().then_some(32.0), s.field.is_some().then_some(34.0), wrong(s).then_some(18.0), s.plan.map(|_| PLAN)];
            all.into_iter().flatten().map(|h| h + 8.0).sum::<f32>() - 8.0
        };
        let tall: Vec<f32> = steps.iter().map(|s| (22.0 + para(s.text) + if s.trouble.is_empty() { 0.0 } else { para(s.trouble) + 4.0 }).max(aid(s)) + 26.0).collect();
        let below = if open { tall.iter().sum::<f32>() + 4.0 } else { 0.0 };
        self.also = words.join(" ");
        self.pic = Some(pic);
        self.deep += 1;
        let r = self.tall(name, sub, button + told, below);
        self.deep -= 1;
        let Some(r) = r else { return };
        let c = self.ui.c;
        let head = rect(r.x + ROW_PAD, r.y, r.w - 2.0 * ROW_PAD, r.h - below);
        let b = rect(head.right() - button, head.cy() - 16.0, button, 32.0);
        self.ui.button(b, None, label, Kind::Normal, act).detail = name.into();
        let t = rect(b.x - told, head.y, told - 14.0, head.h);
        self.ui.right(state, t, 12.5, 400, if linked { c.good } else { c.faint });
        if linked {
            self.ui.p.circle(t.right() - told + 20.0, t.cy(), 3.5, c.good);
        }
        if !open {
            return;
        }
        let mut y = r.bottom() - below;
        for (n, (s, h)) in steps.iter().zip(tall).enumerate() {
            let q = rect(head.x, y, head.w, h);
            y += h;
            self.ui.p.fill(rect(q.x, q.y, q.w, 1.0), 0.0, c.line);
            let done = s.field.is_some_and(|x| app_id(x.0, st.draft(x.0)));
            let disc = rect(q.x, q.y + 11.0, 28.0, 28.0);
            self.ui.p.fill(disc, 14.0, if done { c.good } else { c.track });
            if done {
                self.ui.p.icon(g::CHECK, disc, 12.0, c.solid);
            } else {
                self.ui.center(&(n + 1).to_string(), disc, 13.0, 600, c.text);
            }
            let x = q.x + 42.0;
            self.ui.text(s.title, rect(x, q.y + 12.0, width, 20.0), 13.5, 600, c.text);
            let to = self.ui.para(s.text, rect(x, q.y + 34.0, width, h), 12.5, c.dim);
            if !s.trouble.is_empty() {
                self.ui.para(s.trouble, rect(x, q.y + 38.0 + to, width, h), 12.5, c.warn);
            }
            let mut a = rect(q.right() - AID, q.y + 13.0, AID, h);
            if let Some((label, kind, act)) = &s.button {
                let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
                let b = a.cut_top(32.0).cut_right(w);
                let kind = if let Kind::Primary = kind { Kind::Primary } else { Kind::Normal };
                self.ui.button(b, None, label, kind, act.clone()).detail = format!("{name}, {}", s.title);
                a.cut_top(8.0);
            }
            if let Some((f, hint, why)) = s.field {
                self.ui.field(a.cut_top(34.0), f, hint, None, 13.0);
                if wrong(s) {
                    self.ui.text(why, rect(a.x + 4.0, a.y + 6.0, a.w, 18.0), 12.0, 400, c.warn);
                }
            }
            if let Some(p) = s.plan {
                plan(self.ui, a.cut_top(PLAN), p);
            }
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
        self.choose(title, sub, items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect());
    }
    fn choose(&mut self, title: &str, sub: &str, items: Vec<(String, bool, Act)>) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let (w, room) = (w * items.len() as f32, self.width() - 2.0 * ROW_PAD);
        self.also = items.iter().map(|i| i.0.as_str()).collect::<Vec<_>>().join(" ");
        // Beside the title if all words fit there, else under it.
        let r = if w + self.ui.p.measure(title, 13.5, 400) + 22.0 <= room && (sub.is_empty() || w <= room * 0.62) {
            let Some(q) = self.row(title, sub, w) else { return };
            rect(q.right() - w, q.cy() - 17.0, w, 34.0)
        } else {
            let words: f32 = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600) + 13.0).sum();
            let more = if words + 6.0 > room { 40.0 } else { 0.0 };
            let Some(q) = self.tall(title, sub, 0.0, 40.0 + more).map(|r| r.inset(ROW_PAD, 0.0)) else { return };
            rect(q.x, q.bottom() - 46.0 - more, q.w, 34.0 + more)
        };
        let v = items;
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
        let sheer = [tr("Transparency"), tr("How much of what is behind shows")].into_iter().filter(|_| all.iter().any(|t| t.sheer));
        let words: Vec<_> = std::iter::once(title).chain(all.iter().flat_map(|t| [t.name, t.sub])).chain(sheer).collect();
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
        // Five in rows of four would leave one alone.
        // Beside something large they are two by two.
        let most = if self.a.w > 640.0 && self.columns.is_some() { if all.len() == 5 { 3 } else { 4 } } else if all.len() == 3 { 3 } else { 2 };
        for row in all.chunks(most) {
            // Two of them would be giants.
            let w = (self.a.w - GAP * (most.min(all.len()) - 1) as f32) / most.min(all.len()) as f32;
            let sh = self.ui.p.shared();
            let below = row.iter().map(|t| if t.sub.is_empty() { 0.0 } else { sh.measure(t.sub, 12.0, 400, Some(w - 28.0)).1 + 8.0 }).fold(if row.iter().any(|t| t.sheer) { SHEER } else { 0.0 }, f32::max);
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
                    self.knobs(t, q, tall);
                    self.sheer(t, q, tall);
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
                let room = 48.0 + self.knobs(t, q, tall);
                let name = if matches!(t.pic, Pic::Island(Island::Ai)) && room > 80.0 { tr("AI") } else { t.name };
                self.ui.text(name, rect(q.x + 38.0, q.y + tall + 6.0, q.w - room, 28.0), 13.5, if t.on { 600 } else { 400 }, if off { c.dim } else { c.text });
                if !self.sheer(t, q, tall) {
                    self.ui.para(t.sub, rect(q.x + 14.0, q.y + tall + 38.0, w - 28.0, below), 12.0, c.faint);
                }
            }
        }
    }
}

/// The two edges an island can be at, the one where it is lit.
const EDGES: f32 = 64.0;
/// The room [`List::sheer`] takes under the name of a tile.
const SHEER: f32 = 52.0;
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

/// A sketch of Discord's page, in its colours and its words, which are English for everybody.
fn plan(ui: &Ui, r: Rect, what: Plan) {
    use vitral_core::color::rgb;
    let (grey, white, hit) = (rgb(0xb5bac1), rgb(0xffffff), ui.c.accent);
    const SIZE: f32 = 9.5;
    ui.p.fill(r, 10.0, rgb(0x1e1f22));
    if what == Plan::New {
        ui.text("Applications", rect(r.x + 12.0, r.y + 14.0, 90.0, 22.0), 11.0, 600, white);
        let b = rect(r.right() - 116.0, r.y + 14.0, 104.0, 22.0);
        ui.p.fill(b, 5.0, rgb(0x5865f2));
        ui.p.stroke(b.inset(-2.0, -2.0), 7.0, 1.5, hit);
        ui.center("New Application", b, SIZE, 600, white);
        for n in 0..3 {
            ui.p.fill(rect(r.x + 12.0 + n as f32 * 78.0, r.y + 48.0, 70.0, 32.0), 5.0, rgb(0x2b2d31));
        }
        return;
    }
    const SIDE: f32 = 112.0;
    ui.p.fill(rect(r.x, r.y, SIDE, r.h), 10.0, rgb(0x17181a));
    ui.p.fill(rect(r.x + SIDE - 12.0, r.y, 12.0, r.h), 0.0, rgb(0x17181a));
    for (n, name) in ["General Information", "OAuth2", "Bot"].into_iter().enumerate() {
        let q = rect(r.x + 4.0, r.y + 8.0 + n as f32 * 21.0, SIDE - 8.0, 18.0);
        let on = n == (what != Plan::Id) as usize;
        if on {
            ui.p.fill(q, 4.0, rgb(0x404249));
        }
        ui.text(name, q.inset(4.0, 0.0), SIZE, 400, if on { white } else { grey });
    }
    let mut a = rect(r.x + SIDE + 9.0, r.y + 8.0, r.w - SIDE - 18.0, r.h - 16.0);
    let mark = |q: Rect| ui.p.stroke(q, 5.0, 1.5, hit);
    match what {
        Plan::Id => {
            ui.text("Application ID", a.cut_top(16.0), SIZE, 400, grey);
            a.cut_top(3.0);
            let q = a.cut_top(22.0);
            mark(q);
            ui.text("123456789…", q.inset(7.0, 0.0), SIZE, 400, white);
            ui.right("Copy", q.inset(7.0, 0.0), SIZE, 600, white);
        }
        Plan::Public => {
            let q = a.cut_top(24.0);
            mark(q);
            ui.text("Public Client", q.inset(7.0, 0.0), SIZE, 400, white);
            let t = rect(q.right() - 27.0, q.cy() - 5.5, 20.0, 11.0);
            ui.p.fill(t, 5.5, rgb(0x23a55a));
            ui.p.circle(t.right() - 5.5, t.cy(), 4.0, white);
        }
        _ => {
            ui.text("Redirects", a.cut_top(15.0), SIZE, 400, grey);
            let q = a.cut_top(20.0);
            mark(q);
            ui.text(vitral_platform::discord::REDIRECT, q.inset(7.0, 0.0), SIZE, 400, white);
            a.cut_top(10.0);
            let b = a.cut_top(20.0).cut_right(76.0);
            ui.p.fill(b, 4.0, rgb(0x248046));
            mark(b.inset(-2.0, -2.0));
            ui.center("Save Changes", b, SIZE, 600, white);
        }
    }
}
macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

/// What can be chosen about an island besides having it. `Menu::Island` shows it.
pub fn choices(cfg: &Config, i: Island) -> Option<(&'static str, Vec<Pick<'static>>)> {
    match i {
        Island::Cpu => {
            let now = (cfg.bar.has(Part::Cpu), cfg.bar.has(Part::Gpu));
            let to = |name, cpu, gpu| {
                let f: Change = Rc::new(move |c: &mut Config| {
                    c.bar.show(Part::Cpu, cpu);
                    c.bar.show(Part::Gpu, gpu);
                });
                (name, now == (cpu, gpu), f)
            };
            Some((tr("It shows"), vec![to(tr("Both"), true, true), to(tr("Processor"), true, false), to(tr("Graphics"), false, true)]))
        }
        Island::Disk => Some((tr("It shows"), picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity).to_vec())),
        Island::Ai => Some((tr("How much to show"), picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names).to_vec())),
        _ => None,
    }
}

pub fn trouble(t: vitral_platform::spotify::Trouble) -> &'static str {
    use vitral_platform::spotify::Trouble::*;
    match t {
        No => tr("Spotify said no"),
        Silent => tr("Spotify did not answer"),
        Premium => tr("Spotify asks for Premium for this"),
    }
}
pub fn part_name(p: Part) -> &'static str {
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
        Part::Mute => tr("Mute mic"),
        Part::Deafen => tr("Deafen"),
        Part::Share => tr("Share screen"),
        Part::Leave => tr("Leave the call"),
    }
}
/// As it looks on the bar.
pub fn part_glyph(st: &State, p: Part) -> char {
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
        Part::Mute => g::MIC,
        Part::Deafen => g::HEADPHONES,
        Part::Share => g::SCREEN,
        Part::Leave => g::HANG_UP,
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
        Island::Discord => "Discord",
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
        Page::Links => links_rows(l),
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
    l.section(vitral_core::APP);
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
    l.button(tr("Tour of Vitral"), tr("All that it does, chapter by chapter"), tr("Open"), Act::Open(What::Welcome(super::welcome::GUIDE)));
    let back = if crate::install::installed() {
        tr("The Windows taskbar comes back at once. To open Vitral again, look for Vitral Shell in the Start menu.")
    } else {
        tr("The Windows taskbar comes back at once. This copy is not installed: to open Vitral again, open the file you downloaded.")
    };
    l.button(tr("Restart Vitral"), tr("If something looks wrong. Your programs stay open."), tr("Restart"), Act::Again);
    l.button(tr("Quit"), back, tr("Quit"), Act::Quit);
    l.section(tr("Privacy"));
    l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.note(tr("While a song plays, its name goes to lrclib.net to find the lyrics; you can switch that off in Music. Wallhaven is asked for wallpapers only when you open the picker. The rest only if you switch it on: new versions (GitHub), weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub, the songs to come from Spotify, and your call in Discord with the pictures of who is in it, with your permission. Web searches open in your browser."));
    l.button(tr("Your data"), "", tr("Open folder"), Act::Url(vitral_platform::util::data_dir().to_string_lossy().into_owned()));
    l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
}
fn look_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let open = |l: &mut List| l.button(&keys(l.ui.st, Cut::Walls), "", tr("Open"), Act::Walls);
    if !cfg.general.only {
        l.section(tr("Wallpapers"));
        l.toggle(tr("Choose wallpapers"), &tr("{} opens them like a fan; also in the menu of the desktop").replace("{}", &keys(st, Cut::Walls)), cfg.general.fan, |c| c.general.fan ^= true);
        if cfg.general.fan {
            l.toggle(tr("Change the wallpaper from the desktop"), tr("A thin line above the apps that opens when you point at it"), cfg.widgets.walls, |c| c.widgets.walls ^= true);
            open(l);
        }
    } else if cfg.general.fan {
        l.section(tr("Wallpapers"));
        open(l);
    }
    l.section(tr("Colours"));
    let theme = |pic, name, t: Theme| Tile { pic: Pic::Shown(pic), name, sub: "", on: cfg.look.theme == t, sheer: false, act: Act::Set(Rc::new(move |c| c.look.theme = t)) };
    l.tiles(tr("Theme"), true, vec![theme("dark", tr("Dark"), Theme::Dark), theme("light", tr("Light"), Theme::Light), theme("auto", tr("Like Windows"), Theme::Auto)]);
    accent(l);
    let glass = |pic, name, sub, t: Glass, frosted: bool| Tile { pic: Pic::Shown(pic), name, sub, on: (cfg.look.glass, cfg.look.frosted()) == (t, frosted), sheer: t != Glass::Solid, act: Act::Set(Rc::new(move |c| c.look.set_glass(t, frosted))) };
    l.tiles(
        tr("Background"),
        true,
        vec![
            glass("glass-liquid", tr("Liquid"), tr("Bends what is behind, like real glass"), Glass::Liquid, false),
            glass("glass-frosted", tr("Frosted"), tr("Blurs what is behind, and bends it at the edges"), Glass::Liquid, true),
            glass("glass-live", tr("Live"), tr("Blurs what is behind"), Glass::Live, false),
            glass("glass-wallpaper", tr("Wallpaper"), tr("Always shows the wallpaper; costs less"), Glass::Wallpaper, false),
            glass("glass-solid", tr("Solid"), tr("One colour, nothing shows through"), Glass::Solid, false),
        ],
    );
    if cfg.look.light(st.pal.dark).is_some() {
        l.pick(tr("Colour of light glass"), tr("How much of your colour it shows in the light theme"), picks!(cfg.look.light, look.light; tr("White") => LightGlass::White, tr("Soft") => LightGlass::Soft, tr("Intense") => LightGlass::Strong));
    }
    l.section(tr("Letters and size"));
    l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
    l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
    l.section(tr("Motion"));
    let style = |springy: bool, name, sub| {
        let to = if springy { MotionStyle::Springy } else { MotionStyle::Calm };
        Tile { pic: Pic::Motion(springy), name, sub, on: cfg.look.style == to, sheer: false, act: Act::Set(Rc::new(move |c| c.look.style = to)) }
    };
    let all = vec![
        style(true, tr("Springy"), tr("Panels, menus and the music open with a bounce, icons hop when you open an app and screenshots fly into the pill.")),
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
    // Beside the taskbar of Windows there is no dock.
    if cfg.general.replace_taskbar {
        let sub = match cfg.bar.hide {
            Hide::Never => tr("It is always at the bottom. The islands at the top do not change."),
            Hide::Covered => tr("It leaves when a window reaches it, and comes back when you touch the lower edge. The islands at the top do not change."),
            Hide::Always => tr("It only comes out when you touch the lower edge. The islands at the top do not change."),
        };
        l.pick(tr("When is the dock seen?"), sub, picks!(cfg.bar.hide, bar.hide; tr("Always") => Hide::Never, tr("If nothing covers it") => Hide::Covered, tr("When you point there") => Hide::Always));
        if cfg.bar.hide == Hide::Never {
            l.under(|l| l.toggle(tr("Windows end above the dock"), tr("Without it the dock lies on a maximised window"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true));
        }
    }
    l.parent(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true, |l| {
        l.pick(
            tr("Open apps"),
            tr("On the bar of each screen"),
            picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
        );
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
    let (dock, window) = (cfg.general.replace_taskbar, l.ui.st.isles_window);
    l.section(tr("Which ones, and where"));
    let sub = if window { tr("What you choose here only counts while a window is maximised.") } else { tr("On the desktop the islands at the top are always seen, whatever the dock does.") };
    l.choose(tr("Situation"), sub, vec![(tr("On the desktop").into(), !window, Act::Isles(false)), (tr("With a maximised window").into(), window, Act::Isles(true))]);
    if window || l.find.is_some() {
        let title = tr("Where are the islands?");
        if dock {
            let sub = match cfg.bar.stand {
                Stand::Top => tr("Over the window, where they can cover its tabs. A quick pull down with the mouse sends them to the dock."),
                Stand::Dock if cfg.bar.hide == Hide::Never => tr("They go down and leave the top free. A quick pull up with the mouse sends them to the top."),
                Stand::Dock => tr("They come and go with the dock. A quick pull up with the mouse sends them to the top."),
                Stand::Hidden => tr("No island is seen over the window. The one in the middle comes out for a moment for the volume, notices and codes."),
            };
            l.pick(title, sub, picks!(cfg.bar.stand, bar.stand; tr("At the top") => Stand::Top, tr("Beside the dock") => Stand::Dock, tr("Out of sight") => Stand::Hidden));
        } else {
            let sub = match cfg.bar.maximised {
                Maximised::Below => tr("The window begins below them."),
                Maximised::Aside => tr("No island is seen over the window. The one in the middle comes out for a moment for the volume, notices and codes."),
            };
            l.pick(title, sub, picks!(cfg.bar.maximised, bar.maximised; tr("At the top") => Maximised::Below, tr("Out of sight") => Maximised::Aside));
        }
    }
    let none = window && if dock { cfg.bar.stand == Stand::Hidden } else { cfg.bar.maximised == Maximised::Aside };
    l.across();
    let free = || Island::ALL.iter().copied().filter(|i| !i.fixed());
    // Beside the taskbar of Windows they are the same on both until something is chosen.
    let same = !dock && cfg.bar.with_window.is_none();
    let tile = |i: Island| {
        let on = cfg.bar.seen(i, window && !same);
        let name = if i == Island::Pill { tr("Music") } else { island_name(i) };
        let put = move |c: &mut Config| {
            if window && same {
                c.bar.with_window = Some(Island::ALL.iter().copied().filter(|i| c.bar.seen(*i, false)).collect());
            }
            c.bar.put(i, window, !on)
        };
        Tile { pic: Pic::Island(i), name, sub: "", on, sheer: false, act: Act::Set(Rc::new(put)) }
    };
    if !none {
        l.tiles(tr("Which ones are seen?"), false, window.then_some(Island::Pill).into_iter().chain(free()).map(tile).collect());
    }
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
    l.toggle(tr("Keep them where they are"), if cfg.bar.locked { tr("To move one, hold it down for a moment and drag it") } else { tr("Now they can be dragged") }, cfg.bar.locked, |c| c.bar.locked ^= true);
    l.toggle(tr("Shadows"), tr("The dark edge around islands, panels and menus; without it everything lies flat"), cfg.look.shadow, |c| c.look.shadow ^= true);
    let usual = Config::default().bar.places;
    if !cfg.bar.below.is_empty() || !cfg.bar.places.is_empty() && cfg.bar.places != usual {
        l.button(tr("Islands you moved"), "", tr("Put the islands back"), Act::Set(Rc::new(move |c| (c.bar.places, c.bar.below) = (usual.clone(), vec![]))));
    }
    l.section(tr("Always there"));
    l.note(tr("Light up what you want to see on each. Right-click anything on the bar to take it off."));
    let music = cfg.bar.has(Part::Music);
    let pill = vec![
        Dot { glyph: g::MUSIC_NOTE, name: tr("Music"), tip: "", on: music, act: Act::Set(Rc::new(move |c| c.bar.show(Part::Music, !music))) },
        Dot { glyph: g::NOTIFICATIONS, name: tr("Notifications"), tip: tr("What other programs tell"), on: cfg.alerts.in_pill, act: Act::Set(Rc::new(|c| c.alerts.in_pill ^= true)) },
        Dot { glyph: g::KEY, name: tr("Login codes"), tip: tr("A code from a message is one click from the clipboard"), on: cfg.alerts.codes, act: Act::Set(Rc::new(|c| c.alerts.codes ^= true)) },
        Dot { glyph: g::VOLUME_UP, name: tr("Volume"), tip: tr("The pill shows the volume instead of the Windows bubble"), on: cfg.general.media_keys, act: Act::Set(Rc::new(|c| c.general.media_keys ^= true)) },
    ];
    l.dots(Island::Pill, "", pill, None);
    l.parts(Island::Apps, "", &[Part::Desktop, Part::Bin]);
    let status = l.lit(&[Part::Hidden, Part::Weather, Part::Notifications, Part::Network, Part::Bluetooth, Part::Sound, Part::Battery, Part::Quick]);
    l.dots(Island::Status, "", status, Some((tr("Tray icons"), Act::Open(What::Quick(Quick::Tray(false))))));
    if l.find.is_some() {
        // Whoever looks for it finds it as a row.
        for i in free().filter(|i| cfg.bar.order.contains(i)) {
            if let Some((title, v)) = choices(cfg, i) {
                l.pick(&format!("{}: {}", island_name(i), title.to_lowercase()), "", &v);
            }
        }
        if cfg.bar.order.contains(&Island::Github) {
            l.field(tr("GitHub user name"), tr("Shows public contributions of this user"), Field::Github, "GitHub");
        }
    }
}
fn links_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.note(tr("What Vitral shows of other programs. Each is optional, and can be disconnected at any time."));
    l.section(tr("With your account"));
    let (d, q) = (&st.discord, &st.spotify);
    let copied = |s: &str| Act::Copy(s.into());
    use vitral_platform::{discord, spotify};
    let steps = [
        Step { title: tr("Open Discord's page"), text: tr("Sign in with your usual account. It is the page for making apps, and it is free."), button: Some((tr("Open the page"), Kind::Primary, Act::Url("https://discord.com/developers/applications".into()))), ..Default::default() },
        Step { title: tr("Create an app"), text: tr("At the top right, press “New Application”. Give it any name, Vitral for example, and press “Create”."), plan: Some(Plan::New), ..Default::default() },
        Step { title: tr("Copy the Application ID"), text: tr("In the menu on the left go to “General Information”, and press “Copy” under Application ID."), plan: Some(Plan::Id), ..Default::default() },
        Step { title: tr("Paste it here"), text: tr("It is a long number. It is not the Client Secret: that one is never shared with anybody."), field: Some((Field::Discord, "Application ID", tr("Only digits, 17 to 20 of them"))), ..Default::default() },
        Step { title: tr("Turn on Public Client"), text: tr("In the menu on the left go to “OAuth2” and switch on “Public Client”."), plan: Some(Plan::Public), ..Default::default() },
        Step {
            title: tr("Add the address in Redirects"),
            text: tr("On the same page press “Add Redirect”, paste http://127.0.0.1 just as it is, and press “Save Changes”. Without it Discord turns the connection down."),
            button: Some((tr("Copy the address"), Kind::Normal, copied(discord::REDIRECT))),
            plan: Some(Plan::Redirect),
            ..Default::default()
        },
        Step {
            title: tr("Say yes in Discord"),
            text: tr("With Discord open, press Connect. Discord shows a window: press “Authorize” there."),
            button: Some((if d.waiting { tr("Waiting for Discord…") } else { tr("Connect") }, Kind::Primary, Act::DiscordIn)),
            trouble: d.trouble.map_or("", discord_trouble),
            ..Default::default()
        },
    ];
    l.service("app-discord", "Discord", tr("Who is in your call, being silent and how loud each one is"), Field::Discord, d.linked, Act::DiscordOut, &steps);
    let steps = [
        Step { title: tr("Open Spotify's page"), text: tr("Sign in with your account. It has to be Premium."), button: Some((tr("Open the page"), Kind::Primary, Act::Url("https://developer.spotify.com/dashboard/create".into()))), ..Default::default() },
        Step { title: tr("Create the app"), text: tr("Give it any name. Paste this address under Redirect URI, tick “Web API” and save."), button: Some((tr("Copy the address"), Kind::Normal, copied(spotify::REDIRECT))), ..Default::default() },
        Step { title: tr("Paste its Client ID"), text: tr("It is on the page of the app, at the top."), field: Some((Field::Spotify, "Client ID", tr("32 letters and digits"))), ..Default::default() },
        Step {
            title: tr("Say yes in the browser"),
            text: tr("Press Connect and accept on the page that opens."),
            button: Some((if q.waiting { tr("Waiting for the browser…") } else { tr("Connect") }, Kind::Primary, Act::SpotifyIn)),
            trouble: q.trouble.map_or("", trouble),
            ..Default::default()
        },
    ];
    l.service("app-spotify", "Spotify", tr("The songs that come next"), Field::Spotify, q.linked, Act::SpotifyOut, &steps);

    l.section(tr("AI limits"));
    l.note(tr("Vitral reads these on this PC. It never enters your accounts."));
    l.pic = Some("app-claude");
    if st.claude_ready {
        l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
    } else {
        l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
    }
    l.pic = Some("app-codex");
    l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
    l.pic = Some("app-gemini");
    let gemini_sub = match (cfg.ai.gemini, st.found.gemini) {
        (false, _) => tr("Uses agy usage to check your account limits"),
        (true, Some(false)) => tr("agy (Antigravity CLI) is not installed on this PC"),
        (true, Some(true)) => tr("Reads your limits from agy usage"),
        (true, None) => tr("Checking agy usage…"),
    };
    l.toggle("Gemini", gemini_sub, cfg.ai.gemini, |c| c.ai.gemini ^= true);
    let programs: [(&str, &str, Option<usize>, bool, fn(&mut Config)); 2] =
        [("app-orca", "Orca", st.found.orca, cfg.ai.orca, |c| c.ai.orca ^= true), ("app-t3", "T3 Code", st.found.t3, cfg.ai.t3, |c| c.ai.t3 ^= true)];
    for (pic, name, found, on, change) in programs {
        l.pic = Some(pic);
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
    for (i, s) in cfg.ai.sources.iter().enumerate() {
        let name = if s.starts_with("https://") { short_url(s) } else { vitral_platform::util::file_stem(s) };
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
}
pub fn discord_trouble(t: vitral_platform::discord::Trouble) -> &'static str {
    use vitral_platform::discord::Trouble::*;
    match t {
        No => tr("Discord said no"),
        Redirect => tr("The address in Redirects is missing: look at step 6"),
        Silent => tr("Discord did not answer"),
        Closed => tr("Discord is not open"),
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
    let home = keys(l.ui.st, Cut::Home);
    let how = match (cfg.bar.order.contains(&Island::Clock), cfg.general.win_key) {
        (true, true) => tr("With a click on the clock, or with {}").replace("{}", &home),
        (true, false) => tr("With a click on the clock").into(),
        (false, true) => tr("With {}").replace("{}", &home),
        (false, false) => tr("From the search, by its name").into(),
    };
    l.button(tr("Open the home panel"), &how, tr("Open"), Act::Open(What::Home));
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
    let title = if st.spotify.linked { tr("Spotify is connected") } else { tr("Connect Spotify") };
    l.button(title, tr("The music panel shows what comes next"), tr("Connections"), Act::Steps(Field::Spotify));
}
fn alerts_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("In the pill"));
    let quiet = super::quick::quiet(st);
    let quiet: Vec<Pick> = quiet.iter().map(|(name, on, set)| (name.as_str(), *on, set.clone())).collect();
    l.pick(tr("Do not disturb"), tr("The same as “Quiet” in the quick settings; new ones wait in the home panel"), &quiet);
    l.pictured(tr("Show in the pill"), tr("What other programs tell"), cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
    if cfg.alerts.in_pill {
        l.toggle(tr("Without repeating them in Windows"), tr("Otherwise each one comes out twice: in the pill and at the bottom right"), cfg.alerts.once, |c| c.alerts.once ^= true);
    }
    if cfg.feeds.clipboard && cfg.feeds.clipboard_pictures {
        l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
    } else {
        l.button(tr("Screenshots"), tr("Needs “Remember what I copy”, with pictures"), tr("Tools"), Act::Tool(Some(Tool::Clips)));
    }
    l.seconds(tr("The general time"), tr("How long screenshots stay, and the apps without a time of their own"), cfg.alerts.seconds, "", 0.0);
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
    apps.retain(|a| !(cfg.alerts.shots && a.0.starts_with(vitral_platform::notify::SNIPPING)));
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
            let sub = if own.is_some() { tr("Its own time") } else { tr("Follows the general time") };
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
    if st.notes_denied {
        l.section("Windows");
        l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
    }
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
/// The programs the wheel uses: how much room they take, and the way to be rid of them.
fn engine_rows(l: &mut List) {
    use vitral_core::wheel::Engine;
    for e in Engine::ALL {
        let what = match e {
            Engine::FFmpeg => tr("Films, sound and pictures"),
            Engine::WordCraft => tr("Text documents"),
            Engine::GridCraft => tr("Spreadsheets"),
            Engine::PdfCraft => tr("PDF: smaller, joined, and into pictures, PowerPoint or Word"),
        };
        if l.ui.st.engines.contains(&e) {
            l.button(e.name(), &format!("{what} · {}", bytes(crate::wheel::room(e))), tr("Remove"), Act::Unfetch(e));
        } else {
            l.row(e.name(), &format!("{what} · {}", tr("{} MB when it is needed").replace("{}", &e.mb().to_string())), 0.0);
        }
    }
}
/// The page of one tool; while something is looked for all of them, each with its switch.
fn tools_rows(l: &mut List) {
    let st = l.ui.st;
    if l.find.is_none() {
        return st.tool.into_iter().for_each(|t| tool_rows(l, t));
    }
    for t in tools::all(st) {
        let a = tools::about(st, t);
        l.section(a.name);
        l.toggle(a.name, &a.what, a.on, a.turn);
        tool_rows(l, t);
    }
}
fn tool_rows(l: &mut List, t: Tool) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    const ARROWS: &str = "← ↑ → ↓";
    match t {
        Tool::Start => {
            l.pick(
                tr("Pressed keys"),
                tr("What you press together with the Windows key lights up above the dock, on the main screen."),
                picks!(cfg.general.show_keys, general.show_keys; tr("Off") => ShowKeys::Off, tr("On the desktop") => ShowKeys::Desktop, tr("Everywhere") => ShowKeys::Everywhere),
            );
            // The others are of no use without the bar.
            if !cfg.general.only && cfg.general.win_key {
                l.under_name(tr("Shortcuts"), |l| {
                    l.fixed(tr("Open or switch to an app on the bar"), &["Win", "1…9"]);
                    [Cut::Quick, Cut::Tray, Cut::Home].into_iter().for_each(|c| l.cut(c));
                    if cfg.general.tasks {
                        l.cut(Cut::Tasks);
                    }
                });
            }
        }
        Tool::Tabs => {
            let now = cfg.general.alt_tab_style;
            let tile = |pic, name, sub, s| Tile { pic: Pic::Shown(pic), name, sub, on: now == s, sheer: false, act: Act::Set(Rc::new(move |c| c.general.alt_tab_style = s)) };
            let all = vec![
                tile("alttab", tr("Side by side"), tr("All windows as pictures, the latest first"), SwitchStyle::Grid),
                tile("alttab-live", tr("The real window"), tr("The chosen one is seen where it is, the others wait below"), SwitchStyle::Live),
                tile("alttab-groups", tr("In groups"), tr("Tab goes from group to group, up and down within one; a click on a name changes it, and windows can be dragged to another group"), SwitchStyle::Groups),
                tile("alttab-glass", tr("As stained glass"), tr("The screen breaks into panes, and every pane is an open window"), SwitchStyle::Glass),
            ];
            l.tiles(tr("What it looks like"), true, all);
        }
        Tool::Tiles => {
            l.pick(tr("Space between them"), "", picks!(cfg.general.tiles_gap, general.tiles_gap; tr("No space") => 0.0, tr("Small") => 5.0, tr("Normal") => 10.0, tr("Large") => 18.0));
            if cfg.general.replace_taskbar {
                l.pick(tr("Islands at the top"), tr("Beside the dock, the windows have the whole height"), picks!(cfg.general.tiles_top, general.tiles_top; tr("Go down to the dock") => true, tr("Stay there") => false));
            }
            l.under_name(tr("Shortcuts"), |l| {
                l.fixed(tr("Go to the window beside it"), &["Win", ARROWS]);
                l.fixed(tr("Move the window"), &["Win", tr("Shift"), ARROWS]);
                l.fixed(tr("Make the window larger or smaller"), &["Win", "Alt", ARROWS]);
                l.fixed(tr("Leave a window out of the others, or back in"), &["Win", "F"]);
            });
            l.note(tr("Drag one onto another to swap them, or pull at an edge. Win+F leaves the one in front out of it. When you switch this off, each window goes back to where it was."));
        }
        Tool::Pin => l.cut_as(Cut::Pin, tr("Its keys")),
        Tool::Snap => {
            l.toggle(tr("Take them with Vitral"), &tr("{} or Print Screen opens ours instead of the one of Windows: an area, a window, the whole screen or only its text. With the pencil you draw on it first.").replace("{}", &keys(st, Cut::Snap)), cfg.general.snap, |c| c.general.snap ^= true);
            l.cut(Cut::Snap);
            l.toggle(tr("Copy text from the screen"), &tr("{}, then draw a box over a picture or a video: its words are copied. Windows reads them on this PC.").replace("{}", &keys(st, Cut::Read)), cfg.general.read, |c| c.general.read ^= true);
            l.cut_as(Cut::Read, tr("Copy text"));
        }
        Tool::Wheel => {
            tools::wheel().into_iter().for_each(|(pic, key, name, what)| l.use_of(pic, key, name, what));
            l.note(tr("When it converts or compresses, your file stays as it is: the new one lies beside it."));
            l.under_name(tr("Programs it uses"), engine_rows);
            l.note(tr("What Windows cannot convert is done by free programs: FFmpeg, from gyan.dev, and those of ArtCraft. Each is downloaded the first time it is needed, and you are asked before. If Microsoft Office is installed, it makes the PDFs."));
        }
        Tool::Clips => {
            l.cut_as(Cut::Clips, tr("Its keys"));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.toggle(tr("Pictures too"), tr("The last 60; screenshots need this"), cfg.feeds.clipboard_pictures, |c| c.feeds.clipboard_pictures ^= true);
            l.pick(tr("How many texts and files"), tr("What you pin always stays"), picks!(cfg.feeds.clipboard_kept, feeds.clipboard_kept; "50" => 50, "150" => 150, "500" => 500));
            l.note(tr("It stays on this PC and is never sent anywhere."));
        }
        Tool::Walls => l.cut_as(Cut::Walls, tr("Its keys")),
        Tool::Tasks => l.cut_as(Cut::Tasks, tr("Its keys")),
        Tool::Volume => l.note(tr("There is nothing else to choose here.")),
    }
}
/// The keys of a shortcut, as they are now.
fn keys(st: &State, c: Cut) -> String {
    super::caps::combo(st.cfg.general.combo(c), "+")
}
fn cut_name(c: Cut) -> &'static str {
    match c {
        Cut::Walls => tr("Choose wallpapers"),
        Cut::Quick => tr("Quick settings"),
        Cut::Tray => tr("Apps in the background"),
        Cut::Home => tr("Home panel"),
        Cut::Clips => tr("What you copied"),
        Cut::Tasks => tr("Task Manager"),
        Cut::Pin => tr("Keep a window on top"),
        Cut::Read => tr("Copy text from the screen"),
        Cut::Snap => tr("Screenshot"),
    }
}
impl List<'_, '_, '_> {
    /// A shortcut that can be changed: a press on its keys, and then the new ones.
    fn cut(&mut self, c: Cut) {
        self.cut_as(c, cut_name(c))
    }
    fn cut_as(&mut self, c: Cut, name: &str) {
        let st = self.ui.st;
        let g = &st.cfg.general;
        let now = g.combo(c);
        let asked = st.field == Some(Field::Cut(c));
        let sub = match st.refused.filter(|_| asked) {
            _ if !asked => String::new(),
            None => tr("Combine keys: Windows and another one, or two of Ctrl, Alt and Shift together and another one. For example, Ctrl + Alt + K. Esc cancels.").into(),
            Some((k, why)) => {
                let by = match why {
                    Refused::Weak => "",
                    Refused::Windows => "Windows",
                    Refused::Apps => tr("Open or switch to an app on the bar"),
                    Refused::Search => tr("Start and search"),
                    Refused::Cut(o) => cut_name(o),
                };
                let k = super::caps::combo(k, "+");
                if by.is_empty() {
                    tr("{} is not enough. Hold the Windows key with it, or two of Ctrl, Alt and Shift together, like Ctrl + Alt + K.").replace("{}", &k)
                } else {
                    format!("{} {by}", tr("{} is taken. It is for:").replace("{}", &k))
                }
            }
        };
        let label = if asked { tr("Press the new keys").into() } else { super::caps::combo(now, " + ") };
        // Its own keys may be those of another by now.
        let back = !asked && now != c.usual() && g.refused(c, c.usual()).is_none();
        // What is held so far, each key as it comes, and the one that is missing.
        let caps: Vec<String> = st.holding.iter().filter(|_| asked).map(|m| super::caps::held(*m)).chain(["…".into()]).collect();
        let wide: Vec<f32> = caps.iter().map(|k| (self.ui.p.measure(k, 13.0, 600) + 22.0).max(32.0)).collect();
        let held = caps.len() > 1;
        let keys = wide.iter().sum::<f32>() + 16.0 * (wide.len() - 1) as f32;
        // Not less than the words before them, or the row would change its height with every key.
        let w = (self.ui.p.measure(&label, 13.0, 600) + 32.0).max(if held { keys } else { 0.0 });
        self.also = format!("{label} {}", super::caps::combo(now, "+"));
        let Some(q) = self.row(name, &sub, w + if back { 38.0 } else { 0.0 }) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        if held {
            let mut x = r.right() - keys;
            for (i, (k, w)) in caps.iter().zip(wide).enumerate() {
                let (cap, last) = (rect(x, r.y, w, r.h), i + 1 == caps.len());
                self.ui.p.fill(cap, 10.0, if last { self.ui.c.track } else { self.ui.c.accent });
                self.ui.center(k, cap, 13.0, 600, if last { self.ui.c.dim } else { self.ui.c.on_accent });
                if !last {
                    self.ui.center("+", rect(x + w, r.y, 16.0, r.h), 13.0, 600, self.ui.c.dim);
                }
                x += w + 16.0;
            }
            self.ui.spot(r, &caps.join(" + "), 10.0, Act::Field(Field::Cut(c)))
        } else {
            self.ui.button(r, None, &label, if asked { Kind::Primary } else { Kind::Normal }, Act::Field(Field::Cut(c)))
        }
        .detail = [name, &sub].join(", ");
        if back {
            let usual = tr("Back to {}").replace("{}", &super::caps::combo(c.usual(), "+"));
            let s = self.ui.icon_button(rect(r.x - 38.0, r.y, 32.0, 32.0), g::UNDO, &usual, Act::Set(Rc::new(move |k| k.general.rekey(c, c.usual()))));
            (s.detail, s.tip) = (name.into(), Some(usual));
        }
    }
}
impl List<'_, '_, '_> {
    /// What something is good for, with a picture of it, and the key for it.
    fn use_of(&mut self, pic: &str, key: &str, name: &str, what: &str) {
        if !self.wanted(&[name, what, key]) {
            return;
        }
        self.across();
        let wide = (self.a.w * 0.34).min(190.0);
        let w = self.a.w - wide - 40.0;
        let sh = self.ui.p.shared();
        let (top, high) = (sh.measure(name, 14.0, 600, Some(w - 64.0)).1, sh.measure(what, 12.5, 400, Some(w)).1);
        let r = self.a.cut_top((wide / 1.875 + 12.0).max(top + high + 36.0) + 6.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        stage::picture(self.ui, pic, rect(r.x + 6.0, r.cy() - wide / 3.75, wide, wide / 1.875), ROW_RADIUS - 5.0);
        let q = rect(r.x + wide + 22.0, r.cy() - (top + high + 5.0) / 2.0, w, top + high + 5.0);
        let k = self.ui.p.measure(key, 13.0, 600) + 18.0;
        let cap = rect(r.right() - 16.0 - k, q.y + 10.0 - 13.0, k, 26.0);
        self.ui.p.fill(cap, 8.0, c.track);
        self.ui.center(key, cap, 13.0, 600, c.text);
        self.ui.p.text(name, rect(q.x, q.y, w - 64.0, top + 2.0), vitral_compose::TextStyle { wrap: true, ..Ui::style(14.0, 600, c.text, vitral_compose::Align::Left) });
        self.ui.para(what, rect(q.x, q.y + top + 5.0, w, high + 2.0), 12.5, c.dim);
    }
    /// Keys that are always the same.
    fn fixed(&mut self, name: &str, keys: &[&str]) {
        let w: Vec<f32> = keys.iter().map(|k| (self.ui.p.measure(k, 13.0, 600) + 18.0).max(28.0)).collect();
        self.also = keys.join("+");
        let Some(q) = self.row(name, "", w.iter().sum::<f32>() + 5.0 * (keys.len() - 1) as f32) else { return };
        let mut x = q.right();
        for (k, w) in keys.iter().zip(w).rev() {
            let r = rect(x - w, q.cy() - 14.0, w, 28.0);
            self.ui.p.fill(r, 8.0, self.ui.c.track);
            self.ui.center(k, r, 13.0, 600, self.ui.c.text);
            x -= w + 5.0;
        }
    }
}
fn keys_rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    l.section(tr("Yours to change"));
    // Only those that work now, as in `take_keys`.
    let k = &cfg.general;
    let whole = k.win_key && !k.only;
    for (c, on) in [(Cut::Walls, k.fan), (Cut::Quick, whole), (Cut::Tray, whole), (Cut::Home, whole), (Cut::Clips, k.clips_key && cfg.feeds.clipboard), (Cut::Tasks, (whole || k.only) && k.tasks), (Cut::Pin, k.pin), (Cut::Read, k.read), (Cut::Snap, k.snap)] {
        if on {
            l.cut(c);
        }
    }
    l.note(tr("Click the keys of one to choose others, for example if another program uses them too."));
    l.section(tr("Always the same"));
    for (k, t, on) in [
        ("Win", tr("Start and search"), whole || k.only && k.search_key),
        ("Win + 1…9", tr("Open or switch to an app on the bar"), whole),
        ("Win + Shift + 1…9", tr("New window of that app"), whole),
        ("Alt + Tab", tr("Switch windows"), k.alt_tab),
        ("Win + ← ↑ → ↓", tr("Go to the window beside it"), k.tiles),
        ("Win + Shift + ← ↑ → ↓", tr("Move the window"), k.tiles),
        ("Win + Alt + ← ↑ → ↓", tr("Make the window larger or smaller"), k.tiles),
        ("Win + F", tr("Leave a window out of the others, or back in"), k.tiles),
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
    l.button(tr("Is one missing?"), tr("They are connected on a page of their own"), tr("Connections"), Act::Open(What::Settings(Page::Links)));
    l.section(tr("How to count"));
    l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
    l.pick(tr("When it is back"), "", picks!(cfg.ai.until, ai.until; tr("In how long") => Until::Left, tr("At what time") => Until::Hour));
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
fn colour(st: &State, value: &str) -> vitral_core::color::Color {
    let own = st.look.accent.filter(|_| value == "windows").map(|c| vitral_core::color::readable(vitral_core::color::rgb(c)));
    own.or(vitral_core::color::Color::parse(value)).unwrap_or(st.accent)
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
            ui.center(letter, r, 11.0, 600, vitral_core::color::rgb(0x101014));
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
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Config::default(), look);
        assert_eq!(sought(&st), None);
        st.drafts.insert(Field::Setting, vitral_core::edit::TextBox::new("  "));
        assert_eq!(sought(&st), None);
        st.drafts.insert(Field::Setting, vitral_core::edit::TextBox::new(" ÍCONO "));
        assert_eq!(sought(&st).as_deref(), Some("icono"));
        assert!(folded("Agrandar íconos").contains("icono"));
    }
    #[test]
    fn every_strip_of_a_page_knows_all_that_can_be_clicked() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap() };
        let gfx = vitral_compose::Gfx::new().unwrap();
        for only in [false, true] {
            let mut cfg = Config::default();
            cfg.only_tools(only);
            cfg.bar.order = Island::ALL.to_vec();
            let mut st = State::new(cfg, look);
            st.steps = Some(Field::Discord);
            // The tools are a gallery, and the rows are in each of them.
            let tools: Vec<_> = tools::all(&st).into_iter().map(|t| (Page::Tools, Some(t))).collect();
            let pages: Vec<_> = Page::ALL.into_iter().filter(|p| *p != Page::Tools && there(&st, *p)).map(|p| (p, None)).collect();
            for (p, tool) in pages.into_iter().chain(tools) {
                st.tool = tool;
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
                // The wheel has its programs there, once they are downloaded.
                assert!(p == Page::Keys || matches!(tool, Some(Tool::Volume | Tool::Wheel)) || !strip(0.0).is_empty(), "{} {tool:?}", page(p).1);
                for y in (200..4000).step_by(200) {
                    assert_eq!(strip(0.0), strip(y as f32), "{} at {y}", page(p).1);
                }
            }
        }
    }
    #[test]
    fn only_the_tools_have_no_pages_about_the_bar() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Config::default(), look);
        assert!(Page::ALL.into_iter().all(|p| there(&st, p)));
        st.cfg.only_tools(true);
        assert_eq!(Page::ALL.into_iter().filter(|p| there(&st, *p)).count(), 6);
    }
}

//! The launcher: a line to type in, and below it what was found. Until something is typed there is
//! only the line and the four buttons.
use crate::state::*;
use crate::ui::*;
use vitral_core::i18n::tr;
use vitral_core::{rect, search, Rect};

const W: f32 = 520.0;
const PAD: f32 = 14.0;
const LINE: f32 = 34.0;
const ROW: f32 = 36.0;
/// How many can be seen at a time.
pub const ROWS: usize = 9;
/// Everything but the list: its edges, the line, the buttons.
const FRAME: f32 = PAD + LINE + 8.0 + 50.0 + 10.0;

/// It is as large as on a screen of 1080 lines, however fine the screen is.
fn zoom(ctx: Ctx) -> f32 {
    (ctx.h / 1080.0).max(1.0)
}
/// The height with a full list.
pub fn full(ctx: Ctx) -> f32 {
    (FRAME + 8.0 + ROWS as f32 * ROW) * zoom(ctx)
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    // Without a list there is nothing to part from the buttons, so they stand closer.
    let list = if searching(st) { 8.0 + st.results.len().clamp(1, ROWS) as f32 * ROW } else { -10.0 };
    (W * zoom(ctx), (FRAME + list) * zoom(ctx))
}

pub fn draw(ui: &mut Ui) {
    let (st, c, k) = (ui.st, ui.c, zoom(ui.ctx));
    let mut a = ui.p.area();
    a.cut_top(PAD * k);
    a.cut_bottom(10.0 * k);
    a = a.inset(PAD * k, 0.0);
    let mut top = a.cut_top(LINE * k);
    dashes(ui, rect(top.x, top.bottom() - 1.0, top.w, 1.0));
    top.cut_bottom(10.0 * k);
    top = top.inset(10.0 * k, 0.0);
    let hint = tr("Type to search");
    let s = ui.spot(top, hint, 0.0, Act::Field(Field::Search));
    s.role = Role::Field;
    s.glow = None;
    let found = if searching(st) { st.results.len() } else { 0 };
    let count = format!("{found}/{}", st.apps.len().max(found));
    let w = ui.p.measure(&count, 13.0 * k, 600) + 1.0;
    ui.right(&count, top.cut_right(w), 13.0 * k, 600, c.text.alpha(0.7));
    top.cut_right(12.0 * k);
    ui.edit(top, Field::Search, hint, 16.0 * k);

    let mut foot = a.cut_bottom(50.0 * k);
    if searching(st) {
        dashes(ui, rect(foot.x, foot.y, foot.w, 1.0));
    }
    foot = foot.cut_bottom(40.0 * k).center((4.0 * 40.0 + 3.0 * 8.0) * k, 40.0 * k);
    for ((glyph, label, act), r) in [
        (g::LOCKED, tr("Lock"), Act::Session(Session::Lock)),
        // The others ask first.
        (g::BEDTIME, tr("Sleep"), Act::Open(What::Menu(Menu::Ask(Session::Sleep)))),
        (g::RESTART_ALT, tr("Restart"), Act::Open(What::Menu(Menu::Ask(Session::Restart)))),
        (g::POWER_NEW, tr("Shut down"), Act::Open(What::Menu(Menu::Ask(Session::ShutDown)))),
    ]
    .into_iter()
    .zip(foot.columns(4, 8.0 * k))
    {
        ui.p.icon(glyph, r, 24.0 * k, c.text);
        ui.spot(r, label, 20.0 * k, act).tip = Some(label.into());
    }
    if searching(st) {
        a.cut_bottom(8.0 * k);
        a.cut_top(8.0 * k);
        list(ui, a, k);
    }
}
/// The line of the original: one unit high, broken.
fn dashes(ui: &Ui, r: Rect) {
    let mut x = r.x;
    while x < r.right() {
        ui.p.fill(rect(x, r.y, 3.0f32.min(r.right() - x), 1.0), 0.0, ui.c.text.alpha(0.35));
        x += 5.0;
    }
}

fn list(ui: &mut Ui, mut a: Rect, k: f32) {
    let (st, c) = (ui.st, ui.c);
    let n = st.results.len();
    if n == 0 {
        return ui.text(tr("Nothing found"), a.inset(10.0 * k, 0.0), 15.0 * k, 600, c.text.alpha(0.7));
    }
    if n > ROWS {
        let bar = a.cut_right(4.0 * k);
        a.cut_right(6.0 * k);
        let part = |i: usize| bar.h * i as f32 / n as f32;
        ui.p.fill(rect(bar.x, bar.y + part(st.first), bar.w, part(ROWS).max(16.0 * k)), 2.0 * k, c.text.alpha(0.5));
    }
    let query = st.draft(Field::Search);
    for (i, h) in st.results.iter().enumerate().skip(st.first).take(ROWS) {
        let r = a.cut_top(ROW * k);
        let on = i == st.selected;
        let ink = if on { c.on_accent } else { c.text };
        if on {
            ui.p.fill(r, 12.0 * k, c.accent);
        }
        let s = ui.spot(r, &format!("{}. {}", h.title, h.kind), 12.0 * k, Act::Result(i));
        s.role = Role::Radio(on);
        s.glow = None;
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        // Down to the dock, to stay there.
        s.drag = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Some(id.clone()),
            (_, IconRef::File(p)) => Some(p.clone()),
            _ => None,
        };
        let mut r = r.inset(10.0 * k, 0.0);
        let tile = r.cut_left(28.0 * k).center(28.0 * k, 28.0 * k);
        r.cut_left(12.0 * k);
        ui.p.fill(tile, 8.4 * k, c.card);
        match &h.icon {
            IconRef::Glyph(glyph) => ui.p.icon(*glyph, tile, 16.0 * k, ink),
            i => ui.picture(i, tile.inset(3.0 * k, 3.0 * k)),
        }
        // An app speaks for itself; what anything else is stands at the end of its row.
        if !matches!(h.act, Act::Launch(_)) {
            let what = if h.sub.is_empty() { h.kind } else { &h.sub };
            let w = (ui.p.measure(what, 12.0 * k, 600) + 1.0).min(r.w * 0.45);
            ui.right(what, r.cut_right(w), 12.0 * k, 600, ink.alpha(0.7));
            r.cut_right(10.0 * k);
        }
        name(ui, r, &h.title, query, ink, 15.0 * k);
    }
}
/// A name with the letters that were typed underlined.
fn name(ui: &mut Ui, r: Rect, title: &str, query: &str, ink: vitral_core::color::Color, size: f32) {
    let letters: Vec<char> = title.chars().collect();
    let spots = search::spots(query, title);
    let whole = |a: usize, b: usize| letters[a..b].iter().collect::<String>();
    ui.p.clip(r);
    let (mut x, mut from) = (r.x, 0);
    let painted = &*ui;
    let mut put = |a: usize, b: usize, found: bool| {
        let (s, weight) = (whole(a, b), if found { 800 } else { 600 });
        let w = painted.p.measure(&s, size, weight);
        painted.text(&s, rect(x, r.y, if b == letters.len() { (r.right() - x).max(1.0) } else { w + 2.0 }, r.h), size, weight, ink);
        if found {
            painted.p.fill(rect(x, r.cy() + size * 0.52, w, (size / 15.0).max(1.0)), 0.0, ink);
        }
        x += w;
    };
    for (a, b) in spots {
        if from < a {
            put(from, a, false);
        }
        put(a, b, true);
        from = b;
    }
    if from < letters.len() {
        put(from, letters.len(), false);
    }
    ui.p.unclip();
}

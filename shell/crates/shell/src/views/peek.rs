//! A file that is picked on the desktop or in a folder, without opening it.
use crate::state::*;
use crate::ui::*;
use vitral_compose::{Align, TextStyle};
use vitral_core::date::{countdown, Date};
use vitral_core::i18n::{plural, tr};
use vitral_core::{rect, Rect};

const PAD: f32 = 10.0;
const FOOT: f32 = 52.0;
/// The keys and the line of what plays.
const PLAY: f32 = 44.0;
const LEAST: f32 = 460.0;
const LETTERS: f32 = 13.0;

/// The picture in it, if it has one that fills the place, in units of the interface.
fn natural(p: &Peek) -> Option<(f32, f32)> {
    let of = |s: (u32, u32)| (s.0 as f32 / p.scale, s.1 as f32 / p.scale);
    match p.kind {
        PeekKind::Picture(s) => Some(of(s)),
        PeekKind::Page { .. } => p.picture.as_ref().map(|b| of((b.w, b.h))),
        // Until it is open its poster tells the shape.
        PeekKind::Film => Some(of(p.film.as_ref().and_then(|f| f.size()).or_else(|| p.picture.as_ref().map(|b| (b.w * 2, b.h * 2))).unwrap_or((1280, 720)))),
        _ => None,
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let Some(p) = &st.peek else { return (LEAST, 200.0) };
    let below = PAD + FOOT + if p.film.is_some() { PLAY } else { 0.0 };
    let share = st.cfg.peek.size.share();
    let (w, h) = (ctx.w * share.0, ctx.h * share.1 - below);
    let inside = match (natural(p), &p.kind) {
        (Some((iw, ih)), _) => {
            let k = (w / iw).min(h / ih).min(1.0);
            // A tiny one stands in the middle of some room.
            (iw * k, (ih * k).max(90.0))
        }
        (_, PeekKind::Text(_)) => {
            let w = w.min(780.0).floor();
            (w, (p.heights(w - 2.0 * TEXT).last().map_or(0.0, |l| l.0 + l.1) + 2.0 * TEXT).clamp(110.0, h))
        }
        _ => (LEAST, 210.0),
    };
    ((inside.0.max(LEAST) + 2.0 * PAD).round(), (inside.1 + below).round())
}
/// Around a text.
const TEXT: f32 = 14.0;

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(p) = &st.peek else { return };
    let mut a = ui.p.area();
    let foot = a.cut_bottom(FOOT);
    self::foot(ui, p, foot.inset(PAD + 6.0, 0.0));
    let line = p.film.as_ref().map(|f| (f, a.cut_bottom(PLAY)));
    let a = rect(a.x + PAD, a.y + PAD, a.w - 2.0 * PAD, a.h - PAD);
    let radius = 18.0;
    match (&p.kind, &p.picture) {
        (PeekKind::Text(_), _) => {
            ui.p.fill(a, radius, c.card);
            let r = a.inset(TEXT, 2.0);
            let total = p.heights(r.w).last().map_or(0.0, |l| l.0 + l.1) + 2.0 * TEXT;
            ui.out.body = Some((r, total));
        }
        (PeekKind::Film, b) => {
            let (w, h) = natural(p).unwrap_or((16.0, 9.0));
            let k = (a.w / w).min(a.h / h).min(1.0);
            let r = a.center((w * k).round(), (h * k).round());
            if p.film.as_ref().is_some_and(|f| f.failed()) {
                if let Some(b) = b {
                    ui.p.image(b, r, radius, 0.35);
                }
                ui.empty(a, g::INFO, tr("Windows cannot play this file"), tr("The program that opens it may be able to"));
            } else {
                match b {
                    Some(b) => ui.p.image(b, r, radius, 1.0),
                    None => ui.p.fill(r, radius, vitral_core::color::Color::BLACK),
                }
                ui.out.film = Some((r, radius));
            }
        }
        (PeekKind::Picture(_) | PeekKind::Page { .. }, Some(b)) => {
            let k = (a.w * p.scale / b.w as f32).min(a.h * p.scale / b.h as f32).min(1.0) / p.scale;
            let r = a.center(b.w as f32 * k, b.h as f32 * k);
            ui.p.image(b, r, radius.min(r.h / 6.0), 1.0);
        }
        (PeekKind::Sound, Some(b)) => {
            let s = a.h - 20.0;
            let k = (s / b.w as f32).min(s / b.h as f32);
            ui.p.image(b, a.center(b.w as f32 * k, b.h as f32 * k), 20.0, 1.0);
        }
        (PeekKind::Sound, None) => {
            let r = a.center(150.0, 150.0);
            ui.p.fill(r, 24.0, c.track);
            ui.p.icon(g::MUSIC_NOTE, r, 62.0, c.dim);
        }
        (_, Some(b)) => ui.p.image_fit(b, a.center(a.w - 40.0, (a.h - 24.0).min(b.h as f32)), 1.0),
        (_, None) => ui.p.icon(if p.dir { g::FOLDER } else { g::FILE }, a, 76.0, c.faint),
    }
    if let Some((f, r)) = line {
        plays(ui, p, f, r.inset(PAD + 6.0, 0.0));
    }
}

fn plays(ui: &mut Ui, p: &Peek, f: &vitral_platform::viewer::Viewer, mut r: Rect) {
    if f.failed() {
        return;
    }
    let c = ui.c;
    let (glyph, label) = if p.playing { (g::PAUSE_ON, tr("Pause")) } else { (g::PLAY_ON, tr("Play")) };
    let b = r.cut_left(36.0).center(36.0, 36.0);
    ui.p.icon(glyph, b, 24.0, c.text);
    ui.spot(b, label, 18.0, Act::Peek(PeekDo::Play));
    let (glyph, label) = if p.muted { (g::VOLUME_OFF, tr("Unmute")) } else { (g::VOLUME_UP, tr("Mute")) };
    let b = r.cut_right(36.0).center(36.0, 36.0);
    ui.p.icon(glyph, b, 20.0, c.dim);
    ui.spot(b, label, 18.0, Act::Peek(PeekDo::Mute));
    let (all, now) = (f.length(), p.now());
    let w = if all >= 3600.0 { 58.0 } else { 44.0 };
    ui.center(&countdown(now as i64), r.cut_left(w), 11.5, 400, c.dim);
    ui.center(&countdown(all as i64), r.cut_right(w), 11.5, 400, c.dim);
    if all > 0.0 {
        let r = r.inset(4.0, 0.0).center(r.w - 8.0, 24.0);
        let v = (now / all).clamp(0.0, 1.0) as f32;
        let bar = r.center(r.w, 5.0);
        ui.p.fill(bar, 2.5, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(5.0), bar.h), 2.5, c.accent);
        ui.p.circle(bar.x + bar.w * v, bar.cy(), 6.0, c.accent);
        super::music::slider(ui, r, v, tr("Position"), Slide::Peek);
    }
}

fn foot(ui: &mut Ui, p: &Peek, mut r: Rect) {
    let c = ui.c;
    for (glyph, label, act) in [
        (g::CLOSE, tr("Close"), Act::Close),
        (g::FOLDER, tr("Show in folder"), Act::Reveal(p.path.clone())),
        (g::WINDOW, tr("Open"), Act::Url(p.path.clone())),
    ] {
        ui.icon_button(r.cut_right(36.0).center(34.0, 34.0), glyph, label, act).tip = Some(label.into());
    }
    if let PeekKind::Page { at, all } = p.kind {
        if all > 1 {
            r.cut_right(8.0);
            let turn = |by| Act::Peek(PeekDo::Page(by));
            let next = r.cut_right(32.0).center(32.0, 32.0);
            if at + 1 < all {
                ui.icon_button(next, g::RIGHT, tr("Next page"), turn(1));
            }
            let t = format!("{} / {all}", at + 1);
            ui.center(&t, r.cut_right(ui.p.measure(&t, 12.5, 600) + 8.0), 12.5, 600, c.dim);
            let back = r.cut_right(32.0).center(32.0, 32.0);
            if at > 0 {
                ui.icon_button(back, g::LEFT, tr("Previous page"), turn(-1));
            }
        }
    }
    r.cut_right(8.0);
    ui.text(&p.name, rect(r.x, r.y + 6.0, r.w, 20.0), 14.0, 600, c.text);
    ui.text(&about(p), rect(r.x, r.y + 26.0, r.w, 17.0), 11.5, 400, c.dim);
}
/// What kind of file, how big, how old.
fn about(p: &Peek) -> String {
    let mut v = vec![p.type_name.clone()];
    if let PeekKind::Picture((w, h)) = p.kind {
        v.push(format!("{w} × {h}"));
    }
    if let Some((w, h)) = p.film.as_ref().and_then(|f| f.size()) {
        v.push(format!("{w} × {h}"));
    }
    if let PeekKind::Page { all: all @ 1.., .. } = p.kind {
        v.push(plural(all as u64, "page", "pages", ["página", "páginas"]));
    }
    if !p.dir {
        // What is there is never nothing.
        v.push(bytes(if p.bytes > 0 { p.bytes.max(1024) } else { 0 }));
    }
    if p.changed > 0 {
        let d = Date::of(p.changed);
        let m = vitral_core::i18n::month(d.m);
        v.push(if vitral_core::i18n::french() { format!("{} {} {}", d.d, m.to_lowercase(), d.y) } else if vitral_core::i18n::spanish() { format!("{} de {} de {}", d.d, m.to_lowercase(), d.y) } else { format!("{m} {}, {}", d.d, d.y) });
    }
    if p.away {
        v.push(tr("Only in the cloud").into());
    }
    v.retain(|t| !t.is_empty());
    v.join(" · ")
}

/// A text, paragraph by paragraph: only what is in view gets drawn.
pub fn body(ui: &mut Ui) {
    let Some(p) = &ui.st.peek else { return };
    let PeekKind::Text(lines) = &p.kind else { return };
    let a = ui.p.area();
    for (t, (y, h)) in lines.iter().zip(p.heights(a.w).iter()) {
        ui.p.text(t, rect(a.x, TEXT + y, a.w, *h), TextStyle { size: LETTERS, weight: 400, align: Align::Left, color: ui.c.text, wrap: true });
    }
}
/// Where each paragraph is, from the top, and how tall.
pub fn measure(sh: &vitral_compose::painter::Shared, lines: &[String], w: f32) -> Vec<(f32, f32)> {
    let mut y = 0.0;
    let all = lines.iter().map(|t| {
        let h = if t.trim().is_empty() { 17.0 } else { sh.measure(t, LETTERS, 400, Some(w)).1 };
        let at = y;
        y += h;
        (at, h)
    });
    all.collect()
}

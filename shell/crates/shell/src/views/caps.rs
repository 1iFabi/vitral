//! The keys of a shortcut on the desktop: one piece of glass for each, which takes the accent while it is held.
use crate::ui::*;
use vitral_compose::painter::Shared;
use vitral_core::config::Combo;
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};
use vitral_platform::chord;

const SIDE: f32 = 64.0;
const GAP: f32 = 8.0;
/// Words, and single letters.
const WORD: f32 = 17.0;
const LETTER: f32 = 25.0;
/// Their middle is this far above the dock, on a low screen this share of it.
const RISE: f32 = 244.0;
const SHARE: f32 = 0.17;
const WINDOWS: u16 = 0x5B;

pub fn label(k: u16) -> String {
    match k {
        WINDOWS => "Windows".into(),
        0x08 => "⌫".into(),
        0x09 => "Tab".into(),
        0x0D => "↵".into(),
        0x10 => tr("Shift").into(),
        0x11 => "Ctrl".into(),
        0x12 => "Alt".into(),
        0x1B => "Esc".into(),
        0x20 => tr("Space").into(),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        _ => chord::name(k),
    }
}
/// A shortcut in words, with `and` between its keys.
pub fn combo(k: Combo, and: &str) -> String {
    let held = [(Combo::WIN, "Win"), (Combo::CTRL, "Ctrl"), (Combo::ALT, "Alt"), (Combo::SHIFT, tr("Shift"))];
    let mut all: Vec<String> = held.into_iter().filter(|h| k.has(h.0)).map(|h| h.1.into()).collect();
    all.push(label(k.key()));
    all.join(and)
}
/// One of the keys that are held with another.
pub fn held(m: u32) -> String {
    label(match m {
        Combo::WIN => WINDOWS,
        Combo::CTRL => 0x11,
        Combo::ALT => 0x12,
        _ => 0x10,
    })
}
fn single(s: &str) -> bool {
    s.chars().count() == 1
}

pub fn size(sh: &Shared, k: u16) -> (f32, f32) {
    let s = label(k);
    let w = if k == WINDOWS || single(&s) { SIDE } else { (sh.measure(&s, WORD, 600, None).0.ceil() + 36.0).max(SIDE) };
    (w, SIDE)
}
/// The keys side by side around a point.
pub fn row(sh: &Shared, keys: &[u16], cx: f32, cy: f32) -> Vec<Rect> {
    let wide: Vec<f32> = keys.iter().map(|k| size(sh, *k).0).collect();
    let all = wide.iter().sum::<f32>() + GAP * keys.len().saturating_sub(1) as f32;
    let mut x = (cx - all / 2.0).round();
    wide.into_iter()
        .map(|w| {
            let r = rect(x, (cy - SIDE / 2.0).round(), w, SIDE);
            x += w + GAP;
            r
        })
        .collect()
}
/// Above the dock, or where it would be.
pub fn place(sh: &Shared, keys: &[u16], dock: Option<Rect>, ctx: Ctx) -> Vec<Rect> {
    let (cx, y) = dock.map_or((ctx.w / 2.0, ctx.h - 64.0), |d| (d.cx(), d.y));
    row(sh, keys, cx, y - RISE.min(ctx.h * SHARE))
}

pub fn draw(ui: &mut Ui, k: u16, held: bool) {
    let a = ui.p.area();
    if held {
        ui.p.fill(a, 18.0, ui.c.accent.alpha(0.42));
    }
    if k == WINDOWS {
        let m = a.center(22.0, 22.0);
        for (x, y) in [(0.0, 0.0), (11.6, 0.0), (0.0, 11.6), (11.6, 11.6)] {
            ui.p.fill(rect(m.x + x, m.y + y, 10.4, 10.4), 1.0, ui.c.text);
        }
        return;
    }
    let s = label(k);
    ui.center(&s, a, if single(&s) { LETTER } else { WORD }, 600, ui.c.text);
}

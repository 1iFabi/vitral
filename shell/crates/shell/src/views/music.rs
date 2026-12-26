//! The song on the desktop: its cover with the words, and everything to play it with.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{Color, Palette};
use smooth_core::i18n::tr;
use smooth_core::date::countdown;
use smooth_core::{lyrics, rect, Rect};
use smooth_platform::media::Cmd;
use std::rc::Rc;

/// As it was drawn, for a screen 1350 high. Everything keeps its proportions on others.
const W: f32 = 288.0;
pub const H: f32 = 471.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    let k = ctx.h / 1350.0;
    ((W * k).round(), (H * k).round())
}
/// Where it is; on the right until somebody moves it.
pub fn place(at: Option<[f32; 2]>, ctx: Ctx) -> Rect {
    let (w, h) = size(ctx);
    let (free_x, free_y) = ((ctx.w - w).max(0.0), (ctx.h - h).max(0.0));
    let k = ctx.h / 1080.0;
    let (x, y) = at.map_or((free_x - 84.0 * k, 501.0 * k), |[x, y]| (free_x * x, free_y * y));
    rect(x.clamp(0.0, free_x).round(), y.clamp(0.0, free_y).round(), w, h)
}
/// The other way round, to remember it.
pub fn share(r: Rect, ctx: Ctx) -> [f32; 2] {
    [r.x / (ctx.w - r.w).max(1.0), r.y / (ctx.h - r.h).max(1.0)]
}
/// On its way to `x`,`y`: always on whole pixels, or it would be a pixel larger here and there and be painted again.
pub fn carried(r: Rect, (x, y): (f32, f32), ctx: Ctx, k: f32) -> Rect {
    let r = crate::surface::px(r, k);
    let at = |v: f32, size: f32, all: f32| (v * k).round().min((all * k).floor() - size).max(0.0) / k;
    rect(at(x, r.w, ctx.w), at(y, r.h, ctx.h), r.w / k, r.h / k)
}

/// How early a line comes, so that it can be read when it is sung.
pub const EARLY: f64 = 0.2;

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let track = st.track.as_ref();
    let k = ui.p.area().h / H;
    let mut a = ui.p.area().inset(18.0 * k, 18.0 * k);

    // From the bottom up; the cover takes what is left.
    let mut volume = a.cut_bottom(30.0 * k);
    a.cut_bottom(6.0 * k);
    let keys = a.cut_bottom(52.0 * k);
    a.cut_bottom(4.0 * k);
    let mut times = a.cut_bottom(14.0 * k).inset(8.0 * k, 0.0);
    a.cut_bottom(2.0 * k);
    let line = a.cut_bottom(22.0 * k);
    a.cut_bottom(8.0 * k);
    let artist = a.cut_bottom(17.0 * k);
    let title = a.cut_bottom(21.0 * k);
    a.cut_bottom(12.0 * k);
    cover(ui, a, k);

    let (first, second) = match track {
        Some(t) => (if t.title.is_empty() { tr("Unknown track") } else { &t.title }, t.artist.as_str()),
        None => (tr("Nothing playing"), tr("Play something and it shows up here")),
    };
    ui.text(first, title, 16.0 * k, 600, c.text);
    ui.text(second, artist, 13.0 * k, 400, c.dim);

    let (now, all) = track.map_or((0.0, 0.0), |t| (t.now(), t.duration));
    let v = if all > 0.0 { (now / all) as f32 } else { 0.0 };
    wave(ui, line, k, v, track.is_some_and(|t| t.playing));
    if track.is_some_and(|t| t.can_seek) && all > 0.0 {
        slider(ui, line.inset(8.0 * k, 0.0), v, tr("Position"), Slide::Seek);
    }
    if all > 0.0 {
        let half = times.w / 2.0;
        ui.text(&countdown(now as i64), times.cut_left(half), 11.0 * k, 400, c.dim);
        ui.right(&countdown(all as i64), times, 11.0 * k, 400, c.dim);
    }

    // Previous, play, next.
    let row = keys.center(164.0 * k, 52.0 * k);
    let button = |x: f32| rect(row.x + x * k, row.cy() - 20.0 * k, 40.0 * k, 40.0 * k);
    for (r, glyph, label, on, cmd) in [
        (button(0.0), g::SKIP_PREVIOUS, tr("Previous"), track.is_some_and(|t| t.can_prev), Cmd::Prev),
        (button(124.0), g::SKIP_NEXT, tr("Next"), track.is_some_and(|t| t.can_next), Cmd::Next),
    ] {
        ui.p.icon(glyph, r, 24.0 * k, if on { c.text } else { c.text.alpha(0.35) });
        if on {
            ui.spot(r, label, r.h / 2.0, Act::Media(cmd));
        }
    }
    let play = rect(row.x + 48.0 * k, row.y, 68.0 * k, 52.0 * k);
    let (glyph, label) = if track.is_some_and(|t| t.playing) { (g::PAUSE_ON, tr("Pause")) } else { (g::PLAY_ON, tr("Play")) };
    let faint = if track.is_some() { 1.0 } else { 0.4 };
    ui.p.fill(play, 26.0 * k, c.accent.alpha(faint));
    ui.p.icon(glyph, play, 26.0 * k, c.on_accent.alpha(faint));
    if track.is_some() {
        ui.spot(play, label, 26.0 * k, Act::Media(Cmd::Toggle));
    }

    // The volume, and what is optional.
    volume = volume.inset(2.0 * k, 0.0);
    let mute = volume.cut_left(30.0 * k);
    let silent = st.sound.muted || st.sound.volume <= 0.0;
    ui.p.icon(if silent { g::VOLUME_OFF } else { g::VOLUME_UP }, mute, 20.0 * k, c.text);
    ui.spot(mute, tr("Mute"), 15.0 * k, Act::Mute).role = Role::Toggle(st.sound.muted);
    volume.cut_right(4.0 * k);
    let options: [(char, &str, bool, Rc<dyn Fn(&mut smooth_core::config::Config)>); 2] = [
        (g::LYRICS, tr("Live lyrics"), st.cfg.widgets.lyrics, Rc::new(|c| c.widgets.lyrics ^= true)),
        (g::PALETTE, tr("Colours of the cover"), st.cfg.look.album_colour, Rc::new(|c| c.look.album_colour ^= true)),
    ];
    for (glyph, label, on, set) in options {
        let r = volume.cut_right(26.0 * k).center(26.0 * k, 26.0 * k);
        ui.p.icon(glyph, r, 18.0 * k, if on { c.accent } else { c.text.alpha(0.45) });
        let s = ui.spot(r, label, 13.0 * k, Act::Set(set));
        s.role = Role::Toggle(on);
        s.tip = Some(label.into());
        volume.cut_right(4.0 * k);
    }
    let bar = volume.inset(6.0 * k, 0.0);
    let v = if st.sound.muted { 0.0 } else { st.sound.volume.clamp(0.0, 1.0) };
    let x = bar.x + bar.w * v;
    ui.p.fill(rect(bar.x, bar.cy() - 4.0 * k, bar.w, 8.0 * k), 4.0 * k, c.text.alpha(0.16));
    ui.p.fill(rect(bar.x, bar.cy() - 4.0 * k, (x - bar.x).max(0.0), 8.0 * k), 4.0 * k, c.accent);
    ui.p.fill(rect(x - 2.5 * k, bar.cy() - 10.0 * k, 5.0 * k, 20.0 * k), 2.5 * k, c.accent);
    slider(ui, bar, v, tr("Volume"), Slide::Volume);
}

/// Not higher than what counts as a thin one, or its ends would be somewhere else.
pub(super) fn slider(ui: &mut Ui, r: Rect, v: f32, label: &str, slide: Slide) {
    let s = ui.spot(r.center(r.w, r.h.min(24.0)), label, 0.0, Act::Slide(slide));
    s.role = Role::Slider;
    s.glow = None;
    s.value = v;
}

fn cover(ui: &mut Ui, a: Rect, k: f32) {
    let (st, c) = (ui.st, ui.c);
    let round = 24.0 * k;
    ui.p.fill(a, round, c.text.alpha(0.08));
    match &st.cover {
        Some(b) if st.track.is_some() => ui.p.image(&b.1, a, round, 1.0),
        _ => ui.p.icon(g::MUSIC_NOTE, a, 84.0 * k, c.text.alpha(0.5)),
    }
    let Some(t) = st.track.as_ref().filter(|_| st.cfg.widgets.lyrics && !st.lyrics.is_empty()) else { return };
    let i = lyrics::at(&st.lyrics, t.now() + EARLY);
    let next = i.map_or(0, |i| i + 1);
    let words = i.map(|i| st.lyrics[i].words.as_str()).filter(|w| !w.is_empty()).unwrap_or("♪");
    let after = st.lyrics.get(next).map_or("", |l| l.words.as_str());
    // Wrapped, and not more than what leaves some of the cover.
    let w = a.w - 32.0 * k;
    let tall = |s: &str, size: f32, weight, lines: f32| ui.p.height(s, size, weight, w).min(size * 1.35 * lines);
    let (one, two) = (tall(words, 16.0 * k, 700, 3.0), if after.is_empty() { 0.0 } else { tall(after, 13.0 * k, 400, 2.0) });
    let shade = (44.0 + 4.0 + 14.0) * k + one + two;
    // Round below, like the cover; above it is nothing yet.
    let dark = |v: f32| Color::BLACK.alpha(v);
    let from = 1.0 - (shade / a.h).min(1.0);
    ui.p.fill_gradient(a, round, &[(0.0, dark(0.0)), (from, dark(0.0)), (from + (1.0 - from) * 0.55, dark(0.8)), (1.0, dark(0.8))], false);
    let para = |ui: &mut Ui, s: &str, r: Rect, size: f32, weight, col| {
        ui.p.clip(r);
        ui.p.text(s, rect(r.x, r.y, r.w, ui.p.height(s, size, weight, r.w)), smooth_compose::painter::TextStyle { wrap: true, ..Ui::style(size, weight, col, smooth_compose::painter::Align::Left) });
        ui.p.unclip();
    };
    let mut r = rect(a.x + 16.0 * k, a.bottom() - 14.0 * k - two - 4.0 * k - one, w, one);
    para(ui, words, r, 16.0 * k, 700, Color::WHITE);
    r = rect(r.x, r.bottom() + 4.0 * k, w, two);
    if two > 0.0 {
        para(ui, after, r, 13.0 * k, 400, Color::WHITE.alpha(0.6));
    }
}

/// What has been played as a wave that dies out at both ends, and a flat rail after it.
pub(super) fn wave(ui: &Ui, r: Rect, k: f32, v: f32, playing: bool) {
    let c: Palette = ui.c;
    let soft = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (inset, long, high) = (8.0 * k, 26.0 * k, if playing { 3.5 * k } else { 0.0 });
    let left = r.x + inset;
    let at = left + (r.w - inset * 2.0) * v;
    let end = at - 8.0 * k;
    if end - left > 4.0 * k {
        let n = ((end - left) / (2.0 * k)).ceil() as usize + 1;
        let step = (end - left) / (n - 1) as f32;
        let box_h = 10.0 * k;
        let points: Vec<f32> = (0..n)
            .map(|i| {
                let x = i as f32 * step;
                0.5 + (x / long * std::f32::consts::TAU).sin() * high / box_h * soft(x / (long * 1.4)).min(soft((end - left - x) / (long * 1.4)))
            })
            .collect();
        ui.p.chart(rect(left, r.cy() - box_h / 2.0, end - left, box_h), &points, 4.0 * k, c.accent, false);
    }
    let (from, to) = (at + 8.0 * k, r.right() - inset - 8.0 * k);
    if to - from > 4.0 * k {
        ui.p.fill(rect(from, r.cy() - 2.0 * k, to - from, 4.0 * k), 2.0 * k, c.text.alpha(0.16));
    }
    if v <= 0.97 {
        ui.p.circle(r.right() - inset - 2.0 * k, r.cy(), 2.0 * k, c.accent.alpha(0.55));
    }
    ui.p.fill(rect(at - 2.0 * k, r.cy() - 7.0 * k, 4.0 * k, 14.0 * k), 2.0 * k, c.accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_stays_where_it_was_put() {
        let ctx = Ctx { apps: 0, monitor: 0, w: 2560.0, h: 1440.0 };
        let r = place(None, ctx);
        assert_eq!((r.right(), r.y), (2448.0, 668.0));
        let moved = rect(100.0, 200.0, r.w, r.h);
        assert_eq!(place(Some(share(moved, ctx)), ctx), moved);
        // Carried around it keeps its size to the pixel, and stays on the screen.
        for k in [1.0, 1.25, 1.5, 1.14 * 1.25] {
            let ctx = Ctx { w: 1920.0 / k, h: 1080.0 / k, ..ctx };
            let mut r = place(None, ctx);
            let size = crate::surface::px(r, k);
            for i in 0..500 {
                r = carried(r, (i as f32 * 3.7 - 40.0, i as f32 * 2.3 - 40.0), ctx, k);
                let p = crate::surface::px(r, k);
                assert_eq!((p.w, p.h), (size.w, size.h));
                assert!(p.x >= 0.0 && p.y >= 0.0 && p.right() <= 1920.0 && p.bottom() <= 1080.0);
            }
        }
        // Also on a screen it does not fit as it was: never outside.
        let small = Ctx { w: 800.0, h: 600.0, ..ctx };
        let r = place(Some([1.0, 1.0]), small);
        assert!((r.right(), r.bottom()) == (800.0, 600.0));
    }
}

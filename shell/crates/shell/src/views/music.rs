//! The song on the desktop: its cover with the words, and everything to play it with.
use crate::state::*;
use crate::ui::*;
use vitral_compose::ink::{self, Ink};
use vitral_core::color::{Color, Palette};
use vitral_core::config::Player;
use vitral_core::i18n::tr;
use vitral_core::date::countdown;
use vitral_core::{lyrics, rect, Rect};
use vitral_platform::media::Cmd;
use std::rc::Rc;
use std::time::Duration;

/// The classic one as it was drawn, for a screen 1350 high. Everything keeps its proportions on others.
const W: f32 = 288.0;
const H: f32 = 471.0;
/// The liquid one.
const CARD: (f32, f32) = (324.0, 462.0);
/// Its buttons stand around the middle of the card, the outer ones as far from it on both sides.
const MIDDLE: f32 = CARD.0 / 2.0;
const SIDE: f32 = 129.0;

pub fn size(p: Player, ctx: Ctx) -> (f32, f32) {
    let k = ctx.h / 1350.0;
    let (w, h) = if p == Player::Classic { (W, H) } else { CARD };
    ((w * k).round(), (h * k).round())
}
/// Which of the two it is shows in how broad it is, so that whoever only has its glass knows as well.
pub fn radius(r: Rect) -> f32 {
    if r.w / r.h < (W / H + CARD.0 / CARD.1) / 2.0 { 28.0 * r.h / H } else { 44.0 * r.h / CARD.1 }
}
/// Where it is; on the right until somebody moves it.
pub fn place(p: Player, at: Option<[f32; 2]>, ctx: Ctx) -> Rect {
    let (w, h) = size(p, ctx);
    let (free_x, free_y) = ((ctx.w - w).max(0.0), (ctx.h - h).max(0.0));
    let k = ctx.h / 1080.0;
    let (x, y) = at.map_or((free_x - 84.0 * k, 501.0 * k), |[x, y]| (free_x * x, free_y * y));
    rect(x.clamp(0.0, free_x).round(), y.clamp(0.0, free_y).round(), w, h)
}
/// The screen it is on.
pub fn screen(st: &State) -> isize {
    st.displays.iter().find(|n| n.0 == st.cfg.widgets.screen).map_or(st.main, |n| n.1)
}
/// The other way round, to remember it.
pub fn share(r: Rect, ctx: Ctx) -> [f32; 2] {
    [r.x / (ctx.w - r.w).max(1.0), r.y / (ctx.h - r.h).max(1.0)].map(|v| v.clamp(0.0, 1.0))
}
/// Carried by the pointer at `x`,`y`, which has hold of it at `grip`, a share of its size: that differs from screen to
/// screen. Always on whole pixels, or it would be a pixel larger here and there and be painted again.
pub fn carried(p: Player, (x, y): (f32, f32), grip: (f32, f32), ctx: Ctx, k: f32) -> Rect {
    let s = size(p, ctx);
    let (w, h) = ((s.0 * k).round(), (s.1 * k).round());
    rect((x * k - grip.0 * w).round() / k, (y * k - grip.1 * h).round() / k, w / k, h / k)
}

/// How early a line comes, so that it can be read when it is sung.
pub const EARLY: f64 = 0.2;

/// What is playing, in two lines.
fn names(track: Option<&vitral_platform::media::Track>) -> (&str, &str) {
    match track {
        Some(t) => (if t.title.is_empty() { tr("Unknown track") } else { &t.title }, t.artist.as_str()),
        None => (tr("Nothing playing"), tr("Play something and it shows up here")),
    }
}

pub fn draw(ui: &mut Ui) {
    match ui.st.cfg.widgets.player {
        Player::Liquid => liquid(ui),
        Player::Classic => classic(ui),
    }
}

/// The cover, and under it the title, which fills as the song goes on. With the lyrics, the line that is sung
/// takes the place of the cover, in the same letters.
fn liquid(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let track = st.track.as_ref();
    let k = ui.p.area().h / CARD.1;
    let at = |x: f32, y: f32, w: f32, h: f32| rect(x * k, y * k, w * k, h * k);
    let round = |x: f32, r: f32| at(x - r, 428.0 - r, r * 2.0, r * 2.0);
    let on = st.cfg.widgets.lyrics;
    let top = at(14.0, 14.0, 296.0, 296.0);
    match track.filter(|_| on && !st.lyrics.is_empty()) {
        Some(t) => words(ui, top, k, t),
        None => picture(ui, top, k, 32.0 * k),
    }

    let (now, all) = track.map_or((0.0, 0.0), |t| (t.now(), t.duration));
    // Something without an end, like a radio, is always full.
    let v = if all > 0.0 { (now / all) as f32 } else { track.is_some() as u8 as f32 };
    // The volume grows out of its button, over the names, and goes back into it.
    let speaker = round(MIDDLE + SIDE, 17.0);
    // The time stands over the button that stops it, and the singer has what is left beside it.
    let time = (all > 0.0).then(|| tr("{} of {}").replacen("{}", &countdown(now as i64), 1).replacen("{}", &countdown(all as i64), 1));
    let line = at(24.0, 381.0, 276.0, 19.0);
    let taken = time.as_ref().map_or(0.0, |t| ui.p.measure(t, 12.5 * k, 600));
    if st.mixer {
        let strip = at(14.0, 332.0, 296.0, 44.0);
        ui.plate("volume", strip, strip.h / 2.0, 0.0, c.text.alpha(0.18));
        volume(ui, strip, k);
    } else {
        ui.plate("volume", speaker.center(0.0, 0.0), 0.0, 0.0, c.text.alpha(0.18));
        let (first, second) = names(track);
        let title = letters(ui, "title", first, at(24.0, 318.0, 276.0, 62.0), (28.0 * k, 17.0 * k));
        let rows = title.rows(|l| ui.p.measure(l, title.size, ink::WEIGHT));
        fill(ui, title, v, None);
        if track.is_some_and(|t| t.can_seek) && all > 0.0 {
            let (sum, mut before) = (rows.iter().map(|r| r.w).sum::<f32>().max(1.0), 0.0);
            let share = |x: f32| (x / sum * 1000.0).round() as u16;
            for r in rows {
                let part = Slide::Part(share(before), share(before + r.w));
                let here = ((v * sum - before) / r.w.max(1.0)).clamp(0.0, 1.0);
                before += r.w;
                slider(ui, r, here, tr("Position"), part);
            }
        }
        // The lyrics were asked for and there are none: whoever pressed the button has to know why nothing came.
        let none = track.filter(|_| on && st.lyrics.is_empty()).map(|t| match () {
            _ if st.asking => tr("Looking for the lyrics…"),
            _ if !lyrics::sings(&t.app) => tr("No lyrics for the browser"),
            _ => tr("No lyrics for this song"),
        });
        if let Some(n) = none {
            let w = ui.p.measure(n, 12.5 * k, 600) + 24.0 * k;
            let r = rect(top.cx() - w / 2.0, top.bottom() - 40.0 * k, w, 28.0 * k);
            ui.p.fill(r, r.h / 2.0, Color::BLACK.alpha(0.6));
            ui.center(n, r, 12.5 * k, 600, Color::WHITE);
        }
        let w = if time.is_some() { (line.w - taken) / 2.0 - 10.0 * k } else { line.w };
        ui.text(second, rect(line.x, line.y, w, line.h), 13.5 * k, 500, c.dim);
    }
    if let Some(t) = time {
        ui.center(&t, line, 12.5 * k, 600, c.text);
    }

    for (x, glyph, label, on, cmd) in [
        (MIDDLE - 50.0, g::PLAYER_PREVIOUS, tr("Previous"), track.is_some_and(|t| t.can_prev), Cmd::Prev),
        (MIDDLE + 50.0, g::PLAYER_NEXT, tr("Next"), track.is_some_and(|t| t.can_next), Cmd::Next),
    ] {
        let r = round(x, 17.0);
        ui.p.icon(glyph, r, 23.0 * k, if on { c.text } else { c.text.alpha(0.35) });
        if on {
            ui.spot(r, label, r.h / 2.0, Act::Media(cmd));
        }
    }
    let play = round(MIDDLE, 22.0);
    let (glyph, label) = if track.is_some_and(|t| t.playing) { (g::PLAYER_PAUSE, tr("Pause")) } else { (g::PLAYER_PLAY, tr("Play")) };
    ui.p.icon(glyph, play, 34.0 * k, c.text.alpha(if track.is_some() { 1.0 } else { 0.4 }));
    if track.is_some() {
        ui.spot(play, label, play.h / 2.0, Act::Media(Cmd::Toggle));
    }
    let key = round(MIDDLE - SIDE, 17.0);
    if on {
        ui.p.fill(key, key.h / 2.0, c.text.alpha(0.92));
    }
    ui.p.icon(g::PLAYER_LYRICS, key, 19.0 * k, if on { c.solid } else { c.text });
    let s = ui.spot(key, tr("Live lyrics"), key.h / 2.0, Act::Set(Rc::new(|c| c.widgets.lyrics ^= true)));
    (s.role, s.tip) = (Role::Toggle(on), Some(tr("Live lyrics").into()));
    ui.p.icon(if silent(st) { g::PLAYER_MUTED } else { g::PLAYER_VOLUME }, speaker, 20.0 * k, if st.mixer { c.accent } else { c.text });
    let s = ui.spot(speaker, tr("Volume"), speaker.h / 2.0, Act::Mixer);
    (s.role, s.tip) = (Role::Toggle(st.mixer), Some(tr("Volume").into()));
}
/// `text` in letters of the colour of the island, as large as they fit.
fn letters(ui: &Ui, key: &'static str, text: &str, r: Rect, sizes: (f32, f32)) -> Ink {
    let (size, lines) = ink::fit(text, (r.w, r.h), sizes, |s, size| ui.p.measure(s, size, ink::WEIGHT));
    Ink { key, r, size, lines, color: ui.c.text.mix(ui.c.accent, 0.4) }
}
fn fill(ui: &mut Ui, ink: Ink, done: f32, left: Option<Duration>) {
    if ui.flat {
        ink.draw(&mut ui.p, done);
    }
    ui.out.inks.push((ink, done, left));
}
/// The line that is sung fills with colour, and the next one waits under it.
fn words(ui: &mut Ui, a: Rect, k: f32, t: &vitral_platform::media::Track) {
    let (st, c) = (ui.st, ui.c);
    let now = t.now() + EARLY;
    let i = lyrics::at(&st.lyrics, now);
    let mut r = a.inset(10.0 * k, 10.0 * k);
    let after = st.lyrics.get(i.map_or(0, |i| i + 1)).map_or("", |l| l.words.as_str());
    let below = r.cut_bottom(48.0 * k);
    match i.filter(|i| !st.lyrics[*i].words.is_empty()) {
        Some(i) => {
            let (done, left) = lyrics::sung(&st.lyrics, i, now);
            let ink = letters(ui, "words", &st.lyrics[i].words, r, (28.0 * k, 17.0 * k));
            // Only what is really being sung moves by itself.
            let left = (t.playing && left > 0.0 && st.look.animations).then(|| Duration::from_secs_f32(left));
            fill(ui, ink, done, left);
        }
        // Nobody sings: the bars of the island, dancing in the middle.
        None => ui.out.wave = Some((a.center(96.0 * k, 72.0 * k), c.text.mix(c.accent, 0.4))),
    }
    if !after.is_empty() {
        let (size, lines) = ink::fit(after, (below.w, below.h), (17.0 * k, 13.0 * k), |s, size| ui.p.measure(s, size, 600));
        for (n, l) in lines.iter().enumerate() {
            ui.text(l, rect(below.x, below.y + n as f32 * size * 1.3, below.w, size * 1.3), size, 600, c.dim);
        }
    }
}
fn silent(st: &State) -> bool {
    st.sound.muted || st.sound.volume <= 0.0
}

/// Mute, less, how loud it is, more. All of it large enough to be hit.
fn volume(ui: &mut Ui, mut a: Rect, k: f32) {
    let (st, c) = (ui.st, ui.c);
    a = a.inset(4.0 * k, 0.0);
    let v = if st.sound.muted { 0.0 } else { st.sound.volume.clamp(0.0, 1.0) };
    let key = |r: Rect| r.center(30.0 * k, 30.0 * k);
    let (mute, less) = (key(a.cut_left(32.0 * k)), key(a.cut_left(32.0 * k)));
    let much = a.cut_right(46.0 * k);
    let more = key(a.cut_right(32.0 * k));
    ui.p.icon(if silent(st) { g::PLAYER_MUTED } else { g::PLAYER_VOLUME }, mute, 18.0 * k, c.text);
    ui.spot(mute, tr("Mute"), mute.h / 2.0, Act::Mute).role = Role::Toggle(st.sound.muted);
    for (r, sign, label, by) in [(less, "−", tr("Quieter"), -5), (more, "+", tr("Louder"), 5)] {
        ui.center(sign, r, 20.0 * k, 600, c.text);
        ui.spot(r, label, r.h / 2.0, Act::Louder(by));
    }
    ui.center(&format!("{} %", (v * 100.0).round()), much, 12.5 * k, 600, c.text);
    let bar = a.inset(10.0 * k, 0.0);
    let x = bar.x + bar.w * v;
    ui.p.fill(bar.center(bar.w, 8.0 * k), 4.0 * k, c.text.alpha(0.20));
    ui.p.fill(rect(bar.x, bar.cy() - 4.0 * k, x - bar.x, 8.0 * k), 4.0 * k, c.accent);
    ui.p.circle(x, bar.cy(), 8.0 * k, c.text);
    slider(ui, bar, v, tr("Volume"), Slide::Volume);
}

fn classic(ui: &mut Ui) {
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

    let (first, second) = names(track);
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
    ui.p.icon(if silent(st) { g::VOLUME_OFF } else { g::VOLUME_UP }, mute, 20.0 * k, c.text);
    ui.spot(mute, tr("Mute"), 15.0 * k, Act::Mute).role = Role::Toggle(st.sound.muted);
    volume.cut_right(4.0 * k);
    let on = st.cfg.widgets.lyrics;
    let r = volume.cut_right(26.0 * k).center(26.0 * k, 26.0 * k);
    ui.p.icon(g::LYRICS, r, 18.0 * k, if on { c.accent } else { c.text.alpha(0.45) });
    let s = ui.spot(r, tr("Live lyrics"), 13.0 * k, Act::Set(Rc::new(|c| c.widgets.lyrics ^= true)));
    s.role = Role::Toggle(on);
    s.tip = Some(tr("Live lyrics").into());
    volume.cut_right(4.0 * k);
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

fn picture(ui: &mut Ui, a: Rect, k: f32, round: f32) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(a, round, c.text.alpha(0.08));
    match &st.cover {
        Some(b) if st.track.is_some() => ui.p.image(&b.1, a, round, 1.0),
        _ => ui.p.icon(g::MUSIC_NOTE, a, 84.0 * k, c.text.alpha(0.5)),
    }
}
/// With the words over it.
fn cover(ui: &mut Ui, a: Rect, k: f32) {
    let st = ui.st;
    let round = 24.0 * k;
    picture(ui, a, k, round);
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
        ui.p.text(s, rect(r.x, r.y, r.w, ui.p.height(s, size, weight, r.w)), vitral_compose::painter::TextStyle { wrap: true, ..Ui::style(size, weight, col, vitral_compose::painter::Align::Left) });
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
    fn each_has_its_own_corners() {
        for h in 480..2400 {
            let ctx = Ctx { apps: 0, monitor: 0, w: 3840.0, h: h as f32 };
            for (p, share) in [(Player::Liquid, 44.0 / 462.0), (Player::Classic, 28.0 / 471.0)] {
                let r = place(p, None, ctx);
                assert!((radius(r) / r.h - share).abs() < 1e-4, "{p:?} {h}");
            }
        }
    }
    #[test]
    fn it_stays_where_it_was_put() {
        let ctx = Ctx { apps: 0, monitor: 0, w: 2560.0, h: 1440.0 };
        for p in [Player::Liquid, Player::Classic] {
            let r = place(p, None, ctx);
            assert_eq!((r.right(), r.y), (2448.0, 668.0));
            let moved = rect(100.0, 200.0, r.w, r.h);
            assert_eq!(place(p, Some(share(moved, ctx)), ctx), moved);
        }
        // Carried around, over the edges too, it keeps its size to the pixel, and it is put down on the screen.
        for k in [1.0, 1.25, 1.5, 1.14 * 1.25] {
            let ctx = Ctx { w: 1920.0 / k, h: 1080.0 / k, ..ctx };
            let s = size(Player::Liquid, ctx);
            for i in 0..500 {
                let r = carried(Player::Liquid, (i as f32 * 3.7 - 40.0, i as f32 * 2.3 - 40.0), (0.4, 0.3), ctx, k);
                let p = crate::surface::px(r, k);
                assert_eq!((p.w, p.h), ((s.0 * k).round(), (s.1 * k).round()));
                let p = crate::surface::px(place(Player::Liquid, Some(share(r, ctx)), ctx), k);
                assert!(p.x >= 0.0 && p.y >= 0.0 && p.right() <= 1920.0 && p.bottom() <= 1080.0);
            }
        }
        // Also on a screen it does not fit as it was: never outside.
        let small = Ctx { w: 800.0, h: 600.0, ..ctx };
        let r = place(Player::Liquid, Some([1.0, 1.0]), small);
        assert!((r.right(), r.bottom()) == (800.0, 600.0));
    }
}

//! What opens from the music on the bar: the song, its words, everything that plays, and what was heard.
use crate::state::*;
use crate::ui::*;
use smooth_core::date::countdown;
use smooth_core::i18n::tr;
use smooth_core::{lyrics, rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use std::rc::Rc;

const W: f32 = 456.0;
const PAD: f32 = 18.0;
const LIST: f32 = 252.0;
const COVER: f32 = 116.0;
const OTHER: f32 = 60.0;
const HEAD: f32 = 32.0;
const DEVICE: f32 = 42.0;
const HEARD: f32 = 50.0;
const FOOT: f32 = 48.0;

/// Everything else that plays.
fn others(st: &State) -> Vec<&Player> {
    let mut current = st.track.as_ref().map(|t| t.app.as_str());
    // Of two sessions of the current app only one is the current one.
    st.players.iter().filter(|p| !p.title.is_empty() && !(current == Some(p.app.as_str()) && current.take().is_some())).collect()
}

/// As many of them as are always in sight. shortcut: more than four at once are only in the list of sounds.
const AT_ONCE: usize = 4;
fn others_height(st: &State) -> f32 {
    match others(st).len().min(AT_ONCE) {
        0 => 0.0,
        n => HEAD + n as f32 * OTHER + 6.0,
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = others_height(st) + PAD * 2.0 + COVER + 8.0 + 22.0 + 16.0 + 12.0 + 36.0 + 10.0 + LIST + 12.0 + 38.0;
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    top(ui, a.cut_top(COVER));
    a.cut_top(8.0);
    seek(ui, a.cut_top(38.0));
    a.cut_top(12.0);
    also(ui, a.cut_top(others_height(st)));
    let tabs = [(tr("Next up"), SongTab::Next), (tr("Lyrics"), SongTab::Words), (tr("Mixer"), SongTab::Mix), (tr("Heard"), SongTab::Heard)];
    ui.segments(a.cut_top(36.0), &tabs.map(|(name, t)| (name.to_string(), st.song_tab == t, Act::SongTab(t))));
    a.cut_top(10.0);

    let mut foot = a.cut_bottom(38.0);
    a.cut_bottom(12.0);
    let mut switch = |glyph, label: &str, on: bool, act: Act| {
        let r = foot.cut_right(38.0);
        ui.p.icon(glyph, r, 19.0, if on { c.accent } else { c.dim });
        let s = ui.spot(r, label, 19.0, act);
        s.role = Role::Toggle(on);
        s.tip = Some(label.into());
        foot.cut_right(2.0);
    };
    let asleep = match &st.sleep {
        None => tr("Stop the music later").to_string(),
        Some(Sleep::Song(_)) => tr("Stops after this song").to_string(),
        Some(Sleep::At(t)) => format!("{} {} min", tr("Stops in"), t.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60)),
    };
    switch(g::BEDTIME, &asleep, st.sleep.is_some(), Act::Open(What::Menu(Menu::Sleep)));
    if let Some(t) = &st.track {
        let name = if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) };
        let r = foot.cut_right(38.0);
        ui.icon_button(r, g::COPY, tr("Copy the name of the song"), Act::Copy(name)).tip = Some(tr("Copy the name of the song").into());
        foot.cut_right(8.0);
    }
    let level = if st.sound.muted { 0.0 } else { st.sound.volume };
    ui.slider(foot, level, Some(super::bar::volume_glyph(st)), tr("Volume"), Slide::Volume);

    let tall = match st.song_tab {
        SongTab::Next => {
            let q = &st.spotify;
            let sorry = match (&q.queue, q.trouble) {
                _ if !st.spotify_plays() => (tr("Only for music from Spotify"), ""),
                _ if !q.linked => {
                    ui.empty(a, g::MUSIC_NOTE, tr("Next up"), tr("Spotify has to be connected once to say what comes next"));
                    ui.button(rect(a.cx() - 80.0, a.bottom() - 40.0, 160.0, 34.0), None, tr("Connect Spotify"), Kind::Normal, Act::Open(What::Settings(Page::Music)));
                    return;
                }
                (_, Some(t)) => (super::settings::trouble(t), ""),
                (None, None) => (tr("Looking…"), ""),
                (Some(v), None) if v.is_empty() => (tr("Nothing comes after this"), ""),
                (Some(v), None) => {
                    ui.out.body = Some((a, v.len() as f32 * HEARD));
                    return;
                }
            };
            return ui.empty(a, g::MUSIC_NOTE, sorry.0, sorry.1);
        }
        SongTab::Words => {
            let r = a.cut_top(40.0);
            ui.text(tr("Lyrics in the island"), r.inset(12.0, 0.0), 13.5, 600, c.text);
            ui.toggle(r, 12.0, 12.0, st.cfg.widgets.island, tr("Lyrics in the island"), Act::Set(Rc::new(|c| c.widgets.island ^= true)));
            a.cut_top(6.0);
            if st.lyrics.is_empty() {
                let (title, sub) = no_words(st);
                ui.empty(a, g::LYRICS, title, sub);
                if !wanted(st) {
                    ui.button(rect(a.cx() - 80.0, a.bottom() - 40.0, 160.0, 34.0), None, tr("Show the lyrics"), Kind::Normal, Act::Set(Rc::new(|c| c.widgets.words = true)));
                }
                return;
            }
            lines(ui, a.w).last().map_or(0.0, |l| l.0 + l.1) + a.h * 0.45
        }
        SongTab::Mix => {
            let row = |n: usize, h: f32| if n > 0 { HEAD + n as f32 * h } else { 0.0 };
            HEAD + super::quick::session_height(st) + row(st.sound.devices.len(), DEVICE)
        }
        SongTab::Heard => {
            if st.heard.is_empty() {
                let sub = if st.cfg.widgets.heard { tr("Songs show up here after half a minute") } else { tr("Remembering songs is switched off") };
                return ui.empty(a, g::MUSIC_NOTE, tr("Nothing heard yet"), sub);
            }
            st.heard.len() as f32 * HEARD + FOOT
        }
    };
    ui.out.body = Some((a, tall));
}

/// The words come from the network, so only if somebody has said so.
fn wanted(st: &State) -> bool {
    st.cfg.widgets.lyrics || st.cfg.widgets.words
}
fn no_words(st: &State) -> (&'static str, &'static str) {
    match &st.track {
        None => (tr("Nothing playing"), tr("Play something and it shows up here")),
        Some(_) if !wanted(st) => (tr("The lyrics are switched off"), tr("Asks lrclib.net for the words of the song")),
        Some(t) if !lyrics::sings(&t.app) => (tr("No lyrics for the browser"), tr("They come with Spotify and other players")),
        Some(_) if st.asking => (tr("Looking for the lyrics…"), ""),
        Some(_) => (tr("No lyrics for this song"), tr("Nobody has added them to lrclib.net yet")),
    }
}

/// The cover, the name, and the keys.
fn top(ui: &mut Ui, mut r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let cover = r.cut_left(COVER);
    r.cut_left(16.0);
    let t = st.track.as_ref();
    match (&st.cover, t) {
        (Some(k), Some(_)) => ui.p.image(&k.1, cover, 20.0, 1.0),
        (_, t) => {
            ui.p.fill(cover, 20.0, c.track);
            match t.and_then(|t| st.player_app(&t.app)) {
                Some(app) => ui.picture(&IconRef::App(app.into()), cover.center(48.0, 48.0)),
                None => ui.p.icon(g::MUSIC_NOTE, cover, 44.0, c.dim),
            }
        }
    }
    let (first, second) = match t {
        Some(t) => (if t.title.is_empty() { tr("Unknown track") } else { &t.title }, if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }),
        None => (tr("Nothing playing"), tr("Play something and it shows up here")),
    };
    ui.text(first, rect(r.x, r.y + 6.0, r.w, 24.0), 17.5, 650, c.text);
    ui.text(second, rect(r.x, r.y + 31.0, r.w, 19.0), 13.5, 400, c.dim);
    if let Some(t) = t {
        // The cover leads to the app.
        let label = format!("{} {}", tr("Open"), st.player_name(&t.app));
        ui.spot(cover, &label, 20.0, Act::Player(t.app.clone())).tip = Some(label.clone());
    }
    let play = rect(r.x + 48.0, r.bottom() - 48.0, 76.0, 44.0);
    for (x, glyph, label, on, cmd) in
        [(r.x, g::SKIP_PREVIOUS, tr("Previous"), t.is_some_and(|t| t.can_prev), Cmd::Prev), (play.right() + 8.0, g::SKIP_NEXT, tr("Next"), t.is_some_and(|t| t.can_next), Cmd::Next)]
    {
        let r = rect(x, play.y + 2.0, 40.0, 40.0);
        ui.p.icon(glyph, r, 25.0, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, 20.0, Act::Media(cmd));
        }
    }
    let (glyph, label) = if t.is_some_and(|t| t.playing) { (g::PAUSE_ON, tr("Pause")) } else { (g::PLAY_ON, tr("Play")) };
    let faint = if t.is_some() { 1.0 } else { 0.4 };
    ui.p.fill(play, 22.0, c.accent.alpha(faint));
    ui.p.icon(glyph, play, 26.0, c.on_accent.alpha(faint));
    if t.is_some() {
        ui.spot(play, label, 22.0, Act::Media(Cmd::Toggle));
    }
}

fn seek(ui: &mut Ui, mut r: Rect) {
    let c = ui.c;
    let t = ui.st.track.as_ref();
    let (now, all) = t.map_or((0.0, 0.0), |t| (t.now(), t.duration));
    let v = if all > 0.0 { (now / all) as f32 } else { 0.0 };
    let line = r.cut_top(22.0);
    super::music::wave(ui, line, 1.0, v, t.is_some_and(|t| t.playing));
    if t.is_some_and(|t| t.can_seek) && all > 0.0 {
        super::music::slider(ui, line.inset(8.0, 0.0), v, tr("Position"), Slide::Seek);
    }
    if all > 0.0 {
        let r = r.inset(8.0, 0.0);
        ui.text(&countdown(now as i64), r, 11.5, 400, c.dim);
        ui.right(&countdown(all as i64), r, 11.5, 400, c.dim);
    }
}

const WORDS: f32 = 17.0;
/// Where each line of the song is, from the top, and how tall.
fn lines(ui: &Ui, w: f32) -> Vec<(f32, f32)> {
    let mut y = 12.0;
    let all = ui.st.lyrics.iter().map(|l| {
        let h = if l.words.is_empty() { 26.0 } else { ui.p.height(&l.words, WORDS, 650, w - 24.0) + 12.0 };
        let at = y;
        y += h;
        (at, h)
    });
    all.collect()
}

pub fn body(ui: &mut Ui) {
    match ui.st.song_tab {
        SongTab::Next => next(ui),
        SongTab::Words => words(ui),
        SongTab::Mix => mix(ui),
        SongTab::Heard => heard(ui),
    }
}

fn words(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let w = ui.p.area().w;
    let now = lyrics::at(&st.lyrics, t.now() + super::music::EARLY);
    for (i, (l, (y, h))) in st.lyrics.iter().zip(lines(ui, w)).enumerate() {
        let on = now == Some(i);
        let r = rect(0.0, y, w, h);
        let ink = if on {
            c.accent.mix(c.text, 0.35)
        } else if now.is_some_and(|n| i < n) {
            c.text.alpha(0.34)
        } else {
            c.text.alpha(0.62)
        };
        let said = if l.words.is_empty() { "♪" } else { &l.words };
        let style = smooth_compose::painter::TextStyle { wrap: true, ..Ui::style(WORDS, 650, ink, smooth_compose::painter::Align::Left) };
        ui.p.text(said, rect(12.0, y + 6.0, w - 24.0, h - 11.0), style);
        if on {
            ui.out.follow = Some(r.cy());
        }
        if t.can_seek {
            ui.spot(r, said, 12.0, Act::Media(Cmd::Seek(l.at)));
        }
    }
}

fn head(ui: &Ui, a: &mut Rect, name: &str) {
    ui.text(name, a.cut_top(HEAD).inset(4.0, 0.0), 12.5, 600, ui.c.dim)
}
/// Everything else that plays: one click makes it the one above.
fn also(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if others(st).is_empty() {
        return;
    }
    head(ui, &mut a, tr("Also playing"));
    for p in others(st).into_iter().take(AT_ONCE) {
        let mut r = a.cut_top(OTHER).inset(0.0, 3.0);
        ui.card(r);
        ui.spot(r, &format!("{}: {}", st.player_name(&p.app), p.title), 14.0, Act::Media(Cmd::Follow(p.key)));
        r.cut_left(8.0);
        let q = r.cut_left(38.0).center(38.0, 38.0);
        match st.covers.get(&p.key) {
            Some(b) => ui.p.image(&b.1, q, 9.0, 1.0),
            None => ui.picture(&IconRef::App(st.player_app(&p.app).unwrap_or(&p.app).into()), q.center(30.0, 30.0)),
        }
        r.cut_left(10.0);
        r.cut_right(6.0);
        let cmd = |b| Act::Media(Cmd::Preview(p.key, b));
        if p.can_next {
            ui.icon_button(r.cut_right(32.0).center(30.0, 30.0), g::NEXT, tr("Next"), cmd(Button::Next));
        }
        if p.can_play_pause {
            let (glyph, name, b) = if p.playing { (g::PAUSE, tr("Pause"), Button::Pause) } else { (g::PLAY, tr("Play"), Button::Play) };
            ui.icon_button(r.cut_right(32.0).center(30.0, 30.0), glyph, name, cmd(b));
        }
        if p.can_prev {
            ui.icon_button(r.cut_right(32.0).center(30.0, 30.0), g::PREV, tr("Previous"), cmd(Button::Previous));
        }
        r.cut_right(8.0);
        ui.text(&p.title, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, c.text);
        let app = st.player_name(&p.app);
        let sub = if p.artist.is_empty() { app } else { format!("{} · {app}", p.artist) };
        ui.text(&sub, rect(r.x, r.cy() + 1.0, r.w, 16.0), 11.5, 400, c.dim);
    }
}
fn mix(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    head(ui, &mut a, tr("How loud each app is"));
    super::quick::sessions(ui, a.cut_top(super::quick::session_height(st)));
    if !st.sound.devices.is_empty() {
        head(ui, &mut a, tr("Where it sounds"));
    }
    for d in &st.sound.devices {
        super::quick::choice(ui, a.cut_top(DEVICE).inset(0.0, 2.0), &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
    }
}

fn next(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (i, s) in st.spotify.queue.iter().flatten().enumerate() {
        let r = a.cut_top(HEARD).inset(0.0, 1.0);
        ui.spot(r, &format!("{} {} - {}", tr("Play"), s.artist, s.title), 12.0, Act::SpotifyPlay(i, s.uri.clone()));
        let mut q = r.inset(8.0, 0.0);
        let cover = q.cut_left(38.0).center(38.0, 38.0);
        match st.icon(&s.cover).filter(|_| ui.p.sees(cover)) {
            Some(b) => ui.p.image(&b, cover, 9.0, 1.0),
            None => {
                ui.p.fill(cover, 9.0, c.track);
                ui.p.icon(g::MUSIC_NOTE, cover, 18.0, c.dim);
            }
        }
        q.cut_left(12.0);
        ui.right(&countdown(s.seconds), q.cut_right(44.0), 11.5, 400, c.faint);
        q.cut_right(8.0);
        ui.text(&s.title, rect(q.x, q.cy() - 18.0, q.w, 19.0), 13.0, 600, c.text);
        ui.text(&s.artist, rect(q.x, q.cy() + 1.0, q.w, 16.0), 11.5, 400, c.dim);
    }
}
fn heard(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for s in &st.heard {
        let r = a.cut_top(HEARD).inset(0.0, 1.0);
        let name = if s.artist.is_empty() { s.title.clone() } else { format!("{} - {}", s.artist, s.title) };
        if smooth_core::spotify::plays_it(&s.app) {
            ui.spot(r, &format!("{} {name}", tr("Play")), 12.0, Act::SpotifyAgain(s.title.clone(), s.artist.clone()));
        }
        let mut q = r.inset(8.0, 0.0);
        ui.picture(&IconRef::App(st.player_app(&s.app).unwrap_or(&s.app).into()), q.cut_left(28.0).center(26.0, 26.0));
        q.cut_left(12.0);
        ui.icon_button(q.cut_right(32.0).center(30.0, 30.0), g::COPY, &format!("{} {name}", tr("Copy")), Act::Copy(name.clone()));
        q.cut_right(6.0);
        ui.right(&super::home::ago(st, s.at), q.cut_right(70.0), 11.5, 400, c.faint);
        q.cut_right(6.0);
        ui.text(&s.title, rect(q.x, q.cy() - 18.0, q.w, 19.0), 13.0, 600, c.text);
        ui.text(&s.artist, rect(q.x, q.cy() + 1.0, q.w, 16.0), 11.5, 400, c.dim);
    }
    ui.button(a.cut_top(FOOT).center(170.0, 34.0), Some(g::DELETE), tr("Clear the list"), Kind::Quiet, Act::HeardClear);
}

//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use vitral_compose::ink::Ink;
use vitral_compose::{Align, Bitmap, Painter, TextStyle};
use vitral_core::color::{Color, Palette};
use vitral_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const MINIMISE: char = '\u{E921}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const UNDO: char = '\u{E7A7}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const PACK: char = '\u{F012}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const CUT: char = '\u{E8C6}';
    pub const PASTE: char = '\u{E77F}';
    pub const MIC: char = '\u{E720}';
    pub const MIC_OFF: char = '\u{EC54}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const HANG_UP: char = '\u{E778}';
    pub const SWAP: char = '\u{E8AB}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const HOME: char = '\u{E80F}';
    pub const HIDE: char = '\u{ED1A}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const RENAME: char = '\u{E8AC}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const SORT: char = '\u{E8CB}';
    pub const REFRESH: char = '\u{E72C}';
    /// Two halves alike.
    pub const TOOLS: char = '\u{E90F}';
    pub const EVEN: char = '\u{E746}';
    // Material Symbols, drawn by the font of the interface (compose/src/icons.txt).
    pub const PAUSE_ON: char = '\u{F0005}';
    pub const PLAY_ON: char = '\u{F0004}';
    pub const SKIP_NEXT: char = '\u{F0002}';
    pub const SKIP_PREVIOUS: char = '\u{F0003}';
    pub const LYRICS: char = '\u{F0016}';
    pub const MUSIC_NOTE: char = '\u{F0008}';
    pub const VOLUME_UP: char = '\u{F000A}';
    pub const VOLUME_OFF: char = '\u{F000B}';
    pub const EXPAND_LESS: char = '\u{F000C}';
    pub const NOTIFICATIONS: char = '\u{F000D}';
    pub const SNOOZE: char = '\u{F000E}';
    pub const WIFI_ON: char = '\u{F000F}';
    pub const WIFI_OFF: char = '\u{F0010}';
    pub const LAN: char = '\u{F0011}';
    pub const BLUETOOTH_ON: char = '\u{F0012}';
    pub const BLUETOOTH_CONNECTED: char = '\u{F0013}';
    pub const TUNE: char = '\u{F0014}';
    pub const LOCKED: char = '\u{F0000}';
    pub const BEDTIME: char = '\u{F0001}';
    pub const RESTART_ALT: char = '\u{F0017}';
    pub const POWER_NEW: char = '\u{F0018}';
    // Those of the player on the desktop, all of one family (made by ref/cordillera/iconos.py).
    pub const PLAYER_PLAY: char = '\u{F0019}';
    pub const PLAYER_PAUSE: char = '\u{F001A}';
    pub const PLAYER_NEXT: char = '\u{F001B}';
    pub const PLAYER_PREVIOUS: char = '\u{F001C}';
    pub const PLAYER_LYRICS: char = '\u{F001D}';
    pub const PLAYER_VOLUME: char = '\u{F001E}';
    pub const PLAYER_MUTED: char = '\u{F001F}';
    // Material Symbols again.
    pub const CHARGES: char = '\u{F0020}';
    pub const PLUG: char = '\u{F0021}';
    /// Full for what is on, an outline for what is off.
    pub const LEAF: [char; 2] = ['\u{F0024}', '\u{F0022}'];
    pub const NIGHT_LIGHT: [char; 2] = ['\u{F0025}', '\u{F0023}'];
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
#[derive(Clone)]
pub enum Drawn {
    /// An app: its picture, how large in the tile, and the number of notifications waiting.
    Icon(Rc<Bitmap>, f32, usize),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    Dot(Color),
    /// The mark of Start.
    Mark,
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x, n), Drawn::Icon(b, y, m)) => Rc::ptr_eq(a, b) && x == y && n == m,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Mark, Drawn::Mark) => true,
            _ => false,
        }
    }
}

/// `line`: thickness of the outline; 0 for a filled one.
#[derive(Clone)]
pub struct Plate {
    pub key: String,
    pub r: Rect,
    pub radius: f32,
    pub line: f32,
    pub color: Color,
}
/// Everything a view declares besides what it paints.
/// A line of a song that is being sung.
#[derive(Clone)]
pub struct Sung {
    pub r: Rect,
    pub line: usize,
    pub words: String,
    pub style: TextStyle,
    pub color: Color,
    /// How much of it is sung, and when it is over.
    pub done: f32,
    pub ends: std::time::Instant,
}
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    /// What the list keeps in its middle as it goes along: how far down that is.
    pub follow: Option<f32>,
    pub sprites: Vec<Sprite>,
    pub wave: Option<(Rect, Color)>,
    /// Letters of glass, how much of them is full of colour, and in how long the rest will be.
    pub inks: Vec<(Ink, f32, Option<std::time::Duration>)>,
    /// Where the film plays, and how round its corners are.
    pub film: Option<(Rect, f32)>,
    pub thumbs: Vec<(isize, Rect)>,
    /// Plates and frames under what is painted. One with the same name glides to its new place.
    pub plates: Vec<Plate>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    pub sung: Option<Sung>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
    /// Nothing moves here, so plates are painted right away.
    pub flat: bool,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx, flat: false }
    }
    pub fn plate(&mut self, key: &str, r: Rect, radius: f32, line: f32, color: Color) {
        if self.flat && line > 0.0 {
            self.p.stroke(r, radius, line, color);
        } else if self.flat {
            self.p.fill(r, radius, color);
        }
        self.out.plates.push(Plate { key: key.into(), r, radius, line, color });
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.p.fill(r, 16.0, self.c.card);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            pic: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        let q = (r.h / 2.0).min(14.0);
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                // Two more than the icon and its gap, or the last letters may be cut.
                let w = self.p.measure(label, 13.0, 600) + 24.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        self.draw_toggle(r, pad, on);
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    fn draw_toggle(&self, r: Rect, pad: f32, on: bool) {
        let t = rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.p.fill(t, 12.0, if on { self.c.accent } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.p.circle(x, t.cy(), 8.5, if on { self.c.on_accent } else { self.c.dim });
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.accent);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), self.c.on_accent);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        self.p.fill(r, 12.0, self.c.well);
        let mut cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        // Alike, unless a long name needs what a short one can spare.
        let words: Vec<f32> = items.iter().map(|i| self.p.measure(&i.0, 12.5, 600) + 10.0).collect();
        if words.iter().any(|w| *w > cells[0].w) {
            let more = cells[0].w - words.iter().sum::<f32>() / words.len() as f32;
            let mut x = cells[0].x;
            for (c, w) in cells.iter_mut().zip(&words) {
                (c.x, c.w) = (x, (w + more).max(1.0));
                x = c.right() + 3.0;
            }
        }
        for ((label, on, act), cell) in items.iter().zip(cells) {
            if *on {
                self.p.fill(cell, 9.5, self.c.raised);
            }
            self.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { self.c.text } else { self.c.dim });
            let s = self.spot(cell, label, 9.5, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(14.0), if on { self.c.raised } else { self.c.well });
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(t.text.clone());
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let x = |at: usize| self.p.measure(&mask(t.before(at)), size, 400);
        let caret = x(t.caret);
        let marked = t.selection();
        let marked = (marked.0 != marked.1).then(|| (x(marked.0), x(marked.1)));
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &vitral_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

/// A dot fills its place. Anything else is a tile, with room above and beside it for the number.
pub fn draw_sprite(p: &Painter, c: &Palette, d: &Drawn, r: Rect) {
    let spill = crate::views::bar::SPILL;
    let t = rect(r.x + spill, r.y + spill, r.w - 2.0 * spill, r.h - spill);
    match d {
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        Drawn::Icon(b, size, n) => {
            if let Some(q) = square(b, t.inset(1.0, 1.0)) {
                p.image(b, q, 0.0, 1.0);
            } else {
                p.fill(t, 12.0, c.card);
                p.image_fit(b, t.center(*size, *size), 1.0);
            }
            if *n > 0 {
                let label = (*n).min(99).to_string();
                let w = (p.measure(&label, 10.0, 800) + 8.0).max(15.0);
                let q = rect(r.right() - w - 1.0, r.y + 1.0, w, 15.0);
                p.fill(q, 7.5, c.accent);
                p.text(&label, q, Ui::style(10.0, 800, c.on_accent, Align::Center));
            }
        }
        Drawn::Letter(n) => {
            p.fill(t, 12.0, c.card);
            letter(p, c, n, t.center(28.0, 28.0));
        }
        // Three panes of glass that open like the fan of the wallpapers.
        Drawn::Mark => {
            p.fill(t, 20.0, c.card);
            p.panes((t.cx(), t.cy() + 11.0), 23.0, c.accent);
        }
    }
}
/// Where to draw a picture that is a full square already, so that it takes the place of its tile.
/// The rule of the dock this one follows (Seelen UI): the middle is all solid.
fn square(b: &Bitmap, t: Rect) -> Option<Rect> {
    let (w, h) = (b.w as usize, b.h as usize);
    let solid = |x: usize, y: usize, a: u8| b.bgra[(y * w + x) * 4 + 3] >= a;
    let across: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| solid(x, y, 20))).collect();
    let down: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| solid(x, y, 20))).collect();
    let (l, r, u, d) = (*across.first()?, across.last()? + 1, *down.first()?, down.last()? + 1);
    let (cw, ch) = ((r - l) as f32, (d - u) as f32);
    let (mx, my) = ((r - l) / 10, (d - u) / 10);
    let full = (cw / ch - 1.0).abs() <= 0.05 && (u + my..d - my).all(|y| (l + mx..r - mx).all(|x| solid(x, y, 250)));
    // What is empty around it goes over the edge of the tile.
    let k = t.w / cw;
    full.then(|| rect(t.x - l as f32 * k, t.y - u as f32 * k, b.w as f32 * k, b.h as f32 * k))
}


/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    if vitral_core::i18n::french() {
        return format!("{} {}", s.replace('.', ","), u.replace('B', "o"));
    }
    format!("{} {u}", if vitral_core::i18n::spanish() { s.replace('.', ",") } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_square_picture_takes_the_whole_tile() {
        let picture = |alpha: &dyn Fn(i32, i32) -> bool| Bitmap::new(40, 40, (0..1600).flat_map(|i| [0, 0, 0, if alpha(i % 40, i / 40) { 255 } else { 0 }]).collect());
        let t = rect(0.0, 0.0, 40.0, 40.0);
        // Ten empty pixels around it: twice as large, so that what is in the middle fits.
        assert_eq!(square(&picture(&|x, y| (10..30).contains(&x) && (10..30).contains(&y)), t), Some(rect(-20.0, -20.0, 80.0, 80.0)));
        assert_eq!(square(&picture(&|x, y| (x - 20).pow(2) + (y - 20).pow(2) < 380), t), None);
        assert_eq!(square(&picture(&|_, y| y < 20), t), None);
        assert_eq!(square(&picture(&|_, _| false), t), None);
    }
}

//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use vitral_core::config::{Alerts, Bar, Combo, Island, Kind, Stand, SwitchStyle};
use vitral_core::edit::{Move, TextBox};
use vitral_core::i18n::tr;
use vitral_core::layout::{drop_index, move_item};
use vitral_core::{rect, Rect};
use vitral_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, IDC_IBEAM, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// An app being moved along the bar.
    App(String, isize),
    /// An icon of the background on its way out of its panel: its key and its picture.
    Icon(String, std::rc::Rc<vitral_compose::Bitmap>),
    /// Something found by the search, on its way to the bar: its name there and its picture.
    Pin(String, std::rc::Rc<vitral_compose::Bitmap>),
    /// An empty part of an island, which may still become a drag.
    Bare { island: Island, x: f32, y: f32 },
    /// An island, and how far from its left side and its top it was taken.
    Island(f32, f32, Box<Bar>),
    /// The settings, where on them they were taken, where on the desktop that was, and whether they have moved.
    Sheet { grip: (f32, f32), from: (i32, i32), moved: bool },
    /// Sides of the settings, where they were, and where the pointer took hold.
    Side { edge: (i8, i8), from: Rect, x: f32, y: f32 },
    /// A window hanging on the pointer by its picture.
    Window,
    /// One of the switcher, on its way to another group.
    Regroup,
    /// What lies on the desktop: where it was taken, and how far from its corner that is.
    Desk { x: f32, y: f32, dx: f32, dy: f32, moved: bool },
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 6.0;
/// How long one that is kept where it is has to be held down, in milliseconds.
const HOLD: u64 = 450;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

/// What opens when something that is being dragged rests on it.
#[derive(Clone, Debug, PartialEq)]
pub enum Rest {
    App(String),
    Window(isize),
    /// The dock itself, to be pinned there.
    Pin,
}

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win || s.below(win) || s.own() == Some(win))
    }

    pub fn input(&mut self, e: Ev) {
        if let Ev::Move(h, ..) | Ev::Press(h, ..) | Ev::Release(h, ..) | Ev::Wheel(h, ..) = &e {
            if let Some(n) = self.index(*h) {
                self.screens[n].low.set(self.screens[n].below(*h));
            }
        }
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        let s = &self.screens[n];
        if s.side.low == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&s.m.id) || !self.at_edge(s) {
            return;
        }
        let x = self.screens[n].point(self.last.0 - self.screens[n].m.x, 0).0;
        self.screens[n].touched(self.motion, x);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet | Slot::Pop, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        if let Grab::Press { slot, .. } = self.grab {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.glass.lead((x * cx.scale, y * cx.scale)));
            self.screens[n].pour(&self.st);
        }
        if let Grab::Press { x: px, y: py, .. } | Grab::Bare { x: px, y: py, .. } = &self.grab {
            if (x - px).hypot(y - py) > ISLAND_DRAG {
                // Already on its way somewhere, so it is not being held down.
                if self.waiting(Tick::Loose) {
                    self.cancel(Tick::Loose);
                    // It may become a swipe, which needs no holding.
                    if crate::layout::swipe(&self.st, self.screens[n].m.id).is_none() {
                        self.hint(n, tr("Hold it down for a moment to move it"));
                    }
                }
            }
        }
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Pop, Some(key)) if far > APP_DRAG && matches!(self.panel(), Some(What::Start)) => {
                        let place = *place;
                        let Some(b) = self.st.icon(self.st.cfg.bar.icons.get(&key).unwrap_or(&key)) else { return };
                        self.feel(n, Slot::Pop, place, None);
                        // A file may be a shortcut to an app that is known by another name.
                        let id = if key.contains(":\\") { vitral_platform::apps::as_pin(&key).map_or(key, |s| self.st.pin_of(&s)) } else { key };
                        self.grab = Grab::Pin(id, b);
                        self.drag_pin();
                    }
                    (Slot::Pop, Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        let Some(b) = self.screens[n].spot(Slot::Pop, place).and_then(|(s, _)| match s.act {
                            Act::Tray(i) => self.st.icon(&format!("tray:{i}")),
                            _ => None,
                        }) else {
                            return;
                        };
                        self.feel(n, Slot::Pop, place, None);
                        self.grab = Grab::Icon(key, b);
                        self.drag_icon();
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Apps && self.may_drag() && self.is_island(n, Slot::Bar(*i)) => {
                        let (i, place, from) = (*i, *place, (*px, *py));
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.pick_up(n, i, from);
                        self.drag_island(x, y);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest().unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    (Slot::Sheet, None) if far > WINDOW_DRAG && self.grouped() => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Sheet, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        self.feel(n, Slot::Sheet, place, None);
                        self.keep_switch(n);
                        self.set_field(None);
                        let size = crate::views::widgets::PREVIEW;
                        let grip = ((px - r.x) / r.w * size.0, (py - r.y) / r.h * size.1);
                        self.grab = Grab::Regroup;
                        self.st.switch_move = Some((win, None));
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip, home: Rect::default(), to: None });
                        self.dirty |= topic::VIEW;
                        self.carry();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x, y);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x),
            Grab::Icon(..) => self.drag_icon(),
            Grab::Pin(..) => self.drag_pin(),
            Grab::Bare { island, x: px, y: py } => {
                if self.may_drag() && (x - px).hypot(y - py) > ISLAND_DRAG {
                    let (i, from) = (*island, (*px, *py));
                    self.squeeze(n, Slot::Bar(i), false);
                    self.pick_up(n, i, from);
                    self.drag_island(x, y);
                }
            }
            Grab::Island(..) => self.drag_island(x, y),
            Grab::Sheet { grip, from, moved } => {
                let (grip, far) = (*grip, (self.last.0 - from.0) as f32);
                if *moved || far.hypot((self.last.1 - from.1) as f32) > ISLAND_DRAG {
                    self.carry_sheet(n, grip);
                }
            }
            Grab::Side { edge, from, x: px, y: py } => {
                let r = crate::layout::stretched(self.screens[n].ctx, *from, *edge, (x - px, y - py), crate::views::settings::LEAST);
                self.st.cfg.general.settings = Some([r.w, r.h]);
                self.shown.sheet = Some((r.x, r.y));
                self.screens[n].shift(&self.st, self.motion, (r.x, r.y), Some((r.w, r.h)));
                self.unsaved.config = true;
                self.after(Tick::Save, 400);
            }
            Grab::Desk { x: px, y: py, dx, dy, moved } => {
                if *moved || (x - px).hypot(y - py) > ISLAND_DRAG {
                    let (dx, dy) = (*dx, *dy);
                    if let Grab::Desk { moved, .. } = &mut self.grab {
                        *moved = true;
                    }
                    let s = crate::views::music::size(self.st.cfg.widgets.player, self.screens[n].ctx);
                    self.shown.song = Some(crate::overlay::Tow { at: self.last, grip: (dx / s.0, dy / s.1) });
                    for s in &mut self.screens {
                        s.slip(&self.st, self.motion, &self.shown);
                    }
                }
            }
            Grab::Regroup => self.carry(),
            Grab::Window => {}
        }
    }
    /// The window on the pointer follows it, and the group under it is marked.
    fn carry(&mut self) {
        let Some(c) = &mut self.shown.cargo else { return };
        c.at = self.last;
        let to = self.group_under();
        if let Some(m) = self.st.switch_move.as_mut().filter(|m| m.1 != to) {
            m.1 = to;
            self.dirty |= topic::VIEW;
        }
        self.show_cargo();
    }
    /// The group the carried window would go to, if it is not in it.
    fn group_under(&self) -> Option<String> {
        let win = self.st.switch_move.as_ref()?.0;
        let s = self.screen(self.shown.panel.as_ref()?.monitor)?;
        let at = s.surface(Slot::Sheet)?.rect;
        let (x, y) = s.point(self.last.0 - s.m.x, self.last.1 - s.m.y);
        let i = crate::views::switcher::cards(&self.st, s.ctx).iter().position(|r| r.contains(x - at.x, y - at.y))?;
        if i == self.st.switch_groups.len() {
            return Some("+".into());
        }
        self.st.switch_groups.get(i).filter(|g| !g.wins.contains(&win)).map(|g| g.key.clone())
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(x, y).is_some_and(|h| !matches!(h.0, Slot::Desk | Slot::Nook))
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        self.show_cargo();
    }
    fn show_cargo(&mut self) {
        let Some(c) = self.shown.cargo else { return };
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(x, y)).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let keys = at.filter(|(x, _)| matches!(hit, Some((_, Slot::Bar(Island::Pill), _))) && self.screens[n].on_keys(*x)).map(|_| self.screens[n].m.id);
        if keys != self.st.keys && matches!(self.grab, Grab::None) {
            self.st.keys = keys;
            self.dirty |= topic::PILL;
        }
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        let side = at.zip(hit.filter(|h| h.1 == Slot::Own)).and_then(|((x, y), _)| self.screens[n].side_of_own(x, y)).filter(|_| !self.shown.full);
        let shape = match side {
            Some((0, _)) => IDC_SIZENS,
            Some((_, 0)) => IDC_SIZEWE,
            Some((a, b)) => if a == b { IDC_SIZENWSE } else { IDC_SIZENESW },
            None if hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).is_some_and(|s| s.0.role == Role::Field) => IDC_IBEAM,
            None => IDC_ARROW,
        };
        if !self.carries {
            win::cursor(shape);
        }
        if hit == self.hover {
            if let (true, Some((x, _))) = (over_apps, at) {
                self.screens[n].lens_to(x);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(&self.st, None, self.motion);
                }
                if slot == Slot::Nook {
                    self.screens[k].rise(&self.st, self.motion, false);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            if slot == Slot::Nook {
                self.screens[n].rise(&self.st, self.motion, true);
            }
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(&self.st, at.map(|a| a.0), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        // The same in the launcher, where the list changes under a pointer that rests.
        if let (Some(What::Start), Some(Act::Result(i)), None) = (self.panel(), spot.as_ref().map(|s| &s.act), self.switch_cursor) {
            if *i != self.st.selected {
                self.st.pick(*i);
                self.dirty |= topic::SEARCH;
            }
        }
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w) | Act::CloseWindow(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.hold_notice();
        self.unfold(hit, spot.as_ref().map(|s| &s.act));
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Resting on a line that leads further in opens what is behind it, beside the menu.
    fn unfold(&mut self, hit: Option<(isize, Slot, Option<Place>)>, act: Option<&Act>) {
        if self.shown.menu.is_none() {
            return;
        }
        self.cancel(Tick::Sub);
        let Some((w, Slot::Menu, place)) = hit else { return };
        let row = self.index(w).and_then(|n| self.screens[n].spot(Slot::Menu, place?)).map(|s| s.1);
        self.further = match (act, row) {
            (Some(Act::Open(what @ What::Menu(Menu::Desk(_)))), Some(r)) => Some((what.clone(), r)),
            _ => None,
        };
        // Another line on the way across does not count.
        match (&self.further, &self.shown.sub) {
            (Some((a, _)), Some(b)) if *a == b.what => {}
            (Some(_), None) => self.after(Tick::Sub, 120),
            (None, None) => {}
            _ => self.after(Tick::Sub, 260),
        }
    }
    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        let rest = if calling { 1000 } else { 450 };
        // The name of an app is there at once.
        if let (Some((win, Slot::Bar(Island::Apps), Some(place))), Some((_, Some(name))), None, None, Grab::None) = (hit, &spot, &self.shown.panel, &self.shown.menu, &self.grab) {
            if let Some((monitor, from)) = self.index(win).and_then(|n| Some((self.screens[n].m.id, self.screens[n].spot(Slot::Bar(Island::Apps), place)?.1))) {
                self.shown.tip = Some(Panel { what: What::Tip(name.clone()), monitor, from });
                self.dirty |= topic::VIEW;
            }
        }
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.st.unrolled.is_some() {
            let on_it = matches!(hit, Some((w, Slot::Bar(Island::Pill), _)) if self.index(w).map(|n| self.screens[n].m.id) == self.st.unrolled);
            if on_it {
                self.cancel(Tick::RollUp);
            } else if !self.waiting(Tick::RollUp) {
                self.after(Tick::RollUp, 260);
            }
        }
        if self.soft {
            let over_it = matches!(hit, Some((_, Slot::Pop, _)));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && (matches!(spot, Some((Act::Open(What::Shot), _))) || self.cut_short(hit, spot.as_ref().map(|s| &s.0))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    /// Whether the pointer is on a notice that does not fit on the pill.
    fn cut_short(&self, hit: Option<(isize, Slot, Option<Place>)>, act: Option<&Act>) -> bool {
        let Some((w, Slot::Bar(Island::Pill), Some(_))) = hit else { return false };
        act.is_some_and(|a| !matches!(a, Act::NoteDismiss(_))) && self.index(w).is_some_and(|n| crate::views::bar::cut_short(&self.st, &self.gfx.shared, self.screens[n].ctx))
    }
    pub fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        self.cancel(Tick::Hint);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if self.shown.panel.is_none() && self.cut_short(self.hover, Some(&s.act)) {
            self.st.unrolled = Some(mon);
            self.dirty |= topic::PILL;
            return;
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    /// The window that holds the pointer while a button is down.
    fn holder(&self, n: usize, h: isize) -> isize {
        if self.screens[n].own() == Some(h) { self.screens[n].input } else { h }
    }
    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let own = self.screens[n].own() == Some(h);
        if own && !self.run.hands_off && wins::foreground() != h {
            win::focus(h);
        }
        // That window goes when it is carried to another screen, and the pointer would be lost with it.
        let h = self.holder(n, h);
        let (x, y) = self.screens[n].point(x, y);
        self.pressed = (button == Button::Left).then(|| (Instant::now(), x, y));
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(x, y);
        if let Some(m) = self.shown.menu.clone().filter(|_| !matches!(hit, Some((Slot::Menu | Slot::Sub, _)))) {
            self.close_menu();
            // On another part of the bar, or for another menu, the click counts right away. Anywhere else, and on
            // what the menu came from, it only closed it.
            let other = |s: Slot| matches!(s, Slot::Bar(_)) && self.screens[n].surface(s).is_some_and(|f| m.monitor != self.screens[n].m.id || !f.rect.contains(m.from.x, m.from.y));
            if !hit.is_some_and(|(s, _)| button == Button::Right || other(s)) {
                return;
            }
        }
        let Some((slot, place)) = hit else { return };
        if slot == Slot::Sheet && button == Button::Left && self.grouped() {
            // A window is gone to, or perhaps carried. Anything else is about the groups themselves.
            let act = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, _)| &s.act);
            if !matches!(act, Some(Act::Window(_) | Act::CloseWindow(_))) {
                self.keep_switch(n);
            }
        }
        if let (Slot::Own, Button::Left, Some(s)) = (slot, button, self.screens[n].surface(slot)) {
            if let Some(edge) = self.screens[n].side_of_own(x, y).filter(|_| !self.shown.full) {
                let from = s.rect;
                self.set_field(self.home_field());
                win::capture(Some(h));
                self.grab = Grab::Side { edge, from, x, y };
                return;
            }
        }
        if slot == Slot::Desk && button == Button::Right {
            return self.open_menu(What::Menu(Menu::Music), self.screens[n].m.id, x, y);
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            if slot == Slot::Desk {
                if let (Button::Left, Some(s)) = (button, self.screens[n].surface(slot)) {
                    let (dx, dy) = (x - s.rect.x, y - s.rect.y);
                    win::capture(Some(h));
                    self.grab = Grab::Desk { x, y, dx, dy, moved: false };
                }
                return;
            }
            if slot == Slot::Own && button == Button::Left {
                if let Some(s) = self.screens[n].surface(slot) {
                    let grip = (x - s.rect.x, y - s.rect.y);
                    self.set_field(self.home_field());
                    win::capture(Some(h));
                    self.grab = Grab::Sheet { grip, from: self.last, moved: false };
                }
            } else if button != Button::Right {
                self.set_field(self.home_field());
                if let (Slot::Bar(island), Button::Left, true) = (slot, button, self.is_island(n, slot) && slot != Slot::Bar(Island::Apps)) {
                    win::capture(Some(h));
                    self.grab = Grab::Bare { island, x, y };
                    self.hold(n, slot);
                }
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x, y);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
        if button == Button::Left {
            self.hold(n, slot);
        }
    }
    /// Islands that are kept where they are give way to whoever holds one down for a moment.
    fn hold(&mut self, n: usize, slot: Slot) {
        self.fasten();
        if self.st.cfg.bar.locked && slot != Slot::Bar(Island::Apps) && self.is_island(n, slot) {
            self.after(Tick::Loose, HOLD);
        }
    }
    fn may_drag(&self) -> bool {
        !self.st.cfg.bar.locked || self.st.loose.is_some()
    }
    /// It is kept where it is again.
    fn fasten(&mut self) {
        self.cancel(Tick::Loose);
        if let Some((_, i)) = self.st.loose.take() {
            self.dirty |= crate::views::topics(&What::Island(i));
            self.hide_tip();
        }
    }
    /// A word beside the island under the pointer, for as long as it takes to read.
    fn hint(&mut self, n: usize, words: &str) {
        let (x, y) = (self.last.0 - self.screens[n].m.x, self.last.1 - self.screens[n].m.y);
        let (x, y) = self.screens[n].point(x, y);
        let Some(from) = self.screens[n].bar.iter().map(|b| b.1.rect).find(|r| r.inset(-12.0, -12.0).contains(x, y)) else { return };
        self.shown.tip = Some(Panel { what: What::Tip(words.into()), monitor: self.screens[n].m.id, from });
        self.dirty |= topic::VIEW;
        self.later(Tick::Hint, 2200);
    }
    /// It was held long enough, and lights up and swells to say so. Let go without moving it, the press still counts.
    pub fn loosen(&mut self) {
        let slot = match &self.grab {
            Grab::Press { slot: slot @ Slot::Bar(_), button: Button::Left, .. } => *slot,
            Grab::Bare { island, .. } => Slot::Bar(*island),
            _ => return,
        };
        let (Slot::Bar(island), Some(n)) = (slot, self.under()) else { return };
        self.st.loose = Some((self.screens[n].m.id, island));
        self.dirty |= crate::views::topics(&What::Island(island));
        self.hint(n, tr("Now you can move it"));
        let on = self.motion.bounce();
        if self.motion.reduced {
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.glass.press(false, 0.0, None)?;
            s.glass.press(true, 3.0 * crate::surface::SWELL * cx.scale, on)
        });
    }
    /// The screen the pointer was on last.
    fn under(&self) -> Option<usize> {
        let (x, y) = self.last;
        self.screens.iter().position(|s| (s.m.x..s.m.x + s.m.w).contains(&x) && (s.m.y..s.m.y + s.m.h).contains(&y))
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            // It comes at once and goes slowly.
            let on = if at.is_some() { cx.motion.feedback() } else { cx.motion.fade() };
            s.glass.light(at.map(|(x, y)| (x * cx.scale, y * cx.scale)), on);
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
        self.screens[n].pour(&self.st);
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass swells a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.glass.press(down, crate::surface::SWELL * cx.scale, on));
        }
    }

    /// Whether what ends here was a swipe over the islands, and which way it sends them.
    fn swiped(&self, n: usize, grab: &Grab, x: f32, y: f32) -> Option<bool> {
        match grab {
            Grab::Bare { .. } | Grab::Island(..) => {}
            Grab::Press { slot: slot @ Slot::Bar(i), button: Button::Left, .. } if *i != Island::Apps && self.is_island(n, *slot) => {}
            _ => return None,
        }
        let (at, px, py) = self.pressed?;
        crate::layout::swipe(&self.st, self.screens[n].m.id).filter(|down| crate::layout::swiped(x - px, y - py, at.elapsed(), *down))
    }
    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let h = self.holder(n, h);
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        self.fasten();
        let swiped = self.swiped(n, &grab, x, y);
        match grab {
            Grab::Island(_, _, was) if swiped.is_some() => self.put_back(*was),
            Grab::Bare { island, .. } => self.squeeze(n, Slot::Bar(island), false),
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button && swiped.is_none() => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.pick(i);
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match &spot.alt {
                            Act::TrayMenu(i) if win::held(VK_SHIFT) => {
                                let Some(icon) = self.st.tray.get(*i) else { return };
                                let pid = vitral_platform::tray::owner_pid(icon);
                                let end = (pid != 0 && !wins::is_shell(pid)).then_some(pid);
                                Act::Open(What::Menu(Menu::Tray(end, icon.pin_key.clone())))
                            }
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.middle_click_closes => self.act(Act::CloseApp(id), at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, _) => self.drop_app(n, &id, x, y),
            Grab::Icon(key, _) => {
                let out = !matches!(self.screens[n].hit(x, y), Some((Slot::Pop, _)));
                self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true));
                if out && !self.st.out_of_tray().contains(&key) {
                    self.act(crate::views::quick::toggle_pin(&self.st, &key), At { monitor, slot: Slot::Pop, from: rect(x, y, 0.0, 0.0), x, y });
                }
            }
            Grab::Pin(..) => {
                self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true));
                self.take_in();
            }
            Grab::Island(_, _, was) => {
                if util::pressed(VK_ESCAPE) {
                    return self.put_back(*was);
                }
                self.drop_island()
            }
            Grab::Window => self.drop_window(),
            Grab::Regroup => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
                if let Some((h, Some(to))) = self.st.switch_move.take() {
                    if to == "+" { self.new_group(Some(h)) } else { self.regroup(h, &to) }
                }
            }
            Grab::Sheet { moved: true, .. } => self.drop_sheet(),
            Grab::Sheet { grip, .. } => self.tap_head(grip.1),
            Grab::Side { edge: (_, -1), x: px, y: py, .. } if (x - px).hypot(y - py) < ISLAND_DRAG => self.tap_head(0.0),
            Grab::Desk { moved: true, .. } => self.put_down(),
            Grab::Desk { .. } => {
                // Twice on the cover brings the player.
                let now = Instant::now();
                if self.tapped.replace(now).is_some_and(|t| now - t < win::double_click()) {
                    self.tapped = None;
                    if let Some(t) = &self.st.track {
                        let from = rect(x, y, 0.0, 0.0);
                        self.act(Act::Player(t.app.clone()), At { monitor, slot: Slot::Desk, from, x, y });
                    }
                }
            }
            _ => {}
        }
        if let Some(down) = swiped {
            self.set(|c| c.bar.stand = if down { Stand::Dock } else { Stand::Top });
            self.dirty |= topic::VIEW;
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        self.fasten();
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Bare { island, .. } => {
                if let Some(n) = self.under() {
                    self.squeeze(n, Slot::Bar(island), false);
                }
            }
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    let (x, y) = self.screens[n].point(self.last.0 - self.screens[n].m.x, self.last.1 - self.screens[n].m.y);
                    self.drop_app(n, &id, x, y);
                }
            }
            Grab::Island(..) => self.drop_island(),
            Grab::Window | Grab::Regroup => {
                self.st.switch_move = None;
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Icon(..) => self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true)),
            Grab::Pin(..) => {
                self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true));
                self.host(None);
            }
            Grab::Sheet { .. } => self.drop_sheet(),
            Grab::Side { .. } => {}
            Grab::Desk { moved: true, .. } => self.put_down(),
            Grab::Text(..) | Grab::Desk { .. } => {}
        }
    }
    /// The player stays on the screen the pointer is on.
    fn put_down(&mut self) {
        let Some(t) = self.shown.song.take() else { return };
        let on = |m: &vitral_platform::util::Monitor| (m.x..m.x + m.w).contains(&t.at.0) && (m.y..m.y + m.h).contains(&t.at.1);
        if let Some(s) = self.screens.iter().find(|s| on(&s.m)) {
            let r = crate::views::music::carried(self.st.cfg.widgets.player, s.point(t.at.0 - s.m.x, t.at.1 - s.m.y), t.grip, s.ctx, s.scale);
            let at = crate::views::music::share(r, s.ctx);
            let name = if s.m.id == self.st.main { String::new() } else { s.m.name.clone() };
            self.set(|c| (c.widgets.at, c.widgets.screen) = (Some(at), name));
        }
        for s in &mut self.screens {
            s.slip(&self.st, self.motion, &self.shown);
        }
        self.on_the_desktop();
        self.dirty |= topic::VIEW;
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32, y: f32) {
        if *s == Slide::Wheel {
            let (dx, dy) = ((x - r.cx()) / r.w * 2.0, (y - r.cy()) / r.h * 2.0);
            return self.dye(dy.atan2(dx), dx.hypot(dy).min(1.0));
        }
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    /// The colour at that place of the wheel for everything.
    fn dye(&mut self, angle: f32, out: f32) {
        self.st.wheel = (angle, out);
        let hex = crate::views::menu::wheel_at(angle, out).hex();
        self.set(|c| c.look.accent = hex);
        if self.st.hex {
            self.show_hex();
        }
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            // With the keys, round and round.
            Slide::Wheel => self.dye(v * std::f32::consts::TAU, crate::views::menu::wheel_place(&self.st).1.max(0.5)),
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.keep_mixer();
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(vitral_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Part(a, b) => self.slide_to(&Slide::Seek, (*a as f32 + (*b as f32 - *a as f32) * v) / 1000.0),
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Peek => {
                if let Some(p) = &mut self.st.peek {
                    p.held = p.film.as_ref().map(|f| f.length() * v as f64);
                    self.dirty |= topic::PEEK;
                }
            }
            Slide::Sheer => self.set(|c| c.look.set_sheer(v)),
            Slide::Told(app) => {
                let secs = Alerts::SECONDS_MIN + ((Alerts::SECONDS_MAX - Alerts::SECONDS_MIN) as f32 * v).round() as u32;
                self.set(|c| {
                    if app.is_empty() {
                        c.alerts.seconds = secs;
                    } else {
                        c.alerts.each.insert(app.clone(), secs);
                    }
                });
            }
            Slide::Person(id) => {
                let v = v * 2.0;
                if let Some(p) = self.st.discord.call.as_mut().and_then(|c| c.people.iter_mut().find(|p| p.id == *id)) {
                    p.volume = v;
                }
                self.to.discord.send(vitral_platform::discord::Cmd::Volume(id.clone(), v));
                self.dirty |= topic::CALL;
            }
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek | Slide::Part(..), Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(vitral_platform::media::Cmd::Seek(t.position));
        }
        if let (Slide::Peek, Some(p)) = (s, &mut self.st.peek) {
            if let (Some(f), Some(to)) = (&p.film, p.held.take()) {
                f.seek(to);
            }
        }
    }

    fn drag_icon(&mut self) {
        let Grab::Icon(_, b) = &self.grab else { return };
        for s in &mut self.screens {
            let _ = s.hold(self.motion, b, (26.0, 26.0), self.last, 0.0);
        }
    }
    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let key = self.st.cfg.bar.icons.get(&id).unwrap_or(&id);
        if let Some(b) = self.st.icon(key) {
            for s in &mut self.screens {
                let _ = s.hold(self.motion, &b, (40.0, 40.0), self.last, 0.0);
            }
        }
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        self.make_room(n, &id, x);
    }
    /// The others step aside for the one that is over the dock.
    fn make_room(&mut self, n: usize, id: &str, x: f32) {
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drag_pin(&mut self) {
        let Grab::Pin(id, b) = &self.grab else { return };
        let id = id.clone();
        for s in &mut self.screens {
            let _ = s.hold(self.motion, b, (40.0, 40.0), self.last, 0.0);
        }
        self.bring(vec![id], self.last);
    }
    /// Something that could be pinned is at that pixel of the screens. Over the dock it gets a place there.
    /// Says whether it is over the dock.
    fn bring(&mut self, ids: Vec<String>, at: (i32, i32)) -> bool {
        let over = self.screens.iter().position(|s| (s.m.x..s.m.x + s.m.w).contains(&at.0) && (s.m.y..s.m.y + s.m.h).contains(&at.1)).filter(|_| !ids.is_empty()).and_then(|n| {
            let (x, y) = self.screens[n].point(at.0 - self.screens[n].m.x, at.1 - self.screens[n].m.y);
            matches!(self.screens[n].hit(x, y), Some((Slot::Bar(Island::Apps), _))).then_some((n, x))
        });
        let Some((n, x)) = over else {
            self.host(None);
            return false;
        };
        // What is there already stays where it is.
        let first = ids.iter().find(|i| !self.st.pins().contains(i)).cloned();
        self.host(Some(ids));
        if let Some(id) = first {
            self.make_room(n, &id, x);
        }
        true
    }
    fn host(&mut self, ids: Option<Vec<String>>) {
        if self.st.guests != ids {
            if ids.is_none() {
                self.hide_tip();
            }
            self.st.guests = ids;
            self.windows();
        }
    }
    /// The guests of the dock stay. `false` if there are none.
    fn take_in(&mut self) -> bool {
        let Some(new) = self.st.guests.take() else { return false };
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o) || new.contains(o)).cloned().collect();
        self.set(|c| {
            c.bar.hidden_apps.retain(|h| !new.contains(h));
            c.bar.pins = Some(pins);
        });
        self.windows();
        true
    }
    fn drop_app(&mut self, n: usize, id: &str, x: f32, y: f32) {
        self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true));
        if !matches!(self.screens[n].hit(x, y), Some((Slot::Bar(Island::Apps), _)))
            && self.st.pins().iter().any(|pin| pin == id)
        {
            self.act(
                Act::Unpin(id.to_owned()),
                At { monitor: self.screens[n].m.id, slot: Slot::Bar(Island::Apps), from: rect(x, y, 0.0, 0.0), x, y },
            );
        }
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    fn pick_up(&mut self, n: usize, i: Island, (x, y): (f32, f32)) {
        self.hide_tip();
        if self.shown.panel.is_some() {
            self.close(false);
        }
        let s = &self.screens[n];
        let Some(r) = s.island(i) else { return };
        // A line of a song is not what decides where the music belongs.
        let rest = s.music_at_rest(&self.st);
        let r = rest.filter(|_| i == Island::Pill).unwrap_or(r);
        let was = s.bar.iter().filter(|b| b.0 != Island::Apps).map(|b| (b.0, rest.filter(|_| b.0 == Island::Pill).unwrap_or(b.1.rect).x)).collect();
        let before = Box::new(self.st.cfg.bar.clone());
        // An earlier press does not count.
        util::pressed(VK_ESCAPE);
        let held = crate::layout::Held { island: i, monitor: s.m.id, x: r.x, y: None, was, down: false };
        // Whoever moves one has a mind of their own: all stay where they are now, and this one moves.
        if let Some(places) = s.frozen(&self.st, &held) {
            self.set(|c| {
                c.bar.places.extend(places);
                c.bar.balance = vitral_core::config::Balance::Free;
            });
        }
        self.shown.held = Some(held);
        self.grab = Grab::Island((x - r.x).clamp(0.0, r.w), (y - r.y).clamp(0.0, r.h), before);
    }
    /// Escape: as if nobody had touched it.
    fn put_back(&mut self, was: Bar) {
        self.fasten();
        (self.shown.held, self.st.carried) = (None, None);
        self.dirty |= topic::VIEW;
        self.set(|c| (c.bar.places, c.bar.balance, c.bar.below) = (was.places, was.balance, was.below));
    }
    /// The settings follow the pointer, also to another screen. While they are between two, both show their part.
    fn carry_sheet(&mut self, n: usize, mut grip: (f32, f32)) {
        if std::mem::take(&mut self.shown.full) {
            // They get their size back, and stay under the pointer.
            if let (Some(p), Some(s)) = (&self.shown.window, self.screens[n].surface(Slot::Own)) {
                grip.0 *= crate::views::size(&self.st, &self.gfx.shared, self.screens[n].ctx, &p.what).0 / s.rect.w;
            }
            self.after(Tick::Look, 60);
        }
        if let Grab::Sheet { grip: g, moved, .. } = &mut self.grab {
            (*g, *moved) = (grip, true);
        }
        let mut at = self.last;
        let on = |x: i32, y: i32| self.screens.iter().position(|s| (s.m.x..s.m.x + s.m.w).contains(&x) && (s.m.y..s.m.y + s.m.h).contains(&y));
        let Some(k) = on(at.0, at.1) else { return };
        let s = &self.screens[k];
        let (x, y) = s.point(at.0 - s.m.x, at.1 - s.m.y);
        // Their upper side is what they are carried by, so it does not get lost above.
        let low = crate::layout::MARGIN - (y - grip.1);
        let low = if low > 0.0 && on(at.0, s.m.y - 1).is_none() { low } else { 0.0 };
        at.1 += (low * s.scale).round() as i32;
        let Some(p) = &mut self.shown.window else { return };
        p.monitor = s.m.id;
        self.shown.sheet = Some((x - grip.0, y - grip.1 + low));
        self.shown.tow = Some(crate::overlay::Tow { at, grip });
        for s in &mut self.screens {
            s.tow(&self.st, self.motion, &self.shown);
        }
    }
    /// Let go, they are on one screen again, and all of them.
    fn drop_sheet(&mut self) {
        if self.shown.tow.take().is_some() {
            self.fronting = !self.run.hands_off;
            self.dirty |= topic::VIEW;
            self.after(Tick::Look, 60);
        }
    }
    /// Twice on the upper part, so many units from the top: the whole screen, and back.
    fn tap_head(&mut self, y: f32) {
        let now = Instant::now();
        if y > crate::views::settings::HEAD || !matches!(self.shown.window, Some(Panel { what: What::Settings(_), .. })) {
            self.tapped = None;
        } else if self.tapped.replace(now).is_some_and(|t| now - t < win::double_click()) {
            self.tapped = None;
            self.shown.full ^= true;
            self.dirty |= topic::VIEW;
            self.after(Tick::Look, 60);
        }
    }
    fn drag_island(&mut self, x: f32, y: f32) {
        if let Grab::Island(_, _, was) = &self.grab {
            if util::pressed(VK_ESCAPE) {
                let was = (**was).clone();
                self.grab = Grab::None;
                return self.put_back(was);
            }
        }
        if let (Grab::Island(dx, dy, _), Some(h)) = (&self.grab, &mut self.shown.held) {
            h.x = x - dx;
            h.y = None;
            self.dirty |= topic::VIEW;
            let there = self.screens.iter().find(|s| s.m.id == h.monitor).filter(|_| crate::layout::both(&self.st, h.monitor));
            if let Some((ctx, r)) = there.and_then(|s| Some((s.ctx, s.island(h.island)?))) {
                let (edge, top) = crate::layout::pulled(ctx, y - dy + r.h / 2.0, r.h);
                h.y = top;
                self.st.carried = Some((h.island, edge == crate::layout::Edge::Bottom));
            }
        }
    }
    /// The same without the pointer: to the other edge, as near to where it was as there is room.
    pub fn move_island(&mut self, i: Island, low: bool) {
        let n = self.screens.iter().position(|s| crate::layout::both(&self.st, s.m.id) && s.island(i).is_some());
        let Some(n) = n else {
            // Not to be seen now: it will be there when it comes.
            return self.set(|c| {
                c.bar.below.retain(|b| *b != i);
                c.bar.below.extend(low.then_some(i));
            });
        };
        self.pick_up(n, i, (0.0, 0.0));
        self.grab = Grab::None;
        self.st.carried = Some((i, low));
        self.drop_island();
    }
    /// It stays where it is let go.
    fn drop_island(&mut self) {
        let Some(h) = self.shown.held.take() else { return };
        self.dirty |= topic::VIEW;
        let places = self.screen(h.monitor).map(|s| s.settled(&self.st, &h));
        let carried = self.st.carried.take();
        self.set(|c| {
            c.bar.places.extend(places.into_iter().flatten());
            if let Some((i, low)) = carried {
                c.bar.below.retain(|b| *b != i);
                c.bar.below.extend(low.then_some(i));
            }
        });
    }

    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, _)) = self.screens[n].hit(x, y) else { return };
        if slot == Slot::Pop && self.panel() == Some(&What::Start) {
            self.turned += delta;
            let steps = self.turned / 120;
            self.turned -= steps * 120;
            return self.choose_result(-steps as isize, false);
        }
        if slot == Slot::Sheet && matches!(self.st.peek.as_ref().map(|p| &p.kind), Some(PeekKind::Page { .. })) {
            self.turned += delta;
            let steps = self.turned / 120;
            self.turned -= steps * 120;
            return self.peek_do(PeekDo::Page(-steps));
        }
        if slot == Slot::Desk {
            self.turned += delta;
            let steps = self.turned / 30;
            if steps != 0 {
                self.turned -= steps * 30;
                self.louder(steps);
                self.st.mixer = true;
                self.keep_mixer();
            }
            return;
        }
        if let Slot::Bead(b) = slot {
            // Over its top the wheel changes it; further down it scrolls what is in it.
            let top = self.screens[n].surface(slot).is_some_and(|s| y < s.rect.y + crate::views::quick::HEAD);
            if let Some((s, v)) = crate::views::quick::level(&self.st, self.screens[n].ctx, b).filter(|_| top) {
                self.turned += delta;
                let steps = self.turned / 30;
                if steps != 0 {
                    self.turned -= steps * 30;
                    match s {
                        Slide::Volume => self.louder(steps),
                        s => self.slide_to(&s, (v + steps as f32 / 100.0).clamp(0.0, 1.0)),
                    }
                }
                return;
            }
        }
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Status)));
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        if slot == Slot::Pop && self.panel() == Some(&What::Players) {
            self.strayed = Some(Instant::now());
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH)
        });
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        self.louder(steps);
        self.volume_shown();
    }
    /// The volume in the music on the desktop stays as long as it is used, and a moment longer.
    pub fn keep_mixer(&mut self) {
        self.cancel(Tick::Mixer);
        if self.st.mixer {
            self.after(Tick::Mixer, 4000);
        }
    }
    pub fn louder(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.dirty |= topic::SOUND;
    }
    pub fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        self.st.refused = None;
        self.st.holding.clear();
        let tell = matches!(f, Some(Field::Cut(_)));
        if keys::TELL.swap(tell, Relaxed) != tell {
            self.take_keys();
        }
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    t.insert(&s);
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() && !matches!(self.st.field, Some(Field::Accent | Field::Github)) {
            return;
        }
        if self.st.field.is_none() {
            // In the settings, typing looks for something in them.
            let settings = self.own_front && self.shown.panel.is_none() && matches!(self.shown.window, Some(Panel { what: What::Settings(_), .. })) && c.is_alphanumeric();
            self.set_field(if settings { Some(Field::Setting) } else { self.home_field() });
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Search => {
                self.st.results = crate::search::results(&self.st, self.st.draft(f));
                self.st.pick(0);
                self.switch_cursor = Some(self.pointer());
                self.later(Tick::Files, 30);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            Field::Accent => {
                // As soon as it is a colour it shows.
                if let Some(c) = vitral_core::color::Color::parse(self.st.draft(f)) {
                    self.set(|k| k.look.accent = c.hex());
                }
            }
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        let own = self.shown.panel.is_none() && self.shown.menu.is_none();
        if own && !self.own_front {
            return;
        }
        let menu = self.shown.menu.is_some();
        if self.kept.is_some() && self.panel() == Some(&What::Switcher) && !menu && self.st.field.is_none() {
            // The same keys as while Alt is held.
            return if k == VK_TAB { self.turn_switch(if shift { -1 } else { 1 }, false) } else { self.switch_key(k) };
        }
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE | VK_LEFT if self.shown.sub.is_some() => return self.close_sub(),
            VK_RIGHT if menu && self.shown.sub.is_none() && self.focus.is_some() => return self.press_focus(false),
            VK_ESCAPE if menu => return self.close_menu(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips | Field::Setting) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    Some(Field::Group) => self.leave_name(),
                    // The news close with their own button, not by accident.
                    _ if own && self.welcome().is_some_and(|(n, _)| crate::views::welcome::is_news(n)) => {}
                    // Out of a tool to all of them.
                    _ if own && self.st.tool.is_some() && self.welcome().is_none() => {
                        self.st.tool = None;
                        self.dirty |= topic::VIEW;
                    },
                    _ if own => self.leave_window(),
                    _ => self.close(true),
                }
                return;
            }
            VK_F4 if own && win::held(VK_MENU) => return self.leave_window(),
            _ if self.clips_key(k, ctrl) => return,
            VK_TAB if searching && self.focus.is_none() && !menu => return self.choose_result(if shift { -1 } else { 1 }, true),
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                return self.choose_result(if k == VK_UP { -1 } else { 1 }, true);
            }
            VK_PRIOR | VK_NEXT if searching && !menu => {
                let page = crate::views::start::ROWS as isize;
                return self.choose_result(if k == VK_PRIOR { -page } else { page }, false);
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(Act::Result(self.st.selected)), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some((n, monitor)) = self.welcome().filter(|_| own) {
                    let next = crate::views::welcome::next(&self.st, n);
                    self.act(next, At { monitor, slot: Slot::Own, ..self.keyboard() });
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.surface(Slot::Pop).map(|p| p.rect).or(s.island(Island::Apps))).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// Another of the results. `round`: from the last one back to the first.
    fn choose_result(&mut self, by: isize, round: bool) {
        let n = self.st.results.len() as isize;
        if n == 0 || by == 0 {
            return;
        }
        let to = self.st.selected as isize + by;
        self.st.pick(if round { to.rem_euclid(n) } else { to.clamp(0, n - 1) } as usize);
        self.switch_cursor = Some(self.pointer());
        self.dirty |= topic::SEARCH;
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref()).or(self.shown.window.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        // Among the pieces of the quick settings: the one with the focus, or else the open one.
        let bead = self.focus.map(|f| f.1).filter(|s| matches!(s, Slot::Bead(_))).or_else(|| match self.panel()? {
            What::Quick(q) => q.column().map(|open| Slot::Bead(open.unwrap_or(Bead::Sound))),
            _ => None,
        });
        Some((n, [Slot::Sub, Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().chain(bead).chain([Slot::Own]).find(|s| self.screens[n].surface(*s).is_some())?))
    }
    /// Where the keyboard can go from there, in reading order: over that surface, or over all pieces of the quick settings.
    fn stops(&self, n: usize, slot: Slot) -> Vec<(Slot, Place)> {
        let s = &self.screens[n];
        let slots: Vec<Slot> = if matches!(slot, Slot::Bead(_)) { s.beads().collect() } else { vec![slot] };
        slots.into_iter().filter_map(|slot| Some((slot, s.surface(slot)?))).flat_map(|(slot, f)| f.page.order().into_iter().map(move |p| (slot, p))).collect()
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let all = self.stops(n, slot);
        if all.is_empty() {
            return;
        }
        let now = self.focus.and_then(|f| all.iter().position(|p| *p == (f.1, f.2)));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(self.screens[n].spot(p.0, p.1).map(|s| &s.0.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, all[next].0, all[next].1);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<((Slot, Place), Rect)> = self.stops(n, slot).into_iter().filter_map(|p| Some((p, self.screens[n].spot(p.0, p.1)?.1))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| self.screens[n].spot(slot, f.2)) {
            Some((_, r)) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r.offset(s.rect.x, s.rect.y),
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(((slot, p), _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Hidden)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.own().filter(|_| slot == Slot::Own).unwrap_or(s.input), r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        self.leave_game();
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Clips => toggle(self, What::Clips),
            Key::Home => toggle(self, What::Home),
            Key::Tasks => self.act(Act::Tasks, self.keyboard()),
            Key::Walls => self.act(Act::Walls, self.keyboard()),
            Key::Pin => self.pin(),
            Key::Read | Key::Snap => self.snap(if k == Key::Snap { crate::read::Ask::Shot } else { crate::read::Ask::Text }),
            Key::Quick => match self.panel() {
                Some(What::Quick(q)) if q.column().is_some() => self.close(true),
                _ => self.open(What::Quick(Quick::Main), Some(self.here()), None),
            },
            Key::Tray => {
                self.open(What::Quick(Quick::Hidden), Some(self.here()), None);
                // The icons only have places once the panel has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // Counted along the bar of the main screen, whatever the others show.
                let at = At { monitor: self.st.main, ..self.keyboard() };
                if let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, at);
                }
            }
            Key::Peek(on) => self.peek_key(on),
            Key::Tile(what, way) => self.tile_key(what, way),
            Key::Float => self.tile_float(),
            Key::Wheel(m) => self.wheel_key(m),
            // `message` has taken it already: seeing keys is no reason to leave a game.
            Key::Held(_) => {}
            Key::Holding(k) => {
                let now = Combo::in_turn(&self.st.holding, k);
                if now.len() > self.st.holding.len() {
                    self.st.refused = None;
                }
                self.st.holding = now;
                self.dirty |= topic::VIEW;
            }
            Key::Told(k) => {
                let Some(Field::Cut(c)) = self.st.field else { return };
                if k.0 == Combo::ESC {
                    return self.set_field(None);
                }
                match self.st.cfg.general.refused(c, k) {
                    Some(why) => {
                        self.st.refused = Some((k, why));
                        self.dirty |= topic::VIEW;
                    }
                    None => {
                        self.set_field(None);
                        self.set(|g| g.general.rekey(c, k));
                    }
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                self.wheel_yields();
                if self.kept == Some(true) {
                    // Those groups were left open; this is another Alt+Tab.
                    self.end_switch();
                    keys::SWITCHING.store(true, Relaxed);
                }
                let fresh = self.st.switch.is_empty();
                if fresh {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    if let Some((at, w)) = &self.st.sheet {
                        // The installer is among the others already.
                        if !self.switch_all.contains(&w.hwnd) {
                            self.switch_all.insert((*at).min(self.switch_all.len()), w.hwnd);
                        }
                    }
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.switch_put.retain(|h, _| wins::exists(*h));
                    self.st.drafts.remove(&Field::Filter);
                    self.st.sort_switch(&self.switch_all);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                    if self.glassy() && self.glass.is_none() {
                        self.glasses += 1;
                        self.glass = crate::stained::Glass::start(&self.link, self.here(), self.glasses);
                    }
                }
                self.turn_switch(if back { -1 } else { 1 }, fresh);
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                if let (Grab::Press { win, slot: Slot::Sheet, button: Button::Left, .. }, true) = (&self.grab, self.grouped()) {
                    // In the middle of a click, or of the beginning of a drag.
                    if let Some(n) = self.index(*win) {
                        self.keep_switch(n);
                    }
                }
                if self.kept.is_some() {
                    keys::SWITCHING.store(false, Relaxed);
                    self.kept = Some(true);
                } else {
                    self.take_switch();
                }
            }
        }
    }
    /// Go to the chosen window.
    fn take_switch(&mut self) {
        let to = self.st.switch.get(self.st.selected).copied();
        if let (Some(g), Some(h)) = (self.glass.as_mut().filter(|g| g.shown), to) {
            g.say(format!("take\t{h}"));
            g.shown = false;
        }
        // Nobody else gets the keyboard on the way.
        self.kept = self.kept.filter(|_| to.is_none());
        self.end_switch();
        if let Some(h) = to {
            wins::activate(h);
        }
    }
    /// The windows of the open switcher are in groups.
    fn grouped(&self) -> bool {
        self.panel() == Some(&What::Switcher) && !self.st.switch_groups.is_empty()
    }
    /// From here on the switcher is a panel like any other: it has the keyboard, and does not need Alt to stay.
    fn keep_switch(&mut self, n: usize) {
        if self.kept.is_some() {
            return;
        }
        self.kept = Some(false);
        if !self.run.hands_off {
            self.before = wins::foreground();
            win::focus(self.screens[n].input);
        }
    }
    /// Put a window in another group. Later ones of its program go there too, unless the group is about something that ends.
    fn regroup(&mut self, h: isize, key: &str) {
        self.st.put_in(h, key);
        if let (Some(id), false) = (self.st.owner.get(&h).cloned(), key.starts_with(':')) {
            self.set(|c| {
                c.general.alt_tab_groups.insert(id, key.to_string());
            });
        }
        self.st.sort_switch(&self.switch_all);
        self.dirty |= topic::VIEW;
    }
    /// Another group, with this window or still without any, and the first thing it needs is a name.
    pub fn new_group(&mut self, h: Option<isize>) {
        self.set_field(None);
        let key = self.st.new_group();
        match h {
            Some(h) => self.regroup(h, &key),
            None => self.st.sort_switch(&self.switch_all),
        }
        self.rename(key);
    }
    pub fn rename(&mut self, group: String) {
        // Another one may be half written.
        self.set_field(None);
        let Some(g) = self.st.switch_groups.iter().find(|g| g.key == group) else { return };
        let mut t = TextBox::new(&g.name);
        t.select_all();
        self.st.drafts.insert(Field::Group, t);
        self.st.renaming = Some(group);
        self.set_field(Some(Field::Group));
        self.dirty |= topic::VIEW;
    }
    /// Without a name it has its own again.
    pub fn name_group(&mut self, name: &str) {
        let Some(key) = self.st.renaming.take() else { return };
        let name: String = name.chars().take(40).collect();
        let id = vitral_core::groups::folded(&key);
        let own = !name.is_empty() && name != group_name(&key);
        self.set(|c| {
            if own {
                c.general.alt_tab_names.insert(id, name);
            } else {
                c.general.alt_tab_names.remove(&id);
            }
        });
        self.st.sort_switch(&self.switch_all);
        self.dirty |= topic::VIEW;
    }
    fn leave_name(&mut self) {
        self.st.renaming = None;
        self.set_field(None);
        self.dirty |= topic::VIEW;
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    /// Tab: the next window. In groups first the one before, as always, and then the latest of the next group.
    fn turn_switch(&mut self, by: isize, fresh: bool) {
        let groups: Vec<&Group> = self.st.switch_groups.iter().filter(|g| !g.wins.is_empty()).collect();
        if groups.is_empty() {
            return self.choose(by);
        }
        let front = self.switch_all.first();
        let to = if fresh {
            if by > 0 { self.switch_all.get(1).or(front) } else { self.switch_all.last() }
        } else {
            let here = self.st.switch.get(self.st.selected);
            let at = groups.iter().position(|g| here.is_some_and(|h| g.wins.contains(h))).unwrap_or(0);
            let next = &groups[(at as isize + by).rem_euclid(groups.len() as isize) as usize].wins;
            next.iter().find(|h| Some(*h) != front).or(next.first())
        };
        if let Some(i) = to.and_then(|h| self.st.switch.iter().position(|x| x == h)) {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    /// The next window of the same group.
    fn turn_group(&mut self, by: isize) {
        let mut first = 0;
        for g in self.st.switch_groups.iter().map(|g| &g.wins) {
            if (first..first + g.len()).contains(&self.st.selected) {
                self.st.selected = first + ((self.st.selected - first) as isize + by).rem_euclid(g.len() as isize) as usize;
                self.dirty |= topic::VIEW;
                return;
            }
            first += g.len();
        }
    }
    /// The chosen window goes to the next sort of group.
    fn move_to_group(&mut self, by: isize) {
        let Some(w) = self.st.switch.get(self.st.selected).and_then(|h| self.st.win(*h)) else { return };
        let h = w.hwnd;
        let here = self.st.switch_groups.iter().find(|g| g.wins.contains(&h)).and_then(|g| vitral_core::groups::kind_of(&g.key));
        let now = here.unwrap_or_else(|| vitral_core::groups::kind(&self.st.owner.get(&h).map_or(String::new(), |id| self.st.app_name(id).to_string()), &w.exe));
        let at = Kind::ALL.iter().position(|k| *k == now).unwrap_or(0) as isize;
        let to = Kind::ALL[(at + by).rem_euclid(Kind::ALL.len() as isize) as usize];
        self.regroup(h, vitral_core::groups::key(to));
    }
    /// While the strip is there, the chosen window is seen in its place.
    pub fn see_through(&mut self) {
        let strip = self.shown.panel.as_ref().filter(|p| p.what == What::Switcher && self.st.cfg.general.alt_tab_style == SwitchStyle::Live && !self.run.hands_off);
        let over = strip.and_then(|p| self.screen(p.monitor)).map(|s| s.show);
        // Our own settings lie on the same surface as the strip.
        let own = self.st.sheet.as_ref().map(|s| s.1.hwnd);
        let to = over.and_then(|o| Some((self.st.switch.get(self.st.selected).copied().filter(|h| Some(*h) != own)?, o)));
        if to == self.through {
            return;
        }
        match (to, self.through) {
            (Some((h, over)), _) => wins::see_through(h, over, true),
            (None, Some((h, over))) => wins::see_through(h, over, false),
            (None, None) => {}
        }
        self.through = to;
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            if self.glassy() {
                if let Some(g) = &mut self.glass {
                    g.shown = true;
                    return self.tell_glass();
                }
            }
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    fn glassy(&self) -> bool {
        self.st.cfg.general.alt_tab_style == SwitchStyle::Glass && !self.glass_failed && !self.motion.reduced
    }
    /// What the panes of glass are to show, if anything about it is new.
    pub fn tell_glass(&mut self) {
        use crate::stained::{Shown, Told};
        if !self.glass.as_ref().is_some_and(|g| g.shown) {
            return;
        }
        let page = self.st.selected / vitral_core::stained::MOST * vitral_core::stained::MOST;
        let own = self.st.sheet.as_ref().map(|s| s.1.hwnd);
        let wins = self.st.switch.iter().skip(page).take(vitral_core::stained::MOST).filter_map(|h| {
            let app = self.st.owner.get(h).cloned().unwrap_or_default();
            let name = self.st.win(*h)?.title.clone();
            Some(Shown { key: *h, icon: if own == Some(*h) { format!("{}logo", crate::icons::SHOW) } else { app }, name })
        });
        let wins = wins.collect();
        let mut words = self.st.draft(Field::Filter).to_string();
        if self.st.switch.is_empty() {
            words = [words.as_str(), tr("No windows")].iter().filter(|w| !w.is_empty()).copied().collect::<Vec<_>>().join("  \u{b7}  ");
        }
        let t = Told { monitor: self.here(), chosen: self.st.selected - page, first: page, words, wins };
        if !self.glass.as_mut().is_some_and(|g| g.say(t.line())) {
            self.glass_gone(false);
        }
    }
    pub fn glass_said(&mut self, number: u32, a: crate::stained::Answer) {
        use crate::stained::Answer;
        if self.glass.as_ref().is_none_or(|g| g.number != number) {
            return;
        }
        match a {
            Answer::Gone(well) => self.glass_gone(well),
            Answer::Take(h) => {
                if let Some(i) = self.st.switch.iter().position(|x| *x == h) {
                    self.st.selected = i;
                    self.take_switch();
                }
            }
            Answer::Close(h) if self.st.switch.contains(&h) => {
                wins::close(h);
                self.gone_from_switcher(h);
                self.after(Tick::Windows, 200);
                self.tell_glass();
            }
            Answer::Close(_) => {}
        }
    }
    /// If it was needed right now, the usual switcher takes its place.
    fn glass_gone(&mut self, well: bool) {
        let shown = self.glass.take().is_some_and(|g| g.shown);
        self.glass_failed |= !well;
        if shown && keys::SWITCHING.load(Relaxed) {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        if let Some(g) = self.glass.as_mut().filter(|g| g.shown) {
            g.say("away".into());
            g.shown = false;
        }
        self.cancel(Tick::Switcher);
        if self.panel() == Some(&What::Switcher) {
            self.close(self.kept.is_some());
        }
        self.forget_switch();
    }
    pub fn forget_switch(&mut self) {
        keys::SWITCHING.store(false, Relaxed);
        self.kept = None;
        self.st.switch.clear();
        self.st.switch_groups.clear();
        self.st.switch_new.clear();
        self.switch_all.clear();
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let shift = unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) } < 0;
        let letter = || char::from_u32(unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) } & 0xffff).filter(|c| c.is_alphanumeric() || *c == ' ');
        if self.st.field == Some(Field::Group) {
            // Alt is still held while the name is written.
            match (k, letter()) {
                (VK_ESCAPE, _) => self.leave_name(),
                (VK_RETURN, _) => self.set_field(None),
                (_, Some(c)) => {
                    let c = if shift { c.to_string() } else { c.to_lowercase().to_string() };
                    self.st.drafts.entry(Field::Group).or_default().insert(&c);
                    self.dirty |= topic::EDIT;
                }
                _ => {
                    self.edit_key(Field::Group, k, false, shift);
                }
            }
            return;
        }
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE if matches!(self.grab, Grab::Regroup) => {
                win::capture(None);
                return self.let_go();
            }
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT | VK_RIGHT => {
                let by = if k == VK_LEFT { -1 } else { 1 };
                return if shift && !self.st.switch_groups.is_empty() { self.move_to_group(by) } else { self.turn_switch(by, false) };
            }
            VK_UP | VK_DOWN if !self.st.switch_groups.is_empty() => return self.turn_group(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if self.st.cfg.general.alt_tab_style == SwitchStyle::Live || self.glass.as_ref().is_some_and(|g| g.shown) => return self.choose(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.gone_from_switcher(h);
                }
                return;
            }
            VK_RETURN => return self.take_switch(),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.take_switch();
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let Some(c) = letter() else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// The next one takes its place, and what was chosen stays chosen.
    pub fn gone_from_switcher(&mut self, h: isize) {
        let Some(at) = self.st.switch.iter().position(|x| *x == h) else { return };
        self.st.switch.remove(at);
        self.st.switch_groups.iter_mut().for_each(|g| g.wins.retain(|x| *x != h));
        let new = &self.st.switch_new;
        self.st.switch_groups.retain(|g| !g.wins.is_empty() || new.contains(&g.key));
        self.switch_all.retain(|x| *x != h);
        let past = self.st.selected > at || self.st.selected == self.st.switch.len();
        self.st.selected = self.st.selected.saturating_sub(past as usize);
        self.dirty |= topic::VIEW;
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let tiles: Vec<_> = s.page.out.spots.iter().filter(|s| matches!(s.act, Act::Window(_))).collect();
        let Some(here) = tiles.get(self.st.selected).map(|s| s.r) else { return };
        let best = tiles.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.win(*h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || vitral_core::search::score(&q, &app).max(vitral_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        // The best is the latest that fits, wherever its group stands.
        let best = v.first().copied();
        self.st.switch = v;
        self.st.selected = 0;
        // Those that were filtered out take their old places again.
        self.st.switch_groups.clear();
        self.st.sort_switch(&self.switch_all);
        self.st.selected = best.and_then(|h| self.st.switch.iter().position(|x| *x == h)).unwrap_or(0);
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    /// Files, text or a picture are at that pixel of the screens, from here or from another program. Resting on an app
    /// opens it, and they can go on into its window.
    pub fn carried(&mut self, at: (i32, i32)) {
        let n = self.screen_at(at.0, at.1);
        let here = n.and_then(|n| {
            let s = &self.screens[n];
            let (x, y) = s.point(at.0 - s.m.x, at.1 - s.m.y);
            let (slot, place) = s.hit(x, y)?;
            let wanted = match slot {
                Slot::Bar(Island::Apps) => self.st.guests.is_none(),
                Slot::Pop => matches!(self.panel(), Some(What::Windows(_))),
                Slot::Sheet => self.panel() == Some(&What::Switcher),
                _ => false,
            };
            wanted.then(|| (n, (x, y), place.and_then(|p| s.spot(slot, p)).map(|s| s.0.act.clone())))
        });
        let Some((n, p, act)) = here else { return self.carried_off() };
        self.carries = true;
        self.point(n, Some(p));
        // Until Alt is released pointing only chooses, and one that stays open waits for more.
        let to = act.and_then(|a| match a {
            Act::App(id) => Some(Rest::App(id)),
            Act::Window(h) => Some(Rest::Window(h)),
            Act::Toggle(What::Start) if self.papers() => Some(Rest::Pin),
            _ => None,
        });
        let to = to.filter(|_| self.panel() != Some(&What::Switcher) || self.kept.is_some());
        // Of several windows the pictures are shown, which pointing does already.
        let several = matches!(&to, Some(Rest::App(id)) if self.st.tasks.iter().any(|t| t.id == *id && t.windows.len() > 1));
        let to = to.filter(|_| !several);
        if matches!(to, Some(Rest::App(_) | Rest::Pin)) {
            self.cancel(Tick::Tip);
        }
        if to != self.dwell {
            self.cancel(Tick::Spring);
            if let Some(a) = &to {
                // To start something takes a little longer: one may only be passing by.
                let closed = matches!(a, Rest::App(id) if !self.st.wins.iter().any(|w| self.st.owner.get(&w.hwnd) == Some(id)));
                self.after(Tick::Spring, if closed { 1100 } else { 600 });
            }
            self.dwell = to;
        }
    }
    /// It is no longer over anything of ours that opens.
    pub fn carried_off(&mut self) {
        self.cancel(Tick::Spring);
        self.dwell = None;
        if std::mem::take(&mut self.carries) {
            if let Some(n) = self.hover.and_then(|h| self.index(h.0)) {
                self.point(n, None);
            }
        }
    }
    /// It has rested there long enough. What was opened stays noted, so that it happens once.
    pub fn spring(&mut self) {
        if !keys::dragging() && !self.run.hands_off {
            return self.carried_off();
        }
        match self.dwell.clone() {
            Some(Rest::App(id)) => self.show(&id),
            Some(Rest::Pin) => {
                let on = self.hover.and_then(|(w, s, p)| Some((self.screens[self.index(w)?].m.id, self.screens[self.index(w)?].spot(s, p?)?.1)));
                // The rest of the dock no longer opens anything: now it is about where it goes.
                self.carried_off();
                self.host(Some(self.brought.clone()));
                if let Some((monitor, from)) = on {
                    self.shown.tip = Some(Panel { what: What::Tip(tr("Let go to pin it here").into()), monitor, from });
                    self.dirty |= topic::VIEW;
                }
            }
            Some(Rest::Window(h)) => match self.st.switch.iter().position(|w| *w == h) {
                Some(i) => {
                    self.st.selected = i;
                    self.take_switch();
                }
                None => {
                    self.close(false);
                    wins::activate(h);
                }
            },
            _ => {}
        }
    }

    // Dragging from other programs.

    /// Documents or folders are being dragged. They are on their way to an app, and get pinned only where no app is.
    fn papers(&self) -> bool {
        self.brought.iter().any(|b| vitral_core::tasks::is_paper(b))
    }
    /// They have been offered a place beside the start button, and the pointer is still there.
    fn lodged(&mut self, n: usize, at: (i32, i32)) -> bool {
        let Some(new) = self.st.guests.clone() else { return false };
        let s = &self.screens[n];
        let (x, y) = s.point(at.0, at.1);
        let Some((slot @ Slot::Bar(Island::Apps), place)) = s.hit(x, y) else { return false };
        let here = match place.and_then(|p| s.spot(slot, p)).map(|s| &s.0.act) {
            // Not one that had been there already: that is an app like the others.
            Some(Act::App(id)) => new.contains(id) && !self.st.pins().contains(id),
            // The dock grew, and what was beside the start button may be under the pointer now.
            _ => true,
        };
        if let (true, Some(id)) = (here, new.iter().find(|i| !self.st.pins().contains(i))) {
            self.make_room(n, id, 0.0);
        }
        here
    }

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        if self.st.disc.is_some() {
            return self.wheel_over(n, at);
        }
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let pixel = (self.screens[n].m.x + x, self.screens[n].m.y + y);
                if !self.papers() {
                    self.bring(self.brought.clone(), pixel);
                } else if !self.lodged(n, (x, y)) {
                    self.host(None);
                }
                self.carried(pixel);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(x, y), Some((Slot::Bar(Island::Pill), _)));
                if on_pill && self.keeps && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                // Those leave when the pointer does, as without anything in hand.
                if !matches!(self.panel(), Some(What::Windows(_))) {
                    self.cancel(Tick::Unhover);
                }
            }
            None => {
                self.carried_off();
                self.host(None);
                self.after(Tick::Unhover, 350)
            }
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use vitral_core::stash::StashKind;
        if self.st.disc.is_some() {
            return self.wheel_drop();
        }
        self.carried_off();
        self.hide_tip();
        // Let go of too early, on the way to a window.
        if matches!(self.panel(), Some(What::Switcher | What::Windows(_))) {
            return self.after(Tick::Unhover, 350);
        }
        if self.take_in() {
            // On the dock it is pinned, not kept.
        } else if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}

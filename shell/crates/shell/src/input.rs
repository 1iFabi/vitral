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
use smooth_core::config::{Bar, Island};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, util, wins};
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
    Icon(String, std::rc::Rc<smooth_compose::Bitmap>),
    /// Something found by the search, on its way to the bar: its name there and its picture.
    Pin(String, std::rc::Rc<smooth_compose::Bitmap>),
    /// An empty part of an island, which may still become a drag.
    Bare { island: Island, x: f32, y: f32 },
    /// An island, and how far from its left side it was taken.
    Island(f32),
    /// The settings, and where on them they were taken.
    Sheet(f32, f32),
    /// Sides of the settings, where they were, and where the pointer took hold.
    Side { edge: (i8, i8), from: Rect, x: f32, y: f32 },
    /// A window hanging on the pointer by its picture.
    Window,
    /// What lies on the desktop: where it was taken, and how far from its corner that is.
    Desk { x: f32, y: f32, dx: f32, dy: f32, moved: bool },
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 6.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win || s.below(win) || s.own() == Some(win))
    }

    pub fn input(&mut self, e: Ev) {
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
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) || !self.at_edge(&self.screens[n]) {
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
                        let id = if key.contains(":\\") { smooth_platform::apps::as_pin(&key).map_or(key, |s| self.st.pin_of(&s)) } else { key };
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
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Apps && !self.st.cfg.bar.locked && self.is_island(n, Slot::Bar(*i)) => {
                        let (i, place, from) = (*i, *place, *px);
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.pick_up(n, i, from);
                        self.drag_island(x);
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
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x),
            Grab::Icon(..) => self.drag_icon(),
            Grab::Pin(..) => self.drag_pin(),
            Grab::Bare { island, x: px, y: py } => {
                if !self.st.cfg.bar.locked && (x - px).hypot(y - py) > ISLAND_DRAG {
                    let (i, from) = (*island, *px);
                    self.pick_up(n, i, from);
                    self.drag_island(x);
                }
            }
            Grab::Island(_) => self.drag_island(x),
            Grab::Sheet(dx, dy) => {
                let grip = (*dx, *dy);
                self.carry_sheet(grip);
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
                    self.screens[n].slip(&self.st, self.motion, Some((x - dx, y - dy)));
                }
            }
            Grab::Window => {}
        }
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
        let side = at.zip(hit.filter(|h| h.1 == Slot::Own)).and_then(|((x, y), _)| self.screens[n].side_of_own(x, y));
        win::cursor(match side {
            Some((0, _)) => IDC_SIZENS,
            Some((_, 0)) => IDC_SIZEWE,
            Some((a, b)) => if a == b { IDC_SIZENWSE } else { IDC_SIZENESW },
            None if hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).is_some_and(|s| s.0.role == Role::Field) => IDC_IBEAM,
            None => IDC_ARROW,
        });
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
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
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
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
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
        if let (Slot::Own, Button::Left, Some(s)) = (slot, button, self.screens[n].surface(slot)) {
            if let Some(edge) = self.screens[n].side_of_own(x, y) {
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
                    self.grab = Grab::Sheet(grip.0, grip.1);
                }
            } else if button != Button::Right {
                self.set_field(self.home_field());
                if let (Slot::Bar(island), Button::Left, true) = (slot, button, self.is_island(n, slot) && slot != Slot::Bar(Island::Apps)) {
                    win::capture(Some(h));
                    self.grab = Grab::Bare { island, x, y };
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
                self.slide(s, r, thick, x);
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
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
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
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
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
                                let pid = smooth_platform::tray::owner_pid(icon);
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
            Grab::Island(_) => self.drop_island(),
            Grab::Window => self.drop_window(),
            Grab::Desk { moved: true, .. } => self.put_down(n),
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
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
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
            Grab::Island(_) => self.drop_island(),
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Icon(..) => self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true)),
            Grab::Pin(..) => {
                self.screens.iter_mut().for_each(|s| s.let_go(self.motion, true));
                self.host(None);
            }
            Grab::Sheet(..) | Grab::Side { .. } => {}
            Grab::Desk { moved: true, .. } => (0..self.screens.len()).for_each(|n| self.put_down(n)),
            Grab::Text(..) | Grab::Desk { .. } | Grab::Bare { .. } => {}
        }
    }
    fn put_down(&mut self, n: usize) {
        if let Some(at) = self.screens[n].slip(&self.st, self.motion, None) {
            self.set(|c| c.widgets.at = Some(at));
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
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
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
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
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(smooth_platform::media::Cmd::Seek(t.position));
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
    fn pick_up(&mut self, n: usize, i: Island, x: f32) {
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
        let held = crate::layout::Held { island: i, monitor: s.m.id, x: r.x, was, down: false };
        // Whoever moves one has a mind of their own: all stay where they are now, and this one moves.
        if let Some((mode, places)) = s.frozen(&self.st, &held) {
            self.set(|c| {
                c.bar.places.insert(mode, places);
                c.bar.balance = smooth_core::config::Balance::Free;
            });
        }
        self.shown.held = Some(held);
        self.grab = Grab::Island((x - r.x).clamp(0.0, r.w));
    }
    /// The settings follow the pointer, also to another screen.
    fn carry_sheet(&mut self, (dx, dy): (f32, f32)) {
        let (x, y) = self.last;
        let on = |m: &smooth_platform::util::Monitor| (m.x..m.x + m.w).contains(&x) && (m.y..m.y + m.h).contains(&y);
        let Some(k) = self.screens.iter().position(|s| on(&s.m)) else { return };
        let (id, (x, y)) = (self.screens[k].m.id, self.screens[k].point(x - self.screens[k].m.x, y - self.screens[k].m.y));
        let to = (x - dx, y - dy);
        self.shown.sheet = Some(to);
        let Some(p) = &mut self.shown.window else { return };
        if p.monitor == id {
            self.screens[k].shift(&self.st, self.motion, to, None);
        } else {
            p.monitor = id;
            self.fronting = true;
            self.dirty |= topic::VIEW;
        }
    }
    fn drag_island(&mut self, x: f32) {
        if let (Grab::Island(dx), Some(h)) = (&self.grab, &mut self.shown.held) {
            h.x = x - dx;
            self.dirty |= topic::VIEW;
        }
    }
    /// It stays where it is let go.
    fn drop_island(&mut self) {
        let Some(h) = self.shown.held.take() else { return };
        self.dirty |= topic::VIEW;
        if let Some((mode, places)) = self.screen(h.monitor).map(|s| s.settled(&self.st, &h)) {
            self.set(|c| {
                c.bar.places.insert(mode, places);
            });
        }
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
            }
            return;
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
    fn louder(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.dirty |= topic::SOUND;
    }
    fn volume_shown(&mut self) {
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
        if self.shown.menu.is_some() {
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
                    // The news close with their own button, not by accident.
                    _ if own && self.welcome().is_some_and(|(n, _)| crate::views::welcome::is_news(n)) => {}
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
        Some((n, [Slot::Sub, Slot::Menu, Slot::Sheet, Slot::Pop, Slot::Own].into_iter().find(|s| self.screens[n].surface(*s).is_some())?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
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
        if let Some((p, _)) = best {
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
            Key::Tasks => self.act(Act::Tasks, self.keyboard()),
            Key::Walls => self.act(Act::Walls(true), self.keyboard()),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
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
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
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
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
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
            q.is_empty() || smooth_core::search::score(&q, &app).max(smooth_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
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

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let pixel = (self.screens[n].m.x + x, self.screens[n].m.y + y);
                self.bring(self.brought.clone(), pixel);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(x, y), Some((Slot::Bar(Island::Pill), _)));
                if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => {
                self.host(None);
                self.after(Tick::Unhover, 350)
            }
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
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

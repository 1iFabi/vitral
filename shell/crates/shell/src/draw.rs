//! Drawing on a picture: it lies on the darkened screen with a bar of pens and colours beside it. Part of the process
//! in `read.rs`.
use crate::read::{blend, blend_at, canvas, drop_canvas, glass, held, inside, let_go, Mode, Patch};
use crate::ui::g;
use crate::win;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use vitral_compose::{Align, Gfx, Painter, TextStyle};
use vitral_core::color::{rgb, Color};
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};
use vitral_platform::image::{scaled, Pixels};
use vitral_platform::util::id;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_Z};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Pen,
    Marker,
    Arrow,
    Box,
    Text,
}
impl Tool {
    const ALL: [Tool; 5] = [Tool::Pen, Tool::Marker, Tool::Arrow, Tool::Box, Tool::Text];
    fn name(self) -> &'static str {
        match self {
            Tool::Pen => tr("Pen"),
            Tool::Marker => tr("Highlighter"),
            Tool::Arrow => tr("Arrow"),
            Tool::Box => tr("Box"),
            Tool::Text => tr("Write"),
        }
    }
    /// Its sign, 20 by 20, with the line of those in the bar of the screenshots.
    fn sign(self, p: &Painter, (x, y): (f32, f32), ink: Color) {
        let line = |of: &[(f32, f32)]| p.line(&of.iter().map(|q| (x + q.0, y + q.1)).collect::<Vec<_>>(), 1.5, false, ink);
        match self {
            Tool::Pen => pencil(p, (x, y), ink),
            Tool::Marker => {
                line(&[(6.5, 9.5), (12.5, 3.0), (16.5, 7.0), (10.5, 13.5), (6.5, 13.5), (6.5, 9.5)]);
                line(&[(3.5, 17.0), (16.5, 17.0)]);
            }
            Tool::Arrow => {
                line(&[(4.0, 16.0), (16.0, 4.0)]);
                line(&[(8.0, 4.0), (16.0, 4.0), (16.0, 12.0)]);
            }
            Tool::Box => p.stroke(rect(x + 2.5, y + 4.0, 15.0, 12.0), 2.5, 1.5, ink),
            Tool::Text => Mode::Text.sign(p, (x, y), ink),
        }
    }
}
pub fn pencil(p: &Painter, (x, y): (f32, f32), ink: Color) {
    let line = |of: &[(f32, f32)]| p.line(&of.iter().map(|q| (x + q.0, y + q.1)).collect::<Vec<_>>(), 1.5, false, ink);
    line(&[(3.5, 16.5), (4.5, 12.5), (13.5, 3.5), (16.5, 6.5), (7.5, 15.5), (3.5, 16.5)]);
    line(&[(11.25, 5.75), (14.25, 8.75)]);
}

fn inks() -> [(Color, &'static str); 8] {
    [
        (rgb(0xff3b30), tr("Red")),
        (rgb(0xff9500), tr("Orange")),
        (rgb(0xffd60a), tr("Yellow")),
        (rgb(0x30c553), tr("Green")),
        (rgb(0x1e8bff), tr("Blue")),
        (rgb(0xff5fa2), tr("Pink")),
        (rgb(0xffffff), tr("White")),
        (rgb(0x15171c), tr("Black")),
    ]
}
/// How thick the lines are and how large the letters, in units of the interface.
const WIDTHS: [(f32, f32); 3] = [(2.5, 18.0), (5.0, 28.0), (9.0, 44.0)];

/// Something drawn. Places and sizes are pixels of the picture, so that it comes out as sharp as the picture is.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    tool: Tool,
    ink: Color,
    width: f32,
    size: f32,
    at: Vec<(f32, f32)>,
    text: String,
}
impl Mark {
    fn from(&self) -> (f32, f32) {
        self.at[0]
    }
    fn to(&self) -> (f32, f32) {
        self.at[self.at.len() - 1]
    }
    /// A click that slipped is no arrow, and nothing was written yet.
    fn worth(&self) -> bool {
        let ((a, b), (c, d)) = (self.from(), self.to());
        match self.tool {
            Tool::Pen | Tool::Marker => true,
            Tool::Arrow | Tool::Box => (a - c).hypot(b - d) > self.width * 2.0,
            Tool::Text => !self.text.trim().is_empty(),
        }
    }
    fn tall(&self) -> f32 {
        (self.size * 1.3).ceil()
    }
    fn lines(&self) -> impl Iterator<Item = &str> {
        self.text.split('\n')
    }
    /// How long its tip is: with the line, but never more than most of the arrow.
    fn tip(&self) -> f32 {
        let ((a, b), (c, d)) = (self.from(), self.to());
        (self.width * 4.5).min((a - c).hypot(b - d) * 0.6)
    }
    /// What it can cover.
    fn room(&self, gfx: &Gfx) -> Rect {
        if self.tool == Tool::Text {
            let wide = self.lines().map(|l| gfx.shared.measure(l, self.size, WEIGHT, None).0).fold(0.0, f32::max);
            return rect(self.from().0, self.from().1, wide, self.tall() * self.lines().count() as f32).inset(-self.size / 3.0, -self.size / 3.0);
        }
        let over = |f: fn(f32, f32) -> f32, of: fn(&(f32, f32)) -> f32, start| self.at.iter().map(of).fold(start, f);
        let (l, t) = (over(f32::min, |p| p.0, f32::MAX), over(f32::min, |p| p.1, f32::MAX));
        let (r, b) = (over(f32::max, |p| p.0, f32::MIN), over(f32::max, |p| p.1, f32::MIN));
        let more = if self.tool == Tool::Arrow { self.tip() + self.width } else { self.width * if self.tool == Tool::Marker { 2.0 } else { 1.0 } } + 2.0;
        rect(l, t, r - l, b - t).inset(-more, -more)
    }
    fn paint(&self, p: &Painter, (x, y): (f32, f32), caret: bool) {
        let move_ = |q: &(f32, f32)| (q.0 - x, q.1 - y);
        match self.tool {
            Tool::Pen | Tool::Marker => {
                let at: Vec<_> = self.at.iter().map(move_).collect();
                let (w, ink) = if self.tool == Tool::Marker { (self.width * 3.6, self.ink.alpha(0.42)) } else { (self.width, self.ink) };
                p.line(&at, w, true, ink);
            }
            Tool::Arrow => {
                let (a, b) = (move_(&self.from()), move_(&self.to()));
                let way = (b.1 - a.1).atan2(b.0 - a.0);
                let side = |turn: f32| (b.0 - self.tip() * (way + turn).cos(), b.1 - self.tip() * (way + turn).sin());
                p.line(&[a, b], self.width, false, self.ink);
                p.line(&[side(0.6), b, side(-0.6)], self.width, false, self.ink);
            }
            Tool::Box => {
                let (a, b) = (move_(&self.from()), move_(&self.to()));
                let r = rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()).inset(-self.width / 2.0, -self.width / 2.0);
                p.stroke(r, self.width * 1.5, self.width, self.ink);
            }
            Tool::Text => {
                let (x, y) = move_(&self.from());
                // An edge of the other kind, so that it can be read on anything.
                let edge = if self.ink.luminance() > 0.4 { rgb(0x15171c) } else { Color::WHITE };
                let far = (self.size / 18.0).max(1.0);
                let round = (0..12).map(|i| (i as f32 / 12.0 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| (s * far, c * far, edge));
                let passes: Vec<_> = round.chain([(0.0, 0.0, self.ink)]).collect();
                for (dx, dy, color) in passes {
                    for (i, l) in self.lines().enumerate() {
                        let w = p.measure(l, self.size, WEIGHT) + self.size;
                        p.text(l, rect(x + dx, y + dy + i as f32 * self.tall(), w, self.tall()), TextStyle { size: self.size, weight: WEIGHT, align: Align::Left, color, wrap: false });
                    }
                }
                if caret {
                    let last = self.lines().last().unwrap_or("");
                    let at = y + (self.lines().count() - 1) as f32 * self.tall();
                    let w = (self.size / 12.0).max(1.5);
                    let r = rect(x + p.measure(last, self.size, WEIGHT) + w, at + self.tall() * 0.12, w, self.tall() * 0.76);
                    p.fill(r.inset(-1.0, -1.0), 0.0, edge);
                    p.fill(r, 0.0, self.ink);
                }
            }
        }
    }
}
const WEIGHT: u16 = 650;

/// It as it lies on a picture `size` pixels large that shows at `zoom`; `None` if none of it is on there.
fn print(gfx: &Gfx, m: &Mark, zoom: f32, size: (i32, i32), caret: bool) -> Option<Patch> {
    let r = m.room(gfx);
    let (l, t) = (((r.x * zoom).floor() as i32).max(0), ((r.y * zoom).floor() as i32).max(0));
    let (right, bottom) = (((r.right() * zoom).ceil() as i32).min(size.0), ((r.bottom() * zoom).ceil() as i32).min(size.1));
    let (w, h) = (right - l, bottom - t);
    if w <= 0 || h <= 0 {
        return None;
    }
    let bgra = gfx.offscreen(w as u32, h as u32, zoom, |p| m.paint(p, (l as f32 / zoom, t as f32 / zoom), caret)).inspect_err(|e| eprintln!("drawing: {e}")).ok()?;
    let dc = unsafe { held(&Pixels { w: w as u32, h: h as u32, bgra }) }?;
    Some(Patch { dc, at: RECT { left: l, top: t, right, bottom } })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Tool(Tool),
    Ink(usize),
    Width(usize),
    Undo,
    Done,
    Close,
    /// The bar between them.
    Bar,
}
const HEIGHT: f32 = 44.0;
const PAD: f32 = 4.0;
const SIZE: f32 = 14.0;
/// Where everything is on the bar, the lines between its groups, and how wide it gets.
fn lay(done: f32) -> (Vec<(Spot, Rect)>, Vec<f32>, f32) {
    let (mut x, h, mut all, mut lines) = (PAD, HEIGHT - 2.0 * PAD, vec![], vec![]);
    let groups: [(Vec<Spot>, f32); 5] = [
        (Tool::ALL.map(Spot::Tool).to_vec(), 38.0),
        ((0..inks().len()).map(Spot::Ink).collect(), 28.0),
        ((0..WIDTHS.len()).map(Spot::Width).collect(), 30.0),
        (vec![Spot::Undo, Spot::Close], h),
        (vec![Spot::Done], done.ceil() + 50.0),
    ];
    for (i, (spots, w)) in groups.into_iter().enumerate() {
        match i {
            0 => {}
            4 => x += 4.0,
            _ => {
                x += 6.0;
                lines.push(x);
                x += 7.0;
            }
        }
        for s in spots {
            all.push((s, rect(x, PAD, w, h)));
            x += w;
        }
    }
    (all, lines, x + PAD)
}

/// Everything there is while somebody draws. Places are pixels, counted from the corner of the window.
struct Desk {
    gfx: Rc<Gfx>,
    dark: HDC,
    /// The picture as it shows, with and without what was drawn.
    plain: HDC,
    shown: HDC,
    /// Where it lies.
    at: RECT,
    zoom: f32,
    marks: Vec<Mark>,
    live: Option<(Mark, Option<Patch>)>,
    tool: Tool,
    /// The colour of the highlighter and that of the others.
    inks: [usize; 2],
    width: usize,
    scale: f32,
    spots: Vec<(Spot, Rect)>,
    lines: Vec<f32>,
    bar: Patch,
    over: Option<Spot>,
    pressed: Option<Spot>,
    drawing: bool,
    tip: Option<Patch>,
    screen: RECT,
    done: bool,
}
thread_local! {
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
}
fn moved(r: &RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}
/// Below the picture, above it, or on it where there is no room.
fn beside(pic: &RECT, screen: &RECT, (w, h): (i32, i32), gap: i32) -> RECT {
    let x = ((pic.left + pic.right - w) / 2).min(screen.right - w - gap).max(screen.left + gap.min((screen.right - screen.left - w).max(0) / 2));
    let y = match () {
        _ if pic.bottom + 2 * gap + h <= screen.bottom => pic.bottom + gap,
        _ if pic.top - 2 * gap - h >= screen.top => pic.top - gap - h,
        _ => pic.bottom.min(screen.bottom) - gap - h,
    };
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
impl Desk {
    fn ink(&self) -> usize {
        self.inks[(self.tool == Tool::Marker) as usize]
    }
    fn size(&self) -> (i32, i32) {
        (self.at.right - self.at.left, self.at.bottom - self.at.top)
    }
    fn spot(&self, (x, y): (i32, i32)) -> Option<Spot> {
        if self.drawing || !inside(&self.bar.at, (x, y)) {
            return None;
        }
        let (x, y) = ((x - self.bar.at.left) as f32 / self.scale, (y - self.bar.at.top) as f32 / self.scale);
        Some(self.spots.iter().find(|(_, r)| r.contains(x, y)).map_or(Spot::Bar, |s| s.0))
    }
    fn on_picture(&self, (x, y): (i32, i32)) -> (f32, f32) {
        ((x - self.at.left) as f32 / self.zoom, (y - self.at.top) as f32 / self.zoom)
    }
    fn new_mark(&self, at: (f32, f32)) -> Mark {
        let (width, size) = WIDTHS[self.width];
        let k = self.scale / self.zoom;
        let size = size * k;
        // The pointer is in the middle of the first line.
        let at = if self.tool == Tool::Text { (at.0, at.1 - size * 0.65) } else { at };
        Mark { tool: self.tool, ink: inks()[self.ink()].0, width: width * k, size, at: vec![at], text: String::new() }
    }
    fn refresh(&mut self) {
        let size = self.size();
        if let Some((m, p)) = &mut self.live {
            *p = print(&self.gfx, m, self.zoom, size, m.tool == Tool::Text);
        }
    }
    /// What is being drawn or written is finished.
    fn settle(&mut self) {
        self.drawing = false;
        let Some((m, _)) = self.live.take() else { return };
        if m.worth() {
            if let Some(p) = print(&self.gfx, &m, self.zoom, self.size(), false) {
                unsafe { blend(self.shown, &p) };
            }
            self.marks.push(m);
        }
    }
    fn undo(&mut self) {
        // What is being written goes first.
        if self.live.take().is_none() {
            self.marks.pop();
        }
        self.drawing = false;
        let (w, h) = self.size();
        unsafe {
            let _ = BitBlt(self.shown, 0, 0, w, h, Some(self.plain), 0, 0, SRCCOPY);
        }
        for m in &self.marks {
            if let Some(p) = print(&self.gfx, m, self.zoom, (w, h), false) {
                unsafe { blend(self.shown, &p) };
            }
        }
    }
    fn press(&mut self, s: Spot) {
        match s {
            Spot::Tool(t) => {
                self.settle();
                self.tool = t;
            }
            Spot::Ink(i) => self.inks[(self.tool == Tool::Marker) as usize] = i,
            Spot::Width(i) => self.width = i,
            Spot::Undo => self.undo(),
            Spot::Done => {
                self.settle();
                self.done = true;
            }
            Spot::Close | Spot::Bar => {}
        }
        // Text that is being written takes the new colour and size.
        if matches!(s, Spot::Ink(_) | Spot::Width(_)) {
            let (ink, size) = (inks()[self.ink()].0, WIDTHS[self.width].1 * self.scale / self.zoom);
            if let Some((m, _)) = &mut self.live {
                (m.ink, m.size) = (ink, size);
            }
            self.refresh();
        }
    }
    fn paint_bar(&mut self) {
        let (w, h) = (self.bar.at.right - self.bar.at.left, self.bar.at.bottom - self.bar.at.top);
        let rest = rgb(0xbcc1cc);
        let drawn = self.gfx.offscreen(w as u32, h as u32, self.scale, |p| {
            let a = p.area();
            glass(p, a, 0.96);
            for x in &self.lines {
                p.fill(rect(*x, a.cy() - 9.0, 1.0, 18.0), 0.0, Color::WHITE.alpha(0.2));
            }
            for (s, r) in &self.spots {
                let over = self.over == Some(*s);
                let on = match s {
                    Spot::Tool(t) => *t == self.tool,
                    Spot::Width(i) => *i == self.width,
                    _ => false,
                };
                let ink = if on || over { Color::WHITE } else { rest };
                let back = if on { 0.17 } else { 0.08 };
                if (on || over) && !matches!(s, Spot::Ink(_) | Spot::Done) {
                    p.fill(r.center(r.w - if matches!(s, Spot::Tool(_)) { 2.0 } else { 0.0 }, if matches!(s, Spot::Width(_)) { r.w } else { r.h }), r.h / 2.0, Color::WHITE.alpha(back));
                }
                match s {
                    Spot::Tool(t) => t.sign(p, (r.cx() - 10.0, r.cy() - 10.0), ink),
                    Spot::Ink(i) => {
                        let chosen = *i == self.ink();
                        p.circle(r.cx(), r.cy(), if chosen { 7.0 } else if over { 9.5 } else { 8.5 }, inks()[*i].0);
                        // Black would be lost on the dark bar.
                        if *i == 7 && !chosen {
                            p.arc(r.cx(), r.cy(), 8.5, 1.0, 0.0, 1.0, Color::WHITE.alpha(0.5));
                        }
                        if chosen {
                            p.arc(r.cx(), r.cy(), 10.5, 1.75, 0.0, 1.0, Color::WHITE);
                        }
                    }
                    Spot::Width(i) => p.circle(r.cx(), r.cy(), [2.0, 3.5, 5.5][*i], ink),
                    Spot::Undo => p.icon(g::UNDO, *r, 15.0, if self.marks.is_empty() && self.live.is_none() { rest.alpha(0.4) } else { ink }),
                    Spot::Close => p.icon(g::CLOSE, *r, 13.0, ink),
                    Spot::Done => {
                        let dark = rgb(0x151b29);
                        p.fill(*r, r.h / 2.0, Color::WHITE.alpha(if over { 1.0 } else { 0.9 }));
                        p.icon(g::CHECK, rect(r.x + 12.0, r.y, 16.0, r.h), 14.0, dark);
                        p.text(tr("Done"), rect(r.x + 34.0, r.y, r.w - 40.0, r.h), TextStyle { size: SIZE, weight: 600, align: Align::Left, color: dark, wrap: false });
                    }
                    Spot::Bar => {}
                }
            }
        });
        if let Some(dc) = drawn.ok().and_then(|bgra| unsafe { held(&Pixels { w: w as u32, h: h as u32, bgra }) }) {
            unsafe { let_go(self.bar.dc) };
            self.bar.dc = dc;
        }
    }
    /// The name of what is pointed at, over it.
    fn paint_tip(&mut self) {
        self.tip = None;
        let Some((s, r)) = self.spots.iter().find(|s| Some(s.0) == self.over) else { return };
        let name = match s {
            Spot::Tool(t) => tr(t.name()),
            Spot::Ink(i) => inks()[*i].1,
            Spot::Width(i) => [tr("Thin"), tr("Medium"), tr("Thick")][*i],
            Spot::Undo => tr("Undo"),
            Spot::Close => tr("Cancel"),
            Spot::Done | Spot::Bar => return,
        };
        let k = self.scale;
        let Some(mut p) = crate::read::label(&self.gfx, name, k) else { return };
        let (w, h) = (p.at.right, p.at.bottom);
        let x = (self.bar.at.left + (r.cx() * k) as i32 - w / 2).clamp(self.screen.left, (self.screen.right - w).max(self.screen.left));
        let gap = (6.0 * k) as i32;
        let y = if self.bar.at.top - gap - h >= self.screen.top { self.bar.at.top - gap - h } else { self.bar.at.bottom + gap };
        p.at = moved(&p.at, x, y);
        self.tip = Some(p);
    }
    fn live_at(&self) -> Option<RECT> {
        self.live.as_ref()?.1.as_ref().map(|p| moved(&p.at, self.at.left, self.at.top))
    }
    fn places(&self) -> [Option<RECT>; 2] {
        [self.live_at(), self.tip.as_ref().map(|t| t.at)]
    }
    unsafe fn paint(&self, to: HDC, r: &RECT) {
        unsafe {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w <= 0 || h <= 0 {
                return;
            }
            let (dc, was) = canvas(to, (w, h));
            let _ = SetViewportOrgEx(dc, -r.left, -r.top, None);
            let _ = BitBlt(dc, r.left, r.top, w, h, Some(self.dark), r.left, r.top, SRCCOPY);
            let (pw, ph) = self.size();
            // A dark picture has to end somewhere too.
            let edge = CreateSolidBrush(COLORREF(0x7a7069));
            FillRect(dc, &RECT { left: self.at.left - 1, top: self.at.top - 1, right: self.at.right + 1, bottom: self.at.bottom + 1 }, edge);
            let _ = DeleteObject(edge.into());
            let _ = BitBlt(dc, self.at.left, self.at.top, pw, ph, Some(self.shown), 0, 0, SRCCOPY);
            if let Some((_, Some(p))) = &self.live {
                blend_at(dc, p, (self.at.left, self.at.top));
            }
            blend(dc, &self.bar);
            if let Some(t) = &self.tip {
                blend(dc, t);
            }
            let _ = SetViewportOrgEx(dc, 0, 0, None);
            let _ = BitBlt(to, r.left, r.top, w, h, Some(dc), 0, 0, SRCCOPY);
            drop_canvas(dc, was);
        }
    }
}

/// Change something, and have painted at once what looks different now.
unsafe fn change(h: HWND, f: impl FnOnce(&mut Desk)) {
    let all = DESK.with(|d| {
        let mut d = d.try_borrow_mut().ok()?;
        let d = d.as_mut()?;
        let look = |d: &Desk| (d.over, d.tool, d.inks, d.width, d.marks.is_empty() && d.live.is_none());
        let (was, marks, mut all) = (look(d), d.marks.len(), d.places().to_vec());
        f(d);
        if look(d) != was {
            d.paint_bar();
            all.push(Some(d.bar.at));
            if d.over != was.0 {
                d.paint_tip();
            }
        }
        if d.marks.len() < marks {
            all.push(Some(d.at));
        }
        all.extend(d.places());
        Some((all, d.done))
    });
    let Some((all, done)) = all else { return };
    unsafe {
        for r in all.into_iter().flatten() {
            let _ = InvalidateRect(Some(h), Some(&r), false);
        }
        let _ = UpdateWindow(h);
        if done {
            PostQuitMessage(0);
        }
    }
}
fn ask<T>(f: impl FnOnce(&mut Desk) -> T) -> Option<T> {
    DESK.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}
fn write(d: &mut Desk, c: char) {
    if let Some((m, _)) = d.live.as_mut().filter(|l| l.0.tool == Tool::Text) {
        match c {
            '\u{8}' => drop(m.text.pop()),
            c if c >= ' ' && c != '\u{7f}' => m.text.push(c),
            _ => return,
        }
        d.refresh();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let at = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match m {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                ask(|s| s.paint(dc, &p.rcPaint));
                let _ = EndPaint(h, &p);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => {
                let mut p = POINT::default();
                let _ = (GetCursorPos(&mut p), ScreenToClient(h, &mut p));
                let c = ask(|s| match s.spot((p.x, p.y)) {
                    Some(Spot::Bar) => IDC_ARROW,
                    Some(_) => IDC_HAND,
                    None if s.drawing => IDC_CROSS,
                    None if !inside(&s.at, (p.x, p.y)) => IDC_ARROW,
                    None if s.tool == Tool::Text => IDC_IBEAM,
                    None => IDC_CROSS,
                });
                if let Ok(c) = LoadCursorW(None, c.unwrap_or(IDC_ARROW)) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                change(h, |s| {
                    s.pressed = s.spot(at);
                    if s.pressed.is_some() {
                        return;
                    }
                    s.settle();
                    if inside(&s.at, at) {
                        s.live = Some((s.new_mark(s.on_picture(at)), None));
                        s.drawing = s.tool != Tool::Text;
                        s.over = None;
                        s.refresh();
                    }
                });
            }
            WM_MOUSEMOVE => change(h, |s| {
                if !s.drawing {
                    s.over = s.spot(at).filter(|s| *s != Spot::Bar);
                    return;
                }
                let to = s.on_picture(at);
                if let Some((m, _)) = &mut s.live {
                    match m.tool {
                        Tool::Pen | Tool::Marker => m.at.push(to),
                        _ => {
                            m.at.truncate(1);
                            m.at.push(to);
                        }
                    }
                }
                s.refresh();
            }),
            WM_LBUTTONUP => {
                let mut close = false;
                change(h, |s| {
                    if s.drawing {
                        s.settle();
                    }
                    if let Some(p) = s.pressed.take().filter(|p| s.spot(at) == Some(*p)) {
                        close = p == Spot::Close;
                        s.press(p);
                    }
                });
                let _ = ReleaseCapture();
                if close {
                    PostQuitMessage(0);
                }
            }
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        change(h, |s| write(s, c));
                    }
                }
            }
            WM_KEYDOWN if w.0 as u16 == VK_Z.0 && win::held(VK_CONTROL) => change(h, |s| s.undo()),
            WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => {
                // What is being written goes first, then all of it.
                if ask(|s| s.live.is_some()).unwrap_or(false) { change(h, |s| s.undo()) } else { PostQuitMessage(0) }
            }
            WM_KEYDOWN if w.0 as u16 == VK_RETURN.0 => change(h, |s| match &mut s.live {
                Some((m, _)) if m.tool == Tool::Text => {
                    if win::held(VK_SHIFT) {
                        m.text.push('\n');
                        s.refresh();
                    } else {
                        s.settle();
                    }
                }
                _ => s.press(Spot::Done),
            }),
            // Somebody went on to something else: what was drawn is not lost.
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => change(h, |s| s.press(Spot::Done)),
            WM_DISPLAYCHANGE => change(h, |s| s.press(Spot::Done)),
            // The bar puts itself on top now and then.
            WM_TIMER => win::raise(id(h)),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// The screen as it stands still: darkened, the corner it begins at, its size and the monitors with their scale.
pub struct Still<'a> {
    pub dark: HDC,
    pub at: (i32, i32),
    pub size: (i32, i32),
    pub screens: &'a [(RECT, f32)],
}
impl Desk {
    /// `place`: where the picture was taken. Otherwise it is shown as large as it fits, in the middle of `screen`.
    fn new(gfx: Rc<Gfx>, pic: &Pixels, place: Option<RECT>, dark: HDC, (screen, scale): (RECT, f32)) -> Result<Desk> {
        let (sw, sh) = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
        // Room for the bar below it.
        let (edge, foot) = (40.0 * scale, 84.0 * scale);
        let zoom = if place.is_some() { 1.0 } else { ((sw - 2.0 * edge) / pic.w as f32).min((sh - edge - foot) / pic.h as f32).min(2.0 * scale) };
        let (w, h) = (((pic.w as f32 * zoom).round() as i32).max(1), ((pic.h as f32 * zoom).round() as i32).max(1));
        let at = place.unwrap_or_else(|| {
            let (x, y) = (screen.left + (sw as i32 - w) / 2, screen.top + edge as i32 + ((sh - edge - foot) as i32 - h) / 2);
            RECT { left: x, top: y, right: x + w, bottom: y + h }
        });
        let large = if (w as u32, h as u32) == (pic.w, pic.h) { None } else { Some(scaled(pic, w as u32, h as u32)?) };
        let view = large.as_ref().unwrap_or(pic);
        let (plain, shown) = unsafe { (held(view).ok_or(E_FAIL)?, held(view).ok_or(E_FAIL)?) };
        let (spots, lines, wide) = lay(gfx.shared.measure(tr("Done"), SIZE, 600, None).0);
        let bar = beside(&at, &screen, ((wide * scale).ceil() as i32, (HEIGHT * scale).ceil() as i32), (12.0 * scale) as i32);
        let mut d = Desk {
            gfx, dark, plain, shown, at, zoom, marks: vec![], live: None, tool: Tool::Pen, inks: [0, 2], width: 1, scale, spots, lines,
            bar: Patch { dc: HDC::default(), at: bar }, over: None, pressed: None, drawing: false, tip: None, screen, done: false,
        };
        d.paint_bar();
        if d.bar.dc.is_invalid() { Err(E_FAIL.into()) } else { Ok(d) }
    }
}
/// Where some of the buttons are, for a hand on another thread.
#[cfg(test)]
pub static PLACES: std::sync::Mutex<Vec<(&str, (i32, i32))>> = std::sync::Mutex::new(vec![]);
/// Let somebody draw on `pic`; `None` when they put it away. `shows`: called when it is there.
pub fn on(gfx: Rc<Gfx>, pic: &Pixels, place: Option<RECT>, still: &Still, shows: impl FnOnce()) -> Result<Option<(Pixels, bool)>> {
    unsafe {
        let p = vitral_platform::util::cursor();
        let here = place.map_or((p.0 - still.at.0, p.1 - still.at.1), |r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
        let screen = still.screens.iter().find(|s| inside(&s.0, here)).or(still.screens.first()).ok_or(E_FAIL)?;
        let d = Desk::new(gfx.clone(), pic, place, still.dark, *screen)?;
        #[cfg(test)]
        PLACES.lock().unwrap().extend([("text", Spot::Tool(Tool::Text)), ("blue", Spot::Ink(4)), ("close", Spot::Close)].map(|(n, s)| {
            let r = d.spots.iter().find(|p| p.0 == s).unwrap().1;
            (n, (d.bar.at.left + (r.cx() * d.scale) as i32, d.bar.at.top + (r.cy() * d.scale) as i32))
        }));
        DESK.set(Some(d));
        let class = w!("VitralDraw");
        if RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() }) == 0 {
            return Err(Error::from_thread());
        }
        // One short of the screen, or Wallpaper Engine takes it for a game, see `win::wide`.
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, &HSTRING::from(tr("Draw on it")), WS_POPUP, still.at.0, still.at.1, still.size.0 - 1, still.size.1, None, None, None, None)?;
        let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(h);
        win::focus(id(h));
        shows();
        SetTimer(Some(h), 1, 250, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // First of all: a window that goes away is told that somebody went on to something else, and would be done.
        let d = DESK.take();
        // Gone before the rest, so that nobody waits in front of a still picture.
        let _ = ShowWindow(h, SW_HIDE);
        let Some(d) = d.filter(|d| d.done) else { return Ok(None) };
        let out = finish(&gfx, pic, &d.marks).ok_or(E_FAIL)?;
        let _ = (let_go(d.plain), let_go(d.shown));
        Ok(Some((out, !d.marks.is_empty())))
    }
}
/// The picture in its own size with all that was drawn.
fn finish(gfx: &Gfx, pic: &Pixels, marks: &[Mark]) -> Option<Pixels> {
    unsafe {
        let size = (pic.w as i32, pic.h as i32);
        let dc = held(pic)?;
        let all = marks.iter().all(|m| m.room(gfx).w <= 0.0 || print(gfx, m, 1.0, size, false).is_none_or(|p| blend(dc, &p)));
        let out = crate::read::cut(dc, RECT { left: 0, top: 0, right: size.0, bottom: size.1 });
        let_go(dc);
        out.filter(|_| all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;
    fn desk(pic: &Pixels, place: Option<RECT>, screen: (RECT, f32)) -> Desk {
        unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA });
            let dc = GetDC(None);
            let size = (screen.0.right, screen.0.bottom);
            let dark = canvas(dc, size).0;
            FillRect(dark, &screen.0, CreateSolidBrush(COLORREF(0x2a1d14)));
            ReleaseDC(None, dc);
            Desk::new(Gfx::new().unwrap(), pic, place, dark, screen).unwrap()
        }
    }
    fn mark(d: &mut Desk, t: Tool, at: &[(f32, f32)], text: &str) {
        d.press(Spot::Tool(t));
        let mut m = d.new_mark(at[0]);
        m.at.extend(&at[1..]);
        m.text = text.into();
        d.live = Some((m, None));
        d.refresh();
    }
    fn bytes(d: &Desk) -> Vec<u8> {
        let (w, h) = d.size();
        unsafe { crate::read::cut(d.shown, RECT { left: 0, top: 0, right: w, bottom: h }) }.unwrap().bgra
    }
    const SCREEN: (RECT, f32) = (RECT { left: 0, top: 0, right: 1400, bottom: 900 }, 1.0);
    #[test]
    fn the_bar_lies_where_there_is_room() {
        let (s, bar) = (SCREEN.0, (700, 44));
        let r = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
        assert_eq!(beside(&r(400, 200, 900, 600), &s, bar, 12).top, 612);
        assert_eq!(beside(&r(400, 200, 900, 880), &s, bar, 12).bottom, 188);
        assert_eq!(beside(&s, &s, bar, 12).bottom, 888, "on a picture of the whole screen");
        let b = beside(&r(0, 200, 60, 300), &s, bar, 12);
        assert!(b.left == 12 && beside(&r(1390, 200, 1400, 300), &s, bar, 12).right == 1388);
        let (all, _, w) = lay(40.0);
        assert!(all.windows(2).all(|p| p[1].1.x >= p[0].1.right()) && w - all.last().unwrap().1.right() == PAD);
    }
    #[test]
    fn what_is_drawn_can_be_taken_back_and_lands_on_the_picture() {
        let pic = Pixels { w: 600, h: 400, bgra: [200, 190, 180, 255].repeat(240_000) };
        for place in [Some(RECT { left: 100, top: 100, right: 700, bottom: 500 }), None] {
            let mut d = desk(&pic, place, SCREEN);
            let clean = bytes(&d);
            for (t, text) in [(Tool::Pen, ""), (Tool::Marker, ""), (Tool::Arrow, ""), (Tool::Box, ""), (Tool::Text, "ñandú\n2")] {
                mark(&mut d, t, &[(100.0, 100.0), (200.0, 150.0)], text);
                assert_eq!(bytes(&d), clean, "not before it is finished");
                d.settle();
                assert!(bytes(&d) != clean && d.marks.len() == 1, "{t:?}");
                let out = finish(&d.gfx, &pic, &d.marks).unwrap();
                assert_eq!((out.w, out.h), (600, 400));
                assert!(out.bgra != pic.bgra && out.bgra.chunks(4).all(|p| p[3] == 255));
                assert_eq!(out.bgra[300 * 2400..], pic.bgra[300 * 2400..], "the rest stays as it was");
                d.undo();
                assert!(bytes(&d) == clean && d.marks.is_empty(), "{t:?}");
            }
            // A click that slipped, nothing written, and something beyond the edge.
            mark(&mut d, Tool::Arrow, &[(10.0, 10.0), (11.0, 10.0)], "");
            d.settle();
            mark(&mut d, Tool::Text, &[(10.0, 10.0)], " ");
            d.settle();
            assert!(d.marks.is_empty());
            mark(&mut d, Tool::Pen, &[(-90.0, -90.0), (-50.0, -50.0)], "");
            d.settle();
            assert_eq!(finish(&d.gfx, &pic, &d.marks).unwrap().bgra, pic.bgra);
        }
    }
    #[test]
    fn it_looks_the_same_every_time_it_is_painted() {
        let pic = Pixels { w: 600, h: 400, bgra: vec![255; 960_000] };
        let mut d = desk(&pic, None, SCREEN);
        mark(&mut d, Tool::Text, &[(20.0, 40.0)], "hola");
        d.over = Some(Spot::Undo);
        d.paint_tip();
        let look = |d: &Desk| unsafe {
            let dc = GetDC(None);
            let to = canvas(dc, (1400, 900)).0;
            ReleaseDC(None, dc);
            d.paint(to, &SCREEN.0);
            crate::read::cut(to, SCREEN.0).unwrap().bgra
        };
        let first = look(&d);
        assert!(first == look(&d) && first == look(&d));
        d.live = None;
        assert!(first != look(&d), "the letters were there");
    }
    #[test]
    fn writing_and_its_keys() {
        let pic = Pixels { w: 600, h: 400, bgra: vec![255; 960_000] };
        let mut d = desk(&pic, None, SCREEN);
        write(&mut d, 'x');
        assert!(d.live.is_none(), "nobody writes");
        mark(&mut d, Tool::Text, &[(20.0, 40.0)], "");
        "holaa\u{8}\r\u{1b}é".chars().for_each(|c| write(&mut d, c));
        assert_eq!(d.live.as_ref().unwrap().0.text, "holaé");
        d.press(Spot::Ink(4));
        assert_eq!(d.live.as_ref().unwrap().0.ink, inks()[4].0, "while it is written its colour can change");
        d.press(Spot::Done);
        assert!(d.done && d.marks.len() == 1 && d.live.is_none());
    }
    /// To look at it, in the folder `VITRAL_HOME`, over the picture `VITRAL_PICTURE`.
    #[test]
    #[ignore = "writes pictures"]
    fn the_drawing_can_be_looked_at() {
        let home = std::path::PathBuf::from(std::env::var("VITRAL_HOME").expect("a folder"));
        let _ = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        let pic = vitral_platform::image::load(&std::env::var("VITRAL_PICTURE").expect("a picture"), 0).unwrap();
        vitral_core::i18n::set_spanish(true);
        let (w, h) = (pic.w as i32, pic.h as i32);
        for (n, scale, place) in [("large", 1.5, None), ("place", 1.0, Some(RECT { left: 260, top: 120, right: 260 + w, bottom: 120 + h }))] {
            let screen = (RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, scale);
            let mut d = desk(&pic, place, screen);
            let (w, h) = (pic.w as f32, pic.h as f32);
            let at = |x: f32, y: f32| (x * w, y * h);
            mark(&mut d, Tool::Marker, &[at(0.1, 0.2), at(0.3, 0.205), at(0.45, 0.2)], "");
            d.press(Spot::Tool(Tool::Arrow));
            mark(&mut d, Tool::Arrow, &[at(0.75, 0.75), at(0.55, 0.45)], "");
            d.press(Spot::Ink(4));
            mark(&mut d, Tool::Box, &[at(0.6, 0.1), at(0.9, 0.35)], "");
            d.press(Spot::Ink(3));
            let ring: Vec<_> = (0..40).map(|i| (i as f32 / 38.0 * 6.3).sin_cos()).map(|(s, c)| at(0.25 + s * 0.12, 0.6 + c * 0.14)).collect();
            mark(&mut d, Tool::Pen, &ring, "");
            d.press(Spot::Ink(6));
            mark(&mut d, Tool::Text, &[at(0.5, 0.82)], "Mira esto");
            d.over = Some(Spot::Tool(Tool::Marker));
            d.paint_bar();
            d.paint_tip();
            unsafe {
                let dc = GetDC(None);
                let out = canvas(dc, (1920, 1080)).0;
                d.paint(out, &screen.0);
                vitral_platform::image::save_png(&home.join(format!("draw-{n}.png")), &crate::read::cut(out, screen.0).unwrap()).unwrap();
            }
            d.settle();
            vitral_platform::image::save_png(&home.join(format!("draw-{n}-out.png")), &finish(&d.gfx, &pic, &d.marks).unwrap()).unwrap();
        }
        // The worst there is: from corner to corner of a large screen.
        let big = Pixels { w: 2560, h: 1440, bgra: vec![255; 2560 * 1440 * 4] };
        let s = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let mut d = desk(&big, Some(s), (s, 1.0));
        mark(&mut d, Tool::Pen, &(0..400).map(|i| (i as f32 * 6.4, i as f32 * 3.6)).collect::<Vec<_>>(), "");
        let t = std::time::Instant::now();
        (0..30).for_each(|_| d.refresh());
        println!("a line across the screen: {:?} each time", t.elapsed() / 30);
    }
}

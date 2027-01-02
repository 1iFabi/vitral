//! Screenshots, and copying the words in a piece of the screen: everything stands still and darkens, and a piece is
//! chosen. A process of its own, so that the pictures and the reading take no memory afterwards.
use crate::draw;
use crate::jobs::{Link, Msg};
use crate::ui::g;
use crate::win;
use std::cell::RefCell;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::rc::Rc;
use vitral_compose::{Align, Bitmap, Gfx, Painter, TextStyle};
use vitral_core::color::{rgb, Color};
use vitral_core::config::{Config, Lang};
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};
use vitral_platform::clipboard::{self, Clip};
use vitral_platform::image::{from_hbitmap, save_png, Pixels};
use vitral_platform::util::{self, id, Monitor};
use vitral_platform::{apps, ocr, wins};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{CreateMutexW, CREATE_NO_WINDOW};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The option this program is started with to be that process. Then come the accent and what to do.
pub const FLAG: &str = "--read";

/// What to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The words in a piece of the screen.
    Text,
    /// A screenshot.
    Shot,
    /// The words in a picture that is there already.
    File(String),
    /// Draw on a picture that is there already.
    Draw(String),
}
const TEXT: &str = "text";
const SHOT: &str = "shot";
const FILE: &str = "file";
const DRAW: &str = "draw";

/// What came of it. The numbers are what the process ends with.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Text(String),
    /// Put away, or one is open already.
    Dropped,
    Nothing,
    /// Windows cannot read in the languages of the user.
    Unable,
    /// Whether it is on the clipboard, and its file in the folder.
    Picture(bool, Option<String>),
    NoPicture,
}
const DROPPED: i32 = 10;
const NOTHING: i32 = 11;
const UNABLE: i32 = 12;
const PICTURE: i32 = 13;
const UNSAVED: i32 = 14;
const NO_PICTURE: i32 = 15;
const UNCOPIED: i32 = 16;

pub fn start(link: &Link, accent: Color, ask: Ask) {
    let link = link.clone();
    util::thread("reading", move || {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut c = Command::new(exe);
        c.args([FLAG, &accent.hex()]);
        match &ask {
            Ask::Text => c.arg(TEXT),
            Ask::Shot => c.arg(SHOT),
            Ask::File(p) => c.args([FILE, p.as_str()]),
            Ask::Draw(p) => c.args([DRAW, p.as_str()]),
        };
        let out = c.stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output();
        let found = match out.map(|o| (o.status.code(), o.stdout)) {
            Ok((Some(0), t)) => Found::Text(String::from_utf8_lossy(&t).into_owned()),
            Ok((Some(NOTHING), _)) => Found::Nothing,
            Ok((Some(DROPPED), _)) => Found::Dropped,
            Ok((Some(c @ (PICTURE | UNCOPIED)), p)) => Found::Picture(c == PICTURE, Some(String::from_utf8_lossy(&p).into_owned())),
            Ok((Some(UNSAVED), _)) => Found::Picture(true, None),
            Ok((Some(UNABLE), _)) => Found::Unable,
            _ if ask == Ask::Shot => Found::NoPicture,
            _ => Found::Unable,
        };
        // What ours cannot open, the program of Windows may.
        if let (Ask::Draw(p), Found::Unable | Found::NoPicture) = (&ask, &found) {
            apps::draw_on(p);
            return;
        }
        link.send(Msg::Read(found));
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Area,
    Window,
    Screen,
    Text,
}
impl Mode {
    const ALL: [Mode; 4] = [Mode::Area, Mode::Window, Mode::Screen, Mode::Text];
    fn name(self) -> &'static str {
        match self {
            Mode::Area => tr("Area"),
            Mode::Window => tr("Window"),
            Mode::Screen => tr("Screen"),
            Mode::Text => tr("Text"),
        }
    }
    /// Its sign, 20 by 20. Drawn here, so that all of them have the same line.
    pub fn sign(self, p: &Painter, (x, y): (f32, f32), ink: Color) {
        const LINE: f32 = 1.5;
        let flat = |a: f32, b: f32, at: f32| p.fill(rect(x + a - LINE / 2.0, y + at - LINE / 2.0, b - a + LINE, LINE), LINE / 2.0, ink);
        let tall = |at: f32, a: f32, b: f32| p.fill(rect(x + at - LINE / 2.0, y + a - LINE / 2.0, LINE, b - a + LINE), LINE / 2.0, ink);
        let frame = |a: f32, b: f32, w: f32, h: f32| p.stroke(rect(x + a, y + b, w, h), 3.0, LINE, ink);
        match self {
            Mode::Area => {
                for (i, (cx, cy)) in [(14.5, 5.5), (14.5, 14.5), (5.5, 14.5), (5.5, 5.5)].into_iter().enumerate() {
                    p.arc(x + cx, y + cy, 2.5, LINE, i as f32 / 4.0, (i + 1) as f32 / 4.0, ink);
                }
                for side in [3.0, 17.0] {
                    for (a, b) in [(5.5, 7.0), (13.0, 14.5)] {
                        flat(a, b, side);
                        tall(side, a, b);
                    }
                }
            }
            Mode::Window => {
                frame(2.0, 3.0, 16.0, 14.0);
                flat(3.0, 17.0, 7.75);
            }
            Mode::Screen => {
                frame(2.0, 2.5, 16.0, 11.5);
                tall(10.0, 14.0, 16.75);
                flat(7.0, 13.0, 16.75);
            }
            Mode::Text => {
                flat(4.5, 15.5, 4.0);
                tall(4.5, 4.0, 6.0);
                tall(15.5, 4.0, 6.0);
                tall(10.0, 4.0, 16.0);
                flat(8.0, 12.0, 16.0);
            }
        }
    }
    /// A box is drawn for it, and nothing is pointed at.
    fn drawn(self) -> bool {
        matches!(self, Mode::Area | Mode::Text)
    }
}

/// The bar with the modes, in units of the interface.
const HEIGHT: f32 = 44.0;
const PAD: f32 = 4.0;
/// On each side of the line before the last button.
const GAP: f32 = 4.0;
/// From the upper edge of the screen: below the islands.
const DOWN: f32 = 60.0;
const SIZE: f32 = 14.0;
pub const LABEL: f32 = 26.0;
/// The buttons after those of the modes.
const PENCIL: usize = 4;
const AWAY: usize = 5;
/// Where its buttons are and how wide it gets. Only the mode that is `on` says its name, and the pencil if it is `held`.
fn lay(words: [f32; 5], on: usize, held: bool) -> ([Rect; 6], f32) {
    let mut x = PAD;
    let h = HEIGHT - 2.0 * PAD;
    let all = std::array::from_fn(|i| {
        if i >= PENCIL {
            x += 2.0 * GAP + 1.0;
        }
        let w = match words.get(i) {
            Some(w) if i == on || i == PENCIL && held => w.ceil() + 54.0,
            Some(_) => 38.0,
            None => h,
        };
        let r = rect(x, PAD, w, h);
        x = r.right();
        r
    });
    (all, x + PAD)
}

/// Something with see-through edges that lies over the picture. Its picture goes with it.
pub struct Patch {
    pub dc: HDC,
    pub at: RECT,
}
struct Bar {
    gfx: Rc<Gfx>,
    /// What is under it, blurred.
    under: Rc<Bitmap>,
    /// How wide the names are.
    names: [f32; 5],
    buttons: [Rect; 6],
    scale: f32,
    look: Patch,
    over: Option<usize>,
    pencil: bool,
}
/// A window that was there: how it is seen on the screen, or all of it if something lay over it.
struct Pane {
    h: isize,
    r: RECT,
    covered: bool,
    /// Asked for once, when it is first pointed at.
    whole: Option<Option<HDC>>,
}

/// Everything there is to see, as it was when this began. All places are counted from its corner.
struct Sheet {
    size: (i32, i32),
    bright: HDC,
    dark: HDC,
    line: HBRUSH,
    mode: Mode,
    /// The picture is drawn on before it is taken.
    pencil: bool,
    /// Where the button went down, and where the pointer is.
    from: Option<(i32, i32)>,
    to: (i32, i32),
    /// On which button of the bar it went down.
    pressed: Option<usize>,
    /// Where the piece is taken from, and where it was seen.
    chosen: Option<(HDC, RECT, RECT)>,
    bar: Option<Bar>,
    label: Option<(String, Patch)>,
    panes: Vec<Pane>,
    screens: Vec<(RECT, f32)>,
}
thread_local! {
    static SHEET: RefCell<Option<Sheet>> = const { RefCell::new(None) };
}
/// From corner to corner, whichever way it was drawn, and not beyond the screen.
fn between(a: (i32, i32), b: (i32, i32), size: (i32, i32)) -> RECT {
    let at = |v: i32, end: i32| v.clamp(0, end);
    RECT { left: at(a.0.min(b.0), size.0), top: at(a.1.min(b.1), size.1), right: at(a.0.max(b.0), size.0), bottom: at(a.1.max(b.1), size.1) }
}
/// A click that slipped is no box.
fn worth(r: &RECT) -> bool {
    r.right - r.left >= 6 && r.bottom - r.top >= 6
}
pub fn inside(r: &RECT, p: (i32, i32)) -> bool {
    p.0 >= r.left && p.0 < r.right && p.1 >= r.top && p.1 < r.bottom
}
fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}
/// Front to back, those that something lies over.
fn covered(all: &[RECT]) -> Vec<bool> {
    (0..all.len()).map(|i| all[..i].iter().any(|o| overlap(o, &all[i]))).collect()
}
impl Sheet {
    fn piece(&self) -> Option<RECT> {
        match self.mode {
            Mode::Area | Mode::Text => Some(between(self.from?, self.to, self.size)),
            Mode::Window => self.pane().map(|i| self.panes[i].r),
            Mode::Screen => self.screens.iter().map(|s| s.0).find(|r| inside(r, self.to)),
        }
    }
    fn pane(&self) -> Option<usize> {
        if self.button().is_some() { None } else { self.panes.iter().position(|p| inside(&p.r, self.to)) }
    }
    /// The button of the bar under the pointer; 9 is the bar between them.
    fn button(&self) -> Option<usize> {
        let b = self.bar.as_ref().filter(|b| self.from.is_none() && inside(&b.look.at, self.to))?;
        let (x, y) = ((self.to.0 - b.look.at.left) as f32 / b.scale, (self.to.1 - b.look.at.top) as f32 / b.scale);
        Some(b.buttons.iter().position(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom()).unwrap_or(9))
    }
    /// Where the piece comes from, if not from the screen as it was seen.
    fn source(&self) -> Option<HDC> {
        (self.mode == Mode::Window).then(|| self.pane()).flatten().and_then(|i| self.panes[i].whole.flatten())
    }
    /// What is on top of the dark picture, to know what has to be painted again.
    fn spots(&self) -> Vec<RECT> {
        let bar = self.bar.as_ref().filter(|_| self.from.is_none()).map(|b| b.look.at);
        [self.piece(), self.label.as_ref().map(|l| l.1.at), bar].into_iter().flatten().collect()
    }
    /// Something has changed: the bar, the window pointed at, and the size that is told.
    fn freshen(&mut self, mode: Mode) {
        let over = self.button();
        if self.bar.as_ref().is_some_and(|b| b.over != over || b.pencil != self.pencil) || self.mode != mode {
            self.mode = mode;
            if let Some(b) = &mut self.bar {
                b.over = over;
                b.paint(mode, self.pencil);
            }
        }
        if self.mode == Mode::Window {
            if let Some(i) = self.pane().filter(|i| self.panes[*i].covered && self.panes[*i].whole.is_none()) {
                let p = &mut self.panes[i];
                let (x, y) = (unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) }, unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) });
                let all = wins::picture(p.h, (p.r.left + x, p.r.top + y, p.r.right - p.r.left, p.r.bottom - p.r.top));
                p.whole = Some(all.and_then(|p| unsafe { held(&p) }));
            }
        }
        let piece = self.piece().filter(worth);
        let text = piece.map(|r| format!("{} × {}", r.right - r.left, r.bottom - r.top));
        self.label = match (piece, text, &self.bar) {
            (Some(r), Some(t), Some(b)) => {
                let (top, k) = self.screens.iter().find(|s| inside(&s.0, (r.left, r.top))).map_or((0, 1.0), |s| (s.0.top, s.1));
                let was = self.label.take().filter(|l| l.0 == t);
                let mut p = match was {
                    Some(l) => Some(l.1),
                    None => label(&b.gfx, &t, k),
                };
                if let Some(p) = &mut p {
                    let (w, h, gap) = (p.at.right - p.at.left, p.at.bottom - p.at.top, (8.0 * k) as i32);
                    // Above it, or within when there is no room.
                    let (x, y) = if r.top - h - gap >= top { (r.left, r.top - h - gap) } else { (r.left + gap, r.top + gap) };
                    p.at = RECT { left: x, top: y, right: x + w, bottom: y + h };
                }
                p.map(|p| (t, p))
            }
            _ => None,
        };
    }
    /// All of it in a canvas first, so that nothing blinks.
    unsafe fn paint(&self, to: HDC, r: &RECT) {
        unsafe {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w <= 0 || h <= 0 {
                return;
            }
            let (dc, was) = canvas(to, (w, h));
            let _ = SetViewportOrgEx(dc, -r.left, -r.top, None);
            let _ = BitBlt(dc, r.left, r.top, w, h, Some(self.dark), r.left, r.top, SRCCOPY);
            if let Some(p) = self.piece().filter(worth) {
                let line = if self.mode == Mode::Screen { 4 } else { 2 };
                let q = RECT { left: p.left + line, top: p.top + line, right: p.right - line, bottom: p.bottom - line };
                FillRect(dc, &p, self.line);
                let (from, x, y) = self.source().map_or((self.bright, q.left, q.top), |d| (d, line, line));
                let _ = BitBlt(dc, q.left, q.top, q.right - q.left, q.bottom - q.top, Some(from), x, y, SRCCOPY);
            }
            let bar = self.bar.as_ref().filter(|_| self.from.is_none()).map(|b| &b.look);
            for p in [self.label.as_ref().map(|l| &l.1), bar].into_iter().flatten() {
                blend(dc, p);
            }
            let _ = SetViewportOrgEx(dc, 0, 0, None);
            let _ = BitBlt(to, r.left, r.top, w, h, Some(dc), 0, 0, SRCCOPY);
            drop_canvas(dc, was);
        }
    }
    /// Or put it down. Words are not drawn on.
    fn take_pencil(&mut self) -> Mode {
        self.pencil = !self.pencil || self.mode == Mode::Text;
        if self.mode == Mode::Text { Mode::Area } else { self.mode }
    }
    /// The piece is the one that is wanted.
    fn take(&mut self) -> bool {
        self.chosen = self.piece().filter(worth).map(|r| match self.source() {
            Some(d) => (d, RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top }, r),
            None => (self.bright, r, r),
        });
        self.chosen.is_some()
    }
}
impl Bar {
    /// At the top of the screen where the pointer is.
    fn new(font: &str, m: &Monitor, origin: (i32, i32), dark: HDC) -> Option<Bar> {
        let gfx = Gfx::new().inspect_err(|e| eprintln!("no bar: {e}")).ok()?;
        gfx.shared.set_family(font);
        let wide = |t: &str| gfx.shared.measure(t, SIZE, 520, None).0;
        let [a, b, c, d] = Mode::ALL.map(|m| wide(m.name()));
        let names = [a, b, c, d, wide(tr("Draw"))];
        let (buttons, w) = lay(names, 0, false);
        let k = m.scale;
        let (pw, ph) = ((w * k).ceil() as i32, (HEIGHT * k).ceil() as i32);
        let (x, y) = (m.x - origin.0 + (m.w - pw) / 2, m.y - origin.1 + (DOWN * k) as i32);
        let at = RECT { left: x, top: y, right: x + pw, bottom: y + ph };
        let under = unsafe { cut(dark, at) }?;
        let small = under.shrink((pw / 24).max(2) as u32, (ph / 24).max(2) as u32);
        let mut b = Bar { gfx, under: Bitmap::new(small.w, small.h, small.bgra), names, buttons, scale: k, look: Patch { dc: HDC::default(), at }, over: None, pencil: false };
        b.paint(Mode::Area, false);
        (!b.look.dc.is_invalid()).then_some(b)
    }
    fn paint(&mut self, mode: Mode, pencil: bool) {
        // As wide as the name it says, around the same middle.
        let (buttons, wide) = lay(self.names, Mode::ALL.iter().position(|m| *m == mode).unwrap_or(0), pencil);
        let (w, h) = ((wide * self.scale).ceil() as i32, self.look.at.bottom - self.look.at.top);
        let x = (self.look.at.left + self.look.at.right - w) / 2;
        (self.buttons, self.look.at.left, self.look.at.right, self.pencil) = (buttons, x, x + w, pencil);
        // Not see-through: its lines lie over one another.
        let rest = rgb(0xbcc1cc);
        let drawn = self.gfx.offscreen(w as u32, h as u32, self.scale, |p| {
            let a = p.area();
            p.image(&self.under, a, HEIGHT / 2.0, 1.0);
            glass(p, a, 0.88);
            for b in &self.buttons[PENCIL..] {
                p.fill(rect(b.x - GAP - 1.0, a.cy() - 9.0, 1.0, 18.0), 0.0, Color::WHITE.alpha(0.2));
            }
            for (i, r) in self.buttons.iter().enumerate() {
                let chosen = if i == PENCIL { pencil } else { Mode::ALL.get(i) == Some(&mode) };
                let over = self.over == Some(i);
                let ink = if chosen || over { Color::WHITE } else { rest };
                if chosen || over {
                    p.fill(*r, r.h / 2.0, Color::WHITE.alpha(if chosen { 0.17 } else { 0.08 }));
                }
                let at = (r.x + if chosen { 12.0 } else { 9.0 }, r.y + 8.0);
                let name = match Mode::ALL.get(i) {
                    Some(m) => {
                        m.sign(p, at, ink);
                        m.name()
                    }
                    None if i == PENCIL => {
                        crate::draw::pencil(p, at, ink);
                        tr("Draw")
                    }
                    None => {
                        p.icon(g::CLOSE, *r, 13.0, ink);
                        continue;
                    }
                };
                if chosen {
                    p.text(name, rect(r.x + 40.0, r.y, r.w - 50.0, r.h), TextStyle { size: SIZE, weight: 520, align: Align::Left, color: ink, wrap: false });
                }
            }
        });
        if let Some(dc) = drawn.ok().and_then(|bgra| unsafe { held(&Pixels { w: w as u32, h: h as u32, bgra }) }) {
            unsafe { let_go(self.look.dc) };
            self.look.dc = dc;
        }
    }
}
/// A few words on a piece of glass.
pub fn label(gfx: &Gfx, t: &str, k: f32) -> Option<Patch> {
    let w = gfx.shared.measure(t, 13.0, 520, None).0.ceil() + 22.0;
    let (pw, ph) = ((w * k).ceil() as i32, (LABEL * k).ceil() as i32);
    let bgra = gfx.offscreen(pw as u32, ph as u32, k, |p| {
        let a = p.area();
        glass(p, a, 0.94);
        p.text(t, a, TextStyle { size: 13.0, weight: 520, align: Align::Center, color: Color::WHITE, wrap: false });
    });
    let dc = unsafe { held(&Pixels { w: pw as u32, h: ph as u32, bgra: bgra.ok()? }) }?;
    Some(Patch { dc, at: RECT { left: 0, top: 0, right: pw, bottom: ph } })
}
/// Lay it over what is there.
pub unsafe fn blend(to: HDC, p: &Patch) -> bool {
    unsafe { blend_at(to, p, (0, 0)) }
}
/// The same, moved.
pub unsafe fn blend_at(to: HDC, p: &Patch, (x, y): (i32, i32)) -> bool {
    let (w, h) = (p.at.right - p.at.left, p.at.bottom - p.at.top);
    unsafe { AlphaBlend(to, p.at.left + x, p.at.top + y, w, h, p.dc, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() }) }.as_bool()
}
pub fn glass(p: &Painter, a: Rect, thick: f32) {
    p.fill(a, a.h / 2.0, rgb(0x151b29).alpha(thick));
    p.stroke(a, a.h / 2.0, 1.0, Color::WHITE.alpha(0.15));
}
impl Drop for Patch {
    fn drop(&mut self) {
        unsafe { let_go(self.dc) };
    }
}

/// A device context with a picture of this size, and what has to be put back in the end.
pub unsafe fn canvas(like: HDC, (w, h): (i32, i32)) -> (HDC, HGDIOBJ) {
    unsafe {
        let dc = CreateCompatibleDC(Some(like));
        let was = SelectObject(dc, CreateCompatibleBitmap(like, w, h).into());
        (dc, was)
    }
}
pub unsafe fn drop_canvas(dc: HDC, was: HGDIOBJ) {
    unsafe {
        let _ = (DeleteObject(SelectObject(dc, was)), DeleteDC(dc));
    }
}
/// A picture in a device context of its own. Goes with `let_go`.
pub unsafe fn held(p: &Pixels) -> Option<HDC> {
    unsafe {
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: p.w as i32, biHeight: -(p.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(p.bgra.as_ptr(), bits as *mut u8, p.bgra.len());
        let dc = CreateCompatibleDC(None);
        SelectObject(dc, b.into());
        Some(dc)
    }
}
pub unsafe fn let_go(dc: HDC) {
    unsafe {
        if !dc.is_invalid() {
            let b = GetCurrentObject(dc, OBJ_BITMAP);
            let _ = (DeleteDC(dc), DeleteObject(b));
        }
    }
}
pub unsafe fn cut(from: HDC, r: RECT) -> Option<Pixels> {
    unsafe {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let dc = CreateCompatibleDC(Some(from));
        let b = CreateCompatibleBitmap(from, w, h);
        let was = SelectObject(dc, b.into());
        let ok = BitBlt(dc, 0, 0, w, h, Some(from), r.left, r.top, SRCCOPY).is_ok();
        SelectObject(dc, was);
        let p = from_hbitmap(b).filter(|_| ok);
        let _ = (DeleteObject(b.into()), DeleteDC(dc));
        // The screen says nothing of transparency.
        p.map(|mut p| {
            p.bgra.chunks_exact_mut(4).for_each(|q| q[3] = 255);
            p
        })
    }
}

/// Change something, and have painted what looks different now.
unsafe fn change(h: HWND, f: impl FnOnce(&mut Sheet) -> Mode) {
    unsafe {
        let spots = SHEET.with(|s| {
            // `None` while another message is being dealt with.
            let mut s = s.try_borrow_mut().ok()?;
            let s = s.as_mut()?;
            let (mut all, over, mode, from) = (s.spots(), s.bar.as_ref().and_then(|b| b.over), (s.mode, s.pencil), s.from);
            let to = f(s);
            s.freshen(to);
            let now = s.spots();
            if all == now && over == s.bar.as_ref().and_then(|b| b.over) && mode == (s.mode, s.pencil) && from == s.from {
                return None;
            }
            all.extend(now);
            Some(all)
        });
        for r in spots.into_iter().flatten() {
            let _ = InvalidateRect(Some(h), Some(&r), false);
        }
    }
}
fn ask<T>(f: impl FnOnce(&mut Sheet) -> T) -> Option<T> {
    SHEET.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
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
                let hand = ask(|s| !s.mode.drawn() || s.button().is_some()).unwrap_or(false);
                if let Ok(c) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_CROSS }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                change(h, |s| {
                    s.to = at;
                    s.pressed = s.button();
                    s.from = (s.pressed.is_none()).then_some(at);
                    s.mode
                });
            }
            WM_MOUSEMOVE => change(h, |s| {
                s.to = at;
                s.mode
            }),
            WM_LBUTTONUP => {
                let mut done = false;
                change(h, |s| {
                    s.to = at;
                    let (from, pressed) = (s.from, s.pressed.take());
                    if from.is_some() {
                        done = s.take();
                    }
                    s.from = None;
                    match pressed.filter(|b| s.button() == Some(*b)) {
                        Some(AWAY) => done = true,
                        Some(PENCIL) => return s.take_pencil(),
                        // And back: with the words the pencil is put down.
                        Some(3) => {
                            s.pencil = false;
                            return Mode::Text;
                        }
                        Some(b) => return Mode::ALL.get(b).copied().unwrap_or(s.mode),
                        None => {}
                    }
                    s.mode
                });
                let _ = ReleaseCapture();
                if done {
                    PostQuitMessage(0);
                }
            }
            WM_RBUTTONUP => PostQuitMessage(0),
            WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => PostQuitMessage(0),
            WM_KEYDOWN if w.0 as u16 == VK_TAB.0 => change(h, |s| {
                let i = Mode::ALL.iter().position(|m| *m == s.mode).unwrap_or(0);
                if s.bar.is_some() && s.from.is_none() { Mode::ALL[(i + 1) % Mode::ALL.len()] } else { s.mode }
            }),
            WM_KEYDOWN if w.0 as u16 == VK_SPACE.0 => change(h, |s| if s.bar.is_some() && s.from.is_none() { s.take_pencil() } else { s.mode }),
            // What is pointed at, without a click.
            WM_KEYDOWN if w.0 as u16 == VK_RETURN.0 => {
                if ask(|s| !s.mode.drawn() && s.take()).unwrap_or(false) {
                    PostQuitMessage(0);
                }
            }
            // Somebody went on to something else, or the screens are not what they were.
            WM_ACTIVATE if w.0 & 0xffff != WA_INACTIVE as usize => {}
            WM_ACTIVATE | WM_DISPLAYCHANGE => {
                // Not when it gives way to the drawing.
                if ask(|s| s.chosen.is_none()).unwrap_or(false) {
                    PostQuitMessage(0);
                }
            }
            // The bar puts itself on top now and then.
            WM_TIMER => win::raise(id(h)),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// The process. Returns what it ends with.
pub fn run(args: &[String]) -> i32 {
    let arg = |i: usize| args.get(i).map_or("", |s| s);
    let accent = Color::parse(arg(0)).unwrap_or(Color::WHITE);
    let found = match arg(1) {
        FILE => of_file(arg(2)),
        DRAW => on_file(arg(2)),
        what => {
            let found = choose(accent, what == SHOT, |owner, mode, p| if mode == Mode::Text { words(owner, p) } else { deliver(owner, p) });
            // Now: when the process ends it is too late to let go of the graphics card, and it ends with a crash.
            SHEET.take();
            found
        }
    };
    match found {
        Ok(Found::Text(t)) => {
            let _ = std::io::stdout().write_all(t.as_bytes());
            0
        }
        Ok(Found::Dropped) => DROPPED,
        Ok(Found::Nothing) => NOTHING,
        Ok(Found::Unable) => UNABLE,
        Ok(Found::Picture(copied, file)) => {
            let _ = std::io::stdout().write_all(file.as_deref().unwrap_or("").as_bytes());
            match file {
                None => UNSAVED,
                _ if copied => PICTURE,
                _ => UNCOPIED,
            }
        }
        Ok(Found::NoPicture) => NO_PICTURE,
        Err(e) => {
            eprintln!("reading: {e}");
            if arg(1) != TEXT && arg(1) != FILE { NO_PICTURE } else { UNABLE }
        }
    }
}
/// The words in it, on the clipboard. `owner`: a window of this process and not of the shell, which leaves out of its
/// list what it copied itself.
fn words(owner: isize, p: Pixels) -> Found {
    // Windows answers on other threads; one that also has a window could wait for ever.
    let read = std::thread::spawn(move || unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        ocr::read(&p).ok()
    });
    match read.join().ok().flatten() {
        None => Found::Unable,
        Some(t) if t.is_empty() => Found::Nothing,
        Some(t) if clipboard::write(owner, &Clip::Text(t.clone())) => Found::Text(t),
        Some(_) => Found::Unable,
    }
}
fn of_file(path: &str) -> Result<Found> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
        Ok(words(id(h), vitral_platform::image::load(path, 0)?))
    }
}
/// Into the folder where Windows puts its own.
fn keep(p: &Pixels) -> Option<String> {
    let dir = apps::screenshots()?;
    let name = format!("{} {}", tr("Screenshot"), vitral_core::date::stamp(util::local_now()));
    let free = (1..100).map(|n| dir.join(if n == 1 { format!("{name}.png") } else { format!("{name} ({n}).png") })).find(|f| !f.exists())?;
    save_png(&free, p).inspect_err(|e| eprintln!("{}: {e}", free.display())).ok()?;
    Some(free.to_string_lossy().into_owned())
}
/// On the clipboard and into the folder.
fn deliver(owner: isize, p: Pixels) -> Found {
    let c = Clip::Image(p);
    let copied = clipboard::write(owner, &c);
    let Clip::Image(p) = c else { return Found::NoPicture };
    let saved = keep(&p);
    if copied || saved.is_some() { Found::Picture(copied, saved) } else { Found::NoPicture }
}
/// Only one of these at a time, and what the painting needs on this thread.
unsafe fn alone() -> Result<Option<(HANDLE, windows::System::DispatcherQueueController)>> {
    unsafe {
        let one = CreateMutexW(None, false, w!("VitralRead"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(None);
        }
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        Ok(Some((one, CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?)))
    }
}
/// The screen as it is now, and dark; the corner where it begins, and its size.
type Seen = (HDC, HDC, (i32, i32), (i32, i32));
fn speak(cfg: &Config) {
    match cfg.general.language {
        Lang::Es => vitral_core::i18n::set_spanish(true),
        Lang::En => vitral_core::i18n::set_spanish(false),
        Lang::Fr => vitral_core::i18n::set_french(),
        _ => {}
    }
}
fn places(monitors: &[Monitor], (x, y): (i32, i32)) -> Vec<(RECT, f32)> {
    monitors.iter().map(|m| (RECT { left: m.x - x, top: m.y - y, right: m.x - x + m.w, bottom: m.y - y + m.h }, m.scale)).collect()
}
/// Draw on a picture that is there already. What comes of it is a new one: the other stays as it was.
fn on_file(path: &str) -> Result<Found> {
    unsafe {
        let Some(_one) = alone()? else { return Ok(Found::Dropped) };
        let pic = vitral_platform::image::load(path, 0)?;
        let (_, dark, at, size) = look()?;
        let cfg = Config::load(&crate::app::file("config.toml"));
        speak(&cfg);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let screens = places(&util::monitors(), at);
        let drawn = draw::on(gfx, &pic, None, &draw::Still { dark, at, size, screens: &screens }, || {})?;
        let Some((p, true)) = drawn else { return Ok(Found::Dropped) };
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
        Ok(deliver(id(h), p))
    }
}
unsafe fn look() -> Result<Seen> {
    unsafe {
        let of = |i| GetSystemMetrics(i);
        let (x, y, size) = (of(SM_XVIRTUALSCREEN), of(SM_YVIRTUALSCREEN), (of(SM_CXVIRTUALSCREEN), of(SM_CYVIRTUALSCREEN)));
        // First of all, before anything on it changes.
        let screen = GetDC(None);
        let (bright, dark) = (canvas(screen, size).0, canvas(screen, size).0);
        let copied = BitBlt(bright, 0, 0, size.0, size.1, Some(screen), x, y, SRCCOPY);
        let _ = BitBlt(dark, 0, 0, size.0, size.1, Some(bright), 0, 0, SRCCOPY);
        // A canvas is black to begin with.
        let black = canvas(screen, (1, 1)).0;
        let _ = AlphaBlend(dark, 0, 0, size.0, size.1, black, 0, 0, 1, 1, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 115, ..Default::default() });
        ReleaseDC(None, screen);
        copied?;
        Ok((bright, dark, (x, y), size))
    }
}
/// `with`: what becomes of the piece. It gets a window of this process.
fn choose(accent: Color, shot: bool, with: impl FnOnce(isize, Mode, Pixels) -> Found) -> Result<Found> {
    unsafe {
        let Some(_one) = alone()? else { return Ok(Found::Dropped) };
        let (bright, dark, (x, y), size) = look()?;
        let all = if shot { wins::in_view() } else { vec![] };
        let rects: Vec<RECT> = all.iter().map(|(_, (l, t, r, b))| between((l - x, t - y), (r - x, b - y), size)).collect();
        let panes = covered(&rects).into_iter().zip(all.iter().zip(&rects)).map(|(covered, (w, r))| Pane { h: w.0, r: *r, covered, whole: None }).filter(|p| worth(&p.r)).collect();
        let monitors = util::monitors();
        let screens = places(&monitors, (x, y));
        let c = u32::from_str_radix(&accent.hex()[1..], 16).unwrap_or(0xffffff);
        let line = CreateSolidBrush(COLORREF((c & 0xff) << 16 | c & 0xff00 | c >> 16));
        let p = util::cursor();
        let mode = if shot { Mode::Area } else { Mode::Text };
        SHEET.set(Some(Sheet { size, bright, dark, line, mode, pencil: false, from: None, to: (p.0 - x, p.1 - y), pressed: None, chosen: None, bar: None, label: None, panes, screens }));

        let cfg = Config::load(&crate::app::file("config.toml"));
        speak(&cfg);
        let class = w!("VitralRead");
        if RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, hCursor: LoadCursorW(None, IDC_CROSS)?, ..Default::default() }) == 0 {
            return Err(Error::from_thread());
        }
        let title = if shot { tr("Screenshot") } else { tr("Copy text from the screen") };
        // One short of the screen, or Wallpaper Engine takes it for a game, see `win::wide`.
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, &HSTRING::from(title), WS_POPUP, x, y, size.0 - 1, size.1, None, None, None, None)?;
        // No full-screen program: Windows would hold back notifications.
        let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        win::focus(id(h));
        let _ = UpdateWindow(h);
        SetTimer(Some(h), 1, 250, None);
        if shot {
            // The screen stands still already. Without the graphics card there is no bar, and a box can still be drawn.
            let here = util::monitor_at(p.0, p.1);
            let bar = monitors.iter().find(|m| m.id == here).or(monitors.first()).and_then(|m| Bar::new(&cfg.look.font, m, (x, y), dark));
            change(h, |s| {
                s.bar = bar;
                s.mode
            });
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        // Gone before the rest, so that nobody waits in front of a still picture.
        let away = || _ = ShowWindow(h, SW_HIDE);
        let chosen = ask(|s| {
            let gfx = s.bar.as_ref().filter(|_| s.pencil && s.mode != Mode::Text).map(|b| b.gfx.clone());
            Some((s.mode, s.chosen?, gfx, s.screens.clone()))
        });
        let Some(Some((mode, (dc, r, place), pencil, screens))) = chosen else {
            away();
            return Ok(Found::Dropped);
        };
        let mut p = cut(dc, r).ok_or(Error::from(E_FAIL)).inspect_err(|_| away())?;
        match pencil {
            None => away(),
            Some(gfx) => match draw::on(gfx, &p, Some(place), &draw::Still { dark, at: (x, y), size, screens: &screens }, away) {
                Ok(Some((d, _))) => p = d,
                Ok(None) => return Ok(Found::Dropped),
                // The screenshot is worth more than what could not be drawn on it.
                Err(e) => {
                    eprintln!("drawing: {e}");
                    away();
                }
            },
        }
        Ok(with(id(h), mode, p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_can_be_drawn_any_way() {
        let r = RECT { left: 10, top: 20, right: 60, bottom: 50 };
        assert_eq!(between((10, 20), (60, 50), (100, 100)), r);
        assert_eq!(between((60, 50), (10, 20), (100, 100)), r);
        assert_eq!(between((60, 20), (200, -5), (100, 100)), RECT { left: 60, top: 0, right: 100, bottom: 20 });
        assert!(worth(&r) && !worth(&between((5, 5), (7, 90), (100, 100))));
    }
    #[test]
    fn the_bar_holds_its_buttons() {
        for on in 0..4 {
            let (b, w) = lay([40.0, 60.0, 120.0, 40.0, 50.0], on, on == 2);
            assert!(b.windows(2).all(|p| p[1].x >= p[0].right()));
            assert_eq!((b[0].x, w - b[AWAY].right()), (PAD, PAD));
            assert_eq!(b[AWAY].w > 40.0 || b[PENCIL].w > 40.0, on == 2);
            assert_eq!(b[AWAY].w, b[AWAY].h, "the one that closes is round");
            assert!((0..4).all(|i| (b[i].w > 40.0) == (i == on)), "one name");
        }
    }
    /// To look at it: a picture of each mode in the folder `VITRAL_HOME`.
    #[test]
    #[ignore = "writes pictures"]
    fn the_bar_can_be_looked_at() {
        let home = std::path::PathBuf::from(std::env::var("VITRAL_HOME").expect("a folder"));
        vitral_core::i18n::set_spanish(true);
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            let screen = GetDC(None);
            let dark = canvas(screen, (1200, 400)).0;
            FillRect(dark, &RECT { left: 0, top: 0, right: 1200, bottom: 400 }, CreateSolidBrush(COLORREF(0x503828)));
            let m = Monitor { w: 1200, h: 400, scale: 2.0, ..util::monitors()[0].clone() };
            let mut b = Bar::new("", &m, (m.x, m.y), dark).unwrap();
            let middle = b.look.at.left + b.look.at.right;
            for (i, mode) in Mode::ALL.into_iter().enumerate() {
                b.over = Some((i + 2) % 6);
                b.paint(mode, i == 1);
                let at = b.look.at;
                assert!((at.left + at.right - middle).abs() <= 2);
                let (w, h) = (at.right - at.left, at.bottom - at.top);
                save_png(&home.join(format!("bar-{i}.png")), &cut(b.look.dc, RECT { left: 0, top: 0, right: w, bottom: h }).unwrap()).unwrap();
            }
        }
    }
    /// A piece of 600 × 400 is taken on the real screen with the pencil, and `act` goes on from there, told where that is.
    /// Each of these has to run in a process of its own. Nothing goes to the clipboard or the folder.
    fn live(act: impl FnOnce(HWND, (i32, i32)) + Send + 'static) -> Option<Pixels> {
        let hand = std::thread::spawn(move || unsafe {
            let wait = |class: PCWSTR| (0..200).find_map(|_| FindWindowW(class, None).ok().filter(|h| IsWindowVisible(*h).as_bool()).or_else(|| { rest(20); None })).expect("its window");
            let m = util::monitors().into_iter().find(|m| m.primary).unwrap();
            let (x, y) = (m.x - GetSystemMetrics(SM_XVIRTUALSCREEN) + 300, m.y - GetSystemMetrics(SM_YVIRTUALSCREEN) + 200);
            let h = wait(w!("VitralRead"));
            rest(500);
            send(h, WM_KEYDOWN, VK_SPACE.0 as usize, (0, 0));
            rest(200);
            drag(h, &[(x, y), (x + 300, y + 200), (x + 600, y + 400)]);
            let h = wait(w!("VitralDraw"));
            rest(400);
            act(h, (x, y));
        });
        let mut got = None;
        let found = choose(Color::WHITE, true, |_, _, p| {
            got = Some(p);
            Found::Nothing
        });
        SHEET.take();
        hand.join().unwrap();
        assert_eq!(found.unwrap(), if got.is_some() { Found::Nothing } else { Found::Dropped });
        got
    }
    fn rest(ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    fn send(h: HWND, m: u32, w: usize, (x, y): (i32, i32)) {
        let _ = unsafe { PostMessageW(Some(h), m, WPARAM(w), LPARAM(((y as u32) << 16 | x as u32 & 0xffff) as i32 as isize)) };
        rest(15);
    }
    fn drag(h: HWND, at: &[(i32, i32)]) {
        send(h, WM_LBUTTONDOWN, 1, at[0]);
        at.iter().for_each(|p| send(h, WM_MOUSEMOVE, 1, *p));
        send(h, WM_LBUTTONUP, 0, at[at.len() - 1]);
    }
    fn wave(h: HWND, (x, y): (i32, i32)) {
        drag(h, &(0..30).map(|i| (x + 50 + i * 12, y + 100 + (i % 6) * 12)).collect::<Vec<_>>());
    }
    fn press(h: HWND, name: &str) {
        let at = draw::PLACES.lock().unwrap().iter().find(|p| p.0 == name).expect("a button").1;
        drag(h, &[at]);
        rest(60);
    }
    /// How much there is of a colour.
    fn much(p: &Pixels, c: [u8; 3]) -> usize {
        p.bgra.chunks(4).filter(|q| (0..3).all(|i| q[2 - i].abs_diff(c[i]) < 12)).count()
    }
    const RED: [u8; 3] = [0xff, 0x3b, 0x30];
    const BLUE: [u8; 3] = [0x1e, 0x8b, 0xff];
    /// What can really be seen of the piece.
    fn seen((x, y): (i32, i32)) -> Pixels {
        unsafe {
            let (dc, o) = (GetDC(None), (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)));
            let p = cut(dc, RECT { left: x + o.0, top: y + o.1, right: x + o.0 + 600, bottom: y + o.1 + 400 }).unwrap();
            ReleaseDC(None, dc);
            p
        }
    }
    fn out(name: &str, p: &Pixels) {
        let home = std::path::PathBuf::from(std::env::var("VITRAL_HOME").expect("a folder"));
        save_png(&home.join(name), p).unwrap();
    }
    #[test]
    #[ignore = "covers the screen for some seconds"]
    fn live_a_piece_is_drawn_on() {
        let p = live(|h, at| {
            wave(h, at);
            send(h, WM_KEYDOWN, VK_RETURN.0 as usize, (0, 0));
        });
        let p = p.expect("a picture");
        out("live.png", &p);
        assert!((p.w, p.h) == (600, 400) && much(&p, RED) > 1000);
    }
    /// With the real keyboard, and only while that window has it.
    #[test]
    #[ignore = "covers the screen for some seconds, and types"]
    fn live_what_is_written_stays() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let p = live(|h, (x, y)| unsafe {
            let hit = |vk: u16, c: u16| {
                assert_eq!(GetForegroundWindow(), h, "the keyboard is its own");
                let key = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: c, dwFlags: if c != 0 { KEYEVENTF_UNICODE } else { Default::default() } | if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
                SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32);
                rest(40);
            };
            press(h, "text");
            drag(h, &[(x + 60, y + 120)]);
            "Ñandú".encode_utf16().for_each(|c| hit(0, c));
            // The accent of a Spanish keyboard, and then its letter.
            let accent = VkKeyScanW('´' as u16);
            if accent > 0 && accent < 0x100 {
                hit(accent as u16, 0);
            }
            hit(b'A' as u16, 0);
            "xx".encode_utf16().for_each(|c| hit(0, c));
            hit(VK_BACK.0, 0);
            hit(VK_BACK.0, 0);
            rest(100);
            let first = much(&seen((x, y)), RED);
            // The pointer goes about, the bar answers, and time goes by.
            let mut all = vec![];
            for i in 0..25 {
                send(h, WM_MOUSEMOVE, 0, (x + 20 + i * 20, y + 120));
                rest(30);
                all.push(much(&seen((x, y)), RED));
            }
            out("written.png", &seen((x, y)));
            println!("red at first {first}, then {all:?}");
            assert!(first > 300 && all.iter().all(|n| *n == first), "it is always there");
            press(h, "blue");
            send(h, WM_MOUSEMOVE, 0, (x + 20, y + 20));
            rest(80);
            let now = seen((x, y));
            assert!(much(&now, RED) == 0 && much(&now, BLUE) > 300, "in the new colour");
            // The first ends the writing, the second all of it.
            hit(VK_RETURN.0, 0);
            rest(100);
            assert!(much(&seen((x, y)), BLUE) > 300);
            hit(VK_RETURN.0, 0);
        });
        let p = p.expect("a picture");
        out("written-out.png", &p);
        assert!(much(&p, BLUE) > 300);
    }
    #[test]
    #[ignore = "covers the screen for some seconds"]
    fn live_cancelled_with_the_button() {
        assert!(live(|h, at| { wave(h, at); press(h, "close"); }).is_none());
    }
    #[test]
    #[ignore = "covers the screen for some seconds"]
    fn live_cancelled_with_the_button_and_nothing_drawn() {
        assert!(live(|h, _| press(h, "close")).is_none());
    }
    #[test]
    #[ignore = "covers the screen for some seconds"]
    fn live_cancelled_with_the_key() {
        assert!(live(|h, at| { wave(h, at); send(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0)); }).is_none());
    }
    /// The first ends the writing.
    #[test]
    #[ignore = "covers the screen for some seconds"]
    fn live_cancelled_while_writing() {
        assert!(live(|h, (x, y)| {
            press(h, "text");
            drag(h, &[(x + 60, y + 120)]);
            send(h, WM_CHAR, 'a' as usize, (0, 0));
            send(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
            assert!(unsafe { IsWindow(Some(h)) }.as_bool());
            send(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
        }).is_none());
    }
    #[test]
    fn a_window_under_another_is_known() {
        let r = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
        assert_eq!(covered(&[r(0, 0, 50, 50), r(40, 40, 90, 90), r(50, 0, 90, 40)]), [false, true, false]);
    }
    #[test]
    fn what_is_pointed_at_is_the_piece() {
        let r = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
        let pane = |r| Pane { h: 0, r, covered: false, whole: None };
        let mut s = Sheet {
            size: (200, 100), bright: HDC::default(), dark: HDC::default(), line: HBRUSH::default(), mode: Mode::Window, pencil: false, from: None, to: (45, 45),
            pressed: None, chosen: None, bar: None, label: None, panes: vec![pane(r(0, 0, 50, 50)), pane(r(40, 40, 90, 90))], screens: vec![(r(0, 0, 100, 100), 1.0), (r(100, 0, 200, 100), 1.0)],
        };
        assert_eq!(s.piece(), Some(r(0, 0, 50, 50)), "the one in front");
        s.to = (95, 95);
        assert_eq!((s.piece(), s.take()), (None, false));
        s.mode = Mode::Screen;
        s.to = (150, 10);
        assert!(s.take() && s.chosen.is_some_and(|c| c.1 == r(100, 0, 200, 100)));
        s.mode = Mode::Area;
        assert_eq!(s.piece(), None, "nothing is drawn yet");
    }
}

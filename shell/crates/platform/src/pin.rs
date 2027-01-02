//! A window that is kept over all others, with a bright rim around it to tell which one it is.
//! The rim is four narrow strips right under the window, so it costs no picture as large as the window,
//! and none of it is there while nothing is kept on top.
use crate::util::{hwnd, win11};
use crate::wins;
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};
use vitral_core::color::Color;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Up,
    Down,
    /// Windows does not allow it, as with programs that run as administrator, or the window does not answer.
    Refused,
}

struct Pins {
    all: Vec<isize>,
    colour: Color,
    /// The one that draws the rims: 0 is none, `STARTING` not ready yet.
    thread: u32,
}
const STARTING: u32 = 1;
static PINS: Mutex<Pins> = Mutex::new(Pins { all: Vec::new(), colour: Color::WHITE, thread: 0 });
fn pins() -> MutexGuard<'static, Pins> {
    PINS.lock().unwrap_or_else(|e| e.into_inner())
}
impl Pins {
    /// Have the rims looked at again.
    fn call(&mut self) {
        if self.thread > STARTING {
            wake(self.thread);
        } else if self.thread == 0 && !self.all.is_empty() {
            self.thread = STARTING;
            crate::util::thread("pins", run);
        }
    }
}
fn wake(thread: u32) {
    unsafe {
        let _ = PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0));
    }
}

fn topmost(h: isize) -> bool {
    unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}
fn lift(h: isize, up: bool) -> bool {
    let to = if up { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(hwnd(h), Some(to), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.is_ok() && topmost(h) == up
}

/// Keep this window over the others, or stop that. `None` if it is no window of a program.
pub fn toggle(front: isize, colour: Color) -> Option<Done> {
    // A dialog goes with its program. Some programs have a main window that is never seen.
    let h = Some(wins::root_owner(front)).filter(|h| unsafe { IsWindowVisible(hwnd(*h)) }.as_bool()).unwrap_or(front);
    let class = wins::class(hwnd(h));
    if h == 0 || matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow") || wins::pid(hwnd(h)) == unsafe { GetCurrentProcessId() } {
        return None;
    }
    let up = !topmost(h);
    if wins::hung(h) || !lift(h, up) {
        return Some(Done::Refused);
    }
    let mut p = pins();
    p.all.retain(|o| *o != h);
    if up {
        p.all.push(h);
        p.colour = colour;
    }
    p.call();
    Some(if up { Done::Up } else { Done::Down })
}
/// Let go of all of them.
pub fn release() {
    let all = {
        let mut p = pins();
        let all = std::mem::take(&mut p.all);
        p.call();
        all
    };
    for h in all.into_iter().filter(|h| wins::exists(*h) && !wins::hung(*h)) {
        lift(h, false);
    }
}

thread_local! {
    /// Something happened to one of the windows, and it has not been looked at yet.
    static MARKED: Cell<bool> = const { Cell::new(false) };
}
unsafe extern "system" fn seen(_: HWINEVENTHOOK, _: u32, _: HWND, object: i32, _: i32, _: u32, _: u32) {
    // `GetMessageW` calls this without returning, so it needs a message to go on.
    if object == OBJID_WINDOW.0 && !MARKED.replace(true) {
        wake(unsafe { GetCurrentThreadId() });
    }
}

fn run() {
    let mut m = MSG::default();
    // A thread has no queue before it asks for one.
    let _ = unsafe { PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE) };
    pins().thread = unsafe { GetCurrentThreadId() };
    let mut rims: Vec<Rim> = vec![];
    loop {
        MARKED.set(false);
        let (all, colour) = {
            let mut p = pins();
            // Closed, or the program itself has put it back among the others.
            p.all.retain(|h| wins::exists(*h) && topmost(*h));
            if p.all.is_empty() {
                p.thread = 0;
                return;
            }
            (p.all.clone(), p.colour)
        };
        rims.retain(|r| all.contains(&r.of));
        for h in all {
            if !rims.iter().any(|r| r.of == h) {
                rims.extend(Rim::new(h));
            }
        }
        for r in &mut rims {
            r.place(colour);
        }
        if !unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
            return;
        }
        unsafe { DispatchMessageW(&m) };
    }
}

/// How far the light reaches and how thick the line is, at 100 %.
const REACH: f32 = 9.0;
const LINE: f32 = 3.0;
/// The corners Windows 11 gives its windows.
const ROUND: f32 = 8.0;

/// A strip: left, top, width and height, counted from the corner of the window.
type Strip = [i32; 4];
/// Above, below, left and right of a window of this size.
fn strips(w: i32, h: i32, reach: i32, round: i32) -> [Strip; 4] {
    let (all, tall) = (w + 2 * reach, reach + round);
    let side = h - 2 * round;
    [[-reach, -reach, all, tall], [-reach, h - round, all, tall], [-reach, round, reach, side], [w, round, reach, side]]
}
/// What the rim looks like at this point: how much of it there is, and how much white is in its colour.
fn light(x: f32, y: f32, (w, h): (f32, f32), round: f32, k: f32) -> (f32, f32) {
    let (reach, line) = (REACH * k, LINE * k);
    let (qx, qy) = ((x - w / 2.0).abs() - (w / 2.0 - round), (y - h / 2.0).abs() - (h / 2.0 - round));
    // How far outside the window it is.
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - round;
    // Reaching a little under the window, whose corners are soft.
    let edge = (d + 2.0).clamp(0.0, 1.0) * (line - d + 0.5).clamp(0.0, 1.0);
    let glow = if d > 0.0 { 0.5 * (1.0 - d / reach).clamp(0.0, 1.0).powi(2) } else { 0.0 };
    // Like a pane lit from above, with its brightest line next to the window.
    let white = 0.3 * (1.0 - y / h).clamp(0.0, 1.0) + if d < k { 0.3 } else { 0.0 };
    (edge.max(glow), white)
}
fn paint(s: Strip, size: (f32, f32), round: f32, k: f32, colour: Color) -> Vec<u8> {
    let mut out = Vec::with_capacity((s[2] * s[3] * 4) as usize);
    for y in 0..s[3] {
        for x in 0..s[2] {
            let (a, white) = light((s[0] + x) as f32 + 0.5, (s[1] + y) as f32 + 0.5, size, round, k);
            let c = colour.mix(Color::WHITE, white);
            out.extend([c.b * a, c.g * a, c.r * a, a].map(|v| (v * 255.0).round() as u8));
        }
    }
    out
}

struct Rim {
    of: isize,
    strips: [HWND; 4],
    hooks: Vec<HWINEVENTHOOK>,
    /// Size, scale and colour it was painted for.
    painted: Option<(i32, i32, u32, Color)>,
}
impl Rim {
    fn new(of: isize) -> Option<Rim> {
        unsafe {
            let mut r = Rim { of, strips: Default::default(), hooks: vec![], painted: None };
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            for s in &mut r.strips {
                *s = CreateWindowExW(ex, w!("Static"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()?;
            }
            let pid = wins::pid(hwnd(of));
            for (from, to) in [
                (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            ] {
                r.hooks.push(SetWinEventHook(from, to, None, Some(seen), pid, 0, WINEVENT_OUTOFCONTEXT));
            }
            Some(r)
        }
    }
    /// Where the window is seen, unless there is nothing of it, or nothing around it.
    fn frame(&self) -> Option<RECT> {
        unsafe {
            let w = hwnd(self.of);
            if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || IsZoomed(w).as_bool() || wins::cloaked(w) || wins::fullscreen(self.of).is_some() {
                return None;
            }
            let mut r = RECT::default();
            DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?;
            Some(r)
        }
    }
    fn place(&mut self, colour: Color) {
        let dpi = unsafe { GetDpiForWindow(hwnd(self.of)) }.max(96);
        let k = dpi as f32 / 96.0;
        let (reach, round) = ((REACH * k).ceil() as i32, if win11() { (ROUND * k).round() as i32 } else { 0 });
        let Some(f) = self.frame().filter(|f| (f.right - f.left).min(f.bottom - f.top) > 2 * round) else {
            for s in self.strips {
                let _ = unsafe { ShowWindow(s, SW_HIDE) };
            }
            return;
        };
        let (w, h) = (f.right - f.left, f.bottom - f.top);
        let places = strips(w, h, reach, round);
        let new = Some((w, h, dpi, colour));
        if self.painted != new {
            self.painted = new;
            for (to, s) in self.strips.into_iter().zip(places) {
                show(to, (f.left + s[0], f.top + s[1]), (s[2], s[3]), &paint(s, (w as f32, h as f32), round as f32, k, colour));
            }
        }
        unsafe {
            // All at once, right under the window: what lies over the window lies over its rim too.
            let Ok(mut all) = BeginDeferWindowPos(4) else { return };
            for (to, s) in self.strips.into_iter().zip(places) {
                let how = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
                match DeferWindowPos(all, to, Some(hwnd(self.of)), f.left + s[0], f.top + s[1], 0, 0, how) {
                    Ok(a) => all = a,
                    Err(_) => return,
                }
            }
            let _ = EndDeferWindowPos(all);
        }
    }
}
impl Drop for Rim {
    fn drop(&mut self) {
        unsafe {
            for h in self.hooks.drain(..) {
                let _ = UnhookWinEvent(h);
            }
            for s in self.strips.into_iter().filter(|s| !s.is_invalid()) {
                let _ = DestroyWindow(s);
            }
        }
    }
}
/// Give a layered window its picture, with premultiplied alpha.
fn show(to: HWND, (x, y): (i32, i32), (w, h): (i32, i32), bgra: &[u8]) {
    unsafe {
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        if let Ok(b) = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0) {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
            let was = SelectObject(dc, b.into());
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(to, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, was);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::id;
    #[test]
    fn the_strips_go_round_without_a_gap() {
        let (w, h, reach, round) = (300, 200, 9, 8);
        let all = strips(w, h, reach, round);
        let inside = |x: i32, y: i32| all.iter().filter(|s| (s[0]..s[0] + s[2]).contains(&x) && (s[1]..s[1] + s[3]).contains(&y)).count();
        for y in -reach..h + reach {
            for x in -reach..w + reach {
                let around = x < 0 || y < 0 || x >= w || y >= h;
                assert!(inside(x, y) == 1 || !around && inside(x, y) == 0, "{x} {y}");
            }
        }
    }
    #[test]
    fn the_rim_is_around_the_window_and_fades() {
        let at = |x, y| light(x, y, (300.0, 200.0), 8.0, 1.0).0;
        assert_eq!(at(150.0, 100.0), 0.0, "nothing under the window");
        assert_eq!(at(-1.5, 100.0), 1.0);
        assert!(at(-5.0, 100.0) > at(-7.0, 100.0) && at(-7.0, 100.0) > 0.0);
        assert_eq!(at(-9.5, 100.0), 0.0);
        assert!(at(-8.0, -8.0) < 0.05, "the corners are round");
    }
    #[test]
    #[ignore = "opens a window"]
    fn a_window_goes_up_and_comes_down() {
        unsafe {
            let h = id(CreateWindowExW(WS_EX_NOACTIVATE, w!("Static"), w!("pin"), WS_OVERLAPPEDWINDOW, 200, 200, 400, 300, None, None, None, None).unwrap());
            assert_eq!(toggle(h, Color::WHITE), None, "not one of ours");
            assert!(lift(h, true) && topmost(h));
            assert!(lift(h, false) && !topmost(h));
            let _ = DestroyWindow(hwnd(h));
        }
    }
}

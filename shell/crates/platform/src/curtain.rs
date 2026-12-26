//! Unlocking: the blurred wallpaper with Vitral's padlock, which opens and is gone within a second.
//! Its windows let every click and key through.
use crate::image::{decode, Pixels};
use crate::lock::{home, log};
use crate::util::{monitors, thread, Monitor};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How many locks there were, and the last of them that was unlocked.
static LOCKS: AtomicU32 = AtomicU32::new(0);
static FREED: AtomicU32 = AtomicU32::new(0);
const CLASS: PCWSTR = w!("VitralShellCurtain");

pub(crate) fn session(locked: bool) {
    if !locked {
        FREED.store(LOCKS.load(SeqCst), SeqCst);
        return;
    }
    let n = LOCKS.fetch_add(1, SeqCst) + 1;
    thread("padlock", move || {
        if let Err(e) = unsafe { greet(n) } {
            log(&format!("no padlock: {e:?}"));
        }
    });
}

/// The curtain of the `n`th lock: up behind the lock screen, open soon after the unlock.
unsafe fn greet(n: u32) -> Result<()> {
    if full() {
        log("lock: full screen in front, no curtain");
        return Ok(());
    }
    let (mut c, places) = (Curtain::new()?, monitors());
    let (mut was, mut asked) = (false, Instant::now());
    while FREED.load(SeqCst) < n {
        listen();
        if asked.elapsed() > Duration::from_secs(1) {
            // The message may get lost: never leave the screens covered.
            asked = Instant::now();
            let shut = shut();
            if was && !shut {
                log("unlock: no message came");
                break;
            }
            was |= shut;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    if full() {
        log("unlock: full screen in front, no curtain");
        return Ok(());
    }
    if monitors() != places {
        c = Curtain::new()?;
    }
    // Shut for a moment, so that it can be seen to open.
    let begun = Instant::now();
    loop {
        listen();
        let open = begun.elapsed().saturating_sub(Duration::from_millis(250)).as_secs_f32();
        if open > 0.5 {
            break;
        }
        c.show(open)?;
        std::thread::sleep(Duration::from_millis(15));
    }
    log("unlock: curtain opened");
    Ok(())
}
unsafe fn listen() {
    let mut m = MSG::default();
    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
        DispatchMessageW(&m);
    }
}
unsafe fn shut() -> bool {
    let (mut p, mut n) = (PWSTR::null(), 0);
    if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut p, &mut n).is_err() {
        return false;
    }
    let shut = (*(p.0 as *const WTSINFOEXW)).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
    WTSFreeMemory(p.0 as _);
    shut
}
/// A game or video fills the main screen. The lock screen itself is a CoreWindow.
unsafe fn full() -> bool {
    let h = GetForegroundWindow();
    let (mut r, mut c) = (RECT::default(), [0u16; 64]);
    let n = GetClassNameW(h, &mut c) as usize;
    !["", "Windows.UI.Core.CoreWindow", "Progman", "WorkerW"].contains(&String::from_utf16_lossy(&c[..n]).as_str())
        && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
        && !IsZoomed(h).as_bool()
        && GetWindowRect(h, &mut r).is_ok()
        && r.left <= 0
        && r.top <= 0
        && r.right >= GetSystemMetrics(SM_CXSCREEN)
        && r.bottom >= GetSystemMetrics(SM_CYSCREEN)
}

/// A window that shows a picture with transparency.
struct Sheet {
    h: HWND,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    px: *mut u8,
    at: POINT,
    size: SIZE,
}
impl Sheet {
    unsafe fn new(at: POINT, size: SIZE) -> Result<Sheet> {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        // Only the first time; later it is there already.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, ..Default::default() });
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut px, None, 0)?;
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!(""), WS_POPUP, at.x, at.y, size.cx, size.cy, None, None, Some(inst), None).inspect_err(|_| {
            let _ = DeleteObject(bmp.into());
        })?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        Ok(Sheet { h, dc, bmp, old, px: px as _, at, size })
    }
    fn bits(&mut self) -> &mut [u8] {
        // As large as the section that was made for it.
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.size.cx * self.size.cy * 4) as usize) }
    }
    unsafe fn show(&self, alpha: f32) -> Result<()> {
        let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (alpha * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        UpdateLayeredWindow(self.h, None, Some(&self.at), Some(&self.size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&how), ULW_ALPHA)
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.h);
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Curtain {
    walls: Vec<Sheet>,
    lock: Sheet,
    k: f32,
    seed: [f32; 3],
    alpha: f32,
}
impl Curtain {
    unsafe fn new() -> Result<Curtain> {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let pic = decode(&std::fs::read(home().join("vitral-blur.jpg"))?, 0)?;
        let all = monitors();
        let mut walls = vec![];
        for m in &all {
            let mut s = Sheet::new(POINT { x: m.x, y: m.y }, SIZE { cx: m.w, cy: m.h })?;
            cover(&pic, m.w as usize, m.h as usize, s.bits());
            walls.push(s);
        }
        let Monitor { x, y, w, h, scale: k, .. } = all.into_iter().find(|m| m.primary).ok_or(Error::from(E_FAIL))?;
        let side = (SIDE * 1.3 * k) as i32;
        let lock = Sheet::new(POINT { x: x + (w - side) / 2, y: y + (h - side) / 2 }, SIZE { cx: side, cy: side })?;
        let seed = smooth_core::color::Color::parse(std::fs::read_to_string(home().join("vitral-color.txt")).unwrap_or_default().split(' ').next().unwrap_or(""));
        let seed = seed.map_or([150.0; 3], |c| [c.r, c.g, c.b].map(|v| v * 255.0));
        let mut new = Curtain { walls, lock, k, seed, alpha: -1.0 };
        new.show(0.0)?;
        Ok(new)
    }
    /// `open`: seconds since it began to open.
    unsafe fn show(&mut self, open: f32) -> Result<()> {
        let alpha = 1.0 - smooth((open - 0.2) / 0.3);
        if alpha != self.alpha {
            for w in &self.walls {
                w.show(alpha)?;
            }
            self.alpha = alpha;
        }
        let (side, k, seed) = (self.lock.size.cx as usize, self.k, self.seed);
        padlock(self.lock.bits(), side, k, seed, open);
        self.lock.show(alpha)?;
        // The bars put themselves on top now and then. All of ours in one step: one by one, the
        // wallpaper would cover the padlock in between.
        let (mut all, mut over) = (BeginDeferWindowPos(self.walls.len() as i32 + 1)?, HWND_TOPMOST);
        for s in std::iter::once(&self.lock).chain(&self.walls) {
            all = DeferWindowPos(all, s.h, Some(over), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)?;
            over = s.h;
        }
        EndDeferWindowPos(all)
    }
}
/// The picture filling `w` x `h`, its middle in the middle.
fn cover(p: &Pixels, w: usize, h: usize, out: &mut [u8]) {
    let (pw, ph) = (p.w as usize, p.h as usize);
    let s = (pw as f32 / w as f32).min(ph as f32 / h as f32);
    let (ox, oy) = ((pw as f32 - w as f32 * s) / 2.0, (ph as f32 - h as f32 * s) / 2.0);
    let split = |v: f32, most: usize| {
        let v = (v - 0.5).clamp(0.0, most as f32 - 1.0);
        (v as usize, (v as usize + 1).min(most - 1), (v.fract() * 256.0) as u32)
    };
    let xs: Vec<_> = (0..w).map(|x| split(ox + (x as f32 + 0.5) * s, pw)).collect();
    for y in 0..h {
        let (y0, y1, fy) = split(oy + (y as f32 + 0.5) * s, ph);
        for (x, &(x0, x1, fx)) in xs.iter().enumerate() {
            let o = (y * w + x) * 4;
            for c in 0..3 {
                let v = |x: usize, y: usize| p.bgra[(y * pw + x) * 4 + c] as u32;
                out[o + c] = (((v(x0, y0) * (256 - fx) + v(x1, y0) * fx) * (256 - fy) + (v(x0, y1) * (256 - fx) + v(x1, y1) * fx) * fy) >> 16) as u8;
            }
            out[o + 3] = 255;
        }
    }
}

/// The side of the padlock's square, in units of the interface.
const SIDE: f32 = 132.0;
fn smooth(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}
/// The lock screen's colour rule: this seed at another lightness, with no more than `most` of colour (OKLab).
fn tone(seed: [f32; 3], l: f32, most: f32) -> [f32; 3] {
    let [r, g, b] = seed.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let x = (0.41222147 * r + 0.53633254 * g + 0.05144599 * b).cbrt();
    let y = (0.2119035 * r + 0.68069955 * g + 0.10739696 * b).cbrt();
    let z = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
    let (a, b) = (1.9779985 * x - 2.4285922 * y + 0.4505937 * z, 0.02590404 * x + 0.78277177 * y - 0.80867577 * z);
    let k = (most / a.hypot(b).max(1e-6)).min(1.0);
    let (a, b) = (a * k, b * k);
    let x = (l + 0.39633778 * a + 0.21580376 * b).powi(3);
    let y = (l - 0.10556135 * a - 0.06385417 * b).powi(3);
    let z = (l - 0.08948418 * a - 1.2914855 * b).powi(3);
    [4.0767417 * x - 3.3077116 * y + 0.23096993 * z, -1.268438 * x + 2.6097574 * y - 0.3413194 * z, -0.00419609 * x - 0.70341861 * y + 1.7076147 * z].map(|v| {
        let v = v.clamp(0.0, 1.0);
        255.0 * if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    })
}
fn padlock(out: &mut [u8], n: usize, k: f32, seed: [f32; 3], open: f32) {
    let (ink, glass) = (tone(seed, 0.765, 0.16), tone(seed, 0.2, 0.03));
    let grow = 1.0 + 0.12 * smooth(open / 0.5);
    let lift = 3.0 * smooth(open / 0.28);
    let boxed = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let (dx, dy) = (x.abs() - w + r, y.abs() - h + r);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
    };
    // The icon is drawn on 24 x 24.
    let (half, unit) = (SIDE / 2.0, SIDE * 76.0 / 170.0 / 24.0);
    for py in 0..n {
        for px in 0..n {
            let of = |p: usize| (p as f32 + 0.5 - n as f32 / 2.0) / k / grow;
            let (x, y) = (of(px), of(py));
            let cut = |d: f32| (0.5 - d * k * grow).clamp(0.0, 1.0);
            let square = boxed(x, y, half, half, half * 0.635);
            let (body, edge) = (cut(square), cut((square + 0.6).abs() - 0.6) * (0.2 + 0.18 * (y / half).abs()));
            let (ix, iy) = (x / unit + 12.0, y / unit + 11.5);
            let case = boxed(ix - 12.0, iy - 15.0, 8.0, 7.0, 2.0).max(2.0 - (ix - 12.0).hypot(iy - 15.0));
            // The bow rises; its left leg leaves the case.
            let sy = iy + lift;
            let bow = if sy < 6.0 {
                ((ix - 12.0).hypot(sy - 6.0) - 4.0).abs() - 1.0
            } else {
                let leg = |x: f32, end: f32| ((ix - x).abs() - 1.0).max(iy - end);
                leg(8.0, 8.5 - lift).min(leg(16.0, 8.5))
            };
            let mark = cut(case.min(bow) * unit);
            let o = (py * n + px) * 4;
            for (c, i) in [(0, 2), (1, 1), (2, 0)] {
                let under = glass[i] * 0.55 * (1.0 - edge) + 255.0 * edge;
                out[o + c] = ((under * (1.0 - mark) + ink[i] * mark) * body) as u8;
            }
            out[o + 3] = (((0.55 * (1.0 - edge) + edge) * (1.0 - mark) + mark) * body * 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draws_the_padlock() {
        let mut seen = vec![];
        for open in [0.0, 0.15, 0.3] {
            let n = 343;
            let mut px = vec![0; n * n * 4];
            padlock(&mut px, n, 2.0, [30.0, 139.0, 68.0], open);
            assert_eq!(px[3], 0, "a clear corner");
            assert!(px.chunks_exact(4).all(|c| c[..3].iter().all(|v| *v <= c[3].saturating_add(1))), "{open}: not premultiplied");
            assert!(!seen.contains(&px));
            seen.push(px);
        }
    }
    #[test]
    fn the_picture_fills_every_screen() {
        let p = Pixels { w: 8, h: 4, bgra: [9, 90, 200, 255].repeat(32) };
        let mut out = vec![0; 30 * 50 * 4];
        cover(&p, 30, 50, &mut out);
        assert!(out.chunks_exact(4).all(|c| c == [9, 90, 200, 255]));
    }
}

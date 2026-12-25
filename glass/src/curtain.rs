//! Seelen draws its bars from nothing at sign-in. Until they are ready the blurred wallpaper with Vitral's padlock covers the screens; its windows let every click and key through.
//! It also reloads them after every unlock, 2 or 3 s: a picture of them, taken at the lock, stands in their place meanwhile, behind the same curtain, put up at the lock and opened after a fixed moment. Do not make it reload early, behind the lock screen: a real unlock 3 s later left a widget stuck (2026-12-25).
use crate::{gpu::{Gpu, Tap}, wall::{decode, home, log, Pic}};
use std::{sync::atomic::{AtomicU32, Ordering::*}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::*, RemoteDesktop::*, WinRT::*}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

/// How many of Seelen's bars have something drawn in them now; the main loop looks.
pub static BARS: AtomicU32 = AtomicU32::new(0);
pub fn watch(logon: bool) {
    if logon && home().join("vitral-blur.jpg").exists() { std::thread::spawn(|| if let Err(e) = unsafe { run() } { log(&format!("FAILED curtain: {e:?}")) }); }
}
static SESSION: AtomicU32 = AtomicU32::new(0);
/// How many locks there were, and the last of them that was unlocked.
static LOCKS: AtomicU32 = AtomicU32::new(0);
static FREED: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_WTSSESSION_CHANGE && [WTS_SESSION_LOCK, WTS_SESSION_UNLOCK].contains(&(w.0 as u32)) { SESSION.store(w.0 as u32, SeqCst) }
    DefWindowProcW(h, m, w, l)
}
unsafe fn class(inst: HINSTANCE) { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("VitralCurtain"), ..Default::default() }); }

/// A picture of a window: where it is, its size and its premultiplied BGRA.
pub type Photo = (POINT, SIZE, Vec<u8>);
/// Whether the pictures stand in for the bars. `gone`: the real ones were seen empty since the unlock; `full`: as many as before the lock are drawn.
fn stands(since: Duration, gone: bool, full: bool, still: Duration) -> bool {
    let ms = Duration::from_millis;
    since < ms(8000) && if full { still < ms(300) || (!gone && since < ms(1500)) } else { true }
}
/// Whether a widget on the desktop has loaded: drawn, and still for a while. Seelen sometimes loads one a second time about 3 s after the unlock.
fn loaded(since: Duration, drawn: bool, still: Duration) -> bool { since > Duration::from_secs(8) || (drawn && since > Duration::from_secs(3) && still > Duration::from_millis(1200)) }
const GRID: usize = 12;
pub fn coarse(px: &[u8], w: usize, h: usize) -> Vec<[u8; 4]> {
    (0..GRID * GRID).map(|i| {
        let (xs, ys) = (i % GRID * w / GRID..(i % GRID + 1) * w / GRID, i / GRID * h / GRID..(i / GRID + 1) * h / GRID);
        let (mut sum, n) = ([0u32; 4], (xs.len() * ys.len()).max(1) as u32);
        for y in ys { for x in xs.clone() { for c in 0..4 { sum[c] += px[(y * w + x) * 4 + c] as u32 } } }
        sum.map(|v| (v / n) as u8)
    }).collect()
}
/// How far apart two of those are, 0 to 255.
fn apart(a: &[[u8; 4]], b: &[[u8; 4]]) -> f32 { a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / (a.len() * 4).max(1) as f32 }
fn weight(a: &[[u8; 4]]) -> u32 { a.iter().map(|c| c[3] as u32).sum() }

/// The picture of a widget on the desktop. It goes right over the real one, under the user's windows, until that one has loaded.
struct Double { sheet: Sheet, h: HWND, weight: u32, tap: Option<Tap>, serial: u64, last: Vec<[u8; 4]>, changed: Instant, on: bool }
/// Puts a picture right over its real window. The glass goes between them (`Ghosts::over`): it is opaque, so the half-loaded one does not show through.
unsafe fn stack(sheet: HWND, real: HWND) {
    let Ok(first) = GetWindow(real, GW_HWNDPREV) else { return };
    let mut up = first;
    while up != sheet {
        let mut c = [0u16; 16];
        let n = GetClassNameW(up, &mut c) as usize;
        let next = if String::from_utf16_lossy(&c[..n]) == "VitralGlass" { GetWindow(up, GW_HWNDPREV).ok() } else { None };
        let Some(next) = next else { let _ = SetWindowPos(sheet, Some(first), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW); return };
        up = next;
    }
}
impl Double {
    unsafe fn step(&mut self, g: &Gpu, since: Option<Duration>) {
        if !self.on { return }
        stack(self.sheet.h, self.h);
        let Some(since) = since else { return };
        let tap = self.tap.get_or_insert_with(|| Tap::new(g, self.h));
        tap.next(g);
        if tap.serial != self.serial {
            self.serial = tap.serial;
            if let Some(now) = tap.coarse(g) { if self.last.is_empty() || apart(&now, &self.last) > 3. { (self.last, self.changed) = (now, Instant::now()) } }
        }
        if loaded(since, weight(&self.last) * 2 > self.weight, self.changed.elapsed()) {
            log(&format!("unlock: a widget is back after {} ms", since.as_millis()));
            self.on = false;
            self.tap = None;
            let _ = ShowWindow(self.sheet.h, SW_HIDE);
        }
    }
}
/// Seelen's windows as they were at the lock. Lives in the main loop.
pub struct Ghosts { inst: HINSTANCE, ear: HWND, heard: bool, tried: Instant, sheets: Vec<(HWND, Sheet)>, doubles: Vec<Double>, bars: u32, unlocked: Option<Instant>, gone: bool, last: u32, changed: Instant, shown: bool, begun: bool }
impl Ghosts {
    pub unsafe fn new(inst: HINSTANCE) -> Result<Self> {
        class(inst);
        let ear = CreateWindowExW(WS_EX_TOOLWINDOW, w!("VitralCurtain"), w!("Vitral Session"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        let now = Instant::now();
        Ok(Self { inst, ear, heard: WTSRegisterSessionNotification(ear, NOTIFY_FOR_THIS_SESSION).is_ok(), tried: now, sheets: vec![], doubles: vec![], bars: 0, unlocked: None, gone: false, last: 0, changed: now, shown: false, begun: false })
    }
    /// True while the picture of the glass must stay as it is. `photos` takes the pictures, each with its window and whether that is always on top.
    pub unsafe fn hold(&mut self, g: &Gpu, photos: impl FnOnce() -> Vec<(HWND, bool, Photo)>) -> bool {
        if !self.heard && self.tried.elapsed() > Duration::from_secs(1) { (self.heard, self.tried) = (WTSRegisterSessionNotification(self.ear, NOTIFY_FOR_THIS_SESSION).is_ok(), Instant::now()) } // its service starts after us at sign-in
        let bars = BARS.load(SeqCst);
        match SESSION.swap(0, SeqCst) {
            WTS_SESSION_LOCK => {
                if !((self.shown || self.doubles.iter().any(|d| d.on)) && self.unlocked.is_some()) { // locked again while they load: the pictures from before are the good ones
                    (self.sheets, self.doubles) = (vec![], vec![]);
                    for (h, top, (at, size, px)) in photos() {
                        let Ok(mut sheet) = Sheet::new(self.inst, at, size) else { continue };
                        sheet.bits().copy_from_slice(&px);
                        if sheet.show(1.).is_err() { continue }
                        if top { self.sheets.push((h, sheet)); continue }
                        let _ = SetWindowPos(sheet.h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                        self.doubles.push(Double { sheet, h, weight: weight(&coarse(&px, size.cx as usize, size.cy as usize)), tap: None, serial: 0, last: vec![], changed: Instant::now(), on: true });
                    }
                    self.bars = bars;
                }
                (self.unlocked, self.begun) = (None, true);
                self.put(true);
                let n = LOCKS.fetch_add(1, SeqCst) + 1;
                std::thread::spawn(move || if let Err(e) = unsafe { greet(n) } { log(&format!("FAILED padlock: {e:?}")) });
            }
            WTS_SESSION_UNLOCK if self.begun => {
                (self.unlocked, self.gone, self.last, self.changed) = (Some(Instant::now()), false, bars, Instant::now());
                FREED.store(LOCKS.load(SeqCst), SeqCst); // the pictures are up since the lock: raised now, they would cover the curtain
            }
            _ => {}
        }
        if !self.begun { return false }
        for d in &mut self.doubles { d.step(g, self.unlocked.map(|u| u.elapsed())) }
        let Some(at) = self.unlocked else { return true };
        if bars != self.last { (self.last, self.changed) = (bars, Instant::now()) }
        self.gone |= bars < self.bars;
        let on = stands(at.elapsed(), self.gone, bars >= self.bars, self.changed.elapsed());
        if on != self.shown { log(&format!("unlock: {} ms, {bars} of {} bars, {}", at.elapsed().as_millis(), self.bars, if on { "picture again" } else { "real ones" })); self.put(on) }
        if on { for (h, s) in &self.sheets { stack(s.h, *h) } }
        if at.elapsed() > Duration::from_secs(8) { (self.sheets, self.doubles, self.begun, self.unlocked) = (vec![], vec![], false, None) }
        on
    }
    /// What the glass of a Seelen window goes under: its picture while that is up.
    pub fn over(&self, h: HWND) -> HWND {
        self.doubles.iter().find(|d| d.on && d.h == h).map(|d| d.sheet.h).or_else(|| self.sheets.iter().find(|s| self.shown && s.0 == h).map(|s| s.1.h)).unwrap_or(h)
    }
    unsafe fn put(&mut self, on: bool) {
        self.shown = on;
        for (_, s) in &self.sheets { let _ = SetWindowPos(s.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }); }
    }
}
unsafe fn run() -> Result<()> {
    RoInitialize(RO_INIT_MULTITHREADED)?;
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    class(inst);
    let (mut bars, mut changed) = (0, Instant::now());
    wait(Curtain::new(inst)?, true, |since| {
        let now = BARS.load(SeqCst);
        if now != bars { (bars, changed) = (now, Instant::now()) }
        let go = ready(bars, changed.elapsed(), since);
        if go { log(&format!("sign-in: {bars} bars after {} ms", since.as_millis())) }
        go
    });
    Ok(())
}
/// The curtain of the `n`th lock: up behind the lock screen, open soon after the unlock. It does not wait for the bars, their pictures are there.
unsafe fn greet(n: u32) -> Result<()> {
    if game() { log("lock: full screen in front, no curtain"); return Ok(()) }
    let _ = RoInitialize(RO_INIT_MULTITHREADED);
    let inst = GetModuleHandleW(None)?.into();
    let (mut c, places) = (Curtain::new(inst)?, crate::monitors());
    let (mut was, mut asked) = (false, Instant::now());
    while FREED.load(SeqCst) < n {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        if asked.elapsed() > Duration::from_secs(1) { // the message may get lost: never leave the screens covered
            asked = Instant::now();
            let shut = locked();
            if was && !shut { log("unlock: no message came"); break }
            was |= shut;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    if game() { log("unlock: full screen in front, no curtain"); return Ok(()) }
    if crate::monitors() != places { c = Curtain::new(inst)? }
    wait(c, false, |since| since > Duration::from_millis(250));
    log("unlock: curtain opened");
    Ok(())
}
unsafe fn locked() -> bool {
    let (mut p, mut n) = (PWSTR::null(), 0);
    if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut p, &mut n).is_err() { return false }
    let shut = (*(p.0 as *const WTSINFOEXW)).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
    WTSFreeMemory(p.0 as _);
    shut
}
/// A game or video fills the main screen. The lock screen itself is a CoreWindow.
unsafe fn game() -> bool {
    let h = GetForegroundWindow();
    let (mut r, mut c) = (RECT::default(), [0u16; 64]);
    let n = GetClassNameW(h, &mut c) as usize;
    !["", "Windows.UI.Core.CoreWindow", "Progman", "WorkerW"].contains(&String::from_utf16_lossy(&c[..n]).as_str())
        && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0 && !IsZoomed(h).as_bool() && GetWindowRect(h, &mut r).is_ok()
        && r.left <= 0 && r.top <= 0 && r.right >= GetSystemMetrics(SM_CXSCREEN) && r.bottom >= GetSystemMetrics(SM_CYSCREEN)
}
fn ready(bars: u32, still: Duration, since: Duration) -> bool { since > Duration::from_secs(20) || (bars >= 2 && still > Duration::from_millis(250)) }
/// Shows it until `go`, given the time since it began, says to open. `ring`: the one that goes round while there is something to wait for.
unsafe fn wait(mut c: Curtain, ring: bool, mut go: impl FnMut(Duration) -> bool) {
    let (begun, mut open) = (Instant::now(), None::<Instant>);
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        if open.is_none() && go(begun.elapsed()) { open = Some(Instant::now()) }
        let t = open.map_or(0., |o| o.elapsed().as_secs_f32());
        if t > 0.5 || c.show(if ring { begun.elapsed().as_secs_f32() } else { 0. }, t).is_err() { return }
        std::thread::sleep(Duration::from_millis(15));
    }
}

struct Sheet { h: HWND, dc: HDC, bmp: HBITMAP, old: HGDIOBJ, px: *mut u8, at: POINT, size: SIZE }
impl Sheet {
    unsafe fn new(inst: HINSTANCE, at: POINT, size: SIZE) -> Result<Self> {
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("VitralCurtain"), w!("Vitral Curtain"), WS_POPUP, at.x, at.y, size.cx, size.cy, None, None, Some(inst), None)?;
        let dc = CreateCompatibleDC(None);
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut px, None, 0)?;
        let old = SelectObject(dc, bmp.into());
        Ok(Self { h, dc, bmp, old, px: px as _, at, size })
    }
    unsafe fn bits(&mut self) -> &mut [u8] { std::slice::from_raw_parts_mut(self.px, (self.size.cx * self.size.cy * 4) as usize) }
    unsafe fn show(&self, alpha: f32) -> Result<()> {
        let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (alpha * 255.) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        UpdateLayeredWindow(self.h, None, Some(&self.at), Some(&self.size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&how), ULW_ALPHA)
    }
}
impl Drop for Sheet { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.h); SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } } }

struct Curtain { walls: Vec<Sheet>, lock: Sheet, k: f32, seed: [f32; 3], alpha: f32 }
impl Curtain {
    unsafe fn new(inst: HINSTANCE) -> Result<Self> {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let pic = decode(&home().join("vitral-blur.jpg"))?;
        let mut walls = Vec::new();
        let (mut mid, mut k) = (POINT { x: GetSystemMetrics(SM_CXSCREEN) / 2, y: GetSystemMetrics(SM_CYSCREEN) / 2 }, 1.);
        for (r, scale) in crate::monitors() {
            if (r.left, r.top) == (0, 0) { (mid, k) = (POINT { x: r.right / 2, y: r.bottom / 2 }, scale) }
            let mut s = Sheet::new(inst, POINT { x: r.left, y: r.top }, SIZE { cx: r.right - r.left, cy: r.bottom - r.top })?;
            let (w, h) = (s.size.cx as usize, s.size.cy as usize);
            cover(&pic, w, h, s.bits());
            walls.push(s);
        }
        let side = (SIDE * 1.3 * k) as i32;
        let lock = Sheet::new(inst, POINT { x: mid.x - side / 2, y: mid.y - side / 2 }, SIZE { cx: side, cy: side })?;
        let hex = std::fs::read_to_string(home().join("vitral-color.txt")).unwrap_or_default();
        let c = |i: usize| hex.get(i..i + 2).and_then(|v| u8::from_str_radix(v, 16).ok()).unwrap_or(150) as f32;
        let mut new = Self { walls, lock, k, seed: [c(1), c(3), c(5)], alpha: -1. };
        new.show(0., 0.)?;
        Ok(new)
    }
    /// `t`: seconds the ring has been going, 0 for none; `open`: since the bars came.
    unsafe fn show(&mut self, t: f32, open: f32) -> Result<()> {
        let alpha = 1. - smooth((open - 0.2) / 0.3);
        if alpha != self.alpha { for w in &self.walls { w.show(alpha)? } self.alpha = alpha; }
        let (side, k, seed) = (self.lock.size.cx, self.k, self.seed);
        padlock(self.lock.bits(), side as usize, k, seed, t, open);
        self.lock.show(alpha)?;
        // Seelen puts its bars on top as they come. All of ours in one step: one by one, the wallpaper would cover the padlock in between
        let (mut all, mut over) = (BeginDeferWindowPos(self.walls.len() as i32 + 1)?, HWND_TOPMOST);
        for s in std::iter::once(&self.lock).chain(&self.walls) { all = DeferWindowPos(all, s.h, Some(over), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)?; over = s.h; }
        EndDeferWindowPos(all)
    }
}
/// The picture filling w x h, its middle in the middle.
fn cover(p: &Pic, w: usize, h: usize, out: &mut [u8]) {
    let s = (p.w as f32 / w as f32).min(p.h as f32 / h as f32);
    let (ox, oy) = ((p.w as f32 - w as f32 * s) / 2., (p.h as f32 - h as f32 * s) / 2.);
    let split = |v: f32, most: usize| { let v = (v - 0.5).clamp(0., most as f32 - 1.); (v as usize, (v as usize + 1).min(most - 1), (v.fract() * 256.) as u32) };
    let xs: Vec<_> = (0..w).map(|x| split(ox + (x as f32 + 0.5) * s, p.w)).collect();
    for y in 0..h {
        let (y0, y1, fy) = split(oy + (y as f32 + 0.5) * s, p.h);
        for (x, &(x0, x1, fx)) in xs.iter().enumerate() {
            let o = (y * w + x) * 4;
            for c in 0..3 {
                let v = |x: usize, y: usize| p.px[(y * p.w + x) * 4 + c] as u32;
                out[o + c] = (((v(x0, y0) * (256 - fx) + v(x1, y0) * fx) * (256 - fy) + (v(x0, y1) * (256 - fx) + v(x1, y1) * fx) * fy) >> 16) as u8;
            }
            out[o + 3] = 255;
        }
    }
}

const SIDE: f32 = 132.; // CSS px of the padlock's square
fn smooth(v: f32) -> f32 { let v = v.clamp(0., 1.); v * v * (3. - 2. * v) }
/// The lock screen's colour rule: this seed at another lightness, with no more than `most` of colour (OKLab).
fn tone(seed: [f32; 3], l: f32, most: f32) -> [f32; 3] {
    let [r, g, b] = seed.map(|v| { let v = v / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    let (x, y, z) = ((0.41222147 * r + 0.53633254 * g + 0.05144599 * b).cbrt(), (0.2119035 * r + 0.68069955 * g + 0.10739696 * b).cbrt(), (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt());
    let (a, b) = (1.9779985 * x - 2.4285922 * y + 0.4505937 * z, 0.02590404 * x + 0.78277177 * y - 0.80867577 * z);
    let k = (most / a.hypot(b).max(1e-6)).min(1.);
    let (a, b) = (a * k, b * k);
    let (x, y, z) = ((l + 0.39633778 * a + 0.21580376 * b).powi(3), (l - 0.10556135 * a - 0.06385417 * b).powi(3), (l - 0.08948418 * a - 1.2914855 * b).powi(3));
    [4.0767417 * x - 3.3077116 * y + 0.23096993 * z, -1.268438 * x + 2.6097574 * y - 0.3413194 * z, -0.00419609 * x - 0.70341861 * y + 1.7076147 * z]
        .map(|v| { let v = v.clamp(0., 1.); 255. * if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } })
}
fn padlock(out: &mut [u8], n: usize, k: f32, seed: [f32; 3], t: f32, open: f32) {
    let (ink, glass) = (tone(seed, 0.765, 0.16), tone(seed, 0.2, 0.03));
    let grow = 1. + 0.12 * smooth(open / 0.5);
    let lift = 3. * smooth(open / 0.28);
    let ring = smooth(t / 0.3) * (1. - smooth(open / 0.2));
    let boxed = |x: f32, y: f32, w: f32, h: f32, r: f32| { let (dx, dy) = (x.abs() - w + r, y.abs() - h + r); dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r };
    let (half, unit) = (SIDE / 2., SIDE * 76. / 170. / 24.); // the icon is drawn on 24 x 24
    let turn = t * 4.4;
    for py in 0..n { for px in 0..n {
        let of = |p: usize| (p as f32 + 0.5 - n as f32 / 2.) / k / grow;
        let (x, y) = (of(px), of(py));
        let cut = |d: f32| (0.5 - d * k * grow).clamp(0., 1.); // d in CSS px
        let square = boxed(x, y, half, half, half * 0.635);
        let (body, edge) = (cut(square), cut((square + 0.6).abs() - 0.6) * (0.2 + 0.18 * (y / half).abs()));
        let (ix, iy) = (x / unit + 12., y / unit + 11.5);
        let case = boxed(ix - 12., iy - 15., 8., 7., 2.).max(2. - (ix - 12.).hypot(iy - 15.));
        let sy = iy + lift; // the bow rises; its left leg leaves the case
        let bow = if sy < 6. { ((ix - 12.).hypot(sy - 6.) - 4.).abs() - 1. }
            else { let leg = |x: f32, end: f32| ((ix - x).abs() - 1.).max(iy - end); leg(8., 8.5 - lift).min(leg(16., 8.5)) };
        let icon = cut(case.min(bow) * unit);
        let far = (y.atan2(x) - turn).rem_euclid(std::f32::consts::TAU); // the ring: a comet
        let comet = cut((x.hypot(y) - half * 0.76).abs() - 1.4) * ring * (0.12 + 0.88 * (far / std::f32::consts::TAU).powi(3));
        let mark = icon.max(comet);
        let o = (py * n + px) * 4;
        for (c, i) in [(0, 2), (1, 1), (2, 0)] { // premultiplied BGRA
            let under = glass[i] * 0.55 * (1. - edge) + 255. * edge;
            out[o + c] = ((under * (1. - mark) + ink[i] * mark) * body) as u8;
        }
        out[o + 3] = (((0.55 * (1. - edge) + edge) * (1. - mark) + mark) * body * 255.) as u8;
    } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_when_the_bars_are_back() {
        let ms = Duration::from_millis;
        assert!(!ready(1, ms(900), ms(2000)) && !ready(3, ms(100), ms(2000)) && !ready(0, ms(9000), ms(9000)));
        assert!(ready(3, ms(300), ms(2000)) && ready(0, ms(20100), ms(20100))); // never for ever
    }
    #[test]
    fn the_picture_stays_until_the_bars_are_back() {
        let ms = Duration::from_millis;
        assert!(stands(ms(100), false, true, ms(5000))); // still the old ones, about to go
        assert!(stands(ms(1900), true, false, ms(900)) && stands(ms(2600), true, true, ms(100)));
        assert!(!stands(ms(3000), true, true, ms(400)));
        assert!(stands(ms(4000), true, false, ms(10))); // Seelen reloads one a second time
        assert!(!stands(ms(1600), false, true, ms(1600)) && !stands(ms(8001), true, false, ms(0))); // never for ever
    }
    #[test]
    fn a_widget_is_back_when_drawn_and_still() {
        let ms = Duration::from_millis;
        assert!(!loaded(ms(2000), true, ms(2000)) && !loaded(ms(4000), false, ms(2000)) && !loaded(ms(4000), true, ms(300)));
        assert!(loaded(ms(3600), true, ms(1300)) && loaded(ms(8001), false, ms(0)));
        let (w, h) = (240, 360);
        let card = vec![90u8; w * h * 4];
        let (mut line, mut cover) = (card.clone(), card.clone());
        line[200 * w * 4..206 * w * 4].fill(250); // the wave of the song
        cover[..180 * w * 4].fill(200);
        let c = |p: &[u8]| coarse(p, w, h);
        assert!(apart(&c(&card), &c(&line)) < 3. && apart(&c(&card), &c(&cover)) > 20. && weight(&c(&card)) == 90 * 144);
    }
    #[test]
    fn draws_the_padlock() {
        for (name, t, open) in [("shut", 1.3, 0.), ("mid", 1.3, 0.15), ("open", 1.3, 0.3)] {
            let n = 343;
            let mut px = vec![0; n * n * 4];
            padlock(&mut px, n, 2., [30., 139., 68.], t, open);
            assert_eq!(px[3], 0); // clear corner
            assert!(px.chunks_exact(4).all(|c| c[..3].iter().all(|v| *v <= c[3].saturating_add(1))), "{name}: not premultiplied");
            if let Ok(to) = std::env::var("VITRAL_SHOTS") { std::fs::write(format!("{to}/lock-{name}.bgra"), &px).unwrap() }
        }
    }
}

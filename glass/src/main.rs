//! Vitral Glass: draws liquid-glass-react's effect, live, under the pills of the Vitral theme for Seelen UI.
//! Each pill gets a click-through window just below Seelen's own, filled with what the wallpaper and the apps behind show there.
#![windows_subsystem = "windows"]
mod curtain;
mod gpu;
mod layout;
mod lock;
mod song;
mod wall;
use gpu::*;
use layout::*;
use std::{collections::HashMap, time::{Duration, Instant, SystemTime}};
use windows::{core::*, Media::Control::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{LibraryLoader::*, Threading::*, WinRT::*}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

struct Win { h: HWND, r: RECT, pid: u32, zoomed: bool, title: String, usable: bool, desk: bool, full: bool, top: bool }

fn seelen(pid: u32) -> bool { runs(pid, "\\seelen-ui.exe") }
fn runs(pid: u32, exe: &str) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut b, mut n) = ([0u16; 512], 512u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok && String::from_utf16_lossy(&b[..n as usize]).to_lowercase().ends_with(exe)
    }
}
fn windows() -> Vec<Win> { // front to back
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<Win>);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return true.into(); }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let mut r = RECT::default();
        if cloaked != 0 || GetWindowRect(h, &mut r).is_err() || r.right - r.left < 60 || r.bottom - r.top < 30 { return true.into(); }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let (mut t, mut c, mut pid) = ([0u16; 64], [0u16; 64], 0);
        let n = InternalGetWindowText(h, &mut t);
        let m = GetClassNameW(h, &mut c);
        GetWindowThreadProcessId(h, Some(&mut pid));
        let class = String::from_utf16_lossy(&c[..m as usize]);
        let desk = class == "Progman";
        let usable = ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0) == 0 && class != "Progman" && class != "WorkerW" && class != "VitralGlass";
        v.push(Win { h, r, pid, zoomed: IsZoomed(h).as_bool(), title: String::from_utf16_lossy(&t[..n as usize]), usable, desk, full: GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0, top: ex & WS_EX_TOPMOST.0 != 0 });
        true.into()
    }
    let mut v = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}
fn monitors() -> Vec<(RECT, f32)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL {
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (*(l.0 as *mut Vec<(RECT, f32)>)).push((*r, x as f32 / 96.));
        true.into()
    }
    let mut v = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}
fn has(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// What is known of a Seelen window: its live picture (while needed), the size it had and the shapes in it.
#[derive(Default)]
struct Look { tap: Option<Tap>, seen: u64, size: (i32, i32), since: Option<Instant>, found: Vec<Island> }

/// A pill or panel to draw now: its place in screen px, the Seelen window it belongs under and what is behind it.
struct Want { key: (usize, usize), r: RECT, top: f32, bottom: f32, k: f32, over: HWND, screen: RECT, behind: Vec<HWND>, dock: bool }

fn plan(wins: &[Win], own: &HashMap<u32, bool>, playing: bool, told: impl Fn(&RECT) -> String, looks: &HashMap<isize, Look>) -> Vec<Want> {
    let ours = |w: &Win| own.get(&w.pid).copied().unwrap_or(false);
    let mut out = Vec::new();
    for (i, (m, k)) in monitors().into_iter().enumerate() {
        let apps: Vec<&Win> = wins.iter().filter(|w| w.usable && !ours(w)).collect();
        let mid = |w: &Win| has(&m, (w.r.left + w.r.right) / 2, (w.r.top + w.r.bottom) / 2);
        // a game or video in full screen covers it all: draw nothing
        if apps.iter().find(|w| mid(w)).is_some_and(|w| w.full && !w.zoomed && w.r.left <= m.left && w.r.top <= m.top && w.r.right >= m.right && w.r.bottom >= m.bottom) { continue; }
        let menu = wins.iter().find(|w| ours(w) && w.title == "Vitral Helper" && mid(w));
        let mut put = |key: (usize, usize), r: RECT, top: f32, bottom: f32, over: HWND, dock: bool| {
            let a = (AROUND * k).ceil() as i32; // the piece of screen this pill can show
            let (l, t, e, b) = ((r.left - a).max(m.left), (r.top - a).max(m.top), (r.right + a).min(m.right), (r.bottom + a).min(m.bottom));
            let mut behind = Vec::new();
            for w in wins.iter().skip_while(|w| w.h != over).filter(|w| w.desk || (w.usable && !ours(w))) {
                if w.r.left >= e || w.r.right <= l || w.r.top >= b || w.r.bottom <= t { continue }
                behind.push(w.h);
                if w.r.left <= l && w.r.right >= e && w.r.top <= t && w.r.bottom >= b { break }
            }
            behind.reverse();
            if !behind.is_empty() { out.push(Want { key, r, top, bottom, k, over, screen: m, behind, dock }) }
        };
        for (at, w) in wins.iter().enumerate().filter(|(_, w)| ours(w) && mid(w)) {
            if menu.is_some_and(|d| d.h == w.h) { continue } // its pills are known
            let Some(look) = looks.get(&(w.h.0 as isize)) else { continue };
            for (n, p) in look.found.iter().enumerate().filter(|(_, p)| p.clear) {
                let r = RECT { left: w.r.left + p.left, top: w.r.top + p.top, right: w.r.left + p.right, bottom: w.r.top + p.bottom };
                if wins[..at].iter().any(|a| a.usable && !ours(a) && a.r.left <= r.left && a.r.top <= r.top && a.r.right >= r.right && a.r.bottom >= r.bottom) { continue } // nobody sees it
                put((w.h.0 as usize, n), r, p.radius, if r.bottom >= m.bottom { 0. } else { p.radius }, w.h, w.r.left == m.left && w.r.right == m.right && w.r.bottom == m.bottom)
            }
        }
        let mut add = |n: usize, p: Pill, over: HWND| {
            let px = |v: f32| (v * k).round() as i32;
            put((i, n), RECT { left: m.left + px(p.x), top: m.top + px(p.y), right: m.left + px(p.x + p.w), bottom: m.top + px(p.y + p.h) }, p.top * k, p.bottom * k, over, false)
        };
        if let Some(w) = menu {
            let f = |v: i32, o: i32| (v - o) as f32 / k;
            let (left, top, wide, high) = (f(w.r.left, m.left), f(w.r.top, m.top), f(w.r.right, w.r.left), f(w.r.bottom, w.r.top));
            let pills = if wide > 600. { row(&told(&m), top) } else { stack(left, top, wide, high, playing) };
            for (n, p) in pills.into_iter().enumerate() { add(3 + n, p, w.h) }
        }
    }
    out
}

/// Where the dock of screen `m` begins and ends, in px, for the pills beside it.
fn dock_sides(m: &RECT, wins: &[Win], own: &HashMap<u32, bool>, looks: &HashMap<isize, Look>) -> Option<(i32, i32)> {
    let w = wins.iter().find(|w| own.get(&w.pid) == Some(&true) && w.title != "Vitral Helper" && w.r.left == m.left && w.r.right == m.right && w.r.bottom == m.bottom && w.r.bottom - w.r.top > 100)?;
    let shapes = &looks.get(&(w.h.0 as isize))?.found;
    Some((shapes.iter().map(|p| p.left).min()?, shapes.iter().map(|p| p.right).max()?))
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }

fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if std::env::args().any(|a| a == "--again") { std::thread::sleep(Duration::from_secs(2)); }
        CreateMutexW(None, true, w!("VitralGlass"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        RoInitialize(RO_INIT_MULTITHREADED)?;
        curtain::watch(std::env::args().any(|a| a == "--logon"));
        lock::watch();
        wall::watch();
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("VitralGlass"), ..Default::default() });
        let data = std::path::Path::new(&std::env::var("APPDATA").unwrap_or_default()).join("com.seelen.seelen-ui/data");
        song::watch();
        let (sign, place, mut signed, mut docks) = (data.join("ifabi-vitral-ontop/glass"), data.join("ifabi-vitral-ontop"), 0, HashMap::<(i32, i32), (i32, i32)>::new());
        let sessions = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get().ok();
        let gpu = Gpu::new()?;
        let (mut pills, mut taps): (HashMap<(usize, usize), Surface>, HashMap<isize, Tap>) = Default::default();
        let (mut own, mut wants): (HashMap<u32, bool>, Vec<Want>) = Default::default();
        let mut looks: HashMap<isize, Look> = Default::default();
        let mut launcher: Option<(RECT, Instant)> = None; // where it was, and when it was last seen there
        let mut ghosts = curtain::Ghosts::new(inst)?;
        let mut looked = Instant::now() - Duration::from_secs(9);
        let begun = Instant::now();
        let mut moves = BOOL(1); // Windows' own switch for animations
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut moves as *mut _ as _), Default::default());
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { if msg.message == WM_QUIT { return Ok(()); } DispatchMessageW(&msg); }
            if looked.elapsed() > Duration::from_millis(if wants.is_empty() { 300 } else { 60 }) {
                looked = Instant::now();
                let mut wins = windows();
                own.retain(|p, _| wins.iter().any(|w| w.pid == *p));
                for w in &wins { own.entry(w.pid).or_insert_with(|| seelen(w.pid)); }
                // the launcher's question covers the screens with its own picture: its glass stays while that fades in, then goes
                let screens = monitors();
                let mut asking = None;
                wins.retain_mut(|w| {
                    if !own[&w.pid] || w.title != "Vitral Search" { return true }
                    if !screens.iter().any(|(m, _)| w.r.left <= m.left && w.r.top <= m.top && w.r.right >= m.right && w.r.bottom >= m.bottom) { launcher = Some((w.r, Instant::now())); return true }
                    asking = Some(w.h);
                    if let Some(l) = looks.get_mut(&(w.h.0 as isize)) { (l.tap, l.size) = (None, (0, 0)) } // its picture is the question now: measure the launcher again when it is back
                    let Some((r, seen)) = launcher else { return false };
                    (w.r, w.full) = (r, false);
                    seen.elapsed() < Duration::from_millis(600)
                });
                // microsoft-ui-xaml#9990: a new WinUI 3 window drops the always-on-top windows below the normal ones, although they keep the flag
                for n in sunk(&wins.iter().map(|w| (own[&w.pid] && w.top, w.usable && !own[&w.pid] && !w.top)).collect::<Vec<_>>()) {
                    let _ = SetWindowPos(wins[n].h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
                }
                let playing = sessions.as_ref().is_some_and(|s| s.GetCurrentSession().is_ok());
                looks.retain(|h, _| IsWindow(Some(HWND(*h as _))).as_bool()); // a hidden popup keeps its shape for the next time
                for w in wins.iter().filter(|w| own[&w.pid] && w.title != "Vitral Helper" && asking != Some(w.h)) {
                    let (look, size) = (looks.entry(w.h.0 as isize).or_default(), (w.r.right - w.r.left, w.r.bottom - w.r.top));
                    let bar = size.0 > 3 * size.1; // the bar's pills change with no change of size: keep watching
                    // a panel that grows is painted at its new size a moment later: a picture from before has the old shape
                    let settled = look.since.is_some_and(|t| t.elapsed() > Duration::from_millis(800));
                    if !bar && settled && look.seen > 1 && look.size == size && look.found.iter().any(|p| p.clear) { look.tap = None; continue }
                    if look.size != size { (look.size, look.tap, look.since) = (size, None, Some(Instant::now())) }
                    let tap = look.tap.get_or_insert_with(|| { look.seen = 1; Tap::new(&gpu, w.h) });
                    tap.next(&gpu);
                    if tap.serial != look.seen { // the dock's window is much taller than the dock, 56 px at its bottom
                    let dock = bar && size.1 * 12 > size.0;
                    let row = if dock { size.1 - 28 * GetDpiForWindow(w.h) as i32 / 96 } else { size.1 / 2 };
                    if let Some(v) = tap.islands(&gpu, row) { (look.seen, look.found) = (tap.serial, if dock { steady(&look.found, v) } else { v }) } }
                }
                // closed before its new shape was sure: measure it again the next time, or the glass keeps the old one for good
                for (h, l) in &mut looks { if l.since.is_some_and(|t| t.elapsed() < Duration::from_millis(800)) && !wins.iter().any(|w| w.h.0 as isize == *h) { l.size = (0, 0) } }
                curtain::BARS.store(wins.iter().filter(|w| own[&w.pid] && w.r.right - w.r.left > 3 * (w.r.bottom - w.r.top) && looks.get(&(w.h.0 as isize)).is_some_and(|l| !l.found.is_empty())).count() as u32, std::sync::atomic::Ordering::SeqCst);
                let told = |m: &RECT| std::fs::read_to_string(place.join(if (m.left, m.top) == (0, 0) { "pills".into() } else { format!("pills_{}_{}", m.left, m.top) })).unwrap_or_default();
                let hold = ghosts.hold(&gpu, || {
                    let mut seen: Vec<_> = wins.iter().rev().filter(|w| own[&w.pid]).map(|w| (w.h, w.top, Tap::new(&gpu, w.h))).collect();
                    for _ in 0..25 { std::thread::sleep(Duration::from_millis(10)); for (.., t) in &mut seen { t.next(&gpu) } if seen.iter().all(|(.., t)| t.serial > 1) { break } }
                    seen.iter().filter_map(|(h, top, t)| Some((*h, *top, t.photo(&gpu)?))).collect()
                });
                if !hold { // meanwhile the glass keeps its last shapes, under the pictures of the bars
                    wants = plan(&wins, &own, playing, told, &looks);
                    docks.retain(|at, _| screens.iter().any(|(m, _)| (m.left, m.top) == *at));
                    for (m, _) in &screens { if let Some(d) = dock_sides(m, &wins, &own, &looks) { docks.insert((m.left, m.top), d); } }
                    pills.retain(|key, _| wants.iter().any(|w| w.key == *key));
                    taps.retain(|h, _| wants.iter().any(|w| w.behind.iter().any(|b| b.0 as isize == *h)));
                    for h in wants.iter().flat_map(|w| &w.behind) { taps.entry(h.0 as isize).or_insert_with(|| Tap::new(&gpu, *h)); }
                }
            }
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if now > signed + 1 { signed = now; let _ = std::fs::write(&sign, docks.iter().fold(now.to_string(), |s, ((x, y), (l, r))| format!("{s} {x},{y},{l},{r}"))); } // the widget's pills go clear while this is fresh
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            // the dock's rainbow goes round in 12 s, in 15 steps a second: every step draws it again
            let spin = if moves.as_bool() { ((begun.elapsed().as_secs_f64() * 15.).floor() / 15. / 12.).fract() as f32 } else { 0. };
            for t in taps.values_mut() { t.next(&gpu); }
            for w in &wants {
                if !pills.contains_key(&w.key) { pills.insert(w.key, Surface::new(&gpu, inst)?); }
                let s = pills.get_mut(&w.key).unwrap();
                let behind: Vec<_> = w.behind.iter().map(|h| (h.0 as isize, &taps[&(h.0 as isize)])).collect();
                s.place(&gpu, w.r, w.k, ghosts.over(w.over))?;
                s.draw(&gpu, &behind, w.screen, w.top, w.bottom, w.k, cur, if w.dock { spin } else { -1. })?;
            }
            std::thread::sleep(Duration::from_millis(if wants.is_empty() { 150 } else { 33 }));
        }
    }
}
fn main() {
    // the graphics device is lost on driver updates or sleep: start again from nothing
    let begun = Instant::now();
    if let Err(e) = run() {
        let _ = std::fs::write(std::env::temp_dir().join("vitral-glass.log"), format!("{e:?}"));
        if begun.elapsed() > Duration::from_secs(20) { if let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).arg("--again").spawn(); } }
    }
}

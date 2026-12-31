//! The desktop picture: which it is, what it looks like, and changing it.
use crate::image::{self, Pixels};
use crate::util::take as text;
use vitral_core::walls::Live;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The picture shown at a point of the desktop, or a plain colour if there is none.
pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}
pub fn current(x: i32, y: i32) -> Picture {
    let read = || -> Result<Picture> {
        unsafe {
            let d = desktop()?;
            let mut path = String::new();
            for i in 0..d.GetMonitorDevicePathCount()? {
                let m = d.GetMonitorDevicePathAt(i)?;
                let r: RECT = d.GetMonitorRECT(PCWSTR(m.0)).unwrap_or_default();
                let here = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
                let p = if here { d.GetWallpaper(PCWSTR(m.0)).map(text).unwrap_or_default() } else { String::new() };
                CoTaskMemFree(Some(m.0 as _));
                if here {
                    path = p;
                    break;
                }
            }
            if path.is_empty() {
                path = d.GetWallpaper(PCWSTR::null()).map(text).unwrap_or_default();
            }
            if !path.is_empty() && std::path::Path::new(&path).is_file() {
                return Ok(Picture::File(path));
            }
            // Live wallpapers leave a copy of a frame here, and so does Windows itself.
            if let Some(a) = std::env::var_os("APPDATA") {
                let p = std::path::Path::new(&a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
                if !path.is_empty() && p.is_file() {
                    return Ok(Picture::File(p.to_string_lossy().into_owned()));
                }
            }
            let c = d.GetBackgroundColor()?.0;
            Ok(Picture::Colour(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        }
    };
    read().unwrap_or(Picture::Colour(20, 22, 30))
}

/// The desktop at `w`×`h`, cropped the way Windows fills the screen.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            Err(_) => plain(20, 22, 30),
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

pub fn set(path: &str) -> bool {
    unsafe { desktop().and_then(|d| d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path))).is_ok() }
}

/// Pictures to choose from: next to the current one, in Pictures\Wallpapers, and the ones that come with Windows.
pub fn choices(max: usize) -> Vec<String> {
    let mut dirs = vec![];
    if let Picture::File(f) = current(0, 0) {
        dirs.extend(std::path::Path::new(&f).parent().filter(|p| !p.ends_with("Themes") && *p != crate::util::data_dir()).map(|p| p.to_path_buf()));
    }
    dirs.push(folder());
    if let Some(w) = std::env::var_os("WINDIR") {
        let web = std::path::Path::new(&w).join(r"Web\Wallpaper");
        dirs.extend(std::fs::read_dir(web).into_iter().flatten().flatten().map(|d| d.path()));
    }
    let mut out: Vec<String> = vec![];
    for d in dirs {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "jxl"].contains(&e.to_string_lossy().to_lowercase().as_str())))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.truncate(max);
    out
}

// Changing it, and going back. Wallpaper Engine draws its own over whatever Windows shows, so it has to rest while
// another picture is wanted. Nothing it was set to is touched, so that it can go on with the same.

/// What was there before, and the process of Wallpaper Engine that rests for what is there now; 0: none does.
#[derive(Clone, Debug, PartialEq, Default)]
struct Turn {
    before: String,
    rests: u32,
}
/// In place of the file that was there before; after a space, which of its own Wallpaper Engine has to show again.
const ENGINE: &str = "engine";
impl Turn {
    fn project(&self) -> Option<&str> {
        self.before.strip_prefix(ENGINE)?.strip_prefix(' ')
    }
    fn file() -> std::path::PathBuf {
        crate::util::data_dir().join("wallpaper.txt")
    }
    fn parse(s: &str) -> Turn {
        let mut l = s.lines();
        Turn { before: l.next().unwrap_or_default().into(), rests: l.next().and_then(|n| n.parse().ok()).unwrap_or(0) }
    }
    fn read() -> Turn {
        Turn::parse(&std::fs::read_to_string(Turn::file()).unwrap_or_default())
    }
    fn write(&self) {
        let _ = std::fs::write(Turn::file(), format!("{}\n{}\n", self.before, self.rests));
    }
}

/// The process of Wallpaper Engine, if it is drawing on the desktop now.
fn engine() -> Option<u32> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, &mut c) as usize;
        let c = String::from_utf16_lossy(&c[..n]);
        // The one on a second screen that repeats the first stays there while it rests, and shows nothing.
        if !c.starts_with("WPE") || c == "WPECloneView" {
            return true.into();
        }
        GetWindowThreadProcessId(h, Some(l.0 as *mut u32));
        false.into()
    }
    unsafe extern "system" fn top(h: HWND, l: LPARAM) -> BOOL {
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, &mut c) as usize;
        // Older versions of Windows give it a window beside the desktop.
        if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&c[..n]).as_str()) {
            let _ = EnumChildWindows(Some(h), Some(each), l);
        }
        (*(l.0 as *const u32) == 0).into()
    }
    let mut pid = 0u32;
    unsafe {
        let _ = EnumWindows(Some(top), LPARAM(&mut pid as *mut _ as _));
    }
    (pid != 0).then_some(pid)
}
fn engine_exe() -> Option<String> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    crate::util::reg_text(HKEY_CURRENT_USER, r"Software\WallpaperEngine", "installPath")
}
/// `play` and `stop` are what its own menu says (https://help.wallpaperengine.io/en/functionality/cli.html).
fn tell_engine(what: &str) {
    if let Some(exe) = engine_exe() {
        crate::util::run(&exe, &format!("-control {what}"), false);
    }
}
/// Is it there to be told something, resting or not? Otherwise its own window would open.
pub fn engine_runs() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let Some(exe) = engine_exe() else { return false };
    let name = exe.rsplit('\\').next().unwrap_or_default();
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut more, mut found) = (Process32FirstW(s, &mut e).is_ok(), false);
        while more && !found {
            found = crate::util::text(&e.szExeFile).eq_ignore_ascii_case(name);
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
        found
    }
}
/// Does it draw on the desktop now?
pub fn engine_draws() -> bool {
    engine().is_some()
}
/// What it has noted, and the name it knows the user by.
fn engine_config() -> (String, String) {
    let config = engine_exe().and_then(|e| std::fs::read_to_string(std::path::Path::new(&e).with_file_name("config.json")).ok());
    (config.unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default())
}
/// What to play for this project.json so that it begins without clocks, players and the like: a preset of ours. The
/// wallpaper itself if it has none on, or if the user has already changed something of it in Wallpaper Engine.
pub fn calm(file: &str) -> String {
    calmed(file).unwrap_or_else(|| file.into())
}
fn calmed(file: &str) -> Option<String> {
    let path = std::path::Path::new(file);
    let id = folder_of(file);
    let exe = engine_exe()?;
    let home = std::path::Path::new(&exe).parent()?;
    // The preset finds it from where it lies itself. Those of the user's own making are as they want them.
    if path.parent()?.parent()? != home.ancestors().nth(2)?.join(r"workshop\content\431960") {
        return None;
    }
    let ours = format!("vitral-{id}");
    let to = home.join(r"projects\myprojects").join(&ours).join("project.json");
    let (config, user) = engine_config();
    let changed = |folder: &str| vitral_core::widgets::changed(&config, &user, folder);
    if changed(&id) && !(to.is_file() && changed(&ours)) {
        return None;
    }
    let json = std::fs::read_to_string(path).ok()?;
    let project: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    // Of a page of the web only the names of its settings can be read.
    let web = project["type"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("web"));
    let off = vitral_core::widgets::off(&project, &if web { Default::default() } else { crate::scene::inside(path)? });
    if off.is_empty() {
        return None;
    }
    let preset = vitral_core::widgets::preset(&project, &id, &off);
    if std::fs::read_to_string(&to).ok().as_deref() != Some(&preset) {
        std::fs::create_dir_all(to.parent()?).and_then(|_| std::fs::write(&to, &preset)).inspect_err(|e| eprintln!("wallpaper: no preset: {e}")).ok()?;
    }
    Some(to.to_string_lossy().into_owned())
}
/// Where it draws, and the file it shows. It notes at once what it is told to open for a place it knows; without the
/// place it opens nothing for screens that are a group (December 2026, when `-control getWallpaper` says nothing).
fn engine_set() -> (Vec<String>, Option<String>) {
    let (config, user) = engine_config();
    let (at, file) = vitral_core::walls::selected(&config, &user);
    (at, file.filter(|p| std::path::Path::new(p).is_file()))
}
/// The name of its folder tells one of its wallpapers from another.
fn folder_of(file: &str) -> String {
    std::path::Path::new(file).parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned()
}
/// A picture of it, for Windows to show behind it and wherever Wallpaper Engine draws nothing.
fn still(file: &str) -> std::path::PathBuf {
    crate::util::data_dir().join(format!("{STILL}{}.jpg", folder_of(file)))
}
const STILL: &str = "live-";
/// How many of them are kept.
const STILLS: usize = 8;
fn save_still(to: &std::path::Path, p: &Pixels) -> Result<()> {
    std::fs::write(to, crate::lock::jpeg(p)?)?;
    let mut all: Vec<_> = std::fs::read_dir(crate::util::data_dir())?.flatten().filter(|f| f.file_name().to_string_lossy().starts_with(STILL)).collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
    for f in all.into_iter().skip(STILLS) {
        let _ = std::fs::remove_file(f.path());
    }
    Ok(())
}
/// How different two pictures are, 0 to 255.
fn far(a: &Pixels, b: &Pixels) -> u32 {
    let (a, b) = (a.shrink(64, 36), b.shrink(64, 36));
    a.bgra.iter().zip(&b.bgra).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() / a.bgra.len().max(1) as u32
}
fn main_screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}
/// The main screen's picture from its file, if that is what can be seen: then no icon has to step aside for it.
pub(crate) fn shown() -> Option<Pixels> {
    let (w, h) = main_screen();
    let now = current(w / 2, h / 2);
    if engine().is_some() {
        let mine = still(&engine_set().1?);
        return matches!(&now, Picture::File(f) if std::path::Path::new(f) == mine).then(|| pixels(&now, w as u32, h as u32));
    }
    let p = pixels(&now, w as u32, h as u32);
    // Another program may draw over it, and Windows may not fill the screen with it. The icons make a small difference.
    (far(&p, &unsafe { crate::lock::shot_of(0, 0, w, h, false) }.ok()?) < 20).then_some(p)
}
/// Its wallpapers that are on this computer: the user's own first, the newest of them before the others, then the ones it came with.
pub fn engine_has() -> Vec<Live> {
    let exe = engine_exe().map(std::path::PathBuf::from);
    let (Some(home), Some(steam)) = (exe.as_deref().and_then(|e| e.parent()), exe.as_deref().and_then(|e| e.ancestors().nth(3))) else { return vec![] };
    let mut out = vec![];
    for dir in [steam.join(r"workshop\content\431960"), home.join(r"projects\myprojects"), home.join(r"projects\defaultprojects")] {
        let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        v.sort_by_key(|d| std::cmp::Reverse(d.metadata().and_then(|m| m.created()).ok()));
        out.extend(v.into_iter().filter_map(|d| {
            let json = std::fs::read_to_string(d.path().join("project.json")).ok()?;
            Live::read(&d.path().to_string_lossy(), &json)
        }));
    }
    out
}
/// It rests, and its windows are gone. Says which process that was.
fn rest() -> u32 {
    let Some(pid) = engine() else { return 0 };
    tell_engine("stop");
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(100));
        if engine().is_none() {
            break;
        }
    }
    pid
}
/// How long Windows takes to fade from one picture to the next.
const FADE: Duration = Duration::from_millis(1200);

fn now() -> String {
    match current(0, 0) {
        _ if engine().is_some() => ENGINE.into(),
        // Windows writes the next one over this file.
        Picture::File(f) if f.ends_with("TranscodedWallpaper") => {
            let kept = crate::util::data_dir().join("wallpaper-before.jpg");
            std::fs::copy(&f, &kept).map(|_| kept.to_string_lossy().into_owned()).unwrap_or_default()
        }
        Picture::File(f) => f,
        Picture::Colour(..) => String::new(),
    }
}
fn fill(path: &str) -> Result<()> {
    unsafe {
        let d = desktop()?;
        d.SetPosition(DWPOS_FILL)?;
        d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path))
    }
}
/// Put this picture on every screen, filling it, and remember what was there. Returns when it can be seen; `set` is
/// called as soon as Windows knows it; with `true` if not that is to be seen, but what Wallpaper Engine draws.
pub fn take(path: &str, set: impl FnOnce(bool)) -> bool {
    let before = now();
    if let Err(e) = fill(path) {
        eprintln!("wallpaper: {e}");
        return false;
    }
    // Windows changes it after it has answered. Whoever is told now would read the colour of the one before.
    for _ in 0..40 {
        if matches!(current(0, 0), Picture::File(f) if f.eq_ignore_ascii_case(path)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    set(false);
    std::thread::sleep(FADE);
    // Only now: before, there would be nothing behind it.
    let rests = if before == ENGINE { rest() } else { Turn::read().rests };
    if before != path {
        Turn { before, rests }.write();
    }
    true
}
/// Let Wallpaper Engine show this one, and remember what was there. Returns when it can be seen.
pub fn play(file: &str, set: impl FnOnce(bool)) -> bool {
    let (at, shows) = engine_set();
    let before = match now() {
        // It would only go on with the new one.
        n if n == ENGINE => {
            if shows.as_deref().is_some_and(|s| folder_of(s) == folder_of(file)) {
                return true;
            }
            shows.map_or(n, |f| format!("{ENGINE} {f}"))
        }
        n => n,
    };
    let was = Turn::read();
    // Before it draws, or `keep` sends it to rest again.
    Turn { before, rests: 0 }.write();
    let (w, h) = main_screen();
    let view = || unsafe { crate::lock::shot_of(0, 0, w, h, false) }.ok();
    let first = view();
    let open = || {
        let open = format!("openWallpaper -file \"{file}\"");
        if at.is_empty() {
            tell_engine(&open);
        }
        for a in &at {
            tell_engine(&format!("{open} -location {a}"));
        }
        let mut plays = false;
        for i in 0..50 {
            std::thread::sleep(Duration::from_millis(80));
            // It does not say when its first picture is there. Two that look the same are waited for a little longer.
            if engine().is_some() {
                // Told to rest and then to open one while a maximized window makes it pause, it stays paused for good.
                // It takes both orders at once: this one before the new one is there would leave it with none.
                if i >= 6 && !plays {
                    plays = true;
                    tell_engine("play");
                }
                if plays && first.as_ref().zip(view()).is_some_and(|(a, b)| far(a, &b) > 8) {
                    return true;
                }
                if i > 25 {
                    break;
                }
            }
        }
        false
    };
    let mut fresh = engine().is_none();
    let changed = open();
    // It may have noted the new one and still show the old one. After a rest its windows are new ones.
    if !changed && !fresh {
        rest();
        fresh = engine().is_none();
        open();
    }
    if engine().is_none() {
        eprintln!("wallpaper: Wallpaper Engine shows nothing");
        was.write();
        return false;
    }
    std::thread::sleep(Duration::from_millis(350));
    set(true);
    // Windows shows the same behind it, on every screen.
    let still = still(file);
    if !still.is_file() {
        // A picture of the old one would be taken for this one from now on.
        if !changed && !fresh {
            eprintln!("wallpaper: Wallpaper Engine still shows the one before");
            return true;
        }
        if let Err(e) = unsafe { crate::lock::shot_of(0, 0, w, h, true) }.and_then(|p| save_still(&still, &p)) {
            eprintln!("wallpaper: no picture of it: {e}");
            return true;
        }
        // The icons are back a little later than they are told to; whoever covers them waits for this to return.
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = fill(&still.to_string_lossy());
    true
}
/// Is there something to go back to?
pub fn can_go_back() -> bool {
    let t = Turn::read();
    t.before == ENGINE && t.rests != 0 || std::path::Path::new(t.project().unwrap_or(&t.before)).is_file()
}
/// What was there before the last change, which is now what can be gone back to.
pub fn back(set: impl FnOnce(bool)) {
    let t = Turn::read();
    if let Some(p) = t.project() {
        play(p, set);
    } else if t.before == ENGINE {
        Turn { before: now(), rests: 0 }.write();
        tell_engine("play");
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            if engine().is_some() {
                break;
            }
        }
        // Its first picture.
        std::thread::sleep(Duration::from_millis(500));
        set(true);
        // Behind it too. Without a picture of it yet, the icons would have to step aside in front of everybody.
        if let Some(p) = engine_set().1.map(|f| still(&f)).filter(|p| p.is_file()) {
            let _ = fill(&p.to_string_lossy());
        }
    } else if !t.before.is_empty() {
        take(&t.before, set);
    }
}
/// Wallpaper Engine starts with Windows and draws again. As long as a picture was chosen here, a new process of it is
/// sent to rest too; if the same one draws again, somebody wanted that. `other` is called when something else is on
/// the desktop, whoever put it there. Never returns.
pub fn keep(other: impl Fn()) {
    let state = || (engine().is_some(), crate::lock::stamp());
    let mut was = state();
    loop {
        let t = Turn::read();
        if let (true, Some(pid)) = (t.rests != 0, engine()) {
            if pid == t.rests {
                let before = match current(0, 0) {
                    Picture::File(f) => f,
                    _ => String::new(),
                };
                Turn { before, rests: 0 }.write();
            } else {
                Turn { rests: rest(), ..t }.write();
            }
        }
        std::thread::sleep(Duration::from_secs(5));
        let now = state();
        if now != was {
            was = now;
            std::thread::sleep(Duration::from_secs(1));
            other();
        }
    }
}
/// The desktop's picture on this screen as it is seen. `clean`: without the icons, which are away for a moment.
pub fn seen(x: i32, y: i32, w: i32, h: i32, clean: bool) -> Result<Pixels> {
    match engine() {
        Some(_) => unsafe { crate::lock::shot_of(x, y, w, h, clean) },
        None => Ok(pixels(&current(x + w / 2, y + h / 2), w as u32, h as u32)),
    }
}
/// What is to be seen of it on the main screen, in this size.
pub fn main_view(w: u32, h: u32) -> Result<Pixels> {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    Ok(match engine() {
        Some(_) => {
            let mut p = seen(0, 0, sw, sh, false)?.shrink(w, h);
            // They stay on the desktop, where they would blink; here what is around them closes over them.
            // Whoever asks while they are being drawn gets an empty picture.
            let again = |n: u64| {
                std::thread::sleep(std::time::Duration::from_millis(n * 60));
                icons(0, 0, sw, sh).ok().filter(|p| p.bgra.chunks_exact(4).any(|c| c[3] > 0))
            };
            if let Some(i) = (0..4).find_map(again) {
                cover(&mut p, &i.shrink(w, h));
            }
            p
        }
        None => pixels(&current(sw / 2, sh / 2), w, h),
    })
}
/// Fill what `over` shows, and a little around it, with the colours next to it.
fn cover(p: &mut Pixels, over: &Pixels) {
    if (p.w, p.h) != (over.w, over.h) {
        return;
    }
    const AROUND: usize = 4;
    let (w, h) = (p.w as usize, p.h as usize);
    let mut hole = vec![false; w * h];
    for (i, _) in over.bgra.chunks_exact(4).enumerate().filter(|(_, c)| c[3] > 0) {
        let (x, y) = (i % w, i / w);
        for y in y.saturating_sub(AROUND)..(y + AROUND + 1).min(h) {
            hole[y * w + x.saturating_sub(AROUND)..y * w + (x + AROUND + 1).min(w)].fill(true);
        }
    }
    let mut sum = vec![[0f32; 4]; w * h];
    // Across and down, whatever is nearer counts for more.
    for (lines, n, step, line) in [(h, w, 1, w), (w, h, w, 1)] {
        for l in 0..lines {
            for back in [false, true] {
                let mut last: Option<(usize, usize)> = None;
                for i in 0..n {
                    let at = l * line + if back { n - 1 - i } else { i } * step;
                    if !hole[at] {
                        last = Some((at, i));
                    } else if let Some((from, k)) = last {
                        let much = 1.0 / (i - k) as f32;
                        for c in 0..3 {
                            sum[at][c] += p.bgra[from * 4 + c] as f32 * much;
                        }
                        sum[at][3] += much;
                    }
                }
            }
        }
    }
    for (i, s) in sum.iter().enumerate().filter(|(_, s)| s[3] > 0.0) {
        for c in 0..3 {
            p.bgra[i * 4 + c] = (s[c] / s[3]).round() as u8;
        }
    }
}
/// The icons on this screen's desktop, cut out.
pub fn icons(x: i32, y: i32, w: i32, h: i32) -> Result<Pixels> {
    unsafe { crate::lock::icons_of(x, y, w, h) }
}
/// Where the pictures go that were chosen.
pub fn folder() -> std::path::PathBuf {
    std::path::Path::new(&std::env::var_os("USERPROFILE").unwrap_or_default()).join(r"Pictures\Wallpapers")
}

/// How many of those that Vitral has fetched stay on the disk.
const FETCHED: usize = 30;
/// Of a list of files, the oldest first: which stay with a new one, and which go. Those in `used` stay in any case.
fn aged(list: &str, new: &str, used: &[&str]) -> (Vec<String>, Vec<String>) {
    let all: Vec<String> = list.lines().filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case(new)).chain([new]).map(String::from).collect();
    let mut over = all.len().saturating_sub(FETCHED);
    all.into_iter().partition(|f| {
        let stays = over == 0 || f == new || used.iter().any(|u| u.eq_ignore_ascii_case(f));
        over -= !stays as usize;
        stays
    })
}
/// Vitral has just saved this one: the oldest it has saved make room. Files of the user in the same folder are not in
/// the list, whatever their name is.
pub fn fetched(path: &str) {
    let list = crate::util::data_dir().join("wallpapers.txt");
    let now = match current(0, 0) {
        Picture::File(f) => f,
        _ => String::new(),
    };
    let (mut stay, go) = aged(&std::fs::read_to_string(&list).unwrap_or_default(), path, &[&now, &Turn::read().before]);
    // What cannot be deleted now is tried again next time.
    let left = go.into_iter().filter(|f| std::fs::remove_file(f).is_err() && std::path::Path::new(f).exists());
    stay.splice(0..0, left.collect::<Vec<_>>());
    let _ = std::fs::write(list, stay.join("\n"));
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `WALL=<project.json>`, `--ignored --nocapture`: what would be played for it. Writes the preset.
    #[test]
    #[ignore = "looks at this desktop"]
    fn icons_can_be_told_apart() {
        for n in 0..12 {
            let t = std::time::Instant::now();
            match super::icons(0, 0, 1920, 1080) {
                Ok(p) => println!("{n} ok {} {:?}", p.bgra.chunks_exact(4).filter(|c| c[3] > 0).count(), t.elapsed()),
                Err(e) => println!("{n} {e} {:?}", t.elapsed()),
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
    #[test]
    fn icons_are_covered_with_what_is_around_them() {
        let mut p = Pixels { w: 40, h: 40, bgra: [10, 20, 30, 255].repeat(1600) };
        let mut over = Pixels { w: 40, h: 40, bgra: vec![0; 6400] };
        for i in [820, 821, 860] {
            p.bgra[i * 4..i * 4 + 3].fill(250);
            over.bgra[i * 4 + 3] = 200;
        }
        super::cover(&mut p, &over);
        assert!(p.bgra.chunks_exact(4).all(|c| c == [10, 20, 30, 255]));
    }
    #[test]
    #[ignore]
    fn what_is_played() {
        println!("{}", calm(&std::env::var("WALL").unwrap()));
    }
    /// `--ignored --nocapture`: what is turned off in those on this computer. Writes nothing.
    #[test]
    #[ignore]
    fn what_is_turned_off() {
        for l in engine_has() {
            let v = std::fs::read_to_string(&l.project).ok().and_then(|j| serde_json::from_str(j.trim_start_matches('\u{feff}')).ok());
            if let (Some(p), Some(s)) = (v, crate::scene::inside(std::path::Path::new(&l.project))) {
                let off = vitral_core::widgets::off(&p, &s);
                if !off.is_empty() {
                    println!("{} {}: {off:?}", folder_of(&l.project), l.title);
                }
            }
        }
    }
    #[test]
    fn the_oldest_make_room() {
        let name = |i: usize| format!(r"C:\w\{i}.jpg");
        let list = (0..FETCHED + 1).map(name).collect::<Vec<_>>().join("\n");
        let (stay, go) = aged(&list, "new", &[r"c:\W\0.jpg", ""]);
        assert_eq!((stay.len(), go), (FETCHED, vec![name(1), name(2)]), "the one in use stays");
        assert_eq!((stay[0].clone(), stay.last().unwrap().as_str()), (name(0), "new"));
        assert_eq!(aged("a\nb", "a", &[]), (vec!["b".into(), "a".into()], vec![]));
        assert_eq!(aged("", "a", &[]).0, ["a"]);
    }
    #[test]
    fn remembers_what_was_there() {
        for t in [Turn { before: ENGINE.into(), rests: 7 }, Turn { before: r"C:\a b\ñ.jpg".into(), rests: 0 }] {
            assert_eq!(Turn::parse(&format!("{}\n{}\n", t.before, t.rests)), t);
        }
        assert_eq!(Turn::parse(""), Turn::default());
        let of = |s: &str| Turn::parse(s).project().map(String::from);
        assert_eq!(of("engine C:\\a b\\project.json\n0\n").as_deref(), Some(r"C:\a b\project.json"));
        assert_eq!((of("engine\n7\n"), of("C:\\engine x.jpg\n0\n")), (None, None));
    }
    /// It changes what is on the desktop: only by hand.
    #[test]
    #[ignore]
    fn goes_back_by_hand() {
        let t = std::time::Instant::now();
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        back(|look| println!("told {look} after {} ms", t.elapsed().as_millis()));
        println!("back after {} ms; {:?}", t.elapsed().as_millis(), Turn::read());
    }
}

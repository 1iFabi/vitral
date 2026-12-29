//! Vitral's lock screen (`lock/`) runs inside LockApp, which may do little. This gives it what it
//! cannot get there: the desktop's colour, the apps with notifications waiting, the wallpaper, and
//! somebody to put the computer to sleep, restart it or shut it down. All of it goes through files
//! in LockApp's own folder, and nothing happens where that lock screen is not installed.
use crate::image::Pixels;
use crate::util::{data_dir, thread};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapEncoder, BitmapPixelFormat};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::System::UserProfile::LockScreen;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Xps::*;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::NotificationKinds;

static ON: AtomicBool = AtomicBool::new(false);

pub(crate) fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Packages/Microsoft.LockApp_cw5n1h2txyewy/LocalState")
}
/// What happened, for when somebody asks. It never grows large.
pub(crate) fn log(text: &str) {
    use std::io::Write;
    let file = data_dir().join("lock.log");
    let long = fs::metadata(&file).is_ok_and(|m| m.len() > 200_000);
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut f) = fs::File::options().create(true).append(!long).write(true).truncate(long).open(file) {
        let _ = writeln!(f, "{:02}-{:02} {:02}:{:02}:{:02}.{:03} {text}", t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    }
}

/// Serve the lock screen, if it is there.
pub fn start() {
    let dir = home();
    if !dir.join("vitral-wall.jpg").exists() || ON.swap(true, Relaxed) {
        return;
    }
    let same = dir.clone();
    thread("lock", move || {
        if let Err(e) = serve(&dir) {
            log(&format!("cannot serve the lock screen: {e:?}"));
        }
    });
    thread("lock wallpaper", move || follow(&same));
}
/// The colour the desktop has now.
pub fn colour(hex: &str) {
    if ON.load(Relaxed) {
        let file = home().join("vitral-color.txt");
        if fs::read_to_string(&file).unwrap_or_default() != hex {
            let _ = fs::write(file, hex);
        }
    }
}
/// Is Vitral's lock screen on this computer?
pub fn installed() -> bool {
    ON.load(Relaxed)
}
/// What it shows, and what comes next in the calendar.
pub fn plan(text: &str) {
    if ON.load(Relaxed) {
        let file = home().join("vitral-lock.txt");
        if fs::read_to_string(&file).unwrap_or_default() != text {
            let _ = put(&file, text.as_bytes());
        }
    }
}
/// The session has been locked, or unlocked.
pub fn session(locked: bool) {
    if ON.load(Relaxed) {
        crate::curtain::session(locked);
    }
}

fn serve(dir: &Path) -> Result<()> {
    let ask = dir.join("ask");
    let _ = fs::create_dir_all(&ask);
    // One from before is never obeyed.
    let _ = fs::remove_file(ask.join("do"));
    unsafe {
        let change = FindFirstChangeNotificationW(&HSTRING::from(ask.as_path()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME)?;
        loop {
            if WaitForSingleObject(change, INFINITE) != WAIT_OBJECT_0 {
                return Err(Error::from_thread());
            }
            FindNextChangeNotification(change)?;
            if let Some(what) = order(&ask.join("do")) {
                log(&format!("the lock screen asked to {what}"));
                if let Err(e) = act(&what) {
                    log(&format!("{what}: {e:?}"));
                }
            }
            // An empty list still says that this program is here.
            let _ = notes(dir).or_else(|_| put(&dir.join("vitral-notes.txt"), b""));
        }
    }
}
/// What the lock screen asked for, once, and only if it was just now.
fn order(file: &Path) -> Option<String> {
    let fresh = fs::metadata(file).ok()?.modified().ok()?.elapsed().unwrap_or_default() < Duration::from_secs(5);
    let what = fs::read_to_string(file).unwrap_or_default().trim().to_string();
    // One that cannot be removed would be obeyed twice.
    fs::remove_file(file).ok()?;
    (fresh && ["suspend", "restart", "shutdown"].contains(&what.as_str())).then_some(what)
}
fn act(what: &str) -> Result<()> {
    crate::util::session::allow()?;
    unsafe {
        if what == "suspend" {
            return if SetSuspendState(false, false, false) { Ok(()) } else { Err(Error::from_thread()) };
        }
        // Forced: with the session locked nobody can answer an app that wants to save, and the question said so.
        let how = SHUTDOWN_FORCE_OTHERS | SHUTDOWN_FORCE_SELF | if what == "restart" { SHUTDOWN_RESTART } else { SHUTDOWN_POWEROFF | SHUTDOWN_HYBRID };
        WIN32_ERROR(InitiateShutdownW(None, None, 0, how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED)).ok()
    }
}
fn put(to: &Path, bytes: &[u8]) -> Result<()> {
    let new = to.with_extension("new");
    fs::write(&new, bytes)?;
    Ok(fs::rename(new, to)?)
}
/// "name, tab, how many, tab, icon file, tab, second of the last one" for each app, the latest first. Never what they say.
fn notes(dir: &Path) -> Result<()> {
    let to = dir.join("vitral-notes.txt");
    let listener = UserNotificationListener::Current()?;
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return put(&to, b"");
    }
    let mut all: Vec<(i64, String, String)> = vec![];
    for n in &listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()? {
        let Ok(app) = n.AppInfo() else { continue };
        let (Ok(id), Ok(info)) = (app.AppUserModelId(), app.DisplayInfo()) else { continue };
        all.push((n.CreationTime()?.UniversalTime, id.to_string(), info.DisplayName()?.to_string().replace(['\t', '\n', '\r'], " ")));
    }
    all.sort_by_key(|n| std::cmp::Reverse(n.0));
    let mut apps: Vec<(String, String, u32, i64)> = vec![];
    for (at, id, name) in all {
        match apps.iter_mut().find(|a| a.0 == id) {
            Some(a) => a.2 += 1,
            None => apps.push((id, name, 1, at / 10_000_000 - 11_644_473_600)),
        }
    }
    let mut text = String::new();
    for (id, name, count, at) in apps {
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        let icon = format!("vitral-app-{:016x}.png", h.finish());
        let file = dir.join(&icon);
        let has = file.exists() || crate::apps::icon(&id, 96).or_else(|| crate::apps::sender_icon(&id)).is_some_and(|p| crate::image::save_png(&file, &p).is_ok());
        text += &format!("{name}\t{count}\t{}\t{at}\n", if has { &icon } else { "" });
    }
    put(&to, text.as_bytes())
}

/// Keep the pictures of the lock screen and of Windows' PIN screen the same as the wallpaper,
/// whichever program draws it.
fn follow(dir: &Path) {
    let (note, mut before) = (dir.join("vitral-wall.txt"), String::new());
    loop {
        let now = stamp();
        // Twice the same: the program has finished changing it. The new one gets a moment to load.
        if now == before && fs::read_to_string(&note).unwrap_or_default() != now {
            std::thread::sleep(Duration::from_secs(3));
            match unsafe { shot() }.and_then(|p| save(dir, &p)) {
                Ok(()) => {
                    let _ = fs::write(&note, &now);
                    log("the wallpaper changed: lock and PIN screens updated");
                }
                Err(e) => {
                    log(&format!("no picture of the wallpaper: {e:?}"));
                    std::thread::sleep(Duration::from_secs(20));
                }
            }
        }
        before = now;
        std::thread::sleep(Duration::from_secs(2));
    }
}
/// Changes when the wallpaper does: Windows' own, or what Wallpaper Engine has chosen.
pub(crate) fn stamp() -> String {
    let mut h = DefaultHasher::new();
    if let Ok(m) = fs::metadata(PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft/Windows/Themes/TranscodedWallpaper")) {
        (m.len(), m.modified().ok()).hash(&mut h);
    }
    if let Some(exe) = crate::util::reg_text(HKEY_CURRENT_USER, r"Software\WallpaperEngine", "installPath") {
        if let Some(all) = Path::new(&exe).parent().and_then(|d| fs::read_to_string(d.join("config.json")).ok()) {
            chosen(&all).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}
pub(crate) fn chosen(config: &str) -> &str {
    let Some((_, rest)) = config.split_once("\"wallpaperconfig\"") else { return "" };
    rest.split_once("\"wallpaperconfigrecent\"").map_or(rest, |v| v.0)
}

/// The icons of the desktop, out of the picture until this is dropped.
struct Icons(Option<HWND>);
impl Icons {
    /// Their window, unless the user has them hidden.
    unsafe fn find(desk: HWND) -> Option<HWND> {
        unsafe extern "system" fn view(h: HWND, l: LPARAM) -> BOOL {
            let mut c = [0u16; 32];
            let n = GetClassNameW(h, &mut c);
            if String::from_utf16_lossy(&c[..n as usize]) != "SHELLDLL_DefView" {
                return true.into();
            }
            *(l.0 as *mut HWND) = h;
            false.into()
        }
        unsafe extern "system" fn top(h: HWND, l: LPARAM) -> BOOL {
            let _ = EnumChildWindows(Some(h), Some(view), l);
            (*(l.0 as *mut HWND)).is_invalid().into()
        }
        let mut found = HWND::default();
        let _ = EnumChildWindows(Some(desk), Some(view), LPARAM(&mut found as *mut _ as _));
        if found.is_invalid() {
            // Some programs move it to a window of its own.
            let _ = EnumWindows(Some(top), LPARAM(&mut found as *mut _ as _));
        }
        FindWindowExW(Some(found), None, w!("SysListView32"), None).ok().filter(|h| !found.is_invalid() && IsWindowVisible(*h).as_bool())
    }
    unsafe fn hide(desk: HWND) -> Icons {
        let list = Icons::find(desk);
        if let Some(h) = list {
            let _ = ShowWindowAsync(h, SW_HIDE);
            std::thread::sleep(Duration::from_millis(60));
            for _ in 0..3 {
                let _ = DwmFlush();
            }
        }
        Icons(list)
    }
}
impl Drop for Icons {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            unsafe {
                let _ = ShowWindowAsync(h, SW_SHOWNA);
            }
        }
    }
}
/// The wallpaper of the main screen.
unsafe fn shot() -> Result<Pixels> {
    if let Some(p) = crate::wallpaper::shown() {
        return Ok(p);
    }
    shot_of(0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), true)
}
/// The wallpaper of a screen, whichever program draws it. `clean`: without the icons, which are away for a moment.
pub(crate) unsafe fn shot_of(x: i32, y: i32, w: i32, h: i32, clean: bool) -> Result<Pixels> {
    let desk = FindWindowW(w!("Progman"), None)?;
    let icons = if clean { Icons::hide(desk) } else { Icons(None) };
    // PW_RENDERFULLCONTENT
    let p = print(desk, (x, y, w, h), 2, || drop(icons))?;
    if p.bgra.chunks_exact(4 * 97).all(|c| c[..3] == p.bgra[..3]) {
        return Err(Error::new(E_FAIL, "the desktop shows nothing"));
    }
    Ok(p)
}
/// The icons of a screen's desktop and nothing else, with premultiplied alpha.
pub(crate) unsafe fn icons_of(x: i32, y: i32, w: i32, h: i32) -> Result<Pixels> {
    let list = Icons::find(FindWindowW(w!("Progman"), None)?).ok_or(E_FAIL)?;
    let p = print(list, (x, y, w, h), 0, || ())?;
    // A Windows that says nothing about what is see-through would cover the picture.
    if p.bgra.chunks_exact(4).filter(|c| c[3] > 250).count() * 2 > p.bgra.len() / 4 || p.bgra.chunks_exact(4).any(|c| c[..3].iter().any(|v| *v > c[3])) {
        return Err(Error::new(E_FAIL, "the icons are not alone"));
    }
    Ok(p)
}
/// What a window draws in this part of the screen. `done`: it has drawn.
unsafe fn print(from_window: HWND, (x, y, w, h): (i32, i32, i32, i32), how: u32, done: impl FnOnce()) -> Result<Pixels> {
    let mut all = RECT::default();
    GetWindowRect(from_window, &mut all)?;
    let screen = GetDC(None);
    let (from, to) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
    let (big, small) = (CreateCompatibleBitmap(screen, all.right - all.left, all.bottom - all.top), CreateCompatibleBitmap(screen, w, h));
    let (a, b) = (SelectObject(from, big.into()), SelectObject(to, small.into()));
    let ok = PrintWindow(from_window, from, PRINT_WINDOW_FLAGS(how)).as_bool();
    done();
    let _ = BitBlt(to, 0, 0, w, h, Some(from), x - all.left, y - all.top, SRCCOPY);
    SelectObject(from, a);
    SelectObject(to, b);
    let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let rows = GetDIBits(screen, small, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
    let _ = (DeleteDC(from), DeleteDC(to), DeleteObject(big.into()), DeleteObject(small.into()), ReleaseDC(None, screen));
    if !ok || rows != h {
        return Err(Error::new(E_FAIL, "the window draws nothing"));
    }
    Ok(Pixels { w: w as u32, h: h as u32, bgra })
}
/// The files `lock/make.py` prepares, and Windows' own lock picture, which the PIN screen shows.
fn save(dir: &Path, p: &Pixels) -> Result<()> {
    let dark = |p: &Pixels, by: f32| Pixels { w: p.w, h: p.h, bgra: p.bgra.chunks_exact(4).flat_map(|c| [(c[0] as f32 * by) as u8, (c[1] as f32 * by) as u8, (c[2] as f32 * by) as u8, 255]).collect() };
    let mut soft = p.shrink(p.w / 2, p.h / 2);
    soft.blur((p.h as f32 / 144.0).round() as usize);
    let sharp = jpeg(&dark(p, 0.9))?;
    put(&dir.join("vitral-blur.jpg"), &jpeg(&dark(&soft, 0.68))?)?;
    put(&dir.join("vitral-wall.jpg"), &sharp)?;
    let own = std::path::absolute(data_dir().join("lock-wall.jpg"))?;
    put(&own, &sharp)?;
    // Windows takes a path with its own separators only.
    let own = HSTRING::from(own.to_string_lossy().replace('/', "\\"));
    LockScreen::SetImageFileAsync(&StorageFile::GetFileFromPathAsync(&own)?.join()?)?.join()
}
pub(crate) fn jpeg(p: &Pixels) -> Result<Vec<u8>> {
    let mem = InMemoryRandomAccessStream::new()?;
    let to = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &mem)?.join()?;
    to.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, p.w, p.h, 96.0, 96.0, &p.bgra)?;
    to.FlushAsync()?.join()?;
    let read = DataReader::CreateDataReader(&mem.GetInputStreamAt(0)?)?;
    let mut out = vec![0u8; read.LoadAsync(mem.Size()? as u32)?.join()? as usize];
    read.ReadBytes(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obeys_once_and_only_what_it_knows() {
        let f = std::env::temp_dir().join(format!("vitral-do-{}", std::process::id()));
        assert_eq!(order(&f), None);
        fs::write(&f, "restart").unwrap();
        assert_eq!(order(&f).as_deref(), Some("restart"));
        assert_eq!(order(&f), None);
        fs::write(&f, "format").unwrap();
        assert_eq!(order(&f), None);
        // From before: a restart must not shut down again.
        fs::write(&f, "shutdown").unwrap();
        fs::File::options().write(true).open(&f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap();
        assert_eq!(order(&f), None);
        assert!(!f.exists());
    }
    #[test]
    fn reads_what_wallpaper_engine_chose() {
        let of = |a: &str, b: &str| format!("{{\"wallpaperconfig\" : {{\"file\" : \"{a}\"}}, \"wallpaperconfigrecent\" : \"{b}\"}}");
        assert_eq!(chosen(&of("a.mp4", "1")), chosen(&of("a.mp4", "2")));
        assert_ne!(chosen(&of("a.mp4", "1")), chosen(&of("b.mp4", "1")));
    }
    #[test]
    fn makes_a_jpeg_that_can_be_read() {
        let p = Pixels { w: 40, h: 20, bgra: [30, 120, 200, 255].repeat(800) };
        let back = crate::image::decode(&jpeg(&p).unwrap(), 0).unwrap();
        assert_eq!((back.w, back.h), (40, 20));
        assert!(back.bgra[0].abs_diff(30) < 6 && back.bgra[2].abs_diff(200) < 6);
    }
}

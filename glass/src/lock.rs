//! What Vitral's lock screen (lock/) cannot do from inside LockApp: tell the colour the desktop has and which apps have
//! notifications waiting, and put the computer to sleep, restart it or shut it down. It sleeps until the lock screen writes in its `ask` folder.
use std::{collections::hash_map::DefaultHasher, fs, hash::{Hash, Hasher}, path::Path, time::Duration};
use windows::{core::*, Graphics::Imaging::BitmapEncoder, UI::Notifications::{Management::*, NotificationKinds},
    Win32::{Foundation::*, Graphics::Gdi::*, Security::*, Storage::FileSystem::*, System::{Com::*, Power::SetSuspendState, Shutdown::*, Threading::*, WinRT::*}, UI::Shell::*}};

pub fn watch() {
    std::thread::spawn(|| {
        let dir = Path::new(&std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Packages/Microsoft.LockApp_cw5n1h2txyewy/LocalState");
        if !dir.join("vitral-wall.jpg").exists() { return } // the lock screen is not installed
        if let Err(e) = run(&dir) { let _ = fs::write(std::env::temp_dir().join("vitral-lock.log"), format!("{e:?}")); }
    });
}
fn run(dir: &Path) -> Result<()> {
    let ask = dir.join("ask");
    let _ = fs::create_dir_all(&ask);
    let _ = fs::remove_file(ask.join("do")); // one from before is never obeyed
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let change = FindFirstChangeNotificationW(&HSTRING::from(ask.as_path()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME)?;
        loop {
            if WaitForSingleObject(change, INFINITE) != WAIT_OBJECT_0 { return Err(Error::from_win32()) }
            FindNextChangeNotification(change)?;
            if let Some(what) = order(&ask.join("do")) {
                if let Err(e) = act(&what) { let _ = fs::write(dir.join("vitral-power.log"), format!("{what}: {e:?}")); }
            }
            let _ = color(dir);
            let _ = notes(dir).or_else(|_| put(dir, "")); // an empty list still says this program is here
        }
    }
}
/// The desktop's main colour (the cover's or the user's own: Vitral keeps the one in use there) and the text's, if the user chose it.
fn color(dir: &Path) -> std::io::Result<()> {
    let all = fs::read_to_string(Path::new(&std::env::var("APPDATA").unwrap_or_default()).join("com.seelen.seelen-ui/settings.json"))?;
    let (look, file) = (look(&all), dir.join("vitral-color.txt"));
    if fs::read_to_string(&file).unwrap_or_default() != look { fs::write(file, look)?; }
    Ok(())
}
fn look(settings: &str) -> String {
    let value = |key: &str| settings.split_once(&format!("\"{key}\""))?.1.split_once('"')?.1.split_once('"').map(|v| v.0.to_string());
    let hex = |v: &String| v.len() >= 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit());
    let main = value("--vitral-seed").filter(hex).unwrap_or("#a7bd46".into()); // the theme's own
    let own = value("--vitral-own-text").is_some_and(|v| v == "1" || v == "true");
    match value("--vitral-text").filter(hex) { _ if !own => main, Some(t) => format!("{main} {t}"), None => format!("{main} #ffffff") }
}
/// What the lock screen asked for, once, and only if it was just now.
pub fn order(file: &Path) -> Option<String> {
    let fresh = fs::metadata(file).ok()?.modified().ok()?.elapsed().unwrap_or_default() < Duration::from_secs(5);
    let what = fs::read_to_string(file).unwrap_or_default().trim().to_string();
    fs::remove_file(file).ok()?; // one that cannot be removed would be obeyed twice
    (fresh && ["suspend", "restart", "shutdown"].contains(&what.as_str())).then_some(what)
}
fn act(what: &str) -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
        let done = AdjustTokenPrivileges(token, false, Some(&p), 0, None, None);
        let _ = CloseHandle(token);
        done?;
        if what == "suspend" { return if SetSuspendState(false, false, false) { Ok(()) } else { Err(Error::from_win32()) } }
        // forced: with the session locked nobody can answer an app that wants to save, and the question said so
        let how = SHUTDOWN_FORCE_OTHERS | SHUTDOWN_FORCE_SELF | if what == "restart" { SHUTDOWN_RESTART } else { SHUTDOWN_POWEROFF | SHUTDOWN_HYBRID };
        WIN32_ERROR(InitiateShutdownW(None, None, 0, how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED)).ok()
    }
}
fn put(dir: &Path, text: &str) -> Result<()> {
    let new = dir.join("vitral-notes.tmp");
    fs::write(&new, text)?;
    Ok(fs::rename(new, dir.join("vitral-notes.txt"))?)
}
/// "name, tab, how many, tab, icon file" for each app, the latest first. Never what they say.
pub fn notes(dir: &Path) -> Result<()> {
    let listener = UserNotificationListener::Current()?;
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed { return put(dir, "") }
    let mut all: Vec<(i64, String, String)> = Vec::new();
    for n in &listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()? {
        let Ok(app) = n.AppInfo() else { continue };
        let (Ok(id), Ok(info)) = (app.AppUserModelId(), app.DisplayInfo()) else { continue };
        all.push((n.CreationTime()?.UniversalTime, id.to_string(), info.DisplayName()?.to_string().replace(['\t', '\n', '\r'], " ")));
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    let mut apps: Vec<(String, String, u32)> = Vec::new();
    for (_, id, name) in all { match apps.iter_mut().find(|a| a.0 == id) { Some(a) => a.2 += 1, None => apps.push((id, name, 1)) } }
    let mut text = String::new();
    for (id, name, count) in apps {
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        let icon = format!("vitral-app-{:016x}.png", h.finish());
        let has = dir.join(&icon).exists() || picture(&id).and_then(|b| Ok(fs::write(dir.join(&icon), b)?)).is_ok();
        text += &format!("{name}\t{count}\t{}\n", if has { &icon } else { "" });
    }
    put(dir, &text)
}
/// The app's icon as Windows shows it, in PNG.
fn picture(id: &str) -> Result<Vec<u8>> {
    unsafe {
        let from: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None::<&IBindCtx>)?;
        let bmp = from.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY)?;
        let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: 96, biHeight: -96, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; 96 * 96 * 4];
        let dc = GetDC(None);
        let rows = GetDIBits(dc, bmp, 0, 96, Some(px.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if rows != 96 { return Err(E_FAIL.into()) }
        crate::wall::encode(BitmapEncoder::PngEncoderId()?, &crate::wall::Pic { w: 96, h: 96, px })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn takes_the_colour_in_use() {
        assert_eq!(look(r##"{"byTheme":{"@ifabi/vitral":{"--vitral-own-text":"0","--vitral-seed":"#1e8b44","--vitral-text":"#ff0000"}}}"##), "#1e8b44");
        assert_eq!(look(r##"{"--vitral-own-text": "1", "--vitral-seed": "#1e8b44", "--vitral-text": "#ff0000"}"##), "#1e8b44 #ff0000");
        assert_eq!(look(r##"{"--vitral-own-text": "1", "--vitral-seed": "red"}"##), format!("{} #ffffff", look("{}")));
    }
    #[test]
    fn obeys_once_and_only_what_it_knows() {
        let f = std::env::temp_dir().join(format!("vitral-do-{}", std::process::id()));
        assert_eq!(order(&f), None);
        fs::write(&f, "restart").unwrap();
        assert_eq!(order(&f).as_deref(), Some("restart"));
        assert_eq!(order(&f), None);
        fs::write(&f, "format").unwrap();
        assert_eq!(order(&f), None);
        fs::write(&f, "shutdown").unwrap(); // from before: a restart must not shut down again
        fs::File::options().write(true).open(&f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap();
        assert_eq!(order(&f), None);
        assert!(!f.exists());
    }
}

//! Tells the music widgets what Spotify is really doing. Spotify reports pauses and new songs to Windows up to 20 s late
//! (measured 2026-12-25), while its window's title changes at once, also when the window is hidden:
//! "Artist - Song" while it plays, "Spotify Premium" (or Free) when paused.
use std::{fs, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use windows::{core::*, Media::Control::*, Storage::Streams::DataReader, Win32::{Foundation::*, System::WinRT::*, UI::WindowsAndMessaging::*}};

/// "Artist - Song" in two; none while paused. shortcut: an advert has no such title and shows as paused.
fn playing(title: &str) -> Option<(&str, &str)> { title.split_once(" - ").filter(|(a, s)| !a.is_empty() && !s.is_empty()) }

fn title() -> Option<String> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let (mut c, mut t, mut pid) = ([0u16; 64], [0u16; 512], 0);
        let n = GetClassNameW(h, &mut c);
        if !String::from_utf16_lossy(&c[..n as usize]).starts_with("Chrome_WidgetWin") { return true.into() }
        let n = InternalGetWindowText(h, &mut t);
        GetWindowThreadProcessId(h, Some(&mut pid));
        if n == 0 || !crate::runs(pid, "\\spotify.exe") { return true.into() }
        *(l.0 as *mut Option<String>) = Some(String::from_utf16_lossy(&t[..n as usize]));
        false.into()
    }
    let mut found = None;
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)); }
    found
}

/// Title, artist and cover as Windows has them now: asking gets the new song long before Windows announces it.
fn ask(m: &GlobalSystemMediaTransportControlsSessionManager) -> Result<(String, String, Vec<u8>)> {
    let s = m.GetSessions()?.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|i| i.to_string().starts_with("Spotify"))).ok_or(Error::empty())?;
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    let cover = || -> Result<Vec<u8>> {
        let f = p.Thumbnail()?.OpenReadAsync()?.get()?;
        let n = f.Size()?.min(16 << 20) as u32;
        let (r, mut b) = (DataReader::CreateDataReader(&f)?, vec![0; n as usize]);
        r.LoadAsync(n)?.get()?;
        r.ReadBytes(&mut b)?;
        Ok(b)
    };
    Ok((p.Title()?.to_string(), p.Artist()?.to_string(), cover().unwrap_or_default()))
}

/// One file for the widgets and the bar. The bar can only ask for a fixed address (src/plugins/media.js), the same for every
/// user, and Seelen only lets it read pictures outside its own folders: hence the place and the name. It is plain text.
/// shortcut: the address says C:; with Windows on another drive they go on believing Windows.
fn place() -> PathBuf { Path::new(&std::env::var("PROGRAMDATA").unwrap_or("C:\\ProgramData".into())).join("Vitral") }

pub fn watch() {
    std::thread::spawn(|| {
        unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
        let Some(m) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|r| r.get()).ok() else { return };
        let now = || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let (mut was, mut artist, mut song, mut cover) = (String::new(), String::new(), String::new(), PathBuf::new());
        // when it began or stopped playing, and when the song changed; 0 = before this program looked
        let (mut since, mut turned, mut said, mut wrote) = (0, 0, String::new(), 0);
        let (mut bytes, mut asked, mut begun, mut side) = (vec![], Instant::now(), None::<Instant>, 0);
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let Some(t) = title() else { was.clear(); continue }; // closed: the file grows old and the widgets believe Windows again
            if t != was {
                if !was.is_empty() && playing(&was).is_some() != playing(&t).is_some() { since = now() }
                if let Some((a, s)) = playing(&t) {
                    if format!("{artist} - {song}") != t {
                        if !song.is_empty() { turned = now() }
                        (artist, song, cover, begun) = (a.into(), s.into(), PathBuf::new(), Some(Instant::now()));
                    }
                }
                was = t.clone();
            }
            // the cover may come after the title: look often at first, then now and then
            if let Some(b) = begun {
                if asked.elapsed() > Duration::from_millis(if b.elapsed().as_secs() < 5 { 200 } else { 2000 }) {
                    asked = Instant::now();
                    if let Ok((title, by, new)) = ask(&m) {
                        if !title.is_empty() && format!("{artist} - {song}").ends_with(&format!(" - {title}")) {
                            // "A - B - C" says not where the artist ends; Windows does
                            if format!("{by} - {title}") == format!("{artist} - {song}") { (artist, song) = (by, title) }
                            if !new.is_empty() && (new != bytes || cover.as_os_str().is_empty()) {
                                side = 1 - side;
                                let to = std::env::temp_dir().join(format!("vitral-cover-{side}.jpg"));
                                if fs::write(&to, &new).is_ok() { (cover, bytes) = (to, new) }
                            }
                        }
                    }
                    if b.elapsed().as_secs() > 30 { begun = None }
                }
            }
            let text = format!("{}\n{since}\n{turned}\n{artist}\n{song}\n{}", playing(&t).is_some() as u8, cover.display());
            if text != said || now() > wrote + 2000 {
                (said, wrote) = (text, now());
                let _ = put(&place(), &format!("{wrote}\n{said}"));
            }
        }
    });
}
/// Whole or not at all: a widget may be reading it.
fn put(dir: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("song.new"), text)?;
    fs::rename(dir.join("song.new"), dir.join("song.svg"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn titles() {
        assert_eq!(super::playing("SiM - The Rumbling"), Some(("SiM", "The Rumbling")));
        assert_eq!(super::playing("A - B - Remastered"), Some(("A", "B - Remastered")));
        for t in ["Spotify Premium", "Spotify Free", "Spotify", "Advertisement", ""] { assert_eq!(super::playing(t), None) }
    }
}

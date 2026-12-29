//! A look at the file that is picked on the desktop or in a folder window, without opening it. The keyboard stays with
//! the folder, so its arrows go on to the next file; this only asks it again and again what is picked.
use crate::image::{self, Pixels};
use crate::viewer::Viewer;
use crate::{desktop, util, Post};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct File {
    pub path: String,
    pub name: String,
    pub dir: bool,
    pub bytes: u64,
    /// Local time, in seconds.
    pub changed: i64,
    /// What Windows calls files like this.
    pub kind: String,
    /// It is in the cloud, and looking at it would fetch it.
    pub away: bool,
    /// Where its icon is on the screen: `x, y, side`.
    pub at: Option<(i32, i32, i32)>,
    pub body: Body,
}
pub enum Body {
    /// With the size it has in the file.
    Picture(Pixels, (u32, u32)),
    /// Which one, counted from 0, and of how many.
    Page(Pixels, u32, u32),
    Text(String),
    /// With a picture of it to begin with.
    Film(Viewer, Option<Pixels>),
    Sound(Viewer, Option<Pixels>),
    /// Its icon, or what Windows has as a picture of it.
    Other(Option<Pixels>),
}
pub enum Event {
    Show(Box<File>),
    /// Another page of the same file.
    Page(String, Pixels, u32),
    /// Nothing is picked any more, or something else is in front.
    Gone,
}
pub enum Cmd {
    /// How large it can get on the screen, in pixels.
    Open(u32, u32),
    Page(u32),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Picture,
    Pdf,
    Film,
    Sound,
    /// Its picture is all there is to see, whatever it holds.
    Icon,
    /// A look into it will tell.
    Unknown,
}
fn kind(path: &str) -> Kind {
    let ext = Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "heic" | "heif" | "avif" | "jxl" | "dng" | "cr2" | "cr3" | "nef" | "arw" => Kind::Picture,
        "pdf" => Kind::Pdf,
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "mpg" | "mpeg" | "3gp" | "m2ts" => Kind::Film,
        "mp3" | "flac" | "wav" | "m4a" | "ogg" | "opus" | "wma" | "aac" => Kind::Sound,
        "lnk" | "url" | "exe" | "rtf" => Kind::Icon,
        _ => Kind::Unknown,
    }
}

/// As much of a text as anybody reads in passing.
const TEXT: usize = 64 * 1024;
/// The beginning of a file as text, if that is what it is.
fn text(b: &[u8]) -> Option<String> {
    let wide = |b: &[u8], unit: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect::<Vec<_>>());
    let s = match b {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => {
            let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
            match std::str::from_utf8(b) {
                Ok(s) => s.into(),
                // The last letter may have been cut in two.
                Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
                // Old programs write one byte for each letter.
                Err(_) => b.iter().map(|c| *c as char).collect(),
            }
        }
    };
    let odd = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x0c' | '\x1b');
    (!s.chars().any(odd)).then(|| s.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    "))
}

/// The same without the folder, for pictures of the interface.
pub fn file(path: &str, room: (u32, u32)) -> File {
    aside(|| read(path, room, &mut None)).unwrap()
}
/// `pdf`: what has read the documents before this file, if any.
fn read(path: &str, room: (u32, u32), pdf: &mut Option<Viewer>) -> File {
    let f = about(path);
    let (away, dir) = (f.away, f.dir);
    if let Some(v) = pdf {
        v.rest();
    }
    let icon = || Body::Other(if away { crate::apps::icon(path, 256) } else { crate::apps::preview(path, 512).or_else(|| crate::apps::icon(path, 256)) });
    let poster = |px| crate::apps::preview(path, px);
    let body = if away || dir {
        icon()
    } else {
        match kind(path) {
            Kind::Picture => image::photo(path, room.0.max(room.1)).map(|(p, s)| Body::Picture(p, s)).unwrap_or_else(|_| icon()),
            Kind::Pdf => {
                let first = match pdf {
                    Some(v) => v.next(path),
                    None => Viewer::open("pdf", path, room).ok().and_then(|v| pdf.insert(v).page()),
                };
                // One that could not read this is gone.
                first.map(|(p, all)| Body::Page(p, 0, all)).unwrap_or_else(|| {
                    *pdf = None;
                    icon()
                })
            }
            Kind::Film => Viewer::open("film", path, room).map(|f| Body::Film(f, poster(1024))).unwrap_or_else(|_| icon()),
            Kind::Sound => Viewer::open("sound", path, room).map(|f| Body::Sound(f, poster(512))).unwrap_or_else(|_| icon()),
            Kind::Icon => icon(),
            Kind::Unknown => {
                let mut b = vec![];
                let read = std::fs::File::open(path).and_then(|f| f.take(TEXT as u64).read_to_end(&mut b));
                read.ok().and_then(|_| text(&b)).filter(|t| !t.trim().is_empty()).map(Body::Text).unwrap_or_else(icon)
            }
        }
    };
    File { body, ..f }
}
/// What can be said about a file without looking into it.
fn about(path: &str) -> File {
    let m = std::fs::metadata(path).ok();
    let attr = m.as_ref().map_or(0, |m| m.file_attributes());
    File {
        name: Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy().into_owned()),
        path: path.into(),
        dir: m.as_ref().is_some_and(|m| m.is_dir()),
        bytes: m.as_ref().map_or(0, |m| m.len()),
        changed: m.as_ref().map_or(0, |m| util::to_local(m.last_write_time() as i64 / 10_000_000 - 11_644_473_600)),
        kind: type_name(path),
        away: attr & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0) != 0,
        at: None,
        body: Body::Other(None),
    }
}
fn type_name(path: &str) -> String {
    let mut i = SHFILEINFOW::default();
    unsafe { SHGetFileInfoW(&HSTRING::from(path), Default::default(), Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME) };
    util::text(&i.szTypeName)
}

/// The list of files that has the keyboard: the desktop, or the view of a folder window. Not while a name is being
/// typed or something else in that window is used. Quick, as every space typed waits for it.
pub fn list() -> Option<Option<HWND>> {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        // 0: of the window in front.
        GetGUIThreadInfo(0, &mut g).ok()?;
        match desktop::class(g.hwndFocus).as_str() {
            "SysListView32" => matches!(desktop::class(GetAncestor(g.hwndFocus, GA_ROOT)).as_str(), "WorkerW" | "Progman").then_some(None),
            "DirectUIHWND" => desktop::folder_view(g.hwndFocus).map(Some),
            _ => desktop::island_view(g.hwndFocus).map(Some),
        }
    }
}
/// In an island everything shares one window: whether a name is being typed or a button has the keyboard, and space
/// is for that.
fn needs_space() -> bool {
    unsafe {
        let kind = || CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?.GetFocusedElement()?.CurrentControlType();
        kind().is_ok_and(|k| [UIA_EditControlTypeId, UIA_ButtonControlTypeId, UIA_SplitButtonControlTypeId, UIA_ComboBoxControlTypeId, UIA_CheckBoxControlTypeId].contains(&k))
    }
}

/// The icon of the file that has the keyboard, as `x, y, side`. A list has it at the left of the line, everything else
/// above the name.
fn icon_at() -> Option<(i32, i32, i32)> {
    unsafe {
        let all: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let e = all.GetFocusedElement().ok()?;
        if ![UIA_ListItemControlTypeId, UIA_DataItemControlTypeId].contains(&e.CurrentControlType().ok()?) {
            return None;
        }
        let r = e.CurrentBoundingRectangle().ok()?;
        icon_in(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}
fn icon_in(x: i32, y: i32, w: i32, h: i32) -> Option<(i32, i32, i32)> {
    let side = w.min(h);
    (side > 0).then(|| if w > h { (x, y, side) } else { (x + (w - side) / 2, y, side) })
}

/// How often the folder is asked what is picked now.
const TURN: Duration = Duration::from_millis(25);
/// Arke tells everything it has open each time.
const TURN_ARKE: Duration = Duration::from_millis(100);
/// Going from one file to the next there can be a moment without any.
const GAP: Duration = Duration::from_millis(200);

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    desktop::sta("peek", move || {
        let mut open: Option<Open> = None;
        loop {
            let c = match &open {
                Some(o) => rx.recv_timeout(if o.arke { TURN_ARKE } else { TURN }),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match c {
                Ok(Cmd::Open(w, h)) => {
                    let mut o = Open { room: (w, h), from: None, shown: None, pdf: None, missed: None, arke: false };
                    match o.look() {
                        Now::File(p) if aside(needs_space) != Some(true) => {
                            o.load(p, &post);
                            open = Some(o);
                        }
                        _ => {
                            // There is nothing to see: the folder gets its key after all.
                            crate::keys::PEEKING.store(false, Relaxed);
                            // Arke has had its key already, and would only ask again.
                            if !o.arke {
                                crate::keys::space();
                            }
                        }
                    }
                }
                Ok(Cmd::Page(n)) => {
                    let Some((path, v)) = open.as_ref().and_then(|o| Some((o.shown.clone()?, o.pdf.as_ref()?))) else { continue };
                    if let Some((p, _)) = v.turn(n) {
                        post(Event::Page(path, p, n));
                    }
                }
                Ok(Cmd::Close) => open = None,
                Err(RecvTimeoutError::Timeout) => {
                    let Some(o) = &mut open else { continue };
                    match o.look() {
                        Now::File(p) if o.shown.as_ref() != Some(&p) => {
                            o.missed = None;
                            o.load(p, &post)
                        }
                        Now::File(_) | Now::Same => o.missed = None,
                        Now::Nothing if o.missed.get_or_insert_with(Instant::now).elapsed() < GAP => {}
                        Now::Nothing => {
                            open = None;
                            post(Event::Gone);
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}
/// Away from this thread, whose windows would have to wait; and a file that breaks what reads it breaks nothing else.
fn aside<T: Send>(f: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| {
        s.spawn(|| {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            f()
        })
        .join()
        .ok()
    })
}

enum Now {
    File(String),
    /// Nobody can tell at the moment.
    Same,
    Nothing,
}
struct Open {
    room: (u32, u32),
    /// The list that was asked last.
    from: Option<(Option<HWND>, IFolderView2)>,
    shown: Option<String>,
    /// Since when there has been nothing.
    missed: Option<Instant>,
    pdf: Option<Viewer>,
    /// It is Arke that was asked last.
    arke: bool,
}
impl Open {
    fn look(&mut self) -> Now {
        let Some(at) = list() else {
            // Between two windows there may be none in front, and our own buttons change nothing.
            let front = unsafe { GetForegroundWindow() };
            self.arke = crate::arke::is(front);
            if self.arke {
                return match crate::arke::picked(front) {
                    Ok(p) => p.map_or(Now::Nothing, Now::File),
                    Err(_) if self.shown.is_some() => Now::Same,
                    Err(_) => Now::Nothing,
                };
            }
            return if self.shown.is_some() && (front.is_invalid() || crate::keys::ours(front)) { Now::Same } else { Now::Nothing };
        };
        self.arke = false;
        if self.from.as_ref().is_none_or(|f| f.0 != at) {
            self.from = desktop::view(at).ok().map(|v| (at, v.1));
        }
        match self.from.as_ref().and_then(|f| desktop::picked(&f.1).ok()?.into_iter().next()) {
            Some(p) => Now::File(p),
            None => Now::Nothing,
        }
    }
    fn load(&mut self, path: String, post: &Post<Event>) {
        let (room, pdf, p, arke) = (self.room, &mut self.pdf, &path, self.arke);
        let read = aside(move || {
            std::thread::scope(|s| {
                let at = s.spawn(move || if arke { None } else { icon_at() });
                let at = std::cell::LazyCell::new(|| at.join().ok().flatten());
                if pdf.is_none() && kind(p) == Kind::Pdf {
                    // The first one takes a while to begin with. Its paper can already come out of the icon.
                    let f = about(p);
                    if !f.away && !f.dir {
                        post(Event::Show(Box::new(File { at: *at, body: Body::Page(paper(room), 0, 0), ..f })));
                    }
                }
                let f = read(p, room, pdf);
                File { at: *at, ..f }
            })
        });
        post(Event::Show(Box::new(read.unwrap_or_else(|| about(&path)))));
        self.shown = Some(path);
    }
}
/// An empty page, as most are.
fn paper(room: (u32, u32)) -> Pixels {
    let h = room.1.min(room.0 * 297 / 210);
    let w = h * 210 / 297;
    Pixels { w, h, bgra: vec![255; (w * h * 4) as usize] }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_text() {
        assert_eq!(text(b"a\r\nb\tc").as_deref(), Some("a\nb    c"));
        assert_eq!(text("\u{feff}ñandú".as_bytes()).as_deref(), Some("ñandú"));
        // Cut in the middle of the last letter.
        assert_eq!(text(&"año ñ".as_bytes()[..6]).as_deref(), Some("año "));
        assert_eq!(text(b"a\xF1o").as_deref(), Some("año"));
        assert_eq!(text(&[0xFF, 0xFE, b'h', 0, b'i', 0]).as_deref(), Some("hi"));
        assert_eq!(text(b"MZ\x90\0\x03"), None);
        assert_eq!(text(b"PK\x03\x04"), None);
    }
    #[test]
    fn kinds() {
        assert_eq!(kind(r"C:\a\Foto.JPG"), Kind::Picture);
        assert_eq!(kind(r"C:\a.pdf\b"), Kind::Unknown);
        assert_eq!(kind("tema.mp3"), Kind::Sound);
        assert_eq!(kind("main.ts"), Kind::Unknown);
    }
    #[test]
    fn the_icon_of_an_item() {
        // On the desktop, and as a line of a list.
        assert_eq!(icon_in(10, 20, 76, 100), Some((10, 20, 76)));
        assert_eq!(icon_in(10, 20, 600, 24), Some((10, 20, 24)));
        assert_eq!(icon_in(0, 0, 0, 0), None);
    }
    /// `VITRAL_EXE` is the program that reads them. What each file takes while it is shown, and what stays behind.
    #[test]
    #[ignore = "reads the files it is given"]
    fn memory() {
        crate::viewer::PROGRAM.get_or_init(|| std::env::var("VITRAL_EXE").unwrap().into());
        use windows::Win32::System::ProcessStatus::*;
        use windows::Win32::System::Threading::GetCurrentProcess;
        let now = || unsafe {
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32);
            m.PrivateUsage as f64 / 1048576.0
        };
        println!("start {:.1} MB", now());
        for _ in 0..3 {
            for p in std::env::var("PEEK").unwrap().split(';') {
                let before = now();
                let mut pdf = None;
                let f = aside(|| read(p, (1920, 1152), &mut pdf)).unwrap();
                if let Body::Film(m, _) | Body::Sound(m, _) = &f.body {
                    m.mute(true);
                    m.play(true);
                    std::thread::sleep(Duration::from_millis(2500));
                }
                let open = now();
                let name = f.name.clone();
                drop((f, pdf));
                std::thread::sleep(Duration::from_millis(1500));
                println!("{name}: before {before:.1}, open {open:.1}, closed {:.1}", now());
            }
        }
    }
    /// `PEEK=path`, several with `;`
    #[test]
    #[ignore = "reads the files it is given"]
    fn a_file() {
        crate::viewer::PROGRAM.get_or_init(|| std::env::var("VITRAL_EXE").unwrap().into());
        let mut pdf = None;
        for p in std::env::var("PEEK").unwrap().split(';') {
            let t = Instant::now();
            let f = aside(|| read(p, (1800, 1000), &mut pdf)).unwrap();
            let took = t.elapsed();
            let body = match &f.body {
                Body::Picture(p, s) => format!("picture {p:?} of {s:?}"),
                Body::Page(p, n, all) => {
                    let d = pdf.as_ref().unwrap();
                    let last = d.turn(all - 1);
                    format!("page {p:?} {n}/{all}, last {last:?}")
                }
                Body::Text(t) => format!("text, {} letters", t.len()),
                Body::Film(m, p) | Body::Sound(m, p) => {
                    m.mute(true);
                    m.play(true);
                    std::thread::sleep(Duration::from_millis(1500));
                    format!("plays {} at {:.2} of {:.2}, {:?}, failed {}, poster {p:?}", m.playing(), m.at(), m.length(), m.size(), m.failed())
                }
                Body::Other(p) => format!("other {p:?}"),
            };
            println!("{} | {} | {} bytes | {took:?} | {body}", f.name, f.kind, f.bytes);
        }
    }
}

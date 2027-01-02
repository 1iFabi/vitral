//! The wheel for files: how it is called while something is dragged, and the work it is given. What Windows cannot do
//! by itself other programs do, which are fetched the first time they are needed: FFmpeg for films, sound and pictures,
//! ArtCraft's for documents. Whoever drags is asked first, and can take them off again in the settings.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::ui::bytes;
use crate::views::topic;
use crate::win;
use vitral_core::i18n::tr;
use vitral_core::rect;
use vitral_core::wheel::{self, By, Do, Engine, Mode, Office};
use vitral_platform as os;
use vitral_platform::util::{self, thread};
use vitral_platform::{archive, office, pdf};
use vitral_platform::{clipboard, keys};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use serde_json::json;
use windows::core::HSTRING;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::StrCmpLogicalW;

/// What is there only while the wheel is.
#[derive(Default)]
pub struct Called {
    /// A window nobody sees, under the pointer, that learns what is being dragged.
    probe: isize,
    /// What the wheel will do once it has learnt that, and for how many ticks it has been waiting.
    waiting: Option<(Mode, u32)>,
    /// For how many ticks the button has been up.
    up: u32,
}
const TICK: u64 = 50;

impl App {
    /// Shift, Ctrl or Alt was pressed while the button is down. Whether that drags any files is not known yet.
    pub fn wheel_key(&mut self, mode: Mode) {
        // Whoever drags may also want another window.
        if mode == Mode::Actions && self.st.disc.is_none() && self.called.waiting.is_none() && self.st.cfg.general.alt_tab {
            return self.later(Tick::Alt, 180);
        }
        self.wheel_call(mode)
    }
    pub fn wheel_alt(&mut self) {
        if keys::dragging() {
            self.wheel_call(Mode::Actions);
        }
    }
    /// Alt+Tab instead.
    pub fn wheel_yields(&mut self) {
        self.cancel(Tick::Alt);
        if self.called.probe != 0 {
            self.wheel_end();
        }
    }
    fn wheel_call(&mut self, mode: Mode) {
        if let Some(d) = &self.st.disc {
            if d.mode != mode {
                self.st.disc = Some(Disc::new(mode, d.files.clone(), d.here.clone(), d.office));
                self.dirty |= topic::WHEEL;
            }
            return;
        }
        if let Some(w) = &mut self.called.waiting {
            w.0 = mode;
            return;
        }
        let (x, y) = self.pointer();
        let Some(k) = self.screen_at(x, y).map(|n| self.screens[n].scale) else { return };
        let side = (crate::views::wheel::SIZE * k) as i32;
        let Ok(h) = win::probe(x - side / 2, y - side / 2, side) else { return };
        crate::drop::ask(h);
        self.carried_off();
        self.called = Called { probe: h, waiting: Some((mode, 0)), up: 0 };
        // Only what is pressed from now on counts.
        util::pressed(VK_ESCAPE);
        self.later(Tick::Wheel, TICK);
    }
    pub fn screen_at(&self, x: i32, y: i32) -> Option<usize> {
        self.screens.iter().position(|s| (s.m.x..s.m.x + s.m.w).contains(&x) && (s.m.y..s.m.y + s.m.h).contains(&y))
    }
    /// These are being dragged; none if it is something else.
    pub fn wheel_files(&mut self, files: Vec<String>) {
        let Some((mode, _)) = self.called.waiting.take() else { return };
        let (x, y) = self.pointer();
        let Some(n) = self.screen_at(x, y).filter(|_| !files.is_empty()) else { return self.wheel_end() };
        // It goes for good later: whoever drags still has to take leave of it.
        win::visible(self.called.probe, false);
        let s = &self.screens[n];
        let (id, at) = (s.m.id, s.point(x - s.m.x, y - s.m.y));
        self.st.engines = here();
        self.st.disc = Some(Disc::new(mode, files, self.st.engines.clone(), installed()));
        crate::drop::PLAIN.store(true, Relaxed);
        self.open(What::Wheel, Some(id), Some(rect(at.0, at.1, 0.0, 0.0)));
        self.cancel(Tick::Unhover);
        self.dirty |= topic::WHEEL;
    }
    pub fn wheel_tick(&mut self) {
        let down = keys::dragging();
        self.called.up = if down { 0 } else { self.called.up + 1 };
        let over = match &mut self.called.waiting {
            // A button held with a key is not always a file: two seconds.
            Some((_, n)) => {
                *n += 1;
                !down || *n > 40
            }
            // What was let go here may still be on its way.
            None => self.called.up >= 6 || self.panel() != Some(&What::Wheel),
        };
        if over || util::pressed(VK_ESCAPE) {
            self.wheel_end();
        } else {
            self.after(Tick::Wheel, TICK);
        }
    }
    fn wheel_end(&mut self) {
        self.cancel(Tick::Wheel);
        self.cancel(Tick::Turn);
        if self.panel() == Some(&What::Wheel) {
            self.close(false);
        }
        self.st.disc = None;
        crate::drop::PLAIN.store(false, Relaxed);
        let c = std::mem::take(&mut self.called);
        if c.probe != 0 {
            crate::drop::refuse(c.probe);
            win::destroy(c.probe);
        }
    }
    /// The files are over the wheel, or have left it.
    pub fn wheel_over(&mut self, n: usize, at: Option<(i32, i32)>) {
        let (still, s) = (self.motion.reduced, &self.screens[n]);
        let Some(d) = &mut self.st.disc else { return };
        let hot = at.zip(s.surface(Slot::Sheet)).and_then(|((x, y), w)| {
            let (x, y) = s.point(x, y);
            wheel::place(x - w.rect.cx(), y - w.rect.cy(), d.offers.len())
        });
        if hot == d.hot {
            return;
        }
        match hot {
            Some(i) if still || d.hot.is_none() => d.turn = i as f32,
            _ => {}
        }
        d.hot = hot;
        self.dirty |= topic::WHEEL;
        self.later(Tick::Turn, 0);
    }
    /// The colour goes on to the place that is pointed at, the shorter way round.
    pub fn wheel_turn(&mut self) {
        let Some(d) = &mut self.st.disc else { return };
        let Some(to) = d.hot else { return };
        let n = d.offers.len() as f32;
        let by = (to as f32 - d.turn + n / 2.0).rem_euclid(n) - n / 2.0;
        if by.abs() < 0.005 {
            d.turn = to as f32;
        } else {
            d.turn += by * 0.38;
            self.after(Tick::Turn, 14);
        }
        self.dirty |= topic::WHEEL;
    }
    pub fn wheel_drop(&mut self) {
        let chosen = self.st.disc.as_ref().and_then(|d| Some((d.offers[d.hot?], d.files.clone())));
        self.wheel_end();
        if let Some((what, files)) = chosen {
            self.wheel_do(what, files);
        }
    }
    pub fn wheel_do(&mut self, what: Do, files: Vec<String>) {
        let link = self.link.clone();
        match what {
            Do::Copy => {
                if clipboard::write(self.link_host(), &clipboard::Clip::Files(files.clone())) {
                    self.say(tr("Copied"), &named(&files));
                }
            }
            Do::Path => {
                if clipboard::write(self.link_host(), &clipboard::Clip::Text(files.join("\r\n"))) {
                    self.say(tr("Copied"), &files[0]);
                }
            }
            Do::Show => self.reveal_file(files[0].clone()),
            Do::Terminal => {
                let p = PathBuf::from(&files[0]);
                let dir = if p.is_dir() { Some(p) } else { p.parent().map(Path::to_path_buf) };
                self.open_terminal(dir)
            }
            Do::Share => thread("share", move || {
                if let Err(e) = os::give::share(&files, &named(&files)) {
                    link.send(Msg::Failed(tr("That did not work").into(), e.message()));
                }
            }),
            Do::Move => thread("move", move || match os::give::carry(&files, tr("Move to")) {
                Ok(None) => {}
                Ok(Some(to)) => {
                    let first = Path::new(&to).join(Path::new(&files[0]).file_name().unwrap_or_default());
                    link.send(Msg::Made(tr("Moved").into(), named(&files), Some(first.to_string_lossy().into_owned())))
                }
                Err(e) => link.send(Msg::Failed(tr("That did not work").into(), e.message())),
            }),
            _ => thread("wheel", move || work(&link, what, &files)),
        }
    }
    /// These programs are needed for it, and nothing is fetched without a yes.
    pub fn wheel_ask(&mut self, engines: Vec<Engine>, what: Do, files: Vec<String>) {
        let (x, y) = self.pointer();
        let n = self.screen_at(x, y).unwrap_or(0);
        let Some(s) = self.screens.get(n) else { return };
        let (id, at) = (s.m.id, s.point(x - s.m.x, y - s.m.y));
        // As a menu, not a panel: it goes away with any of its answers.
        self.open_menu(What::Menu(Menu::Fetch(engines, what, files)), id, at.0, at.1);
    }
    pub fn wheel_fetch(&mut self, engines: Vec<Engine>, what: Do, files: Vec<String>) {
        let link = self.link.clone();
        thread("wheel", move || {
            for e in engines {
                if let Err(w) = engine(&link, e) {
                    return link.send(Msg::Failed(tr("{} was not downloaded").replace("{}", e.name()), w));
                }
            }
            work(&link, what, &files)
        });
    }
    pub fn wheel_remove(&mut self, e: Engine) {
        let link = self.link.clone();
        thread("wheel", move || {
            match remove(e) {
                Ok(()) => link.send(Msg::Made(tr("{} has been removed").replace("{}", e.name()), tr("It is downloaded again if it is needed").into(), None)),
                Err(w) => link.send(Msg::Failed(tr("That did not work").into(), w)),
            }
            link.send(Msg::Engines(here()));
        });
    }
}

fn name_of(p: &str) -> String {
    Path::new(p).file_name().map_or(p.into(), |n| n.to_string_lossy().into_owned())
}
fn named(files: &[String]) -> String {
    match files {
        [f] => name_of(f),
        _ => tr("{} files").replace("{}", &files.len().to_string()),
    }
}
fn size(p: &str) -> u64 {
    fs::metadata(p).map_or(0, |m| m.len())
}

fn installed() -> Office {
    Office { word: office::App::Word.installed(), excel: office::App::Excel.installed() }
}
/// What was made of one file, and what there is to know about it.
#[derive(Debug, Default)]
struct Done {
    files: Vec<String>,
    note: &'static str,
}
#[derive(Debug)]
enum Stop {
    /// That has to be fetched first.
    Needs(Engine),
    /// In words for the user.
    Said(String),
}
impl From<String> for Stop {
    fn from(s: String) -> Stop {
        Stop::Said(s)
    }
}
impl From<&str> for Stop {
    fn from(s: &str) -> Stop {
        Stop::Said(s.into())
    }
}

fn work(link: &Link, what: Do, files: &[String]) {
    let office = installed();
    let who = |f: &String| wheel::by(what, &wheel::ending(f), office);
    let waits = |f: &String| matches!(who(f), By::Engine(e) if !ready(e));
    let long = |f: &&String| !waits(f) && (matches!(who(f), By::Word | By::Excel) || what != Do::Zip && wheel::ending(f) == "pdf" && who(f) != By::Engine(Engine::PdfCraft) || what != Do::Zip && wheel::film(&wheel::ending(f)));
    if let Some(f) = files.iter().find(long) {
        link.send(Msg::Made(tr("Working on it").into(), if files.len() == 1 { name_of(f) } else { named(files) }, None));
    }
    // A large archive or PDF takes its time, a small one is there before anybody could read this.
    let (_done, wait) = mpsc::channel::<()>();
    if matches!(what, Do::Zip | Do::Unzip) || files.iter().any(|f| !waits(f) && who(f) == By::Engine(Engine::PdfCraft)) {
        let (link, name) = (link.clone(), named(files));
        thread("slow", move || {
            if wait.recv_timeout(Duration::from_millis(900)) == Err(mpsc::RecvTimeoutError::Timeout) {
                link.send(Msg::Made(tr("Working on it").into(), name, None));
            }
        });
    }
    let (mut made, mut note, mut wrong, mut needs, mut later) = (vec![], "", None, vec![], vec![]);
    // Of these one thing is made of all.
    let (whole, each): (Vec<String>, Vec<String>) = files.iter().cloned().partition(|f| matches!(what, Do::Zip | Do::Join) || what == Do::Convert("pdf") && wheel::picture(&wheel::ending(f)));
    if !whole.is_empty() {
        match if what == Do::Zip { zip_up(&whole).map_err(Stop::Said) } else { bound(what, &whole) } {
            Ok(p) => made.push(p),
            Err(Stop::Said(e)) => wrong = Some(whole.iter().find_map(|f| Some((name_of(f), unfit(what, f)?))).unwrap_or((named(&whole), e))),
            Err(Stop::Needs(e)) => {
                needs.push(e);
                later = whole;
            }
        }
    }
    if !each.is_empty() {
        let mut sets = vec![];
        for f in &each {
            // One part of an archive brings the others along.
            if let Some((set, _)) = archive::volume(f).filter(|_| what == Do::Unzip) {
                if sets.contains(&set) {
                    continue;
                }
                sets.push(set);
            }
            match one(what, f, office) {
                Ok(d) => {
                    made.extend(d.files);
                    note = if note.is_empty() { d.note } else { note };
                }
                Err(Stop::Said(e)) => wrong = Some((name_of(f), e)),
                Err(Stop::Needs(e)) => {
                    later.push(f.clone());
                    if !needs.contains(&e) {
                        needs.push(e);
                    }
                }
            }
        }
    }
    if let Some(p) = made.first() {
        let title = match made.len() {
            1 => tr("{} is ready").replace("{}", &name_of(p)),
            n => tr("{} files are ready").replace("{}", &n.to_string()),
        };
        let less = what == Do::Compress && made.len() == 1 && files.len() == 1;
        let more = match note {
            "" if less => format!("{} → {}", bytes(size(&files[0])), bytes(size(p))),
            "" => tr("Click to show it").into(),
            n => n.into(),
        };
        link.send(Msg::Made(title, more, Some(p.clone())));
    }
    // After the other, or it would be covered at once.
    if let Some((f, e)) = wrong {
        link.send(Msg::Failed(tr("That did not work").into(), format!("{f}: {e}")));
    }
    if !needs.is_empty() {
        link.send(Msg::Fetch(needs, what, later));
    }
}

fn free(path: &str, end: &str) -> String {
    wheel::beside(path, end, |p| Path::new(p).exists())
}
/// Do it to one file. The original stays; what was made lies beside it.
fn one(what: Do, path: &str, office: Office) -> Result<Done, Stop> {
    let e = wheel::ending(path);
    let only = |to: String| Ok(Done { files: vec![to], note: "" });
    match wheel::by(what, &e, office) {
        By::Windows if what == Do::Unzip => unzip(path),
        By::Windows if e == "pdf" => only(words(path)?),
        By::Windows => {
            let (end, max, quality) = match what {
                Do::Convert(f) => (f, 0, 0.92),
                Do::Compress if e == "png" => ("png", 2048, 1.0),
                Do::Compress => ("jpg", 2048, 0.75),
                _ => {
                    let to = free(path, &e);
                    let clean = wheel::clean(&fs::read(path).map_err(text)?).ok_or(tr("The file is damaged"))?;
                    // Never over something else, whatever came there meanwhile.
                    File::create_new(&to).and_then(|mut f| f.write_all(&clean)).map_err(text)?;
                    return only(to);
                }
            };
            let to = free(path, end);
            match os::image::convert(path, Path::new(&to), end, max, quality) {
                Ok(()) => only(smaller(what, path, to)?),
                Err(w) => {
                    let _ = fs::remove_file(&to);
                    // Windows may not know this kind of picture.
                    if what == Do::Compress { Err(w.message().into()) } else { only(ffmpeg(what, path, &e)?) }
                }
            }
        }
        By::Engine(Engine::FFmpeg) => only(ffmpeg(what, path, &e)?),
        By::Engine(Engine::PdfCraft) if e != "pdf" => only(bound(what, &[path.into()])?),
        By::Engine(Engine::PdfCraft) if !matches!(what, Do::Convert("docx" | "pptx")) => paper(what, path),
        who => {
            let Do::Convert(end) = what else { return Err(tr("Nothing for this").into()) };
            let scan = e == "pdf" && !read_pdf(path, true)?.is_empty();
            let mut d = match who {
                By::Word | By::Excel => {
                    let to = free(path, end);
                    // A PDF that Word was once stopped with it asks about for ever, unseen. It knows it by its path.
                    let copy = (who == By::Word && e == "pdf").then(|| scratch("pdf"));
                    if let Some(c) = &copy {
                        fs::copy(path, c).map_err(text)?;
                    }
                    let from = copy.as_ref().map_or(path.into(), |c| c.to_string_lossy());
                    let r = office::convert(if who == By::Word { office::App::Word } else { office::App::Excel }, &from, &to, LIMIT);
                    if let Some(c) = &copy {
                        let _ = fs::remove_file(c);
                    }
                    match r {
                        Ok(()) if Path::new(&to).is_file() => Done { files: vec![to], note: "" },
                        // Installed, but of no use: then as if it were not.
                        Err(office::Trouble::Absent) => return one(what, path, Office::default()),
                        r => {
                            let _ = fs::remove_file(&to);
                            return Err(match r {
                                Err(office::Trouble::Password) => tr("It is protected with a password").into(),
                                Err(office::Trouble::Slow) => tr("It took too long and was stopped").into(),
                                r => match (locked(path), r) {
                                    (Some(why), _) => why.into(),
                                    (_, Err(office::Trouble::Said(s))) if !s.is_empty() => s.into(),
                                    _ => tr("The file is damaged").into(),
                                },
                            });
                        }
                    }
                }
                // It reads only the bare values of these, and a date would be a number.
                By::Engine(Engine::GridCraft) if matches!(&*e, "xlsb" | "ods") => {
                    let half = scratch("xlsx");
                    let whole = half.to_string_lossy();
                    let better = office.excel && ready(Engine::GridCraft) && office::convert(office::App::Excel, path, &whole, LIMIT).is_ok();
                    let d = sheets(if better { &whole } else { path }, path, end);
                    let _ = fs::remove_file(&half);
                    let mut d = d?;
                    if !better {
                        d.note = tr("Made without Excel: look at the dates, they may be numbers now");
                    }
                    d
                }
                By::Engine(Engine::GridCraft) => sheets(path, path, end)?,
                By::Engine(Engine::PdfCraft) => paper(what, path)?,
                _ => {
                    let to = free(path, end);
                    craft(Engine::WordCraft, &["convert", path, &to], &[&to])?;
                    Done { files: vec![to], note: "" }
                }
            };
            if scan {
                d.note = tr("It is a scan, so its pages are pictures. For the words, convert it to TXT");
            }
            Ok(d)
        }
    }
}
/// Nothing takes longer, or it will never end.
const LIMIT: Duration = Duration::from_secs(300);
/// A program of its own, unseen, and ended if it does not come to an end.
fn run(c: &mut Command, limit: Duration) -> Result<Output, String> {
    let c = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn().map_err(text)?;
    let (id, (tx, rx)) = (c.id(), mpsc::channel());
    thread("child", move || drop(tx.send(c.wait_with_output())));
    match rx.recv_timeout(limit) {
        Ok(r) => r.map_err(text),
        Err(_) => {
            os::wins::end(id);
            Err(tr("It took too long and was stopped").into())
        }
    }
}
/// One of ArtCraft's programs; what it has begun of these files goes if it fails.
fn craft(e: Engine, args: &[&str], made: &[&str]) -> Result<Vec<u8>, Stop> {
    if !ready(e) {
        return Err(Stop::Needs(e));
    }
    let r = run(Command::new(exe(e)).args(args), LIMIT).and_then(|o| if o.status.success() { Ok(o.stdout) } else { Err(plain(&String::from_utf8_lossy(&o.stderr))) });
    if r.is_err() {
        made.iter().for_each(|m| drop(fs::remove_file(m)));
    }
    Ok(r?)
}
/// Their own words are for those who write programs.
fn plain(said: &str) -> String {
    if said.to_lowercase().contains("password") {
        return tr("It is protected with a password").into();
    }
    match said.find("(os error") {
        // What Windows said, in the language of the user.
        Some(i) => said[..i].trim().rsplit(": ").next().unwrap_or_default().into(),
        None => tr("The file is damaged, or not what its name says").into(),
    }
}
/// A name nobody else uses, for what is only needed for a moment.
fn scratch(end: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    std::env::temp_dir().join(format!("vitral-{}-{}.{end}", std::process::id(), N.fetch_add(1, Relaxed)))
}
/// Steps for a program, in a file that is gone afterwards.
fn steps<T>(s: &str, f: impl FnOnce(&str) -> T) -> Result<T, Stop> {
    let p = scratch("json");
    fs::write(&p, s).map_err(text)?;
    let r = f(&p.to_string_lossy());
    let _ = fs::remove_file(p);
    Ok(r)
}
/// `from` is read, and what is made is called after `path`.
fn sheets(from: &str, path: &str, end: &str) -> Result<Done, Stop> {
    use serde_json::Value;
    let e = wheel::ending(from);
    // What begins with 0 is a number there.
    let note = if matches!(&*e, "csv" | "tsv") && wheel::has_codes(&String::from_utf8_lossy(&fs::read(from).map_err(text)?)) { tr("Codes like 007 became numbers, without their zeros") } else { "" };
    if end == "xlsx" {
        let to = free(path, end);
        craft(Engine::GridCraft, &["convert", from, &to], &[&to])?;
        return Ok(Done { files: vec![to], note });
    }
    let info: Value = serde_json::from_slice(&craft(Engine::GridCraft, &["info", from, "--json"], &[])?).map_err(text)?;
    let all = info["sheets"].as_array().into_iter().flatten().filter(|s| s["visibility"] == "Visible");
    let all: Vec<&str> = all.filter(|s| !s["usedRange"].is_null() || s["charts"].as_array().is_some_and(|c| !c.is_empty())).filter_map(|s| s["name"].as_str()).collect();
    if all.is_empty() {
        return Err(tr("It is empty").into());
    }
    if end == "pdf" {
        let to = free(path, end);
        // Without the letters of the original a number may not fit, and would be a row of ####.
        let wide = all.iter().map(|s| format!("home.autofitColumnWidth={}\n", json!({ "sheet": s, "cols": "A:XFD" })));
        let s = wide.collect::<String>() + &format!("file.exportPdf={}\n", json!({ "path": to, "sheets": "all" }));
        steps(&s, |f| craft(Engine::GridCraft, &["run", "--in", from, "--script", f, "--quiet"], &[&to]))??;
        return Ok(Done { files: vec![to], note });
    }
    // These hold one sheet only.
    let name = |s: &str| {
        let (stem, s) = (path.rsplit_once('.').map_or(path, |p| p.0), s.replace(['<', '>', '|', '"', '/', '\\', ':', '?', '*'], "_"));
        free(&format!("{stem} - {s}.x"), end)
    };
    let to: Vec<String> = if all.len() == 1 { vec![free(path, end)] } else { all.iter().map(|s| name(s)).collect() };
    let s: String = all.iter().zip(&to).map(|(s, t)| if end == "csv" { format!("file.exportCsv={}\n", json!({ "path": t, "sheet": s })) } else { format!("sheet.activate={}\nfile.exportHtml={}\n", json!({ "sheet": s }), json!({ "path": t })) }).collect();
    let made: Vec<&str> = to.iter().map(|t| &**t).collect();
    steps(&s, |f| craft(Engine::GridCraft, &["run", "--in", from, "--script", f, "--quiet"], &made))??;
    let (between, point) = util::list_signs();
    for t in to.iter().filter(|_| end == "csv") {
        let s = fs::read_to_string(t).map_err(text)?;
        fs::write(t, wheel::csv(&s, between, point)).map_err(text)?;
    }
    Ok(Done { files: to, note })
}
/// All that PdfCraft does with a PDF.
fn paper(what: Do, path: &str) -> Result<Done, Stop> {
    let end = if let Do::Convert(f) = what { f } else { "pdf" };
    let pages = matches!(end, "jpg" | "png");
    let to = free(path, if pages { "" } else { end });
    let mut s = vec![json!({ "tool": "doc_open", "args": { "path": path } })];
    match what {
        Do::Compress => s.push(json!({ "tool": "doc_reduce", "args": { "doc": 1, "path": to } })),
        Do::Clean => s.extend([json!({ "tool": "doc_remove_hidden", "args": { "doc": 1, "categories": ["metadata", "private-data"] } }), json!({ "tool": "doc_save", "args": { "doc": 1, "path": to } })]),
        _ if pages => s.push(json!({ "tool": "doc_export_images", "args": { "doc": 1, "folder": to, "format": if end == "jpg" { "jpeg" } else { end }, "dpi": 150 } })),
        _ => s.push(json!({ "tool": "doc_export_office", "args": { "doc": 1, "path": to } })),
    }
    if pages && ready(Engine::PdfCraft) {
        fs::create_dir(&to).map_err(text)?;
    }
    let refused = || locked(path).map(Stop::from);
    if let Err(e) = told(json!(s), &to) {
        if pages && matches!(e, Stop::Said(_)) {
            let _ = fs::remove_dir_all(&to);
        }
        return Err(if matches!(e, Stop::Said(_)) { refused().unwrap_or(e) } else { e });
    }
    // It writes nothing that would not be smaller.
    if what == Do::Compress && !Path::new(&to).exists() {
        return Err(refused().unwrap_or(tr("It cannot get any smaller").into()));
    }
    let note = match end {
        "docx" => tr("Made without Word: look it over, something may have moved"),
        "pptx" => tr("Look it over: the words can be edited, but the design changes"),
        _ => "",
    };
    Ok(Done { files: vec![if pages { leaves(path, to, end).map_err(text)? } else { to }], note })
}
/// The pages that were drawn into a folder, called after the PDF and their number. A single one needs no folder.
fn leaves(path: &str, dir: String, end: &str) -> io::Result<String> {
    let all = fs::read_dir(&dir)?.map(|f| f.map(|f| f.path())).collect::<io::Result<Vec<_>>>()?;
    if let [one] = &all[..] {
        let to = free(path, end);
        fs::rename(one, &to)?;
        fs::remove_dir(&dir)?;
        return Ok(to);
    }
    for f in &all {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        if let Some((stem, n)) = name.rsplit_once("_page_") {
            fs::rename(f, f.with_file_name(format!("{stem} {n}")))?;
        }
    }
    Ok(dir)
}
/// PDFs one after the other, or pictures as the pages of a new one. In the order of their names, as the explorer shows
/// them: dragged, the one under the pointer comes first.
fn bound(what: Do, files: &[String]) -> Result<String, Stop> {
    if !ready(Engine::PdfCraft) {
        return Err(Stop::Needs(Engine::PdfCraft));
    }
    let mut files = files.to_vec();
    files.sort_by(|a, b| unsafe { StrCmpLogicalW(&HSTRING::from(a.as_str()), &HSTRING::from(b.as_str())) }.cmp(&0));
    let (to, mut half) = (free(&files[0], "pdf"), vec![]);
    let mut all = || {
        if what == Do::Join {
            return told(json!([{ "tool": "doc_combine", "args": { "paths": files, "out": to } }]), &to);
        }
        for f in &mut files {
            // These it does not know.
            if matches!(&*wheel::ending(f), "webp" | "heic" | "heif" | "avif") {
                *f = as_jpg(f)?;
                half.push(f.clone());
            }
        }
        // At 300 dots an inch a photo is about as large as a sheet of paper.
        told(json!([{ "tool": "doc_create", "args": { "from": "images", "paths": files, "dpi": 300 } }, { "tool": "doc_save", "args": { "doc": 1, "path": to } }]), &to)
    };
    let r = all();
    half.iter().for_each(|h| drop(fs::remove_file(h)));
    r.map(|()| to)
}
/// The picture as a JPEG, for a moment.
fn as_jpg(path: &str) -> Result<String, Stop> {
    let to = scratch("jpg");
    if os::image::convert(path, &to, "jpg", 0, 0.92).is_ok() {
        return Ok(to.to_string_lossy().into());
    }
    let _ = fs::remove_file(&to);
    // What FFmpeg makes lies beside what it is given.
    let (e, copy) = (wheel::ending(path), scratch(&wheel::ending(path)));
    fs::copy(path, &copy).map_err(text)?;
    let r = ffmpeg(Do::Convert("jpg"), &copy.to_string_lossy(), &e);
    let _ = fs::remove_file(copy);
    r
}
/// PdfCraft takes these steps, and `to` is what comes of them.
fn told(s: serde_json::Value, to: &str) -> Result<(), Stop> {
    steps(&s.to_string(), |f| craft(Engine::PdfCraft, &["run", "--script", f], &[to]))?.map(drop)
}
/// Why all of them could not become one because of this one.
fn unfit(what: Do, path: &str) -> Option<String> {
    match what {
        Do::Join => locked(path).map(String::from).or_else(|| read_pdf(path, true).err()),
        Do::Convert(_) => {
            let to = scratch("jpg");
            let r = os::image::convert(path, &to, "jpg", 64, 0.5);
            let _ = fs::remove_file(to);
            r.err().map(|_| tr("The file is damaged, or not what its name says").into())
        }
        _ => None,
    }
}
/// Why nobody could open it. Office keeps a file with a password in a box of the old kind, which says so; a PDF may also
/// be one that everybody can read and nobody may take anything from.
fn locked(path: &str) -> Option<&'static str> {
    let b = fs::read(path).unwrap_or_default();
    let name: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let has = |what: &[u8]| b.windows(what.len()).any(|w| w == what);
    if b.starts_with(b"\xD0\xCF\x11\xE0") && has(&name) {
        Some(tr("It is protected with a password"))
    } else if b.starts_with(b"%PDF") && has(b"/Encrypt") {
        Some(tr("It is locked: it needs a password, or its author does not let it be converted"))
    } else {
        None
    }
}

/// The option this program is started with to read a PDF, in a process of its own. Then come the file and, if it is only
/// to be looked at, one word more.
pub const WORDS: &str = "--words";
const SCAN: i32 = 10;
const NOTHING: i32 = 11;
const UNABLE: i32 = 12;
const PASSWORD: i32 = 13;
const DAMAGED: i32 = 14;
const SEALED: i32 = 15;
pub fn words_of(args: &[String]) -> i32 {
    let Some(path) = args.first() else { return DAMAGED };
    let (tx, rx) = mpsc::channel();
    let (path, look) = (path.clone(), args.len() > 1);
    thread("words", move || {
        let _ = tx.send(if look { pdf::has_words(&path).map(|w| if w { String::new() } else { "scan".into() }) } else { pdf::words(&path) });
    });
    match rx.recv() {
        Ok(Ok(s)) if s == "scan" && look => SCAN,
        Ok(Ok(s)) => io::stdout().write_all(s.as_bytes()).map_or(DAMAGED, |_| 0),
        Ok(Err(pdf::Trouble::Password)) => PASSWORD,
        Ok(Err(pdf::Trouble::Sealed)) => SEALED,
        Ok(Err(pdf::Trouble::Nothing)) => NOTHING,
        Ok(Err(pdf::Trouble::Unable)) => UNABLE,
        _ => DAMAGED,
    }
}
/// Its words, or only whether it is a scan: then it says something.
fn read_pdf(path: &str, look: bool) -> Result<String, String> {
    let me = std::env::current_exe().map_err(text)?;
    #[cfg(test)]
    let me = std::env::var_os("VITRAL_EXE").map_or(me, PathBuf::from);
    let mut c = Command::new(me);
    c.args([WORDS, path]).args(look.then_some("look"));
    // Hundreds of pages are read one by one.
    let o = run(&mut c, LIMIT * 6)?;
    match o.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        Some(SCAN) => Ok("scan".into()),
        Some(NOTHING) => Err(tr("No words were found in it").into()),
        Some(UNABLE) => Err(tr("Windows cannot read pictures in your language. Add it in the language settings of Windows").into()),
        // Others may be able to open it, so that is no answer yet.
        Some(SEALED) if look => Ok(String::new()),
        Some(SEALED) => Err(tr("It is encrypted in a way Windows cannot read").into()),
        Some(PASSWORD) => Err(tr("It is protected with a password").into()),
        _ => Err(tr("The file is damaged").into()),
    }
}
fn words(path: &str) -> Result<String, String> {
    let (s, to) = (read_pdf(path, false)?, free(path, "txt"));
    File::create_new(&to).and_then(|mut f| f.write_all(s.as_bytes())).map_err(text)?;
    Ok(to)
}

fn ffmpeg(what: Do, path: &str, e: &str) -> Result<String, Stop> {
    let (args, end) = wheel::ffmpeg(what, e).ok_or(tr("Nothing for this"))?;
    if !ready(Engine::FFmpeg) {
        return Err(Stop::Needs(Engine::FFmpeg));
    }
    let to = free(path, &end);
    let out = Command::new(exe(Engine::FFmpeg))
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-n", "-i", path])
        .args(args)
        .arg(&to)
        .stdin(Stdio::null())
        // A film takes all there is of the processor, but never from what the user is doing.
        .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
        .output()
        .map_err(text)?;
    if !out.status.success() {
        let _ = fs::remove_file(&to);
        let said = String::from_utf8_lossy(&out.stderr);
        // Its own words are for those who write programs.
        return Err(match said.lines().rfind(|l| !l.trim().is_empty()) {
            _ if said.contains("does not contain any stream") => tr("It has no sound"),
            _ if said.contains("Invalid data found when processing input") || said.contains("moov atom not found") || said.contains("End of file") => tr("The file is damaged, or not what its name says"),
            l => l.unwrap_or(tr("The file is damaged")),
        }
        .into());
    }
    Ok(smaller(what, path, to)?)
}
fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}
/// Compressed, it has to be smaller, or it is of no use to anyone.
fn smaller(what: Do, path: &str, to: String) -> Result<String, String> {
    if what == Do::Compress && size(&to) >= size(path) {
        let _ = fs::remove_file(&to);
        return Err(tr("It cannot get any smaller").into());
    }
    Ok(to)
}

/// Where a program comes from: of an archive on GitHub only that one is read, which lies in one piece from here to there.
struct Origin {
    url: &'static str,
    piece: (usize, usize),
    /// Of the piece, as it was when it was chosen.
    sum: &'static str,
    /// Unpacked.
    large: u64,
}
fn origin(e: Engine) -> Origin {
    match e {
        // As its makers' site offers it for Windows (gyan.dev, GPL).
        Engine::FFmpeg => Origin {
            url: "https://github.com/GyanD/codexffmpeg/releases/download/9.0.1/ffmpeg-9.0.1-essentials_build.zip",
            piece: (124, 36_213_568),
            sum: "18834482233ba2a8fd0d0901640d8adce946dbbd69aba829da5039221563dc7c",
            large: 102_856_192,
        },
        // ArtCraft's, from its makers (MIT or Apache-2.0).
        Engine::WordCraft => Origin {
            url: "https://github.com/storytold/wordcraft/releases/download/v0.22.0/wordcraft-0.22.0-windows-x64-portable.zip",
            piece: (58_809, 61_436_955),
            sum: "3771dfcd2f03326d5f7f6b268db64477a45d3460cdb60091255128ac1c26cbe4",
            large: 123_577_712,
        },
        Engine::GridCraft => Origin {
            url: "https://github.com/storytold/gridcraft/releases/download/v0.20.0/gridcraft-0.20.0-windows-x64-portable.zip",
            piece: (3_553, 10_710_741),
            sum: "88b228de9baf505d19a7c88a875f0593966c697e859b059b1aacf98c95a45fa8",
            large: 27_043_696,
        },
        Engine::PdfCraft => Origin {
            url: "https://github.com/storytold/pdfcraft/releases/download/v0.23.2/pdfcraft-0.23.2-windows-x64-portable.zip",
            piece: (36_322, 53_465_996),
            sum: "ec4920d466adafdb1aed3b2b4351d26fe8d77ee47e44c6dea821e55ee309cb1c",
            large: 116_393_328,
        },
    }
}
/// How much room it takes.
pub fn room(e: Engine) -> u64 {
    origin(e).large
}
fn exe(e: Engine) -> PathBuf {
    crate::app::file(&format!("{}.exe", e.name().to_lowercase()))
}
fn ready(e: Engine) -> bool {
    fs::metadata(exe(e)).is_ok_and(|m| m.len() == origin(e).large)
}
/// Those that are there.
pub fn here() -> Vec<Engine> {
    Engine::ALL.into_iter().filter(|e| ready(*e)).collect()
}
/// One after the other, and none is taken away while it is being fetched.
static STORE: Mutex<()> = Mutex::new(());
/// Take it off this computer, with what may be left of an attempt.
pub fn remove(e: Engine) -> Result<(), String> {
    let _only = STORE.lock();
    for p in [exe(e).with_extension("part"), exe(e)] {
        match fs::remove_file(&p) {
            Err(w) if w.kind() == io::ErrorKind::NotFound => {}
            Err(w) if w.kind() == io::ErrorKind::PermissionDenied => return Err(tr("It is being used. Try again when it has finished").into()),
            r => r.map_err(text)?,
        }
    }
    Ok(())
}
/// The program, fetched if it is not there yet.
fn engine(link: &Link, e: Engine) -> Result<(), String> {
    let _only = STORE.lock();
    if ready(e) {
        return Ok(());
    }
    let (o, title) = (origin(e), tr("Downloading {}").replace("{}", e.name()));
    let all = o.piece.1 + 1 - o.piece.0;
    let so_far = |n: usize| tr("{} of {} MB").replacen("{}", &(n * e.mb() / all).to_string(), 1).replacen("{}", &e.mb().to_string(), 1);
    link.send(Msg::Made(title.clone(), so_far(0), None));
    let mut told = 0;
    let r = fetch(&o, &exe(e), |n| {
        if n * e.mb() / all > told {
            told = n * e.mb() / all;
            link.send(Msg::Doing(title.clone(), Some(so_far(n))));
        }
    });
    link.send(Msg::Doing(title, None));
    link.send(Msg::Engines(here()));
    r
}
fn fetch(o: &Origin, to: &Path, so_far: impl FnMut(usize)) -> Result<(), String> {
    let other = || tr("What was downloaded is not what it should be").to_string();
    let b = os::web::piece(o.url, o.piece, so_far).map_err(|e| {
        let m = e.message();
        if m.starts_with("HTTP") { format!("{} ({m})", tr("It is not there any more")) } else { tr("There is no connection, or it was cut off. Try again later").into() }
    })?;
    if b.len() < o.piece.1 + 1 - o.piece.0 {
        return Err(tr("There is no connection, or it was cut off. Try again later").into());
    }
    if util::sha256(&b) != o.sum {
        return Err(other());
    }
    let half = to.with_extension("part");
    let unpack = || -> io::Result<u64> {
        let mut r = &b[..];
        let mut z = zip::read::read_zipfile_from_stream(&mut r)?.ok_or(io::ErrorKind::InvalidData)?;
        io::copy(&mut z, &mut File::create(&half)?)
    };
    let r = unpack().map_err(text).and_then(|n| if n == o.large { fs::rename(&half, to).map_err(text) } else { Err(other()) });
    if r.is_err() {
        let _ = fs::remove_file(&half);
    }
    r
}

type Zip = zip::ZipWriter<BufWriter<File>>;
/// Files and folders into one archive, named after the first.
fn zip_up(files: &[String]) -> Result<String, String> {
    let to = free(&files[0], "zip");
    let all = || -> zip::result::ZipResult<()> {
        let mut z = Zip::new(BufWriter::new(File::create_new(&to)?));
        for f in files {
            let p = Path::new(f);
            add(&mut z, p.parent().unwrap_or(p), p)?;
        }
        Ok(z.finish()?.flush()?)
    };
    all().map_err(|e| {
        let _ = fs::remove_file(&to);
        text(e)
    })?;
    Ok(to)
}
fn add(z: &mut Zip, root: &Path, p: &Path) -> zip::result::ZipResult<()> {
    let m = fs::metadata(p)?;
    let name = p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| util::to_local(d.as_secs() as i64));
    let (d, s) = (vitral_core::date::Date::of(at), at.rem_euclid(86400));
    let at = zip::DateTime::from_date_and_time(d.y as u16, d.m, d.d, (s / 3600) as u8, (s / 60 % 60) as u8, (s % 60) as u8).unwrap_or_default();
    // Past 4 GB a file needs another kind of entry, and may be a little longer packed than it was.
    let how = zip::write::SimpleFileOptions::default().last_modified_time(at).large_file(m.len() > 4_000_000_000);
    if !m.is_dir() {
        z.start_file(name, how)?;
        io::copy(&mut File::open(p)?, z)?;
        return Ok(());
    }
    z.add_directory(name, how)?;
    for e in fs::read_dir(p)? {
        let e = e?;
        // A link may lead back to where we are.
        if !e.file_type()?.is_symlink() {
            add(z, root, &e.path())?;
        }
    }
    Ok(())
}
/// Into a new folder beside it, of which nothing stays if it fails.
fn unzip(path: &str) -> Result<Done, Stop> {
    let e = wheel::ending(path);
    // Of `a.tar.gz` both endings go.
    let stem = &path[..path.len() - e.len() - 1];
    let name = if wheel::squeezed(&e) && wheel::ending(stem) == "tar" { stem.into() } else { archive::volume(path).map_or(path.into(), |v| format!("{}.rar", v.0)) };
    let to = free(&name, "");
    fs::create_dir(&to).map_err(text)?;
    let links = if e == "zip" { unpack(path, &to) } else { archive::extract(path, Path::new(&to), wheel::squeezed(&e).then(|| name_of(stem)).as_deref()) };
    let links = links.map_err(|t| {
        let _ = fs::remove_dir_all(&to);
        match t {
            archive::Trouble::Password => tr("It is protected with a password").to_string(),
            archive::Trouble::Damaged => tr("It is damaged, or a part of it is missing").into(),
            archive::Trouble::Said(s) => s,
        }
    })?;
    archive::mark(path, Path::new(&to));
    Ok(Done { files: vec![to], note: if links > 0 { tr("The links in it were left out") } else { "" } })
}
fn unpack(path: &str, to: &str) -> Result<usize, archive::Trouble> {
    use zip::result::ZipError;
    // Names that lead out of the folder are an error there.
    match zip::ZipArchive::new(BufReader::new(File::open(path)?)).and_then(|mut z| z.extract(to)) {
        Ok(()) => Ok(0),
        Err(ZipError::UnsupportedArchive(s)) if s == ZipError::PASSWORD_REQUIRED => Err(archive::Trouble::Password),
        Err(ZipError::Io(e)) if e.raw_os_error().is_some() => Err(e.into()),
        // Windows packs what is very large in a way only its own library knows, and that one tells what is damaged too.
        Err(_) => archive::extract(path, Path::new(to), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vitral-wheel-{name}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }
    /// Archives of other programs, with the folder they are in as `VITRAL_ARCHIVES`.
    #[test]
    #[ignore]
    fn archives_of_other_programs() {
        for e in fs::read_dir(std::env::var("VITRAL_ARCHIVES").unwrap()).unwrap().flatten().filter(|e| e.path().is_file()) {
            match unzip(e.path().to_str().unwrap()) {
                Ok(d) => println!("{} -> {} {}", e.file_name().display(), d.files[0], d.note),
                Err(s) => println!("{} x {s:?}", e.file_name().display()),
            }
        }
    }
    #[test]
    fn names_of_all_kinds_go_into_an_archive_and_back() {
        let d = folder("zip");
        fs::create_dir_all(d.join("año 日本/vacía")).unwrap();
        fs::write(d.join("año 日本/ñandú 🦙.txt"), "hola").unwrap();
        fs::write(d.join("b.txt"), "b").unwrap();
        let p = |s: &str| d.join(s).to_str().unwrap().to_string();
        let zip = zip_up(&[p("año 日本"), p("b.txt")]).unwrap();
        assert_eq!(zip, p("año 日本.zip"));
        let to = unzip(&zip).unwrap().files.remove(0);
        assert_eq!(to, p("año 日本 (1)"));
        assert_eq!(fs::read_to_string(Path::new(&to).join("año 日本/ñandú 🦙.txt")).unwrap(), "hola");
        assert!(Path::new(&to).join("b.txt").is_file() && Path::new(&to).join("año 日本/vacía").is_dir());
        fs::write(p("no.zip"), "nothing").unwrap();
        assert!(unzip(&p("no.zip")).is_err() && !d.join("no").exists());
        let _ = fs::remove_dir_all(d);
    }
    /// The whole way with the real FFmpeg, which is fetched: 36 MB. With `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "downloads"]
    fn everything_it_offers_works() {
        let home = std::env::var("VITRAL_HOME").expect("a folder of its own");
        fs::create_dir_all(&home).unwrap();
        let (link, _rx) = Link::new(0);
        engine(&link, Engine::FFmpeg).unwrap();
        let exe = exe(Engine::FFmpeg);
        let d = folder("all");
        let make = |args: &str, name: &str| {
            let to = d.join(name).to_str().unwrap().to_string();
            let ok = Command::new(&exe).creation_flags(CREATE_NO_WINDOW.0).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args.split(' ')).arg(&to).stdin(Stdio::null()).output().unwrap();
            assert!(ok.status.success(), "{name}: {ok:?}");
            to
        };
        let film = "-f lavfi -i testsrc=s=321x241:d=1 -f lavfi -i sine=d=1 -shortest";
        let even = "-f lavfi -i testsrc=s=320x240:d=1 -f lavfi -i sine=d=1 -shortest";
        let photo = "-f lavfi -i testsrc=s=3001x1501,noise=alls=40 -frames:v 1";
        // From every ending there is, as other programs write it.
        let mut from = vec![make(&format!("{film} -crf 0 -pix_fmt yuv444p"), "película.mp4"), make(&format!("{even} -c:v wmv2 -c:a wmav2"), "película.wmv"), make("-f lavfi -i testsrc=s=321x241:d=1", "película.gif")];
        from.extend(["m4v", "mov", "mkv", "webm", "avi"].map(|e| make(even, &format!("película.{e}"))));
        from.extend(["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "aif", "aiff", "wma"].map(|e| make("-f lavfi -i sine=d=3 -metadata title=Ñandú -ac 2 -ar 48000", &format!("canción.{e}"))));
        from.extend(["png", "jpg", "jpeg", "webp", "tif", "tiff", "avif", "bmp"].map(|e| make(photo, &format!("foto.{e}"))));
        // A song with its cover, which is a film to FFmpeg.
        let cover = ["canción.mp3", "foto.jpg"].map(|n| d.join(n).to_str().unwrap().to_string());
        from.extend(["mp3", "m4a", "flac"].map(|e| {
            let to = d.join(format!("carátula.{e}")).to_str().unwrap().to_string();
            let o = Command::new(&exe).creation_flags(CREATE_NO_WINDOW.0).args(["-v", "error", "-y", "-i", &cover[0], "-i", &cover[1], "-map", "0:a", "-map", "1:v", "-c:v", "mjpeg", "-vf", "scale=300:-2", "-disposition:v:0", "attached_pic", &to]).output().unwrap();
            assert!(o.status.success(), "{e}: {o:?}");
            to
        }));
        // Of these Windows makes its own, in another folder.
        from.extend(std::env::var("VITRAL_MORE").ok().and_then(|m| fs::read_dir(m).ok()).into_iter().flatten().flatten().map(|f| {
            let to = d.join(f.file_name());
            fs::copy(f.path(), &to).unwrap();
            to.to_str().unwrap().to_string()
        }));
        let only = std::env::var("VITRAL_ONLY").unwrap_or_default();
        from.retain(|f| f.contains(&only));
        let long = |p: &str| {
            let o = Command::new(&exe).creation_flags(CREATE_NO_WINDOW.0).args(["-hide_banner", "-i", p, "-map", "0", "-c", "copy", "-f", "null", "-"]).output().unwrap();
            let s = String::from_utf8_lossy(&o.stderr).into_owned();
            let t = s.rsplit("time=").next().and_then(|t| t.get(6..11)).and_then(|t| t.parse::<f32>().ok());
            t.unwrap_or(0.0)
        };
        let mut wrong = vec![];
        for f in &from {
            let (still, was) = (wheel::ending(f), long(f));
            let still = ["png", "jpg", "jpeg", "webp", "tif", "tiff", "avif", "bmp", "heic", "heif"].contains(&&*still);
            for o in [Mode::Convert, Mode::Tools].into_iter().flat_map(|m| wheel::offers(m, &[wheel::ending(f)])).filter(|o| *o != Do::Zip) {
                // On a thread like the one it has in the program.
                let (tx, rx) = std::sync::mpsc::channel();
                let p = f.clone();
                thread("wheel", move || tx.send(one(o, &p, Office::default()).map(|d| d.files[0].clone())).unwrap());
                match rx.recv().unwrap() {
                    Ok(p) if size(&p) > 0 => {
                        // What was made can be read.
                        let r = Command::new(&exe).creation_flags(CREATE_NO_WINDOW.0).args(["-v", "error", "-i", &p, "-f", "null", "-"]).output().unwrap();
                        let is = long(&p);
                        eprintln!("{} {o:?}: {} {} {was} s, {is} s", name_of(f), name_of(&p), size(&p));
                        if !still && (is - was).abs() > 0.35 {
                            wrong.push(format!("{} {o:?}: {was} s became {is} s", name_of(f)));
                        }
                        if !r.status.success() || !r.stderr.is_empty() {
                            wrong.push(format!("{} {o:?}: {}", name_of(f), String::from_utf8_lossy(&r.stderr)));
                        }
                    }
                    Ok(p) => wrong.push(format!("{o:?}: {p} is empty")),
                    // These were made small.
                    Err(Stop::Said(s)) if o == Do::Compress && s == "It cannot get any smaller" => {}
                    Err(e) => wrong.push(format!("{o:?} of {}: {e:?}", name_of(f))),
                }
            }
        }
        // What cannot work says why, in words for everybody, and leaves nothing behind.
        let mute = make("-f lavfi -i testsrc=s=320x240:d=1", "muda.mp4");
        let bad: Vec<String> = ["mal.mp4", "mal.mp3", "mal.png", "mal.webp", "mal.gif"].map(|n| d.join(n).to_str().unwrap().to_string()).into();
        bad.iter().for_each(|p| fs::write(p, "nothing of the kind").unwrap());
        let many = || fs::read_dir(&d).unwrap().count();
        let before = many();
        let (f, tx) = (bad.clone(), std::sync::mpsc::channel());
        thread("wheel", move || {
            let says = |p: &str, o| match one(o, p, Office::default()) {
                Err(Stop::Said(s)) => s,
                r => format!("{r:?}"),
            };
            let mut all = vec![format!("muda.mp4: {}", says(&mute, Do::Convert("mp3")))];
            for p in &f {
                all.extend(wheel::offers(Mode::Convert, &[wheel::ending(p)]).into_iter().map(|o| format!("{} {o:?}: {}", name_of(p), says(p, o))));
            }
            tx.0.send(all).unwrap();
        });
        let said = tx.1.recv().unwrap();
        eprintln!("{}", said.join("\n"));
        assert!(said[0].ends_with("It has no sound"), "{}", said[0]);
        wrong.extend(said[1..].iter().filter(|s| !s.contains("The file is damaged")).cloned());
        assert_eq!(many(), before);
        let _ = fs::remove_dir_all(d);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
    /// The four programs for real, and every way this can go wrong. With `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "downloads"]
    fn programs_come_and_go() {
        let home = PathBuf::from(std::env::var("VITRAL_HOME").expect("a folder of its own"));
        fs::create_dir_all(&home).unwrap();
        let there = || fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert!(there().is_empty(), "{:?}", there());
        let (to, o) = (exe(Engine::GridCraft), origin(Engine::GridCraft));
        let bad = |o: Origin| {
            let e = fetch(&o, &to, |_| {}).unwrap_err();
            eprintln!("{e}");
            assert!(there().is_empty(), "{:?}", there());
            e
        };
        assert!(bad(Origin { url: "https://nobody.invalid/x.zip", ..o }).contains("connection"));
        assert!(bad(Origin { url: "https://github.com/storytold/gridcraft/releases/download/v0.0.0/x.zip", ..o }).contains("404"));
        // Less than was asked for: cut off.
        assert!(bad(Origin { piece: (63_100_000, 73_100_000), ..o }).contains("cut off"));
        assert!(bad(Origin { sum: "no", ..o }).contains("should be"));
        assert!(bad(Origin { large: 5, ..o }).contains("should be"));
        // No room, or no right to write there.
        fs::create_dir(to.with_extension("part")).unwrap();
        assert!(fetch(&o, &to, |_| {}).is_err() && !to.exists());
        fs::remove_dir(to.with_extension("part")).unwrap();
        // Something broken in its place is not taken for it.
        fs::write(&to, "half").unwrap();
        assert!(!ready(Engine::GridCraft));
        let (link, rx) = Link::new(0);
        for e in Engine::ALL {
            let t = std::time::Instant::now();
            engine(&link, e).unwrap();
            assert!(ready(e));
            let told: Vec<String> = rx.try_iter().map(|m| match m {
                Msg::Made(t, b, None) => format!("{t}: {b}"),
                Msg::Doing(_, Some(b)) => b,
                Msg::Doing(_, None) => "over".into(),
                Msg::Engines(e) => format!("{} here", e.len()),
                _ => "?".into(),
            }).collect();
            eprintln!("{} in {:.1} s, {} steps: {:?} … {:?}", e.name(), t.elapsed().as_secs_f32(), told.len(), &told[..2], &told[told.len() - 3..]);
            // A second time nothing is fetched.
            engine(&link, e).unwrap();
            assert!(rx.try_iter().next().is_none());
        }
        assert_eq!((here().len(), there().len()), (4, 4));
        // One that is running stays, and says so.
        let mut c = Command::new(exe(Engine::FFmpeg)).creation_flags(CREATE_NO_WINDOW.0).args(["-v", "error", "-re", "-f", "lavfi", "-i", "sine", "-t", "20", "-f", "null", "-"]).stdin(Stdio::null()).spawn().unwrap();
        assert!(remove(Engine::FFmpeg).unwrap_err().contains("being used") && ready(Engine::FFmpeg));
        c.kill().unwrap();
        c.wait().unwrap();
        Engine::ALL.into_iter().for_each(|e| remove(e).unwrap());
        remove(Engine::FFmpeg).unwrap();
        assert!(there().is_empty() && here().is_empty(), "{:?}", there());
    }
    /// Every document in `VITRAL_DOCS` into all that is offered, with Office and without. `VITRAL_HOME` has the programs,
    /// `VITRAL_EXE` is this program itself. What was made stays there, to be looked at by others.
    #[test]
    #[ignore = "needs documents, and starts Word and Excel"]
    fn documents_of_all_kinds() {
        // Windows wants its own strokes in a path.
        let docs = PathBuf::from(std::env::var("VITRAL_DOCS").unwrap().replace('/', "\\"));
        // With a password, broken, or with nothing in it. All others have to work.
        let odd = |f: &str| ["clave", "falso", "cortado", "vacio", "sinnada", "blanco", "restringido", "permisos"].iter().any(|o| name_of(f).starts_with(o));
        let only = std::env::var("VITRAL_ONLY").unwrap_or_default();
        let mut jobs = vec![];
        for f in fs::read_dir(&docs).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
            let f = f.to_str().unwrap().to_string();
            for (how, office) in [("con", installed()), ("sin", Office::default())] {
                let e = wheel::ending(&f);
                for o in wheel::offers(Mode::Convert, std::slice::from_ref(&e)) {
                    // Once is enough for what is the same with and without.
                    if (how == "con" || wheel::by(o, &e, office) != wheel::by(o, &e, installed())) && (only.is_empty() || f.contains(&only)) {
                        jobs.push((f.clone(), how, office, o));
                    }
                }
            }
        }
        let (jobs, out) = (Mutex::new(jobs), Mutex::new(vec![]));
        let was = |f: &str| util::sha256(&fs::read(f).unwrap());
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| loop {
                    let Some((f, how, office, o)) = jobs.lock().unwrap().pop() else { return };
                    let Do::Convert(end) = o else { unreachable!() };
                    // Each in a folder of its own, so that names cannot meet.
                    let d = docs.join(format!("{}.{how}.{end}", name_of(&f)));
                    fs::create_dir_all(&d).unwrap();
                    let mine = d.join(name_of(&f)).to_str().unwrap().to_string();
                    fs::copy(&f, &mine).unwrap();
                    let (t, (tx, rx), p) = (std::time::Instant::now(), mpsc::channel(), mine.clone());
                    thread("wheel", move || tx.send(one(o, &p, office)).unwrap());
                    let r = rx.recv().unwrap();
                    let left = fs::read_dir(&d).unwrap().count() - 1;
                    let same = was(&f) == was(&mine);
                    let (ok, said) = match &r {
                        Ok(d) => (left == d.files.len() && d.files.iter().all(|f| size(f) > 0 || Path::new(f).is_dir()), format!("{} {}", d.files.iter().map(|f| format!("{} ({})", name_of(f), size(f))).collect::<Vec<_>>().join(", "), d.note)),
                        // Nothing half made is left.
                        Err(e) => (left == 0 && odd(&f), format!("{e:?}")),
                    };
                    out.lock().unwrap().push(format!("{} {:>5} ms {} {how} -> {end}: {said}", if ok && same { "ok " } else { "BAD" }, t.elapsed().as_millis(), name_of(&f)));
                });
            }
        });
        let mut out = out.into_inner().unwrap();
        out.sort_by_key(|l| l[13..].to_string());
        eprintln!("{}", out.join("\n"));
        assert!(!out.iter().any(|l| l.starts_with("BAD")));
    }
    /// PDFs made smaller, cleaned and joined, and photos made into one. `VITRAL_DOCS`: PDFs, some with "clave" or "falso" in
    /// their name; `VITRAL_MORE`: pictures. `VITRAL_HOME` has the programs, `VITRAL_EXE` is this program itself.
    #[test]
    #[ignore = "needs documents"]
    fn papers_and_photos() {
        let d = folder("papeles ñ");
        let take = |var: &str| {
            let mut all: Vec<String> = fs::read_dir(std::env::var(var).unwrap()).unwrap().flatten().filter(|f| f.path().is_file()).map(|f| {
                let to = d.join(f.file_name());
                fs::copy(f.path(), &to).unwrap();
                to.to_str().unwrap().to_string()
            }).collect();
            all.sort();
            all
        };
        let mut pdfs = take("VITRAL_DOCS");
        pdfs.retain(|f| wheel::ending(f) == "pdf");
        let photos = take("VITRAL_MORE");
        let (link, rx) = Link::new(0);
        let go = |what: Do, files: &[String]| {
            let before = fs::read_dir(&d).unwrap().count();
            let (l, f, (tx, over)) = (link.clone(), files.to_vec(), mpsc::channel());
            thread("wheel", move || {
                work(&l, what, &f);
                tx.send(()).unwrap();
            });
            over.recv().unwrap();
            let (mut made, mut said) = (None, vec![]);
            for m in rx.try_iter() {
                match m {
                    Msg::Made(t, b, p) => {
                        said.push(format!("{t} | {b}"));
                        made = p.or(made);
                    }
                    Msg::Failed(t, b) => said.push(format!("{t} | {b}")),
                    Msg::Fetch(e, ..) => said.push(format!("needs {e:?}")),
                    _ => {}
                }
            }
            let new = fs::read_dir(&d).unwrap().count() - before;
            assert_eq!(new, made.iter().len(), "{what:?} {files:?}: {said:?}");
            eprintln!("{what:?} {}: {}", named(files), said.join(" // "));
            (made, said.join(" "))
        };
        let good: Vec<String> = pdfs.iter().filter(|f| !["clave", "falso", "restringido", "permisos"].iter().any(|o| name_of(f).starts_with(o))).cloned().collect();
        for f in &pdfs {
            for what in [Do::Compress, Do::Clean, Do::Convert("png"), Do::Convert("jpg"), Do::Convert("pptx")] {
                let (made, said) = go(what, std::slice::from_ref(f));
                assert!(made.is_some() == good.contains(f) || said.contains("any smaller") || f.contains("cortado"), "{said}");
            }
        }
        // By their names, whatever the order they come in.
        let (made, _) = go(Do::Join, &good.iter().rev().cloned().collect::<Vec<_>>());
        assert!(made.unwrap().starts_with(good[0].trim_end_matches(".pdf")));
        for bad in pdfs.iter().filter(|f| !good.contains(f)) {
            let (made, said) = go(Do::Join, &[good[0].clone(), bad.clone()]);
            assert!(made.is_none() && said.contains(&name_of(bad)), "{said}");
        }
        for f in &photos {
            assert!(go(Do::Convert("pdf"), std::slice::from_ref(f)).0.is_some());
        }
        let to = go(Do::Convert("pdf"), &photos).0.unwrap();
        go(Do::Compress, &[to.clone()]);
        let broken = d.join("rota.jpg").to_str().unwrap().to_string();
        fs::write(&broken, "nothing of the kind").unwrap();
        assert!(go(Do::Convert("pdf"), &[photos[0].clone(), broken]).1.contains("rota.jpg"));
        if let Ok(keep) = std::env::var("VITRAL_KEEP") {
            fs::copy(to, Path::new(&keep).join("fotos-vitral.pdf")).unwrap();
        }
        let _ = fs::remove_dir_all(d);
    }
    /// It must not stay behind, whatever happens to it. Start another Word or Excel before: that one has to survive.
    #[test]
    #[ignore = "starts Word and Excel"]
    fn office_never_stays_behind() {
        let docs = PathBuf::from(std::env::var("VITRAL_DOCS").unwrap().replace('/', "\\"));
        let d = folder("office");
        for (app, from, exe) in [(office::App::Word, "compleja.docx", "WINWORD.EXE"), (office::App::Excel, "libro.xlsx", "EXCEL.EXE")] {
            let running = || {
                let o = Command::new("tasklist").creation_flags(CREATE_NO_WINDOW.0).args(["/fi", &format!("imagename eq {exe}"), "/nh", "/fo", "csv"]).output().unwrap();
                String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.contains(exe)).map(|l| l.split(',').nth(1).unwrap().to_string()).collect::<Vec<_>>()
            };
            let (before, to) = (running(), d.join("x.pdf"));
            let from = docs.join(from);
            let (from, to) = (from.to_str().unwrap(), to.to_str().unwrap());
            // It works, and is gone when it is done.
            office::convert(app, from, to, LIMIT).unwrap();
            assert!(size(to) > 0);
            assert_eq!(running(), before, "{app:?} after its work");
            fs::remove_file(to).unwrap();
            // It takes longer than it may.
            assert_eq!(office::convert(app, from, to, Duration::from_millis(1)), Err(office::Trouble::Slow));
            std::thread::sleep(Duration::from_secs(2));
            assert_eq!(running(), before, "{app:?} after it was stopped");
            // And the next one is not harmed by that.
            let _ = fs::remove_file(to);
            office::convert(app, from, to, LIMIT).unwrap();
            assert!(office::convert(app, "C:\\nobody\\x.docx", to, LIMIT).is_err());
            assert_eq!(running(), before, "{app:?} after all");
            eprintln!("{app:?}: {} others stayed", before.len());
            fs::remove_file(to).unwrap();
        }
        let _ = fs::remove_dir_all(d);
    }
}

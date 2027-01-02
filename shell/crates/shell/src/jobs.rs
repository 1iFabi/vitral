//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use vitral_core::agents::Agent;
use vitral_core::color::Color;
use vitral_core::date::{self, Date};
use vitral_core::feeds::{self, Town, Weather};
use vitral_core::i18n::tr;
use vitral_core::ics::{self, Event};
use vitral_core::removal::Remove;
use vitral_core::stash::{is_shot, Picture, StashKind};
use vitral_core::usage::{self, Plan};
use vitral_platform as os;
use vitral_platform::image::Pixels;
use vitral_platform::util::{data_dir, hwnd, thread, to_local};
use vitral_platform::Post;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(os::keys::Key),
    /// From the panes of stained glass with this number.
    Glass(u32, crate::stained::Answer),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    /// The right button on the empty desktop.
    Desktop(os::desktop::Event),
    Peek(os::peek::Event),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    /// Something that was started elsewhere went wrong: what the notice says.
    Failed(String, String),
    /// What the wheel for files has to tell, and the file a click shows.
    Made(String, String, Option<String>),
    /// How far the one with this title is, or that it is over.
    Doing(String, Option<String>),
    /// These have to be downloaded for what was to be done with the files.
    Fetch(Vec<vitral_core::wheel::Engine>, vitral_core::wheel::Do, Vec<String>),
    /// Those that are there now.
    Engines(Vec<vitral_core::wheel::Engine>),
    Apps(Vec<os::apps::App>),
    Controls(Vec<(String, String)>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<vitral_core::tasks::Shortcut>),
    Name(String, String),
    Files(String, Vec<os::files::Hit>),
    Weather(Option<Weather>),
    /// The words of a song, none if nobody has them.
    Lyrics(String, Vec<vitral_core::lyrics::Line>),
    Towns(Vec<Town>),
    Events(Vec<Event>),
    Github(Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Color, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    /// What is new in a folder.
    Folder(os::apps::Folder, Vec<(String, String)>),
    Spotify(os::spotify::Event),
    Discord(os::discord::Event),
    Share(os::share::Event),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
    /// The words in a piece of the screen.
    Read(crate::read::Found),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key);
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx)
    }
    pub fn load(&self, key: String) {
        let _ = self.0.send(key);
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let link = link.clone();
    thread("clipboard", move || {
        let mut sequence = 0;
        while rx.recv().is_ok() {
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let c = os::clipboard::read_changed(0, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    // Ours come from a process of its own.
    let shot = is_shot(from, os::keys::since_snip()) || std::env::current_exe().is_ok_and(|e| e.to_string_lossy().eq_ignore_ascii_case(from));
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => vitral_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

/// Measures the computer when asked, and lists the programs that take the most of one thing.
pub fn stats(link: &Link) -> Sender<Option<os::stats::By>> {
    let (tx, rx) = channel::<Option<os::stats::By>>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut top) = rx.recv() {
            while let Ok(t) = rx.try_recv() {
                top = t;
            }
            let now = s.sample();
            link.send(Msg::Stats(now, top.map(|m| s.top(6, m))));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Steam puts shortcuts of its own into the Start menu.
            if !v.iter().any(|a| a.name == g.name) {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| vitral_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
            link.send(Msg::Controls(os::apps::controls()));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn folder(link: &Link, f: os::apps::Folder) {
    let link = link.clone();
    thread("folder", move || link.send(Msg::Folder(f, f.newest(8))));
}
/// Give a program an order it answers with JSON, as if from no terminal of Orca's.
fn order(cli: &std::path::Path, args: &[&std::ffi::OsStr]) -> Result<serde_json::Value, String> {
    let out = Command::new(cli).args(args).env_remove("ORCA_ENVIRONMENT").env_remove("ORCA_PAIRING_CODE").stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().map_err(|e| e.to_string())?;
    answered(&out.stdout)
}
fn answered(out: &[u8]) -> Result<serde_json::Value, String> {
    let v: serde_json::Value = serde_json::from_slice(out).map_err(|e| e.to_string())?;
    if v["ok"] == true { Ok(v) } else { Err(v["error"]["message"].as_str().unwrap_or_default().into()) }
}
/// Show a folder in Orca, which learns of it if need be and starts if it is not open.
pub fn in_orca(link: &Link, exe: PathBuf, dir: PathBuf, git: bool, new: bool) {
    let link = link.clone();
    thread("orca", move || {
        let cli = os::desktop::orca_cli(&exe);
        let mut at = std::ffi::OsString::from("path:");
        at.push(&dir);
        // A workspace of the same name gets a number from Orca. The root of a disk has no name.
        let name = dir.file_name().unwrap_or("workspace".as_ref());
        let s = |t: &'static str| t.as_ref();
        let done = order(&cli, &[s("open"), s("--json")])
            .and_then(|_| order(&cli, &[s("repo"), s("add"), s("--path"), dir.as_ref(), s("--kind"), s(if git { "git" } else { "folder" }), s("--json")]))
            .and_then(|_| if new { order(&cli, &[s("worktree"), s("create"), s("--repo"), &at, s("--name"), name, s("--no-parent"), s("--activate"), s("--json")]) } else { order(&cli, &[s("worktree"), s("activate"), s("--worktree"), &at, s("--json")]) });
        if let Err(e) = done {
            link.send(Msg::Failed(tr("That did not work").into(), e));
        }
    });
}
/// Show a folder in T3 Code, which has to be open for that.
pub fn in_t3(link: &Link, cli: PathBuf, dir: PathBuf) {
    let link = link.clone();
    thread("t3", move || {
        let done = Command::new(cli).arg("app").arg(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).status();
        if !done.is_ok_and(|s| s.success()) {
            link.send(Msg::Failed(tr("That did not work").into(), tr("Open T3 Code first, then try again").into()));
        }
    });
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
/// Asks Arke when it is there, which knows all names already. `None` when it does not answer.
fn asked(arke: &str, query: &str) -> Option<Vec<os::files::Hit>> {
    let ask = serde_json::json!({ "v": 1, "cmd": "search", "query": query, "limit": 8 }).to_string();
    let out = Command::new(arke).args(["--api", &ask]).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    crate::search::from_arke(&String::from_utf8_lossy(&out.stdout))
}
/// What it finds, asked in more than one way if need be and as long as somebody still wants to know.
pub fn from_arke(arke: &str, query: &str, wanted: impl Fn() -> bool) -> Option<Vec<os::files::Hit>> {
    let mut hits = asked(arke, query)?;
    for other in crate::search::other_ways(query) {
        if !hits.is_empty() || !wanted() {
            break;
        }
        hits = asked(arke, &other)?;
    }
    Some(hits)
}
pub fn files(link: &Link, query: String, arke: Option<String>) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        let hits = arke.and_then(|a| from_arke(&a, &query, || QUERY.load(SeqCst) == turn)).unwrap_or_else(|| {
            // Closed, or its search is switched off: from now on Vitral looks by itself.
            os::files::keep(true);
            os::files::search(&query, 8)
        });
        // Something else may have been typed in the meantime.
        if QUERY.load(SeqCst) == turn {
            link.send(Msg::Files(query, hits));
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let link = link.clone();
    thread("weather", move || link.send(Msg::Weather(os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
/// Sends the artist, the title and the length to lrclib.net. Without a network nothing comes back.
pub fn lyrics(link: &Link, song: String, t: &os::media::Track) {
    use vitral_core::lyrics;
    let (link, artist, title, seconds) = (link.clone(), t.artist.clone(), t.title.clone(), t.duration);
    thread("lyrics", move || {
        // Not to be there is an answer too.
        let ask = |url: &str| os::web::get(url).or_else(|e| if os::web::missing(&e) { Ok(String::new()) } else { Err(e) });
        let mut found = ask(&lyrics::exact(&artist, &title, seconds)).map(|j| lyrics::read(&j, seconds));
        if found.as_ref().is_ok_and(|l| l.is_empty()) {
            found = ask(&lyrics::similar(&artist, &title)).map(|j| lyrics::read(&j, seconds));
        }
        if let Ok(lines) = found {
            link.send(Msg::Lyrics(song, lines));
        }
    });
}
pub fn towns(link: &Link, name: &str) {
    let lang = if vitral_core::i18n::french() {
        "fr"
    } else if vitral_core::i18n::spanish() {
        "es"
    } else {
        "en"
    };
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", vitral_core::search::encode(name));
    let link = link.clone();
    thread("towns", move || link.send(Msg::Towns(os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let text = match os::web::get(u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = vitral_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(all));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let link = link.clone();
    thread("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(feeds::contributions(&t)));
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// The same for Orca.
    pub orca: Option<usize>,
    /// Whether `agy` (Antigravity CLI) was found when Gemini is turned on.
    pub gemini: Option<bool>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// The accounts in Orca, from the file it keeps on this PC.
fn orca() -> Option<Vec<Plan>> {
    let f = PathBuf::from(std::env::var_os("APPDATA")?).join(r"orca\orca-usage-readings.json");
    usage::orca(&std::fs::read_to_string(f).ok()?, os::util::now())
}
/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| vitral_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &vitral_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let mut all: Vec<Plan> = std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)).into_iter().collect();
        if cfg.codex {
            all.extend(codex());
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let orca = orca();
        let mut found = Found { t3: files.map(|_| t3.len()), orca: orca.as_ref().map(Vec::len), gemini: None, own: vec![] };
        if cfg.gemini {
            let (installed, plan) = gemini();
            found.gemini = Some(installed);
            all.extend(plan);
        }
        if cfg.t3 {
            all.extend(t3);
        }
        if cfg.orca {
            all.extend(orca.into_iter().flatten());
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            "gemini" => 2,
            _ => 3 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
/// Where `agy.exe` (Antigravity CLI) is installed, if anywhere on this PC.
fn gemini_cli() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join("agy.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"agy\bin\agy.exe");
    local.is_file().then_some(local)
}
/// Runs a command with a hard timeout, killing it if it does not finish in time.
fn run_with_timeout(cli: &std::path::Path, args: &[&str], limit: Duration) -> Option<String> {
    use std::io::Read;
    let mut child = Command::new(cli)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).ok().map(|_| String::from_utf8_lossy(&buf).into_owned())
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    status.success().then(|| reader.join().ok().flatten()).flatten()
}
/// Checks whether `agy` is installed and reads its quota usage via `agy usage --json`,
/// stopping it after 10 seconds and reusing the result for 5 minutes.
fn gemini() -> (bool, Option<Plan>) {
    let Some(cli) = gemini_cli() else { return (false, None) };
    static KEPT: Mutex<Option<(Instant, Option<Plan>)>> = Mutex::new(None);
    let kept = KEPT.lock().unwrap();
    if let Some((at, plan)) = kept.as_ref() {
        if at.elapsed().as_secs() < 300 {
            return (true, plan.clone());
        }
    }
    drop(kept);
    let plan = run_with_timeout(&cli, &["usage", "--json"], Duration::from_secs(10)).and_then(|out| usage::gemini(&out, os::util::now()));
    *KEPT.lock().unwrap() = Some((Instant::now(), plan.clone()));
    (true, plan)
}
fn codex() -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".codex\sessions");
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(5).find_map(|(at, f)| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        usage::codex(&String::from_utf8_lossy(&b), *at)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height. `told`: Windows was just given one, so
/// what is to be seen is still the one before.
/// The colour that Vitral takes from a wallpaper.
pub fn accent(p: &os::image::Pixels) -> vitral_core::color::Color {
    use vitral_core::color::{self, rgb};
    let rgba = p.rgba();
    // Bright and without a colour is white; dark and without one gets Vitral's own.
    let light = rgba.iter().map(|v| *v as u64).sum::<u64>() / rgba.len().max(1) as u64;
    color::accent(&rgba).unwrap_or(rgb(if light > 140 { 0xe6e6ea } else { 0x7aa2f7 }))
}
pub fn wallpaper(link: &Link, main: (i32, i32, i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>, told: bool) {
    let link = link.clone();
    thread("wallpaper", move || {
        let given = |(x, y, w, h): (i32, i32, i32, i32), a, b| os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), a, b);
        let look = |at: (i32, i32, i32, i32), a, b| match os::wallpaper::seen(at.0, at.1, at.2, at.3, false) {
            Ok(p) if !told => p.shrink(a, b),
            _ => given(at, a, b),
        };
        let small = look(main, 320, 180);
        let accent = accent(&small);
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = look((x, y, w, h), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

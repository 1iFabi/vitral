//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg};
use crate::layout::Edge;
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Shown, Side, Sides, Slot};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev};
use vitral_compose::{Bitmap, Gfx};
use vitral_core::agents::{Agent, Phase};
use vitral_core::color::Color;
use vitral_core::config::{Agents, Chime, Config, Cut, Glass, Hide, Island, Lang, LiquidStyle, MotionSpeed, MotionStyle, Seat, ShowKeys, Theme};
use vitral_core::edit::TextBox;
use vitral_core::i18n::tr;
use vitral_core::release::{Memory, News, Version};
use vitral_core::stash::StashKind;
use vitral_core::store::{self, KeptTimer};
use vitral_core::tray_menu::{self, Foreground, MenuFocus};
use vitral_core::usage::{self, Turn};
use vitral_core::{rect, Rect};
use vitral_motion::{Motion, Speed, Style};
use vitral_platform as os;
use vitral_platform::{audio, keys, media, net, notify, power, taskbar, tray, util, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    Second,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    /// The panel a screenshot was asked from is gone.
    Shot,
    /// Is the pointer still on what the pill says?
    Hold,
    Windows,
    /// Is anything covering a screen?
    Look,
    /// Are the windows side by side where they were told to go?
    Tiles,
    Cover,
    /// Is what lies on the desktop still to be seen there?
    Desk,
    Tip,
    /// An island has been held down long enough to be moved.
    Loose,
    /// What was said about moving an island has been read.
    Hint,
    /// The keys of a shortcut have been seen long enough.
    Chord,
    /// The pointer left a preview.
    Unhover,
    /// It left a notice that was shown whole.
    RollUp,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    Reveal,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// Icons of what is being started hop again.
    Hop,
    Switcher,
    /// The film that is looked at goes on.
    Peek,
    /// Are the files for the wheel still being dragged?
    Wheel,
    /// Alt was not the beginning of Alt+Tab, so it calls the wheel.
    Alt,
    /// Its colour is on the way to another place.
    Turn,
    /// Something that is being dragged has rested on an app or a window.
    Spring,
    /// The pointer has rested on a line of a menu.
    Sub,
    /// Is the screen still shared in the call?
    Share,
    /// Did the keyboard come back from Discord?
    Lent,
    /// A game took the keyboard from start.
    Taken,
    Apps,
    Files,
    Towns,
    Rescan,
    Weather,
    /// Nobody uses the volume in the music on the desktop any more.
    Mixer,
    /// The song has been the same for a moment, so its words are worth asking for.
    Lyrics,
    /// The song is another, so other songs are to come.
    Queue,
    /// The next line.
    Line,
    /// The song has played long enough to be remembered.
    Heard,
    /// Time for the music to stop.
    Sleep,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    Restyle,
    Display,
    /// The screens are on and have stopped changing: is everything in its place?
    Settle,
    Trim,
    /// Nothing has been open for a while.
    Rest,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How often to see whether the screen is still shared: that can be ended in Discord too, or with the window.
const SHARED: u64 = 5000;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// Longer than it takes to build the bar anew and for it to come in, in milliseconds.
const SETTLE: u64 = 2000;
/// How long after something was put away what it needed is let go of. Opening things right after that was measured to
/// take no longer.
const REST: u64 = 15_000;
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
    pub heard: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub spotify: Sender<os::spotify::Cmd>,
    pub discord: os::discord::To,
    pub share: Sender<os::share::Cmd>,
    pub notes: Sender<notify::Cmd>,
    pub light: Sender<power::Cmd>,
    pub stats: Sender<Option<os::stats::By>>,
    pub clips: Sender<()>,
    pub loader: Loader,
    pub peek: Sender<os::peek::Cmd>,
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Opened to be installed.
    pub setup: bool,
    /// Just installed: show what to try.
    pub guide: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    /// When Windows was given another wallpaper here. Windows says so too, but too early to look.
    wall_told: Option<Instant>,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    pub grab: crate::input::Grab,
    pub focus_tray: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// What to share is being chosen, or may be ended, and Discord kept ready for it.
    choosing: bool,
    /// What the pointer rests on leads to this, from that line.
    pub further: Option<(What, Rect)>,
    /// The page the settings were left at.
    pub page: Page,
    /// They have the keyboard; and they are to have it once they are there.
    pub own_front: bool,
    pub fronting: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    /// How often start has asked a game for the keyboard again.
    asked: u8,
    active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// The screen where the pointer called the dock back.
    pub revealed: Option<isize>,
    pub game: bool,
    visible: bool,
    listening: bool,
    /// Discord has been told to answer.
    calls: bool,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    pub tray_click: Option<(usize, Instant)>,
    /// The last click on what lies on the desktop.
    pub tapped: Option<Instant>,
    /// When and where the left button went down last, in units of that screen.
    pub pressed: Option<(Instant, f32, f32)>,
    /// The song whose words are shown or asked for, and the words of those before.
    song: String,
    songs: HashMap<String, Vec<vitral_core::lyrics::Line>>,
    /// The line in the middle of the open words, and since when somebody reads elsewhere in them.
    pub sung: Option<usize>,
    pub strayed: Option<Instant>,
    /// What is playing, as long as it is.
    hearing: Option<(String, String)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<isize>,
    /// The groups of the switcher stay open to be arranged: whether Alt has been released since.
    pub kept: Option<bool>,
    /// The process that shows them as panes of glass, and how many there were; one that failed is not tried again.
    pub glass: Option<crate::stained::Glass>,
    pub glasses: u32,
    pub glass_failed: bool,
    /// The window that is seen through all others, and what stays over it.
    pub through: Option<(isize, isize)>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: vitral_core::stash::ShotOffers,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// How the wheel for files was called.
    pub called: crate::wheel::Called,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    /// The pins of Windows have been read once, so whatever comes after is new.
    pins_known: bool,
    /// What starting up needed was let go of once.
    rested: bool,
    /// The app or window under what is being dragged, which opens after a moment.
    pub dwell: Option<crate::input::Rest>,
    /// The pointer drags something that is not a window or an island: its shape is not ours to choose.
    pub carries: bool,
    /// What another program has brought over the bar and could be pinned.
    pub brought: Vec<String>,
    /// Whether the stash can take it.
    pub keeps: bool,
    quit: bool,
    /// Start again once this copy has ended.
    pub again: bool,
    pub tiles: crate::tiles::Tiles,
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

fn wave(c: Chime) -> &'static [u8] {
    match c {
        Chime::Bells => include_bytes!("../res/sounds/bells.wav"),
        Chime::Crystal => include_bytes!("../res/sounds/crystal.wav"),
        Chime::Marimba => include_bytes!("../res/sounds/marimba.wav"),
        Chime::Breath => include_bytes!("../res/sounds/breath.wav"),
        Chime::Tap => include_bytes!("../res/sounds/tap.wav"),
    }
}

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        let cfg = Config::load(&file("config.toml"));
        let look = util::system_look();
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        st.face = util::user_picture();
        st.todos = store::load(&file("todos.json"));
        st.own = store::load(&file("events.json"));
        st.stash = store::load(&file("stash.json"));
        st.screen = store::load(&file("screen.json"));
        st.heard = store::load(&file("heard.json"));
        st.battery = power::battery();
        st.saver = power::saver();
        st.claude_ready = crate::install::claude_ready();
        // Proposed to somebody who is new: otherwise it would be gone after the next restart. The installer asks.
        st.autostart = crate::install::autostart() || run.setup && !crate::install::is_there();
        st.setup = run.setup;
        st.engines = crate::wheel::here();
        st.arke = util::arke();
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: media::start(link.post(Msg::Track), link.post(Msg::Players)),
            net: net::start(link.post(Msg::Net)),
            spotify: os::spotify::start(file("spotify.bin"), link.post(Msg::Spotify)),
            discord: os::discord::start(file("discord.bin"), link.post(Msg::Discord))?,
            share: os::share::start(link.post(Msg::Share)),
            notes: notify::start(link.post(Msg::Notes)),
            light: power::brightness(link.post(Msg::Screens)),
            stats: jobs::stats(&link),
            clips: jobs::clips(&link),
            loader: Loader::new(&link),
            peek: os::peek::start(link.post(Msg::Peek)),
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            timers: vec![],
            unsaved: Unsaved::default(),
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            agents_at: None,
            hover: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            turned: 0,
            grab: crate::input::Grab::None,
            focus_tray: false,
            focus: None,
            focus_name: String::new(),
            soft: false,
            further: None,
            page: Page::General,
            own_front: false,
            fronting: false,
            before: 0,
            asked: 0,
            passing: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            revealed: None,
            game: false,
            visible: true,
            listening: false,
            calls: false,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            tray_click: None,
            tapped: None,
            pressed: None,
            song: String::new(),
            songs: HashMap::new(),
            sung: None,
            strayed: None,
            hearing: None,
            choosing: false,
            starting: vec![],
            switch_all: vec![],
            kept: None,
            glass: None,
            glasses: 0,
            glass_failed: false,
            through: None,
            pasting: None,
            flight: None,
            shots: Default::default(),
            sketch: None,
            called: Default::default(),
            taking: None,
            reveal: false,
            apps_at: None,
            apps_again: vec![],
            memory: store::load(&crate::update::memory_file()),
            pins_were: vec![],
            dwell: None,
            carries: false,
            brought: vec![],
            keeps: false,
            pins_known: false,
            rested: false,
            quit: false,
            again: false,
            tiles: Default::default(),
            wall_told: None,
        };
        a.tidy();
        if !run.trial && !run.hands_off {
            if !run.setup {
                util::thread("wallpaper keeper", || os::wallpaper::keep(|| crate::fan::tell(true)));
            }
        }
        a.look();
        a.windows();
        a.build()?;
        a.take_over();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        os::apps::watch_pins(a.link.post(Msg::Pins));
        a.refresh_apps();
        a.wallpaper(false);
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        a.arrived();
        // By then the apps, their icons and the names of the files have been read.
        a.after(Tick::Rest, REST);
        // The first pictures leave memory behind that nothing asks for again.
        a.after(Tick::Trim, 6000);
        if run.setup || !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        } else if run.guide && !run.hands_off {
            a.open(What::Welcome(crate::views::welcome::GUIDE), None, None);
        }
        os::files::keep(a.st.cfg.search.files && !run.setup && a.st.arke.is_none());
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            self.turn();
        }
        self.leave();
        if self.again {
            // Only now: a new copy does not wait long for this one to end.
            util::run(&std::env::current_exe().unwrap_or_default().to_string_lossy(), if self.run.trial { "--try" } else { "" }, false);
        }
    }
    /// Paint, wait until something happens, and deal with it.
    fn turn(&mut self) {
        let next = self.settle();
        // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
        // other way, however similar, leaves its changes lying around until something else happens.
        unsafe {
            let mut m = MSG::default();
            let due = next.is_some_and(|t| t <= Instant::now());
            if !due {
                let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                    self.quit = true;
                }
                // Without this the key that wakes us up types nothing.
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    self.quit = true;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        while let Some(e) = win::next() {
            self.event(e);
        }
        self.link.awake();
        while let Ok(m) = self.rx.try_recv() {
            self.message(m);
        }
        let now = Instant::now();
        let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
        for t in due {
            self.cancel(t);
            self.tick(t);
        }
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if self.dirty != 0 {
            self.peek_over();
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
            let shares = self.st.discord.share.on;
            let choosing = self.panel().is_some_and(|w| matches!(w, What::Share(_)) || *w == What::Widget(Island::Discord) && shares);
            if std::mem::replace(&mut self.choosing, choosing) != choosing {
                let _ = self.to.share.send(os::share::Cmd::Ready(choosing));
            }
        }
        self.see_through();
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(&self.st, now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    fn refresh(&mut self, dirty: u32) {
        let mut failed = false;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            self.restyle();
            for s in &mut self.screens {
                let _ = s.refresh(&self.st, self.motion, &self.shown, topic::ALL);
            }
        }
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if std::mem::take(&mut self.fronting) {
            if let Some(h) = self.screens.iter().find_map(|s| s.own()) {
                win::focus(h);
            }
        }
        self.sing_along();
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                self.to.loader.load(k);
            }
        }
        self.check_focus();
        self.demand();
        crate::uia::publish(self);
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        let bar = self.visible && !self.game && self.screens.iter().any(|s| s.side.here());
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            Some(What::Graphics) => Some(Island::Cpu),
            _ => None,
        };
        // Not only while it is in sight: Discord takes back what it was told, being silent too, when we hang up.
        let call = self.st.cfg.bar.order.contains(&Island::Discord);
        if call != self.calls {
            self.calls = call;
            self.to.discord.send(os::discord::Cmd::Want(call));
        }
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        let stats = widget.is_some_and(|i| measured(&i)) || bar && self.st.cfg.bar.order.iter().any(measured);
        if stats && !self.waiting(Tick::Stats) {
            // Real numbers as soon as possible: the processor's load needs two looks.
            self.after(
                Tick::Stats,
                if self.st.cpu.len() < 2 {
                    250
                } else if widget.is_some() {
                    1000
                } else {
                    2000
                },
            );
        } else if !stats {
            self.cancel(Tick::Stats);
        }
        // The second hand: a running timer, or a song that is being looked at.
        let sings = self.visible && !self.game && self.screens.iter().any(|s| s.sings());
        let song = self.song_in_view() || sings;
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        if let Some(left) = running {
            let ms = left.subsec_millis() as u64 + 2;
            self.after(Tick::Second, if ms > 990 || left.is_zero() { 1 } else { ms });
        } else if song && playing {
            self.after(Tick::Second, 1000);
        }
        if let Some(t) = self.st.track.as_ref().filter(|t| t.playing && (sings || self.visible && !self.game && self.st.cfg.widgets.island || self.panel() == Some(&What::Players))) {
            let now = t.now() + crate::views::music::EARLY;
            if let Some(s) = vitral_core::lyrics::next(&self.st.lyrics, now, t.duration) {
                self.later(Tick::Line, (s * 1000.0) as u64 + 5);
            }
        }
        self.hold_notice();
        // When does what the pill shows run out?
        let now = Instant::now();
        let ends = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.st.code.as_ref().map(|c| c.until), self.st.shot.map(|s| s.until)];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let dance = self.visible && !self.game && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        if dance != self.listening {
            self.listening = dance;
            if dance {
                audio::listen(self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                for s in &self.screens {
                    s.levels(&[0.0; 5], Duration::from_millis(250));
                }
            }
        }
    }

    /// What the pill says does not go while the pointer is on it, and has all of its time once that leaves.
    pub fn hold_notice(&mut self) {
        let on_it = match self.hover {
            Some((_, Slot::Bar(Island::Pill), _)) => true,
            Some((_, Slot::Pop, _)) => matches!(self.panel(), Some(What::Code)),
            _ => false,
        };
        if on_it && self.st.hold(Instant::now()) {
            self.later(Tick::Hold, 200);
        }
    }
    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Minute => {
                self.st.now = util::local_now();
                if self.st.cfg.alerts.quiet_is_over(self.st.now) {
                    self.set(|c| c.alerts.hush(false, 0));
                }
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                self.dirty |= topic::TIMER | if self.song_in_view() { topic::MEDIA } else { topic::SONG };
            }
            Tick::Wheel => self.wheel_tick(),
            Tick::Alt => self.wheel_alt(),
            Tick::Spring => self.spring(),
            Tick::Turn => self.wheel_turn(),
            Tick::Line => self.dirty |= topic::SONG | topic::PILL,
            Tick::Mixer if matches!(self.grab, crate::input::Grab::Slide(Slide::Volume, ..)) => self.keep_mixer(),
            Tick::Mixer => {
                self.st.mixer = false;
                self.dirty |= topic::SOUND;
            }
            Tick::Heard => {
                if let Some(t) = self.st.track.as_ref().filter(|_| self.st.cfg.widgets.heard && self.hearing.is_some()) {
                    let song = vitral_core::heard::Song { title: t.title.clone(), artist: t.artist.clone(), app: t.app.clone(), at: util::now() };
                    vitral_core::heard::add(&mut self.st.heard, song);
                    self.unsaved.heard = true;
                    self.after(Tick::Save, 5000);
                    self.dirty |= topic::SONG;
                }
            }
            // The song it was waiting for ended long ago, and nothing came after it.
            Tick::Sleep if matches!(self.st.sleep, Some(Sleep::Song(_))) => {
                self.st.sleep = None;
                self.dirty |= topic::SONG;
            }
            Tick::Sleep => self.hush(),
            Tick::Queue => self.ask_queue(),
            Tick::Lyrics => {
                if let Some(t) = self.st.track.as_ref().filter(|_| !self.song.is_empty()) {
                    jobs::lyrics(&self.link, self.song.clone(), t);
                }
            }
            Tick::Stats => {
                let top = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(Island::Memory)) => Some(os::stats::By::Memory),
                    Some(What::Widget(Island::Cpu)) => Some(os::stats::By::Cpu),
                    Some(What::Graphics) => Some(os::stats::By::Gpu),
                    _ => None,
                };
                let _ = self.to.stats.send(top);
            }
            Tick::Pill => {
                let now = Instant::now();
                self.st.told(|t| t.until <= now);
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Hold => self.hold_notice(),
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Tiles => self.tile(),
            Tick::Look => {
                self.look_around();
                self.show_news();
                self.after(Tick::Look, 2000);
            }
            Tick::Cover => taskbar::cover(),
            Tick::Desk => self.look_around(),
            Tick::Tip => self.show_tip(),
            Tick::Loose => self.loosen(),
            Tick::Hint => self.hide_tip(),
            Tick::Chord => {
                let c = &mut self.st.chord;
                if !c.held() {
                    *c = Default::default();
                } else if !os::chord::armed() {
                    // A program run as administrator or the lock screen got the release.
                    c.let_go();
                }
                self.chord(self.st.chord);
            }
            Tick::RollUp => {
                self.st.unrolled = None;
                self.dirty |= topic::PILL;
            }
            Tick::Unhover => {
                if self.soft {
                    self.close(false);
                }
            }
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side.low != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Hop => self.hop(),
            Tick::Switcher => self.open_switcher(),
            Tick::Peek => self.peek_on(),
            Tick::Sub => match self.further.take() {
                Some((what, line)) => self.open_sub(what, line),
                None => self.close_sub(),
            },
            Tick::Taken => {
                let front = wins::foreground();
                if self.panel() == Some(&What::Start) && !self.screens.iter().any(|s| s.input == front) {
                    match self.shown.panel.as_ref().and_then(|p| self.screen(p.monitor)).map(|s| s.input).filter(|_| front == self.before) {
                        Some(h) => win::focus(h),
                        None => self.close(false),
                    }
                }
            }
            Tick::Lent => {
                let front = wins::foreground();
                let theirs = matches!(self.panel(), Some(What::Share(_) | What::Widget(Island::Discord)));
                if theirs && !self.soft && !self.screens.iter().any(|s| s.input == front) {
                    self.close(false);
                }
            }
            Tick::Share => {
                if self.st.discord.share.on {
                    let _ = self.to.share.send(os::share::Cmd::Look);
                    self.after(Tick::Share, SHARED);
                }
            }
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q, self.st.arke.clone());
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                }
            }
            Tick::Rescan => {
                if matches!(self.panel(), Some(What::Quick(q)) if matches!(q.piece(), Some(Bead::Net | Bead::Wifi | Bead::Bluetooth))) {
                    let _ = self.to.net.send(net::Cmd::Scan);
                    self.after(Tick::Rescan, 10_000);
                }
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.cfg.bar.order.contains(&Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off => {
                let now = vitral_platform::agents::root().and_then(|r| vitral_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    jobs::agents(&self.link);
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if self.st.cfg.general.updates && !self.st.update.busy() {
                    crate::update::look(&self.link);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save(),
            Tick::Restyle => self.restyle(),
            Tick::Display => self.rebuild(),
            Tick::Settle => {
                self.screens.iter().for_each(|s| s.steady());
                self.restyle();
            }
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::Rest if self.shown.panel.is_some() || self.shown.window.is_some() => self.after(Tick::Rest, REST),
            Tick::Rest => {
                util::rest();
                // Once more: on a PC that is still starting itself, reading all that takes longer.
                if !std::mem::replace(&mut self.rested, true) {
                    self.after(Tick::Rest, 45_000);
                }
            }
            Tick::TrayClick => self.tray_click = None,
            Tick::Shot => self.snap(crate::read::Ask::Shot),
            Tick::TrayMenu => self.tray_foreground(true),
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Close(h) => {
                if self.screens.iter().any(|s| s.own() == Some(h)) {
                    self.leave_window();
                }
            }
            Ev::Folded(h) => {
                if self.screens.iter().any(|s| s.own() == Some(h)) {
                    self.windows();
                    self.look_around();
                }
            }
            Ev::Active(h, on) if self.screens.iter().any(|s| s.own() == Some(h)) => {
                self.own_front = on;
                if !on && self.shown.panel.is_none() {
                    self.set_field(None);
                    self.show_focus(None);
                }
            }
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // Discord takes the keyboard for a moment when it is made ready.
                if !on && matches!(self.panel(), Some(What::Share(_) | What::Widget(Island::Discord))) {
                    self.close_menu();
                    self.later(Tick::Lent, 150);
                    return;
                }
                // Some games take the keyboard back by themselves. Nobody clicked there, so start asks for it again, but
                // not for ever: a game that insists gets it.
                if !on && self.panel() == Some(&What::Start) && self.asked < 3 && wins::fullscreen(self.before).is_some() && !keys::clicking() {
                    self.asked += 1;
                    self.later(Tick::Taken, 30);
                    return;
                }
                // Clicking anywhere else closes what is open.
                if !on && !self.soft && self.shown.panel.is_some() && (self.kept.is_some() || !self.panel().is_some_and(in_the_middle)) {
                    self.close(false);
                } else if !on {
                    self.close_menu();
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if self.st.cfg.feeds.clipboard {
                    let _ = self.to.clips.send(());
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 && self.wall_told.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                    self.wallpaper(false);
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.wallpaper(false);
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => {
                self.after(Tick::Display, 400);
                self.later(Tick::Settle, SETTLE);
            }
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.later(Tick::Settle, SETTLE);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            Ev::Visible(on) => {
                self.screen_time();
                if on && !self.visible {
                    self.after(Tick::Display, 400);
                    self.later(Tick::Settle, SETTLE);
                }
                self.visible = on;
                self.dirty |= topic::CLOCK;
            }
            Ev::Power => self.power(),
            // Doing it all over would move the work area again, and animated wallpapers start anew each time.
            Ev::Explorer if !taskbar::replaced() => taskbar::cover(),
            Ev::Explorer => {
                // A new taskbar knows nothing about the old one, nor about our strips.
                if !self.run.trial {
                    taskbar::cover_again();
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.after(Tick::Cover, 1500);
            }
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::Call(Call::Quit) => {
                crate::install::step_aside();
                self.quit();
            }
            Ev::Call(Call::Wall) => {
                self.wall_told = Some(Instant::now());
                self.wallpaper(true);
            }
            Ev::Call(Call::Look) => self.wallpaper(false),
            Ev::Call(Call::Peek) => self.peek_key(!keys::PEEKING.load(Relaxed)),
            Ev::Colour(c) => {
                self.wall_told = Some(Instant::now());
                self.st.accent = vitral_core::color::rgb(c);
                self.look();
                self.restyle();
            }
            Ev::Call(Call::Show) => self.open(What::Settings(self.page), None, None),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Carried(files) => self.wheel_files(files),
            Ev::Bring(v, keeps) => (self.brought, self.keeps) = (v.iter().map(|s| self.st.pin_of(s)).collect(), keeps),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            for s in &self.screens {
                // A tray app's own popup must be free to appear over Quick settings.
                if !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                    s.raise();
                }
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        for s in self.screens.iter_mut().filter(|s| s.side.shows(Island::Apps)) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        self.on_the_desktop();
        // The desktop comes forward a little after it has the keyboard.
        if wins::is_desktop(h) {
            self.after(Tick::Desk, 120);
        }
        if self.screens.iter().any(|s| s.input == h || s.below(h)) || h == 0 {
            return;
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
    }

    /// The keyboard is with the desktop or the bar, and not with a program.
    fn desktop_in_front(&self) -> bool {
        let front = wins::foreground();
        let ours = |s: &Overlay| s.input == front || s.below(front);
        front == 0 || wins::is_desktop(front) || self.screens.iter().any(ours)
    }
    pub fn on_the_desktop(&mut self) {
        let desktop = self.desktop_in_front();
        for s in &mut self.screens {
            s.stay_on_the_desktop(desktop);
        }
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::Key(keys::Key::Held(c)) => self.chord(c),
            Msg::Key(k) => {
                self.key(k);
                self.tell_glass();
            }
            Msg::Glass(n, a) => self.glass_said(n, a),
            Msg::Players(players) => {
                let mut old = std::mem::take(&mut st.covers);
                for p in &players {
                    let Some(c) = &p.cover else { continue };
                    let known = old.remove(&p.key).filter(|o| std::sync::Arc::ptr_eq(&o.0, c));
                    st.covers.insert(p.key, known.unwrap_or_else(|| (c.clone(), Bitmap::new(c.w, c.h, c.bgra.clone()))));
                }
                st.players = players;
                self.dirty |= topic::PLAYERS;
            }
            Msg::Track(t) => {
                let new = t.as_ref().and_then(|t| t.cover.clone());
                match new {
                    Some(p) => {
                        if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                            st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone())));
                        }
                    }
                    None => st.cover = None,
                }
                let other = st.track.as_ref().map(|t| &t.title) != t.as_ref().map(|t| &t.title);
                st.track = t;
                self.dirty |= topic::MEDIA;
                if other {
                    self.after(Tick::Queue, 900);
                }
                self.sing();
                self.hear();
            }
            Msg::Lyrics(song, lines) => {
                if self.songs.len() > 60 {
                    self.songs.clear();
                }
                self.songs.insert(song, lines);
                self.sing();
            }
            Msg::Levels(v) => {
                st.levels = v;
                for s in self.screens.iter().filter(|s| s.has_wave()) {
                    s.levels(&v, Duration::ZERO);
                }
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    // With the keys left to Windows, it also shows the volume itself.
                    let told = s.others != st.sound.others && (s.volume, s.muted) != (st.sound.volume, st.sound.muted) && keys::VOLUME.load(Relaxed);
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                    if told {
                        self.volume_shown();
                    }
                }
            }
            Msg::Net(n) => {
                if st.net != n {
                    st.net = n;
                    self.dirty |= topic::NET;
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Dropped(h)) => {
                self.tile_dropped(h);
                // It may be on another screen now, which changes the list.
                self.after(Tick::Windows, 40);
            }
            Msg::Windows(wins::Change::Foreground) => {
                self.tray_foreground(false);
                self.after(Tick::Look, 60);
            }
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Desktop(e) => self.desktop(e),
            Msg::Peek(e) => self.peek(e),
            Msg::Stats(s, top) => {
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                st.gpu.push_back(s.gpu);
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.gpu.len() > 60 {
                    st.gpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                st.stats = s;
                if let Some(t) = top {
                    st.top = t;
                }
                self.dirty |= topic::STATS;
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again.
                if st.icons.borrow().len() > 500 {
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                self.dirty |= topic::ICONS;
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone: Vec<String> = st.apps.iter().map(|a| a.id.clone()).filter(|id| !v.iter().any(|a| a.id == *id)).collect();
                if !gone.is_empty() {
                    let mut icons = st.icons.borrow_mut();
                    for id in &gone {
                        icons.remove(id);
                    }
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::Controls(v) => {
                if st.controls != v {
                    st.controls = v;
                    self.refresh_search();
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Failed(title, e) => self.say(&title, &e),
            Msg::Made(title, body, file) => {
                self.say(&title, &body);
                if let (Some(t), Some(f)) = (&mut self.st.toast, file) {
                    t.to = To::File(f);
                }
            }
            Msg::Doing(title, body) => {
                let (until, mut seen) = (Instant::now() + st.cfg.alerts.time(""), false);
                match body {
                    // If it was put away it stays away.
                    Some(b) => {
                        for t in st.under.iter_mut().chain(&mut st.toast).filter(|t| t.note.title == title && t.note.aumid.is_empty()) {
                            (t.note.body, t.until, seen) = (b.clone(), until, true);
                        }
                    }
                    None => {
                        st.told(|t| t.note.title == title && t.note.aumid.is_empty());
                        seen = true;
                    }
                }
                if seen {
                    self.dirty |= topic::NOTES;
                }
            }
            Msg::Fetch(engines, what, files) => self.wheel_ask(engines, what, files),
            Msg::Engines(e) => {
                st.engines = e;
                self.dirty |= topic::VIEW;
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                if st.pins().contains(&id) {
                    let v = st.pins().iter().filter(|p| **p != id).cloned().collect();
                    self.set(|c| c.bar.pins = Some(v));
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            // Read while Windows was writing them: every one would count as new a moment later.
            Msg::Pins(v) if v.is_empty() && st.shortcuts.len() > 1 => {}
            Msg::Pins(v) => {
                // Somebody with an arrangement of their own can still pin things in the lists of Windows.
                let new: Vec<String> = v.iter().filter(|p| !st.shortcuts.iter().any(|s| s.id == p.id)).map(|p| p.id.clone()).collect();
                let known = std::mem::replace(&mut self.pins_known, true);
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                if let (true, Some(own)) = (known, &mut st.cfg.bar.pins) {
                    own.extend(new);
                    self.unsaved.config = true;
                    self.after(Tick::Save, 400);
                }
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() == q {
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().enumerate().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    st.pick(st.selected);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Weather(w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.keep_timer();
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.icons.borrow_mut().retain(|k, _| !k.starts_with(crate::icons::SCREEN));
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
            }
            Msg::Folder(f, v) => {
                if st.folder == Some(f) {
                    st.files = Some(v);
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::Spotify(e) => {
                use os::spotify::Event::*;
                self.dirty |= topic::SONG | topic::VIEW;
                match e {
                    Browser(url) => {
                        // Or the settings would be in front of the question.
                        self.close(false);
                        util::thread("open", move || {
                            util::open(&url);
                        });
                    }
                    Linked(r) => {
                        let asked = st.spotify.waiting;
                        st.spotify = Spotify { linked: r == Ok(true), trouble: r.err(), ..Default::default() };
                        // Once it works nobody needs the steps.
                        st.steps = st.steps.filter(|f| *f != Field::Spotify || !st.spotify.linked);
                        if asked {
                            match r {
                                Ok(_) => self.say(tr("Spotify is connected"), tr("The music panel shows what comes next")),
                                Err(t) => self.say(crate::views::settings::trouble(t), ""),
                            }
                        }
                        self.ask_queue();
                    }
                    Queue(Ok(v)) => (st.spotify.queue, st.spotify.trouble) = (Some(v), None),
                    Queue(Err(t)) => st.spotify.trouble = Some(t),
                }
            }
            Msg::Discord(e) => {
                use os::discord::Event::*;
                match e {
                    Linked(r) => {
                        let asked = std::mem::take(&mut st.discord.waiting);
                        (st.discord.linked, st.discord.trouble) = (r == Ok(true), r.err());
                        st.steps = st.steps.filter(|f| *f != Field::Discord || !st.discord.linked);
                        self.dirty |= topic::VIEW;
                        if asked {
                            match r {
                                Ok(_) => self.say(tr("Discord is connected"), tr("The island comes when you are in a call")),
                                Err(t) => self.say(crate::views::settings::discord_trouble(t), ""),
                            }
                        }
                    }
                    Call(c) => {
                        let over = c.is_none();
                        if st.discord.call.is_some() == over {
                            // It comes, or goes, and the others make room.
                            self.dirty |= topic::VIEW;
                            let _ = self.to.share.send(os::share::Cmd::Call(!over));
                            st.views = os::share::screens();
                        }
                        // While a slider is being dragged it knows better.
                        let held = if let crate::input::Grab::Slide(Slide::Person(id), ..) = &self.grab { Some(id.clone()) } else { None };
                        let was = std::mem::replace(&mut st.discord.call, c);
                        let find = |c: &vitral_core::discord::Call| c.people.iter().find(|p| Some(&p.id) == held.as_ref()).map(|p| p.volume);
                        if let (Some(v), Some(c)) = (was.as_ref().and_then(find), &mut st.discord.call) {
                            c.people.iter_mut().filter(|p| Some(&p.id) == held.as_ref()).for_each(|p| p.volume = v);
                        }
                        self.dirty |= topic::CALL;
                        if over {
                            self.st.discord.share = Sharing::default();
                        }
                        if over && matches!(self.panel(), Some(What::Widget(Island::Discord) | What::Share(_))) {
                            self.close(false);
                        }
                    }
                }
            }
            Msg::Share(e) => {
                use os::share::Event::*;
                let s = &mut st.discord.share;
                match e {
                    Put(true) => (s.on, s.what) = (true, s.next.take()),
                    Stopped(true) => *s = Sharing::default(),
                    // While something is on its way it is not what was seen before.
                    Live(..) if s.busy() => {}
                    Live(true, None) => s.on = true,
                    Live(true, Some(what)) => {
                        s.on = true;
                        if s.what.as_ref().map(|g| g.source) != Some(what) {
                            let goal = st.goal(what);
                            st.discord.share.what = goal;
                        }
                    }
                    Live(false, _) => *s = Sharing::default(),
                    Put(false) | Stopped(false) => {
                        (s.next, s.ends) = (None, false);
                        self.show(crate::views::widgets::DISCORD);
                        self.say(tr("Vitral could not do it in Discord"), tr("Discord is open now, so you can do it there"));
                    }
                }
                if self.st.discord.share.on && !self.waiting(Tick::Share) {
                    self.after(Tick::Share, SHARED);
                }
                self.dirty |= topic::CALL;
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
            Msg::Read(f) => self.words(f),
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        vitral_core::i18n::set_spanish(match cfg.general.language {
            Lang::Auto => sys.spanish,
            Lang::En | Lang::Fr => false,
            Lang::Es => true,
        });
        if cfg.general.language == Lang::Fr || (cfg.general.language == Lang::Auto && os::util::french_windows()) {
            vitral_core::i18n::set_french();
        }
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "windows" => sys.accent.map(|c| vitral_core::color::readable(vitral_core::color::rgb(c))),
            c => Color::parse(c),
        };
        let accent = accent.unwrap_or(self.st.accent);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !sys.animations,
        };
        self.gfx.shared.halo.set(dark && sys.transparency && cfg.look.glass == Glass::Liquid && cfg.look.liquid == LiquidStyle::Clear);
        let pal = cfg.look.palette(dark, accent);
        if std::mem::replace(&mut self.st.pal, pal) != pal && vitral_tasks::is_open() {
            self.dress_tasks();
        }
    }
    /// The Task Manager is a program of its own: it finds the colours and the typeface in a file.
    pub fn dress_tasks(&self) {
        vitral_tasks::wear(&file("tasks"), self.st.pal.dark, self.st.pal.accent, &self.st.cfg.look.font);
    }
    /// Without transparency in Windows there is nothing to blur.
    fn solid(&self) -> bool {
        !self.st.look.transparency || self.st.cfg.look.glass == Glass::Solid
    }
    fn wallpaper_glass(&self) -> bool {
        self.st.cfg.look.glass == Glass::Wallpaper || (self.st.cfg.look.glass == Glass::Live && !util::win11())
    }
    pub fn restyle(&mut self) {
        let solid = self.solid();
        let use_wall = self.wallpaper_glass();
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self, told: bool) {
        let v = if self.wallpaper_glass() { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0, 1920, 1080), |s| (s.m.x, s.m.y, s.m.w, s.m.h));
        jobs::wallpaper(&self.link, main, v, told);
    }

    fn monitors(&self) -> Vec<util::Monitor> {
        let mut all = util::monitors();
        if self.run.trial {
            // Beside the bars that are there already, not on top of them.
            for m in &mut all {
                let (top, bottom) = ((64.0 * m.scale) as i32, (96.0 * m.scale) as i32);
                (m.y, m.h) = (m.y + top, m.h - top - bottom);
            }
        }
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all,
            0 => all.into_iter().take(1).collect(),
            bits => all.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1).collect(),
        }
    }
    fn build(&mut self) -> Result<()> {
        self.screens.clear();
        let all = self.monitors();
        self.st.main = all.first().map_or(0, |m| m.id);
        self.st.views = os::share::screens();
        self.st.displays = all.iter().map(|m| (m.name.clone(), m.id)).collect();
        for m in all {
            self.screens.push(Overlay::new(&self.gfx, &self.st, &m)?);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.restyle();
        self.reserve();
        Ok(())
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            if self.gfx.recover() {
                self.restyle();
            }
            return;
        }
        self.start_over();
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    pub fn start_over(&mut self) {
        // The settings and the installer are windows: somebody is in the middle of something there.
        let keep = Shown { window: self.shown.window.take(), sheet: self.shown.sheet, full: self.shown.full, ..Shown::default() };
        self.fronting |= self.own_front;
        (self.shown, self.hover, self.pointer, self.focus, self.switch_cursor) = (keep, None, None, None, None);
        self.grab = crate::input::Grab::None;
        self.st.guests = None;
        self.gfx.recover();
        if self.build().is_ok() {
            // Its screen may be the one that went.
            let main = self.st.main;
            if let Some(w) = self.shown.window.as_mut().filter(|w| !self.screens.iter().any(|s| s.m.id == w.monitor)) {
                w.monitor = main;
            }
            if self.failed >= GIVE_BACK {
                self.take_over();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.wallpaper(false);
        self.look_around();
    }

    /// What goes to the pill, a screenshot too, Windows need not show in its corner as well.
    fn hide_banners(&self) {
        if !self.run.trial && !self.run.hands_off {
            let (a, shots) = (&self.st.cfg.alerts, self.offers_shots());
            let told = a.in_pill && a.once && !self.st.notes_denied;
            notify::hide_banners(|id| shots && id.starts_with(notify::SNIPPING) || told && !a.muted.iter().any(|m| m == id));
        }
    }
    /// Show the keys of a shortcut. Not a reason to paint anything else, so it does not go through `dirty`.
    fn chord(&mut self, c: os::chord::Chord) {
        if !self.st.chord.held() && c.held() {
            // What the shortcut opens comes to the front, and does not change it.
            self.st.chord_desk = self.desktop_in_front();
        }
        self.st.chord = c;
        self.cancel(Tick::Chord);
        if c.keys().next().is_some() {
            self.after(Tick::Chord, if c.held() { 400 } else { 900 });
        }
        for s in &mut self.screens {
            if s.caps(&self.st, self.motion).is_err() {
                // The graphics device is gone; that is dealt with there.
                self.dirty |= topic::VIEW;
            }
            s.pour(&self.st);
        }
    }
    fn offers_shots(&self) -> bool {
        let c = &self.st.cfg;
        c.alerts.shots && c.feeds.clipboard && c.feeds.clipboard_pictures
    }
    /// Windows keeps quiet where a sound of ours is wanted.
    fn own_sounds(&self) {
        let sounds = &self.st.cfg.alerts.sounds;
        if !self.run.trial && !self.run.hands_off {
            notify::silence(&sounds.keys().map(|k| k.as_str()).collect::<Vec<_>>());
        }
        let _ = self.to.notes.send(notify::Cmd::Often(!sounds.is_empty()));
    }
    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        self.take_keys();
        self.hide_banners();
        self.own_sounds();
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        if on && g.replace_taskbar && !g.only {
            taskbar::replaced();
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
        }
        self.reserve();
    }
    pub fn take_keys(&self) {
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        let whole = on && g.win_key;
        let search = whole || on && g.only && g.search_key;
        keys::WIN.store(search, Relaxed);
        keys::SEARCH.store(search, Relaxed);
        keys::BAR.store(whole, Relaxed);
        // In a game the Windows key and Alt+Tab stay ours. If Windows got the first Tab, its switcher would end the game
        // for us, and the second Tab would open ours under it.
        let rest = on && !self.game;
        keys::ALT_TAB.store(on && g.alt_tab, Relaxed);
        keys::VOLUME.store(rest && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::set(g, |c| match c {
            Cut::Walls => on && g.fan,
            Cut::Tasks => (whole || on && g.only) && g.tasks,
            Cut::Clips => rest && clips,
            Cut::Quick | Cut::Tray | Cut::Home => whole,
            Cut::Pin => rest && g.pin,
            Cut::Read => rest && g.read,
            Cut::Snap => rest && g.snap,
        });
        if !g.pin {
            // Without its key nobody could put them back.
            os::pin::release();
        }
        keys::PEEK.store(rest && g.peek, Relaxed);
        keys::TILES.store(rest && g.tiles, Relaxed);
        // Also in a trial, unlike the others: nothing is taken from anybody.
        let wheel = g.wheel && !self.game && !self.run.hands_off;
        keys::WHEEL.store(wheel, Relaxed);
        let show = g.show_keys != ShowKeys::Off;
        keys::SHOW.store(rest && show, Relaxed);
        if on && (g.win_key || g.only || g.fan || g.alt_tab || g.tiles) || rest && (g.media_keys || clips || g.peek || g.pin || g.read || g.snap || show) || wheel || keys::TELL.load(Relaxed) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
        // Not in a game: every move of the mouse would come by here first.
        if rest && g.desktop_menu {
            use vitral_core::config::MenuOn;
            os::desktop::ON_DESKTOP.store(g.menu_on != MenuOn::Folders, Relaxed);
            os::desktop::IN_FOLDERS.store(g.menu_on != MenuOn::Desktop, Relaxed);
            os::desktop::start(self.link.post(Msg::Desktop));
        } else {
            os::desktop::stop();
        }
    }
    /// The right button on the empty desktop.
    fn desktop(&mut self, e: os::desktop::Event) {
        let Some((id, (x, y))) = self.screens.iter().find(|s| (s.m.x..s.m.x + s.m.w).contains(&e.at.0) && (s.m.y..s.m.y + s.m.h).contains(&e.at.1)).map(|s| (s.m.id, s.point(e.at.0 - s.m.x, e.at.1 - s.m.y))) else {
            // No bar of ours there, and no menu either.
            return os::desktop::send(os::desktop::Cmd::Windows);
        };
        // The desktop has not heard of this click, so nothing has closed by itself.
        self.close(false);
        self.st.desk = e.state;
        self.st.walls_back = os::wallpaper::can_go_back();
        self.open_menu(What::Menu(Menu::Desk(Desk::Main)), id, x, y);
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        // A window that is maximised or no longer moves the islands, too.
        wins::FOLLOW.store(true, Relaxed);
        let on = crate::layout::reserves(&self.st) && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(crate::layout::strip(&self.st, s.m.id).filter(|_| on));
        }
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        self.st.results = crate::search::refresh(&self.st, &q, &self.st.results);
        self.st.pick(self.st.selected);
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| vitral_core::tasks::mend(v, &st.shortcuts, &apps);
        let bar = st.cfg.bar.pins.as_deref().map(mend);
        st.taskbar_pins = mend(&st.taskbar_pins);
        self.set(|c| c.bar.pins = bar);
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        let mut list = self.lister.list();
        let own: Vec<isize> = self.screens.iter().filter_map(|s| s.own()).collect();
        let st = &mut self.st;
        // The settings and the installer are windows like any other. As a minimised one it is in nobody's way.
        st.sheet = list.iter().position(|w| own.contains(&w.hwnd)).map(|i| (i, wins::Win { minimized: true, ..list.remove(i) }));
        // On their way between two screens there are two of them.
        list.retain(|w| !own.contains(&w.hwnd));
        if let Some((i, w)) = &st.sheet {
            list.insert(*i, w.clone());
        }
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mut owner = HashMap::new();
        for w in &list {
            let own = vitral_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
            let app = || vitral_core::tasks::match_app(&w.aumid, &w.exe, &apps).map(|i| st.apps[i].id.clone());
            let id = own.or_else(app).unwrap_or_else(|| {
                // A pinned program that is not in the app list goes by its path.
                if !w.exe.is_empty() {
                    w.exe.clone()
                } else {
                    w.aumid.clone()
                }
            });
            owner.insert(w.hwnd, id);
        }
        let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let mut pins = st.pins().to_vec();
        if st.cfg.bar.pins.is_none() && self.pins_were != pins {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            vitral_core::tasks::pins_first(&mut st.order, &pins);
            self.pins_were.clone_from(&pins);
        }
        pins.extend(st.guests.iter().flatten().filter(|g| !st.pins().contains(g)).cloned());
        let tasks = vitral_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        st.attention.retain(|h| owner.contains_key(h));
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        self.activated();
        // The card of an app has nothing left to show. The pointer may rest on it, and would keep it there.
        if matches!(self.panel(), Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            self.close(false);
        }
        if self.kept.is_some() {
            let gone: Vec<isize> = self.st.switch.iter().filter(|h| self.st.win(**h).is_none()).copied().collect();
            gone.into_iter().for_each(|h| self.gone_from_switcher(h));
        }
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && !p.known.contains(&w.hwnd)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    /// Step aside on screens where something covers everything; let go of the keys during games.
    /// Something of ours was asked for over a game: be there again, until the game has the keyboard back.
    pub fn leave_game(&mut self) {
        if std::mem::take(&mut self.game) {
            self.take_keys();
            for s in &self.screens {
                s.vanish(false);
            }
            self.dirty |= topic::CLOCK;
        }
    }
    /// A game or a video that another window lies on, or something below it: it no longer decides about the screen.
    fn behind(&self, w: &wins::Win) -> bool {
        let mut hidden = false;
        for o in self.st.wins.iter().filter(|o| o.monitor == w.monitor && !o.minimized).skip(1) {
            hidden |= wins::fullscreen(o.hwnd).is_some();
            if o.hwnd == w.hwnd {
                return hidden;
            }
        }
        false
    }
    pub fn look_around(&mut self) {
        let front = wins::foreground();
        let mut covered: Vec<isize> = vec![];
        self.reached.clear();
        let full = self.shown.window.as_ref().filter(|p| self.shown.full && matches!(p.what, What::Settings(_))).map(|p| p.monitor);
        let full = full.filter(|m| self.screen(*m).and_then(|s| s.own()).is_some_and(|h| !win::minimised(h)));
        let g = &self.st.cfg.general;
        let tiled = |m| g.tiles && g.tiles_top && g.replace_taskbar && self.tiles.on(m, &self.st.wins);
        let low: Vec<isize> = self.screens.iter().map(|s| s.m.id).filter(|m| full == Some(*m) || tiled(*m)).collect();
        let wide: Vec<isize> = self.screens.iter().map(|s| s.m.id).filter(|m| low.contains(m) || self.st.wins.iter().any(|w| w.monitor == *m && !w.minimized && wins::maximised(w.hwnd) && !self.behind(w))).collect();
        if (&wide, &low) != (&self.st.wide, &self.st.kept_low) {
            (self.st.wide, self.st.kept_low) = (wide, low);
            self.dirty |= topic::VIEW;
        }
        let hides = self.st.sheet.as_ref().is_some_and(|(n, o)| self.st.wins.iter().take(*n).any(|w| w.monitor == o.monitor && !w.minimized && wins::maximised(w.hwnd)))
            || self.screens.iter().filter_map(|s| s.own()).any(win::minimised);
        if hides != self.st.sheet_covered {
            self.st.sheet_covered = hides;
            self.dirty |= topic::VIEW;
        }
        for s in &self.screens {
            let area = crate::layout::strip(&self.st, s.m.id).map(|t| s.area(t));
            let reaches = |w: &wins::Win| !w.minimized && area.is_some_and(|a| wins::reaches(w.hwnd, s.m.id, a)) && !self.behind(w);
            if self.st.cfg.general.replace_taskbar && self.st.cfg.bar.hide == Hide::Covered && (full == Some(s.m.id) || self.st.wins.iter().any(reaches)) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            // "Show desktop" leaves a game that cannot be minimised where it is, under the desktop.
            if [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id) && !wins::under_desktop(h)) {
                covered.push(s.m.id);
            }
        }
        // The game keeps the keyboard while the switcher is open over it.
        let game = self.st.cfg.games.step_aside && !covered.is_empty() && !keys::SWITCHING.load(Relaxed) && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe);
            wins::fullscreen(front).is_some() && known || wins::game_running()
        };
        if game != self.game {
            self.game = game;
            if game {
                self.close(false);
                self.take_keys();
            } else {
                self.take_over();
            }
            for s in &self.screens {
                s.vanish(game);
            }
            self.dirty |= topic::CLOCK;
        }
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = !covered.contains(&m) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None);
            if !near && !busy {
                self.revealed = None;
            } else {
                self.after(Tick::Look, 400);
            }
        }
        self.covered = covered;
        self.aside();
        self.on_the_desktop();
        self.tile();
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = self.covered.contains(&id);
            let edge = crate::layout::strip(&self.st, id).map(|s| s.0);
            self.screens[n].keep_off(full, edge);
            let s = &self.screens[n];
            let split = crate::layout::split(&self.st, id);
            // A window that reaches the dock is no matter of the islands at the top.
            let reached = self.reached.contains(&id);
            let away = |st: &State, e: Edge| full || crate::layout::hidden(st, id, e) || reached && !(split && e == Edge::Top);
            // It does not leave from under the pointer, except for something that is full screen.
            if !full && s.side.low == Side::Here && self.revealed.is_none() && away(&self.st, Edge::Bottom) && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Look, 400);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // A screenshot preview can float above the pill while the other islands stay hidden.
            let shot = panel.is_some() && matches!(self.panel(), Some(What::Shot));
            // Nor does the pill, while it is pointed at.
            let pointed = s.side.of(Island::Pill) == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            // What is open belongs to the edge it was opened from, and an island on the pointer may go to either.
            let from = self.shown.panel.as_ref().or(self.shown.menu.as_ref()).map(|p| p.from).filter(|r| *r != Rect::default());
            let held = self.shown.held.as_ref().is_some_and(|h| h.monitor == id);
            let mine = |e: Edge| !split || from.is_none_or(|r| crate::layout::edge_at(s.ctx, r.cy()) == e);
            let used = panel == Some(false) && !shot || panel.is_none() && menu;
            let middle = panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id);
            let news = pointed || shot || self.news(full);
            let side = Sides::new(&self.st, s.ctx, |e| {
                if e == Edge::Top && id == self.st.main && crate::layout::hidden(&self.st, id, e) {
                    // Nothing calls an island over that window, and the pill only comes out for a moment with its news.
                    return Side::of(Scene { away: true, news, middle: middle || panel.is_some() || menu, ..Default::default() });
                }
                let revealed = self.revealed == Some(id) && !(split && e == Edge::Top);
                Side::of(Scene { away: away(&self.st, e), revealed, used: used && mine(e) || held, middle, news })
            });
            if self.screens[n].stale(full || self.st.wide.contains(&id)) {
                self.dirty |= topic::SONG;
            }
            let s = &self.screens[n];
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now);
        st.volume_until.is_some_and(|t| t > now) || !full && (shot || st.toast.as_ref().is_some_and(|t| t.until > now) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.point(x - s.m.x, 0).0)
    }
    /// The pointer touches the edge that brings the dock back.
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.within(s, (6.0 * s.scale).max(4.0))
    }
    fn near(&self, s: &Overlay) -> bool {
        self.within(s, 80.0 * s.scale)
    }
    /// Beside the taskbar of Windows the lower edge is not ours.
    fn within(&self, s: &Overlay, far: f32) -> bool {
        let (x, y) = self.pointer();
        let ours = crate::layout::strip(&self.st, s.m.id).is_some_and(|s| s.0 == Edge::Bottom);
        ours && util::monitor_at(x, y) == s.m.id && ((s.m.y + s.m.h - y) as f32) <= far
    }

    fn power(&mut self) {
        let (b, saver) = (power::battery(), power::saver());
        power::saver_let_go(b.is_some_and(|b| b.plugged));
        if (b, saver) != (self.st.battery, self.st.saver) {
            (self.st.battery, self.st.saver) = (b, saver);
            self.dirty |= topic::POWER;
        }
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Panels.

    /// Whether the seconds of a song are being shown.
    fn song_in_view(&self) -> bool {
        matches!(self.panel(), Some(What::Home | What::Players))
    }
    /// The words that belong to what is playing now, if they are wanted.
    fn sing(&mut self) {
        let w = &self.st.cfg.widgets;
        let song = match &self.st.track {
            Some(t) if (w.music && w.lyrics || w.island || self.panel() == Some(&What::Players) && (w.lyrics || w.words)) && t.duration > 0.0 && !t.title.is_empty() && !t.artist.is_empty() && vitral_core::lyrics::sings(&t.app) => format!("{}\n{}", t.artist, t.title),
            _ => String::new(),
        };
        if song != self.song {
            // Skipping through songs asks for none of them.
            self.cancel(Tick::Lyrics);
            if !song.is_empty() && !self.songs.contains_key(&song) {
                self.after(Tick::Lyrics, 900);
            }
            self.song = song;
        }
        let lines = self.songs.get(&self.song).cloned().unwrap_or_default();
        let asking = !self.song.is_empty() && !self.songs.contains_key(&self.song);
        if lines != self.st.lyrics || asking != self.st.asking {
            self.st.lyrics = lines;
            self.st.asking = asking;
            self.sung = None;
            self.dirty |= topic::SONG | topic::PILL;
        }
    }
    /// Ask for the songs to come, if somebody is looking.
    pub fn ask_queue(&mut self) {
        if self.st.spotify.linked && self.panel() == Some(&What::Players) && self.st.song_tab == SongTab::Next && self.st.spotify_plays() {
            let _ = self.to.spotify.send(os::spotify::Cmd::Queue);
        }
    }
    /// Keep the line that is sung in the middle of the open words, unless somebody has just scrolled them.
    fn sing_along(&mut self) {
        if self.panel() != Some(&What::Players) || self.st.song_tab != SongTab::Words || self.strayed.is_some_and(|t| t.elapsed() < Duration::from_secs(6)) {
            return;
        }
        let line = self.st.track.as_ref().and_then(|t| vitral_core::lyrics::at(&self.st.lyrics, t.now() + crate::views::music::EARLY));
        if line == self.sung {
            return;
        }
        self.sung = line;
        for s in &mut self.screens {
            let _ = s.with(&self.st, self.motion, Slot::Pop, |cx, s| if s.what == What::Players { s.page.follow(cx, &What::Players) } else { Ok(()) });
        }
    }
    /// A song that plays for a while without a break was heard. And music that is to stop after a song does so.
    fn hear(&mut self) {
        let track = self.st.track.as_ref();
        if let (Some(Sleep::Song(last)), Some(t)) = (&self.st.sleep, track) {
            if t.title != *last && t.playing {
                self.hush();
            }
        }
        let now = self.st.track.as_ref().filter(|t| t.playing && !t.title.is_empty() && vitral_core::lyrics::sings(&t.app)).map(|t| (t.artist.clone(), t.title.clone()));
        if now != self.hearing {
            self.cancel(Tick::Heard);
            if now.is_some() {
                self.after(Tick::Heard, vitral_core::heard::SECONDS * 1000);
            }
            self.hearing = now;
        }
    }
    /// Everything that plays stops.
    fn hush(&mut self) {
        self.st.sleep = None;
        self.dirty |= topic::SONG;
        let playing: Vec<_> = self.st.players.iter().filter(|p| p.playing && p.can_play_pause).map(|p| (p.key, p.app.clone())).collect();
        for (key, _) in &playing {
            let _ = self.to.media.send(media::Cmd::Preview(*key, media::Button::Pause));
        }
        if self.st.track.as_ref().is_some_and(|t| t.playing && !playing.iter().any(|p| p.1 == t.app)) {
            let _ = self.to.media.send(media::Cmd::Toggle);
        }
    }
    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// The page of the installer or of the tour that is open, and on which screen.
    pub fn welcome(&self) -> Option<(u8, isize)> {
        match self.shown.window {
            Some(Panel { what: What::Welcome(n), monitor, .. }) => Some((n, monitor)),
            _ => None,
        }
    }
    /// The settings or the installer, brought to the front if they are open already.
    fn open_window(&mut self, what: What, monitor: Option<isize>) {
        self.clear_tray_menu();
        self.close(false);
        self.close_menu();
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| self.shown.window.as_ref().map_or_else(|| self.here(), |w| w.monitor));
        self.fronting = !self.run.hands_off;
        self.set_field(None);
        self.focus = None;
        match (&what, self.welcome()) {
            // They would take the place of the installer, and what was chosen would be out of sight.
            (What::Settings(_), Some(_)) if self.st.setup => return,
            // Going on to the settings is done with it as much as closing it.
            (What::Settings(_), Some(_)) => self.set(|c| c.general.welcomed = true),
            // It goes on where it was left, unless that was the end.
            (What::Welcome(crate::views::welcome::GUIDE), _) if crate::views::welcome::ended(&self.st) => self.st.chapter = 0,
            (What::Welcome(crate::views::welcome::LAST), Some((n, _))) if n != crate::views::welcome::LAST => self.st.asked_at = n,
            _ => {}
        }
        if let What::Settings(p) = what {
            self.page = p;
            (self.st.tool, self.st.isles_window) = (None, false);
            self.st.drafts.remove(&Field::Setting);
            if !matches!(self.shown.window, Some(Panel { what: What::Settings(_), .. })) {
                self.prepare(&what);
            }
        }
        self.st.monitor = monitor;
        self.shown.window = Some(Panel { what, monitor, from: Rect::default() });
        self.dirty |= topic::VIEW;
    }
    /// The cross of Windows, Alt+F4 and Escape. Leaving the installer half way leaves nothing behind.
    pub fn leave_window(&mut self) {
        match self.welcome().map(|(n, _)| crate::views::welcome::leave(n, self.st.setup)) {
            Some(Act::Quit) => self.quit(),
            _ => self.close_settings(),
        }
    }
    pub fn close_settings(&mut self) {
        if let Some((n, _)) = self.welcome().filter(|w| crate::views::welcome::is_news(w.0)) {
            self.news_seen(n);
        } else if self.welcome().is_some() {
            self.set(|c| c.general.welcomed = true);
            if self.st.setup {
                // Just trying it: then the files can be found too.
                os::files::keep(self.st.cfg.search.files && self.st.arke.is_none());
            }
        }
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(crate::icons::SHOW) && !k.starts_with(crate::icons::NOW));
        self.st.sample.take();
        self.close_menu();
        self.set_field(None);
        self.focus = None;
        self.own_front = false;
        (self.shown.window, self.shown.tow, self.shown.full) = (None, None, false);
        self.after(Tick::Look, 60);
        if self.st.cfg.general.tiny() && !self.st.setup && !self.run.trial {
            // What is left to do needs none of this.
            util::run(&std::env::current_exe().unwrap_or_default().to_string_lossy(), "", false);
            self.quit();
        }
        self.dirty |= topic::VIEW;
        self.after(Tick::Windows, 200);
        self.put_away();
    }
    /// What was open is closed: its pictures and letters are not needed for now.
    fn put_away(&mut self) {
        self.later(Tick::Trim, 5000);
        self.later(Tick::Rest, REST);
    }
    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        if self.kept.is_some() && what != What::Switcher {
            self.close(false);
        }
        if matches!(what, What::Settings(_) | What::Welcome(_)) {
            return self.open_window(what, monitor);
        }
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Graphics => Island::Cpu,
            What::Share(_) => Island::Discord,
            What::Weather | What::Quick(_) | What::Notes => Island::Status,
            What::User => Island::User,
            What::Start | What::Windows(_) => Island::Apps,
            What::Home => Island::Clock,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            // Keyboard shortcuts use the same button as a click.
            let bar = [island, Island::Clock, Island::Apps].into_iter().find_map(|i| s.surface(Slot::Bar(i)))?;
            let of = |target: &What| bar.page.out.spots.iter().find(|b| matches!(&b.act, Act::Toggle(w) if w == target));
            let button = of(&what).or_else(|| of(&What::Quick(Quick::Main)).filter(|_| matches!(what, What::Quick(_))));
            Some(button.map_or(bar.rect, |b| b.r.offset(bar.rect.x, bar.rect.y)))
        });
        let fresh = self.panel() != Some(&what);
        let pieces = |w: Option<&What>| matches!(w, Some(What::Quick(q)) if q.column().is_some());
        // From one piece to the next, the keyboard stays where it is.
        let within = pieces(self.panel()) && pieces(Some(&what));
        let was = std::mem::take(&mut self.soft);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        if !within {
            self.focus = None;
        }
        self.set_field(None);
        if fresh {
            self.asked = 0;
            self.switch_cursor = matches!(what, What::Switcher | What::Start).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if !in_the_middle(&what) && !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        if *w == What::Players {
            self.st.song_tab = if self.st.spotify_plays() { SongTab::Next } else { SongTab::Words };
        }
        let watch = matches!(w, What::Quick(q) if q.piece() == Some(Bead::Sound)) || *w == What::Players && self.st.song_tab == SongTab::Mix;
        let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                self.st.results.clear();
                self.st.pick(0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
            }
            What::Players => {
                (self.sung, self.strayed) = (None, None);
                self.sing();
                self.ask_queue();
            }
            What::Share(_) | What::Widget(Island::Discord) => {
                self.st.views = os::share::screens();
                let _ = self.to.share.send(os::share::Cmd::Look);
            }
            What::User => self.act_folder(os::apps::Folder::Recent),
            What::Clips => self.open_clips(),
            What::Home => {
                self.st.day = self.st.today();
                self.st.now = util::local_now();
            }
            What::Quick(q) => {
                self.st.mode = power::mode();
                self.st.plans = power::plans();
                self.st.night = power::night();
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Open(Bead::Net) | Quick::Only(Bead::Wifi | Bead::Bluetooth) => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Tray(_) => {}
                    _ => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                }
            }
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Graphics | What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.later(Tick::Stats, 0);
            }
            What::Settings(_) => {
                let c = &self.st.cfg;
                for (f, t) in [(Field::Name, &c.general.name), (Field::Font, &c.look.font), (Field::Github, &c.feeds.github), (Field::Spotify, &c.feeds.spotify), (Field::Discord, &c.feeds.discord)] {
                    self.st.drafts.insert(f, TextBox::new(t));
                }
                if !self.st.setup {
                    self.st.autostart = crate::install::autostart();
                }
                self.st.claude_ready = crate::install::claude_ready();
            }
            _ => {}
        }
    }
    fn act_folder(&mut self, f: os::apps::Folder) {
        (self.st.folder, self.st.files) = (Some(f), None);
        jobs::folder(&self.link, f);
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        if self.shown.panel.take().is_none() {
            return;
        }
        self.commit_field();
        self.set_field(None);
        self.forget_password();
        let _ = self.to.audio.send(audio::Cmd::Watch(false));
        self.focus = None;
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.put_away();
        let mine = wins::foreground();
        if back && self.before != 0 && self.screens.iter().any(|s| s.input == mine) && wins::exists(self.before) {
            wins::activate(self.before);
        }
        self.before = 0;
        if self.kept.is_some() {
            self.forget_switch();
        }
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        self.close_sub();
        self.further = None;
        if self.shown.menu.take().is_some() {
            self.focus = None;
            if matches!(self.st.field, Some(Field::Accent | Field::Github)) {
                self.set_field(None);
            }
            self.st.hex = false;
            *self.st.wheel_pic.borrow_mut() = None;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn close_sub(&mut self) {
        if self.shown.sub.take().is_some() {
            self.focus = None;
            self.dirty |= topic::VIEW;
        }
    }
    /// What a line of the open menu leads to.
    pub fn open_sub(&mut self, what: What, line: Rect) {
        self.cancel(Tick::Sub);
        let Some(m) = &self.shown.menu else { return };
        let Some(r) = self.screen(m.monitor).and_then(|s| s.surface(Slot::Menu)).map(|s| s.rect) else { return };
        self.shown.sub = Some(Panel { what, monitor: m.monitor, from: rect(r.x, line.y, r.w, line.h) });
        self.focus = None;
        self.dirty |= topic::VIEW;
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.clear_tray_menu();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        self.shown.sub = None;
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                if wins::foreground() != h {
                    self.before = wins::foreground();
                    win::focus(h);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, at: &crate::acts::At) -> bool {
        // Quick settings may be further in, but each button of the bar has its own.
        let same = |p: &Panel| at.from.w == 0.0 || (p.from.x - at.from.x).abs() < 1.0;
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == at.monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_))) && same(p)))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        match e {
            notify::Event::Access(yes) => {
                self.st.notes_denied = !yes;
                self.hide_banners();
            }
            notify::Event::Senders(v) => self.st.senders = v,
            notify::Event::All(v, new) => {
                self.st.notes_denied = false;
                self.st.notes = v;
                // Windows knows a program only since its first one.
                if !new.is_empty() {
                    self.hide_banners();
                }
                // One that was read elsewhere in the meantime does not come back.
                self.st.under.retain(|t| t.note.id == 0 || self.st.notes.iter().any(|n| n.id == t.note.id));
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                // One sound, however many come at once. An app that is kept out of the pill is heard all the same.
                if let Some(n) = self.st.notes.iter().find(|n| new.contains(&n.id) && self.st.cfg.alerts.sounds.contains_key(&n.aumid)) {
                    self.chime(&n.aumid);
                }
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    /// The sound of ours for this app, if it has one.
    fn chime(&self, app: &str) {
        if let Some(c) = self.st.cfg.alerts.sounds.get(app).filter(|_| !self.quiet()) {
            notify::play(wave(*c));
        }
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        if !n.aumid.is_empty() && !self.st.senders.iter().any(|s| s.0 == n.aumid) {
            let name = if n.app.is_empty() { self.st.app_name(&n.aumid) } else { n.app.clone() };
            self.st.senders.push((n.aumid.clone(), name));
        }
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = vitral_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                let copied = self.st.cfg.alerts.code_copy && self.copy(&d);
                self.st.code = Some(Code { digits: d, from, copied, until: Instant::now() + if copied { secs } else { CODE } });
                // Somebody is waiting for it, and a message may take a minute. Those are still in the list.
                self.st.told(|_| true);
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            let until = Instant::now() + self.st.cfg.alerts.time(&n.aumid);
            self.st.tell(Toast { note: n, until, to: To::Sender });
            self.dirty |= topic::NOTES;
        }
    }
    /// The window in front stays over the others, or no longer does.
    pub fn pin(&mut self) {
        let h = wins::foreground();
        let Some(done) = os::pin::toggle(h, self.st.pal.accent) else { return };
        let title = match done {
            os::pin::Done::Refused => tr("This window cannot be kept on top"),
            // The rim around it says it, but a maximised window has none.
            _ if !wins::maximised(h) => return,
            os::pin::Done::Up => tr("Kept on top"),
            os::pin::Done::Down => tr("No longer on top"),
        };
        self.say(title, &wins::title(h));
    }
    /// What came of a screenshot, or was read in a piece of the screen.
    fn words(&mut self, f: crate::read::Found) {
        use crate::read::Found;
        match f {
            Found::Text(t) => {
                // No more of it than fits in what opens when it is pointed at.
                let some: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
                self.say(tr("Text copied"), &some)
            }
            Found::Nothing => self.say(tr("No text there"), tr("Try a larger piece, or larger letters.")),
            Found::Unable => self.say(tr("The text could not be read"), tr("Windows may be missing the text recognition for your language.")),
            Found::Picture(_, None) => self.say(tr("Screenshot"), tr("Copied, but it could not be saved in the folder.")),
            // Otherwise the pill shows the picture itself.
            Found::Picture(copied, Some(p)) if !copied || !self.offers_shots() || self.st.cfg.general.only => {
                self.say(tr("Screenshot"), if copied { tr("Copied, and saved with your screenshots.") } else { tr("Saved with your screenshots, but it could not be copied.") });
                if let Some(t) = &mut self.st.toast {
                    t.to = To::File(p);
                }
            }
            Found::NoPicture => self.say(tr("The screenshot did not work"), tr("The one of Windows comes back when you switch ours off in Settings > Tools.")),
            Found::Picture(..) | Found::Dropped => {}
        }
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note { id: 0, app: vitral_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), face: None, link: None };
        let until = Instant::now() + self.st.cfg.alerts.time("");
        self.st.tell(Toast { note: n, until, to: To::Sender });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        self.panel() == Some(&What::Quick(Quick::Hidden))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if panel && wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 500 } else { 3000 });
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                self.chime(&id);
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None, link: None });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used, self.st.cfg.ai.warn_at as f32)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}, {}", limit(w.used), crate::views::widgets::back(&self.st, w.resets_at, now)))
                    }
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at T3 Code anyway.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        self.dirty |= topic::APPS | topic::PILL;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = vitral_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app);
        if looking || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            // The pages about it open by themselves.
            Some(News::Updated) if self.memory.owed => {}
            Some(News::Updated) => self.say_update(&tr("Vitral is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Vitral {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// Once after an update, as soon as nobody is playing and no other window of ours is open.
    fn show_news(&mut self) {
        let free = !self.game && !self.run.setup && self.st.cfg.general.welcomed && self.shown.window.is_none() && self.shown.panel.is_none();
        if self.memory.owed && free {
            self.open(What::Welcome(crate::views::welcome::NEWS), None, None);
        }
    }
    /// They were read to the end or skipped.
    fn news_seen(&mut self, step: u8) {
        if std::mem::take(&mut self.memory.owed) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if crate::views::welcome::skips(step) {
                self.say(tr("What is new"), tr("In Settings > Vitral and you"));
            }
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence(why) => {
                if asked {
                    u.stage = Stage::Failed(why.into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Vitral {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy.
    fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = store::save(&file("timer.json"), &t);
        }
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = vitral_core::date::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        if was.look != now.look || was.general.language != now.general.language {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.look.glass != now.look.glass {
                self.wallpaper(false);
            }
            self.after(Tick::Restyle, 25);
        }
        if was.general.size != now.general.size || was.bar.all_screens != now.bar.all_screens {
            let open = self.shown.panel.clone();
            self.start_over();
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            ((g.replace_taskbar, g.only, g.fan, g.search_key, g.tasks, g.pin, g.read, g.snap), g.win_key, g.alt_tab, g.media_keys, (g.desktop_menu, g.menu_on), (g.peek, g.show_keys, g.wheel), g.clips_key && c.feeds.clipboard, (c.bar.reserve_space, c.bar.maximised), (c.bar.hide, g.keys.clone(), g.tiles, g.tiles_gap, g.tiles_top))
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        if !self.offers_shots() {
            self.drop_shot();
        }
        if (was.alerts.shots, was.alerts.in_pill, was.alerts.once, &was.alerts.muted, &was.feeds) != (now.alerts.shots, now.alerts.in_pill, now.alerts.once, &now.alerts.muted, &now.feeds) {
            self.hide_banners();
        }
        if was.alerts.sounds != now.alerts.sounds {
            self.own_sounds();
            // The one just chosen, to hear what it is like.
            if let Some((_, c)) = now.alerts.sounds.iter().find(|(k, c)| was.alerts.sounds.get(*k) != Some(c)) {
                notify::play(wave(*c));
            }
        }
        if was.widgets != now.widgets {
            self.sing();
        }
        if was.search.files != now.search.files {
            os::files::keep(now.search.files && self.st.arke.is_none());
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            self.later(Tick::Calendars, 0);
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps {
            self.windows();
        }
        if was.bar.pins != now.bar.pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size {
            self.after(Tick::Restyle, 0);
        }
        self.dirty = topic::ALL;
    }

    pub fn save(&mut self) {
        if self.st.setup {
            return;
        }
        let u = std::mem::take(&mut self.unsaved);
        let st = &self.st;
        let mut ok = true;
        if u.config {
            ok &= st.cfg.save(&file("config.toml")).is_ok();
        }
        if u.todos {
            ok &= store::save(&file("todos.json"), &st.todos).is_ok();
        }
        if u.own {
            ok &= store::save(&file("events.json"), &st.own).is_ok();
        }
        if u.stash {
            ok &= store::save(&file("stash.json"), &st.stash).is_ok();
        }
        if u.heard {
            ok &= store::save(&file("heard.json"), &st.heard).is_ok();
        }
        if u.screen {
            ok &= store::save(&file("screen.json"), &st.screen).is_ok();
        }
        if !ok {
            // The disk may be full or busy; what is not written yet is not forgotten.
            self.unsaved = u;
            self.later(Tick::Save, 30_000);
        }
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        self.screen_time();
        self.save();
        self.tiles.end();
        audio::stop_listening();
        keys::stop();
        os::pin::release();
        os::desktop::stop();
        tray::stop();
        self.screens.clear();
        if !self.run.trial && !self.run.hands_off {
            notify::hide_banners(|_| false);
            notify::silence(&[]);
        }
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    App::new(run)?.main_loop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::Button;

    /// The pointer rests on the card, so nothing else would put it away. Run it alone, with `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_card_of_an_app_goes_with_its_last_window() {
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let until = |a: &mut App, ms: u64, f: &dyn Fn(&App) -> bool| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end && !f(a) {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
                f(a)
            };
            let mut all: Vec<_> = (0..2).map(|_| std::process::Command::new("charmap.exe").spawn().unwrap()).collect();
            let pids: Vec<u32> = all.iter().map(|c| c.id()).collect();
            let of = |a: &App| a.st.wins.iter().filter(|w| pids.contains(&w.pid)).map(|w| w.hwnd).collect::<Vec<_>>();
            let there = until(&mut a, 4000, &|a| of(a).len() == 2);
            let open = of(&a);
            let mut shown = (false, false, false);
            if there {
                let id = a.st.owner[&open[0]].clone();
                a.open_soft(What::Windows(id), a.here(), vitral_core::rect(600.0, 800.0, 40.0, 40.0));
                until(&mut a, 400, &|_| false);
                shown.0 = a.panel().is_some();
                let at = crate::acts::At { monitor: a.here(), slot: Slot::Pop, from: Default::default(), x: 0.0, y: 0.0 };
                a.act(Act::CloseWindow(open[0]), at);
                until(&mut a, 2000, &|a| of(a).len() == 1);
                shown.1 = a.panel().is_some();
                let at = crate::acts::At { monitor: a.here(), slot: Slot::Pop, from: Default::default(), x: 0.0, y: 0.0 };
                a.act(Act::CloseWindow(open[1]), at);
                let t = Instant::now();
                shown.2 = !until(&mut a, 2000, &|a| a.panel().is_none());
                eprintln!("gone after {:?}", t.elapsed());
            }
            all.iter_mut().for_each(|c| {
                let _ = c.kill();
                let _ = c.wait();
            });
            assert!(there, "both windows opened");
            assert_eq!(shown, (true, true, false), "open, still there for the other window, gone with the last");
        }
    }

    /// A photo carried over the dock brings the app under it to the front, once it has rested there. Another window comes to
    /// the front for a moment. Run it alone, with `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn an_app_opens_under_what_is_carried() {
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            run(&mut a, 1500);
            let front = wins::foreground();
            let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
            // The middle of its button, in pixels of the window.
            let button = |a: &App, id: &str| {
                let s = &a.screens[n];
                let p = s.surface(Slot::Bar(Island::Apps)).expect("the dock is there");
                let r = p.page.out.spots.iter().find(|x| matches!(&x.act, Act::App(i) if i == id))?.r.offset(p.rect.x, p.rect.y);
                Some(((r.cx() * s.scale) as i32, (r.cy() * s.scale) as i32))
            };
            let one = a.st.tasks.iter().find(|t| matches!(t.windows[..], [w] if w != front) && button(&a, &t.id).is_some()).expect("an app with one window that is not in front").clone();
            let at = button(&a, &one.id);
            let h = a.screens[n].input;
            a.dragged(h, at);
            run(&mut a, 300);
            assert_eq!(wins::foreground(), front, "it has only passed by");
            a.dragged(h, None);
            run(&mut a, 800);
            assert_eq!((wins::foreground(), &a.dwell), (front, &None), "and was gone again");
            for _ in 0..9 {
                a.dragged(h, at);
                run(&mut a, 100);
            }
            let came = wins::foreground();
            a.dragged(h, None);
            wins::activate(front);
            run(&mut a, 300);
            a.leave();
            assert_eq!(came, one.windows[0], "its window is in front");
        }
    }

    /// A window that fills the screen without a frame, as games do, and what lies on it. Both are on the screen for some
    /// seconds. Run it alone, with `VITRAL_HOME` at a folder of its own.
    #[test]
    #[ignore = "needs a desktop"]
    fn a_game_left_behind_does_not_send_the_islands_away() {
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        struct Form(std::process::Child);
        impl Drop for Form {
            fn drop(&mut self) {
                let _ = self.0.kill();
            }
        }
        let form = |name: &str, more: &str| {
            use std::os::windows::process::CommandExt;
            let code = format!("Add-Type -A System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = '{name}'; {more}; $f.Add_Shown({{ $f.Activate() }}); [void]$f.ShowDialog()");
            Form(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &code]).creation_flags(0x0800_0000).spawn().unwrap())
        };
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let main = a.st.main;
            let n = a.screens.iter().position(|s| s.m.id == main).unwrap();
            // The pointer is in the middle, where it calls nothing.
            a.last = (a.screens[n].m.x + a.screens[n].m.w / 2, a.screens[n].m.y + a.screens[n].m.h / 2);
            // Only these windows, whatever else is open: wait until this one is in front, and look.
            let look = |a: &mut App, name: &str| {
                let end = Instant::now() + Duration::from_secs(8);
                while Instant::now() < end && a.st.wins.first().is_none_or(|w| w.title != name) {
                    std::thread::sleep(Duration::from_millis(100));
                    a.windows();
                    // Windows does not always let a new one come forward by itself.
                    if let Some(w) = a.st.wins.iter().skip(1).find(|w| w.title == name) {
                        wins::activate(w.hwnd);
                    }
                }
                a.st.wins.retain(|w| w.title.starts_with("Vitral test "));
                assert_eq!(a.st.wins.first().map(|w| (w.title.as_str(), w.monitor)), Some((name, main)), "it is in front, on the main screen");
                a.look_around();
                (a.covered.contains(&main), a.st.wide.contains(&main), a.reached.contains(&main), a.screens[n].side.top)
            };
            // Beside the taskbar of Windows, where the islands leave the top to a maximised window.
            a.st.cfg.general.replace_taskbar = false;
            (a.st.cfg.bar.hide, a.st.cfg.bar.maximised) = (Hide::Never, vitral_core::config::Maximised::Aside);
            let _under = form("Vitral test browser", "$f.StartPosition = 'Manual'; $f.Location = '300,300'; $f.WindowState = 'Maximized'");
            look(&mut a, "Vitral test browser");
            let _game = form("Vitral test game", "$f.StartPosition = 'Manual'; $f.Location = '0,0'; $f.FormBorderStyle = 'None'; $f.WindowState = 'Maximized'; $f.BackColor = 'DarkGreen'");
            let alone = look(&mut a, "Vitral test game");
            let small = form("Vitral test window", "$f.StartPosition = 'Manual'; $f.Location = '300,300'");
            let over = look(&mut a, "Vitral test window");
            (a.st.cfg.bar.hide, a.st.cfg.general.replace_taskbar) = (Hide::Covered, true);
            a.look_around();
            let in_the_way = a.reached.contains(&main);
            (a.st.cfg.bar.hide, a.st.cfg.general.replace_taskbar) = (Hide::Never, false);
            drop(small);
            let _large = form("Vitral test large", "$f.StartPosition = 'Manual'; $f.Location = '300,300'; $f.WindowState = 'Maximized'");
            let large = look(&mut a, "Vitral test large");
            // What is waiting for this thread has to be heard before it ends.
            for _ in 0..60 {
                let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                a.turn();
                std::thread::sleep(Duration::from_millis(5));
            }
            a.leave();
            println!("game {alone:?}, window over it {over:?}, large one over it {large:?}, in the way {in_the_way}");
            assert!(alone.0 && alone.3 == Side::Gone, "the game has the screen for itself");
            assert_eq!(over, (false, false, false, Side::Here), "the islands stay over a window");
            assert!(!in_the_way, "nor is the game in their way");
            assert!(large.1 && large.3 != Side::Here, "a maximised window still has the top");
        }
    }

    /// The objects Explorer would drag, through our real drop target: all kinds go to the app, and only the start button
    /// pins them. Windows come to the front for a moment. Run it alone, with `VITRAL_HOME` at a folder of its own.
    #[test]
    #[ignore = "needs a desktop"]
    fn documents_go_to_the_app_and_programs_to_the_dock() {
        use windows::Win32::{Foundation::POINTL, System::Com::IDataObject, System::Ole::*, UI::Shell::SHCreateDataObject};
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        let dir = std::env::temp_dir().join(format!("vitral-papers-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Folder")).unwrap();
        let papers = ["Report.pdf", "Letter.docx", "Table.xlsx", "Heap.zip", "Photo.png", "notes.txt", "clip.mp4", "Folder"];
        papers[..7].iter().for_each(|p| std::fs::write(dir.join(p), "x").unwrap());
        let path = |p: &str| dir.join(p).to_string_lossy().into_owned();
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            run(&mut a, 1500);
            let front = wins::foreground();
            let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
            // The middle of its button, in pixels of the desktop.
            let button = |a: &App, is: &dyn Fn(&Act) -> bool| {
                let s = &a.screens[n];
                let p = s.surface(Slot::Bar(Island::Apps)).expect("the dock is there");
                let r = p.page.out.spots.iter().find(|x| is(&x.act))?.r.offset(p.rect.x, p.rect.y);
                Some(POINTL { x: s.m.x + (r.cx() * s.scale) as i32, y: s.m.y + (r.cy() * s.scale) as i32 })
            };
            let one = a.st.tasks.iter().find(|t| matches!(t.windows[..], [w] if w != front) && button(&a, &|x| matches!(x, Act::App(i) if *i == t.id)).is_some()).expect("an app with one window that is not in front").clone();
            let t = crate::drop::made(a.screens[n].input, false);
            let hold = |a: &mut App, d: &IDataObject, at: POINTL, ms: u64| {
                let mut e = DROPEFFECT_COPY | DROPEFFECT_LINK;
                t.DragEnter(d, Default::default(), at, &mut e).unwrap();
                for _ in 0..ms / 50 {
                    run(a, 50);
                    e = DROPEFFECT_COPY | DROPEFFECT_LINK;
                    t.DragOver(Default::default(), at, &mut e).unwrap();
                }
            };
            let pins = a.st.pins().to_vec();
            let mut wrong = vec![];
            let things: Vec<(&str, IDataObject)> = papers.iter().map(|p| (*p, crate::take::files(&[path(p)]).unwrap())).chain([("an attachment", SHCreateDataObject(None, None, None).unwrap())]).collect();
            for (name, d) in &things {
                let at = button(&a, &|x| matches!(x, Act::App(i) if *i == one.id)).unwrap();
                let since = Instant::now();
                hold(&mut a, d, at, 500);
                // A busy computer takes its time, but it has to come.
                while wins::foreground() != one.windows[0] && since.elapsed() < Duration::from_secs(3) {
                    hold(&mut a, d, at, 50);
                }
                println!("{name}: after {} ms", since.elapsed().as_millis());
                if wins::foreground() != one.windows[0] || a.st.guests.is_some() {
                    let s = &a.screens[n];
                    let (x, y) = s.point(at.x - s.m.x, at.y - s.m.y);
                    wrong.push(format!("{name} over the app: guests {:?}, rests {:?}, on the dock {}, in front {} instead of {}, screens {}", a.st.guests, a.dwell, s.hit(x, y).is_some(), wins::foreground(), one.windows[0], a.screens.len()));
                }
                t.DragLeave().unwrap();
                wins::activate(front);
                run(&mut a, 300);
            }
            // Let go at once over the app: it is not pinned.
            let at = button(&a, &|x| matches!(x, Act::App(i) if *i == one.id)).unwrap();
            hold(&mut a, &things[0].1, at, 100);
            let mut e = DROPEFFECT_COPY;
            t.Drop(&things[0].1, Default::default(), at, &mut e).unwrap();
            run(&mut a, 200);
            if a.st.pins() != pins {
                wrong.push("pinned by letting go over an app".into());
            }
            // A program gets its place there, as ever.
            let exe = crate::take::files(&[std::env::var("SystemRoot").unwrap() + r"\System32\charmap.exe"]).unwrap();
            hold(&mut a, &exe, at, 900);
            if a.st.guests.is_none() || wins::foreground() != front {
                wrong.push("a program did not ask for a place".into());
            }
            t.DragLeave().unwrap();
            run(&mut a, 400);
            // The start button keeps a document.
            let start = button(&a, &|x| matches!(x, Act::Toggle(What::Start))).unwrap();
            hold(&mut a, &things[0].1, start, 200);
            if a.st.guests.is_some() {
                wrong.push("a place was offered to one that only passes by".into());
            }
            t.DragLeave().unwrap();
            hold(&mut a, &things[0].1, start, 1500);
            let (offered, tip) = (a.st.guests.clone(), a.shown.tip.is_some());
            e = DROPEFFECT_COPY;
            t.Drop(&things[0].1, Default::default(), start, &mut e).unwrap();
            run(&mut a, 300);
            if a.st.pins().first() != Some(&path("Report.pdf")) || !tip || a.shown.tip.is_some() {
                wrong.push(format!("the start button: offered {offered:?}, tip {tip}, pins {:?}", a.st.pins()));
            }
            a.leave();
            let _ = std::fs::remove_dir_all(&dir);
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        }
    }

    /// The whole way of a hand through the groups of Alt+Tab, on the real panel. It is on the screen for a moment, takes the
    /// keyboard and gives it back. Run it alone, with `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_groups_are_arranged_by_hand() {
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            a.st.cfg.general.alt_tab_style = vitral_core::config::SwitchStyle::Groups;
            run(&mut a, 300);
            let front = wins::foreground();
            let open = |a: &mut App| {
                keys::SWITCHING.store(true, Relaxed);
                a.key(keys::Key::Switch(false));
                a.open_switcher();
                a.settle();
                assert!(!a.st.switch_groups.is_empty(), "a window has to be open");
            };
            // The middle of the first place that does this, in pixels of its window.
            let find = |a: &App, f: &dyn Fn(&Act) -> bool| {
                let s = a.screen(a.shown.panel.as_ref().unwrap().monitor).unwrap();
                let p = s.surface(Slot::Sheet).expect("the switcher is there");
                let r = p.page.out.spots.iter().find(|x| f(&x.act)).expect("such a place").r.offset(p.rect.x, p.rect.y);
                (s.input, (r.cx() * s.scale) as i32, ((r.y + 12.0) * s.scale) as i32)
            };
            let on = |a: &App| a.panel() == Some(&What::Switcher);
            let mouse = |a: &mut App, down: bool, (h, x, y): (isize, i32, i32)| {
                a.input(if down { Ev::Press(h, Button::Left, x, y) } else { Ev::Release(h, Button::Left, x, y) });
                a.settle();
            };

            // From here on with the keyboard, as in earnest.
            a.run.hands_off = false;
            open(&mut a);
            let name = find(&a, &|x| matches!(x, Act::Rename(_)));
            mouse(&mut a, true, name);
            mouse(&mut a, false, name);
            assert_eq!(a.st.field, Some(Field::Group), "a click on a name writes it");
            a.key(keys::Key::SwitchDone);
            run(&mut a, 400);
            assert!(on(&a) && a.st.field == Some(Field::Group), "it stays without Alt: panel {}, field {:?}, in front {:?}", on(&a), a.st.field, a.st.win(wins::foreground()).map(|w| &w.exe));
            assert!(a.screens.iter().any(|s| s.input == wins::foreground()), "it has the keyboard");
            "Mine".chars().for_each(|c| a.input(Ev::Char(c)));
            a.input(Ev::Key(0x0D));
            run(&mut a, 100);
            assert!(on(&a) && a.st.field.is_none(), "and after Enter");
            assert!(a.st.switch_groups.iter().any(|g| g.name == "Mine"));

            // A window is carried to the button for a new group.
            let from = find(&a, &|x| matches!(x, Act::Window(_)));
            let to = find(&a, &|x| matches!(x, Act::NewGroup));
            let h = a.st.switch[0];
            mouse(&mut a, true, from);
            for n in 1..=8 {
                a.input(Ev::Move(from.0, from.1 + (to.1 - from.1) * n / 8, from.2 + (to.2 + 60 - from.2) * n / 8));
                a.settle();
            }
            assert_eq!(a.st.switch_move, Some((h, Some("+".into()))));
            assert!(a.shown.cargo.is_some(), "it hangs on the pointer");
            run(&mut a, 300);
            eprintln!("let go");
            mouse(&mut a, false, (to.0, to.1, to.2 + 60));
            run(&mut a, 700);
            let g = a.st.switch_groups.iter().find(|g| g.wins.contains(&h)).unwrap();
            assert!(on(&a) && g.key == "+1" && a.st.renaming.as_deref() == Some("+1"));

            // Escape leaves the name, then the switcher.
            a.input(Ev::Key(0x1B));
            assert!(on(&a) && a.st.field.is_none());
            a.input(Ev::Key(0x1B));
            run(&mut a, 200);
            assert!(!on(&a) && a.kept.is_none() && wins::foreground() == front, "who had the keyboard has it again");

            // Alt released in the middle of a drag.
            open(&mut a);
            let from = find(&a, &|x| matches!(x, Act::Window(_)));
            mouse(&mut a, true, from);
            a.key(keys::Key::SwitchDone);
            run(&mut a, 100);
            assert!(on(&a), "the hand is still on it");
            a.input(Ev::Move(from.0, from.1 + 40, from.2 + 40));
            assert!(a.shown.cargo.is_some());
            a.input(Ev::Key(0x1B));
            assert!(on(&a) && a.shown.cargo.is_none(), "Escape puts it down");
            a.input(Ev::Key(0x1B));
            run(&mut a, 300);
            assert_eq!(wins::foreground(), front);
            a.leave();
        }
    }

    /// Kept where they are, one of them still moves when it is held down first. Run it alone, with `VITRAL_HOME` at an
    /// empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn an_island_held_down_comes_loose() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            a.st.model.set(true);
            a.st.cfg.bar.locked = true;
            run(&mut a, 1500);
            let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
            let (h, k) = (a.screens[n].input, a.screens[n].scale);
            // The one beside it makes room, and the music grows from its middle with each song.
            let all = |a: &App| Island::ALL.iter().filter(|i| !matches!(i, Island::Clock | Island::Cpu)).filter_map(|i| Some((*i, a.screens[n].island(*i).map(|r| if *i == Island::Pill { r.cx() } else { r.x })?.round()))).collect::<Vec<_>>();
            let clock = |a: &App| a.screens[n].island(Island::Clock).unwrap();
            let px = |x: f32, y: f32| ((x * k) as i32, (y * k) as i32);
            // Pressed for so long, moved by so much, and let go.
            let carry = |a: &mut App, ms: u64, by: f32| {
                let r = clock(a);
                let (x, y) = px(r.x + 8.0, r.cy());
                a.input(Ev::Press(h, Button::Left, x, y));
                a.settle();
                run(a, ms);
                for i in 1..=10 {
                    let (x, y) = px(r.x + 8.0 + by * i as f32 / 10.0, r.cy());
                    a.input(Ev::Move(h, x, y));
                    a.settle();
                }
                let (x, y) = px(r.x + 8.0 + by, r.cy());
                a.input(Ev::Release(h, Button::Left, x, y));
                a.settle();
                run(a, 600);
            };
            let (home, others) = (clock(&a), all(&a));
            let to = if home.x > 300.0 { -60.0 } else { 60.0 };
            carry(&mut a, 60, to);
            assert_eq!((clock(&a), a.shown.held.is_none()), (home, true), "a quick drag does nothing");
            carry(&mut a, 700, to);
            assert!((clock(&a).x - home.x - to).abs() < 12.0, "from {home:?} to {:?}", clock(&a));
            assert_eq!(all(&a), others, "the others stay");
            assert!(a.st.cfg.bar.locked);
            let there = clock(&a);
            carry(&mut a, 60, -to);
            assert_eq!(clock(&a), there, "kept again, where it was let go");
            // Escape in the middle.
            let bar = a.st.cfg.bar.clone();
            let (x, y) = px(there.x + 8.0, there.cy());
            a.input(Ev::Press(h, Button::Left, x, y));
            run(&mut a, 700);
            assert_eq!(a.st.loose, Some((a.st.main, Island::Clock)), "and it shows");
            a.input(Ev::Move(h, x + (40.0 * k) as i32, y));
            assert!(a.shown.held.is_some());
            let esc = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
            SendInput(&[esc(false), esc(true)], size_of::<INPUT>() as i32);
            run(&mut a, 50);
            a.input(Ev::Release(h, Button::Left, x + (40.0 * k) as i32, y));
            run(&mut a, 600);
            assert_eq!((clock(&a), &a.st.cfg.bar), (there, &bar), "as before");
            a.leave();
        }
    }

    /// The real mouse swipes the islands away from a maximised window and back, clicks one and carries one. It takes the
    /// pointer for about a minute. Run it alone, with `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop and its mouse"]
    fn the_islands_are_swiped_off_a_maximised_window() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        struct Form(std::process::Child);
        impl Drop for Form {
            fn drop(&mut self) {
                let _ = self.0.kill();
            }
        }
        unsafe {
            // As the program itself does: the mouse is moved in real pixels.
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                loop {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    if Instant::now() >= end {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(3));
                }
            };
            use std::os::windows::process::CommandExt;
            let code = "Add-Type -A System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'Vitral test swipe'; $f.BackColor = 'SteelBlue'; $f.StartPosition = 'Manual'; $f.Location = '300,300'; $f.WindowState = 'Maximized'; $f.Add_Shown({ $f.Activate() }); [void]$f.ShowDialog()";
            let _form = Form(std::process::Command::new("powershell").args(["-NoProfile", "-Command", code]).creation_flags(0x0800_0000).spawn().unwrap());
            let main = a.st.main;
            let n = a.screens.iter().position(|s| s.m.id == main).unwrap();
            let (m, k) = ((a.screens[n].m.x, a.screens[n].m.y, a.screens[n].m.w, a.screens[n].m.h), a.screens[n].scale);
            a.set(|c| c.bar.stand = vitral_core::config::Stand::Top);
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end && a.st.wins.first().is_none_or(|w| w.title != "Vitral test swipe") {
                run(&mut a, 200);
                a.windows();
                if let Some(w) = a.st.wins.iter().skip(1).find(|w| w.title == "Vitral test swipe") {
                    wins::activate(w.hwnd);
                }
            }
            let form = a.st.wins.first().filter(|w| w.title == "Vitral test swipe" && w.monitor == main).expect("it is in front, on the main screen").hwnd;
            a.look_around();
            run(&mut a, 900);
            let button = |f| SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } } }], size_of::<INPUT>() as i32);
            let root = |x: i32, y: i32| GetAncestor(WindowFromPoint(windows::Win32::Foundation::POINT { x, y }), GA_ROOT);
            let clock = |a: &App| a.screens[n].island(Island::Clock).expect("the clock is there");
            // From the clock by so many units, in so many milliseconds; whether they are down after it.
            let pull = |a: &mut App, dx: f32, dy: f32, ms: u64| {
                let r = clock(a);
                let (x, y) = (m.0 as f32 + r.cx() * k, m.1 as f32 + r.cy() * k);
                let _ = SetCursorPos(x as i32, y as i32);
                run(a, 60);
                let mut pid = 0;
                GetWindowThreadProcessId(root(x as i32, y as i32), Some(&mut pid));
                assert_eq!(pid, std::process::id(), "something else lies on the island");
                button(MOUSEEVENTF_LEFTDOWN);
                let from = Instant::now();
                loop {
                    let t = (from.elapsed().as_secs_f32() * 1000.0 / ms as f32).min(1.0);
                    let _ = SetCursorPos((x + dx * k * t) as i32, (y + dy * k * t) as i32);
                    run(a, 5);
                    if t >= 1.0 {
                        break;
                    }
                }
                button(MOUSEEVENTF_LEFTUP);
                run(a, 450);
                a.st.cfg.bar.stand == vitral_core::config::Stand::Dock
            };
            let photo = |name: &str| {
                let Ok(to) = std::env::var("VITRAL_PICTURE") else { return };
                let (w, h) = (m.2, m.3);
                let code = format!("Add-Type -A System.Drawing; $b = New-Object Drawing.Bitmap {w},{h}; [Drawing.Graphics]::FromImage($b).CopyFromScreen({},{},0,0,$b.Size); $b.Save('{to}/{name}.png')", m.0, m.1);
                let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &code]).creation_flags(0x0800_0000).status();
            };
            let free = || (1..=3).all(|i| root(m.0 + m.2 - ((i * 46 - 23) as f32 * k) as i32, m.1 + 14).0 as isize == form);
            assert!(clock(&a).y < 60.0 && free(), "they are at the top, and the buttons of the window are free");
            photo("arriba");
            let count = a.screens[n].bar.len();
            let (mut wrong, mut table) = (vec![], String::new());
            for locked in [false, true] {
                a.set(|c| c.bar.locked = locked);
                for i in 0..10 {
                    let (dy, ms) = [(60.0, 60), (90.0, 120), (150.0, 150), (300.0, 200), (500.0, 220)][i % 5];
                    if !pull(&mut a, dy * 0.2, dy, ms) || clock(&a).y < 200.0 {
                        wrong.push(format!("down {locked} {dy} {ms}"));
                        a.set(|c| c.bar.stand = vitral_core::config::Stand::Dock);
                        run(&mut a, 450);
                    }
                    if (locked, i) == (false, 0) {
                        run(&mut a, 600);
                        photo("abajo");
                        println!("{count} at the top, {} at the bottom, {} apps", a.screens[n].bar.len(), a.screens[n].ctx.apps);
                        assert_eq!(a.screens[n].bar.len(), count, "the same ones came down");
                        // The pointer at the upper edge does not bring them back.
                        let _ = SetCursorPos(m.0 + m.2 / 2, m.1);
                        run(&mut a, 900);
                        assert!(a.st.cfg.bar.stand == vitral_core::config::Stand::Dock && clock(&a).y > 200.0 && free());
                    }
                    if pull(&mut a, -dy * 0.2, -dy, ms) || clock(&a).y > 60.0 {
                        wrong.push(format!("up {locked} {dy} {ms}"));
                        a.set(|c| c.bar.stand = vitral_core::config::Stand::Top);
                        run(&mut a, 450);
                    }
                }
                let bar = a.st.cfg.bar.clone();
                for i in 0..10 {
                    // A click, also one that slips a little.
                    if pull(&mut a, 0.0, (i % 4) as f32 * 2.0, 40) {
                        wrong.push(format!("click {locked} {i}"));
                    }
                    a.close(false);
                    a.set(|c| c.bar = bar.clone());
                    // Carried, a little way and sideways.
                    let (dx, dy, ms) = [(0.0, 90.0, 500), (150.0, 30.0, 200), (-120.0, 60.0, 450), (60.0, 200.0, 600), (-200.0, 90.0, 250)][i % 5];
                    if pull(&mut a, dx, dy, ms) {
                        wrong.push(format!("carried {locked} {dx} {dy} {ms}"));
                    }
                    a.set(|c| c.bar = bar.clone());
                    run(&mut a, 200);
                }
            }
            for dy in [20.0, 30.0, 40.0, 50.0, 80.0] {
                for ms in [60, 150, 250, 290, 350] {
                    let down = pull(&mut a, 0.0, dy, ms);
                    table += &format!("{dy} units in {ms} ms: {}\n", if down { "swipe" } else { "-" });
                    a.close(false);
                    a.set(|c| c.bar.stand = vitral_core::config::Stand::Top);
                    run(&mut a, 250);
                }
            }
            a.leave();
            println!("{table}wrong: {wrong:?}");
            assert!(wrong.is_empty(), "{wrong:?}");
        }
    }

    /// The music is carried to the other edge and back, and a colour is chosen on the wheel. Run it alone, with
    /// `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn an_island_is_carried_and_a_colour_is_chosen() {
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            // As if nothing were maximised on the main screen.
            a.st.model.set(true);
            run(&mut a, 1500);
            let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
            let (h, k, tall) = (a.screens[n].input, a.screens[n].scale, a.screens[n].ctx.h);
            let pill = |a: &App| a.screens[n].island(Island::Pill).unwrap();
            let px = |x: f32, y: f32| ((x * k) as i32, (y * k) as i32);
            let carry = |a: &mut App, to: (f32, f32)| {
                let r = pill(a);
                let from = (r.x + 20.0, r.cy());
                let (x, y) = px(from.0, from.1);
                a.input(Ev::Press(h, Button::Left, x, y));
                let mut last = r;
                for i in 1..=40 {
                    let t = i as f32 / 40.0;
                    let (x, y) = px(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                    a.input(Ev::Move(h, x, y));
                    a.settle();
                    // Before the real pointer has a say.
                    let now = pill(a);
                    assert!((now.y - last.y).abs() < 0.08 * tall, "it jumped from {last:?} to {now:?}");
                    last = now;
                    run(a, 12);
                }
                let (x, y) = px(to.0, to.1);
                a.input(Ev::Move(h, x, y));
                a.input(Ev::Release(h, Button::Left, x, y));
                a.settle();
                run(a, 700);
            };
            let before = a.screens[n].island(Island::Clock).unwrap();
            let home = pill(&a);
            assert!(home.y < 60.0);
            carry(&mut a, (400.0, tall - 60.0));
            assert_eq!(a.st.cfg.bar.below, vec![Island::Pill]);
            assert!(pill(&a).y > tall - 80.0 && a.st.carried.is_none() && a.shown.held.is_none(), "{:?}", pill(&a));
            assert_eq!(a.screens[n].island(Island::Clock).unwrap(), before, "the others stay");
            // The same without the mouse.
            a.move_island(Island::Clock, true);
            run(&mut a, 700);
            assert!(a.screens[n].island(Island::Clock).unwrap().y > tall - 80.0);
            a.move_island(Island::Clock, false);
            carry(&mut a, (home.cx(), 25.0));
            assert!(a.st.cfg.bar.below.is_empty() && pill(&a).y < 60.0);

            // The wheel, its number, and Escape.
            a.open_menu(What::Menu(Menu::Colour), a.st.main, 700.0, 500.0);
            run(&mut a, 400);
            let spot = |a: &App, f: &dyn Fn(&Act) -> bool| {
                let s = a.screens[n].surface(Slot::Menu).expect("the menu is there");
                s.page.out.spots.iter().find(|x| f(&x.act)).expect("such a place").r.offset(s.rect.x, s.rect.y)
            };
            let click = |a: &mut App, x: f32, y: f32| {
                let (x, y) = px(x, y);
                a.input(Ev::Press(h, Button::Left, x, y));
                a.settle();
                a.input(Ev::Release(h, Button::Left, x, y));
                a.settle();
                run(a, 300);
            };
            let w = spot(&a, &|x| matches!(x, Act::Slide(Slide::Wheel)));
            click(&mut a, w.right() - 8.0, w.cy());
            let one = a.st.cfg.look.accent.clone();
            assert!(one.starts_with('#') && a.shown.menu.is_some(), "{one}");
            click(&mut a, w.cx(), w.bottom() - 8.0);
            assert_ne!(a.st.cfg.look.accent, one);
            let b = spot(&a, &|x| matches!(x, Act::Hex));
            click(&mut a, b.cx(), b.cy());
            assert!(a.st.hex && a.shown.menu.is_some() && a.st.field == Some(Field::Accent));
            "#33cc99".chars().for_each(|c| a.input(Ev::Char(c)));
            run(&mut a, 500);
            assert_eq!(a.st.cfg.look.accent, "#33cc99");
            a.input(Ev::Key(0x1B));
            run(&mut a, 300);
            assert!(a.shown.menu.is_none() && !a.st.hex && a.st.field.is_none() && a.st.wheel_pic.borrow().is_none());

            // Something has to be fetched for a file first: Cancel takes the question away.
            a.wheel_ask(vec![vitral_core::wheel::Engine::WordCraft], vitral_core::wheel::Do::Zip, vec![]);
            run(&mut a, 400);
            let b = spot(&a, &|x| matches!(x, Act::None));
            click(&mut a, b.cx(), b.cy());
            assert!(a.shown.menu.is_none() && a.panel().is_none());

            // The settings are in the dock, and a press on the player of the desktop, which lies under all
            // windows, never lands on what the settings have at that point.
            a.st.cfg.widgets.music = true;
            a.open(What::Settings(Page::Look), Some(a.st.main), None);
            run(&mut a, 1500);
            let own = a.screens[n].own().expect("the settings have a window of their own");
            assert!(a.st.wins.iter().any(|w| w.hwnd == own));
            let s = a.screens[n].surface(Slot::Own).unwrap().rect;
            let (x, y) = px(s.cx(), s.cy());
            a.input(Ev::Move(own, x, y));
            assert_eq!(a.screens[n].hit(s.cx(), s.cy()).map(|p| p.0), Some(Slot::Own));
            let under = a.screens[n].under().expect("something on the desktop");
            a.input(Ev::Move(under, x, y));
            assert_ne!(a.screens[n].hit(s.cx(), s.cy()).map(|p| p.0), Some(Slot::Own));
            a.leave();
        }
    }

    /// What an island shows is behind the gear of its tile, that of Discord leads to its steps, and they go once it is
    /// connected. Run it alone, with `VITRAL_HOME` at an empty folder.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_gears_of_the_islands_lead_somewhere() {
        use crate::surface::Place;
        use vitral_core::config::Part;
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    let _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            a.st.cfg.bar.order.extend([Island::Cpu, Island::Github, Island::Discord]);
            run(&mut a, 1500);
            let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
            let k = a.screens[n].scale;
            a.open(What::Settings(Page::Islands), Some(a.st.main), None);
            // Only the tiles, so that all of them are in sight.
            a.st.drafts.insert(Field::Setting, TextBox::new(tr("If you want them")));
            a.dirty |= topic::EDIT;
            run(&mut a, 1200);
            let click = |a: &mut App, slot: Slot, what: &str, f: &dyn Fn(&Act) -> bool| {
                let all = (0..600).flat_map(|i| [Place::Body(i), Place::Chrome(i)]);
                let r = all.filter_map(|p| a.screens[n].spot(slot, p)).find(|s| f(&s.0.act)).unwrap_or_else(|| panic!("no {what} among {:?}", (0..600).filter_map(|i| a.screens[n].spot(slot, Place::Body(i))).map(|s| s.0.label.clone()).collect::<Vec<_>>())).1;
                let h = if slot == Slot::Own { a.screens[n].own().unwrap() } else { a.screens[n].input };
                let (x, y) = ((r.cx() * k) as i32, (r.cy() * k) as i32);
                a.input(Ev::Press(h, Button::Left, x, y));
                a.settle();
                a.input(Ev::Release(h, Button::Left, x, y));
                a.settle();
                run(a, 400);
            };
            let gear = |i: Island| move |x: &Act| matches!(x, Act::Open(What::Menu(Menu::Island(j))) if *j == i);
            click(&mut a, Slot::Own, "gear", &gear(Island::Cpu));
            assert_eq!(a.shown.menu.as_ref().map(|m| &m.what), Some(&What::Menu(Menu::Island(Island::Cpu))));
            let has = |a: &App| (a.st.cfg.bar.has(Part::Cpu), a.st.cfg.bar.has(Part::Gpu));
            // The last of the three: only the graphics.
            let menu = a.screens[n].surface(Slot::Menu).unwrap();
            let last = menu.page.out.spots.last().unwrap().r.offset(menu.rect.x, menu.rect.y);
            let (h, x, y) = (a.screens[n].input, (last.cx() * k) as i32, (last.cy() * k) as i32);
            a.input(Ev::Press(h, Button::Left, x, y));
            a.settle();
            a.input(Ev::Release(h, Button::Left, x, y));
            run(&mut a, 300);
            assert_eq!(has(&a), (false, true));
            assert!(a.shown.menu.is_some(), "it stays, to see what it does");
            a.input(Ev::Key(0x1B));
            run(&mut a, 300);
            assert!(a.shown.menu.is_none());

            // A name is typed there, and counts when the menu goes.
            click(&mut a, Slot::Own, "gear", &gear(Island::Github));
            click(&mut a, Slot::Menu, "field", &|x| matches!(x, Act::Field(Field::Github)));
            assert_eq!(a.st.field, Some(Field::Github));
            "octocats".chars().for_each(|c| a.input(Ev::Char(c)));
            a.input(Ev::Key(0x08));
            a.input(Ev::Key(0x0D));
            assert!(a.shown.menu.is_none());
            run(&mut a, 200);
            assert_eq!((a.st.cfg.feeds.github.as_str(), a.st.field), ("octocat", None));

            // Discord has its steps on a page of its own.
            let steps = |x: &Act| matches!(x, Act::Steps(Field::Discord));
            click(&mut a, Slot::Own, "gear", &steps);
            assert!(a.page == Page::Links && a.st.steps == Some(Field::Discord));
            a.st.drafts.insert(Field::Setting, TextBox::new(""));
            a.dirty |= topic::EDIT;
            run(&mut a, 400);
            // Without the number of the app nobody is asked.
            a.link_discord();
            assert!(!a.st.discord.waiting && a.st.steps.is_some());
            click(&mut a, Slot::Own, "button", &steps);
            assert_eq!(a.st.steps, None);
            click(&mut a, Slot::Own, "button", &steps);
            a.message(Msg::Discord(os::discord::Event::Linked(Err(os::discord::Trouble::Redirect))));
            assert!(a.st.steps.is_some(), "what went wrong is told there");
            a.message(Msg::Discord(os::discord::Event::Linked(Ok(true))));
            assert!(a.st.steps.is_none() && a.st.discord.linked);
            run(&mut a, 400);
            let left = (0..600).filter_map(|i| a.screens[n].spot(Slot::Own, Place::Body(i))).filter(|s| matches!(s.0.act, Act::DiscordIn | Act::DiscordOut)).map(|s| s.0.label.clone()).collect::<Vec<_>>();
            assert_eq!(left, [tr("Disconnect")]);
            a.leave();
        }
    }

    /// What the tour has a button for opens, and the tour stays. Run it alone, with `VITRAL_HOME` at a folder of its own.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_buttons_of_the_tour_open_something() {
        use windows::Win32::System::Threading::GetCurrentThreadId;
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            let run = |a: &mut App, ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    a.settle();
                    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(4));
                }
            };
            run(&mut a, 2500);
            let guide = crate::views::welcome::GUIDE;
            a.open(What::Welcome(guide), None, None);
            run(&mut a, 400);
            for t in [Try::Home, Try::Quick, Try::Notes, Try::Start, Try::Clips, Try::Windows, Try::Menu] {
                let at = crate::acts::At { monitor: a.st.main, ..a.keyboard() };
                a.act(Act::Try(t), at);
                run(&mut a, 350);
                assert!(a.panel().is_some() || a.shown.menu.is_some(), "{t:?}");
                assert_eq!(a.welcome().map(|w| w.0), Some(guide), "{t:?}");
                a.close(false);
                a.close_menu();
                run(&mut a, 150);
            }
            let at = a.keyboard();
            a.act(Act::Chapter(2), at);
            assert_eq!(a.st.chapter, 2);
            a.leave();
        }
    }

    /// Everything is opened and put away twice: what each step holds up the thread, and what stays in memory. Run it
    /// alone, with `VITRAL_HOME` at a folder of its own, and compare two versions one right after the other.
    #[test]
    #[ignore = "needs a desktop"]
    fn opening_everything_leaves_little_behind() {
        use windows::Win32::System::ProcessStatus::*;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId};
        std::env::var("VITRAL_HOME").expect("a folder of its own");
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let memory = |what: &str| {
                let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
                GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, m.cb).unwrap();
                eprintln!("{what}: {} MB reserved, {} MB in use", m.PrivateUsage >> 20, m.PrivateWorkingSetSize >> 20);
                m.PrivateUsage >> 20
            };
            let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
            // How long the thread was busy, the longest piece of it.
            let run = |a: &mut App, ms: u64| {
                let (end, mut worst) = (Instant::now() + Duration::from_millis(ms), Duration::ZERO);
                while Instant::now() < end {
                    let t = Instant::now();
                    a.settle();
                    worst = worst.max(t.elapsed());
                    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
                    a.turn();
                    std::thread::sleep(Duration::from_millis(4));
                }
                worst.as_secs_f32() * 1000.0
            };
            a.st.model.set(true);
            run(&mut a, 8000);
            memory("start");
            let mut all = vec![What::Home, What::Notes, What::Players, What::Graphics, What::Start, What::Clips, What::Quick(Quick::Main), What::Quick(Quick::Hidden), What::Weather, What::User];
            all.extend(Page::ALL.map(What::Settings));
            let mut after = vec![];
            for round in 0..3 {
                // The last time right after everything was let go of: that must not be felt.
                if round == 2 {
                    util::rest();
                    memory("at rest");
                }
                let mut took = vec![];
                for w in &all {
                    let main = a.st.main;
                    a.open(w.clone(), Some(main), None);
                    took.push((run(&mut a, 450), format!("{w:?}")));
                    if !matches!(w, What::Settings(_)) {
                        a.close(false);
                        run(&mut a, 250);
                    }
                }
                a.leave_window();
                eprintln!("round {round}: {:.0} ms in all; {}", took.iter().map(|t| t.0).sum::<f32>(), took.iter().map(|(t, w)| format!("{w} {t:.0}")).collect::<Vec<_>>().join(", "));
                memory("used");
                run(&mut a, if round == 2 { 100 } else { 6500 });
                after.push(memory("put away"));
            }
            assert!(after[1] < after[0] + 12, "it grows with every round: {after:?}");
            a.leave();
        }
    }
}

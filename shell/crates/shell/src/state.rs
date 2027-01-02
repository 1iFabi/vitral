//! Everything the interface can show, and everything it can ask for.
use vitral_compose::Bitmap;
use vitral_core::agents::{Agent, Phase};
use vitral_core::color::{Color, Palette};
use vitral_core::config::{Agents, AppsOn, Combo, Config, Cut, Island, Kind, Part, Refused, SwitchStyle};
use vitral_core::date::Date;
use vitral_core::edit::TextBox;
use vitral_core::feeds::{Town, Weather};
use vitral_core::i18n::tr;
use vitral_core::ics::Event;
use vitral_core::release::{Release, Version};
use vitral_core::stash::{Sort, Stash};
use vitral_core::store::{OwnEvent, ScreenTime, Todo};
use vitral_core::tasks::Task;
use vitral_core::usage::Plan;
use vitral_core::wheel::{By, Do, Engine, Mode, Office};
use vitral_platform as os;
use vitral_platform::image::Pixels;
pub use vitral_platform::share::Source;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// Only what was notified.
    Notes,
    /// Only the time and the calendar.
    /// Everything that plays.
    Players,
    /// The song, on the desktop.
    Music,
    /// The slit on the desktop that leads to the wallpapers; whether it has risen.
    Nook(bool),
    /// The work of the graphics card.
    Graphics,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    /// What can be done with the files that are being dragged.
    Wheel,
    /// The file that is picked on the desktop or in a folder.
    Peek,
    Quick(Quick),
    /// One piece of that, and whether it is open.
    Bead(Bead, bool),
    Widget(Island),
    /// What to share in the call; whether that was asked in its panel, and one can go back there.
    Share(bool),
    Weather,
    /// The folders of the user, from their picture.
    User,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    /// A key of the shortcut that is being pressed, and whether it is still held.
    Cap(u16, bool),
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    /// Only what runs in the background.
    Hidden,
    /// Which of those icons stay on the bar; whether that was asked from `Hidden`.
    Tray(bool),
    /// As `Main`, with one of the pieces open.
    Open(Bead),
    /// One piece and nothing else: what its own icon on the bar opens.
    Only(Bead),
}
impl Quick {
    /// Which piece is open, if this is shown as separate pieces and not as one panel.
    pub fn column(self) -> Option<Option<Bead>> {
        match self {
            Quick::Main => Some(None),
            Quick::Open(b) => Some(Some(b)),
            Quick::Hidden | Quick::Tray(_) | Quick::Only(_) => None,
        }
    }
    /// What can be seen of a piece that is open, among the others or alone.
    pub fn piece(self) -> Option<Bead> {
        match self {
            Quick::Open(b) | Quick::Only(b) => Some(b),
            _ => None,
        }
    }
}

/// A piece of glass of the quick settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bead {
    Sound,
    Light,
    Net,
    Power,
    Quiet,
    // Switches, side by side.
    Saver,
    Night,
    // The small tools: a click does it, there is nothing to open.
    Shot,
    Picker,
    Access,
    Settings,
    // Halves of `Net`, which are only shown alone.
    Wifi,
    Bluetooth,
}
impl Bead {
    /// Those of the quick settings, in the order they are shown, which never changes.
    pub const ALL: [Bead; 11] = [Bead::Sound, Bead::Light, Bead::Net, Bead::Power, Bead::Quiet, Bead::Saver, Bead::Night, Bead::Shot, Bead::Picker, Bead::Access, Bead::Settings];
    /// How many of them open.
    pub const PIECES: usize = 5;
    /// And how many are switches.
    pub const SWITCHES: usize = 2;
}

/// Something that can be taken off the bar.
#[derive(Clone, Debug, PartialEq)]
pub enum Off {
    Island(Island),
    Part(Part),
    /// The icon of a program in the background.
    Tray(String),
}
impl Off {
    pub fn menu(self) -> Act {
        Act::Open(What::Menu(Menu::Off(self)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first, too.
    Ask(Session),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    /// Asks before these are downloaded, for what was to be done with the files.
    Fetch(Vec<Engine>, Do, Vec<String>),
    File(String),
    /// Takes one thing off the bar, or its island to the other edge.
    Off(Off),
    Power,
    /// Of the music on the desktop.
    Music,
    /// Any colour for the interface.
    Colour,
    /// What an island shows.
    Island(Island),
    /// Of the desktop itself.
    Desk(Desk),
    /// When the music is to stop.
    Sleep,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

/// The menu of the desktop, and what is further in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desk {
    Main,
    View,
    Sort,
    New,
    /// What is wanted less often.
    More,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Islands,
    Home,
    Music,
    Alerts,
    Search,
    Tools,
    Keys,
    Ai,
    /// Other programs and services that have to be connected first.
    Links,
}
impl Page {
    pub const ALL: [Page; 12] = [
        Page::General,
        Page::Look,
        Page::Bar,
        Page::Islands,
        Page::Home,
        Page::Music,
        Page::Alerts,
        Page::Search,
        Page::Tools,
        Page::Keys,
        Page::Ai,
        Page::Links,
    ];
}

/// What has a page of its own behind `Page::Tools`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// The Windows key.
    Start,
    /// Alt+Tab.
    Tabs,
    Tiles,
    Pin,
    Snap,
    Wheel,
    Clips,
    Walls,
    Volume,
    Tasks,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

/// What is known from Spotify's own service.
#[derive(Clone, Debug, Default)]
pub struct Spotify {
    pub linked: bool,
    /// The browser has been asked.
    pub waiting: bool,
    pub trouble: Option<os::spotify::Trouble>,
    /// The songs to come, once they are known.
    pub queue: Option<Vec<vitral_core::spotify::Next>>,
}

/// What is known from Discord's own program.
#[derive(Clone, Debug, Default)]
pub struct Discord {
    pub linked: bool,
    /// The user is being asked, in Discord.
    pub waiting: bool,
    pub trouble: Option<os::discord::Trouble>,
    pub call: Option<vitral_core::discord::Call>,
    pub share: Sharing,
}

/// Something that can be shown to the others in the call.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub source: Source,
    pub name: String,
    /// Of the desktop on that screen, or the id of the app.
    pub picture: String,
}
/// What the others in the call are shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sharing {
    pub on: bool,
    /// Not known if it was begun in Discord itself.
    pub what: Option<Goal>,
    /// What is on its way.
    pub next: Option<Goal>,
    pub ends: bool,
}
impl Sharing {
    pub fn busy(&self) -> bool {
        self.next.is_some() || self.ends
    }
    pub fn seen(&self) -> bool {
        self.on || self.next.is_some()
    }
    pub fn goal(&self) -> Option<&Goal> {
        self.next.as_ref().or(self.what.as_ref())
    }
}

/// Whether this can be the number of an app at Discord or at Spotify.
pub fn app_id(f: Field, s: &str) -> bool {
    let s = s.trim();
    match f {
        Field::Discord => (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()),
        _ => s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()),
    }
}

/// What is under the song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SongTab {
    /// The songs to come.
    #[default]
    Next,
    Words,
    Mix,
    Heard,
}

/// When the music stops by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Sleep {
    At(Instant),
    /// When this song is over.
    Song(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    /// The client id of the app at Spotify.
    Spotify,
    /// The same at Discord.
    Discord,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The name of a group in the switcher.
    Group,
    /// The search in what was copied.
    Clips,
    /// The search in the settings.
    Setting,
    /// The number of a colour.
    Accent,
    /// Not for text: the next keys pressed are the new shortcut.
    Cut(Cut),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    /// The same on a part of the song: from where to where, in thousandths of it.
    Part(u16, u16),
    /// In the film that is looked at.
    Peek,
    Sheer,
    /// The colour of the interface, on a wheel.
    Wheel,
    IconSize,
    /// How long the messages of an app stay; without a name, those of all others.
    Told(String),
    /// How loud somebody in the call is, by their id.
    Person(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// What can be done with a file that is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekDo {
    /// So many pages on.
    Page(i32),
    Play,
    Mute,
}
#[derive(Clone, Debug, PartialEq)]
pub enum PeekKind {
    /// Its size in the file.
    Picture((u32, u32)),
    Page { at: u32, all: u32 },
    Text(Vec<String>),
    Film,
    Sound,
    Other,
}
/// A file that is looked at without opening it.
pub struct Peek {
    pub path: String,
    pub name: String,
    pub type_name: String,
    pub dir: bool,
    pub away: bool,
    pub bytes: u64,
    pub changed: i64,
    pub kind: PeekKind,
    /// The picture itself, the page, the poster or the icon.
    pub picture: Option<Rc<Bitmap>>,
    pub film: Option<os::viewer::Viewer>,
    pub surface: Option<windows::UI::Composition::ICompositionSurface>,
    pub playing: bool,
    pub muted: bool,
    /// Where the finger is on the line of the film, in seconds.
    pub held: Option<f64>,
    /// The page that is on its way.
    pub coming: Option<u32>,
    /// Of the screen it is on.
    pub scale: f32,
    pub letters: Rc<vitral_compose::painter::Shared>,
    pub heights: RefCell<(f32, Vec<(f32, f32)>)>,
}
impl Peek {
    pub fn new(f: os::peek::File, scale: f32, letters: Rc<vitral_compose::painter::Shared>) -> Peek {
        use os::peek::Body;
        let (kind, picture, film) = match f.body {
            Body::Picture(p, s) => (PeekKind::Picture(s), Some(p), None),
            Body::Page(p, at, all) => (PeekKind::Page { at, all }, Some(p), None),
            Body::Text(t) => (PeekKind::Text(t.trim_end().lines().map(String::from).collect()), None, None),
            Body::Film(m, p) => (PeekKind::Film, p, Some(m)),
            Body::Sound(m, p) => (PeekKind::Sound, p, Some(m)),
            Body::Other(p) => (PeekKind::Other, p, None),
        };
        Peek {
            path: f.path,
            name: f.name,
            type_name: f.kind,
            dir: f.dir,
            away: f.away,
            bytes: f.bytes,
            changed: f.changed,
            kind,
            picture: picture.map(|p| Bitmap::new(p.w, p.h, p.bgra)),
            film,
            surface: None,
            playing: false,
            muted: false,
            held: None,
            coming: None,
            scale,
            letters,
            heights: Default::default(),
        }
    }
    pub fn now(&self) -> f64 {
        self.held.or(self.film.as_ref().map(|f| f.at())).unwrap_or(0.0)
    }
    /// Where each paragraph of a text is at this width, and how tall.
    pub fn heights(&self, w: f32) -> std::cell::Ref<'_, Vec<(f32, f32)>> {
        if self.heights.borrow().0 != w {
            let lines = if let PeekKind::Text(t) = &self.kind { &t[..] } else { &[] };
            *self.heights.borrow_mut() = (w, crate::views::peek::measure(&self.letters, lines, w));
        }
        std::cell::Ref::map(self.heights.borrow(), |h| &h.1)
    }
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    /// Show this of the tour where it really is.
    Try(Try),
    /// To this chapter of the tour.
    Chapter(usize),
    /// The volume in the music on the desktop: show it, or put it away.
    Mixer,
    /// So many hundredths louder, or quieter.
    Louder(i32),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    /// Something the Control Panel offers, by its id there.
    Control(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    Uninstall(String),
    /// Download these programs, and do what they are needed for.
    Fetch(Vec<Engine>, Do, Vec<String>),
    Unfetch(Engine),
    /// Do this to these files, which lie where they are.
    Work(Do, Vec<String>),
    HideApp(String),
    /// An island to the other edge: to the bottom if it is so.
    Carry(Island, bool),
    /// The number of the colour on the wheel, to be seen and typed, or away again.
    Hex,
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    /// Give this group of the switcher another name.
    Rename(String),
    NewGroup,
    /// Put the settings away without closing them.
    Minimise,
    Media(os::media::Cmd),
    /// Bring the app that plays to the front.
    Player(String),
    Timer(i64),
    Focus,
    /// For so many minutes.
    FocusFor(i64),
    TimerPause,
    TimerStop,
    Tab(Tab),
    SongTab(SongTab),
    /// The page of a tool in the settings, or all of them.
    Tool(Option<Tool>),
    /// In the settings: the islands with a maximised window, or those of the desktop.
    Isles(bool),
    /// Stop the music in so many minutes; 0: after this song; `None`: not at all.
    Sleep(Option<u64>),
    HeardClear,
    /// Ask the user for Spotify's list of the songs to come, or stop asking for it.
    SpotifyIn,
    SpotifyOut,
    /// Go on to this one of them.
    SpotifyPlay(usize, String),
    /// A song that was heard: title and artist.
    SpotifyAgain(String, String),
    /// Ask the user, in Discord, to let us in, or give that up.
    DiscordIn,
    DiscordOut,
    /// How to connect Discord or Spotify, by the field for the number of its app: on its page, or put away if it is there.
    Steps(Field),
    /// In the call: be silent, hear nothing, or leave it.
    CallMute(bool),
    CallDeafen(bool),
    CallLeave,
    /// Show this to the others in the call, or nothing any more.
    Share(Source),
    ShareStop,
    /// To the window of this app, or start it.
    Show(String),
    /// Show what is new in one of the user's folders, or in none.
    Folder(Option<os::apps::Folder>),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    /// Copy the words in a picture.
    Words(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mute,
    MuteMic(bool),
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Saver(bool),
    Night(bool),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    /// The fan of wallpapers.
    Walls,
    /// The wallpaper that was there before.
    WallsBack,
    ScreenDay(i64),
    Url(String),
    /// Something for the desktop to do.
    Desk(os::desktop::Cmd),
    /// In a folder, or on the desktop.
    Terminal(Option<std::path::PathBuf>),
    /// Show this folder in Orca, or make a new workspace of it there.
    Orca(std::path::PathBuf, bool),
    /// Show this folder in T3 Code.
    T3(std::path::PathBuf),
    Reveal(String),
    /// Look for this in Arke.
    Arke(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    ClaudeSetup,
    Peek(PeekDo),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    /// End this copy and start it again.
    Again,
    /// End this copy and install it with what was chosen.
    Install,
    /// Open the installer, to choose again.
    Setup,
    /// The Task Manager.
    Tasks,
    RestartExplorer,
    /// Everything out of the way, or back.
    Desktop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    /// Show this file in its folder.
    File(String),
}

/// The wheel for files, while they are being dragged.
pub struct Disc {
    pub mode: Mode,
    pub files: Vec<String>,
    /// Their endings, each once.
    pub ends: Vec<String>,
    pub offers: Vec<Do>,
    /// The one pointed at, and where the colour is on its way there, counted in places.
    pub hot: Option<usize>,
    pub turn: f32,
    /// The programs for what Windows cannot do that are there.
    pub here: Vec<Engine>,
    pub office: Office,
}
impl Disc {
    pub fn new(mode: Mode, files: Vec<String>, here: Vec<Engine>, office: Office) -> Disc {
        // A folder has no ending, whatever it is called.
        let mut ends: Vec<String> = files.iter().map(|f| if std::path::Path::new(f).is_dir() { String::new() } else { vitral_core::wheel::ending(f) }).collect();
        ends.sort();
        ends.dedup();
        let mut offers = vitral_core::wheel::offers(mode, &ends);
        offers.retain(|o| *o != Do::Join || files.len() > 1);
        Disc { mode, offers, files, ends, hot: None, turn: 0.0, here, office }
    }
    /// What has to be downloaded first.
    pub fn fetches(&self, o: Do) -> Vec<Engine> {
        let needs = |e: &Engine| self.ends.iter().any(|end| vitral_core::wheel::by(o, end, self.office) == By::Engine(*e));
        Engine::ALL.into_iter().filter(|e| !self.here.contains(e) && needs(e)).collect()
    }
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
    /// Nothing was said since it was taken.
    pub latest: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    Idle,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,
    /// The file with their picture.
    pub face: Option<String>,
    /// The shortcut that is being pressed or was just now.
    pub chord: os::chord::Chord,
    /// It began on the desktop.
    pub chord_desk: bool,
    /// Screens with a maximised window.
    pub wide: Vec<isize>,
    /// Those of them where the islands go down whatever was chosen: windows side by side, or our own settings.
    pub kept_low: Vec<isize>,
    /// Where on the wheel of colours the pointer was last, and whether the number is shown.
    pub wheel: (f32, f32),
    pub hex: bool,
    /// The wheel itself, while it is open.
    pub wheel_pic: RefCell<Option<Rc<Bitmap>>>,
    /// The small one that leads to it. Not in a `thread_local`: let go of after everything else, it ended the program with an error.
    pub wheel_small: std::cell::OnceCell<Rc<Bitmap>>,
    /// The island on the pointer, and whether it would stay beside the apps if it were let go now.
    pub carried: Option<(Island, bool)>,

    pub apps: Vec<os::apps::App>,
    /// What the Control Panel offers to do: its id there, and its name.
    pub controls: Vec<(String, String)>,
    pub wins: Vec<os::wins::Win>,
    /// The settings, when they are open: how many windows are in front of them, and what they are as one.
    pub sheet: Option<(usize, os::wins::Win)>,
    /// Something maximised lies over them.
    pub sheet_covered: bool,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// What is being held over the dock to be pinned there. It already has its place among the others.
    pub guests: Option<Vec<String>>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<vitral_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>)>,
    /// The covers of all players, by their key.
    pub covers: HashMap<u64, (Arc<Pixels>, Rc<Bitmap>)>,
    /// The words of the song, if they are wanted and known.
    pub lyrics: Vec<vitral_core::lyrics::Line>,
    /// Its words are on their way.
    pub asking: bool,
    pub song_tab: SongTab,
    /// The one whose page is open on `Page::Tools`.
    pub tool: Option<Tool>,
    /// The islands with a maximised window are being chosen, not those of the desktop.
    pub isles_window: bool,
    pub spotify: Spotify,
    pub discord: Discord,
    /// Where the screens are, in the order in which Discord counts them.
    pub views: Vec<(i32, i32, i32, i32)>,
    /// The island that was held down until it came loose, on that screen.
    pub loose: Option<(isize, Island)>,
    /// Whose steps are open among the connections.
    pub steps: Option<Field>,
    /// The folder that is open in the panel of the user, and what is new in it once it has been read.
    pub folder: Option<os::apps::Folder>,
    pub files: Option<Vec<(String, String)>>,
    pub heard: Vec<vitral_core::heard::Song>,
    pub sleep: Option<Sleep>,
    pub levels: [f32; os::audio::BANDS],
    /// The volume is open in the music on the desktop.
    pub mixer: bool,
    pub sound: os::audio::Sound,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    /// Energy saver, which a PC without a battery has as well.
    pub saver: bool,
    /// Night light, as it was when the quick settings were opened.
    pub night: Option<bool>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    /// How the desktop stood when its menu was opened.
    pub desk: os::desktop::State,
    /// There was a wallpaper to go back to then.
    pub walls_back: bool,
    /// The screen where the pointer is on the bars of the music, which make room for its keys.
    pub keys: Option<isize>,
    pub cpu: VecDeque<f32>,
    pub gpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// Longer ones that a shorter one came over. They come back for what is left of their time.
    pub under: Vec<Toast>,
    /// Who sends notifications: id and name.
    pub senders: Vec<(String, String)>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    /// The screen on which the pill shows all of a long notice.
    pub unrolled: Option<isize>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    /// What was downloaded for the wheel.
    pub engines: Vec<Engine>,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    /// The bar is being painted small, for the settings: nothing is maximised there.
    pub model: std::cell::Cell<bool>,
    /// A made-up day for the settings, for as long as they are open.
    pub sample: RefCell<Option<Box<State>>>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    /// The last keys pressed for a shortcut, and why they were not taken.
    pub refused: Option<(Combo, Refused)>,
    /// What is held while new keys are asked for, in the order in which it was pressed.
    pub holding: Vec<u32>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    /// The first of the results that can be seen.
    pub first: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    /// The same windows in the same order, if they are shown in groups.
    pub switch_groups: Vec<Group>,
    /// Where the user has put windows, until they are closed.
    pub switch_put: HashMap<isize, String>,
    /// Groups made since the switcher was opened: they are there without windows too.
    pub switch_new: Vec<String>,
    /// The window that is being carried to another group, and the one under it; `+` is the button for a new one.
    pub switch_move: Option<(isize, Option<String>)>,
    /// The group whose name is being written.
    pub renaming: Option<String>,
    pub peek: Option<Peek>,
    pub disc: Option<Disc>,
    /// The icon it came out of and goes back to, in pixels of the desktop.
    pub peek_at: Option<vitral_core::Rect>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    /// What Windows calls the screens that are there.
    pub displays: Vec<(String, isize)>,
    pub claude_ready: bool,
    pub autostart: bool,
    /// The program that opens folders is Arke, which can search too.
    pub arke: Option<String>,
    /// Not installed yet: the welcome is where that happens, and nothing is written down before.
    pub setup: bool,
    /// The page of the installer from which one went to the summary.
    pub asked_at: u8,
    /// How far the tour is.
    pub chapter: usize,
}

/// Something the tour opens where it really is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Try {
    Home,
    Quick,
    Notes,
    Start,
    Windows,
    Menu,
    Walls,
    Tasks,
    Clips,
    Snap,
}

/// What goes on in a window: who or what it is, what is said, how many more there are, and whether somebody waits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    pub who: String,
    pub words: String,
    pub more: usize,
    pub waits: bool,
}
/// Some windows of the switcher that belong together.
pub struct Group {
    pub key: String,
    pub name: String,
    pub wins: Vec<isize>,
}
/// What a group is called as long as nobody has given it a name.
pub fn group_name(key: &str) -> &str {
    match vitral_core::groups::kind_of(key) {
        Some(Kind::Work) => tr("Work"),
        Some(Kind::Talk) => tr("Talk"),
        Some(Kind::Media) => tr("Music and video"),
        Some(Kind::System) => tr("Files and system"),
        Some(Kind::Other) => tr("Others"),
        None if key.starts_with('+') => tr("New group"),
        None => key.trim_start_matches(':'),
    }
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = vitral_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: cfg.look.palette(true, accent),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            face: None,
            chord: Default::default(),
            chord_desk: false,
            wide: vec![],
            kept_low: vec![],
            wheel: (0.0, 0.0),
            hex: false,
            wheel_pic: RefCell::default(),
            wheel_small: Default::default(),
            carried: None,
            apps: vec![],
            controls: vec![],
            wins: vec![],
            sheet: None,
            sheet_covered: false,
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            guests: None,
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            covers: Default::default(),
            lyrics: vec![],
            asking: false,
            song_tab: SongTab::Next,
            tool: None,
            isles_window: false,
            spotify: Spotify::default(),
            discord: Discord::default(),
            loose: None,
            views: vec![],
            steps: None,
            folder: None,
            files: None,
            heard: vec![],
            sleep: None,
            levels: Default::default(),
            mixer: false,
            sound: Default::default(),
            net: Default::default(),
            battery: None,
            saver: false,
            night: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            gpu: Default::default(),
            desk: Default::default(),
            walls_back: false,
            keys: None,
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            under: vec![],
            senders: vec![],
            code: None,
            shot: None,
            unrolled: None,
            volume_until: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            engines: vec![],
            wallpaper: None,
            wallpapers: vec![],
            model: Default::default(),
            sample: Default::default(),
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            refused: None,
            holding: vec![],
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            first: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            switch_groups: vec![],
            switch_put: HashMap::new(),
            switch_new: vec![],
            switch_move: None,
            renaming: None,
            peek: None,
            disc: None,
            peek_at: None,
            monitor: 0,
            main: 0,
            displays: vec![],
            claude_ready: false,
            autostart: false,
            arke: None,
            setup: false,
            asked_at: 0,
            chapter: 0,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use vitral_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        vitral_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// Choose one of the results and have it in view.
    pub fn pick(&mut self, i: usize) {
        let rows = crate::views::start::ROWS;
        self.selected = i.min(self.results.len().saturating_sub(1));
        self.first = self.first.clamp((self.selected + 1).saturating_sub(rows), self.selected).min(self.results.len().saturating_sub(rows));
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    /// The colour that was chosen; without one, that of the wallpaper or of Windows.
    pub fn accent_now(&self) -> Color {
        Color::parse(&self.cfg.look.accent).unwrap_or(self.accent)
    }
    /// Whether an app that sends notifications is open: with a window, or with an icon in the tray.
    pub fn is_open(&self, id: &str, name: &str) -> bool {
        let named = name.to_lowercase();
        self.wins.iter().any(|w| w.aumid == id || self.owner.get(&w.hwnd).is_some_and(|o| o == id || self.app_name(o).to_lowercase() == named)) || self.tray.iter().any(|t| t.tip.to_lowercase().contains(&named))
    }
    /// Which app a player is, if that is beyond doubt.
    pub fn player_app(&self, source: &str) -> Option<&str> {
        let windows = self.wins.iter().filter_map(|w| Some((self.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
        vitral_core::tasks::media_owner(source, windows).or_else(|| {
            let apps: Vec<_> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
            vitral_core::tasks::media_owner(source, apps.iter().map(|a| (a.0, a.0, a.1)))
        })
    }
    pub fn player_name(&self, source: &str) -> String {
        self.app_name(self.player_app(source).unwrap_or(source))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    /// The name under which something is kept on the bar.
    pub fn pin_of(&self, s: &vitral_core::tasks::Shortcut) -> String {
        let apps: Vec<_> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        vitral_core::tasks::to_pin(s, &apps)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    pub fn screen_goal(&self, n: usize) -> Option<Goal> {
        let (x, y, w, h) = self.views.get(n.checked_sub(1)?)?;
        Some(Goal { source: Source::Screen(n), name: tr("Screen {}").replace("{}", &n.to_string()), picture: format!("{}{x},{y},{w},{h}", crate::icons::SCREEN) })
    }
    /// The windows that can be shared: Discord itself is not among them, nor what is put away, which it does not offer.
    pub fn window_goals(&self) -> Vec<Goal> {
        let v: Vec<_> = self.wins.iter().filter(|w| !w.minimized && !os::util::file_stem(&w.exe).to_lowercase().starts_with("discord")).filter_map(|w| Some((w, self.owner.get(&w.hwnd)?))).collect();
        let alone = |id: &String| v.iter().filter(|x| x.1 == id).count() == 1;
        v.iter().map(|(w, id)| Goal { source: Source::Window(w.hwnd), name: if alone(id) { self.app_name(id) } else { w.title.clone() }, picture: id.to_string() }).collect()
    }
    pub fn goal(&self, s: Source) -> Option<Goal> {
        match s {
            Source::Screen(n) => self.screen_goal(n),
            Source::Window(_) => self.window_goals().into_iter().find(|g| g.source == s),
        }
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        vitral_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// Is this the window of the settings, or of the installer?
    pub fn is_own(&self, h: isize) -> bool {
        self.sheet.as_ref().is_some_and(|s| s.1.hwnd == h)
    }
    /// The line of the song that the island shows instead of the title: only while there is something sung.
    pub fn line(&self) -> Option<usize> {
        let t = self.track.as_ref().filter(|t| t.playing && self.cfg.widgets.island)?;
        vitral_core::lyrics::at(&self.lyrics, t.now() + crate::views::music::EARLY).filter(|i| !self.lyrics[*i].words.is_empty())
    }
    /// Let the pill say this now.
    pub fn tell(&mut self, t: Toast) {
        self.under.extend(self.toast.take());
        self.under.retain(|u| u.until > t.until);
        self.toast = Some(t);
        if let Some(s) = &mut self.shot {
            s.latest = false;
        }
    }
    /// These have been said.
    pub fn told(&mut self, over: impl Fn(&Toast) -> bool) {
        self.under.retain(|t| !over(t));
        if self.toast.as_ref().is_some_and(over) {
            self.toast = self.under.pop();
        }
    }
    /// The pointer is on what the pill says: its time begins again. `false`: it says nothing that runs out.
    pub fn hold(&mut self, now: Instant) -> bool {
        let pill = self.pill();
        let (until, time) = match (&mut self.toast, &mut self.code) {
            // The volume only comes over it for a moment.
            (Some(t), _) if t.until > now && matches!(pill, Pill::Toast | Pill::Volume) => (&mut t.until, self.cfg.alerts.time(&t.note.aumid)),
            (_, Some(c)) if pill == Pill::Code => (&mut c.until, self.cfg.alerts.time("")),
            _ => return false,
        };
        *until = (*until).max(now + time);
        true
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let music = self.cfg.bar.has(Part::Music);
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.filter(|s| s.until > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some_and(|s| s.latest || toast.is_none()) {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if music && self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if music {
            // Also with nothing playing: whoever has just installed Vitral would never learn that it is there.
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// The icons shown beside the clock: those chosen here, or else those Windows shows.
    /// An open window, ours included.
    /// A group that nothing belongs to yet. One that was made before and left as it was is that one.
    pub fn new_group(&mut self) -> String {
        let g = &self.cfg.general;
        let used = |k: &String| g.alt_tab_names.contains_key(k) || g.alt_tab_groups.values().chain(self.switch_put.values()).any(|x| x == k);
        let key = (1..).map(|n| format!("+{n}")).find(|k| !used(k)).unwrap();
        if !self.switch_new.contains(&key) {
            self.switch_new.push(key.clone());
        }
        key
    }
    /// This window goes to another group of the switcher.
    pub fn put_in(&mut self, h: isize, group: &str) {
        // The others stay, also if they were only together because of this one.
        self.switch_put.extend(self.switch_groups.iter().flat_map(|g| g.wins.iter().map(|w| (*w, g.key.clone()))));
        self.switch_put.insert(h, group.to_string());
    }
    /// Put the windows of the switcher in groups, if that is wanted. `all`: every one, the latest first. The chosen one stays chosen,
    /// and groups that are there already stay where they are.
    pub fn sort_switch(&mut self, all: &[isize]) {
        use vitral_core::groups::{arrange, folded, Seen};
        let was: Vec<String> = std::mem::take(&mut self.switch_groups).into_iter().map(|g| folded(&g.key)).collect();
        if self.cfg.general.alt_tab_style != SwitchStyle::Groups {
            return;
        }
        let chosen = self.switch.get(self.selected).copied();
        let list: Vec<isize> = all.iter().filter(|h| self.switch.contains(h)).copied().collect();
        let of = |h: &isize| {
            let id = self.owner.get(h).map_or("", |s| s.as_str());
            let w = self.win(*h);
            let put = self.switch_put.get(h).or_else(|| self.cfg.general.alt_tab_groups.get(id));
            (id, self.app_name(id), w.map_or("", |w| w.exe.as_str()), w.map_or("", |w| w.title.as_str()), put.map(|s| s.as_str()))
        };
        let words: Vec<_> = list.iter().map(of).collect();
        let seen: Vec<_> = words.iter().map(|(id, app, exe, title, put)| Seen { id, app, exe, title, put: *put }).collect();
        let group = |(key, v): (String, Vec<usize>)| {
            let name = self.cfg.general.alt_tab_names.get(&folded(&key)).cloned().unwrap_or_else(|| group_name(&key).to_string());
            Group { key, name, wins: v.into_iter().map(|i| list[i]).collect() }
        };
        let mut keys = arrange(&seen);
        let bare: Vec<_> = self.switch_new.iter().filter(|k| !keys.iter().any(|g| g.0 == **k)).map(|k| (k.clone(), vec![])).collect();
        keys.extend(bare);
        let mut groups: Vec<Group> = keys.into_iter().map(group).collect();
        groups.sort_by_key(|g| was.iter().position(|k| *k == folded(&g.key)).unwrap_or(was.len()));
        self.switch_groups = groups;
        self.switch = self.switch_groups.iter().flat_map(|g| g.wins.iter().copied()).collect();
        self.selected = chosen.and_then(|h| self.switch.iter().position(|x| *x == h)).unwrap_or(0);
    }
    /// What goes on in a window, in the words of whoever is behind it.
    pub fn doing(&self, h: isize) -> Option<Doing> {
        let id = self.owner.get(&h)?;
        if self.t3().is_some_and(|a| a.id == *id) {
            if let Some(a) = self.agents.iter().flatten().find(|a| a.phase.waits()) {
                let more = self.agents.iter().flatten().filter(|a| a.phase.waits()).count() - 1;
                return Some(Doing { who: a.title.clone(), words: crate::views::bar::doing(a.phase).into(), more, waits: true });
            }
        }
        let waits = self.attention.contains(&h);
        let notes: Vec<_> = self.notes.iter().filter(|n| self.sender(n) == *id).collect();
        let calls = || waits.then(|| Doing { who: tr("Calls you").into(), waits, ..Default::default() });
        if !waits {
            if let Some(p) = self.players.iter().find(|p| p.playing && self.player_app(&p.app) == Some(id)) {
                let who = if p.title.is_empty() { tr("Is playing").into() } else { p.title.clone() };
                return Some(Doing { who, words: p.artist.clone(), ..Default::default() });
            }
        }
        let Some(n) = notes.iter().max_by_key(|n| n.at) else { return calls() };
        // Whoever wants quiet may be showing the screen to others: nobody's words then.
        if self.cfg.alerts.do_not_disturb || self.cfg.alerts.muted.contains(&n.aumid) || n.title.is_empty() {
            return Some(Doing { who: tr("{} unread").replace("{}", &notes.len().to_string()), waits, ..Default::default() });
        }
        let words = n.body.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Doing { who: n.title.clone(), words, more: notes.len() - 1, waits })
    }
    pub fn win(&self, h: isize) -> Option<&os::wins::Win> {
        self.wins.iter().chain(self.sheet.as_ref().map(|o| &o.1)).find(|w| w.hwnd == h)
    }
    pub fn out_of_tray(&self) -> Vec<String> {
        self.cfg.bar.tray_pins.clone().unwrap_or_else(|| self.tray.iter().filter(|t| t.promoted).map(|t| t.pin_key.clone()).collect())
    }
    /// Is it music from Spotify that plays, or did last?
    pub fn spotify_plays(&self) -> bool {
        self.track.as_ref().is_some_and(|t| vitral_core::spotify::plays_it(&t.app))
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_tells_who_wrote_and_what() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        st.owner.insert(1, "mail".into());
        assert_eq!(st.doing(1), None);
        let note = |id, title: &str, body: &str, at| os::notify::Note { id, app: "Mail".into(), aumid: "mail".into(), title: title.into(), body: body.into(), at, face: None, link: None };
        st.notes = vec![note(1, "Ada", "Old", 10), note(2, "Olek", "Are we on\nfor  tomorrow?", 20)];
        let told = Doing { who: "Olek".into(), words: "Are we on for tomorrow?".into(), more: 1, waits: false };
        assert_eq!(st.doing(1), Some(told.clone()));
        st.attention.insert(1);
        assert_eq!(st.doing(1), Some(Doing { waits: true, ..told }));
        // Quiet: how many, and nobody's words.
        st.cfg.alerts.do_not_disturb = true;
        let quiet = st.doing(1).unwrap();
        assert!(quiet.who.contains('2') && quiet.words.is_empty() && quiet.waits);
        st.notes.clear();
        assert!(st.doing(1).unwrap().waits);
    }
    #[test]
    fn a_window_changes_its_group_and_nobody_else_does() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        st.cfg.general.alt_tab_style = SwitchStyle::Groups;
        st.cfg.general.alt_tab_names.insert(":vitral".into(), "Mine".into());
        let win = |hwnd, exe: &str, title: &str| os::wins::Win { hwnd, exe: exe.into(), title: title.into(), aumid: String::new(), pid: 0, minimized: false, monitor: 0 };
        st.wins = vec![win(1, "spotify.exe", "Song"), win(2, "code.exe", "Vitral - Code"), win(3, "arke.exe", "vitral - Arke"), win(4, "word.exe", "Letter - Word")];
        st.switch = vec![1, 2, 3, 4];
        st.owner = st.wins.iter().map(|w| (w.hwnd, w.exe.clone())).collect();
        let seen = |st: &State| st.switch_groups.iter().map(|g| (g.key.clone(), g.wins.clone())).collect::<Vec<_>>();
        let all = [1, 2, 3, 4];
        st.sort_switch(&all);
        assert_eq!(seen(&st), [("media".into(), vec![1]), (":Vitral".into(), vec![2, 3]), ("work".into(), vec![4])]);
        assert_eq!(st.switch_groups[1].name, "Mine");
        // What was one project of two programs stays one with a single window, and the groups keep their places.
        st.selected = 2;
        st.put_in(3, "work");
        st.sort_switch(&all);
        assert_eq!(seen(&st), [("media".into(), vec![1]), (":Vitral".into(), vec![2]), ("work".into(), vec![3, 4])]);
        assert_eq!((st.switch.clone(), st.selected), (vec![1, 2, 3, 4], 2));
        st.put_in(1, "work");
        st.sort_switch(&all);
        assert_eq!(seen(&st), [(":Vitral".into(), vec![2]), ("work".into(), vec![1, 3, 4])]);
        // A new one is there while it is empty, and only once.
        assert_eq!((st.new_group(), st.new_group()), ("+1".into(), "+1".into()));
        st.sort_switch(&all);
        assert_eq!(seen(&st)[2], ("+1".into(), vec![]));
        st.put_in(2, "+1");
        st.sort_switch(&all);
        assert_eq!(seen(&st), [("work".into(), vec![1, 3, 4]), ("+1".into(), vec![2])]);
        assert_eq!(st.new_group(), "+2");
    }
    #[test]
    fn a_short_message_does_not_end_a_long_one() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        let now = Instant::now();
        let after = |s| now + std::time::Duration::from_secs(s);
        let toast = |id, s| Toast { note: os::notify::Note { id, app: String::new(), aumid: String::new(), title: String::new(), body: String::new(), at: 0, face: None, link: None }, until: after(s), to: To::Sender };
        let shown = |st: &State| st.toast.as_ref().map(|t| t.note.id);
        for (id, s) in [(1, 25), (2, 10), (3, 2), (4, 3)] {
            st.tell(toast(id, s));
        }
        assert_eq!((shown(&st), st.under.len()), (Some(4), 2), "the third was over before the fourth");
        st.told(|t| t.until <= after(3));
        assert_eq!(shown(&st), Some(2));
        st.told(|t| t.until <= after(11));
        assert_eq!(shown(&st), Some(1));
        st.told(|t| t.until <= after(26));
        assert_eq!(shown(&st), None);
        // Pointed at, a message has all of its time again, but none is made shorter.
        st.tell(toast(5, 1));
        let time = st.cfg.alerts.time("");
        assert!(st.hold(now) && st.toast.as_ref().unwrap().until == now + time);
        st.toast.as_mut().unwrap().until = after(90);
        assert!(st.hold(now) && st.toast.as_ref().unwrap().until == after(90));
        st.told(|_| true);
        assert!(!st.hold(now), "nothing to wait for");
        // A screenshot is seen even while a long message is there.
        st.tell(toast(1, 60));
        st.shot = Some(Shot { id: 1, until: after(20), away: false, latest: true });
        assert_eq!(st.pill(), Pill::Shot);
        st.tell(toast(2, 30));
        assert_eq!(st.pill(), Pill::Toast);
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}

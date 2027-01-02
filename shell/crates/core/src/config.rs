//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::{Color, Palette};
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}


choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the dock leaves by itself, and with it what stands beside the apps. The islands at the top do not care.
    Hide { Never, Covered, Always }
);
choice!(
    /// Beside the taskbar of Windows the islands are at the top, where a maximised window has its buttons. `Aside`: they
    /// leave. `Below`: the window begins below them.
    Maximised { Aside, Below }
);
choice!(
    /// Where the islands of the main screen are while a window is maximised there, in the place of the taskbar of Windows.
    /// `Hidden`: nowhere, only the pill comes out for its news.
    Stand { Dock, Top, Hidden }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How a limit of an AI account says when it is back: in how long, or at what time.
    Until { Left, Hour }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// Where the keys of a shortcut are shown while they are pressed.
    ShowKeys { Off, Desktop, Everywhere }
);
choice!(
    /// Where the right button opens our menu.
    MenuOn { Everywhere, Desktop, Folders }
);
choice!(
    /// Whether a film or a song is heard in the preview: if nothing else plays, always, or only when asked.
    PeekSound { Free, Always, Never }
);
choice!(
    /// How much of the screen the preview may take.
    PeekSize { Normal, Small, Large }
);
impl PeekSize {
    pub fn share(self) -> (f32, f32) {
        match self {
            PeekSize::Small => (0.5, 0.58),
            PeekSize::Normal => (0.72, 0.8),
            PeekSize::Large => (0.92, 0.9),
        }
    }
}
choice!(
    /// Alt+Tab. `Grid`: all windows side by side. `Live`: the chosen one is seen where it is, the others in a strip below.
    /// `Groups`: by what they are for. `Glass`: as panes of stained glass over the whole screen.
    SwitchStyle { Grid, Live, Groups, Glass }
);
choice!(
    /// The sounds of ours that can take the place of an app's own.
    Chime { Bells, Crystal, Marimba, Breath, Tap }
);
choice!(
    /// What sort of program one is, for the groups of Alt+Tab.
    Kind { Work, Talk, Media, System, Other }
);
choice!(Glass { Liquid, Live, Wallpaper, Solid });
choice!(
    /// Liquid glass. `Clear`: nearly clear, with its colour and light in the edge. `Early`: the one before it, blurred and more tinted; people see it as
    /// a glass of its own, the frosted one.
    LiquidStyle { Clear, Early }
);
choice!(
    /// How much of its colour clear liquid glass shows in the light theme. `White`: hardly any, as it was until 2.3.3.
    LightGlass { Strong, Soft, White }
);
choice!(
    /// The music on the desktop. `Liquid`: the title is of glass and fills with the colours of the cover as the song goes
    /// on; so do the words. `Classic`: with a line for the song and one for the volume.
    Player { Liquid, Classic }
);
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Es, Fr });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Look {
    /// Liquid glass of the early kind.
    pub fn frosted(&self) -> bool {
        self.glass == Glass::Liquid && self.liquid == LiquidStyle::Early
    }
    pub fn set_glass(&mut self, glass: Glass, frosted: bool) {
        (self.glass, self.liquid) = (glass, if frosted { LiquidStyle::Early } else { LiquidStyle::Clear });
    }
    /// How much colour light glass has; `None`: this one is not made of it.
    pub fn light(&self, dark: bool) -> Option<LightGlass> {
        (!dark && self.glass == Glass::Liquid && self.liquid == LiquidStyle::Clear).then_some(self.light)
    }
    /// How much shows through the glass that is chosen, 0–1. Each kind has its own.
    pub fn sheer(&self) -> f32 {
        let tint = match self.glass {
            Glass::Solid => 0.95,
            Glass::Liquid if !self.frosted() => self.liquid_tint,
            Glass::Liquid => self.tint,
            Glass::Live => self.live_tint.unwrap_or(self.tint),
            Glass::Wallpaper => self.wallpaper_tint.unwrap_or(self.tint),
        };
        (0.95 - tint) / 0.65
    }
    pub fn set_sheer(&mut self, v: f32) {
        let tint = 0.95 - 0.65 * v;
        match self.glass {
            Glass::Solid => {}
            Glass::Liquid if !self.frosted() => self.liquid_tint = tint,
            Glass::Liquid => {
                // Until 2.5 the three had one in common.
                self.live_tint.get_or_insert(self.tint);
                self.wallpaper_tint.get_or_insert(self.tint);
                self.tint = tint;
            }
            Glass::Live => self.live_tint = Some(tint),
            Glass::Wallpaper => self.wallpaper_tint = Some(tint),
        }
    }
    pub fn palette(&self, dark: bool, accent: Color) -> Palette {
        // The strongest tint covers all of it, like solid glass. Clear liquid glass has its colour in the shader and is covered apart.
        let clear = self.glass == Glass::Liquid && !self.frosted();
        let mut p = Palette::new(dark, accent, if clear || self.glass == Glass::Solid { 0.3 } else { 1.0 - self.sheer() * 0.7 });
        p.cover = if clear { 1.0 - self.sheer() } else { 0.0 };
        if matches!(self.light(dark), Some(LightGlass::Strong | LightGlass::Soft)) { p.coloured() } else { p }
    }
}
impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    /// The user's picture.
    User,
    Clock,
    /// The way into the settings.
    Gear,
    /// Who is in the call; only while there is one.
    Discord,
}

impl Island {
    pub const ALL: &'static [Island] =
        &[Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network, Island::Ai, Island::Github, Island::ScreenTime, Island::Wallpaper, Island::User, Island::Clock, Island::Gear, Island::Discord];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub widgets: Widgets,
    pub peek: Peek,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub alt_tab_style: SwitchStyle,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
    /// Our own menu for the right button on the empty desktop.
    pub desktop_menu: bool,
    pub menu_on: MenuOn,
    /// Space shows the file that is picked on the desktop or in a folder.
    pub peek: bool,
    pub show_keys: ShowKeys,
    /// The fan of wallpapers: its key, and its place in the menu of the desktop.
    pub fan: bool,
    /// The wheel that converts files: Shift, Ctrl or Alt while they are dragged.
    pub wheel: bool,
    /// Only the tools: no bar, no capsule, nothing on the screen until one of them is called.
    pub only: bool,
    /// Of those that otherwise belong to the Windows key: Win+S for the search, and the Task Manager.
    pub search_key: bool,
    pub tasks: bool,
    /// Windows stand side by side instead of over each other, with this much between them.
    pub tiles: bool,
    pub tiles_gap: f32,
    /// The islands leave the top to them, as they do for a maximised window.
    pub tiles_top: bool,
    /// Keep the window in front over the others.
    pub pin: bool,
    /// Copy the words in a piece of the screen.
    pub read: bool,
    /// Screenshots of our own instead of those of Windows.
    pub snap: bool,
    /// How wide and how tall the settings were made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<[f32; 2]>,
    /// The shortcuts that were changed.
    pub keys: BTreeMap<Cut, Combo>,
    /// Programs the user has put in another group of Alt+Tab, by app, and the groups that were given a name. See `groups`.
    pub alt_tab_groups: BTreeMap<String, String>,
    pub alt_tab_names: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    pub liquid: LiquidStyle,
    pub light: LightGlass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// The same for clear liquid glass, and for the other two once they have one of their own.
    pub liquid_tint: f32,
    pub live_tint: Option<f32>,
    pub wallpaper_tint: Option<f32>,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    /// Around everything of glass: islands, panels, menus and the music on the desktop.
    pub shadow: bool,
}

choice!(
    /// Which end of the bar something belongs to.
    End { Left, Middle, Right }
);
choice!(
    /// The single things on the bar that can be taken off it. `Previous` and `Next` are only there to read older files.
    /// The last four are the buttons of the call.
    Part { Music, Previous, Next, Cpu, Gpu, Hidden, Weather, Notifications, Network, Bluetooth, Sound, Battery, Quick, Desktop, Bin, Mute, Deafen, Share, Leave }
);
choice!(
    /// How the islands along the top share the room: as they were put, or in one of these ways.
    Balance { Free, Sides, Even, Center }
);
/// Where an island was put: how far from the one before it, counted from that end of the screen.
/// In the middle they are kept from left to right, and the one without a gap is in the very middle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub island: Island,
    pub end: End,
    pub gap: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    /// Of the main screen: what comes before the clock is on the left, the rest on the right.
    pub order: Vec<Island>,
    /// The islands of the main screen that stand beside the apps instead of along the top. Without the place of the
    /// taskbar of Windows all are at the top.
    pub below: Vec<Island>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,

    /// Only in the place of the taskbar of Windows.
    pub hide: Hide,
    /// Only while the dock never hides.
    pub reserve_space: bool,
    /// Only beside the taskbar of Windows.
    pub maximised: Maximised,
    /// A swipe changes it, too.
    pub stand: Stand,
    /// The islands of the main screen while a window is maximised there. Without a choice the most important ones, and those
    /// that stand beside the apps anyway.
    pub with_window: Option<Vec<Island>>,
    /// Those of `order` that are only seen then.
    pub not_on_desktop: Vec<Island>,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    /// Persistent notification icon identities, in the order they were pinned. `None` until the first change:
    /// then those Windows shows beside its clock are used.
    pub tray_pins: Option<Vec<String>>,
    /// Unless they are free, `places` only says in which order the islands stand.
    pub balance: Balance,
    /// What was taken off the bar.
    pub without: Vec<Part>,
    /// Where the islands were dragged to: along the top, beside the apps, over a maximised window, and on the other screens.
    pub places: BTreeMap<String, Vec<Place>>,
    /// The islands cannot be dragged.
    pub locked: bool,
}

impl Bar {
    /// Whether an island is wanted on the desktop, or with a maximised window.
    pub fn seen(&self, i: Island, window: bool) -> bool {
        let usual = || matches!(i, Island::Pill | Island::Clock | Island::Discord) || self.below.contains(&i);
        match i {
            Island::Apps | Island::Status => true,
            _ if !self.order.contains(&i) => false,
            _ if window => self.with_window.as_ref().map_or_else(usual, |v| v.contains(&i)),
            _ => !self.not_on_desktop.contains(&i),
        }
    }
    /// Put an island on one of the two, or take it off. Until something was chosen for windows, the desktop speaks for both.
    pub fn put(&mut self, i: Island, window: bool, on: bool) {
        if window && self.with_window.is_none() {
            self.with_window = Some(self.order.iter().copied().filter(|x| self.seen(*x, true)).collect());
        }
        let mut other = self.with_window.is_some() && self.seen(i, !window);
        if let Some(v) = self.with_window.as_mut().filter(|_| window) {
            v.retain(|x| *x != i);
            v.extend(on.then_some(i));
        }
        if !self.order.contains(&i) && on {
            self.order.push(i);
            other = false;
        }
        if !on && !other && !i.fixed() {
            self.order.retain(|x| *x != i);
        }
        let desktop = if window { other } else { on };
        self.not_on_desktop.retain(|x| *x != i);
        self.not_on_desktop.extend((!desktop && self.order.contains(&i) && !i.fixed()).then_some(i));
    }
    pub fn has(&self, p: Part) -> bool {
        !self.without.contains(&p)
    }
    pub fn show(&mut self, p: Part, on: bool) {
        self.without.retain(|x| *x != p);
        if !on {
            self.without.push(p);
        }
    }
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 36.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    /// When that ends by itself, in seconds of local time; 0 is never.
    pub quiet_until: i64,
    pub in_pill: bool,
    /// What comes out there, Windows does not show in its corner as well.
    pub once: bool,
    pub codes: bool,
    /// A code goes to the clipboard without a click.
    pub code_copy: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
    /// Seconds for the apps that have a time of their own.
    pub each: BTreeMap<String, u32>,
    /// The apps whose notifications have a sound of ours. All others keep theirs.
    pub sounds: BTreeMap<String, Chime>,
}
impl Alerts {
    pub const SECONDS_MIN: u32 = 2;
    pub const SECONDS_MAX: u32 = 60;
    /// How long a message of this app stays.
    pub fn time(&self, app: &str) -> std::time::Duration {
        std::time::Duration::from_secs(*self.each.get(app).unwrap_or(&self.seconds) as u64)
    }
    /// Quiet or not. `until`: as in `quiet_until`.
    pub fn hush(&mut self, on: bool, until: i64) {
        (self.do_not_disturb, self.quiet_until) = (on, if on { until } else { 0 });
    }
    /// It was quiet for a while, and that is over.
    pub fn quiet_is_over(&self, now: i64) -> bool {
        self.do_not_disturb && self.quiet_until != 0 && now >= self.quiet_until
    }
}

/// What lies on the desktop, under the windows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widgets {
    pub music: bool,
    /// The words of the song over its cover.
    pub lyrics: bool,
    /// Also in the panel of the music, when they are not wanted over the cover.
    pub words: bool,
    /// The line that is sung, in the island of the music instead of the title.
    pub island: bool,
    /// Remember which songs were heard.
    pub heard: bool,
    /// Where the music is: how far from the left and from the top, 0–1 of the room there is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    /// The screen it is on, as Windows calls it; the main one without a name, and while that one is not there.
    pub screen: String,
    /// The slit above the dock that leads to the wallpapers.
    pub walls: bool,
    pub player: Player,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    /// The client id of the user's own app at Spotify.
    pub spotify: String,
    /// The same at Discord.
    pub discord: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
    /// How many texts and files are remembered; pinned ones do not count.
    pub clipboard_kept: usize,
    pub clipboard_pictures: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what Orca knows.
    pub orca: bool,
    pub codex: bool,
    /// Run `agy usage` (Antigravity CLI) to check account limits.
    pub gemini: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub until: Until,
    pub detail: Detail,
    pub warn: bool,
    /// From how much used on, in per cent.
    pub warn_at: u32,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

/// The shortcuts that can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cut {
    Walls,
    Quick,
    Tray,
    Home,
    Clips,
    Tasks,
    Pin,
    Read,
    /// Print Screen alone goes with it, see `keys`.
    Snap,
}
impl Cut {
    pub const ALL: [Cut; 9] = [Cut::Quick, Cut::Tray, Cut::Home, Cut::Clips, Cut::Walls, Cut::Tasks, Cut::Pin, Cut::Read, Cut::Snap];
    pub fn usual(self) -> Combo {
        Combo(match self {
            Cut::Walls => Combo::WIN | Combo::SHIFT | 0x57,
            Cut::Quick => Combo::WIN | 0x41,
            Cut::Tray => Combo::WIN | 0x42,
            Cut::Home => Combo::WIN | 0x4E,
            Cut::Clips => Combo::WIN | 0x56,
            Cut::Tasks => Combo::CTRL | Combo::SHIFT | Combo::ESC,
            Cut::Pin => Combo::WIN | Combo::SHIFT | 0x5A,
            Cut::Read => Combo::WIN | Combo::SHIFT | 0x45,
            Cut::Snap => Combo::WIN | Combo::SHIFT | 0x53,
        })
    }
}
/// A key, by the number Windows has for it, and what is held with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo(pub u32);
/// Why a shortcut cannot be had.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// It would get in the way of typing, or of what every program has, like Ctrl+C.
    Weak,
    Windows,
    /// Win+1…9 and Win+S, which stay as they are.
    Apps,
    Search,
    Cut(Cut),
}
impl Combo {
    pub const WIN: u32 = 1 << 16;
    pub const CTRL: u32 = 1 << 17;
    pub const ALT: u32 = 1 << 18;
    pub const SHIFT: u32 = 1 << 19;
    pub const ESC: u32 = 0x1B;
    pub fn key(self) -> u16 {
        self.0 as u16
    }
    pub fn has(self, m: u32) -> bool {
        self.0 & m != 0
    }
    /// Whether these are enough for a shortcut, with one more key.
    pub fn enough(self) -> bool {
        self.has(Self::WIN) || [Self::CTRL, Self::ALT, Self::SHIFT].iter().filter(|m| self.has(**m)).count() > 1
    }
    /// Those of them that are `held`, in the order in which they were pressed.
    pub fn in_turn(before: &[u32], held: u32) -> Vec<u32> {
        let new = [Self::WIN, Self::CTRL, Self::ALT, Self::SHIFT].into_iter().filter(|m| !before.contains(m));
        before.iter().copied().chain(new).filter(|m| held & m != 0).collect()
    }
    pub fn refused(self) -> Option<Refused> {
        let (win, alt) = (self.has(Self::WIN), self.has(Self::ALT));
        let plain = win && !alt && !self.has(Self::CTRL);
        // Not Shift and the like, the locks, Print Screen, or the keys for music.
        let key = matches!(self.key(), 0x08..=0x0D | 0x13 | 0x1B..=0x2B | 0x2D..=0x5A | 0x60..=0x87 | 0xBA..=0xE2);
        match self.key() {
            _ if !key || !self.enough() => Some(Refused::Weak),
            // Locks the computer whatever a program says, the switcher, and closing a window.
            0x4C if plain => Some(Refused::Windows),
            0x09 | 0x73 if alt => Some(Refused::Windows),
            0x53 if plain && self.has(Self::SHIFT) => Some(Refused::Windows),
            0x53 | 0x51 if plain && !self.has(Self::SHIFT) => Some(Refused::Search),
            0x31..=0x39 if plain => Some(Refused::Apps),
            _ => None,
        }
    }
}

impl General {
    pub fn combo(&self, c: Cut) -> Combo {
        self.keys.get(&c).copied().unwrap_or(c.usual())
    }
    /// Why this cannot be the shortcut for `c`. One that is switched off keeps its keys for when it is on again.
    pub fn refused(&self, c: Cut, k: Combo) -> Option<Refused> {
        // What Windows has for its screenshots is there for ours.
        k.refused().filter(|_| c != Cut::Snap || k != c.usual()).or_else(|| Cut::ALL.into_iter().find(|o| *o != c && self.combo(*o) == k).map(Refused::Cut))
    }
    pub fn rekey(&mut self, c: Cut, k: Combo) {
        if k == c.usual() {
            self.keys.remove(&c);
        } else {
            self.keys.insert(c, k);
        }
    }
    /// Nothing is asked for but what runs in processes of its own: listening for two shortcuts is enough.
    pub fn tiny(&self) -> bool {
        self.only && !(self.tiles || self.wheel || self.search_key || self.peek || self.clips_key || self.alt_tab || self.desktop_menu || self.show_keys != ShowKeys::Off || self.pin || self.read || self.snap)
    }
}
impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            alt_tab_style: SwitchStyle::Grid,
            media_keys: true,
            clips_key: true,
            clock: Clock::H12,
            week_starts_monday: true,
            welcomed: true,
            updates: false,
            desktop_menu: true,
            menu_on: MenuOn::Everywhere,
            peek: true,
            show_keys: ShowKeys::Off,
            fan: true,
            wheel: false,
            only: false,
            search_key: true,
            tasks: true,
            tiles: false,
            tiles_gap: 10.0,
            tiles_top: true,
            pin: false,
            read: false,
            snap: false,
            settings: None,
            keys: BTreeMap::new(),
            alt_tab_groups: BTreeMap::new(),
            alt_tab_names: BTreeMap::new(),
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            glass: Glass::Liquid,
            liquid: LiquidStyle::Clear,
            light: LightGlass::Strong,
            tint: 0.3,
            liquid_tint: 0.3,
            live_tint: None,
            wallpaper_tint: None,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            shadow: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        let at = |end, list: &[(Island, f32)]| list.iter().map(|(island, gap)| Place { island: *island, end, gap: *gap }).collect::<Vec<_>>();
        // The music in the middle, the clock on the left; over a maximised window the clock at the very end.
        let top = [at(End::Middle, &[(Pill, 0.0)]), at(End::Left, &[(User, 18.0), (Clock, 23.0), (Cpu, 23.0)]), at(End::Right, &[(Gear, 18.0), (Status, 23.0)])].concat();
        let strip = [at(End::Left, &[(Pill, 18.0)]), at(End::Right, &[(Clock, 18.0), (Status, 8.0)])].concat();
        Self {
            order: vec![User, Cpu, Pill, Clock, Apps, Status, Gear],
            below: vec![],
            all_screens: true,
            apps_on: AppsOn::Everywhere,

            hide: Hide::Never,
            reserve_space: true,
            maximised: Maximised::Aside,
            stand: Stand::Dock,
            with_window: None,
            not_on_desktop: vec![],
            icon_size: 28.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            tray_pins: None,
            balance: Balance::Free,
            without: vec![],
            places: BTreeMap::from([("top".into(), top), ("strip".into(), strip)]),
            locked: false,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, quiet_until: 0, in_pill: true, once: true, codes: true, code_copy: false, seconds: 6, agents: Agents::Off, shots: false, muted: vec![], each: BTreeMap::new(), sounds: BTreeMap::new() }
    }
}
impl Default for Widgets {
    fn default() -> Self {
        Self { music: true, lyrics: true, words: false, island: false, heard: true, at: None, screen: String::new(), walls: false, player: Player::Liquid }
    }
}
/// The look at a file with the space bar; `general.peek` says whether there is one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Peek {
    /// Films and songs start by themselves.
    pub play: bool,
    pub sound: PeekSound,
    pub size: PeekSize,
    /// It comes out of a blur.
    pub blur: bool,
}
impl Default for Peek {
    fn default() -> Self {
        Self { play: true, sound: PeekSound::Free, size: PeekSize::Normal, blur: true }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), spotify: String::new(), discord: String::new(), calendars: vec![], clipboard: false, clipboard_kept: crate::stash::Stash::OTHERS, clipboard_pictures: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: false, orca: false, codex: false, gemini: false, sources: vec![], number: Number::Fullest, count: Count::Left, until: Until::Left, detail: Detail::Rings, warn: true, warn_at: 90, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            widgets: section(&t, "widgets"),
            peek: section(&t, "peek"),
        };
        c.repair();
        c
    }
    /// All of Vitral, or only its tools.
    pub fn only_tools(&mut self, only: bool) {
        if self.general.only == only {
            return;
        }
        let (g, new) = (&mut self.general, Config::default());
        g.only = only;
        (g.replace_taskbar, g.win_key, g.media_keys) = (!only, !only, !only);
        (self.alerts.in_pill, self.alerts.codes, self.alerts.shots) = if only { (false, false, false) } else { (new.alerts.in_pill, new.alerts.codes, new.alerts.shots) };
        self.widgets.music = !only && new.widgets.music;
        self.widgets.walls = false;
        // Liquid glass keeps a picture of every screen ready.
        self.look.glass = if only { Glass::Live } else { new.look.glass };
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        seen.clear();
        self.bar.below.retain(|i| *i != Island::Apps && seen.insert(*i));
        self.bar.without.retain(|p| !matches!(p, Part::Previous | Part::Next));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        if let Some(v) = &mut self.bar.with_window {
            seen.clear();
            v.retain(|i| seen.insert(*i));
        }
        // What is seen nowhere is not on the bar, and nobody could bring it back.
        let (order, window) = (&self.bar.order, &self.bar.with_window);
        self.bar.not_on_desktop.retain(|i| !i.fixed() && order.contains(i) && window.as_ref().is_some_and(|v| v.contains(i)));
        self.general.keys.retain(|_, k| k.refused().is_none());
        if Cut::ALL.iter().any(|c| self.general.refused(*c, self.general.combo(*c)).is_some()) {
            // Written by hand: one shortcut for two things.
            self.general.keys.clear();
        }
        let l = &mut self.look;
        for t in [&mut l.tint, &mut l.liquid_tint].into_iter().chain(&mut l.live_tint).chain(&mut l.wallpaper_tint) {
            *t = if t.is_finite() { t.clamp(0.3, 0.95) } else { 0.62 };
        }
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 28.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.bar.places.values_mut().for_each(|v| v.retain(|p| p.gap.is_finite() && p.gap >= 0.0));
        self.bar.places.retain(|_, v| !v.is_empty());
        // shortcut: the sounds per app are put aside and only their settings page is missing; without this line they are back.
        self.alerts.sounds.clear();
        for s in self.alerts.each.values_mut().chain([&mut self.alerts.seconds]) {
            *s = (*s).clamp(Alerts::SECONDS_MIN, Alerts::SECONDS_MAX);
        }
        self.general.tiles_gap = if self.general.tiles_gap.is_finite() { self.general.tiles_gap.clamp(0.0, 60.0) } else { 10.0 };
        self.feeds.clipboard_kept = self.feeds.clipboard_kept.clamp(10, 1000);
        self.ai.warn_at = self.ai.warn_at.clamp(50, 99);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        self.widgets.at = self.widgets.at.filter(|p| p.iter().all(|v| v.is_finite())).map(|p| p.map(|v| v.clamp(0.0, 1.0)));
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_desktop_and_a_maximised_window_have_their_own_islands() {
        let mut c = Config::default();
        let on = |c: &Config, w: bool| Island::ALL.iter().copied().filter(|i| c.bar.seen(*i, w)).collect::<Vec<_>>();
        // Without a choice it is as it always was, and the desktop speaks for both.
        assert!(c.bar.seen(Island::Clock, true) && !c.bar.seen(Island::User, true) && c.bar.seen(Island::User, false));
        c.bar.put(Island::Clock, false, false);
        assert!(!c.bar.seen(Island::Clock, true) && c.bar.with_window.is_none() && !c.bar.order.contains(&Island::Clock));
        c.bar.put(Island::Clock, false, true);
        let (desk, mut window) = (on(&c, false), on(&c, true));
        // One that is only there with a window, and then nowhere.
        c.bar.put(Island::Disk, true, true);
        window.push(Island::Disk);
        assert!(on(&c, false) == desk && window.iter().all(|i| c.bar.seen(*i, true)) && on(&c, true).len() == window.len());
        c.repair();
        assert!(on(&c, false) == desk && c == Config::parse(&toml::to_string(&c).unwrap()));
        c.bar.put(Island::Disk, true, false);
        assert!(!c.bar.order.contains(&Island::Disk) && c.bar.not_on_desktop.is_empty() && on(&c, false) == desk);
        // Each on its own from then on.
        c.bar.put(Island::Clock, false, false);
        assert!(c.bar.seen(Island::Clock, true) && !c.bar.seen(Island::Clock, false));
        c.bar.put(Island::Clock, false, true);
        c.bar.put(Island::Clock, true, false);
        c.bar.put(Island::Pill, true, false);
        assert!(on(&c, false) == desk && !c.bar.seen(Island::Clock, true) && !c.bar.seen(Island::Pill, true) && c.bar.seen(Island::Status, true));
    }
    #[test]
    fn frosted_glass_is_the_early_liquid_one() {
        // Whoever had chosen the glass of before keeps it.
        let mut look = Config::parse("[look]\nglass = \"liquid\"\nliquid = \"early\"\n").look;
        assert!(look.frosted());
        look.set_glass(Glass::Live, false);
        assert!(!look.frosted());
        look.set_glass(Glass::Liquid, false);
        assert_eq!((look.frosted(), look.liquid), (false, LiquidStyle::Clear));
        look.set_glass(Glass::Liquid, true);
        assert!(look.frosted());
        // A tint from before is kept for the glass that has one, and does not cover the others.
        look.tint = 0.95;
        let veil = |l: &Look| l.palette(true, Color::WHITE).tint.0.a;
        assert_eq!(veil(&look), 1.0);
        look.set_glass(Glass::Liquid, false);
        assert_eq!((veil(&look), look.palette(true, Color::WHITE).cover), (0.3, 0.0));
    }
    #[test]
    fn every_glass_has_its_own_transparency() {
        let mut c = Config::parse("[look]\nglass = \"live\"\ntint = 0.625\n");
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        // Live had the common one until now, and keeps it when another gets a new one.
        assert!(near(c.look.sheer(), 0.5));
        c.look.set_glass(Glass::Liquid, true);
        c.look.set_sheer(1.0);
        c.look.set_glass(Glass::Liquid, false);
        assert!(near(c.look.sheer(), 1.0), "liquid glass starts clear");
        c.look.set_sheer(0.25);
        assert!(near(c.look.palette(true, Color::WHITE).cover, 0.75));
        let mut look = Config::parse(&toml::to_string(&c).unwrap()).look;
        for (glass, frosted, v) in [(Glass::Liquid, false, 0.25), (Glass::Liquid, true, 1.0), (Glass::Live, false, 0.5), (Glass::Wallpaper, false, 0.5), (Glass::Solid, false, 0.0)] {
            look.set_glass(glass, frosted);
            assert!(near(look.sheer(), v), "{glass:?} {frosted} {}", look.sheer());
        }
    }
    #[test]
    fn shortcuts_can_be_changed() {
        use Refused as R;
        let mut c = Config::default();
        assert!(Cut::ALL.iter().all(|k| c.general.refused(*k, k.usual()).is_none()));
        let g = &mut c.general;
        for (k, why) in [
            (0x46, R::Weak),
            (Combo::CTRL | 0x43, R::Weak),
            (Combo::SHIFT | 0x46, R::Weak),
            (Combo::ESC, R::Weak),
            (Combo::WIN | 0xAF, R::Weak),
            (Combo::WIN | 0x4C, R::Windows),
            (Combo::WIN | Combo::SHIFT | 0x53, R::Windows),
            (Combo::CTRL | Combo::ALT | 0x09, R::Windows),
            (Combo::WIN | 0x53, R::Search),
            (Combo::WIN | Combo::SHIFT | 0x33, R::Apps),
            (Combo::WIN | 0x41, R::Cut(Cut::Quick)),
        ] {
            assert_eq!(g.refused(Cut::Walls, Combo(k)), Some(why), "{k:x}");
        }
        assert_eq!(g.refused(Cut::Snap, Combo(Combo::WIN | 0x4C)), Some(R::Windows));
        // Two change places, by way of a third.
        let (a, f) = (Cut::Quick.usual(), Cut::Walls.usual());
        g.rekey(Cut::Quick, Combo(Combo::CTRL | Combo::ALT | 0x51));
        assert_eq!(g.refused(Cut::Walls, a), None);
        g.rekey(Cut::Walls, a);
        g.rekey(Cut::Quick, f);
        let mut back = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(back.general.keys, c.general.keys);
        assert_eq!((back.general.combo(Cut::Walls), back.general.combo(Cut::Quick)), (a, f));
        back.general.rekey(Cut::Quick, a);
        back.repair();
        assert!(back.general.keys.is_empty(), "one for two");
    }
    #[test]
    fn only_the_tools_and_back() {
        let new = Config::default();
        let mut c = new.clone();
        c.only_tools(true);
        let g = &c.general;
        assert!(g.only && !g.replace_taskbar && !g.win_key && !g.media_keys && !c.widgets.music && !c.alerts.in_pill && !g.tiny());
        let g = &mut c.general;
        (g.search_key, g.peek, g.clips_key, g.alt_tab, g.desktop_menu) = (false, false, false, false, false);
        assert!(c.general.tiny() && !new.general.tiny());
        let g = &mut c.general;
        (g.search_key, g.peek, g.clips_key, g.alt_tab, g.desktop_menu) = (true, true, true, true, true);
        c.only_tools(false);
        assert_eq!(c, new);
    }
    #[test]
    fn islands_below_are_read_and_the_keys_of_the_music_are_no_choice() {
        let c = Config::parse("[bar]\nat = \"bottom\"\nbelow = [\"pill\", \"apps\", \"pill\"]\nwithout = [\"next\", \"bin\"]");
        assert_eq!((c.bar.below, c.bar.without), (vec![Island::Pill], vec![Part::Bin]));
    }
    #[test]
    fn who_never_moved_an_island_keeps_them_where_they_were() {
        let mut c = Config::default();
        c.bar.places.clear();
        assert!(Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.places.is_empty());
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn an_older_file_gets_the_new_choices_as_things_were() {
        let c = Config::parse("[general]\npeek = false\n[widgets]\nmusic = false\n[feeds]\nclipboard = true\n[ai]\nwarn_at = 400\n[peek]\nsize = \"large\"\nsound = 3");
        assert!(!c.general.peek && c.feeds.clipboard && c.feeds.clipboard_pictures && !c.bar.locked && !c.alerts.code_copy && !c.widgets.music && !c.widgets.walls);
        assert_eq!((c.general.menu_on, c.feeds.clipboard_kept, c.ai.warn_at), (MenuOn::Everywhere, 150, 99));
        assert_eq!(c.peek, Peek { size: PeekSize::Large, ..Peek::default() }, "what cannot be read is as always");
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        c.bar.all_screens = false;
        c.widgets.at = Some([0.25, 0.5]);
        c.widgets.screen = r"\\.\DISPLAY2".into();
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.3, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
    #[test]
    fn quiet_ends_only_when_it_was_given_an_end() {
        let mut a = Alerts::default();
        a.hush(true, 100);
        assert!(!a.quiet_is_over(99) && a.quiet_is_over(100));
        // Switched off and on by hand, the old end does not count any more.
        a.hush(false, 0);
        a.hush(true, 0);
        assert!(!a.quiet_is_over(i64::MAX));
    }
    #[test]
    fn the_groups_of_alt_tab_are_kept() {
        let mut c = Config::default();
        c.general.alt_tab_style = SwitchStyle::Groups;
        c.general.settings = Some([900.0, 700.0]);
        c.general.alt_tab_groups.insert(r"C:\a b\x.exe".into(), "talk".into());
        c.general.alt_tab_names.insert(":vitral".into(), "Mi \"shell\"".into());
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn an_app_can_have_its_own_time() {
        let c = Config::parse("[alerts]\nseconds = 10\n[alerts.each]\n\"com.squirrel.Discord.Discord\" = 25\n\"5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App\" = 1\n");
        let secs = |id| c.alerts.time(id).as_secs();
        assert_eq!((secs("com.squirrel.Discord.Discord"), secs("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"), secs("else")), (25, 2, 10));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
}

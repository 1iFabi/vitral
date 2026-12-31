//! Sharing the screen in the call of Discord. Discord lets no other program start that, so its own buttons are pressed.
//! They are found by where they stand, as their names depend on the language, and pressed through the older of the two
//! interfaces for screen readers: through the newer one Discord would come to the front. What became of it is read in the
//! notes Discord keeps for itself, which also tell what is shared while its window cannot be seen.
use crate::util::{monitors, process_path, text, thread};
use crate::Post;
use std::ffi::c_void;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, Error, Interface, Result, BOOL, BSTR, GUID};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Counted from 1, as Discord names them.
    Screen(usize),
    Window(isize),
}
pub enum Cmd {
    /// Share this, or change to it.
    Put(Source),
    Stop,
    /// Is anything shared?
    Look,
    /// Somebody is about to choose: Discord is made ready for it. `false`: they have thought better of it.
    Ready(bool),
    /// Whether there is a call, and so something to look out for.
    Call(bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// What was asked for is done, or Discord's buttons were not where they should be.
    Put(bool),
    Stopped(bool),
    /// Whether anything is shared, and what, if that is known.
    Live(bool, Option<Source>),
}

/// The screens as Discord counts them: where each is, `x, y, w, h`.
pub fn screens() -> Vec<(i32, i32, i32, i32)> {
    counted().into_iter().map(|m| (m.x, m.y, m.w, m.h)).collect()
}
/// The main one comes first.
/// shortcut: seen with two screens only; with three the last two may be the other way round, which `Event::Live` then tells.
fn counted() -> Vec<crate::util::Monitor> {
    let mut v = monitors();
    v.sort_by_key(|m| ((m.x, m.y) != (0, 0), number(&m.name)));
    v
}
fn number(s: &str) -> usize {
    let digits = s.len() - s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    s[s.len() - digits..].parse().unwrap_or(0)
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    thread("share", move || serve(&rx, &post));
    tx
}
/// How often its notes are read during a call, and how long Discord is kept ready for somebody who does not choose.
const LOOK: Duration = Duration::from_millis(500);
const READY: Duration = Duration::from_secs(40);
fn serve(rx: &Receiver<Cmd>, post: &Post<Event>) {
    let mut call = false;
    let mut notes = Notes::default();
    let mut told = None;
    let mut ready: Option<(Discord, Instant)> = None;
    loop {
        let c = match rx.recv_timeout(if call || ready.is_some() { LOOK } else { Duration::from_secs(3600) }) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        ready = ready.filter(|r| r.1.elapsed() < READY);
        let reach = |ready: &mut Option<(Discord, Instant)>| ready.take().map_or_else(|| Discord::reach(true), |r| Ok(r.0));
        match c {
            Some(Cmd::Put(s)) => {
                notes.read();
                done(reach(&mut ready).map(|d| (d.put(s, &mut notes), d)), |ok| post(Event::Put(ok)));
                // It is said once more if it is not what was asked for.
                told = Some(Some(Some(s)));
            }
            Some(Cmd::Stop) => {
                notes.read();
                done(reach(&mut ready).map(|d| (d.stop(&mut notes), d)), |ok| post(Event::Stopped(ok)));
                told = Some(None);
            }
            // One that is in plain sight needs no preparing.
            Some(Cmd::Ready(true)) if ready.is_none() => ready = Discord::reach(true).ok().filter(|d| d.unseen.is_some()).map(|d| (d, Instant::now())),
            Some(Cmd::Ready(true)) => {}
            Some(Cmd::Ready(false)) => ready = None,
            Some(Cmd::Call(on)) => (call, told) = (on, None),
            // Its notes know better.
            Some(Cmd::Look) if notes.used => {}
            Some(Cmd::Look) => {
                if let Ok(on) = Discord::reach(false).and_then(|d| d.live()) {
                    post(Event::Live(on, None));
                }
            }
            None => {}
        }
        if call {
            notes.read();
            if notes.used && told != Some(notes.now) {
                told = Some(notes.now);
                post(Event::Live(notes.now.is_some(), notes.now.flatten()));
            }
        }
    }
}
/// It is said before Discord is put away again, as that takes a moment; but if it has to be shown, afterwards.
fn done(r: Result<(Result<()>, Discord)>, say: impl Fn(bool)) {
    match r {
        Ok((Ok(()), d)) => {
            say(true);
            drop(d);
        }
        Ok((Err(e), d)) => {
            drop(d);
            eprintln!("share: {e}");
            say(false);
        }
        Err(e) => {
            eprintln!("share: {e}");
            say(false);
        }
    }
}

/// What Discord writes down about what is shared. Nothing else is read out of it.
#[derive(Default)]
struct Notes {
    path: PathBuf,
    /// Up to where they were read.
    at: u64,
    /// The number of the connection, once there is one: what others share has its own.
    link: Option<String>,
    /// What is shared, if anything, and if it is a screen or a window.
    now: Option<Option<Source>>,
    /// How often something was begun.
    begun: u32,
    /// They are written the way this knows.
    used: bool,
}
impl Notes {
    fn read(&mut self) {
        if self.path.as_os_str().is_empty() {
            let Some(home) = std::env::var_os("APPDATA") else { return };
            let Some(name) = window().and_then(program).map(|p| crate::util::file_stem(&p).to_lowercase()) else { return };
            self.path = Path::new(&home).join(name).join(r"logs\renderer_js.log");
        }
        let Ok(size) = std::fs::metadata(&self.path).map(|m| m.len()) else { return };
        // A long one is put aside, and a new one begun.
        if size < self.at {
            self.rest(&self.path.with_extension("old.log"));
            self.at = 0;
        }
        self.rest(&self.path.clone());
        if let Some(Some(Source::Window(h))) = self.now {
            if !unsafe { IsWindow(Some(HWND(h as _))) }.as_bool() {
                self.now = None;
            }
        }
    }
    fn rest(&mut self, path: &Path) {
        let mut b = vec![];
        let _ = std::fs::File::open(path).and_then(|mut f| {
            f.seek(SeekFrom::Start(self.at))?;
            f.read_to_end(&mut b)
        });
        // The last line may still be on its way.
        let end = b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        self.at += end as u64;
        for l in b[..end].split(|c| *c == b'\n') {
            self.line(&String::from_utf8_lossy(l));
        }
    }
    fn line(&mut self, l: &str) {
        let part = |from: &str, to: char| l.split_once(from).and_then(|r| r.1.split_once(to)).map(|r| r.0);
        if let Some(id) = part("[startStreamWithSource] Starting stream for source id ", ' ') {
            (self.now, self.used) = (Some(source(id)), true);
            self.begun += 1;
        } else if l.contains("[FAST CONNECT]") {
            // Discord has just been started.
            (self.now, self.link) = (None, None);
        } else if let Some(id) = part("[RTCConnection(", ',').filter(|_| l.contains(", stream)] ")) {
            if l.contains(")] Connecting to RTC server") && self.now.is_some() && self.link.is_none() {
                self.link = Some(id.into());
            } else if l.contains(")] Destroy RTCConnection") && self.link.as_deref() == Some(id) {
                (self.now, self.link) = (None, None);
            }
        }
    }
}
fn source(id: &str) -> Option<Source> {
    let (kind, n) = id.split_once(':')?;
    let n: isize = n.split(':').next()?.parse().ok()?;
    match kind {
        "window" => Some(Source::Window(n)),
        "screen-handle" => counted().iter().position(|m| m.id == n).map(|i| Source::Screen(i + 1)),
        _ => None,
    }
}

struct Discord {
    all: IUIAutomation,
    top: IUIAutomationElement,
    window: HWND,
    /// Under which its browser tells the number of each thing.
    number: Option<UIA_PROPERTY_ID>,
    unseen: Option<Unseen>,
}
/// Somebody waits for each of these.
const PATIENCE: Duration = Duration::from_secs(8);
/// When it is only to know how things are.
const GLANCE: Duration = Duration::from_millis(400);
/// Until a click that did nothing is made again, or until Discord's notes are not waited for any more.
const AGAIN: Duration = Duration::from_millis(2500);
const TURN: Duration = Duration::from_millis(15);

/// Whether any of it can be seen: looked at in a few places.
fn seen(h: HWND) -> bool {
    const EACH: i32 = 12;
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        (0..EACH * EACH).any(|i| {
            let part = |n: i32, from: i32, to: i32| from + (to - from) * (2 * n + 1) / (2 * EACH);
            let p = POINT { x: part(i % EACH, r.left, r.right), y: part(i / EACH, r.top, r.bottom) };
            GetAncestor(WindowFromPoint(p), GA_ROOT) == h
        })
    }
}
/// A window that draws as if it were in front of everything, while nobody sees it and clicks go through it.
/// shortcut: if Vitral is ended by force in these seconds Discord stays clear until it is started again.
struct Unseen {
    h: HWND,
    /// How it is put away again, if it was.
    away: Option<SHOW_WINDOW_CMD>,
    /// What covered it.
    above: Option<HWND>,
    /// While this is kept, the keyboard goes back to who had it.
    keyboard: Option<Arc<()>>,
}
const CLEAR: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
const STAY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);
impl Unseen {
    fn new(h: HWND) -> Option<Unseen> {
        unsafe {
            let was = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            // One that has its own way of being seen through is left alone.
            if was & WS_EX_LAYERED.0 != 0 {
                return None;
            }
            let away = match (IsWindowVisible(h).as_bool(), IsIconic(h).as_bool()) {
                (true, false) => None,
                (true, true) => Some(SW_SHOWMINNOACTIVE),
                (false, _) => Some(SW_HIDE),
            };
            let mut above = GetWindow(h, GW_HWNDPREV).ok();
            while let Some(a) = above.filter(|a| !IsWindowVisible(*a).as_bool()) {
                above = GetWindow(a, GW_HWNDPREV).ok();
            }
            let above = above.filter(|a| GetWindowLongW(*a, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0);
            SetWindowLongW(h, GWL_EXSTYLE, (was | CLEAR) as i32);
            let mut it = Unseen { h, away, above, keyboard: None };
            // One step of 255: with none at all a browser takes it for hidden.
            SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA).ok()?;
            if away == Some(SW_HIDE) {
                it.keyboard = call(h);
            }
            if away.is_some() {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
            Some(it)
        }
    }
}
/// A program that has hidden its own window does not draw when somebody else shows it: it has to do that itself, as when it
/// is started once more. It takes the keyboard then, which goes back at once.
fn call(h: HWND) -> Option<Arc<()>> {
    unsafe {
        // The panel where this was chosen is just giving the keyboard back itself.
        let own = |h: HWND| {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            pid == std::process::id()
        };
        for _ in 0..20 {
            if !own(GetForegroundWindow()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let front = GetForegroundWindow();
        let exe = program(h)?;
        crate::util::run(&exe, "", false);
        let until = Instant::now() + Duration::from_secs(3);
        while GetForegroundWindow() != h && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        give_back(h, front);
        let going = Arc::new(());
        let (over, h, front) = (Arc::downgrade(&going), h.0 as isize, front.0 as isize);
        // It asks for the keyboard more than once.
        thread("keyboard", move || {
            while over.strong_count() > 0 {
                give_back(HWND(h as _), HWND(front as _));
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Some(going)
    }
}
fn give_back(h: HWND, front: HWND) {
    unsafe {
        if GetForegroundWindow() == h {
            crate::util::earn_foreground();
            let _ = SetForegroundWindow(front);
        }
    }
}
impl Drop for Unseen {
    fn drop(&mut self) {
        unsafe {
            let called = self.keyboard.is_none() && GetForegroundWindow() == self.h;
            let _ = SetWindowPos(self.h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
            // Unless the user has called it meanwhile.
            if !called {
                if let Some(a) = self.above {
                    let _ = SetWindowPos(self.h, Some(a), 0, 0, 0, 0, STAY);
                }
                if let Some(how) = self.away {
                    let _ = ShowWindow(self.h, how);
                    // It shrinks towards the taskbar, which would be seen.
                    std::thread::sleep(Duration::from_millis(350));
                }
            }
            self.keyboard = None;
            let _ = SetLayeredWindowAttributes(self.h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(self.h, GWL_EXSTYLE, GetWindowLongW(self.h, GWL_EXSTYLE) & !(CLEAR as i32));
        }
    }
}
fn lost(what: &str) -> Error {
    Error::new(E_FAIL, what)
}
fn program(h: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    process_path(pid)
}
/// The big one; it has others that are never seen.
fn window() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { &mut *(l.0 as *mut Vec<HWND>) }.push(h);
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        all.retain(|h| {
            let mut c = [0u16; 32];
            GetClassNameW(*h, &mut c);
            text(&c) == "Chrome_WidgetWin_1" && program(*h).is_some_and(|p| crate::util::file_stem(&p).to_lowercase().starts_with("discord"))
        });
        all.into_iter().max_by_key(|h| {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(*h, &mut p);
            let r = p.rcNormalPosition;
            (IsWindowVisible(*h).as_bool(), (r.right - r.left) as i64 * (r.bottom - r.top) as i64)
        })
    }
}

/// `x, y, w, h`.
type Spot = [i32; 4];
struct Thing {
    e: IUIAutomationElement,
    name: String,
    at: Spot,
}
fn near(a: i32, b: i32) -> bool {
    (a - b).abs() <= 3
}
/// Side by side, all of one size: how many begin with this one.
fn run(v: &[Spot], first: usize) -> Vec<usize> {
    let mut out = vec![first];
    loop {
        let a = v[*out.last().unwrap()];
        let next = v.iter().position(|b| near(b[1], a[1]) && near(b[2], a[2]) && near(b[3], a[3]) && (0..=a[3]).contains(&(b[0] - a[0] - a[2])));
        match next.filter(|n| !out.contains(n)) {
            Some(n) => out.push(n),
            None => return out,
        }
    }
}
/// Among all buttons, the one that shares: the second of the row under what the call is called, which ends below the
/// button that hangs up.
fn sharer(v: &[Spot]) -> Option<usize> {
    let rows = (0..v.len()).map(|i| run(v, i)).filter(|r| r.len() >= 3 && v[r[0]][2] * 2 > v[r[0]][3] * 3);
    rows.filter(|r| {
        let (a, z) = (v[r[0]], v[*r.last().unwrap()]);
        v.iter().any(|b| near(b[0] + b[2], z[0] + z[2]) && near(b[2], b[3]) && (0..=a[3] * 2).contains(&(a[1] - b[1] - b[3])))
    })
    .max_by_key(|r| r.len())
    .map(|r| r[1])
}

impl Discord {
    /// Its window is read only while it is there. To press its buttons it must also draw, which it stops as soon as nobody
    /// can see it: covered, minimised or put away it is on top of everything for as long as this is kept, but as clear as air.
    fn reach(wake: bool) -> Result<Discord> {
        unsafe {
            let window = window().ok_or_else(|| lost("no window of Discord"))?;
            let there = IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool();
            if !wake && !there {
                return Err(lost("Discord is out of sight"));
            }
            let all: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let unseen = if wake && !(there && seen(window)) { Unseen::new(window) } else { None };
            // As it is called in Chromium.
            let info = UIAutomationPropertyInfo { guid: GUID::from_u128(0xcc7eeb32_4b62_4f4c_aff6_1c2e5752ad8e), pProgrammaticName: w!("UniqueId"), r#type: UIAutomationType_String };
            let known: Result<IUIAutomationRegistrar> = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER);
            let number = known.and_then(|r| r.RegisterProperty(&info)).ok().map(UIA_PROPERTY_ID);
            Ok(Discord { top: all.ElementFromHandle(window)?, all, window, number, unseen })
        }
    }
    fn things(&self, kind: UIA_CONTROLTYPE_ID) -> Result<Vec<Thing>> {
        self.things_in(&self.top, kind)
    }
    fn things_in(&self, whole: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> Result<Vec<Thing>> {
        unsafe {
            let wanted = self.all.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))?;
            // All at once: asking each thing by itself takes a hundred times as long.
            let ask = self.all.CreateCacheRequest()?;
            ask.AddProperty(UIA_NamePropertyId)?;
            ask.AddProperty(UIA_BoundingRectanglePropertyId)?;
            let found = whole.FindAllBuildCache(TreeScope_Descendants, &wanted, &ask)?;
            (0..found.Length()?)
                .map(|i| {
                    let e = found.GetElement(i)?;
                    let r = e.CachedBoundingRectangle()?;
                    Ok(Thing { name: e.CachedName().map(|n| plain(&n.to_string())).unwrap_or_default(), at: [r.left, r.top, r.right - r.left, r.bottom - r.top], e })
                })
                .collect()
        }
    }
    fn wait<T>(&self, what: &str, f: impl Fn() -> Result<Option<T>>) -> Result<T> {
        self.wait_for(PATIENCE, what, f)
    }
    fn wait_for<T>(&self, long: Duration, what: &str, f: impl Fn() -> Result<Option<T>>) -> Result<T> {
        let until = Instant::now() + long;
        loop {
            match f() {
                Ok(Some(t)) => return Ok(t),
                // Things go away while they are read.
                _ if Instant::now() < until => std::thread::sleep(TURN),
                Ok(None) => return Err(lost(what)),
                Err(e) => return Err(e),
            }
        }
    }
    /// The first time Discord has to be told that somebody reads its window, which takes it a moment.
    fn sharer(&self, long: Duration) -> Result<Thing> {
        self.wait_for(long, "no button to share", || {
            let mut v = self.things(UIA_ButtonControlTypeId)?;
            Ok(sharer(&v.iter().map(|t| t.at).collect::<Vec<_>>()).map(|i| v.swap_remove(i)))
        })
    }
    /// Once something is shared the button leads to a menu.
    fn shares(&self, t: &Thing) -> bool {
        unsafe { t.e.GetCurrentPattern(UIA_ExpandCollapsePatternId).is_ok_and(|p| !p.as_raw().is_null()) }
    }
    fn live(&self) -> Result<bool> {
        Ok(self.shares(&self.sharer(GLANCE)?))
    }
    fn line(&self, id: &str) -> Result<Option<Thing>> {
        unsafe {
            let wanted = self.all.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(id)))?;
            // Nothing found comes as an error.
            let Ok(e) = self.top.FindFirst(TreeScope_Descendants, &wanted) else { return Ok(None) };
            let r = e.CurrentBoundingRectangle()?;
            Ok(Some(Thing { name: plain(&e.CurrentName()?.to_string()), at: [r.left, r.top, r.right - r.left, r.bottom - r.top], e }))
        }
    }
    /// The programs, the screens and the devices, on top of what can be chosen.
    fn tabs(&self) -> Result<Vec<Thing>> {
        let mut v = self.things(UIA_TabItemControlTypeId)?;
        // What lies on top comes last.
        v.reverse();
        let at: Vec<Spot> = v.iter().map(|t| t.at).collect();
        let row = (0..v.len()).map(|i| run(&at, i)).max_by_key(|r| r.len()).filter(|r| r.len() >= 2).unwrap_or_default();
        let mut out: Vec<Thing> = vec![];
        for i in (0..v.len()).rev() {
            let t = v.pop().unwrap();
            if row.contains(&i) {
                out.push(t);
            }
        }
        out.sort_by_key(|t| t.at[0]);
        Ok(out)
    }
    /// The box this is in, on top of the rest of Discord.
    fn dialog(&self, t: &Thing) -> Option<IUIAutomationElement> {
        unsafe {
            let up = self.all.ControlViewWalker().ok()?;
            let mut e = t.e.clone();
            for _ in 0..6 {
                e = up.GetParentElement(&e).ok()?;
                if e.CurrentAriaRole().is_ok_and(|r| r == "dialog") {
                    return Some(e);
                }
            }
            None
        }
    }
    /// Up to where one click more shares it.
    fn choose(&self, s: Source) -> Result<Thing> {
        // It may still be open from before.
        if self.tabs()?.is_empty() {
            let b = self.sharer(PATIENCE)?;
            let change = self.shares(&b);
            self.press(&b)?;
            if change {
                self.press(&self.wait("no line to change", || self.line("manage-streams-change-windows"))?)?;
            }
        }
        let which = matches!(s, Source::Screen(_)) as usize;
        self.wait("nothing to choose from", || Ok((!self.tabs()?.is_empty()).then_some(())))?;
        // Asked anew each time: what was found before goes on saying what it said.
        let tab = || Ok(self.tabs()?.into_iter().nth(which));
        let on = |t: &Thing| -> Result<bool> { unsafe { Ok(t.e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.CurrentIsSelected()?.as_bool()) } };
        let first = self.wait("no such tab", tab)?;
        if !on(&first)? {
            self.press(&first)?;
            self.wait("the tab stays shut", || Ok(tab()?.filter(|t| on(t).unwrap_or(false)).map(|_| ())))?;
        }
        self.wait("it is not among them", || {
            let tabs = self.tabs()?;
            let (Some(a), Some(z)) = (tabs.first(), tabs.last()) else { return Ok(None) };
            // What lies behind has buttons as large as these: the picture of what is shared is one.
            let mut v = self.things_in(self.dialog(a).as_ref().unwrap_or(&self.top), UIA_ButtonControlTypeId)?;
            // The small ones below are about how sharp it is.
            v.retain(|t| t.at[3] > a.at[3] * 2 && t.at[1] >= a.at[1] + a.at[3] && t.at[0] >= a.at[0] - a.at[3] && t.at[0] < z.at[0] + z.at[2]);
            let names: Vec<&str> = v.iter().map(|t| t.name.as_str()).collect();
            Ok(match s {
                Source::Screen(n) => screen(&names, n),
                // shortcut: of two windows with the same name the first; tell them apart by their picture if anybody asks.
                Source::Window(h) => names.iter().position(|n| *n == plain(&title(h))),
            }
            .map(|i| v.swap_remove(i)))
        })
    }
    fn put(&self, s: Source, notes: &mut Notes) -> Result<()> {
        let before = notes.begun;
        for _ in 0..2 {
            self.press(&self.choose(s)?)?;
            let since = Instant::now();
            while since.elapsed() < AGAIN {
                notes.read();
                if notes.begun > before {
                    return Ok(());
                }
                std::thread::sleep(TURN);
            }
            // Discord may keep no such notes.
            if !notes.used && self.tabs()?.is_empty() && self.live()? {
                return Ok(());
            }
        }
        Err(lost("it did not begin"))
    }
    fn stop(&self, notes: &mut Notes) -> Result<()> {
        let b = self.sharer(PATIENCE)?;
        if !self.shares(&b) {
            return Ok(());
        }
        self.press(&b)?;
        self.press(&self.wait("no line to stop", || self.line("manage-streams-stop-streaming"))?)?;
        let until = Instant::now() + PATIENCE;
        let known = notes.now.is_some();
        while Instant::now() < until {
            notes.read();
            if known && notes.now.is_none() || !known && !self.live()? {
                return Ok(());
            }
            std::thread::sleep(TURN);
        }
        Err(lost("it goes on"))
    }
    /// Leaves the keyboard where it is, and Discord behind what covers it.
    fn press(&self, t: &Thing) -> Result<()> {
        // Button, button with a menu, tab, line of a menu, and buttons that open something.
        const ROLES: [i32; 6] = [0x2B, 0x38, 0x25, 0xC, 0x39, 0x3A];
        unsafe {
            let page = FindWindowExW(Some(self.window), None, w!("Chrome_RenderWidgetHostHWND"), None).unwrap_or(self.window);
            let mut p: *mut c_void = std::ptr::null_mut();
            AccessibleObjectFromWindow(page, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p)?;
            let me = VARIANT::from(0i32);
            let root = IAccessible::from_raw(p);
            // By its number at once; to look through all of them takes half a second.
            let number = self.number.and_then(|n| BSTR::try_from(&t.e.GetCurrentPropertyValue(n).ok()?).ok()?.to_string().parse::<i32>().ok());
            if let Some(a) = number.and_then(|n| root.get_accChild(&VARIANT::from(n)).ok()?.cast::<IAccessible>().ok()) {
                return a.accDoDefaultAction(&me);
            }
            let mut left = vec![root];
            // What is out of sight may be said to be elsewhere; then its name has to do.
            let mut named = None;
            while let Some(a) = left.pop() {
                if a.get_accRole(&me).ok().and_then(|r| i32::try_from(&r).ok()).is_some_and(|r| ROLES.contains(&r)) {
                    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
                    let _ = a.accLocation(&mut x, &mut y, &mut w, &mut h, &me);
                    if [x, y, w, h].iter().zip(t.at).all(|(a, b)| near(*a, b)) {
                        return a.accDoDefaultAction(&me);
                    }
                    if named.is_none() && !t.name.is_empty() && a.get_accName(&me).is_ok_and(|n| plain(&n.to_string()) == t.name) {
                        named = Some(a.clone());
                    }
                }
                let mut inner = vec![VARIANT::default(); a.accChildCount().unwrap_or(0).max(0) as usize];
                let mut got = 0;
                if !inner.is_empty() && AccessibleChildren(&a, 0, &mut inner, &mut got).is_ok() {
                    left.extend(inner.iter().take(got as usize).filter_map(|v| IDispatch::try_from(v).ok()?.cast::<IAccessible>().ok()));
                }
            }
            named.ok_or_else(|| lost("found, but not to be pressed"))?.accDoDefaultAction(&me)
        }
    }
}
/// As a browser gives names: without spaces more than one wide.
fn plain(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn title(h: isize) -> String {
    let mut b = [0u16; 512];
    unsafe { GetWindowTextW(HWND(h as _), &mut b) };
    text(&b)
}
/// The screen with this number, if screens are what is shown: all are called alike but for that.
fn screen(names: &[&str], n: usize) -> Option<usize> {
    if names.len() == 1 && n == 1 {
        return Some(0);
    }
    let split: Vec<_> = names.iter().map(|s| s.rsplit_once(' ')).collect::<Option<_>>()?;
    split.iter().all(|s| s.0 == split[0].0).then(|| split.iter().position(|s| s.1.parse() == Ok(n)))?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_button_that_shares_is_found_without_its_name() {
        // As they stand in Discord, with others in between.
        let mut v = vec![[60, 1221, 117, 24], [267, 1228, 32, 32], [303, 1228, 32, 32], [20, 1272, 73, 32], [100, 1272, 74, 32], [181, 1272, 74, 32], [262, 1272, 73, 32], [230, 1320, 32, 32], [262, 1320, 20, 32]];
        assert_eq!(sharer(&v), Some(4));
        // Three alike elsewhere are not it.
        v.splice(0..0, [[600, 100, 80, 32], [688, 100, 80, 32], [776, 100, 80, 32]]);
        assert_eq!(sharer(&v), Some(7));
        assert_eq!(sharer(&v[..3]), None);
        assert_eq!(sharer(&[]), None);
    }
    #[test]
    fn its_notes_tell_what_is_shared() {
        let mut n = Notes::default();
        let mut hear = |l: &str| {
            n.line(&format!("[2026-12-31 16:49:27.393] [info]  {l}"));
            n.now
        };
        // What somebody else shares.
        assert_eq!(hear("[RTCConnection(11, stream)] Connecting to RTC server wss://a/, channel: 5(2)"), None);
        assert_eq!(hear("[RTCConnection(11, stream)] Destroy RTCConnection"), None);
        assert_eq!(hear("[startStreamWithSource] Starting stream for source id window:4459478 and name A game, stream)] and pid null"), Some(Some(Source::Window(4459478))));
        assert_eq!(hear("[RTCConnection(22, stream)] Connecting to RTC server wss://a/, channel: 5(2)"), Some(Some(Source::Window(4459478))));
        assert_eq!(hear("[RTCConnection(11, stream)] Destroy RTCConnection"), Some(Some(Source::Window(4459478))));
        // The connection stays the same when it changes.
        assert_eq!(hear("[startStreamWithSource] Starting stream for source id camera:x and name y and pid null"), Some(None));
        assert_eq!(hear("[RTCConnection(22, default)] Destroy RTCConnection"), Some(None));
        assert_eq!(hear("[RTCConnection(22, stream)] Destroy RTCConnection"), None);
        assert_eq!((n.used, n.begun), (true, 2));
    }
    #[test]
    fn a_screen_is_told_from_a_program() {
        assert_eq!(screen(&["Screen 1", "Screen 2"], 2), Some(1));
        assert_eq!(screen(&["Pantalla 2", "Pantalla 1"], 1), Some(1));
        assert_eq!(screen(&["Pantalla completa"], 1), Some(0));
        assert_eq!(screen(&["Report 1", "Notes 2"], 1), None);
        assert_eq!(screen(&["Screen 1", "Screen 2"], 3), None);
        assert_eq!((number(r"\\.\DISPLAY12"), number("x")), (12, 0));
    }
    /// `VITRAL_WINDOW=<hwnd> cargo test -- --ignored --nocapture held_unseen`: three seconds.
    #[test]
    #[ignore]
    fn held_unseen() {
        let h = HWND(std::env::var("VITRAL_WINDOW").unwrap().parse::<isize>().unwrap() as _);
        println!("seen before: {}", seen(h));
        let it = Unseen::new(h);
        std::thread::sleep(Duration::from_secs(3));
        drop(it);
        println!("seen after: {}", seen(h));
    }
    /// `cargo test -- --ignored --nocapture nobody_sees_it`: with Discord put away; presses nothing. With VITRAL_SHARE
    /// set it goes through the choice of screens, which then stays open in Discord.
    #[test]
    #[ignore]
    fn nobody_sees_it() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let h = window().unwrap();
            let look = |h: HWND| (IsWindowVisible(h).as_bool(), IsIconic(h).as_bool(), GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as i32 != 0);
            let (was, front, at) = (look(h), GetForegroundWindow(), h.0 as isize);
            println!("visible, put away, seen through: {was:?}");
            let watch = std::thread::spawn(move || {
                let (h, t, mut bare, mut open) = (HWND(at as _), Instant::now(), 0, 0);
                while t.elapsed() < Duration::from_secs(8) {
                    let (mut a, mut f) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
                    let known = GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut f)).is_ok();
                    if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                        open += 1;
                        bare += (!known || a > 1) as i32;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                (open, bare)
            });
            let t = Instant::now();
            let r = Discord::reach(true).and_then(|d| {
                if std::env::var("VITRAL_SHARE").is_err() {
                    return Ok(d.shares(&d.sharer(PATIENCE)?));
                }
                for n in [1, 2, 1] {
                    let t = Instant::now();
                    let tile = d.choose(Source::Screen(n));
                    println!("to choose after {:?}: {:?}, front the same: {}", t.elapsed(), tile.map(|t| t.name), front == GetForegroundWindow());
                }
                Ok(false)
            });
            println!("shares: {r:?} in {:?}", t.elapsed());
            let (open, bare) = watch.join().unwrap();
            println!("looked {open} times while open, {bare} of them it could be seen; now {:?}, front the same: {}", look(h), front == GetForegroundWindow());
        }
    }
    /// `VITRAL_SHARE=look|stop|screen N|window HWND cargo test -- --ignored --nocapture share_for_real`: everybody in the
    /// call sees what is shared.
    #[test]
    #[ignore]
    fn share_for_real() {
        let (tx, rx) = channel();
        let to = start(Arc::new(move |e| {
            let _ = tx.send(e);
        }));
        to.send(Cmd::Call(true)).unwrap();
        println!("before: {:?}", rx.recv_timeout(Duration::from_secs(2)));
        for c in std::env::var("VITRAL_SHARE").unwrap().split(',') {
            let front = unsafe { GetForegroundWindow() };
            let t = Instant::now();
            to.send(match c.split_once(' ') {
                Some(("screen", n)) => Cmd::Put(Source::Screen(n.parse().unwrap())),
                Some((_, h)) => Cmd::Put(Source::Window(h.parse().unwrap())),
                None if c == "stop" => Cmd::Stop,
                // As when the choice is opened, and somebody looks at it a while.
                None if c == "ready" => {
                    to.send(Cmd::Ready(true)).unwrap();
                    std::thread::sleep(Duration::from_millis(1500));
                    continue;
                }
                None if c == "wait" => {
                    println!("told: {:?}", rx.recv_timeout(Duration::from_secs(10)));
                    continue;
                }
                None => Cmd::Look,
            })
            .unwrap();
            println!("{c}: {:?} in {:?}, front the same: {}", rx.recv_timeout(Duration::from_secs(25)), t.elapsed(), front == unsafe { GetForegroundWindow() });
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

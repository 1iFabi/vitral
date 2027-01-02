//! The keys the shell answers instead of Windows. The hook has a thread to itself: whatever the
//! rest of the program does, typing stays immediate.
use crate::chord::{Chord, Ear};
use crate::util::hwnd;
use crate::Post;
use vitral_core::config::{Combo, Cut, General};
use vitral_core::tiling::Way;
use vitral_core::wheel::Mode;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// The Windows key on its own.
    Win,
    /// Win+1…9, counted from 0; with Shift: a new window.
    App(usize, bool),
    Quick,
    Tray,
    /// The main panel.
    Home,
    Search,
    /// What was copied.
    Clips,
    Tasks,
    /// Another wallpaper.
    Walls,
    /// Keep the window in front over the others, or stop that.
    Pin,
    /// Copy the words in a piece of the screen.
    Read,
    /// A screenshot.
    Snap,
    /// Alt+Tab pressed; true goes backwards.
    Switch(bool),
    /// Alt released: go to the chosen window.
    SwitchDone,
    /// A key pressed while the switcher is open.
    SwitchKey(u16),
    VolumeUp,
    VolumeDown,
    Mute,
    /// Space on a file that is picked: have a look at it, or enough of it.
    Peek(bool),
    /// The keys of a shortcut, only to be shown.
    Held(Chord),
    /// Pressed while a shortcut is being changed.
    Told(Combo),
    /// Which of Win, Ctrl, Alt and Shift are held while it is, as in `Combo`.
    Holding(u32),
    /// For windows side by side.
    Tile(Tile, Way),
    /// Take the window in front out of them, or back in.
    Float,
    /// Shift, Ctrl or Alt while something is being dragged.
    Wheel(Mode),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    Go,
    Move,
    Size,
}

pub static WIN: AtomicBool = AtomicBool::new(false);
/// Win+1–9.
pub static BAR: AtomicBool = AtomicBool::new(false);
/// Win+S.
pub static SEARCH: AtomicBool = AtomicBool::new(false);
/// The shortcuts that can be changed, each at the place of its `Cut`; 0 while it is off.
static CUTS: [AtomicU32; Cut::ALL.len()] = [const { AtomicU32::new(0) }; Cut::ALL.len()];
/// The next keys pressed in a window of ours are a new shortcut.
pub static TELL: AtomicBool = AtomicBool::new(false);
/// Windows stand side by side: Win with the arrows, and Win+F.
pub static TILES: AtomicBool = AtomicBool::new(false);
pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicBool = AtomicBool::new(false);
/// The keys of a shortcut are shown while they are pressed.
pub static SHOW: AtomicBool = AtomicBool::new(false);
/// Set by the shell while the window switcher is open.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);
/// Whether space shows a file.
pub static PEEK: AtomicBool = AtomicBool::new(false);
/// Whether those three call the wheel for files.
pub static WHEEL: AtomicBool = AtomicBool::new(false);
/// A file is being looked at.
pub static PEEKING: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// When keys for a screenshot were pressed last, in milliseconds since the start of Windows; 0 for never.
static SNIP: AtomicU64 = AtomicU64::new(0);
/// The same for the last letter typed anywhere.
static TYPED: AtomicU64 = AtomicU64::new(0);
/// Letters typed one after another in a folder look for a name, and names have spaces.
const NAME: u64 = 1000;

/// Whether the button that drags is down, wherever the pointer is.
pub fn dragging() -> bool {
    held(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON })
}
/// What the wheel does when it is called by this key.
fn wheel(vk: u16) -> Option<Mode> {
    match VIRTUAL_KEY(vk) {
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => Some(Mode::Convert),
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => Some(Mode::Tools),
        VK_LMENU | VK_RMENU | VK_MENU => Some(Mode::Actions),
        _ => None,
    }
}

/// Take the shortcuts of those that are on.
pub fn set(g: &General, on: impl Fn(Cut) -> bool) {
    for c in Cut::ALL {
        CUTS[c as usize].store(if on(c) { g.combo(c).0 } else { 0 }, Relaxed);
    }
}

/// Seconds since keys for a screenshot were pressed: Print Screen or Win+Shift+S.
pub fn since_snip() -> Option<u64> {
    let t = SNIP.load(Relaxed);
    (t != 0).then(|| unsafe { GetTickCount64() }.saturating_sub(t) / 1000)
}

/// What to do with one key event. No system calls, so it can be tested.
#[derive(Debug)]
struct Machine {
    win: bool,
    /// Something else was pressed while Win was down, and Windows saw it.
    used: bool,
    /// Something was pressed and we kept it, so Windows thinks Win was pressed alone.
    kept: bool,
    alt: bool,
    shift: bool,
    alt_kept: bool,
    down: [bool; 256],
    /// Keys whose press never got to Windows.
    eaten: [bool; 256],
}
impl Default for Machine {
    fn default() -> Self {
        Self { win: false, used: false, kept: false, alt: false, shift: false, alt_kept: false, down: [false; 256], eaten: [false; 256] }
    }
}
#[derive(Debug, PartialEq, Default)]
struct Verdict {
    swallow: bool,
    /// Slip a meaningless key in, so that releasing Win or Alt does not count as pressing it alone.
    mask: bool,
    key: Option<Key>,
}
struct On {
    /// The key by itself.
    win: bool,
    /// It together with what is on the bar.
    bar: bool,
    search: bool,
    cuts: [u32; Cut::ALL.len()],
    tiles: bool,
    tell: bool,
    alt_tab: bool,
    volume: bool,
    switching: bool,
    /// Space would show a file.
    peek: bool,
    peeking: bool,
}

/// The modifiers as Windows sees them.
struct Held {
    win: bool,
    alt: bool,
    shift: bool,
    ctrl: bool,
}

impl Machine {
    /// The Windows key went down where the hook could not see it.
    fn win_unseen(&mut self, vk: u16) {
        *self = Self { win: true, ..Self::default() };
        self.down[vk as usize & 255] = true;
    }
    /// So did Alt and then Tab.
    fn tab_unseen(&mut self, shift: bool) {
        *self = Self { alt: true, alt_kept: true, shift, ..Self::default() };
        self.down[VK_TAB.0 as usize] = true;
    }
    /// Some releases never arrive: after Win+L they go to the lock screen, and a program
    /// running as administrator keeps its keys to itself. Without this the letters typed next
    /// would be taken for shortcuts.
    fn agree(&mut self, vk: u16, h: Held) {
        if modifier(vk) {
            // These change with this very event.
            return;
        }
        self.win &= h.win;
        self.alt &= h.alt;
        self.shift &= h.shift;
        if !h.ctrl {
            self.down[VK_LCONTROL.0 as usize] = false;
            self.down[VK_RCONTROL.0 as usize] = false;
        }
        if !h.win {
            self.down[VK_LWIN.0 as usize] = false;
            self.down[VK_RWIN.0 as usize] = false;
        }
    }
    /// A release has to go where the press went. If Windows saw one and not the other, the key
    /// would stay down for every program.
    fn step(&mut self, vk: u16, down: bool, on: &On) -> Verdict {
        let i = vk as usize & 255;
        let was = std::mem::replace(&mut self.down[i], down);
        let mut out = self.decide(vk, down, was, on);
        if on.tell && down != was && modifier(vk) {
            // Alt alone would go on to the menu of the window.
            self.alt_kept |= self.alt;
            out.key = Some(Key::Holding(self.held()));
        }
        if !down {
            out.swallow = std::mem::take(&mut self.eaten[i]);
        } else if !out.swallow {
            self.eaten[i] = false;
        } else if !was {
            self.eaten[i] = true;
        }
        out
    }
    fn held(&self) -> u32 {
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        // The right Alt writes signs like @, and comes with a Ctrl.
        let signs = self.down[VK_RMENU.0 as usize];
        let held = [(self.win, Combo::WIN), (ctrl && !signs, Combo::CTRL), (self.alt && !signs, Combo::ALT), (self.shift, Combo::SHIFT)];
        held.iter().filter(|h| h.0).fold(0, |k, h| k | h.1)
    }
    fn decide(&mut self, vk: u16, down: bool, was: bool, on: &On) -> Verdict {
        let v = VIRTUAL_KEY(vk);
        let mut out = Verdict::default();
        match v {
            VK_LWIN | VK_RWIN => {
                if down {
                    if !was {
                        (self.win, self.used, self.kept) = (true, false, false);
                    }
                } else {
                    self.win = false;
                    if on.tell {
                        out.mask = true;
                    } else if !self.used && (on.win || self.kept) {
                        out.mask = true;
                        if !self.kept {
                            out.key = Some(Key::Win);
                        }
                    }
                }
                return out;
            }
            VK_LMENU | VK_RMENU | VK_MENU => {
                if !down {
                    if on.switching {
                        out.key = Some(Key::SwitchDone);
                    }
                    out.mask = std::mem::take(&mut self.alt_kept);
                }
                self.alt = down;
                if self.win {
                    self.used = true;
                }
                return out;
            }
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT => {
                self.shift = down;
                return out;
            }
            VK_LCONTROL | VK_RCONTROL | VK_CONTROL => {
                self.used |= self.win && down;
                return out;
            }
            _ => {}
        }
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        let signs = self.down[VK_RMENU.0 as usize];
        let combo = self.held() | vk as u32;
        if on.tell && (down || self.eaten[vk as usize & 255]) {
            (self.kept, self.alt_kept) = (self.kept || self.win, self.alt_kept || self.alt);
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Told(Combo(combo))) };
        }
        if on.volume && !self.win {
            let k = match v {
                VK_VOLUME_UP => Some(Key::VolumeUp),
                VK_VOLUME_DOWN => Some(Key::VolumeDown),
                VK_VOLUME_MUTE => Some(Key::Mute),
                _ => None,
            };
            if let Some(k) = k {
                return Verdict { swallow: true, mask: false, key: (down && !(was && k == Key::Mute)).then_some(k) };
            }
        }
        if v == VK_TAB && self.alt && !self.win && on.alt_tab {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::Switch(self.shift)) };
        }
        // Held a little longer than the switcher was there, it is still that key: Alt+1 would reach the program.
        if self.alt && (on.switching || !self.win && down && was && self.eaten[vk as usize & 255]) {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: (down && on.switching).then_some(Key::SwitchKey(vk)) };
        }
        if let Some(c) = Cut::ALL.into_iter().find(|c| !signs && (on.cuts[*c as usize] == combo || *c == Cut::Snap && on.cuts[*c as usize] != 0 && combo == VK_SNAPSHOT.0 as u32)) {
            // Without their key Windows would take these for pressed alone.
            (self.kept, self.alt_kept) = (self.kept || self.win, self.alt_kept || self.alt);
            let k = match c {
                Cut::Walls => Key::Walls,
                Cut::Quick => Key::Quick,
                Cut::Tray => Key::Tray,
                Cut::Home => Key::Home,
                Cut::Clips => Key::Clips,
                Cut::Tasks => Key::Tasks,
                Cut::Pin => Key::Pin,
                Cut::Read => Key::Read,
                Cut::Snap => Key::Snap,
            };
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(k) };
        }
        if !self.win && !self.alt && !self.shift && !ctrl && (on.peeking && matches!(v, VK_SPACE | VK_ESCAPE) || on.peek && v == VK_SPACE) {
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Peek(!on.peeking)) };
        }
        if self.win && on.tiles && !ctrl && !signs {
            let way = match v {
                VK_LEFT => Some(Way::Left),
                VK_UP => Some(Way::Up),
                VK_RIGHT => Some(Way::Right),
                VK_DOWN => Some(Way::Down),
                _ => None,
            };
            let k = match (way, self.alt, self.shift) {
                (Some(w), false, false) => Some(Key::Tile(Tile::Go, w)),
                (Some(w), false, true) => Some(Key::Tile(Tile::Move, w)),
                (Some(w), true, false) => Some(Key::Tile(Tile::Size, w)),
                (None, false, false) if vk == 0x46 => Some(Key::Float),
                _ => None,
            };
            if let Some(k) = k {
                (self.kept, self.alt_kept) = (true, self.alt_kept || self.alt);
                // Held down it goes on growing; everything else happens once.
                return Verdict { swallow: true, mask: false, key: (down && (!was || matches!(k, Key::Tile(Tile::Size, _)))).then_some(k) };
            }
        }
        if self.win {
            if !self.alt && !ctrl {
                let k = match vk {
                    // Win+Shift+S is a screenshot and stays with Windows.
                    0x53 | 0x51 if on.search && !self.shift => Some(Key::Search),
                    _ if !on.bar => None,
                    0x31..=0x39 => Some(Key::App(vk as usize - 0x31, self.shift)),
                    _ => None,
                };
                if let Some(k) = k {
                    self.kept = true;
                    return Verdict { swallow: true, mask: false, key: (down && !was).then_some(k) };
                }
            }
            if down {
                self.used = true;
            }
        }
        out
    }
}

thread_local! {
    static EAR: RefCell<Ear> = RefCell::default();
    static STATE: RefCell<(Machine, Option<Post<Key>>)> = RefCell::new((Machine::default(), None));
}

const OURS: usize = 0x534d_4f4f;

fn mask_key() {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    unsafe {
        SendInput(&[press(NOTHING, false), press(NOTHING, true)], size_of::<INPUT>() as i32);
    }
}

fn press(v: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, dwExtraInfo: OURS, ..Default::default() } } }
}
/// Press Ctrl+V for the user.
pub fn paste() {
    unsafe {
        SendInput(&[press(VK_CONTROL, false), press(VK_V, false), press(VK_V, true), press(VK_CONTROL, true)], size_of::<INPUT>() as i32);
    }
}
/// Type a space for the user, which nobody here takes for a wish to see a file.
pub fn space() {
    unsafe {
        SendInput(&[press(VK_SPACE, false), press(VK_SPACE, true)], size_of::<INPUT>() as i32);
    }
}
/// A window of this program.
pub(crate) fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}
/// Whether space shows a file now, and whether that and Escape put one away.
fn peek(vk: u16, down: bool) -> (bool, bool) {
    let v = VIRTUAL_KEY(vk);
    if !down || !PEEK.load(Relaxed) {
        return (false, false);
    }
    if !matches!(v, VK_SPACE | VK_ESCAPE) {
        if matches!(vk, 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xE2) {
            TYPED.store(unsafe { GetTickCount64() }, Relaxed);
        }
        return (false, false);
    }
    let open = PEEKING.load(Relaxed);
    if !open && v == VK_ESCAPE {
        return (false, false);
    }
    let front = unsafe { GetForegroundWindow() };
    // Arke calls by itself when space is for a file. With one shown, a space right after a letter is for its search.
    let arke = open && crate::arke::is(front);
    let there = crate::peek::list().is_some() || arke || open && ours(front);
    let typing = (!open || arke && v == VK_SPACE) && unsafe { GetTickCount64() }.saturating_sub(TYPED.load(Relaxed)) < NAME;
    (there && !open && !typing, there && open && !typing)
}

/// Is a button of the mouse down, wherever the pointer is?
pub fn clicking() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(held)
}
/// Is something held down that would turn Ctrl+V into something else, or Enter, which would repeat?
pub fn busy() -> bool {
    [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN, VK_V].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    #[cfg(test)]
    tests::heard();
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let (peek, peeking) = peek(k.vkCode as u16, down);
                if SHOW.load(Relaxed) {
                    let now = [held(VK_LWIN) || held(VK_RWIN), held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT)];
                    if let Some(c) = EAR.with_borrow_mut(|e| e.step(k.vkCode as u16, k.scanCode, down, now)) {
                        post(Key::Held(c));
                    }
                }
                let on = On { peek, peeking, win: WIN.load(Relaxed), bar: BAR.load(Relaxed), search: SEARCH.load(Relaxed), cuts: std::array::from_fn(|i| CUTS[i].load(Relaxed)), tiles: TILES.load(Relaxed), tell: TELL.load(Relaxed) && ours(GetForegroundWindow()), alt_tab: ALT_TAB.load(Relaxed), volume: VOLUME.load(Relaxed), switching: SWITCHING.load(Relaxed) };
                let calls = wheel(k.vkCode as u16).filter(|_| down && WHEEL.load(Relaxed) && dragging());
                let v = STATE.with_borrow_mut(|(m, post)| {
                    // Held down a key comes again and again. Whoever is dragged from sees it as well: nothing is swallowed.
                    if let (Some(mode), Some(p), false) = (calls, post.as_ref(), m.down[k.vkCode as usize & 255]) {
                        p(Key::Wheel(mode));
                    }
                    let v = VIRTUAL_KEY(k.vkCode as u16);
                    if v == VK_SNAPSHOT || down && v == VK_S && held(VK_SHIFT) && (held(VK_LWIN) || held(VK_RWIN)) {
                        SNIP.store(GetTickCount64(), Relaxed);
                    }
                    m.agree(k.vkCode as u16, Held { win: held(VK_LWIN) || held(VK_RWIN), alt: held(VK_MENU), shift: held(VK_SHIFT), ctrl: held(VK_CONTROL) });
                    if on.switching && !m.alt && !held(VK_MENU) {
                        // Alt was released where we could not see it.
                        SWITCHING.store(false, Relaxed);
                        if let Some(p) = post.as_ref() {
                            p(Key::SwitchDone);
                        }
                    }
                    let v = m.step(k.vkCode as u16, down, &on);
                    if let Some(key) = v.key {
                        // Before the shell gets to it, so the next key already goes to the switcher.
                        if matches!(key, Key::Switch(_)) {
                            SWITCHING.store(true, Relaxed);
                        }
                        if key == Key::Snap {
                            SNIP.store(GetTickCount64(), Relaxed);
                        }
                        if let Key::Peek(on) = key {
                            PEEKING.store(on, Relaxed);
                        }
                    }
                    v
                });
                // First of all: the shell may answer by giving the keyboard back to a program run as administrator,
                // which takes no keys from us, and then Windows would open its own start.
                if v.mask {
                    mask_key();
                }
                if let Some(key) = v.key {
                    post(key);
                }
                if v.swallow {
                    return LRESULT(1);
                }
                if down && !on.switching && GetForegroundWindow() == catcher() && !modifier(k.vkCode as u16) {
                    // A shortcut of Windows, like Win+Left, is about the window that was in front.
                    give_back();
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

// While a program that runs as administrator is in front, Windows shows its keys to nobody else. It still tells that
// the Windows key went down, if asked for it as a shortcut, and that its own switcher came up. At that moment a window
// of ours takes the keyboard, and from there on the hook sees everything.

/// Our window for that, and the window it took the keyboard from.
static CATCHER: AtomicIsize = AtomicIsize::new(0);
static BEHIND: AtomicIsize = AtomicIsize::new(0);
const TICK: u32 = 25;

thread_local! {
    /// The program in front that runs as administrator, or 0.
    static DEAF: Cell<isize> = const { Cell::new(0) };
    /// Ticks without a key held, and how many of them until the keyboard goes back.
    static IDLE: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
}
/// How often the hook is installed anew, in milliseconds.
const ANEW: u32 = 5000;
/// Windows takes the hook away, and tells nobody, when it has answered too late a few times, as it may under a heavy game.
/// Whether it is still there cannot be asked, so a new one takes its place.
fn hear() {
    #[cfg(test)]
    if tests::TAKEN.load(Relaxed) {
        // As Windows does it: gone, and the handle still looks good.
        let _ = HOOK.get().map(|h| unsafe { UnhookWindowsHookEx(h) });
        return;
    }
    unsafe {
        if let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
            if let Some(old) = HOOK.replace(Some(h)) {
                let _ = UnhookWindowsHookEx(old);
            }
        }
    }
}

fn modifier(vk: u16) -> bool {
    matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL)
}
fn held(v: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(v.0 as i32) < 0 }
}
fn catcher() -> HWND {
    hwnd(CATCHER.load(Relaxed))
}
/// Who has the keyboard as far as the user knows.
pub(crate) fn behind(front: isize) -> isize {
    if front != 0 && front == CATCHER.load(Relaxed) { BEHIND.load(Relaxed) } else { front }
}
/// Whether the hook gets nothing while this is in front.
fn deaf(h: HWND) -> bool {
    #[cfg(test)]
    if tests::DEAF_ONE.load(Relaxed) == h.0 as isize {
        return true;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid != 0 && pid != unsafe { GetCurrentProcessId() } && crate::wins::elevated(pid)
}
fn catch(from: isize, ticks: u32) {
    BEHIND.store(from, Relaxed);
    IDLE.set((0, ticks));
    unsafe {
        let _ = SetForegroundWindow(catcher());
        SetTimer(Some(catcher()), 1, TICK, None);
    }
}
/// From the switcher of Windows, which may be asked for the front like any other program.
fn catch_switch(from: isize) {
    crate::util::earn_foreground();
    catch(from, 8);
}
fn give_back() {
    STATE.with_borrow_mut(|s| s.0 = Machine::default());
    unsafe {
        let _ = KillTimer(Some(catcher()), 1);
        let _ = SetForegroundWindow(hwnd(BEHIND.load(Relaxed)));
    }
}
fn post(k: Key) {
    let p = STATE.with_borrow(|s| s.1.clone());
    if let Some(p) = p {
        p(k);
    }
}
fn win_down(vk: u16) {
    let from = DEAF.get();
    // Asked whether the key is held, Windows would say no until the front is ours.
    if from != 0 {
        STATE.with_borrow_mut(|s| s.0.win_unseen(vk));
        // What the key opens may be another process, which needs a moment to come to the front.
        catch(from, 60);
    }
}
fn listen(on: bool) {
    for v in [VK_LWIN, VK_RWIN] {
        unsafe {
            if on {
                let _ = RegisterHotKey(None, v.0 as i32, MOD_WIN | MOD_NOREPEAT, v.0 as u32);
            } else {
                let _ = UnregisterHotKey(None, v.0 as i32);
            }
        }
    }
}
/// Windows' own switcher, or on its way.
fn switcher(h: HWND) -> bool {
    matches!(crate::wins::class(h).as_str(), "ForegroundStaging" | "XamlExplorerHostIslandWindow")
}
fn came(h: HWND) {
    if h.is_invalid() || h == catcher() {
        return;
    }
    if switcher(h) {
        // It leaves when it loses the keyboard.
        let from = DEAF.get();
        if from != 0 && ALT_TAB.load(Relaxed) && held(VK_MENU) {
            if SWITCHING.load(Relaxed) {
                catch_switch(from);
            } else if held(VK_TAB) {
                let back = held(VK_SHIFT);
                STATE.with_borrow_mut(|s| s.0.tab_unseen(back));
                SWITCHING.store(true, Relaxed);
                catch_switch(from);
                post(Key::Switch(back));
            }
        }
        return;
    }
    let (was, now) = (DEAF.get(), if deaf(h) { h.0 as isize } else { 0 });
    DEAF.set(now);
    if (was != 0) != (now != 0) {
        listen(now != 0 && ([&WIN, &BAR, &SEARCH, &TILES].iter().any(|k| k.load(Relaxed)) || CUTS.iter().any(|k| Combo(k.load(Relaxed)).has(Combo::WIN))));
    }
}
unsafe extern "system" fn fronted(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW.0 {
        hear();
        came(h);
    }
}
unsafe extern "system" fn catching(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_TIMER {
            return DefWindowProcW(h, m, w, l);
        }
        let front = GetForegroundWindow();
        if front != h {
            if SWITCHING.load(Relaxed) && held(VK_MENU) && switcher(front) {
                // On a busy computer Windows may refuse the first time.
                catch_switch(BEHIND.load(Relaxed));
            } else if !front.is_invalid() {
                let _ = KillTimer(Some(h), 1);
            }
        } else if SWITCHING.load(Relaxed) {
            // Alt was released before the hook could see it.
            if !held(VK_MENU) && STATE.with_borrow_mut(|s| std::mem::take(&mut s.0.alt)) {
                SWITCHING.store(false, Relaxed);
                post(Key::SwitchDone);
            }
        } else if [VK_LWIN, VK_RWIN, VK_MENU].into_iter().any(held) {
            IDLE.set((0, IDLE.get().1));
        } else {
            let (n, most) = IDLE.get();
            IDLE.set((n + 1, most));
            if n >= most {
                // Nothing was opened, so whoever had the keyboard has it again.
                give_back();
            }
        }
        LRESULT(0)
    }
}

/// Install the hook. Does nothing if it is already there.
pub fn start(post: Post<Key>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("keys", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((Machine::default(), Some(post)));
        hear();
        let class = w!("VitralKeys");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(catching), lpszClassName: class, ..Default::default() });
        let own = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap_or_default();
        // Layered and never painted: it is there for Windows and nobody can see it.
        let _ = ShowWindow(own, SW_SHOWNOACTIVATE);
        CATCHER.store(own.0 as isize, Relaxed);
        let e = EVENT_SYSTEM_FOREGROUND;
        let events = SetWinEventHook(e, e, None, Some(fronted), 0, 0, WINEVENT_OUTOFCONTEXT);
        came(GetForegroundWindow());
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let timer = SetTimer(None, 0, ANEW, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_HOTKEY && m.hwnd.is_invalid() {
                win_down(m.wParam.0 as u16);
            } else if m.message == WM_TIMER && m.hwnd.is_invalid() {
                hear();
            } else {
                DispatchMessageW(&m);
            }
        }
        let _ = KillTimer(None, timer);
        if let Some(h) = HOOK.take() {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = UnhookWinEvent(events);
        listen(false);
        CATCHER.store(0, Relaxed);
        let _ = DestroyWindow(own);
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Remove the hook entirely, for example while a game runs.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        SWITCHING.store(false, Relaxed);
        PEEKING.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Those of `Cut`, in its order. `Snap` is off, as it is until asked for: its keys are the ones of Windows.
    const CUTS: [u32; Cut::ALL.len()] = [Combo::WIN | Combo::SHIFT | 0x57, Combo::WIN | 0x41, Combo::WIN | 0x42, Combo::WIN | 0x4E, Combo::WIN | 0x56, Combo::CTRL | Combo::SHIFT | 0x1B, Combo::WIN | Combo::SHIFT | 0x5A, Combo::WIN | Combo::SHIFT | 0x45, 0];
    const fn without(c: Cut) -> [u32; Cut::ALL.len()] {
        let mut v = CUTS;
        v[c as usize] = 0;
        v
    }
    const ALL: On = On { win: true, bar: true, search: true, cuts: CUTS, tiles: false, tell: false, alt_tab: true, volume: true, switching: false, peek: false, peeking: false };
    fn run(m: &mut Machine, on: &On, keys: &[(u16, bool)]) -> Vec<Verdict> {
        keys.iter().map(|k| m.step(k.0, k.1, on)).collect()
    }
    /// How often the hook was called.
    static HEARD: AtomicU32 = AtomicU32::new(0);
    /// The hook is taken away instead of installed anew.
    pub static TAKEN: AtomicBool = AtomicBool::new(false);
    pub fn heard() {
        HEARD.fetch_add(1, Relaxed);
    }
    /// The hook is gone without a word, and it hears again by itself.
    #[test]
    #[ignore = "sends a key that means nothing to the real desktop"]
    fn it_hears_again_after_the_hook_was_taken_away() {
        use std::time::{Duration, Instant};
        let tap = || {
            let n = HEARD.load(Relaxed);
            let key = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
            unsafe { SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(100));
            HEARD.load(Relaxed) > n
        };
        let until = |hears: bool| {
            let since = Instant::now();
            while tap() != hears && since.elapsed() < Duration::from_secs(12) {}
            since.elapsed()
        };
        start(std::sync::Arc::new(|_| {}));
        assert!(tap(), "it hears at first");
        TAKEN.store(true, Relaxed);
        until(false);
        // Longer than one turn of the timer: without a new hook it stays deaf.
        std::thread::sleep(Duration::from_millis(ANEW as u64 + 500));
        let deaf = !tap() && !tap();
        TAKEN.store(false, Relaxed);
        let took = until(true);
        let ok = tap();
        stop();
        eprintln!("deaf: {deaf}; hears again after {took:?}");
        assert!(deaf && ok);
        assert!(took < Duration::from_millis(ANEW as u64 + 500));
    }
    const LWIN: u16 = VK_LWIN.0;
    const ALT: u16 = VK_LMENU.0;
    const TAB: u16 = VK_TAB.0;
    /// A window the live test treats as if it ran as administrator.
    pub static DEAF_ONE: AtomicIsize = AtomicIsize::new(0);

    #[test]
    fn keys_that_began_out_of_sight() {
        let mut m = Machine::default();
        m.win_unseen(LWIN);
        assert_eq!(run(&mut m, &ALL, &[(LWIN, false)])[0], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        m.win_unseen(LWIN);
        let v = run(&mut m, &ALL, &[(VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()), "a screenshot stays with Windows");
        m.win_unseen(LWIN);
        assert_eq!(run(&mut m, &ALL, &[(0x41, true)])[0].key, Some(Key::Quick));
        m.tab_unseen(false);
        let v = run(&mut m, &On { switching: true, ..ALL }, &[(TAB, false), (TAB, true), (TAB, false), (ALT, false)]);
        assert!(!v[0].swallow, "Windows saw that Tab go down");
        assert_eq!((v[1].key, v[1].swallow, v[2].swallow), (Some(Key::Switch(false)), true, true));
        assert_eq!(v[3], Verdict { swallow: false, mask: true, key: Some(Key::SwitchDone) });
    }
    /// cargo test ... over_admin -- --ignored --nocapture
    /// Windows' real switcher and start, over a window that stands in for a program run as administrator.
    #[test]
    #[ignore = "takes the keyboard for some seconds"]
    fn over_admin() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let say = move |s: String| println!("{:7.1} {s}", t0.elapsed().as_secs_f64() * 1000.0);
        let front = || crate::wins::class(unsafe { GetForegroundWindow() });
        // What the hook would not see over such a program is marked as ours: it lets that pass.
        let send = |v: VIRTUAL_KEY, up: bool, seen: bool| unsafe {
            let mut i = press(v, up);
            i.Anonymous.ki.dwExtraInfo = if seen { 0 } else { OURS };
            SendInput(&[i], size_of::<INPUT>() as i32);
        };
        let watch = |ms: u64| {
            let (end, mut last) = (Instant::now() + Duration::from_millis(ms), String::new());
            while Instant::now() < end {
                let host = unsafe { FindWindowW(w!("XamlExplorerHostIslandWindow"), None) }.is_ok_and(|h| unsafe { IsWindowVisible(h).as_bool() } && !crate::wins::cloaked(h));
                let now = format!("front {} raw, switcher of Windows {}", front(), if host { "SHOWN" } else { "no" });
                if now != last {
                    say(now.clone());
                    last = now;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let old = unsafe { GetForegroundWindow() };
        DEAF_ONE.store(old.0 as isize, Relaxed);
        for k in [&WIN, &BAR, &ALT_TAB, &SEARCH] {
            k.store(true, Relaxed);
        }
        let got = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let g = got.clone();
        start(std::sync::Arc::new(move |k| {
            say(format!("KEY {k:?}"));
            if k == Key::SwitchDone {
                SWITCHING.store(false, Relaxed);
            }
            g.lock().unwrap().push(k);
        }));
        for n in 0..8 {
            say(format!("--- Alt+Tab {n}"));
            got.lock().unwrap().clear();
            send(VK_MENU, false, false);
            send(VK_TAB, false, false);
            watch(120);
            send(VK_TAB, true, true);
            send(VK_TAB, false, true);
            send(VK_TAB, true, true);
            watch(250);
            send(VK_MENU, true, true);
            watch(450);
            assert_eq!(*got.lock().unwrap(), [Key::Switch(false), Key::Switch(false), Key::SwitchDone]);
            assert_eq!(unsafe { GetForegroundWindow() }, old, "nothing was chosen, so it is back");
        }
        say("--- Win and a letter Windows has nothing for".into());
        got.lock().unwrap().clear();
        send(VK_LWIN, false, false);
        watch(60);
        send(VK_F7, false, true);
        send(VK_F7, true, true);
        watch(60);
        assert_eq!(unsafe { GetForegroundWindow() }, old, "back at once");
        send(VK_LWIN, true, false);
        watch(600);
        assert!(got.lock().unwrap().is_empty());
        say("--- Win".into());
        got.lock().unwrap().clear();
        send(VK_LWIN, false, false);
        watch(80);
        send(VK_LWIN, true, true);
        watch(500);
        assert_eq!(*got.lock().unwrap(), [Key::Win]);
        // The Vitral that is running hears the release too and opens its own.
        assert_ne!(front(), "Windows.UI.Core.CoreWindow", "start of Windows");
        stop();
    }

    #[test]
    fn win_alone_opens_start_and_hides_it_from_windows() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        assert!(v.iter().all(|v| !v.swallow));
    }
    #[test]
    fn windows_shortcuts_stay_with_windows() {
        // Win+E, Win+Shift+S
        for keys in [&[(LWIN, true), (0x45, true), (0x45, false), (LWIN, false)][..], &[(LWIN, true), (VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false)]] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn tools_alone_take_only_their_keys() {
        let on = On { win: true, bar: false, search: true, cuts: [CUTS[0], 0, 0, 0, 0, CUTS[5], 0, 0, 0], tiles: false, tell: false, alt_tab: false, volume: false, switching: false, peek: false, peeking: false };
        let v = run(&mut Machine::default(), &on, &[(LWIN, true), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: false, mask: true, key: Some(Key::Win) }, "the search, and not start");
        // What belongs to the bar of Vitral stays with Windows.
        for k in [0x41, 0x42, 0x4E, 0x31] {
            assert!(run(&mut Machine::default(), &on, &[(LWIN, true), (k, true), (k, false), (LWIN, false)]).iter().all(|v| *v == Verdict::default()));
        }
        let v = run(&mut Machine::default(), &on, &[(LWIN, true), (0x53, true), (0x53, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[3].mask, v[3].key), (Some(Key::Search), true, None), "start must not open afterwards");
        let v = run(&mut Machine::default(), &on, &[(VK_LCONTROL.0, true), (VK_LSHIFT.0, true), (VK_ESCAPE.0, true)]);
        assert_eq!(v[2].key, Some(Key::Tasks));
        let off = On { win: false, search: false, cuts: [0; Cut::ALL.len()], ..on };
        for k in [0x53, 0x41] {
            assert!(run(&mut Machine::default(), &off, &[(LWIN, true), (LWIN, false), (LWIN, true), (k, true), (k, false), (LWIN, false)]).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn another_wallpaper() {
        const W: u16 = 0x57;
        let press = [(LWIN, true), (VK_LSHIFT.0, true), (W, true), (W, true), (W, false), (VK_LSHIFT.0, false), (LWIN, false)];
        let v = run(&mut Machine::default(), &ALL, &press);
        assert_eq!(v[2], Verdict { swallow: true, mask: false, key: Some(Key::Walls) });
        assert_eq!((v[3].key, v[3].swallow, v[4].swallow), (None, true, true), "holding it opens one");
        assert_eq!(v[6], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        // Win+W belongs to Windows.
        for (on, keys) in [(ALL, &[(LWIN, true), (W, true), (W, false)][..]), (On { cuts: without(Cut::Walls), ..ALL }, &press)] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn shortcuts_of_their_own() {
        const CTRL: u16 = VK_LCONTROL.0;
        const Q: u16 = 0x51;
        assert!(Cut::ALL.iter().all(|c| *c == Cut::Snap || c.usual().0 == CUTS[*c as usize]));
        let mut cuts = CUTS;
        cuts[Cut::Walls as usize] = Combo::CTRL | Combo::ALT | Q as u32;
        let on = On { cuts, ..ALL };
        let v = run(&mut Machine::default(), &on, &[(CTRL, true), (ALT, true), (Q, true), (Q, true), (Q, false), (ALT, false), (CTRL, false)]);
        assert_eq!((v[2].key, v[2].swallow, v[3].key, v[4].swallow), (Some(Key::Walls), true, None, true));
        assert!(v[5].mask, "Alt alone would go to the menu of the program");
        // AltGr+Q is an @, and Windows sends a Ctrl with it. The keys of before are free.
        for keys in [&[(CTRL, true), (VK_RMENU.0, true), (Q, true), (Q, false)][..], &[(LWIN, true), (VK_LSHIFT.0, true), (0x57, true), (0x57, false)]] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
        // Told a new one: nothing opens, not even with the Windows key alone.
        let tell = On { tell: true, ..ALL };
        let mut m = Machine::default();
        let v = run(&mut m, &tell, &[(LWIN, true), (LWIN, false), (LWIN, true), (0x41, true), (0x41, true)]);
        assert_eq!((v[0].key, v[1].key, v[1].mask), (Some(Key::Holding(Combo::WIN)), Some(Key::Holding(0)), true));
        // What is held is told as it is pressed and let go, but not AltGr, and not again while it is held on.
        let t = run(&mut Machine::default(), &tell, &[(ALT, true), (ALT, true), (CTRL, true), (ALT, false), (CTRL, false), (CTRL, true), (VK_RMENU.0, true)]);
        let all: Vec<_> = t.iter().map(|v| v.key).collect();
        let held = |k| Some(Key::Holding(k));
        assert_eq!(all, [held(Combo::ALT), None, held(Combo::ALT | Combo::CTRL), held(Combo::CTRL), held(0), held(Combo::CTRL), held(0)]);
        assert!(t[3].mask, "Alt alone would go to the menu of the window");
        assert_eq!((v[3].key, v[4].key, v[4].swallow), (Some(Key::Told(Combo(Combo::WIN | 0x41))), None, true));
        // It is taken by then, and the keys are still held.
        let v = run(&mut m, &ALL, &[(0x41, true), (0x41, false), (LWIN, false)]);
        assert_eq!((v[0].key, v[1].swallow, v[2].key, v[2].mask), (None, true, None, true));
    }
    #[test]
    fn side_by_side() {
        const LEFT: u16 = VK_LEFT.0;
        let on = On { tiles: true, ..ALL };
        let v = run(&mut Machine::default(), &on, &[(LWIN, true), (LEFT, true), (LEFT, true), (LEFT, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[2].key, v[2].swallow, v[3].swallow), (Some(Key::Tile(Tile::Go, Way::Left)), None, true, true));
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        let v = run(&mut Machine::default(), &on, &[(LWIN, true), (VK_LSHIFT.0, true), (LEFT, true)]);
        assert_eq!(v[2].key, Some(Key::Tile(Tile::Move, Way::Left)));
        let v = run(&mut Machine::default(), &on, &[(LWIN, true), (ALT, true), (LEFT, true), (LEFT, true), (LEFT, false), (ALT, false)]);
        assert_eq!((v[2].key, v[3].key, v[5].mask), (Some(Key::Tile(Tile::Size, Way::Left)), Some(Key::Tile(Tile::Size, Way::Left)), true));
        assert_eq!(run(&mut Machine::default(), &on, &[(LWIN, true), (0x46, true)])[1].key, Some(Key::Float));
        // Other desktops are reached with Ctrl as well, and while it is off all of it belongs to Windows.
        for (on, keys) in [(&on, &[(LWIN, true), (VK_LCONTROL.0, true), (LEFT, true)][..]), (&ALL, &[(LWIN, true), (LEFT, true)]), (&ALL, &[(LWIN, true), (0x46, true)]), (&on, &[(LEFT, true)])] {
            assert!(run(&mut Machine::default(), on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn main_panel() {
        const N: u16 = 0x4E;
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (N, true), (N, true), (N, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[2].key, v[2].swallow), (Some(Key::Home), None, true), "holding it opens it once");
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        // Win+Shift+N is somebody else's.
        assert!(run(&mut Machine::default(), &ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (N, true), (N, false)]).iter().all(|v| !v.swallow));
    }
    #[test]
    fn numbered_apps() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x33, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::App(2, false)) });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
    }
    #[test]
    fn what_was_copied() {
        const V: u16 = 0x56;
        let press = [(LWIN, true), (V, true), (V, true), (V, false), (LWIN, false)];
        // With and without the Windows key itself; neither opens the Start menu of Windows afterwards.
        for on in [ALL, On { win: false, bar: false, ..ALL }] {
            let v = run(&mut Machine::default(), &on, &press);
            assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::Clips) });
            assert_eq!((v[2].key, v[2].swallow, v[3].swallow), (None, true, true));
            assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None });
        }
        // Otherwise the list of Windows opens, and Win+Shift+V is somebody else's.
        for (on, keys) in [(On { cuts: without(Cut::Clips), ..ALL }, &press[..]), (ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false)])] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
        // Nothing else is touched when only this is on.
        let v = run(&mut Machine::default(), &On { win: false, bar: false, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn alt_tab() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(ALT, true), (TAB, true)]);
        assert_eq!(v[1].key, Some(Key::Switch(false)));
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(TAB, false), (0x31, true), (ALT, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::SwitchKey(0x31)) });
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::SwitchDone) });
        // A number closes the switcher and is still held, and so is Alt.
        run(&mut m, &on, &[(ALT, true), (0x31, true)]);
        let v = run(&mut m, &ALL, &[(0x31, true), (0x31, false), (0x31, true)]);
        assert_eq!((v[0].swallow, v[0].key, v[1].swallow, v[2].swallow), (true, None, true, false));
    }
    #[test]
    fn releases_follow_their_presses() {
        const CTRL: u16 = VK_LCONTROL.0;
        const W: u16 = 0x57;
        let mut m = Machine::default();
        // AltGr is Ctrl and Alt together; W was held before.
        run(&mut m, &ALL, &[(W, true), (CTRL, true), (VK_RMENU.0, true), (TAB, true)]);
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(W, true), (W, false), (CTRL, false), (TAB, false), (0x31, true), (VK_RMENU.0, false)]);
        assert!(v[0].swallow, "repeats belong to the switcher");
        assert!(!v[1].swallow && !v[2].swallow, "Windows saw these go down");
        assert!(v[3].swallow, "and this one it did not");
        assert!(run(&mut m, &ALL, &[(0x31, false)])[0].swallow, "even when the switcher is gone");
        // Win+3, and Win is let go first: what repeats now is typed.
        let v = run(&mut m, &ALL, &[(LWIN, true), (0x33, true), (LWIN, false), (0x33, true), (0x33, false)]);
        assert!(v[1].swallow && !v[3].swallow && !v[4].swallow);
    }
    #[test]
    fn a_release_that_never_came() {
        let mut m = Machine::default();
        // Win+L; Win is let go on the lock screen.
        run(&mut m, &ALL, &[(LWIN, true), (0x4C, true)]);
        m.agree(0x41, Held { win: false, alt: false, shift: false, ctrl: false });
        assert_eq!(m.step(0x41, true, &ALL), Verdict::default(), "just the letter a");
    }
    #[test]
    fn the_task_manager() {
        const ESC: u16 = VK_ESCAPE.0;
        let press = [(VK_LCONTROL.0, true), (VK_LSHIFT.0, true), (ESC, true), (ESC, true), (ESC, false)];
        let v = run(&mut Machine::default(), &ALL, &press);
        assert_eq!(v[2], Verdict { swallow: true, mask: false, key: Some(Key::Tasks) });
        assert_eq!((v[3].key, v[3].swallow, v[4].swallow), (None, true, true), "holding it opens one");
        // Ctrl+Esc and Shift+Esc are not it, and Windows keeps it when the keys are its own.
        for (on, keys) in [(ALL, &[(VK_LCONTROL.0, true), (ESC, true)][..]), (ALL, &[(VK_LSHIFT.0, true), (ESC, true)]), (On { cuts: without(Cut::Tasks), ..ALL }, &press)] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn a_look_at_a_file() {
        const SPACE: u16 = VK_SPACE.0;
        const ESC: u16 = VK_ESCAPE.0;
        let (there, open) = (On { peek: true, ..ALL }, On { peeking: true, ..ALL });
        let mut m = Machine::default();
        assert_eq!(run(&mut m, &there, &[(SPACE, true)])[0], Verdict { swallow: true, mask: false, key: Some(Key::Peek(true)) });
        let v = run(&mut m, &open, &[(SPACE, true), (SPACE, false), (SPACE, true)]);
        assert_eq!((v[0].key, v[0].swallow, v[1].swallow), (None, true, true), "holding it does not close it again");
        assert_eq!(v[2].key, Some(Key::Peek(false)));
        // By then it is closed, and nobody asks where the release belongs.
        assert!(run(&mut m, &ALL, &[(SPACE, false)])[0].swallow);
        assert_eq!(run(&mut m, &open, &[(ESC, true)])[0].key, Some(Key::Peek(false)));
        // Anywhere else, and with another key held, both are typed.
        for (on, keys) in [(&ALL, &[(SPACE, true), (SPACE, false), (ESC, true)][..]), (&there, &[(VK_LCONTROL.0, true), (SPACE, true)]), (&there, &[(VK_LSHIFT.0, true), (SPACE, true)]), (&there, &[(ESC, true)])] {
            assert!(run(&mut Machine::default(), on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn screenshots_are_ours_only_when_asked_for() {
        let snap = Cut::Snap as usize;
        let mut on = On { win: false, bar: false, search: false, cuts: [0; Cut::ALL.len()], tiles: false, tell: false, alt_tab: false, volume: false, switching: false, peek: false, peeking: false };
        let print = VK_SNAPSHOT.0;
        let keys = [(LWIN, true), (VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false), (print, true), (print, false), (LWIN, true), (print, true), (print, false), (LWIN, false)];
        assert!(run(&mut Machine::default(), &on, &keys).iter().all(|v| *v == Verdict::default()));
        on.cuts[snap] = Combo::WIN | Combo::SHIFT | 0x53;
        let v = run(&mut Machine::default(), &on, &keys);
        assert_eq!((v[2].key, v[2].swallow, v[3].swallow, v[5].mask), (Some(Key::Snap), true, true, true));
        assert_eq!((v[6].key, v[7].swallow), (Some(Key::Snap), true));
        assert_eq!(v[9], Verdict::default(), "Win+Print Screen saves the whole screen and stays with Windows");
    }
    #[test]
    fn everything_off_changes_nothing() {
        let off = On { win: false, bar: false, search: false, cuts: [0; Cut::ALL.len()], tiles: false, tell: false, alt_tab: false, volume: false, switching: false, peek: false, peeking: false };
        let v = run(&mut Machine::default(), &off, &[(LWIN, true), (0x31, true), (0x56, true), (LWIN, false), (ALT, true), (TAB, true), (ALT, false), (VK_VOLUME_UP.0, true)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
}

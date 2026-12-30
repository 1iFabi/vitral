//! The keys the shell answers instead of Windows. The hook has a thread to itself: whatever the
//! rest of the program does, typing stays immediate.
use crate::Post;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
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
    /// Win+N: the main panel.
    Home,
    Search,
    /// Win+V: what was copied.
    Clips,
    /// Ctrl+Shift+Esc.
    Tasks,
    /// Win+Shift+F: another wallpaper. Windows has nothing there.
    Walls,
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
}

pub static WIN: AtomicBool = AtomicBool::new(false);
/// Win+1–9, Win+A, Win+B and Win+N, which open things on the bar.
pub static BAR: AtomicBool = AtomicBool::new(false);
/// Win+S alone, Win+Shift+F, and Ctrl+Shift+Esc.
pub static SEARCH: AtomicBool = AtomicBool::new(false);
pub static FAN: AtomicBool = AtomicBool::new(false);
pub static TASKS: AtomicBool = AtomicBool::new(false);
pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicBool = AtomicBool::new(false);
pub static CLIPS: AtomicBool = AtomicBool::new(false);
/// Set by the shell while the window switcher is open.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);
/// Whether space shows a file.
pub static PEEK: AtomicBool = AtomicBool::new(false);
/// A file is being looked at.
pub static PEEKING: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// When keys for a screenshot were pressed last, in milliseconds since the start of Windows; 0 for never.
static SNIP: AtomicU64 = AtomicU64::new(0);
/// The same for the last letter typed anywhere.
static TYPED: AtomicU64 = AtomicU64::new(0);
/// Letters typed one after another in a folder look for a name, and names have spaces.
const NAME: u64 = 1000;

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
    fan: bool,
    tasks: bool,
    alt_tab: bool,
    volume: bool,
    clips: bool,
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
    /// Some releases never arrive: after Win+L they go to the lock screen, and a program
    /// running as administrator keeps its keys to itself. Without this the letters typed next
    /// would be taken for shortcuts.
    fn agree(&mut self, vk: u16, h: Held) {
        if matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL) {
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
        if !down {
            out.swallow = std::mem::take(&mut self.eaten[i]);
        } else if !out.swallow {
            self.eaten[i] = false;
        } else if !was {
            self.eaten[i] = true;
        }
        out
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
                    if !self.used && (on.win || self.kept) {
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
        if self.alt && (on.switching || down && was && self.eaten[vk as usize & 255]) {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: (down && on.switching).then_some(Key::SwitchKey(vk)) };
        }
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        if v == VK_ESCAPE && on.tasks && ctrl && self.shift && !self.win && !self.alt {
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Tasks) };
        }
        if !self.win && !self.alt && !self.shift && !ctrl && (on.peeking && matches!(v, VK_SPACE | VK_ESCAPE) || on.peek && v == VK_SPACE) {
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Peek(!on.peeking)) };
        }
        if self.win {
            if !self.alt && !self.down[VK_LCONTROL.0 as usize] && !self.down[VK_RCONTROL.0 as usize] {
                let k = match vk {
                    0x56 if on.clips && !self.shift => Some(Key::Clips),
                    // Win+Shift+S is a screenshot and stays with Windows.
                    0x53 | 0x51 if on.search && !self.shift => Some(Key::Search),
                    0x46 if on.fan && self.shift => Some(Key::Walls),
                    _ if !on.bar => None,
                    0x31..=0x39 => Some(Key::App(vk as usize - 0x31, self.shift)),
                    0x41 if !self.shift => Some(Key::Quick),
                    0x42 if !self.shift => Some(Key::Tray),
                    0x4E if !self.shift => Some(Key::Home),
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

/// Is something held down that would turn Ctrl+V into something else, or Enter, which would repeat?
pub fn busy() -> bool {
    [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN, VK_V].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let (peek, peeking) = peek(k.vkCode as u16, down);
                let on = On { peek, peeking, win: WIN.load(Relaxed), bar: BAR.load(Relaxed), search: SEARCH.load(Relaxed), fan: FAN.load(Relaxed), tasks: TASKS.load(Relaxed), alt_tab: ALT_TAB.load(Relaxed), volume: VOLUME.load(Relaxed), clips: CLIPS.load(Relaxed), switching: SWITCHING.load(Relaxed) };
                let v = STATE.with_borrow_mut(|(m, post)| {
                    let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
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
                    if let (Some(key), Some(p)) = (v.key, post.as_ref()) {
                        // Before the shell gets to it, so the next key already goes to the switcher.
                        if matches!(key, Key::Switch(_)) {
                            SWITCHING.store(true, Relaxed);
                        }
                        if let Key::Peek(on) = key {
                            PEEKING.store(on, Relaxed);
                        }
                        p(key);
                    }
                    v
                });
                if v.mask {
                    mask_key();
                }
                if v.swallow {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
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
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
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
    const ALL: On = On { win: true, bar: true, search: true, fan: true, tasks: true, alt_tab: true, volume: true, clips: true, switching: false, peek: false, peeking: false };
    fn run(m: &mut Machine, on: &On, keys: &[(u16, bool)]) -> Vec<Verdict> {
        keys.iter().map(|k| m.step(k.0, k.1, on)).collect()
    }
    const LWIN: u16 = VK_LWIN.0;
    const ALT: u16 = VK_LMENU.0;
    const TAB: u16 = VK_TAB.0;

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
        let on = On { win: true, bar: false, search: true, fan: true, tasks: true, alt_tab: false, volume: false, clips: false, switching: false, peek: false, peeking: false };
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
        let off = On { win: false, search: false, fan: false, tasks: false, ..on };
        for k in [0x53, 0x41] {
            assert!(run(&mut Machine::default(), &off, &[(LWIN, true), (LWIN, false), (LWIN, true), (k, true), (k, false), (LWIN, false)]).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn another_wallpaper() {
        const F: u16 = 0x46;
        let press = [(LWIN, true), (VK_LSHIFT.0, true), (F, true), (F, true), (F, false), (VK_LSHIFT.0, false), (LWIN, false)];
        let v = run(&mut Machine::default(), &ALL, &press);
        assert_eq!(v[2], Verdict { swallow: true, mask: false, key: Some(Key::Walls) });
        assert_eq!((v[3].key, v[3].swallow, v[4].swallow), (None, true, true), "holding it opens one");
        assert_eq!(v[6], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        // Win+F belongs to Windows.
        for (on, keys) in [(ALL, &[(LWIN, true), (F, true), (F, false)][..]), (On { fan: false, ..ALL }, &press)] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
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
        for (on, keys) in [(On { clips: false, ..ALL }, &press[..]), (ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false)])] {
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
        for (on, keys) in [(ALL, &[(VK_LCONTROL.0, true), (ESC, true)][..]), (ALL, &[(VK_LSHIFT.0, true), (ESC, true)]), (On { tasks: false, ..ALL }, &press)] {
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
    fn everything_off_changes_nothing() {
        let off = On { win: false, bar: false, search: false, fan: false, tasks: false, alt_tab: false, volume: false, clips: false, switching: false, peek: false, peeking: false };
        let v = run(&mut Machine::default(), &off, &[(LWIN, true), (0x31, true), (0x56, true), (LWIN, false), (ALT, true), (TAB, true), (ALT, false), (VK_VOLUME_UP.0, true)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
}

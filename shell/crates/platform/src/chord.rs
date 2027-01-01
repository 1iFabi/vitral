//! The keys of a shortcut with the Windows key, to be shown while they are pressed. Nothing else gets here.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// More than this nobody holds.
const MOST: usize = 5;
/// In the order they are named. Only the first one starts something to show.
const MODIFIERS: [VIRTUAL_KEY; 4] = [VK_LWIN, VK_CONTROL, VK_MENU, VK_SHIFT];
/// Windows puts a left Ctrl of its own before AltGr and marks it so.
const NOT_CTRL: u32 = 0x21D;

/// The keys, and which of them are still held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chord {
    keys: [u16; MOST],
    down: [bool; MOST],
}
impl Chord {
    pub fn new(of: &[(u16, bool)]) -> Chord {
        let mut c = Chord::default();
        for (i, (k, d)) in of.iter().take(MOST).enumerate() {
            (c.keys[i], c.down[i]) = (*k, *d);
        }
        c
    }
    pub fn keys(&self) -> impl Iterator<Item = (u16, bool)> + '_ {
        self.keys.iter().copied().zip(self.down).filter(|k| k.0 != 0)
    }
    pub fn held(&self) -> bool {
        self.down.contains(&true)
    }
    /// Does it take a picture of the screen? Win+Print Screen and Win+Shift+S.
    pub fn snaps(&self) -> bool {
        let has = |v: VIRTUAL_KEY| self.keys.contains(&v.0);
        has(VK_SNAPSHOT) || has(VK_SHIFT) && has(VK_S) && !has(VK_CONTROL) && !has(VK_MENU)
    }
    pub fn let_go(&mut self) {
        self.down = Default::default();
    }
}

fn modifier(vk: u16) -> Option<usize> {
    Some(match VIRTUAL_KEY(vk) {
        VK_LWIN | VK_RWIN => 0,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => 1,
        VK_MENU | VK_LMENU | VK_RMENU => 2,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => 3,
        _ => return None,
    })
}

/// Follows the keys. No system calls, so it can be tested.
#[derive(Default)]
pub(crate) struct Ear {
    modifiers: [bool; 4],
    altgr: bool,
    keys: Vec<(u16, bool)>,
}
impl Ear {
    /// `held`: the modifiers as Windows sees them. Some releases never arrive, see `Machine::agree`.
    /// Returns what there is to show, if that is something else now.
    pub fn step(&mut self, vk: u16, scan: u32, down: bool, held: [bool; 4]) -> Option<Chord> {
        let v = VIRTUAL_KEY(vk);
        if v == VK_LCONTROL && scan == NOT_CTRL {
            self.altgr |= down;
            return None;
        }
        if v == VK_RMENU && self.altgr {
            self.altgr = down;
            return None;
        }
        // Not keys of a keyboard.
        if matches!(vk, 0 | 0xE7 | 0xE8 | 0xFF) {
            return None;
        }
        let was = Chord::new(&self.keys);
        let own = modifier(vk);
        for (i, m) in self.modifiers.iter_mut().enumerate() {
            *m = if own == Some(i) { down } else { *m && held[i] };
        }
        if !self.modifiers[0] {
            self.keys.iter_mut().for_each(|k| k.1 = false);
        } else {
            let vk = own.map_or(vk, |i| MODIFIERS[i].0);
            if down && !self.keys.contains(&(vk, true)) {
                // Another key: what was let go before belongs to the last shortcut.
                self.keys.retain(|k| k.1 || k.0 == vk);
            }
            for (i, on) in self.modifiers.into_iter().enumerate() {
                match self.keys.iter_mut().find(|k| k.0 == MODIFIERS[i].0) {
                    Some(k) => k.1 = on,
                    None if on => {
                        let at = self.keys.iter().take_while(|k| modifier(k.0).is_some_and(|m| m < i)).count();
                        self.keys.insert(at, (MODIFIERS[i].0, true));
                    }
                    None => {}
                }
            }
            if own.is_none() {
                match self.keys.iter_mut().find(|k| k.0 == vk) {
                    Some(k) => k.1 = down,
                    None if down => self.keys.push((vk, true)),
                    None => {}
                }
            }
            self.keys.truncate(MOST);
        }
        let now = Chord::new(&self.keys);
        (now != was).then_some(now)
    }
}

/// Is the Windows key held?
pub fn armed() -> bool {
    [VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

/// What is written on a key, on the keyboard of the user.
pub fn name(vk: u16) -> String {
    // Windows has no name for those after F12.
    if (VK_F1.0..=VK_F24.0).contains(&vk) {
        return format!("F{}", vk - VK_F1.0 + 1);
    }
    let letter = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0xFFFF;
    if let Some(c) = char::from_u32(letter).filter(|c| !c.is_control() && !c.is_whitespace()) {
        return c.to_uppercase().collect();
    }
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
    // Page Up to Delete also exist on the number pad, where they are called otherwise.
    let far = scan >> 8 != 0 || matches!(vk, 0x21..=0x2E);
    let mut b = [0u16; 32];
    let n = unsafe { GetKeyNameTextW(((scan & 0xFF) << 16 | (far as u32) << 24) as i32, &mut b) };
    let s = String::from_utf16_lossy(&b[..n.max(0) as usize]);
    // Windows shouts some of them: SUPR.
    let mut c = s.chars();
    match c.next() {
        Some(first) if s.chars().count() > 3 => first.to_uppercase().chain(c.flat_map(|c| c.to_lowercase())).collect(),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: u16 = VK_LWIN.0;
    const CTRL: u16 = VK_LCONTROL.0;
    const SHIFT: u16 = VK_LSHIFT.0;
    const C: u16 = 0x43;
    const S: u16 = 0x53;
    const V: u16 = 0x56;
    const ALL: [bool; 4] = [true; 4];
    #[test]
    fn function_keys_have_a_name() {
        assert_eq!((name(VK_F1.0), name(VK_F21.0)), ("F1".into(), "F21".into()));
    }
    fn show(e: &mut Ear, keys: &[(u16, bool)]) -> Vec<(u16, bool)> {
        for k in keys {
            e.step(k.0, 0, k.1, ALL);
        }
        Chord::new(&e.keys).keys().collect()
    }
    #[test]
    fn a_shortcut_lights_up_and_goes_out() {
        let mut e = Ear::default();
        // Shift came first, and is still named after the Windows key.
        assert_eq!(show(&mut e, &[(SHIFT, true), (WIN, true), (S, true)]), [(WIN, true), (VK_SHIFT.0, true), (S, true)]);
        assert_eq!(e.step(S, 0, true, ALL), None, "held, it repeats");
        assert_eq!(show(&mut e, &[(S, false)]), [(WIN, true), (VK_SHIFT.0, true), (S, false)]);
        let last = e.step(WIN, 0, false, ALL).unwrap();
        assert!(!last.held() && last.keys().count() == 3, "all of it stays to be read");
    }
    #[test]
    fn a_screenshot_is_told_from_other_shortcuts() {
        let snaps = |keys: &[(u16, bool)]| {
            let mut e = Ear::default();
            show(&mut e, keys);
            Chord::new(&e.keys).snaps()
        };
        assert!(snaps(&[(WIN, true), (SHIFT, true), (S, true)]));
        assert!(snaps(&[(WIN, true), (SHIFT, true), (S, true), (S, false), (SHIFT, false), (WIN, false)]), "also while it goes away");
        assert!(snaps(&[(WIN, true), (VK_SNAPSHOT.0, true)]));
        assert!(!snaps(&[(WIN, true), (S, true)]), "the search");
        assert!(!snaps(&[(WIN, true), (SHIFT, true)]));
    }
    #[test]
    fn only_with_the_windows_key() {
        let mut e = Ear::default();
        let (win, ctrl) = ((WIN, true), (VK_CONTROL.0, true));
        assert!(show(&mut e, &[(CTRL, true), (C, true), (C, false)]).is_empty());
        // Ctrl was there first, and counts from now on.
        assert_eq!(show(&mut e, &[(WIN, true), (V, true)]), [win, ctrl, (V, true)]);
        assert_eq!(show(&mut e, &[(V, false), (S, true)]), [win, ctrl, (S, true)], "one after another");
        let after = show(&mut e, &[(S, false), (WIN, false), (C, true)]);
        assert!(after.iter().all(|k| !k.1 && k.0 != C), "Ctrl alone again");
    }
    #[test]
    fn what_is_typed_stays_private() {
        let mut e = Ear::default();
        assert!(show(&mut e, &[(SHIFT, true), (S, true), (S, false), (SHIFT, false), (C, true), (C, false)]).is_empty());
        // AltGr+Q is an @ and no shortcut.
        assert_eq!(e.step(CTRL, NOT_CTRL, true, ALL), None);
        assert!(show(&mut e, &[(VK_RMENU.0, true), (0x51, true), (0x51, false)]).is_empty());
        assert_eq!(e.step(CTRL, NOT_CTRL, false, ALL), None);
        assert!(show(&mut e, &[(VK_RMENU.0, false), (0x51, true)]).is_empty());
        // Win+L; Win is let go on the lock screen, and then comes the password.
        show(&mut e, &[(WIN, true), (0x4C, true)]);
        let c = e.step(S, 0, true, [false; 4]).unwrap();
        assert!(!c.held() && c.keys().all(|k| k.0 != S));
        assert_eq!(e.step(C, 0, true, [false; 4]), None);
    }
    #[test]
    fn keys_have_names() {
        assert_eq!((name(0x41).as_str(), name(0x70).as_str()), ("A", "F1"));
        assert!(!name(VK_DELETE.0).is_empty());
    }
}

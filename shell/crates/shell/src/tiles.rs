//! Windows side by side on the real screens. Who goes where is worked out in `vitral_core::tiling`; here the windows
//! are found, told their place, and given back the one they had.
use crate::app::{App, Tick};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use vitral_core::tiling::{done, next, Done, Room, Tree, Way};
use vitral_core::{rect, Rect};
use vitral_platform::keys::Tile;
use vitral_platform::{util, wins};

/// How long a window may take to go where it was told, and how many times it is told.
const PATIENCE: Duration = Duration::from_millis(150);
const TRIES: u8 = 3;
/// Nobody gets less than this.
const LEAST: (f32, f32) = (240.0, 160.0);

struct Kept {
    before: wins::Spot,
    want: Rect,
    /// Where it stayed in the end, which need not be the same: some have a least size, or one that goes by letters.
    got: Option<Rect>,
    tries: u8,
    told: Option<Instant>,
    least: (f32, f32),
    /// It has been in its place. Maximised after that, it is so on purpose.
    settled: bool,
    /// Just brought here from another screen: which one, and how that was arranged. There may be no room for it here.
    home: Option<(isize, Tree)>,
}
impl Kept {
    fn new(before: wins::Spot) -> Kept {
        Kept { before, want: Rect::default(), got: None, tries: 0, told: None, least: (0.0, 0.0), settled: false, home: None }
    }
    /// It fills the screen on purpose, and its place waits for it.
    fn fills(&self, h: isize) -> bool {
        self.settled && wins::maximised(h) || wins::fullscreen(h).is_some()
    }
    /// It was told to go somewhere a moment ago.
    fn going(&self) -> bool {
        self.told.is_some_and(|t| t.elapsed() < PATIENCE * TRIES as u32)
    }
    fn stays(&mut self, at: Rect) {
        (self.got, self.told, self.settled) = (Some(at), None, true);
    }
    fn again(&mut self) {
        (self.got, self.tries, self.told) = (None, 0, None);
    }
}
struct Desk {
    id: isize,
    name: String,
    /// All of the screen, and what windows may have of it.
    whole: Rect,
    area: Rect,
    scale: f32,
    tree: Tree,
}
#[derive(Default)]
pub struct Tiles {
    desks: Vec<Desk>,
    /// The arrangement of screens that were unplugged.
    away: HashMap<String, Tree>,
    kept: HashMap<isize, Kept>,
    /// Taken out by hand, or not to be had.
    free: HashSet<isize>,
    /// The one used last, and the one with the coloured edge.
    last: isize,
    lit: isize,
}

fn near(a: &Rect, b: &Rect) -> bool {
    done(a, b) == Done::Nothing
}

impl Tiles {
    fn desk_of(&self, h: isize) -> Option<usize> {
        self.desks.iter().position(|d| d.tree.has(h))
    }
    /// Do something with the arrangement of a screen and what it is worked out from.
    fn with<T>(&mut self, n: usize, gap: f32, wins: &[wins::Win], f: impl FnOnce(&mut Tree, &Room) -> T) -> T {
        let (d, kept) = (&mut self.desks[n], &self.kept);
        let floor = (LEAST.0 * d.scale, LEAST.1 * d.scale);
        let least = |h: isize| kept.get(&h).map_or(floor, |k| (k.least.0.max(floor.0), k.least.1.max(floor.1)));
        let shown = |h: isize| wins.iter().any(|w| w.hwnd == h && !w.minimized);
        f(&mut d.tree, &Room { area: d.area, gap: (gap * d.scale).round(), shown: &shown, least: &least })
    }
    fn places(&mut self, n: usize, gap: f32, wins: &[wins::Win]) -> Vec<(isize, Rect)> {
        self.with(n, gap, wins, |t, r| t.place(r))
    }
    /// Take a window out and leave it alone from now on.
    fn let_go(&mut self, h: isize) {
        self.desks.iter_mut().for_each(|d| d.tree.remove(h));
        self.free.insert(h);
        if let Some(k) = self.kept.remove(&h) {
            wins::put_back(h, &k.before);
        }
    }
    /// Give a window a place on that screen, beside that one or where there is most room. `false` if there is none: then it
    /// stays on the screen it came from, and one that came from nowhere is left alone.
    fn join(&mut self, n: usize, h: isize, beside: Option<isize>, gap: f32, wins: &[wins::Win]) -> bool {
        let (was, last) = (self.desk_of(h).filter(|w| *w != n), self.last);
        self.desks[n].tree.remove(h);
        let mut least = (0.0, 0.0);
        if let Some(k) = self.kept.get_mut(&h) {
            least = k.least;
            // On a screen with another scale its least size is another one.
            if was.is_some() {
                k.least = (0.0, 0.0);
            }
            k.again();
        }
        let fits = self.with(n, gap, wins, |t, r| t.insert(h, beside.unwrap_or_else(|| t.roomiest(last, r)), r));
        match was {
            Some(w) if fits => {
                let d = &mut self.desks[w];
                let home = (d.id, d.tree.clone());
                d.tree.remove(h);
                if let Some(k) = self.kept.get_mut(&h) {
                    k.home = Some(home);
                }
            }
            Some(_) => {
                if let Some(k) = self.kept.get_mut(&h) {
                    k.least = least;
                }
            }
            None if !fits && !self.go_home(h, gap, wins) => self.let_go(h),
            None => {}
        }
        fits
    }
    /// Back to the screen it has just come from.
    fn go_home(&mut self, h: isize, gap: f32, wins: &[wins::Win]) -> bool {
        let Some((id, tree)) = self.kept.get_mut(&h).and_then(|k| k.home.take()) else { return false };
        let Some(n) = self.desks.iter().position(|d| d.id == id) else { return false };
        if let Some(k) = self.kept.get_mut(&h) {
            k.least = (0.0, 0.0);
            k.again();
        }
        let mut rest = tree.clone();
        rest.remove(h);
        if rest == self.desks[n].tree {
            self.desks[n].tree = tree;
            return true;
        }
        let last = self.last;
        self.with(n, gap, wins, |t, r| t.insert(h, t.roomiest(last, r), r))
    }
    /// Whether windows stand side by side on that screen.
    pub fn on(&self, monitor: isize, wins: &[wins::Win]) -> bool {
        self.desks.iter().any(|d| d.id == monitor && wins.iter().any(|w| !w.minimized && d.tree.has(w.hwnd)))
    }
    /// All windows go back to where they were.
    pub fn end(&mut self) {
        if self.lit != 0 {
            wins::line(self.lit, None);
        }
        for (h, k) in &self.kept {
            if wins::exists(*h) {
                wins::put_back(*h, &k.before);
            }
        }
        // Some answer the first time with their size only.
        if self.kept.iter().any(|(h, k)| k.before.missed(*h)) {
            std::thread::sleep(PATIENCE);
            for (h, k) in self.kept.iter().filter(|(h, k)| k.before.missed(**h)) {
                wins::put_back(*h, &k.before);
            }
        }
        *self = Self::default();
    }
}

impl App {
    /// Look who is there and give everybody their place. It costs little when all of them are where they should be.
    pub fn tile(&mut self) {
        let g = &self.st.cfg.general;
        if !g.tiles || self.run.trial || self.st.setup {
            if !self.tiles.desks.is_empty() {
                self.tiles.end();
            }
            return;
        }
        // Other windows are nobody's business during a game.
        if self.game {
            return;
        }
        let (gap, t, all) = (g.tiles_gap, &mut self.tiles, &self.st.wins);
        let screens = util::monitors();
        // For a moment there is none, while they are switched on.
        if screens.is_empty() {
            return;
        }
        let mut desks: Vec<Desk> = vec![];
        for m in screens {
            let Some((l, top, r, b)) = util::work_area(m.id) else { continue };
            let mut area = rect(l as f32, top as f32, (r - l) as f32, (b - top) as f32);
            let gap = (gap * m.scale).round();
            // The islands have a size of their own, and keep other windows off their place only if that was chosen.
            if let Some(s) = self.screens.iter().find(|s| s.m.id == m.id) {
                let (high, low) = crate::layout::taken(&self.st, m.id);
                area.cut_bottom((area.bottom() - ((m.y + m.h) as f32 - (low * s.scale).round())).max(0.0));
                if high > 0.0 {
                    area.cut_top((m.y as f32 + (high * s.scale).round() - area.y).max(0.0));
                    // The gap is there already.
                    area.y -= gap;
                    area.h += gap;
                }
            }
            let tree = match t.desks.iter().position(|d| d.name == m.name) {
                Some(i) => t.desks.swap_remove(i).tree,
                None => {
                    let tree = t.away.remove(&m.name).unwrap_or_default();
                    for h in tree.ids() {
                        t.desks.iter_mut().for_each(|d| d.tree.remove(h));
                        desks.iter_mut().for_each(|d| d.tree.remove(h));
                    }
                    tree
                }
            };
            desks.push(Desk { id: m.id, name: m.name, whole: rect(m.x as f32, m.y as f32, m.w as f32, m.h as f32), area: area.inset(gap, gap), scale: m.scale, tree });
        }
        // What is left belongs to screens that are gone. Their windows are on others by now, and come back with them.
        for d in std::mem::replace(&mut t.desks, desks) {
            t.away.insert(d.name, d.tree);
        }
        t.free.retain(|h| wins::exists(*h));
        t.kept.retain(|h, _| wins::exists(*h));
        for d in &mut t.desks {
            for h in d.tree.ids() {
                if !t.kept.contains_key(&h) {
                    d.tree.remove(h);
                }
            }
        }

        let held = wins::HELD.load(Relaxed);
        for w in all.iter().filter(|w| !w.minimized && w.hwnd != held) {
            if t.free.contains(&w.hwnd) {
                continue;
            }
            // The list may be older than the last move.
            let at = wins::seen(w.hwnd).and_then(|r| t.desks.iter().position(|d| d.whole.contains(r.cx(), r.cy())));
            let Some(n) = at.or_else(|| t.desks.iter().position(|d| d.id == w.monitor)) else { continue };
            match t.desk_of(w.hwnd) {
                // Somebody else brought it to another screen: Windows, the dock, the program itself.
                Some(was) => {
                    if was != n && t.kept.get(&w.hwnd).is_some_and(|k| k.got.is_some() || k.fills(w.hwnd) && !k.going()) {
                        t.join(n, w.hwnd, None, gap, all);
                    }
                }
                None if wins::tileable(w) => {
                    if !t.kept.contains_key(&w.hwnd) {
                        let Some(before) = wins::spot(w.hwnd) else { continue };
                        t.kept.insert(w.hwnd, Kept::new(before));
                    }
                    t.join(n, w.hwnd, None, gap, all);
                    t.last = w.hwnd;
                }
                None => {}
            }
        }
        let front = wins::foreground();
        let front = if t.desk_of(front).is_some() { front } else { 0 };
        if front != 0 {
            t.last = front;
        }

        let (mut wait, mut there, mut out, mut tight) = (false, false, vec![], vec![]);
        for n in 0..t.desks.len() {
            for (h, to) in t.places(n, gap, all) {
                let Some(k) = t.kept.get_mut(&h) else { continue };
                if !near(&k.want, &to) {
                    k.again();
                }
                k.want = to;
                if h == held || k.fills(h) {
                    // Look again whether it got to the other screen.
                    wait |= k.going();
                    continue;
                }
                let Some(now) = wins::seen(h) else { continue };
                if near(&now, &to) && !wins::maximised(h) || k.got.is_some_and(|g| near(&g, &now)) {
                    there |= k.told.is_some();
                    k.stays(now);
                    k.home = None;
                    continue;
                }
                if k.told.is_some_and(|t| t.elapsed() < PATIENCE) {
                    wait = true;
                } else if k.tries < TRIES {
                    k.tries += 1;
                    k.told = Some(Instant::now());
                    wait = true;
                    if !wins::place(h, to) {
                        out.push(h);
                    }
                } else {
                    there = true;
                    k.stays(now);
                    let over = |now: f32, to: f32, least: f32| if now > to + 2.0 { now } else { least };
                    let least = (over(now.w, to.w, k.least.0), over(now.h, to.h, k.least.1));
                    if least != k.least {
                        // It does not get any smaller. The others make room, if there is any.
                        k.least = least;
                        wait = true;
                        if !t.with(n, gap, all, |t, r| t.fits(r)) {
                            tight.push((n, h));
                        }
                    } else {
                        k.home = None;
                    }
                }
            }
        }
        out.into_iter().for_each(|h| t.let_go(h));
        // Another arrangement may have room for it. If none has, it goes back to where it came from or is left alone.
        for (n, h) in tight {
            t.join(n, h, None, gap, all);
        }

        let lit = if front != 0 && t.kept.len() > 1 && t.kept.contains_key(&front) { front } else { 0 };
        if lit != t.lit {
            if t.lit != 0 {
                wins::line(t.lit, None);
            }
            t.lit = lit;
        }
        if lit != 0 {
            let c = self.st.accent;
            wins::line(lit, Some([c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)));
        }
        if there {
            // The dock may have to show it on another screen.
            self.after(Tick::Windows, 40);
        }
        if wait {
            self.after(Tick::Tiles, PATIENCE.as_millis() as u64 + 10);
        }
    }

    /// A window was moved or sized by hand.
    pub fn tile_dropped(&mut self, h: isize) {
        let (gap, t, all) = (self.st.cfg.general.tiles_gap, &mut self.tiles, &self.st.wins);
        let (Some(n), Some(is)) = (t.desk_of(h), wins::seen(h)) else { return };
        let Some(k) = t.kept.get_mut(&h).filter(|_| !wins::maximised(h)) else { return };
        let was = k.got.unwrap_or(k.want);
        k.again();
        match done(&was, &is) {
            Done::Nothing => {}
            Done::Sized(ways) => {
                for w in ways {
                    t.with(n, gap, all, |t, r| t.pull(h, w, w.edge(&is), r));
                }
            }
            Done::Moved => {
                let (x, y) = util::cursor();
                let (x, y) = (x as f32, y as f32);
                let to = t.desks.iter().position(|d| d.whole.contains(x, y)).unwrap_or(n);
                let under = t.places(to, gap, all).into_iter().find(|(o, r)| *o != h && r.contains(x, y)).map(|x| x.0);
                match under {
                    Some(o) if to == n => t.desks[n].tree.swap(h, o),
                    None if to == n => {}
                    _ => {
                        t.join(to, h, under, gap, all);
                    }
                }
            }
        }
        self.tile();
    }

    pub fn tile_key(&mut self, what: Tile, way: Way) {
        let (gap, t, all) = (self.st.cfg.general.tiles_gap, &mut self.tiles, &self.st.wins);
        let front = wins::foreground();
        let h = if t.desk_of(front).is_some() { front } else { t.last };
        // What is not among them is not moved by accident in place of what is in front.
        if what != Tile::Go && h != front {
            return;
        }
        let Some(n) = t.desk_of(h) else { return };
        let here = t.places(n, gap, all);
        let Some(from) = here.iter().find(|x| x.0 == h).map(|x| x.1) else { return };
        // One that fills the screen has no neighbours, only other screens.
        let fills = t.kept.get(&h).is_some_and(|k| k.fills(h));
        match what {
            Tile::Go => {
                let each: Vec<_> = (0..t.desks.len()).flat_map(|n| t.places(n, gap, all)).collect();
                if let Some(o) = next(&from, way, &each) {
                    wins::activate(o);
                }
                return;
            }
            Tile::Move => {
                if let Some(o) = next(&from, way, &here).filter(|_| !fills) {
                    t.desks[n].tree.swap(h, o);
                } else {
                    let screens: Vec<_> = t.desks.iter().enumerate().filter(|(i, _)| *i != n).map(|(i, d)| (i as isize, d.area)).collect();
                    let Some(to) = next(&t.desks[n].area, way, &screens).map(|i| i as usize) else { return };
                    let beside = next(&from, way, &t.places(to, gap, all));
                    if t.join(to, h, beside, gap, all) && fills {
                        let d = t.desks[to].whole;
                        if let Some(l) = wins::landing(h, d.cx() as i32, d.cy() as i32) {
                            wins::move_to(h, &l);
                        }
                        if let Some(k) = t.kept.get_mut(&h) {
                            k.told = Some(Instant::now());
                        }
                    }
                }
            }
            Tile::Size if fills => return,
            Tile::Size => {
                let a = t.desks[n].area;
                let (far, near, step) = match way {
                    Way::Left | Way::Right => (Way::Right, Way::Left, a.w * 0.04),
                    Way::Up | Way::Down => (Way::Down, Way::Up, a.h * 0.04),
                };
                // Right and down make it larger, left and up smaller, whichever edge can be moved.
                let step = if way == far { step } else { -step };
                t.with(n, gap, all, |t, r| t.pull(h, far, far.edge(&from) + step, r) || t.pull(h, near, near.edge(&from) - step, r));
            }
        }
        self.tile();
    }
    /// Take the window in front out of the others, or back in.
    pub fn tile_float(&mut self) {
        let h = wins::foreground();
        if !self.tiles.free.remove(&h) && self.tiles.desk_of(h).is_some() {
            self.tiles.let_go(h);
        }
        self.tile();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_can_be_seen_sends_the_islands_down() {
        let win = |hwnd, minimized| wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 0, minimized, monitor: 1 };
        let room = rect(0.0, 0.0, 1900.0, 1000.0);
        let mut t = Tiles { desks: vec![Desk { id: 1, name: "a".into(), whole: room, area: room, scale: 1.0, tree: Tree::default() }], ..Default::default() };
        assert!(!t.on(1, &[win(5, false)]), "one that is left alone");
        t.join(0, 5, None, 10.0, &[win(5, false)]);
        assert!(t.on(1, &[win(5, false)]) && !t.on(2, &[win(5, false)]));
        assert!(!t.on(1, &[win(5, true)]) && !t.on(1, &[]));
    }
    #[test]
    fn one_without_room_on_the_other_screen_comes_back() {
        let win = |hwnd| wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 0, minimized: false, monitor: 1 };
        let desk = |id, w| Desk { id, name: id.to_string(), whole: rect(0.0, 0.0, w, 1000.0), area: rect(0.0, 0.0, w, 1000.0), scale: 1.0, tree: Tree::default() };
        let all = [win(5), win(6), win(7)];
        let mut t = Tiles { desks: vec![desk(1, 1900.0), desk(2, 1000.0)], ..Default::default() };
        for w in &all {
            t.kept.insert(w.hwnd, Kept::new(Default::default()));
            assert!(t.join(0, w.hwnd, None, 10.0, &all));
        }
        let before = t.desks[0].tree.clone();
        assert!(t.join(1, 6, None, 10.0, &all) && !t.desks[0].tree.has(6));
        // It turns out to be wider than that screen.
        t.kept.get_mut(&6).unwrap().least = (1200.0, 100.0);
        assert!(!t.join(1, 6, None, 10.0, &all));
        assert!(t.desks[0].tree == before && t.desks[1].tree == Tree::default() && t.free.is_empty());
        // A screen with no room at all: it does not even leave.
        t.desks[1].area = rect(0.0, 0.0, 100.0, 100.0);
        assert!(!t.join(1, 6, None, 10.0, &all));
        assert!(t.desks[0].tree == before && t.free.is_empty());
    }
}

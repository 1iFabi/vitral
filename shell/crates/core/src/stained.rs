//! The other window switcher: the screen breaks into panes of stained glass, one for every open window.
//! Lengths in screen heights, from the middle of the screen; `wide` is how many of them the screen is wide.

/// More would be too small to tell apart; the others are on a page of their own.
pub const MOST: usize = 10;
/// With those that are on their way out.
pub const ROOM: usize = 16;

/// Where a pane grows from, and how much stronger than its neighbours it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}
/// What is left of the screen for one pane.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub area: f32,
    pub cx: f32,
    pub cy: f32,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

pub fn cell(seeds: &[Seed], i: usize, wide: f32) -> Cell {
    let (a, h) = (seeds[i], wide / 2.0);
    let mut p = vec![(-h, -0.5f32), (h, -0.5), (h, 0.5), (-h, 0.5)];
    for (j, b) in seeds.iter().enumerate() {
        if j == i || p.is_empty() {
            continue;
        }
        let (u, v) = (2.0 * (b.x - a.x), 2.0 * (b.y - a.y));
        let c = b.x * b.x + b.y * b.y - b.w - a.x * a.x - a.y * a.y + a.w;
        let mut o = Vec::with_capacity(p.len() + 1);
        for k in 0..p.len() {
            let (s, e) = (p[k], p[(k + 1) % p.len()]);
            let (ds, de) = (u * s.0 + v * s.1 - c, u * e.0 + v * e.1 - c);
            if ds <= 0.0 {
                o.push(s);
            }
            if ds * de < 0.0 {
                let t = ds / (ds - de);
                o.push((s.0 + (e.0 - s.0) * t, s.1 + (e.1 - s.1) * t));
            }
        }
        p = o;
    }
    let mut r = Cell { left: 9.0, top: 9.0, right: -9.0, bottom: -9.0, ..Default::default() };
    for k in 0..p.len() {
        let (s, e) = (p[k], p[(k + 1) % p.len()]);
        let z = s.0 * e.1 - e.0 * s.1;
        r.area += z / 2.0;
        r.cx += (s.0 + e.0) * z / 6.0;
        r.cy += (s.1 + e.1) * z / 6.0;
        (r.left, r.right) = (r.left.min(s.0), r.right.max(s.0));
        (r.top, r.bottom) = (r.top.min(s.1), r.bottom.max(s.1));
    }
    if r.area < 1e-5 {
        return Cell { cx: a.x, cy: a.y, left: a.x, right: a.x, top: a.y, bottom: a.y, area: 0.0 };
    }
    (r.cx, r.cy) = (r.cx / r.area, r.cy / r.area);
    r
}

/// The size of the largest picture that fits into a pane, standing on its middle. `long`: how many times as wide as high.
pub fn inside(seeds: &[Seed], i: usize, wide: f32, at: &Cell, long: f32) -> (f32, f32) {
    let a = seeds[i];
    let mut h = ((wide / 2.0 - at.cx.abs()) / long).min(0.5 - at.cy.abs());
    for b in seeds.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| b) {
        let (u, v) = (2.0 * (b.x - a.x), 2.0 * (b.y - a.y));
        let c = b.x * b.x + b.y * b.y - b.w - a.x * a.x - a.y * a.y + a.w;
        h = h.min((c - u * at.cx - v * at.cy) / (u.abs() * long + v.abs()).max(1e-6));
    }
    let h = 2.0 * h.max(0.0);
    (h * long, h)
}

fn chance(n: usize) -> f32 {
    let v = (n as f32 * 127.1).sin() * 43_758.547;
    v - v.floor()
}
/// Of the whole screen, for the one that is chosen.
pub fn share(n: usize) -> f32 {
    match n {
        0..=5 => 0.42,
        6..=7 => 0.38,
        _ => 0.35,
    }
}
/// The first in the middle and the others around it, each as large as it is meant to be.
pub fn solve(n: usize, chosen: usize, wide: f32) -> Vec<Seed> {
    let mut s: Vec<Seed> = (0..n)
        .map(|i| {
            if i == 0 {
                return Seed { x: 0.02, y: 0.01, w: 0.0 };
            }
            let a = -2.5 + (i - 1) as f32 / (n - 1) as f32 * std::f32::consts::TAU + (chance(i + 3) - 0.5) * 0.25;
            Seed { x: a.cos() * 0.35 * wide * (1.0 + 0.12 * (chance(i + 9) - 0.5)), y: a.sin() * 0.34, w: 0.0 }
        })
        .collect();
    if n < 2 {
        return s;
    }
    let big = share(n);
    for step in 0..260 {
        let cells: Vec<Cell> = (0..n).map(|i| cell(&s, i, wide)).collect();
        let g = if step < 200 { 0.12 } else { 0.03 };
        for (i, (s, c)) in s.iter_mut().zip(&cells).enumerate() {
            let want = wide * if i == chosen { big } else { (1.0 - big) / (n - 1) as f32 };
            s.w += (want - c.area) * 0.1;
            if c.area > 0.0 {
                s.x += (c.cx - s.x) * g;
                s.y += (c.cy - s.y) * g;
            }
        }
        let mean = s.iter().map(|s| s.w).sum::<f32>() / n as f32;
        s.iter_mut().for_each(|s| s.w -= mean);
    }
    s
}

#[derive(Clone, Debug)]
pub struct Pane {
    /// The window.
    pub key: isize,
    pub at: Seed,
    speed: Seed,
    to: Seed,
    /// Seconds until it turns over, and how far it has.
    wait: f32,
    turn: f32,
    /// How much it is the chosen one.
    pub lit: f32,
    /// How much the pointer is on it.
    pub near: f32,
    pub leaving: bool,
}
impl Pane {
    /// 0: still a piece of the screen; 1: its window.
    pub fn over(&self) -> f32 {
        ease(self.turn)
    }
}

pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Seconds: a pane turns over, and the chosen one takes the whole screen.
const TURN: f32 = 0.156;
const GROW: f32 = 0.144;

pub struct Stained {
    pub panes: Vec<Pane>,
    pub chosen: isize,
    wide: f32,
    /// How much there is of the lead, and how far the chosen one has grown over all.
    lead: f32,
    grown: f32,
    going: bool,
    pub age: f32,
}
impl Stained {
    pub fn new(wide: f32) -> Stained {
        Stained { panes: vec![], chosen: 0, wide, lead: 0.0, grown: 0.0, going: false, age: 0.0 }
    }
    /// These windows, the one in front first. What is no longer among them shrinks away.
    pub fn show(&mut self, keys: &[isize], chosen: usize) {
        let keys = &keys[..keys.len().min(MOST)];
        if self.going || keys.is_empty() {
            return;
        }
        let first = self.panes.is_empty();
        let to = solve(keys.len(), chosen, self.wide);
        self.chosen = keys[chosen.min(keys.len() - 1)];
        for p in &mut self.panes {
            p.leaving = !keys.contains(&p.key);
            if p.leaving {
                p.to.w = p.at.w - 1.2;
            }
        }
        let start = if first { solve(keys.len(), 0, self.wide) } else { vec![] };
        for (i, (key, to)) in keys.iter().zip(to).enumerate() {
            if let Some(p) = self.panes.iter_mut().find(|p| p.key == *key) {
                p.to = to;
                continue;
            }
            let at = start.get(i).copied().unwrap_or(Seed { w: to.w - 0.5, ..to });
            let (wait, turn) = if first { (0.022 + 0.0094 * i as f32, 0.0) } else { (0.0, 1.0) };
            self.panes.push(Pane { key: *key, at, speed: Seed::default(), to, wait, turn, lit: 0.0, near: 0.0, leaving: false });
        }
        // Those furthest on their way out make room.
        while self.panes.len() > ROOM {
            let Some(i) = self.panes.iter().position(|p| p.leaving) else { break };
            self.panes.remove(i);
        }
    }
    /// This one it is: it grows until it is all there is.
    pub fn take(&mut self, key: isize) {
        if self.panes.iter().any(|p| p.key == key) {
            self.chosen = key;
        }
        self.going = true;
    }
    pub fn going(&self) -> bool {
        self.going
    }
    pub fn over(&self) -> bool {
        self.grown >= 1.0
    }
    pub fn grown(&self) -> f32 {
        ease(self.grown)
    }
    /// Near the end the lead melts, and with it goes everything but the window itself.
    pub fn there(&self) -> f32 {
        ((1.0 - self.grown) / 0.34).min(1.0)
    }
    pub fn lead(&self) -> f32 {
        self.lead * self.there()
    }
    pub fn step(&mut self, time: f32, near: Option<isize>) {
        // Large steps would throw the springs off.
        let n = (time / 0.006).ceil().max(1.0);
        for _ in 0..n as usize {
            self.small(time / n, near);
        }
    }
    fn small(&mut self, d: f32, near: Option<isize>) {
        self.age += d;
        self.lead = (self.lead + d / 0.056).min(1.0);
        if self.going {
            self.grown = (self.grown + d / GROW).min(1.0);
        }
        for p in &mut self.panes {
            for (at, v, to) in [(&mut p.at.x, &mut p.speed.x, p.to.x), (&mut p.at.y, &mut p.speed.y, p.to.y), (&mut p.at.w, &mut p.speed.w, p.to.w)] {
                *v += ((to - *at) * 642.0 - *v * 40.3) * d;
                *at += *v * d;
            }
            p.wait -= d;
            // Whoever has decided does not wait for the show.
            let hurry = self.going && p.key == self.chosen;
            if p.wait <= 0.0 || hurry {
                p.turn = (p.turn + d / TURN * if hurry { 2.6 } else { 1.0 }).min(1.0);
            }
            let soft = |v: &mut f32, on: bool| *v += (on as u8 as f32 - *v) * (1.0 - (-26.0 * d).exp());
            soft(&mut p.lit, p.key == self.chosen);
            soft(&mut p.near, near == Some(p.key));
        }
        let (seeds, wide) = (self.seeds(), self.wide);
        let mut i = 0;
        self.panes.retain(|p| {
            i += 1;
            !p.leaving || cell(&seeds, i - 1, wide).area > 0.0
        });
    }
    /// As they are now, for the picture.
    pub fn seeds(&self) -> Vec<Seed> {
        let push = (self.wide * self.wide + 1.0) * self.grown().powf(2.4);
        self.panes.iter().map(|p| Seed { w: p.at.w + if self.going && p.key == self.chosen { push } else { 0.0 }, ..p.at }).collect()
    }
    /// Whose pane this point is on.
    pub fn at(&self, x: f32, y: f32) -> Option<isize> {
        let far = |s: &Seed| (x - s.x).powi(2) + (y - s.y).powi(2) - s.w;
        let seeds = self.seeds();
        let i = (0..seeds.len()).min_by(|a, b| far(&seeds[*a]).total_cmp(&far(&seeds[*b])))?;
        Some(&self.panes[i]).filter(|p| !p.leaving).map(|p| p.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREENS: [f32; 4] = [16.0 / 9.0, 21.0 / 9.0, 1.25, 9.0 / 16.0];

    fn areas(s: &[Seed], wide: f32) -> Vec<f32> {
        (0..s.len()).map(|i| cell(s, i, wide).area / wide).collect()
    }
    #[test]
    fn a_picture_inside_stays_inside() {
        for n in 1..=MOST {
            let s = solve(n, 1 % n, 1.78);
            for i in 0..n {
                let c = cell(&s, i, 1.78);
                for long in [0.5, 1.78, 3.0] {
                    let (w, h) = inside(&s, i, 1.78, &c, long);
                    assert!(h > 0.02 && (w / h - long).abs() < 1e-3);
                    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let p = (c.cx + x * w * 0.499, c.cy + y * h * 0.499);
                        let far = |s: &Seed| (p.0 - s.x).powi(2) + (p.1 - s.y).powi(2) - s.w;
                        assert!(p.0.abs() <= 0.89 && p.1.abs() <= 0.5 && s.iter().all(|o| far(&s[i]) <= far(o) + 1e-3));
                    }
                }
            }
        }
    }
    #[test]
    fn every_window_has_its_share() {
        for wide in SCREENS {
            for n in 1..=MOST {
                for chosen in 0..n {
                    let a = areas(&solve(n, chosen, wide), wide);
                    assert!((a.iter().sum::<f32>() - 1.0).abs() < 0.001, "{n} {chosen} on {wide}: {a:?}");
                    if n > 1 {
                        assert!((a[chosen] - share(n)).abs() < 0.04, "{n} {chosen} on {wide}: {a:?}");
                        let small = (1.0 - share(n)) / (n - 1) as f32;
                        assert!(a.iter().all(|a| *a > small * 0.6), "{n} {chosen} on {wide}: {a:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn the_chosen_one_ends_up_alone() {
        for wide in SCREENS {
            for n in 1..=MOST {
                for time in [0.0, 0.3, 2.0] {
                    let keys: Vec<isize> = (1..=n as isize).collect();
                    let mut s = Stained::new(wide);
                    s.show(&keys, 1 % n);
                    s.step(time, None);
                    let to = s.at(wide * 0.45, -0.45).unwrap();
                    s.take(to);
                    s.step(1.0, None);
                    assert!(s.over() && s.lead() == 0.0);
                    let i = s.panes.iter().position(|p| p.key == to).unwrap();
                    assert!(cell(&s.seeds(), i, wide).area / wide > 0.999, "{n} on {wide}");
                    assert_eq!(s.panes[i].over(), 1.0);
                }
            }
        }
    }
    #[test]
    fn a_closed_window_leaves_room_without_a_jump() {
        let mut s = Stained::new(16.0 / 9.0);
        s.show(&[1, 2, 3, 4, 5], 1);
        s.step(2.0, None);
        s.show(&[1, 3, 4, 5], 1);
        assert_eq!(s.chosen, 3);
        let mut was = areas(&s.seeds(), 16.0 / 9.0);
        while s.panes.len() == 5 {
            s.step(1.0 / 156.0, None);
            let now = areas(&s.seeds(), 16.0 / 9.0);
            if now.len() == 5 {
                assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() < 0.13), "{was:?} {now:?}");
                was = now;
            }
            assert!(s.age < 4.0, "it never goes");
        }
        assert!(was[1] < 0.05, "{was:?}");
        s.show(&[1, 2, 3, 4, 5], 0);
        s.step(2.0, None);
        assert!((areas(&s.seeds(), 16.0 / 9.0)[0] - 0.42).abs() < 0.04);
        // Another page: none of them stays.
        s.show(&[11, 12, 13], 0);
        s.step(3.0, None);
        assert_eq!(s.panes.iter().map(|p| p.key).collect::<Vec<_>>(), [11, 12, 13]);
    }
}

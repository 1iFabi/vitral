//! The fan of wallpapers: where each pane is, how it turns, and how the pictures run into it. Everything is
//! measured on a screen 720 high, from a hub at the middle of an edge; angles are zero straight away from it.
//!
//! The shape (spans that shrink by a constant, how light falls off, the limit) comes from Mandara
//! (https://github.com/theHamdiz/mandara, crates/mandara-ui/src/wallpaper/fan.rs), (C) 2026 Ahmad Hamdi and
//! contributors, GPL-3.0-or-later. That the middle one is wider and brighter, and all that moves, is Vitral's.
use std::f32::consts::PI;

const RAD: f32 = PI / 180.0;
const HALF: f32 = 20.0 * RAD;
const SIDE: f32 = 21.0 * RAD;
const DECAY: f32 = 0.88;
const LIMIT: f32 = 106.0 * RAD;
/// How far from the edge of the screen the hub is.
pub const HUB: f32 = 4.0;
/// How many panes there can be to either side of the middle one.
const REACH: i64 = 6;
/// With fewer than this, the fan has two ends; with more it goes round.
pub const ROUND: usize = 13;
/// One pane starts this much after the one before, and the picture takes this long to fill it.
const WAVE: f32 = 0.055;
const RUN: f32 = 0.42;
const OPEN: f32 = 0.14 + RUN + 5.0 * WAVE;
const FOLD: f32 = 0.2;
/// Every pane's light reaches this far.
pub const FAR: f32 = 1750.0;

fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn slot(n: i64) -> (f32, f32) {
    if n == 0 {
        return (-HALF, HALF);
    }
    let edge = |n: i64| HALF + SIDE * (1.0 - DECAY.powi(n as i32)) / (1.0 - DECAY);
    let (lo, hi) = (edge(n.abs() - 1), edge(n.abs()));
    if n > 0 {
        (lo, hi)
    } else {
        (-hi, -lo)
    }
}
/// Where the pane is that is this many places from the middle.
fn span(rel: f32) -> (f32, f32) {
    let (n, t) = (rel.floor(), rel - rel.floor());
    let (a, b) = (slot(n as i64), slot(n as i64 + 1));
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
/// How much light it gets: the one in the middle all of it, so that nobody has to ask which one it is.
fn light(d: f32) -> f32 {
    if d <= 1.0 {
        1.0 - 0.36 * (d * 1.25).min(1.0)
    } else {
        (0.64 - 0.05 * (d - 1.0)).max(0.46)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Open,
    /// The picture of the middle runs into all others.
    Flood,
    /// Back into the hub, and nothing has changed.
    Fold,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    /// Its place in the row, which may go round many times.
    pub at: i64,
    pub from: f32,
    pub to: f32,
    pub light: f32,
    /// How far its picture has come, 0 to 1.
    pub front: f32,
}

pub struct Fan {
    pub count: usize,
    /// The place that is in the middle now, and the one that will be.
    pub pos: f32,
    pub to: i64,
    speed: f32,
    pub held: bool,
    pub phase: Phase,
    pub t: f32,
    /// How far it was open when it was folded.
    was: f32,
    chosen: bool,
    calm: bool,
}

impl Fan {
    /// `calm`: without the way there.
    pub fn new(count: usize, calm: bool) -> Fan {
        Fan { count, pos: 0.0, to: 0, speed: 0.0, held: false, phase: Phase::Open, t: 0.0, was: 0.0, chosen: false, calm }
    }
    /// What is at a place of the row.
    pub fn item(&self, at: i64) -> Option<usize> {
        let n = self.count as i64;
        match () {
            _ if n >= ROUND as i64 => Some(at.rem_euclid(n) as usize),
            _ => (0..n).contains(&at).then_some(at as usize),
        }
    }
    pub fn middle(&self) -> usize {
        self.item(self.to).unwrap_or(0)
    }
    /// Can it still be turned?
    pub fn free(&self) -> bool {
        self.phase == Phase::Open && !self.chosen
    }
    fn within(&self, at: i64) -> i64 {
        if self.count >= ROUND {
            at
        } else {
            at.clamp(0, (self.count as i64 - 1).max(0))
        }
    }
    pub fn turn(&mut self, to: i64) {
        if self.free() {
            self.to = self.within(to);
        }
    }
    /// Other pictures, this one of them in the middle.
    pub fn refill(&mut self, count: usize, middle: usize) {
        let off = self.pos - self.to as f32;
        self.count = count;
        self.to = middle as i64;
        self.pos = self.to as f32 + off;
        self.speed += 6.0;
    }
    /// Take the one in the middle, as soon as it is there.
    pub fn choose(&mut self) {
        self.chosen |= self.phase == Phase::Open;
    }
    pub fn fold(&mut self) {
        if self.phase == Phase::Open {
            (self.was, self.t, self.phase) = (self.t, 0.0, Phase::Fold);
        }
    }
    /// The pointer has taken it this many places from where it was.
    pub fn drag(&mut self, pos: f32) {
        if !self.free() {
            return;
        }
        let most = if self.count >= ROUND { f32::MAX } else { self.count as f32 - 0.7 };
        let pos = if self.count >= ROUND { pos } else { pos.clamp(-0.3, most) };
        self.held = true;
        self.speed = (pos - self.pos) * 25.0;
        self.pos = pos;
        self.to = self.within(pos.round() as i64);
    }
    /// How many places apart two directions are.
    pub fn places(a: f32, b: f32) -> f32 {
        (a - b) / (25.0 * RAD)
    }

    pub fn step(&mut self, time: f32) {
        let mut left = time.min(0.05);
        while left > 0.0 {
            let h = left.min(1.0 / 240.0);
            left -= h;
            self.t += h * if self.calm { 6.0 } else { 1.0 };
            if !self.held {
                self.speed += (300.0 * (self.to as f32 - self.pos) - 30.0 * self.speed) * h;
                self.pos += self.speed * h;
            }
            if self.chosen && self.phase == Phase::Open && self.t > OPEN - 0.25 && (self.pos - self.to as f32).abs() < 0.03 {
                (self.phase, self.t) = (Phase::Flood, 0.0);
            }
        }
    }
    /// Nothing moves until somebody does something.
    pub fn still(&self) -> bool {
        self.free() && !self.held && self.t > OPEN + 0.1 && (self.pos - self.to as f32).abs() < 0.0005 && self.speed.abs() < 0.002
    }
    /// The last movement has come to its end.
    pub fn over(&self) -> bool {
        match self.phase {
            Phase::Open => false,
            Phase::Flood => self.t > RUN + 5.0 * WAVE + 0.1,
            Phase::Fold => self.t > FOLD + 5.0 * WAVE * 0.5,
        }
    }
    fn front(&self, d: f32) -> f32 {
        let run = |x: f32| match x {
            x if x <= 0.0 => 0.0,
            x if x >= 1.0 => 1.0,
            x => 0.04 + 0.96 * x * x * (1.6 - 0.6 * x),
        };
        let open = |t: f32| run((t - 0.14 - WAVE * d) / RUN);
        match self.phase {
            Phase::Open => open(self.t),
            Phase::Flood => run((self.t - 0.02 - WAVE * d) / RUN),
            // The last to come are the first to go.
            Phase::Fold => open(self.was) * (1.0 - soft((self.t - WAVE * 0.5 * (5.0 - d).max(0.0)) / FOLD)),
        }
    }
    /// The panes that show, the one in the middle first.
    pub fn panes(&self) -> Vec<Pane> {
        let c = self.pos.round() as i64;
        let near = std::iter::once(0).chain((1..=REACH).flat_map(|j| [j, -j]));
        near.filter_map(|j| {
            let at = c + j;
            self.item(at)?;
            let rel = at as f32 - self.pos;
            let (from, to) = span(rel);
            if from > LIMIT || to < -LIMIT {
                return None;
            }
            let mut l = light(rel.abs());
            if self.phase == Phase::Open {
                l = 1.0 - (1.0 - l) * soft((self.t - 0.2) / 0.4);
            }
            Some(Pane { at, from, to, light: l, front: self.front(rel.abs()) })
        })
        .collect()
    }
    /// How far the lines of light have run.
    pub fn lines(&self) -> f32 {
        match self.phase {
            Phase::Open => (self.t / 0.2).min(1.0),
            Phase::Flood => 1.0,
            Phase::Fold => (self.was / 0.2).min(1.0) * (1.0 - soft((self.t - 0.12) / 0.2)),
        }
    }
    /// How far they have melted away.
    pub fn melt(&self) -> f32 {
        if self.phase == Phase::Flood {
            soft((self.t - 0.25) / 0.4)
        } else {
            0.0
        }
    }
    /// How much there is of the hub and the name.
    pub fn there(&self) -> f32 {
        match self.phase {
            Phase::Open => soft(self.t / 0.25),
            Phase::Flood => 1.0 - soft((self.t - 0.05) / 0.25),
            Phase::Fold => soft(self.was / 0.25) * (1.0 - soft(self.t / 0.2)),
        }
    }
    /// The petals of the hub: what each stands for, and its angle.
    pub fn petals(&self) -> Vec<(usize, f32, f32)> {
        let c = self.pos.round() as i64;
        (c - REACH..=c + REACH).filter_map(|at| self.item(at).map(|i| (i, at as f32 - self.pos))).filter(|p| p.1.abs() <= 6.2).map(|(i, d)| (i, d * 28.0 * RAD, light(d.abs()))).collect()
    }
    /// The place of the row that is in this direction.
    pub fn ray(&self, angle: f32) -> Option<i64> {
        self.panes().into_iter().find(|p| angle > p.from && angle < p.to).map(|p| p.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(f: &mut Fan, s: f32) {
        (0..(s * 120.0) as i32).for_each(|_| f.step(1.0 / 120.0));
    }
    #[test]
    fn panes_touch_and_the_middle_one_is_in_the_middle() {
        let mut f = Fan::new(24, false);
        run(&mut f, 1.2);
        for turn in [0.0, 0.3, 0.77] {
            f.pos = turn;
            let mut p = f.panes();
            p.sort_by(|a, b| a.from.total_cmp(&b.from));
            assert!(p.windows(2).all(|w| (w[0].to - w[1].from).abs() < 1e-4), "{turn}");
            assert!(p[0].from < -PI / 2.0 && p.last().unwrap().to > PI / 2.0, "the whole screen: {turn}");
        }
        f.pos = 0.0;
        let p = f.panes();
        assert!((p[0].from + p[0].to).abs() < 1e-6 && p[1..].iter().all(|q| q.light < 0.7 * p[0].light));
        assert_eq!(f.ray(0.0), Some(0));
        assert_eq!(f.ray(0.6), Some(1));
    }
    #[test]
    fn it_opens_and_rests() {
        let mut f = Fan::new(24, false);
        assert!(f.panes().iter().all(|p| p.front == 0.0) && !f.still());
        run(&mut f, 1.2);
        assert!(f.panes().iter().all(|p| p.front == 1.0) && f.still());
        f.turn(-3);
        assert!(!f.still());
        run(&mut f, 1.0);
        assert!(f.still() && f.middle() == 21);
    }
    #[test]
    fn what_was_chosen_is_waited_for() {
        let mut f = Fan::new(24, false);
        f.turn(4);
        f.choose();
        f.turn(9);
        run(&mut f, 0.3);
        assert_eq!((f.phase, f.to), (Phase::Open, 4), "it is still on its way");
        run(&mut f, 2.0);
        assert!(f.phase == Phase::Flood && f.over() && f.melt() == 1.0 && f.middle() == 4);
    }
    #[test]
    fn it_folds_from_where_it_is() {
        let mut f = Fan::new(24, false);
        run(&mut f, 0.4);
        let before: Vec<f32> = f.panes().iter().map(|p| p.front).collect();
        f.fold();
        assert!(f.panes().iter().zip(&before).all(|(p, b)| (p.front - b).abs() < 1e-6));
        run(&mut f, 0.5);
        assert!(f.over() && f.panes().iter().all(|p| p.front == 0.0) && f.there() == 0.0);
    }
    #[test]
    fn a_few_have_two_ends() {
        let mut f = Fan::new(3, false);
        f.turn(9);
        assert_eq!(f.to, 2);
        f.drag(-5.0);
        assert!(f.pos == -0.3 && f.to == 0);
        assert_eq!(f.item(-1), None);
        f.held = false;
        f.refill(24, 7);
        assert_eq!(f.middle(), 7);
        assert_eq!(Fan::new(0, false).panes(), vec![]);
    }
}

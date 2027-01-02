//! Windows side by side: who stands next to whom on a screen, and how much room each one gets.
//! What a tiling window manager has to know about windows was learned from GlazeWM, see `THIRD-PARTY.md`.
use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Up,
    Right,
    Down,
}
impl Way {
    fn row(self) -> bool {
        matches!(self, Way::Left | Way::Right)
    }
    fn on(self) -> bool {
        matches!(self, Way::Right | Way::Down)
    }
    pub fn back(self) -> Way {
        match self {
            Way::Left => Way::Right,
            Way::Up => Way::Down,
            Way::Right => Way::Left,
            Way::Down => Way::Up,
        }
    }
    /// Where that edge of a tile is.
    pub fn edge(self, r: &Rect) -> f32 {
        match self {
            Way::Left => r.x,
            Way::Up => r.y,
            Way::Right => r.right(),
            Way::Down => r.bottom(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Leaf(isize),
    /// Two parts, beside each other or one above the other, and the share of the first.
    Split { row: bool, share: f32, two: Box<[Node; 2]> },
}

/// What the places are worked out from.
#[derive(Clone, Copy)]
pub struct Room<'a> {
    pub area: Rect,
    pub gap: f32,
    /// A window that is minimised or on another desktop keeps its place, and takes none meanwhile.
    pub shown: &'a dyn Fn(isize) -> bool,
    /// The least a window can be made.
    pub least: &'a dyn Fn(isize) -> (f32, f32),
}

/// The windows of one screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree(Option<Node>);

impl Node {
    fn ids(&self, out: &mut Vec<isize>) {
        match self {
            Node::Leaf(h) => out.push(*h),
            Node::Split { two, .. } => two.iter().for_each(|n| n.ids(out)),
        }
    }
    /// The least it can be made; nothing if no window of it is shown.
    fn need(&self, room: &Room) -> Option<(f32, f32)> {
        match self {
            Node::Leaf(h) => (room.shown)(*h).then(|| (room.least)(*h)),
            Node::Split { row, two, .. } => match (two[0].need(room), two[1].need(room)) {
                (Some(a), Some(b)) if *row => Some((a.0 + room.gap + b.0, a.1.max(b.1))),
                (Some(a), Some(b)) => Some((a.0.max(b.0), a.1 + room.gap + b.1)),
                (a, b) => a.or(b),
            },
        }
    }
    /// How a split divides `r`, or nothing if only one part, or none, is there to be seen.
    fn halves(row: bool, share: f32, two: &[Node; 2], r: Rect, room: &Room) -> Option<[Rect; 2]> {
        let (a, b) = (two[0].need(room)?, two[1].need(room)?);
        let (long, a, b) = if row { (r.w, a.0, b.0) } else { (r.h, a.1, b.1) };
        let long = (long - room.gap).max(0.0);
        let mut first = long * share;
        // Who cannot be that small gets more, as long as there is enough for both.
        if a + b <= long {
            first = first.clamp(a, long - b);
        }
        // Whole pixels, so that windows end up exactly where they are told to.
        let first = first.round();
        let (from, rest) = (first + room.gap, long - first);
        Some(if row { [rect(r.x, r.y, first, r.h), rect(r.x + from, r.y, rest, r.h)] } else { [rect(r.x, r.y, r.w, first), rect(r.x, r.y + from, r.w, rest)] })
    }
    fn place(&self, r: Rect, room: &Room, out: &mut Vec<(isize, Rect)>) {
        match self {
            Node::Leaf(h) => {
                if (room.shown)(*h) {
                    out.push((*h, r));
                }
            }
            Node::Split { row, share, two } => {
                // A part with nothing to show leaves all of it to the other.
                let [a, b] = Node::halves(*row, *share, two, r, room).unwrap_or([r, r]);
                two[0].place(a, room, out);
                two[1].place(b, room, out);
            }
        }
    }
    fn each(&mut self, f: &mut dyn FnMut(&mut isize)) {
        match self {
            Node::Leaf(h) => f(h),
            Node::Split { two, .. } => two.iter_mut().for_each(|n| n.each(f)),
        }
    }
    fn without(self, h: isize) -> Option<Node> {
        match self {
            Node::Leaf(x) => (x != h).then_some(Node::Leaf(x)),
            Node::Split { row, share, two } => {
                let [a, b] = *two;
                match (a.without(h), b.without(h)) {
                    (Some(a), Some(b)) => Some(Node::Split { row, share, two: Box::new([a, b]) }),
                    (a, b) => a.or(b),
                }
            }
        }
    }
    fn split(&mut self, at: isize, h: isize, row: bool) -> bool {
        match self {
            Node::Leaf(x) if *x == at => {
                *self = Node::Split { row, share: 0.5, two: Box::new([Node::Leaf(at), Node::Leaf(h)]) };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { two, .. } => two.iter_mut().any(|n| n.split(at, h, row)),
        }
    }
    fn has(&self, h: isize) -> bool {
        match self {
            Node::Leaf(x) => *x == h,
            Node::Split { two, .. } => two.iter().any(|n| n.has(h)),
        }
    }
    fn pull(&mut self, h: isize, way: Way, to: f32, r: Rect, room: &Room) -> bool {
        let Node::Split { row, share, two } = self else { return false };
        let halves = Node::halves(*row, *share, two, r, room);
        let i = usize::from(two[1].has(h));
        if two[i].pull(h, way, to, halves.map_or(r, |x| x[i]), room) {
            return true;
        }
        // Only the edge the two parts share can be moved here.
        if halves.is_none() || *row != way.row() || way.on() != (i == 0) {
            return false;
        }
        let (start, long) = if *row { (r.x, r.w - room.gap) } else { (r.y, r.h - room.gap) };
        let first = to - start - if i == 0 { 0.0 } else { room.gap };
        *share = (first / long.max(1.0)).clamp(0.05, 0.95);
        true
    }
}

impl Tree {
    pub fn ids(&self) -> Vec<isize> {
        let mut v = vec![];
        if let Some(n) = &self.0 {
            n.ids(&mut v);
        }
        v
    }
    pub fn has(&self, h: isize) -> bool {
        self.0.as_ref().is_some_and(|n| n.has(h))
    }
    pub fn place(&self, room: &Room) -> Vec<(isize, Rect)> {
        let mut v = vec![];
        if let Some(n) = &self.0 {
            n.place(room.area, room, &mut v);
        }
        v
    }
    /// Is there enough room for every window that is shown?
    pub fn fits(&self, room: &Room) -> bool {
        self.0.as_ref().and_then(|n| n.need(room)).is_none_or(|(w, h)| w <= room.area.w && h <= room.area.h)
    }
    /// Who gives half of its room to a new window: the largest, and of equals the one in use.
    pub fn roomiest(&self, used: isize, room: &Room) -> isize {
        let all = self.place(room);
        let size = |r: &Rect| r.w * r.h;
        let most = all.iter().map(|x| size(&x.1)).fold(0.0, f32::max);
        // Equals differ by a pixel or two.
        let mut big = all.iter().filter(|x| size(&x.1) > most * 0.98).map(|x| x.0);
        big.clone().find(|h| *h == used).or(big.next()).unwrap_or(0)
    }
    /// Give a new window half the room of `beside`, or of the largest one if that is too small. `false` if there is no
    /// room for it anywhere.
    pub fn insert(&mut self, h: isize, beside: isize, room: &Room) -> bool {
        let Some(root) = &self.0 else {
            self.0 = Some(Node::Leaf(h));
            let fits = self.fits(room);
            if !fits {
                self.0 = None;
            }
            return fits;
        };
        let mut at = self.place(room);
        at.sort_by(|a, b| (b.0 == beside).cmp(&(a.0 == beside)).then((b.1.w * b.1.h).total_cmp(&(a.1.w * a.1.h))));
        if at.is_empty() {
            // Nobody else is there to be seen.
            let mut ids = vec![];
            root.ids(&mut ids);
            at = ids.last().map(|x| (*x, room.area)).into_iter().collect();
        }
        // First where half of it is enough for both, and only then where the others have to shrink as well.
        for easy in [true, false] {
            for (x, row) in at.iter().flat_map(|(x, r)| [(*x, r.w >= r.h), (*x, r.w < r.h)]) {
                let half = |r: &Rect| if row { ((r.w - room.gap) / 2.0, r.h) } else { (r.w, (r.h - room.gap) / 2.0) };
                let enough = |(w, h): (f32, f32), (a, b): (f32, f32)| w >= a && h >= b;
                if easy && !at.iter().any(|(o, r)| *o == x && enough(half(r), (room.least)(x)) && enough(half(r), (room.least)(h))) {
                    continue;
                }
                let mut t = self.clone();
                if t.0.as_mut().is_some_and(|n| n.split(x, h, row)) && t.fits(room) {
                    *self = t;
                    return true;
                }
            }
        }
        false
    }
    pub fn remove(&mut self, h: isize) {
        self.0 = self.0.take().and_then(|n| n.without(h));
    }
    pub fn swap(&mut self, a: isize, b: isize) {
        if let Some(n) = &mut self.0 {
            n.each(&mut |x| {
                *x = match *x {
                    x if x == a => b,
                    x if x == b => a,
                    x => x,
                }
            });
        }
    }
    /// Bring an edge of a window to that place, which moves its neighbours too. `false` at the edge of the screen.
    pub fn pull(&mut self, h: isize, way: Way, to: f32, room: &Room) -> bool {
        self.has(h) && self.0.as_mut().is_some_and(|n| n.pull(h, way, to, room.area, room))
    }
}

/// The nearest of these on that side of `r`; among equals the one with the longest edge along it.
pub fn next(from: &Rect, way: Way, all: &[(isize, Rect)]) -> Option<isize> {
    let along = |r: &Rect| {
        if way.row() {
            r.bottom().min(from.bottom()) - r.y.max(from.y)
        } else {
            r.right().min(from.right()) - r.x.max(from.x)
        }
    };
    let away = |r: &Rect| (way.back().edge(r) - way.edge(from)) * if way.on() { 1.0 } else { -1.0 };
    all.iter().filter(|(_, r)| away(r) > -2.0 && along(r) > 0.0).min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)).then(along(b).total_cmp(&along(a)))).map(|x| x.0)
}

/// What was done to a window by hand, from where it was to where it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Nothing,
    Moved,
    /// These edges were pulled.
    Sized(Vec<Way>),
}
pub fn done(was: &Rect, is: &Rect) -> Done {
    let same = |w: Way| (w.edge(was) - w.edge(is)).abs() <= 2.0;
    let pulled: Vec<Way> = [Way::Left, Way::Up, Way::Right, Way::Down].into_iter().filter(|w| !same(*w)).collect();
    match () {
        _ if pulled.is_empty() => Done::Nothing,
        // Whoever pulls at an edge or a corner leaves the opposite one where it is.
        _ if (same(Way::Left) || same(Way::Right)) && (same(Way::Up) || same(Way::Down)) => Done::Sized(pulled),
        _ => Done::Moved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rect = rect(0.0, 0.0, 1610.0, 900.0);
    const ALL: Room = Room { area: AREA, gap: 10.0, shown: &|_| true, least: &|_| (100.0, 100.0) };
    fn tree(n: isize) -> Tree {
        let mut t = Tree::default();
        for h in 1..=n {
            assert!(t.insert(h, h - 1, &ALL));
        }
        t
    }
    fn at(t: &Tree, h: isize, room: &Room) -> Rect {
        t.place(room).into_iter().find(|x| x.0 == h).unwrap().1
    }

    #[test]
    fn each_new_one_halves_the_last() {
        assert_eq!(tree(1).place(&ALL), [(1, AREA)]);
        let t = tree(4);
        assert_eq!(t.place(&ALL), [(1, rect(0.0, 0.0, 800.0, 900.0)), (2, rect(810.0, 0.0, 800.0, 445.0)), (3, rect(810.0, 455.0, 395.0, 445.0)), (4, rect(1215.0, 455.0, 395.0, 445.0))]);
    }
    #[test]
    fn the_largest_makes_room_for_a_new_one() {
        let mut t = Tree::default();
        for h in 1..=5 {
            assert!(t.insert(h, t.roomiest(h - 1, &ALL), &ALL));
            assert_ne!(t.roomiest(99, &ALL), 0);
        }
        // The third stands beside the second, which was in use; then the first is the largest, and none is a sliver.
        assert!(t.place(&ALL).iter().all(|(_, r)| r.w >= 395.0 && r.h >= 445.0), "{:?}", t.place(&ALL));
        assert_eq!(at(&t, 1, &ALL).h, 445.0);
        assert_eq!(Tree::default().roomiest(1, &ALL), 0);
    }
    #[test]
    fn nobody_overlaps_and_nothing_is_left_over() {
        for n in 1..=12 {
            let all = tree(n).place(&ALL);
            assert_eq!(all.len() as isize, n);
            for (i, (_, a)) in all.iter().enumerate() {
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.right() <= AREA.w && a.bottom() <= AREA.h && a.w >= 100.0 && a.h >= 100.0);
                assert_eq!([a.x, a.y, a.w, a.h].map(f32::fract), [0.0; 4]);
                assert!(all[i + 1..].iter().all(|(_, b)| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y));
            }
        }
    }
    #[test]
    fn who_leaves_gives_its_room_back() {
        let mut t = tree(3);
        t.remove(1);
        assert_eq!(at(&t, 2, &ALL), rect(0.0, 0.0, 1610.0, 445.0));
        t.remove(2);
        t.remove(3);
        assert_eq!(t, Tree::default());
        t.remove(3);
    }
    #[test]
    fn a_minimised_one_keeps_its_place() {
        let t = tree(3);
        let some = Room { shown: &|h| h != 2, ..ALL };
        assert_eq!(t.place(&some), [(1, rect(0.0, 0.0, 800.0, 900.0)), (3, rect(810.0, 0.0, 800.0, 900.0))]);
        let none = Room { shown: &|_| false, ..ALL };
        assert!(t.place(&none).is_empty() && t.fits(&none));
        // Another desktop, where nobody is yet.
        let mut t = t;
        let four = Room { shown: &|h| h == 4, ..ALL };
        assert!(t.insert(4, 1, &four));
        assert_eq!(t.place(&four), [(4, AREA)]);
        assert_eq!(t.place(&some).len(), 3);
    }
    #[test]
    fn one_that_cannot_be_small_gets_more() {
        let t = tree(2);
        let big = Room { least: &|h| if h == 2 { (1200.0, 100.0) } else { (100.0, 100.0) }, ..ALL };
        assert_eq!((at(&t, 1, &big).w, at(&t, 2, &big).w), (400.0, 1200.0));
        let huge = Room { least: &|_| (1200.0, 100.0), ..ALL };
        assert!(t.fits(&big) && !t.fits(&huge));
        // Beside each other is not possible, one above the other is.
        let mut t = tree(1);
        assert!(t.insert(2, 1, &huge));
        assert_eq!(at(&t, 2, &huge), rect(0.0, 455.0, 1610.0, 445.0));
        let full = Room { least: &|_| (1200.0, 800.0), ..ALL };
        let mut t = tree(1);
        assert!(!t.insert(2, 1, &full) && t == tree(1), "no room: it is left out, and the others stay as they are");
        assert!(!Tree::default().insert(1, 0, &Room { least: &|_| (5000.0, 1.0), ..ALL }));
    }
    #[test]
    fn a_new_one_goes_beside_the_one_in_use() {
        let mut t = tree(3);
        assert!(t.insert(9, 1, &ALL));
        assert_eq!((at(&t, 1, &ALL), at(&t, 9, &ALL)), (rect(0.0, 0.0, 800.0, 445.0), rect(0.0, 455.0, 800.0, 445.0)));
        // It is too small by now, so the largest makes room.
        let mut t = tree(6);
        let room = Room { least: &|_| (190.0, 200.0), ..ALL };
        assert!(t.insert(9, 6, &room) && at(&t, 1, &room).h < 900.0);
    }
    #[test]
    fn edges_are_pulled() {
        let mut t = tree(3);
        assert!(t.pull(1, Way::Right, 600.0, &ALL));
        assert_eq!((at(&t, 1, &ALL).w, at(&t, 2, &ALL).x, at(&t, 3, &ALL).x), (600.0, 610.0, 610.0));
        // The same edge, from the other side.
        assert!(t.pull(3, Way::Left, 810.0, &ALL));
        assert_eq!(at(&t, 1, &ALL).w, 800.0);
        assert!(t.pull(3, Way::Up, 300.0, &ALL));
        assert_eq!((at(&t, 2, &ALL).h, at(&t, 3, &ALL).y), (290.0, 300.0));
        for (h, w) in [(1, Way::Left), (1, Way::Up), (2, Way::Right), (3, Way::Down), (7, Way::Left)] {
            assert!(!t.pull(h, w, 50.0, &ALL), "the edge of the screen stays");
        }
        assert!(t.pull(1, Way::Right, -500.0, &ALL) && at(&t, 1, &ALL).w == 100.0);
    }
    #[test]
    fn neighbours() {
        let all = tree(4).place(&ALL);
        let go = |h: isize, w| next(&all.iter().find(|x| x.0 == h).unwrap().1, w, &all);
        assert_eq!((go(1, Way::Right), go(1, Way::Left), go(2, Way::Down), go(3, Way::Right)), (Some(2), None, Some(3), Some(4)));
        assert_eq!((go(4, Way::Left), go(4, Way::Up), go(3, Way::Left), go(2, Way::Right)), (Some(3), Some(2), Some(1), None));
        let mut t = tree(3);
        t.swap(1, 3);
        assert_eq!(t.ids(), [3, 2, 1]);
    }
    #[test]
    fn what_the_hand_did() {
        let r = rect(100.0, 100.0, 400.0, 300.0);
        assert_eq!(done(&r, &rect(101.0, 100.0, 400.0, 299.0)), Done::Nothing);
        assert_eq!(done(&r, &rect(100.0, 100.0, 500.0, 300.0)), Done::Sized(vec![Way::Right]));
        assert_eq!(done(&r, &rect(50.0, 60.0, 450.0, 340.0)), Done::Sized(vec![Way::Left, Way::Up]));
        for is in [rect(300.0, 100.0, 400.0, 300.0), rect(300.0, 400.0, 400.0, 300.0), rect(0.0, 0.0, 960.0, 1040.0)] {
            assert_eq!(done(&r, &is), Done::Moved);
        }
    }
}

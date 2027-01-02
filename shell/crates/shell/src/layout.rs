//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use vitral_compose::painter::Shared;
use vitral_core::config::{Balance, End, Hide, Island, Maximised, Place, Stand};
use vitral_core::layout::{fit_apps, side_by_side};
use vitral_core::{rect, Rect};

pub const GAP: f32 = 8.0;
/// Around panels and menus.
pub const MARGIN: f32 = 8.0;
/// Between the islands and the sides of the screen.
const SIDE: f32 = 18.0;
/// Between the islands and the edge they are at.
const TOP: f32 = 10.0;
const FOOT: f32 = 8.0;
/// The strip at the bottom kept free for the apps and what stands beside them.
pub const STRIP: f32 = bar::DOCK;
/// The one at the top, for the islands beside the taskbar of Windows.
pub const HEAD: f32 = TOP + bar::H + GAP;
/// What the buttons of a maximised window take of the upper edge, at the right: three, and a fourth in browsers.
pub const BUTTONS: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Top,
}
/// Where a screen has what is not the apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Along the top: the main screen, while nothing is maximised there.
    Top,
    /// Beside the apps, so that a maximised window has the top for itself.
    Strip,
    /// The main screen again: the islands that were put beside the apps.
    Foot,
    /// Another screen: only the music, the clock and the icons of the tray, beside the apps.
    Second,
}
/// A maximised window has the top for itself.
fn wide(st: &State, monitor: isize) -> bool {
    st.wide.contains(&monitor) && !st.model.get()
}
/// The islands at the top and the dock come and go each on their own there.
pub fn split(st: &State, monitor: isize) -> bool {
    monitor == st.main && st.cfg.general.replace_taskbar && !st.cfg.general.only
}
/// Where the islands of that screen are while it has a maximised window.
fn stand(st: &State, monitor: isize) -> Option<Stand> {
    (split(st, monitor) && wide(st, monitor)).then(|| match st.cfg.bar.stand {
        Stand::Top if st.kept_low.contains(&monitor) => Stand::Dock,
        s => s,
    })
}
/// They belong to its upper edge, and leave its buttons free.
pub fn over(st: &State, monitor: isize) -> bool {
    stand(st, monitor).is_some_and(|s| s != Stand::Dock)
}
/// What that edge of a screen has is not wanted now, whatever the windows do.
pub fn hidden(st: &State, monitor: isize, edge: Edge) -> bool {
    if edge == Edge::Top && split(st, monitor) {
        stand(st, monitor) == Some(Stand::Hidden)
    } else {
        st.cfg.general.replace_taskbar && st.cfg.bar.hide == Hide::Always || aside(st, monitor)
    }
}
/// A maximised window has sent them down.
fn sunk(st: &State, monitor: isize) -> bool {
    wide(st, monitor) && !over(st, monitor)
}
/// Which way a swipe would send the islands of that screen now: `true` is down.
pub fn swipe(st: &State, monitor: isize) -> Option<bool> {
    match stand(st, monitor).filter(|_| !st.kept_low.contains(&monitor))? {
        Stand::Top => Some(true),
        Stand::Dock => Some(false),
        Stand::Hidden => None,
    }
}
/// Whether the pointer went by `dx` and `dy` in that time the way a swipe does, and not as if it carried something.
pub fn swiped(dx: f32, dy: f32, time: std::time::Duration, down: bool) -> bool {
    (if down { dy } else { -dy }) >= SWIPE && dy.abs() > 1.5 * dx.abs() && time <= SWIPE_TIME
}
/// Whether that screen has the islands chosen for a maximised window. Beside the taskbar of Windows they are the same
/// until something was chosen.
pub fn with_window(st: &State, monitor: isize) -> bool {
    monitor == st.main && (st.cfg.general.replace_taskbar || st.cfg.bar.with_window.is_some()) && wide(st, monitor)
}
/// What the places of a row are kept under. Over a window they have their own, so the desktop stays as it was.
fn kept_as(st: &State, monitor: isize, mode: Mode) -> &'static str {
    if mode == Mode::Top && over(st, monitor) { "over" } else { mode.name() }
}
/// Whether the islands of that screen can be carried from one edge to the other.
pub fn both(st: &State, monitor: isize) -> bool {
    split(st, monitor) && !wide(st, monitor)
}
/// The strip of a screen that belongs to the bar, if there is one: its edge and how high it is.
pub fn strip(st: &State, monitor: isize) -> Option<(Edge, f32)> {
    let g = &st.cfg.general;
    match () {
        _ if g.replace_taskbar => Some((Edge::Bottom, STRIP)),
        // The lower edge belongs to the bar of Windows, and only the main screen has islands at the top.
        _ if !g.only && monitor == st.main => Some((Edge::Top, HEAD)),
        _ => None,
    }
}
/// Whether the bar keeps maximised windows off its strip.
pub fn reserves(st: &State) -> bool {
    let b = &st.cfg.bar;
    if st.cfg.general.replace_taskbar { b.hide == Hide::Never && b.reserve_space } else { b.maximised == Maximised::Below }
}
/// Whether islands stand at the top of that screen whenever no window is maximised.
pub fn islands_at_top(st: &State, monitor: isize) -> bool {
    let (b, g) = (&st.cfg.bar, &st.cfg.general);
    monitor == st.main && !g.only && (!g.replace_taskbar || b.order.iter().any(|i| *i != Island::Apps && b.seen(*i, false) && !b.below.contains(i)))
}
/// How much of that screen, from its upper and its lower edge, windows side by side leave to the islands.
pub fn taken(st: &State, monitor: isize) -> (f32, f32) {
    let g = &st.cfg.general;
    // Without a dock of ours the islands have nowhere to go down to.
    let high = if islands_at_top(st, monitor) && !(g.tiles_top && g.replace_taskbar) { HEAD } else { 0.0 };
    let low = if g.replace_taskbar && st.cfg.bar.hide == Hide::Never { STRIP } else { 0.0 };
    (high, low)
}
/// The islands at the top leave, because a maximised window has its buttons there.
fn aside(st: &State, monitor: isize) -> bool {
    st.cfg.bar.maximised == Maximised::Aside && wide(st, monitor) && strip(st, monitor).is_some_and(|s| s.0 == Edge::Top)
}
/// Where a row ends.
fn end(st: &State, ctx: Ctx) -> f32 {
    ctx.w - if over(st, ctx.monitor) { BUTTONS } else { SIDE }
}
/// Which edge an island is at.
pub fn edge(st: &State, ctx: Ctx, i: Island) -> Edge {
    let low = match st.carried {
        Some((c, low)) if c == i => low,
        _ => st.cfg.bar.below.contains(&i),
    };
    match () {
        _ if i == Island::Apps || ctx.monitor != st.main => Edge::Bottom,
        // The lower edge belongs to the bar of Windows.
        _ if !st.cfg.general.replace_taskbar || over(st, ctx.monitor) => Edge::Top,
        _ if low || sunk(st, ctx.monitor) => Edge::Bottom,
        _ => Edge::Top,
    }
}
/// What stands beside the apps on a screen.
fn low(st: &State, monitor: isize) -> Mode {
    match () {
        _ if monitor != st.main => Mode::Second,
        _ if sunk(st, monitor) && st.cfg.bar.below.is_empty() => Mode::Strip,
        _ => Mode::Foot,
    }
}
/// The row an island stands in.
pub fn mode(st: &State, ctx: Ctx, i: Island) -> Mode {
    if edge(st, ctx, i) == Edge::Top {
        Mode::Top
    } else {
        low(st, ctx.monitor)
    }
}
/// Whether it is in that row: the main screen has what was chosen for it, the others only the most important.
fn belongs(st: &State, ctx: Ctx, i: Island, m: Mode) -> bool {
    let wanted = match i {
        _ if ctx.monitor != st.main => matches!(i, Island::Pill | Island::Clock | Island::Status | Island::Discord),
        _ if st.carried.is_some_and(|c| c.0 == i) => true,
        // Without the music it still comes with what there is to tell.
        Island::Pill => st.cfg.bar.seen(i, with_window(st, ctx.monitor)) || !matches!(st.pill(), crate::state::Pill::Media | crate::state::Pill::Idle),
        _ => st.cfg.bar.seen(i, with_window(st, ctx.monitor)),
    };
    i != Island::Apps && mode(st, ctx, i) == m && wanted
}
/// Which edge something at that height belongs to.
pub fn edge_at(ctx: Ctx, y: f32) -> Edge {
    if y * 2.0 > ctx.h {
        Edge::Bottom
    } else {
        Edge::Top
    }
}

impl Mode {
    /// What its places are kept under.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Top => "top",
            Mode::Strip => "strip",
            Mode::Foot => "foot",
            Mode::Second => "second",
        }
    }
}
/// An island on the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub island: Island,
    pub monitor: isize,
    /// Where its left side is.
    pub x: f32,
    /// Its top, while it is on its way between the edges and in no row.
    pub y: Option<f32>,
    /// Where every island was when it was picked up: the others only move to make room.
    pub was: Vec<(Island, f32)>,
    /// It has just been let go: where does it belong now?
    pub down: bool,
}
/// Closer than this to a neighbour, or to the middle, they belong together.
const SNAP: f32 = 14.0;
/// The same for places where it is even with the others.
pub const SNAP_EVEN: f32 = 24.0;
/// So many apps have their place before any island that can be done without.
const LEAST_APPS: usize = 6;
/// One that is let go this near to something joins it.
const REACH: f32 = 48.0;
/// One on the pointer is in its row up to this far from it.
const PULL: f32 = 24.0;
/// A swipe is at least this long, more than an island is high, and takes no longer than that.
const SWIPE: f32 = 40.0;
const SWIPE_TIME: std::time::Duration = std::time::Duration::from_millis(300);

/// The edge an island on the pointer belongs to, with its middle at that height, and its top unless the row has it.
/// The row lets go of it little by little, so nothing jumps.
pub fn pulled(ctx: Ctx, cy: f32, h: f32) -> (Edge, Option<f32>) {
    let edge = edge_at(ctx, cy);
    let home = if edge == Edge::Top { TOP + h / 2.0 } else { ctx.h - FOOT - h / 2.0 };
    let off = cy - home;
    let y = home + off.signum() * ((off.abs() - PULL) * 2.0).min(off.abs());
    (edge, (off.abs() > PULL).then_some(y - h / 2.0))
}
/// Those in one row.
fn row(all: &[(Island, Rect)], ctx: Ctx, mode: Mode) -> impl Iterator<Item = &(Island, Rect)> {
    all.iter().filter(move |p| (edge_at(ctx, p.1.cy()) == Edge::Top) == (mode == Mode::Top))
}

/// Whether the islands look after their places themselves, and only their order is the user's.
pub fn balanced(st: &State, mode: Mode) -> bool {
    mode == Mode::Top && st.cfg.bar.balance != Balance::Free
}
/// Where islands of these widths go on a screen `w` wide so that both halves look alike.
fn spread(how: Balance, sizes: &[f32], w: f32) -> Vec<f32> {
    let n = sizes.len();
    let wide = |s: &[f32]| s.iter().sum::<f32>() + GAP * s.len().saturating_sub(1) as f32;
    let run = |s: &[f32], from: f32, gap: f32| {
        let mut at = from;
        s.iter()
            .map(|v| {
                let x = at;
                at += v + gap;
                x.round()
            })
            .collect::<Vec<_>>()
    };
    let gap = (w - 2.0 * SIDE - sizes.iter().sum::<f32>()) / n.saturating_sub(1).max(1) as f32;
    match how {
        _ if n < 2 || how == Balance::Center => run(sizes, (w - wide(sizes)) / 2.0, GAP),
        Balance::Even => run(sizes, SIDE, gap.max(GAP)),
        _ => {
            // Some at either end and the rest between them: ends that are alike, and rather three groups of a size than
            // a crowd between two crumbs.
            let cuts = (1..n).flat_map(|a| (a..n).map(move |b| (a, b)));
            let odd = |c: &(usize, usize)| {
                let (l, m, r) = (wide(&sizes[..c.0]), wide(&sizes[c.0..c.1]), wide(&sizes[c.1..]));
                (l - r).abs() + 0.25 * (l.max(m).max(r) - l.min(m).min(r))
            };
            let (a, b) = cuts.min_by(|p, q| odd(p).total_cmp(&odd(q))).unwrap_or((1, 1));
            let (l, r, m) = (wide(&sizes[..a]), wide(&sizes[b..]), wide(&sizes[a..b]));
            let centre = w / 2.0 + if (l - r).abs() <= 2.0 * SNAP_EVEN { (l - r) / 2.0 } else { 0.0 };
            [run(&sizes[..a], SIDE, GAP), run(&sizes[a..b], centre - m / 2.0, GAP), run(&sizes[b..], w - SIDE - r, GAP)].concat()
        }
    }
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, held: Option<&Held>) -> Vec<(Island, Rect)> {
    let mut all = at_rest(st, sh, ctx, held);
    if st.cfg.general.only {
        // Only the tools: the capsule is there while it has something to tell, and nothing else ever is.
        let tells = st.toast.is_some() || st.timer.is_some();
        all.retain(|p| p.0 == Island::Pill && tells);
        return all;
    }
    if !st.cfg.general.replace_taskbar {
        all.retain(|p| mode(st, *ctx, p.0) == Mode::Top);
    }
    if let Some(w) = bar::line_width(st, sh).filter(|_| held.is_none()) {
        make_room(&mut all, w, *ctx, mode(st, *ctx, Island::Pill), end(st, *ctx));
    }
    all
}
/// The music takes up to `w` for a line of the song, as far as there is nothing beside it: no other island moves.
fn make_room(all: &mut [(Island, Rect)], w: f32, ctx: Ctx, mode: Mode, end: f32) {
    let Some(k) = all.iter().position(|p| p.0 == Island::Pill) else { return };
    let me = all[k].1;
    let others = || row(all, ctx, mode).filter(|p| p.0 != Island::Pill).map(|p| p.1);
    let lo = others().filter(|r| r.cx() < me.cx()).map(|r| r.right() + GAP).fold(SIDE, f32::max);
    let hi = others().filter(|r| r.cx() >= me.cx()).map(|r| r.x - GAP).fold(end, f32::min);
    let off = me.cx() - ctx.w / 2.0;
    // It keeps its middle in the middle of the screen, and elsewhere the end that is nearer to the side.
    let (room, k0) = match () {
        _ if off.abs() < 1.0 => (2.0 * (me.cx() - lo).min(hi - me.cx()), 0.5),
        _ if off < 0.0 => (hi - me.x, 0.0),
        _ => (me.right() - lo, 1.0),
    };
    let w = w.min(room).max(me.w).floor();
    all[k].1 = rect((me.x - (w - me.w) * k0).round(), me.y, w, me.h);
}
/// The same without what a line of the song takes.
pub fn at_rest(st: &State, sh: &Shared, ctx: &mut Ctx, held: Option<&Held>) -> Vec<(Island, Rect)> {
    let mut out = if ctx.monitor == st.main { line(st, sh, ctx, held, Mode::Top) } else { vec![] };
    out.extend(line(st, sh, ctx, held, low(st, ctx.monitor)));
    // The one between the edges is where the pointer has it.
    if let Some((h, y)) = held.filter(|h| h.monitor == ctx.monitor).and_then(|h| Some((h, h.y?))) {
        let s = bar::size(st, sh, *ctx, h.island);
        out.push((h.island, rect(h.x, y, s.0, s.1)));
    }
    out
}
/// Where each island of a row would like to be, from the places kept for `mode`: its left side and its size.
fn wishes(st: &State, sh: &Shared, ctx: Ctx, mode: Mode, here: impl Fn(&Island) -> bool) -> Vec<(Island, f32, (f32, f32))> {
    let order = &st.cfg.bar.order;
    let (left, middle, right): (Vec<Island>, _, Vec<Island>) = match mode {
        Mode::Top => {
            let order: Vec<_> = order.iter().copied().filter(&here).collect();
            // Without a clock everything but the menu is on the left.
            let at = order.iter().position(|i| *i == Island::Clock);
            let split = at.or(order.iter().position(|i| *i == Island::Status)).unwrap_or(order.len());
            (order[..split].to_vec(), at.map(|_| Island::Clock), order[split..].iter().copied().filter(|i| *i != Island::Clock).collect())
        }
        Mode::Strip => {
            // Those that were chosen stand further in than the usual ones.
            let order: Vec<_> = order.iter().copied().filter(&here).collect();
            let split = order.iter().position(|i| matches!(i, Island::Clock | Island::Status)).unwrap_or(order.len());
            let more = |v: &[Island]| v.iter().copied().filter(|i| !matches!(i, Island::Pill | Island::Clock | Island::Status | Island::Discord)).collect::<Vec<_>>();
            (more(&order[..split]).into_iter().chain([Island::Pill]).collect(), None, more(&order[split..]).into_iter().chain([Island::Discord, Island::Clock, Island::Status]).collect())
        }
        Mode::Foot => {
            // The middle belongs to the apps, and the clock to the very end.
            let order: Vec<_> = order.iter().copied().filter(|i| *i != Island::Apps).collect();
            let split = order.iter().position(|i| matches!(i, Island::Clock | Island::Status)).unwrap_or(order.len());
            let (left, right) = order.split_at(split);
            let clock = order.contains(&Island::Clock).then_some(Island::Clock);
            (left.to_vec(), None, right.iter().copied().filter(|i| *i != Island::Clock).chain(clock).collect())
        }
        Mode::Second => (vec![Island::Pill], None, vec![Island::Status, Island::Clock]),
    };
    // What nobody has moved keeps its usual order behind what was.
    let places = &st.cfg.bar.places;
    let kept = places.get(kept_as(st, ctx.monitor, mode)).or(places.get(mode.name())).map_or(&[][..], |v| v);
    let of = |end: End, usual: &[Island]| {
        let put: Vec<_> = kept.iter().filter(|p| p.end == end).map(|p| (p.island, p.gap)).collect();
        let rest = usual.iter().filter(|i| !kept.iter().any(|p| p.island == **i)).map(|i| (*i, 0.0));
        put.into_iter().chain(rest).filter(|(i, _)| here(i) && (i.fixed() || order.contains(i))).collect::<Vec<_>>()
    };
    let usual_right: Vec<_> = right.iter().rev().copied().collect();
    let ends = [(End::Left, of(End::Left, &left)), (End::Right, of(End::Right, &usual_right)), (End::Middle, of(End::Middle, middle.as_slice()))];
    let mut want: Vec<(Island, f32, (f32, f32))> = vec![];
    for (end, list) in &ends {
        if *end == End::Middle {
            // One in the very middle, and those that joined it on either side.
            let k = list.iter().position(|p| p.1 == 0.0).unwrap_or(0);
            let sizes: Vec<_> = list.iter().map(|p| bar::size(st, sh, ctx, p.0)).collect();
            let half = sizes.get(k).map_or(0.0, |s| s.0) / 2.0;
            let mut put = |n: usize, x: f32| {
                if sizes[n].0 > 0.0 {
                    want.push((list[n].0, x.round(), sizes[n]));
                }
            };
            let (mut l, mut r) = (ctx.w / 2.0 - half, ctx.w / 2.0 + half);
            for n in (0..k).rev().filter(|n| sizes[*n].0 > 0.0) {
                l -= GAP + sizes[n].0;
                put(n, l);
            }
            if !list.is_empty() {
                put(k, ctx.w / 2.0 - half);
            }
            for n in (k + 1..list.len()).filter(|n| sizes[*n].0 > 0.0) {
                put(n, r + GAP);
                r += GAP + sizes[n].0;
            }
            continue;
        }
        let mut at = 0.0;
        for (i, gap) in list {
            let s = bar::size(st, sh, ctx, *i);
            if s.0 <= 0.0 {
                continue;
            }
            at += gap.max(if at > 0.0 { GAP } else { SIDE });
            let x = if *end == End::Left { at } else { ctx.w - at - s.0 };
            at += s.0;
            want.push((*i, x, s));
        }
    }
    want
}
/// One row of islands; the apps are in the lower one.
fn line(st: &State, sh: &Shared, ctx: &mut Ctx, held: Option<&Held>, mode: Mode) -> Vec<(Island, Rect)> {
    let screen = *ctx;
    let here = |i: &Island| belongs(st, screen, *i, mode) && !held.is_some_and(|h| h.monitor == screen.monitor && h.y.is_some() && h.island == *i);
    let mut want = if mode == Mode::Foot {
        // Those a maximised window has sent there stand where they always do then, and move none that was put there.
        let put = |i: &Island| st.cfg.bar.below.contains(i) || st.carried.is_some_and(|c| c.0 == *i);
        let mut all = wishes(st, sh, screen, Mode::Foot, |i| here(i) && put(i));
        all.extend(wishes(st, sh, screen, Mode::Strip, |i| here(i) && !put(i)));
        all
    } else {
        wishes(st, sh, screen, mode, here)
    };
    if let Some(h) = held.filter(|h| h.monitor == ctx.monitor) {
        for w in &mut want {
            if w.0 == h.island {
                w.1 = h.x;
            } else if let Some(b) = h.was.iter().find(|b| b.0 == w.0) {
                w.1 = b.1;
            }
        }
    }
    if balanced(st, mode) {
        want.sort_by(|a, b| (a.1 + a.2 .0 / 2.0).total_cmp(&(b.1 + b.2 .0 / 2.0)));
        let sizes: Vec<_> = want.iter().map(|p| p.2 .0).collect();
        want.iter_mut().zip(spread(st.cfg.bar.balance, &sizes, ctx.w)).for_each(|(p, x)| p.1 = x);
    }
    let half = ctx.w / 2.0;
    let on_left = |w: &(Island, f32, (f32, f32))| w.1 + w.2 .0 / 2.0 < half;
    let side = |want: &[(Island, f32, (f32, f32))], l: bool| SIDE + want.iter().filter(|w| on_left(w) == l).map(|w| w.2 .0 + GAP).sum::<f32>();
    if mode == Mode::Foot || mode == Mode::Strip && st.cfg.bar.with_window.is_some() {
        // Rather some apps than every island.
        let least = bar::dock_width(st, st.tasks_on(ctx.monitor).len().min(LEAST_APPS));
        loop {
            let (l, r) = (side(&want, true), side(&want, false));
            let extra = |w: &(Island, f32, (f32, f32))| on_left(w) == (l > r) && !w.0.fixed() && w.0 != Island::Clock;
            let Some(k) = want.iter().rposition(extra).filter(|_| ctx.w - 2.0 * l.max(r) < least) else { break };
            want.remove(k);
        }
    }
    let dock = (mode != Mode::Top).then(|| dock(st, sh, ctx, Some(side(&want, true).max(side(&want, false)))));
    let mut out = vec![];
    let mut row = |mut v: Vec<(Island, f32, (f32, f32))>, lo: f32, hi: f32| {
        loop {
            let near: Vec<_> = v.iter().map(|w| (w.1, w.2 .0)).collect();
            if let Some(x) = side_by_side(&near, lo, hi, GAP) {
                v.iter_mut().zip(x).for_each(|(w, x)| w.1 = x);
                break;
            }
            // Too many for this screen: the bar itself stays.
            let Some(k) = v.iter().rposition(|w| !w.0.fixed() && w.0 != Island::Clock) else { break };
            v.remove(k);
        }
        // Something taller than the rest, a notification, grows away from the edge.
        out.extend(v.into_iter().map(|(i, x, (w, h))| (i, rect(x, if mode == Mode::Top { TOP } else { ctx.h - FOOT - h }, w, h))));
    };
    let Some(dock) = dock else {
        row(want, SIDE, end(st, *ctx));
        return out;
    };
    let (l, r) = want.into_iter().partition(on_left);
    row(l, SIDE, dock.x - GAP);
    row(r, dock.right() + GAP, ctx.w - SIDE);
    out.push((Island::Apps, dock));
    out
}
/// The apps stay in the middle of the screen and take what the longer side leaves, if there is anything beside them.
pub fn dock(st: &State, sh: &Shared, ctx: &mut Ctx, side: Option<f32>) -> Rect {
    let room = ctx.w / 2.0 - side.unwrap_or(SIDE);
    ctx.apps = fit_apps(st.tasks_on(ctx.monitor).len(), bar::SLOT, bar::dock_width(st, 1) - bar::SLOT, room * 2.0);
    let apps = bar::size(st, sh, *ctx, Island::Apps);
    rect(((ctx.w - apps.0) / 2.0).round(), ctx.h - bar::DOCK, apps.0, apps.1)
}
/// How far an island is from the places where it is even with the others: as far from its side as another one from the
/// other side, as much room on its left as on its right, or the very middle.
fn evens(all: &[(Island, Rect)], island: Island, ctx: Ctx, mode: Mode) -> Vec<f32> {
    let Some(me) = all.iter().find(|p| p.0 == island).map(|p| p.1) else { return vec![] };
    let mut even: Vec<f32> = row(all, ctx, mode).filter(|p| p.0 != island && p.0 != Island::Apps).flat_map(|(_, r)| [ctx.w - r.right() - me.x, ctx.w - r.x - me.right()]).collect();
    let others = || row(all, ctx, mode).filter(|p| p.0 != island);
    let l = others().filter(|p| p.1.cx() < me.cx()).map(|p| p.1.right()).fold(0.0, f32::max);
    let r = others().filter(|p| p.1.cx() >= me.cx()).map(|p| p.1.x).fold(ctx.w, f32::min);
    even.push((l + r) / 2.0 - me.cx());
    if mode == Mode::Top {
        even.push(ctx.w / 2.0 - me.cx());
    }
    even
}
/// The nearest of those where there is room for it.
pub fn nearest_even(all: &[(Island, Rect)], island: Island, ctx: Ctx, mode: Mode) -> Option<f32> {
    let me = all.iter().find(|p| p.0 == island)?.1;
    let fits = |d: &f32| {
        let r = me.offset(*d, 0.0);
        r.x >= SIDE - 1.0 && r.right() <= ctx.w - SIDE + 1.0 && row(all, ctx, mode).filter(|p| p.0 != island).all(|(_, o)| r.right() + GAP <= o.x + 1.0 || o.right() + GAP <= r.x + 1.0)
    };
    evens(all, island, ctx, mode).into_iter().filter(fits).min_by(|a, b| a.abs().total_cmp(&b.abs()))
}
/// The one that was let go goes where it is even with the others, or to the nearest thing beside it, if that is near.
pub fn couple(all: &mut [(Island, Rect)], island: Island, ctx: Ctx, mode: Mode) {
    let Some(k) = all.iter().position(|p| p.0 == island) else { return };
    let me = all[k].1;
    if let Some(d) = nearest_even(all, island, ctx, mode).filter(|d| d.abs() < SNAP_EVEN) {
        all[k].1.x += d;
        return;
    }
    let mut ways = vec![SIDE - me.x, ctx.w - SIDE - me.right()];
    ways.extend(row(all, ctx, mode).filter(|p| p.0 != island).map(|(_, r)| if r.cx() < me.cx() { r.right() + GAP - me.x } else { r.x - GAP - me.right() }));
    if let Some(d) = ways.into_iter().filter(|d| d.abs() < REACH).min_by(|a, b| a.abs().total_cmp(&b.abs())) {
        all[k].1.x += d;
    }
}
/// The empty stretches of the row, and how much of either half of the screen is free.
pub fn free(all: &[(Island, Rect)], ctx: Ctx, mode: Mode) -> (Vec<(f32, f32)>, f32, f32) {
    let mut taken: Vec<_> = row(all, ctx, mode).map(|p| (p.1.x, p.1.right())).collect();
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = 0.0;
    let mut out = vec![];
    for (l, r) in taken.into_iter().chain([(ctx.w, ctx.w)]) {
        if l > at {
            out.push((at, l));
        }
        at = r.max(at);
    }
    let half = ctx.w / 2.0;
    let left = out.iter().map(|g| (g.1.min(half) - g.0).max(0.0)).sum();
    let right = out.iter().map(|g| (g.1 - g.0.max(half)).max(0.0)).sum();
    (out, left, right)
}
/// What to remember of a row once one of it was let go, and under which name. Over a maximised window there may be two
/// kinds in it, those put there and those sent there: the other kind keeps what it has.
pub fn keep(st: &State, all: &[(Island, Rect)], ctx: Ctx, mode: Mode, island: Island) -> (String, Vec<Place>) {
    let put = |i: Island| st.cfg.bar.below.contains(&i);
    if mode != Mode::Foot || !sunk(st, ctx.monitor) {
        let name = kept_as(st, ctx.monitor, mode);
        return (name.into(), and_hidden(st, name, all, places(all, ctx, mode)));
    }
    let same: Vec<_> = all.iter().filter(|p| put(p.0) == put(island)).copied().collect();
    let name = if put(island) { Mode::Foot } else { Mode::Strip }.name();
    (name.into(), and_hidden(st, name, all, places(&same, ctx, mode)))
}
/// Those of the bar that are not seen now keep the place they had.
fn and_hidden(st: &State, name: &str, all: &[(Island, Rect)], mut v: Vec<Place>) -> Vec<Place> {
    let old = st.cfg.bar.places.get(name).into_iter().flatten();
    v.extend(old.filter(|p| st.cfg.bar.order.contains(&p.island) && !all.iter().any(|a| a.0 == p.island)).copied());
    v
}
/// How to remember that they are there.
pub fn places(all: &[(Island, Rect)], ctx: Ctx, mode: Mode) -> Vec<Place> {
    let mut v: Vec<_> = row(all, ctx, mode).filter(|p| p.0 != Island::Apps).copied().collect();
    let mut out = vec![];
    if mode == Mode::Top {
        v.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        let off = |p: &(Island, Rect)| (p.1.cx() - ctx.w / 2.0).abs();
        if let Some(k) = (0..v.len()).filter(|k| off(&v[*k]) < SNAP).min_by(|a, b| off(&v[*a]).total_cmp(&off(&v[*b]))) {
            // What touches the one in the middle stays with it, however wide it gets.
            let touch = |a: usize| v[a + 1].1.x - v[a].1.right() < GAP + 1.0;
            let from = (0..k).rev().take_while(|a| touch(*a)).last().unwrap_or(k);
            let to = (k..v.len() - 1).take_while(|a| touch(*a)).last().map_or(k, |a| a + 1);
            out.extend((from..=to).map(|n| Place { island: v[n].0, end: End::Middle, gap: if n == k { 0.0 } else { GAP } }));
            v.drain(from..=to);
        }
    }
    for end in [End::Left, End::Right] {
        let far = |r: &Rect| if end == End::Left { r.x } else { ctx.w - r.right() };
        let mut side: Vec<_> = v.iter().filter(|p| (p.1.cx() < ctx.w / 2.0) == (end == End::Left)).collect();
        side.sort_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
        let mut at = 0.0;
        for (k, (island, r)) in side.into_iter().enumerate() {
            let least = if k > 0 { GAP } else { SIDE };
            let gap = far(r) - at;
            out.push(Place { island: *island, end, gap: if gap - least < SNAP { least } else { gap.round() } });
            at = far(r) + r.w;
        }
    }
    out
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let y = if edge_at(ctx, from.cy()) == Edge::Bottom { from.y.min(ctx.h - FOOT - bar::STRIP_H) - gap - s.1 } else { from.bottom().max(TOP + bar::H) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Quick settings: `pieces` one under the other, always in the same order, and the `rows` after them, each side by side.
/// They hang from `from`, on its side of the screen. The one that is `open` gets no more height than the others leave.
pub fn column(ctx: Ctx, from: Rect, pieces: &[(f32, f32)], rows: &[&[(f32, f32)]], open: Option<usize>) -> Vec<Rect> {
    let bottom = edge_at(ctx, from.cy()) == Edge::Bottom;
    let (top, foot) = if bottom { (MARGIN, from.y.min(ctx.h - FOOT - bar::STRIP_H) - GAP) } else { (from.bottom().max(TOP + bar::H) + GAP, ctx.h - MARGIN) };
    let mut heights: Vec<f32> = pieces.iter().map(|p| p.1).collect();
    let high = |row: &[(f32, f32)]| row.iter().fold(0.0, |h: f32, t| h.max(t.1));
    let last: f32 = rows.iter().map(|r| high(r) + GAP).sum::<f32>() - GAP;
    let all = |h: &[f32]| h.iter().sum::<f32>() + GAP * h.len() as f32 + last;
    if let Some(i) = open {
        let others = all(&heights) - heights[i];
        heights[i] = heights[i].min((foot - top - others).max(44.0));
    }
    let mut y = if bottom { (foot - all(&heights)).max(MARGIN) } else { top };
    let place = |w: f32| if from.cx() * 2.0 > ctx.w { from.right() - w } else { from.x }.clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let mut out = vec![];
    for (p, h) in pieces.iter().zip(heights) {
        out.push(rect(place(p.0), y, p.0, h));
        y += h + GAP;
    }
    for row in rows {
        let mut x = place(row.iter().map(|t| t.0).sum::<f32>() + GAP * row.len().saturating_sub(1) as f32);
        for t in *row {
            out.push(rect(x, y, t.0, t.1));
            x += t.0 + GAP;
        }
        y += high(row) + GAP;
    }
    out
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = edge_at(ctx, y) == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(ctx, rect(x, if bottom { ctx.h - STRIP } else { 0.0 }, 0.0, 0.0), s, 8.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// What a line of a menu leads to: beside it, on the side where there is room.
pub fn beside(ctx: Ctx, line: Rect, s: (f32, f32)) -> Rect {
    let x = if line.right() + 4.0 + s.0 > ctx.w - MARGIN { line.x - 4.0 - s.0 } else { line.right() + 4.0 };
    rect(x.max(MARGIN), (line.y - 7.0).clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}
/// Where it was put, but all of it on the screen.
pub fn inside(ctx: Ctx, at: (f32, f32), s: (f32, f32)) -> Rect {
    let within = |v: f32, end: f32| v.clamp(MARGIN, (end - MARGIN).max(MARGIN));
    rect(within(at.0, ctx.w - s.0), within(at.1, ctx.h - s.1), s.0, s.1)
}
/// Which sides of a window the pointer has hold of: -1 is left or top, 1 is right or bottom.
pub fn side(r: Rect, x: f32, y: f32) -> Option<(i8, i8)> {
    let at = |v: f32, end: f32, near: f32| if v < near { -1 } else if end - v < near { 1 } else { 0 };
    let (dx, dy) = (x - r.x, y - r.y);
    let (a, b) = (at(dx, r.w, 8.0), at(dy, r.h, 8.0));
    // A corner is easier to get hold of than its point.
    ((a, b) != (0, 0)).then(|| (at(dx, r.w, 20.0), at(dy, r.h, 20.0)))
}
/// The window with those sides moved that far, on the screen and not too small.
pub fn stretched(ctx: Ctx, r: Rect, edge: (i8, i8), by: (f32, f32), least: (f32, f32)) -> Rect {
    let side = |a: f32, b: f32, edge: i8, d: f32, end: f32, least: f32| match edge {
        -1 => ((a + d).clamp(MARGIN.min(b - least), b - least), b),
        1 => (a, (b + d).clamp(a + least, (end - MARGIN).max(a + least))),
        _ => (a, b),
    };
    let (l, rt) = side(r.x, r.right(), edge.0, by.0, ctx.w, least.0);
    let (t, b) = side(r.y, r.bottom(), edge.1, by.1, ctx.h, least.1);
    rect(l, t, rt - l, b - t)
}
/// The launcher opens where it would be with a full list, and grows downwards from there.
pub fn launcher(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - crate::views::start::full(ctx)) / 2.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        st.main = 1;
        st.track = Some(vitral_platform::media::Track { title: "A rather long title of a song".into(), artist: "Somebody".into(), playing: true, app: String::new(), cover: None, position: 0.0, duration: 0.0, at: std::time::Instant::now(), can_next: true, can_prev: true, can_seek: true, sources: 1 });
        st.tasks = (0..7).map(|i| vitral_core::tasks::Task { id: format!("app{i}"), windows: vec![i], pinned: false }).collect();
        (Ctx { apps: 0, monitor: 1, w, h }, st)
    }
    #[test]
    fn quick_settings_never_overlap_and_stay_on_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1280.0, 620.0)] {
            let ctx = Ctx { apps: 0, monitor: 1, w, h };
            for from in [rect(w - 300.0, 10.0, 280.0, 36.0), rect(w - 300.0, h - 48.0, 280.0, 40.0), rect(18.0, 10.0, 280.0, 36.0)] {
                let rows: [&[(f32, f32)]; 2] = [&[(127.0, 44.0); 2], &[(46.0, 46.0); 4]];
                let shut = column(ctx, from, &[(262.0, 44.0); 5], &rows, None);
                for open in 0..5 {
                    // Far more than there is room for.
                    let mut pieces = [(262.0, 44.0); 5];
                    pieces[open] = (400.0, 3000.0);
                    let all = column(ctx, from, &pieces, &rows, Some(open));
                    assert_eq!(all.len(), 11);
                    assert!(all[open].h > 200.0, "{:?}", all[open]);
                    assert!(all[..6].windows(2).all(|p| p[1].y >= p[0].bottom() + GAP - 0.1));
                    assert!(all[7].y >= all[5].bottom() + GAP - 0.1);
                    assert!([&all[5..7], &all[7..]].iter().all(|r| r.windows(2).all(|p| p[1].x >= p[0].right() + GAP - 0.1 && p[1].y == p[0].y)));
                    assert!(all.iter().chain(&shut).all(|r| r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN + 0.1));
                    // The bar stays free.
                    assert!(all.iter().chain(&shut).all(|r| r.bottom() <= from.y || r.y >= from.bottom()));
                }
            }
        }
    }
    fn places(st: &State, ctx: &mut Ctx) -> impl Fn(Island) -> Option<Rect> {
        let v = islands(st, &Gfx::fonts().unwrap(), ctx, None);
        for (i, r) in &v {
            // Only the dock reaches below the screen, with the lower half of its glass.
            assert!(r.x >= 0.0 && r.right() <= ctx.w && r.y >= 0.0 && (*i == Island::Apps || r.bottom() <= ctx.h), "{i:?} {r:?}");
            for (o, q) in v.iter().filter(|x| x.0 != *i) {
                assert!(r.right() <= q.x || q.right() <= r.x || r.bottom() <= q.y || q.bottom() <= r.y, "{i:?} lies on {o:?}");
            }
        }
        move |i| v.iter().find(|x| x.0 == i).map(|x| x.1)
    }

    #[test]
    fn a_line_of_the_song_moves_no_other_island() {
        let sh = Gfx::fonts().unwrap();
        for (w, h) in [(1024.0, 700.0), (1920.0, 1080.0), (2560.0, 1440.0)] {
            for kind in 0..3 {
                let (mut ctx, mut st) = screen(w, h);
                match kind {
                    1 => st.wide = vec![1],
                    2 => st.main = 2,
                    _ => {}
                }
                let before = islands(&st, &sh, &mut ctx, None);
                st.lyrics = vitral_core::lyrics::parse("[00:00.00] when the evening opened like a door and nobody asked us where we were going");
                assert_eq!(islands(&st, &sh, &mut ctx, None), before, "it was not asked for");
                st.cfg.widgets.island = true;
                let get = places(&st, &mut ctx);
                for (i, r) in &before {
                    let now = get(*i).unwrap();
                    if *i == Island::Pill {
                        assert!(now.w >= r.w && (w < 1900.0 || now.w > r.w + 60.0), "{w} {kind} {r:?} {now:?}");
                    } else {
                        assert_eq!(now, *r);
                    }
                }
                st.track.as_mut().unwrap().playing = false;
                assert_eq!(get(Island::Clock), before.iter().find(|p| p.0 == Island::Clock).map(|p| p.1));
                assert_eq!(bar::line_width(&st, &sh), None);
            }
        }
    }
    #[test]
    fn a_long_notice_unrolls_where_it_is() {
        use crate::state::{Toast, To};
        let sh = Gfx::fonts().unwrap();
        for wide in [vec![], vec![1]] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.wide = wide;
            let body = "Something that is far too long for one line. ".repeat(6);
            let note = vitral_platform::notify::Note { id: 1, app: "Mail".into(), aumid: "Mail".into(), title: "Somebody".into(), body, at: 0, face: None, link: None };
            st.toast = Some(Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: To::Sender });
            let before = islands(&st, &sh, &mut ctx, None);
            st.unrolled = Some(2);
            assert_eq!(islands(&st, &sh, &mut ctx, None), before, "another screen");
            st.unrolled = Some(1);
            for ((i, a), (_, b)) in before.iter().zip(islands(&st, &sh, &mut ctx, None)) {
                if *i != Island::Pill {
                    assert_eq!(*a, b);
                    continue;
                }
                // Only the side away from the edge of the screen moves.
                let low = edge_at(ctx, a.cy()) == Edge::Bottom;
                assert!((a.x, a.w) == (b.x, b.w) && b.h > a.h + 30.0 && if low { a.bottom() == b.bottom() } else { a.y == b.y }, "{a:?} {b:?}");
            }
            st.toast.as_mut().unwrap().note.body = "Short".into();
            let short = islands(&st, &sh, &mut ctx, None);
            st.unrolled = None;
            assert_eq!(islands(&st, &sh, &mut ctx, None), short);
        }
    }
    #[test]
    fn windows_side_by_side_leave_the_islands_their_room() {
        let (_, mut st) = screen(1920.0, 1080.0);
        st.cfg.general.tiles_top = true;
        for reserve in [true, false] {
            st.cfg.bar.reserve_space = reserve;
            assert_eq!((taken(&st, 1), taken(&st, 2)), ((0.0, STRIP), (0.0, STRIP)));
        }
        st.cfg.general.tiles_top = false;
        assert_eq!((taken(&st, 1), taken(&st, 2)), ((HEAD, STRIP), (0.0, STRIP)));
        // Beside the taskbar of Windows they stay at the top, whatever was chosen for the dock.
        st.cfg.general.replace_taskbar = false;
        for top in [true, false] {
            st.cfg.general.tiles_top = top;
            assert_eq!((taken(&st, 1), taken(&st, 2)), ((HEAD, 0.0), (0.0, 0.0)));
        }
        st.cfg.bar.hide = Hide::Always;
        assert_eq!(taken(&st, 1), (HEAD, 0.0), "that is for the dock alone");
        st.cfg.general.replace_taskbar = true;
        assert_eq!((taken(&st, 1), taken(&st, 2)), ((HEAD, 0.0), (0.0, 0.0)));
        st.cfg.general.replace_taskbar = false;
        (st.cfg.bar.hide, st.cfg.general.only) = (Hide::Never, true);
        assert_eq!(taken(&st, 1), (0.0, 0.0));
    }
    #[test]
    fn nothing_lies_on_the_bar_of_windows() {
        let sh = Gfx::fonts().unwrap();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        assert!(islands(&st, &sh, &mut ctx, None).iter().any(|p| p.0 == Island::Apps));
        st.cfg.general.replace_taskbar = false;
        for wide in [false, true] {
            st.wide = if wide { vec![1] } else { vec![] };
            let all = islands(&st, &sh, &mut ctx, None);
            assert!(!all.is_empty() && all.iter().all(|p| p.1.bottom() < 200.0), "{all:?}");
        }
        // Over a maximised window they leave.
        assert!(aside(&st, 1) && hidden(&st, 1, Edge::Top) && !reserves(&st) && !aside(&st, 2));
        // Or it begins below them.
        st.cfg.bar.maximised = Maximised::Below;
        assert!(reserves(&st) && !aside(&st, 1) && islands(&st, &sh, &mut ctx, None).iter().any(|p| p.1.right() > 1920.0 - BUTTONS));
        let (edge, h) = strip(&st, 1).unwrap();
        assert!(edge == Edge::Top && islands(&st, &sh, &mut ctx, None).iter().all(|p| p.1.bottom() <= h));
        st.main = 2;
        assert!(islands(&st, &sh, &mut ctx, None).is_empty() && strip(&st, 1).is_none());
        st.cfg.general.only = true;
        assert_eq!(strip(&st, 2), None);
        (st.cfg.general.only, st.cfg.general.replace_taskbar) = (false, true);
        assert_eq!(strip(&st, 1), Some((Edge::Bottom, STRIP)));
        st.cfg.bar.maximised = Maximised::Aside;
        assert!(!aside(&st, 1));
    }
    #[test]
    fn a_window_is_pulled_by_its_sides() {
        let ctx = Ctx { apps: 0, monitor: 1, w: 1600.0, h: 900.0 };
        let r = rect(300.0, 100.0, 880.0, 620.0);
        assert_eq!([side(r, 700.0, 400.0), side(r, 303.0, 400.0), side(r, 1178.0, 710.0), side(r, 700.0, 102.0)], [None, Some((-1, 0)), Some((1, 1)), Some((0, -1))]);
        let pull = |e, by| stretched(ctx, r, e, by, (700.0, 536.0));
        assert_eq!(pull((1, 1), (50.0, 40.0)), rect(300.0, 100.0, 930.0, 660.0));
        // The other side stays where it is, also when it cannot get any smaller.
        assert_eq!(pull((-1, 0), (400.0, 9.0)), rect(480.0, 100.0, 700.0, 620.0));
        assert_eq!(pull((-1, -1), (-900.0, -900.0)), rect(MARGIN, MARGIN, 1180.0 - MARGIN, 720.0 - MARGIN));
        assert_eq!(pull((1, 1), (9e3, 9e3)), rect(300.0, 100.0, 1300.0 - MARGIN, 800.0 - MARGIN));
    }
    #[test]
    fn the_main_screen_has_a_row_at_the_top() {
        for (w, h) in [(2560.0, 1440.0), (1920.0, 1080.0), (1366.0, 768.0)] {
            let (mut ctx, st) = screen(w, h);
            let at = places(&st, &mut ctx);
            assert_eq!(ctx.apps, 7);
            let (user, music, cpu) = (at(Island::User).unwrap(), at(Island::Pill).unwrap(), at(Island::Cpu).unwrap());
            let (clock, menu, apps) = (at(Island::Clock).unwrap(), at(Island::Status).unwrap(), at(Island::Apps).unwrap());
            assert_eq!((user.x, user.y, user.h), (18.0, 10.0, 36.0));
            assert!((music.cx() - w / 2.0).abs() <= 1.0 && at(Island::Gear).unwrap().right() == w - 18.0 && menu.right() == w - 18.0 - 36.0 - 23.0);
            assert_eq!(apps.y, h - 56.0);
            assert!(clock.x == user.right() + 23.0 && cpu.x == clock.right() + 23.0 && music.x > cpu.right());
        }
    }
    #[test]
    fn over_a_maximised_window_it_is_all_beside_the_apps() {
        let (mut ctx, mut st) = screen(2560.0, 1440.0);
        st.wide = vec![1];
        let at = places(&st, &mut ctx);
        assert!(at(Island::User).is_none() && at(Island::Cpu).is_none());
        let (music, clock, menu) = (at(Island::Pill).unwrap(), at(Island::Clock).unwrap(), at(Island::Status).unwrap());
        assert_eq!(music, rect(18.0, 1392.0, 228.0, 40.0));
        assert!(menu.right() + GAP == clock.x && clock.right() == 2542.0 && menu.bottom() == 1432.0);
        // Another screen has its clock at the very end, and nothing else as long as the tray is empty.
        ctx.monitor = 2;
        let at = places(&st, &mut ctx);
        assert!(at(Island::Clock).unwrap().right() == 2542.0 && at(Island::Status).is_none());
    }
    #[test]
    fn a_swipe_sends_them_up_and_down_over_a_maximised_window() {
        let sh = Gfx::fonts().unwrap();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let desk = islands(&st, &sh, &mut ctx, None);
        st.wide = vec![1];
        let sent = islands(&st, &sh, &mut ctx, None);
        assert_eq!((swipe(&st, 1), swipe(&st, 2)), (Some(false), None));
        st.cfg.bar.stand = Stand::Top;
        let now = islands(&st, &sh, &mut ctx, None);
        let kinds = |v: &[(Island, Rect)]| {
            let mut k: Vec<_> = v.iter().map(|p| p.0 as u8).collect();
            k.sort();
            k
        };
        // The same ones at the top and beside the apps, whatever was chosen: a swipe makes none come or go.
        assert!(kinds(&now) == kinds(&sent) && now.iter().all(|p| p.0 == Island::Apps || p.1.y == TOP && p.1.right() <= 1920.0 - BUTTONS), "{now:?}");
        assert!(!both(&st, 1) && swipe(&st, 1) == Some(true) && swipe(&st, 2).is_none());
        // Those that stand beside the apps on the desktop go up with the others.
        st.cfg.bar.below = vec![Island::Pill];
        assert!(places(&st, &mut ctx)(Island::Pill).unwrap().y == TOP);
        st.cfg.bar.below.clear();
        // Moved there, the desktop keeps its own places.
        let moved = Held { island: Island::Clock, monitor: 1, x: 300.0, y: None, was: now.iter().map(|p| (p.0, p.1.x)).collect(), down: true };
        let (name, list) = keep(&st, &islands(&st, &sh, &mut ctx, Some(&moved)), ctx, Mode::Top, Island::Clock);
        assert_eq!(name, "over");
        st.cfg.bar.places.insert(name, list);
        assert!((places(&st, &mut ctx)(Island::Clock).unwrap().x - 300.0).abs() < 1.0);
        st.cfg.bar.stand = Stand::Dock;
        assert!(islands(&st, &sh, &mut ctx, None) == sent && !both(&st, 1) && swipe(&st, 1) == Some(false));
        st.wide.clear();
        assert!(islands(&st, &sh, &mut ctx, None) == desk && swipe(&st, 1).is_none());
        // Windows side by side and the taskbar of Windows have their own rules. What the dock does is not one.
        (st.wide, st.cfg.bar.stand, st.kept_low) = (vec![1], Stand::Top, vec![1]);
        assert!(islands(&st, &sh, &mut ctx, None) == sent && swipe(&st, 1).is_none());
        st.kept_low.clear();
        for hide in Hide::ALL {
            st.cfg.bar.hide = *hide;
            assert!(over(&st, 1) && swipe(&st, 1) == Some(true), "{hide:?}");
        }
        st.cfg.general.replace_taskbar = false;
        assert!(!over(&st, 1) && aside(&st, 1) && swipe(&st, 1).is_none());
    }
    #[test]
    fn what_hides_the_dock_leaves_the_islands_alone() {
        let (_, mut st) = screen(1920.0, 1080.0);
        let all = |st: &State| [(1, Edge::Top), (1, Edge::Bottom), (2, Edge::Bottom)].map(|(m, e)| hidden(st, m, e));
        st.cfg.bar.hide = Hide::Always;
        for s in Stand::ALL {
            st.cfg.bar.stand = *s;
            st.wide.clear();
            assert_eq!(all(&st), [false, true, true], "the desktop keeps its islands");
            st.wide = vec![1];
            assert_eq!(all(&st), [*s == Stand::Hidden, true, true]);
        }
        st.cfg.bar.hide = Hide::Never;
        assert_eq!(all(&st), [true, false, false]);
        // Beside the taskbar of Windows there is no dock to hide.
        (st.cfg.bar.hide, st.cfg.general.replace_taskbar) = (Hide::Always, false);
        st.cfg.bar.maximised = Maximised::Below;
        assert_eq!(all(&st), [false; 3]);
    }
    #[test]
    fn a_maximised_window_has_the_islands_chosen_for_it() {
        let usual = [Island::Pill, Island::Clock, Island::Status, Island::Apps];
        for (w, h) in [(2560.0, 1440.0), (1920.0, 1080.0), (1366.0, 768.0), (1024.0, 700.0)] {
            for below in [vec![], vec![Island::Pill]] {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.below = below;
                let desk = islands(&st, &Gfx::fonts().unwrap(), &mut ctx, None);
                for i in Island::ALL {
                    st.cfg.bar.put(*i, true, matches!(i, Island::User | Island::Cpu | Island::Clock | Island::Pill));
                }
                assert_eq!(islands(&st, &Gfx::fonts().unwrap(), &mut ctx, None), desk, "the desktop stays");
                st.wide = vec![1];
                for top in [Stand::Dock, Stand::Top] {
                    st.cfg.bar.stand = top;
                    let at = places(&st, &mut ctx);
                    assert!(usual.iter().all(|i| at(*i).is_some()) && at(Island::Gear).is_none() && ctx.apps > 0, "{w} {top:?}");
                    assert!(w < 1900.0 || at(Island::User).is_some() && at(Island::Cpu).is_some() && ctx.apps >= LEAST_APPS, "{w} {top:?} {}", ctx.apps);
                }
                // The music can stay away, but not what there is to tell.
                st.cfg.bar.put(Island::Pill, true, false);
                assert!(places(&st, &mut ctx)(Island::Pill).is_none());
                st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
                assert!(places(&st, &mut ctx)(Island::Pill).is_some());
            }
        }
    }
    #[test]
    fn a_swipe_is_quick_and_upright() {
        let ms = std::time::Duration::from_millis;
        assert!(swiped(0.0, 60.0, ms(120), true) && swiped(-20.0, -300.0, ms(250), false));
        // The wrong way, a click that slipped, something carried, and one that goes sideways.
        for (dx, dy, t) in [(0.0, -60.0, 120), (3.0, 12.0, 90), (0.0, 400.0, 700), (200.0, 60.0, 120)] {
            assert!(!swiped(dx, dy, ms(t), true), "{dx} {dy} {t}");
        }
    }
    #[test]
    fn all_of_it_can_be_at_the_bottom() {
        for (w, h) in [(2560.0, 1440.0), (1920.0, 1080.0), (1366.0, 768.0), (1024.0, 700.0)] {
            let (mut ctx, mut st) = screen(w, h);
            st.cfg.bar.below = Island::ALL.iter().copied().filter(|i| *i != Island::Apps).collect();
            for wide in [vec![], vec![1]] {
                st.wide = wide;
                let at = places(&st, &mut ctx);
                let all = [Island::User, Island::Cpu, Island::Pill, Island::Apps, Island::Status, Island::Gear, Island::Clock];
                // They stand in this order, and only small screens leave some out.
                let there: Vec<_> = all.iter().filter_map(|i| at(*i)).collect();
                assert!(there.iter().all(|r| r.y > h - 80.0) && there.windows(2).all(|r| r[0].right() + GAP <= r[1].x + 0.1), "{w} {there:?}");
                assert!(w < 1900.0 || there.len() == all.len(), "{w} {there:?}");
                assert!([Island::Pill, Island::Apps, Island::Status, Island::Clock].iter().all(|i| at(*i).is_some()) && ctx.apps > 0, "{w} {}", ctx.apps);
            }
            // What is dragged there is kept apart from the places at the top.
            assert_eq!(mode(&st, ctx, Island::Clock).name(), "foot");
            // The taskbar of Windows is not to be covered.
            st.cfg.general.replace_taskbar = false;
            assert_eq!(edge(&st, ctx, Island::Clock), Edge::Top);
        }
    }
    #[test]
    fn each_island_has_its_own_edge() {
        let sh = Gfx::fonts().unwrap();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let before = islands(&st, &sh, &mut ctx, None);
        let was: Vec<_> = before.iter().filter(|p| p.0 != Island::Apps).map(|p| (p.0, p.1.x)).collect();
        // On its way down the music is where the pointer has it, and nothing else moves.
        let mut held = Held { island: Island::Pill, monitor: 1, x: 300.0, y: Some(500.0), was, down: false };
        st.carried = Some((Island::Pill, false));
        let now = islands(&st, &sh, &mut ctx, Some(&held));
        assert_eq!(now.len(), before.len());
        for (i, r) in &now {
            let old = before.iter().find(|p| p.0 == *i).unwrap().1;
            assert!(if *i == Island::Pill { (r.x, r.y) == (300.0, 500.0) } else { *r == old }, "{i:?} {r:?} {old:?}");
        }
        // Let go at the bottom it stays there, and those at the top stay as well.
        (held.y, st.carried) = (None, Some((Island::Pill, true)));
        let now = islands(&st, &sh, &mut ctx, Some(&held));
        for m in [Mode::Top, Mode::Foot] {
            st.cfg.bar.places.insert(m.name().into(), super::places(&now, ctx, m));
        }
        st.cfg.bar.below = vec![Island::Pill];
        st.carried = None;
        let at = places(&st, &mut ctx);
        assert!(at(Island::Pill).unwrap().y > 1000.0 && at(Island::Pill).unwrap().right() < at(Island::Apps).unwrap().x);
        for i in [Island::User, Island::Clock, Island::Cpu, Island::Status, Island::Gear] {
            assert_eq!(at(i).unwrap(), before.iter().find(|p| p.0 == i).unwrap().1, "{i:?}");
        }
        // Over a maximised window the most important join it.
        st.wide = vec![1];
        let at = places(&st, &mut ctx);
        assert!([Island::Pill, Island::Clock, Island::Status].iter().all(|i| at(*i).unwrap().y > 1000.0) && at(Island::Cpu).is_none());
        // The clock and the menu are where they always are then, and the music where it was put, all of them at rest.
        let music = at(Island::Pill).unwrap();
        st.cfg.bar.below.clear();
        let alone = places(&st, &mut ctx);
        assert!([Island::Clock, Island::Status].iter().all(|i| at(*i) == alone(*i)) && alone(Island::Pill).unwrap().x == 18.0);
        st.cfg.bar.below = vec![Island::Pill];
        st.wide.clear();
        assert_eq!(places(&st, &mut ctx)(Island::Pill).unwrap(), music);
        // Whoever moves the clock over that window moves neither the music nor what is kept of it.
        st.wide = vec![1];
        let now = islands(&st, &sh, &mut ctx, None);
        let held = Held { island: Island::Clock, monitor: 1, x: 1400.0, y: None, was: now.iter().map(|p| (p.0, p.1.x)).collect(), down: true };
        let now = islands(&st, &sh, &mut ctx, Some(&held));
        let (name, list) = keep(&st, &now, ctx, Mode::Foot, Island::Clock);
        assert!(name == "strip" && list.iter().all(|p| p.island != Island::Pill));
        st.cfg.bar.places.insert(name, list);
        let at = places(&st, &mut ctx);
        assert!(at(Island::Pill).unwrap() == music && (at(Island::Clock).unwrap().x - 1400.0).abs() < 1.0);
        // On the other screens it is as always.
        st.cfg.bar.below = vec![Island::Cpu];
        ctx.monitor = 2;
        assert!(places(&st, &mut ctx)(Island::Cpu).is_none());
    }
    #[test]
    fn a_row_lets_go_without_a_jump() {
        let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        let y = |cy: f32| pulled(ctx, cy, 36.0).1.unwrap_or(if cy < 540.0 { TOP } else { 1080.0 - FOOT - 36.0 });
        assert_eq!((pulled(ctx, 40.0, 36.0), pulled(ctx, 1050.0, 36.0)), ((Edge::Top, None), (Edge::Bottom, None)));
        assert_eq!(pulled(ctx, 400.0, 36.0), (Edge::Top, Some(382.0)));
        for n in 0..1080 {
            assert!((y(n as f32 + 1.0) - y(n as f32)).abs() <= 2.01, "{n}");
        }
    }
    #[test]
    fn an_island_stays_where_it_is_put() {
        let sh = Gfx::fonts().unwrap();
        for wide in [false, true] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.places.clear();
            st.wide = if wide { vec![1] } else { vec![] };
            let mode = mode(&st, ctx, Island::Pill);
            let before = islands(&st, &sh, &mut ctx, None);
            let x = |v: &[(Island, Rect)], i: Island| v.iter().find(|p| p.0 == i).unwrap().1.x;
            // The music to an empty place on the right: it stays there, and nothing else moves.
            let to = if wide { 1300.0 } else { 1200.0 };
            let held = Held { island: Island::Pill, monitor: 1, x: to, y: None, was: before.iter().map(|p| (p.0, p.1.x)).collect(), down: false };
            let now = islands(&st, &sh, &mut ctx, Some(&held));
            assert_eq!(x(&now, Island::Pill), to);
            st.cfg.bar.places.insert(mode.name().into(), super::places(&now, ctx, mode));
            let after = islands(&st, &sh, &mut ctx, None);
            assert_eq!(x(&after, Island::Pill), to);
            assert_eq!(x(&after, Island::Clock), x(&before, Island::Clock));
            // Onto the clock: beside it, and both are there.
            let held = Held { x: x(&after, Island::Clock) + 5.0, was: after.iter().map(|p| (p.0, p.1.x)).collect(), ..held };
            st.cfg.bar.places.insert(mode.name().into(), super::places(&islands(&st, &sh, &mut ctx, Some(&held)), ctx, mode));
            let at = places(&st, &mut ctx);
            assert!(at(Island::Pill).is_some() && at(Island::Clock).is_some());
            // Let go near the clock it joins it, on either side.
            for side in [-1.0, 1.0] {
                let clock = at(Island::Clock).unwrap();
                let w = at(Island::Pill).unwrap().w;
                let to = if side < 0.0 { clock.x - GAP - w - 30.0 } else { clock.right() + GAP + 30.0 };
                let mut all = vec![(Island::Clock, clock), (Island::Pill, rect(to, clock.y, w, clock.h))];
                couple(&mut all, Island::Pill, ctx, mode);
                assert_eq!(all[1].1.x, to - side * 30.0);
                let kept = super::places(&all, ctx, mode);
                assert_eq!(kept.iter().filter(|p| p.end == End::Middle).count(), if wide { 0 } else { 2 });
                if !wide {
                    let mut st = State::new(st.cfg.clone(), st.look.clone());
                    st.main = 1;
                    st.track = None;
                    st.cfg.bar.places.insert(mode.name().into(), kept);
                    // Without music the clock is still in the middle.
                    assert!((places(&st, &mut ctx)(Island::Clock).unwrap().cx() - ctx.w / 2.0).abs() <= 1.0);
                }
            }
            // It survives being written down.
            st.cfg.repair();
            assert_eq!(vitral_core::config::Config::parse(&toml_of(&st.cfg)).bar.places, st.cfg.bar.places);
        }
    }
    fn toml_of(c: &vitral_core::config::Config) -> String {
        let f = std::env::temp_dir().join(format!("vitral-places-{}.toml", std::process::id()));
        c.save(&f).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        let _ = std::fs::remove_file(f);
        t
    }
    #[test]
    fn both_sides_can_be_made_alike() {
        let ctx = Ctx { apps: 0, monitor: 1, w: 1000.0, h: 600.0 };
        let r = |x: f32, w: f32| rect(x, 10.0, w, 36.0);
        // Almost as far from the right edge as the clock is from the left one.
        let mut all = vec![(Island::Clock, r(200.0, 100.0)), (Island::Pill, r(706.0, 100.0))];
        let (gaps, left, right) = free(&all, ctx, Mode::Top);
        assert_eq!((gaps, left, right), (vec![(0.0, 200.0), (300.0, 706.0), (806.0, 1000.0)], 400.0, 400.0));
        couple(&mut all, Island::Pill, ctx, Mode::Top);
        assert_eq!(all[1].1.x, 700.0);
        // Halfway between two others.
        let mut all = vec![(Island::Clock, r(100.0, 100.0)), (Island::Pill, r(395.0, 50.0)), (Island::Cpu, r(630.0, 100.0))];
        couple(&mut all, Island::Pill, ctx, Mode::Top);
        assert_eq!(all[1].1.cx(), 415.0);
        assert_eq!(inside(ctx, (900.0, -50.0), (300.0, 200.0)), rect(692.0, 8.0, 300.0, 200.0));
    }
    #[test]
    fn the_bar_can_look_after_itself() {
        // Two at either end, and what is left in the middle, as far from one end as from the other.
        let sizes = [36.0, 210.0, 228.0, 124.0, 220.0, 36.0];
        let x = spread(Balance::Sides, &sizes, 2560.0);
        let (l, r) = (x[1] + sizes[1], x[4]);
        assert_eq!((x[0], x[5] + sizes[5]), (SIDE, 2560.0 - SIDE));
        assert!(((x[2] - l) - (r - x[3] - sizes[3])).abs() <= 1.0 && x[1] == SIDE + 36.0 + GAP && x[3] == x[2] + 228.0 + GAP);
        let x = spread(Balance::Even, &sizes, 2560.0);
        let gaps: Vec<_> = (0..5).map(|i| x[i + 1] - x[i] - sizes[i]).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() <= 1.0) && x[0] == SIDE);
        let x = spread(Balance::Center, &sizes, 2560.0);
        assert!((x[0] - (2560.0 - x[5] - sizes[5])).abs() <= 1.0 && x[1] == x[0] + 36.0 + GAP);
        assert_eq!((spread(Balance::Sides, &[], 100.0).len(), spread(Balance::Sides, &[50.0], 100.0)), (0, vec![25.0]));

        // On a bar: where it has put them is kept when the user goes on by hand.
        let sh = Gfx::fonts().unwrap();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        for how in [Balance::Sides, Balance::Even, Balance::Center] {
            st.cfg.bar.balance = how;
            st.cfg.bar.places.clear();
            let before = islands(&st, &sh, &mut ctx, None);
            st.cfg.bar.places.insert("top".into(), super::places(&before, ctx, Mode::Top));
            st.cfg.bar.balance = Balance::Free;
            let sorted = |mut v: Vec<(Island, Rect)>| {
                v.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
                v.into_iter().map(|p| (p.0, p.1.x)).collect::<Vec<_>>()
            };
            let (was, is) = (sorted(before), sorted(islands(&st, &sh, &mut ctx, None)));
            assert!(was.iter().zip(&is).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() <= 1.0), "{how:?} {was:?} {is:?}");
        }
        // Further into a menu: on the side where there is room.
        let ctx = Ctx { apps: 0, monitor: 1, w: 1000.0, h: 600.0 };
        assert_eq!(beside(ctx, rect(100.0, 80.0, 200.0, 32.0), (180.0, 90.0)), rect(304.0, 73.0, 180.0, 90.0));
        assert_eq!(beside(ctx, rect(750.0, 560.0, 200.0, 32.0), (180.0, 90.0)), rect(566.0, 502.0, 180.0, 90.0));
    }
    #[test]
    fn many_apps_leave_room_for_the_rest() {
        let (mut ctx, mut st) = screen(1366.0, 768.0);
        (st.wide, st.main) = (vec![1], 1);
        st.tasks = (0..40).map(|i| vitral_core::tasks::Task { id: format!("app{i}"), windows: vec![], pinned: true }).collect();
        let at = places(&st, &mut ctx);
        assert!(ctx.apps < 40 && at(Island::Pill).is_some() && at(Island::Status).is_some());
        // Without music its island stays, unless it was taken off the bar.
        st.track = None;
        assert!(places(&st, &mut ctx)(Island::Pill).is_some());
        st.cfg.bar.without = vec![vitral_core::config::Part::Music];
        assert!(places(&st, &mut ctx)(Island::Pill).is_none());
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let ctx = screen(1366.0, 768.0).0;
        for x in [0.0, 700.0, 1366.0] {
            let r = above(ctx, rect(x, 725.0, 40.0, 30.0), (400.0, 600.0), 8.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() == 712.0);
            let r = above(ctx, rect(x, 14.0, 40.0, 30.0), (400.0, 600.0), 8.0);
            assert_eq!(r.y, 54.0);
            let r = at(ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}

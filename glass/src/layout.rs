//! Where the widget draws its pills, in CSS px (mirrors src/widgets/ontop.css), and the shapes of Seelen's own windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pill { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub top: f32, pub bottom: f32 }

/// The pills inside the widget's window: menu below; above it music and clock, or a wide clock when nothing plays.
/// A secondary screen with no room beside its dock has only the clock.
pub fn stack(x: f32, y: f32, w: f32, h: f32, playing: bool) -> Vec<Pill> {
    let (x, y, w, h) = (x + 14., y + 14., w - 28., h - 28.); // room for the shadow
    let pill = |x, y, w| Pill { x, y, w, h: 40., top: 99., bottom: 99. };
    let mut v = vec![pill(x, y + h - 40., w)];
    if h < 80. { return v }
    if playing { v.push(pill(x + w - 118., y, 118.)); v.push(pill(x, y, w - 126.)) } else { v.push(pill(x, y, w)) }
    v
}

/// The pills of the strip beside the dock, as the widget tells them ("x,width;x,width"). `y`: the window's top.
pub fn row(told: &str, y: f32) -> Vec<Pill> {
    told.split(';').filter_map(|p| { let (x, w) = p.split_once(',')?; Some(Pill { x: x.parse().ok()?, y: y + 14., w: w.parse().ok().filter(|w| *w >= 40.)?, h: 40., top: 99., bottom: 99. }) }).collect()
}

/// A shape found in the picture of a Seelen window, in px of it. `clear`: its background lets the glass be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Island { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32, pub radius: f32, pub clear: bool }

/// Shapes along the row `mid` of a picture with clear gaps.
pub fn islands(w: i32, h: i32, mid: i32, alpha: impl Fn(i32, i32) -> u8) -> Vec<Island> {
    let solid = |x, y| alpha(x, y) > 40;
    let (mut v, mut x) = (Vec::new(), 0);
    while x < w {
        if !solid(x, mid) { x += 1; continue }
        let left = x;
        while x < w && solid(x, mid) { x += 1 }
        if x - left < (h - mid) * 2 / 3 { continue }
        let (c, mut top, mut bottom) = ((left + x) / 2, mid, mid);
        while top > 0 && solid(c, top - 1) { top -= 1 }
        while bottom < h && solid(c, bottom) { bottom += 1 }
        // on its first row a circle of radius r starts r - sqrt(r) px in
        let start = (left..c).find(|x| solid(*x, top)).unwrap_or(c) - left;
        let radius = if start == 0 { 0. } else { start as f32 + (start as f32).sqrt() + 0.5 };
        v.push(Island { left, top, right: x, bottom, radius, clear: alpha((left + 4).min(c), mid) < 250 });
    }
    v
}

/// The dock's new shapes, given the ones it had. The app under the mouse grows out of the dock: with the sides where they
/// were, a higher top or a sharper corner is that icon and not the dock.
pub fn steady(old: &[Island], mut new: Vec<Island>) -> Vec<Island> {
    for p in &mut new {
        if let Some(o) = old.iter().find(|o| (o.left, o.right, o.bottom) == (p.left, p.right, p.bottom) && o.top >= p.top) { (p.top, p.radius) = (o.top, o.radius.max(p.radius)) }
    }
    new
}

/// Which of our always-on-top windows lie under a normal app, the backmost first: raised in that order they keep their own.
/// `order`: front to back, whether each window is (ours and always on top, a normal app).
pub fn sunk(order: &[(bool, bool)]) -> Vec<usize> {
    let Some(app) = order.iter().position(|w| w.1) else { return vec![] };
    (app..order.len()).rev().filter(|n| order[*n].0).collect()
}

#[test]
fn only_what_sank_goes_up() {
    let (bar, app, other) = ((true, false), (false, true), (false, false));
    assert!(sunk(&[bar, bar, other, app, other]).is_empty() && sunk(&[bar]).is_empty());
    assert_eq!(sunk(&[bar, app, bar, other, bar]), [4, 2]);
}
#[test]
fn a_grown_icon_is_not_the_dock() {
    let dock = Island { left: 900, top: 197, right: 1300, bottom: 253, radius: 26., clear: true };
    let grown = Island { top: 189, radius: 12., ..dock };
    assert_eq!(steady(&[dock], vec![grown]), [dock]);
    assert_eq!(steady(&[grown], vec![dock]), [dock]); // first seen with the mouse on it
    let wider = Island { right: 1348, ..grown };
    assert_eq!(steady(&[dock], vec![wider]), [wider]);
}
#[test]
fn stacks() {
    let v = stack(0., 0., 382., 116., true);
    assert_eq!((v[0].x, v[0].y, v[0].w), (14., 62., 354.));
    assert_eq!((v[1].x, v[1].y, v[1].w), (250., 14., 118.));
    assert_eq!((v[2].x, v[2].w), (14., 228.));
    assert_eq!(stack(0., 0., 382., 116., false)[1].w, 354.);
    let at = |v: Vec<Pill>| v.iter().map(|p| (p.x, p.w)).collect::<Vec<_>>();
    assert_eq!(at(row("18,228;2062.5,118", 1378.)), [(18., 228.), (2062.5, 118.)]);
    assert!(row("", 0.).is_empty() && row("1,2;x", 0.).is_empty());
    assert_eq!(at(stack(0., 0., 146., 68., true)), [(14., 118.)]); // a secondary screen
}
#[test]
fn finds_a_dock_with_one_app() { // 56 px high at the bottom of a much taller window
    let v = islands(1920, 253, 225, |x, y| if y >= 197 && (932..988).contains(&x) { 76 } else { 0 });
    assert_eq!(v.iter().map(|p| (p.left, p.top, p.right, p.bottom)).collect::<Vec<_>>(), [(932, 197, 988, 253)]);
}
#[test]
fn finds_islands() {
    let a = |x: i32, y: i32| if (14..42).contains(&y) && ((26..288).contains(&x) || (900..1100).contains(&x) || x == 500) { 76 } else { 0 };
    let v = islands(1200, 56, 28, a);
    assert_eq!(v.iter().map(|p| (p.left, p.top, p.right, p.bottom, p.clear)).collect::<Vec<_>>(), [(26, 14, 288, 42, true), (900, 14, 1100, 42, true)]);
    assert!(islands(1200, 56, 28, |_, _| 0).is_empty());
    for r in [14f32, 22., 28., 35.] { // a panel with round corners
        let round = |x: i32, y: i32| {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = ((r - px).max(px - (320. - r)).max(0.), (r - py).max(py - (500. - r)).max(0.));
            if dx.hypot(dy) <= r { 255 } else { 0 }
        };
        let p = islands(320, 500, 250, round)[0];
        assert!((p.radius - r).abs() < 2. && !p.clear, "{r}: {p:?}");
    }
}

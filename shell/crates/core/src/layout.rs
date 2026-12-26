//! Arithmetic of places on a screen.

use crate::{rect, Rect};

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Puts things side by side between `lo` and `hi`: each as near as can be to where it wants to be, in the
/// order of their middles. `want`: left edge and width. `None` when there is no room for all of them.
pub fn side_by_side(want: &[(f32, f32)], lo: f32, hi: f32, gap: f32) -> Option<Vec<f32>> {
    let all = want.iter().map(|w| w.1 + gap).sum::<f32>() - gap;
    if !want.is_empty() && all > hi - lo + 0.01 {
        return None;
    }
    let mut order: Vec<usize> = (0..want.len()).collect();
    order.sort_by(|a, b| (want[*a].0 + want[*a].1 / 2.0).total_cmp(&(want[*b].0 + want[*b].1 / 2.0)));
    let mut x: Vec<f32> = want.iter().map(|w| w.0).collect();
    let mut from = lo;
    for &i in &order {
        x[i] = x[i].max(from);
        from = x[i] + want[i].1 + gap;
    }
    let mut to = hi;
    for &i in order.iter().rev() {
        x[i] = x[i].min(to - want[i].1);
        to = x[i] - gap;
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neighbours_make_room_and_nothing_leaves() {
        let f = |w: &[(f32, f32)]| side_by_side(w, 10.0, 110.0, 5.0);
        // What fits stays exactly where it is.
        assert_eq!(f(&[(20.0, 10.0), (60.0, 10.0)]), Some(vec![20.0, 60.0]));
        assert_eq!(f(&[(20.0, 20.0), (25.0, 20.0)]), Some(vec![20.0, 45.0]));
        assert_eq!(f(&[(95.0, 20.0), (100.0, 20.0), (0.0, 10.0)]), Some(vec![65.0, 90.0, 10.0]));
        assert_eq!(f(&[(0.0, 60.0), (0.0, 60.0)]), None);
        assert_eq!(f(&[]), Some(vec![]));
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
}

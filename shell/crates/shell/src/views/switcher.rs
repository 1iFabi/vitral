//! Alt+Tab: live pictures of every window, numbered, filtered by typing. Side by side, in groups, or as a strip along the
//! bottom while the chosen window itself is seen in its place.
use crate::state::*;
use crate::ui::*;
use vitral_core::config::SwitchStyle;
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};

const PAD: f32 = 16.0;
const HEAD: f32 = 32.0;
const FIND: f32 = 40.0;
/// Around the windows of a group, its name, and the line below all groups.
const IN: f32 = 6.0;
const NAME: f32 = 30.0;
const GAP: f32 = 10.0;
const FOOT: f32 = 26.0;
/// The button for another group, beside the last.
const NEW: f32 = 46.0;
/// What goes on in a window stands below its picture: the window manager draws that over all of ours.
const DOING: f32 = 25.0;

/// Columns and tile size for `n` windows on this screen.
fn grid(n: usize, ctx: Ctx) -> (usize, f32, f32) {
    let n = n.max(1);
    let room = (ctx.w * 0.86 - 2.0 * PAD, ctx.h * 0.74 - 2.0 * PAD);
    let tile = |cols: usize| (room.0 / cols as f32).min(330.0).min((room.1 / n.div_ceil(cols) as f32 - HEAD) * 1.6);
    // As big as possible while everything fits. Several ways to do that: rather wide than tall, and full rows.
    let most = (1..=n.min(9)).map(tile).fold(0.0, f32::max);
    let shape = |cols: usize| {
        let rows = n.div_ceil(cols);
        let wide = cols as f32 * most / (rows as f32 * (most / 1.6 + HEAD));
        (wide / 2.2).ln().abs() + 0.3 * (cols * rows - n) as f32
    };
    let cols = (1..=n.min(9)).filter(|c| tile(*c) > most - 0.5).min_by(|a, b| shape(*a).total_cmp(&shape(*b))).unwrap_or(1);
    (cols, most, most / 1.6 + HEAD)
}
/// How many stand in the strip at a time, and the size of each.
fn strip(n: usize, ctx: Ctx) -> (usize, f32, f32) {
    let room = ctx.w - 4.0 * PAD;
    let n = n.clamp(1, ((room / 130.0) as usize).max(1));
    let w = (room / n as f32).min(230.0).floor();
    (n, w, (w * 0.56 + HEAD).round())
}
/// The most columns a group has, the size of its tiles, and the rows of the tallest.
fn groups(lens: &[usize], ctx: Ctx) -> (usize, f32, f32, usize) {
    let g = lens.len() as f32;
    let room = (ctx.w * 0.94 - 2.0 * PAD - GAP * g - NEW - 2.0 * IN * g, ctx.h * 0.86 - 2.0 * PAD - FIND - NAME - 2.0 * IN - FOOT);
    let of = |c: usize| {
        let cols: usize = lens.iter().map(|n| c.min(*n)).sum();
        let rows = lens.iter().map(|n| n.div_ceil(c)).max().unwrap_or(1);
        ((room.0 / cols as f32).min(300.0).min((room.1 / rows as f32 - HEAD) * 1.6), rows)
    };
    let most = lens.iter().copied().max().unwrap_or(1).clamp(1, 9);
    let best = (1..=most).map(|c| of(c).0).fold(f32::MIN, f32::max);
    // Rather a little smaller and in few rows: small groups beside a tall one leave a hole.
    let c = (1..=most).rev().find(|c| of(*c).0 > best * 0.8).unwrap_or(1);
    let (w, rows) = of(c);
    (c, w, w / 1.6 + HEAD, rows)
}
fn lens(st: &State) -> Vec<usize> {
    st.switch_groups.iter().map(|g| g.wins.len().max(1)).collect()
}
/// Where the groups stand in the panel, and last the button for another one.
pub fn cards(st: &State, ctx: Ctx) -> Vec<Rect> {
    let all = lens(st);
    let (most, w, h, rows) = groups(&all, ctx);
    let y = PAD + if st.draft(Field::Filter).is_empty() { 0.0 } else { FIND };
    let mut x = PAD;
    let card = |n: usize| {
        let r = rect(x, y, most.min(n) as f32 * w + 2.0 * IN, NAME + 2.0 * IN + rows as f32 * h);
        x = r.right() + GAP;
        r
    };
    let mut v: Vec<Rect> = all.into_iter().map(card).collect();
    v.extend(v.last().map(|r| rect(r.right() + GAP, r.y, NEW, r.h)));
    v
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = st.switch.len();
    let filter = if st.draft(Field::Filter).is_empty() { 0.0 } else { FIND };
    if n == 0 {
        return (380.0, 130.0 + filter);
    }
    if st.cfg.general.alt_tab_style == SwitchStyle::Live {
        let (n, w, h) = strip(n, ctx);
        return ((n as f32 * w + PAD).max(260.0), h + PAD + filter);
    }
    if !st.switch_groups.is_empty() {
        let all = lens(st);
        let (c, w, h, rows) = groups(&all, ctx);
        let wide: f32 = all.iter().map(|n| c.min(*n) as f32 * w + 2.0 * IN).sum::<f32>() + GAP * all.len() as f32 + NEW;
        return ((wide + 2.0 * PAD).max(300.0), 2.0 * PAD + filter + NAME + 2.0 * IN + rows as f32 * h + FOOT);
    }
    let (cols, w, h) = grid(n, ctx);
    ((cols as f32 * w + 2.0 * PAD).max(260.0), n.div_ceil(cols) as f32 * h + 2.0 * PAD + filter)
}
/// Where it goes on the screen. The strip leaves as much as it can of the window that is looked at.
pub fn place(st: &State, ctx: Ctx, s: (f32, f32)) -> Rect {
    match st.cfg.general.alt_tab_style {
        SwitchStyle::Live => rect(((ctx.w - s.0) / 2.0).round(), (ctx.h - s.1 - PAD).round(), s.0, s.1),
        _ => crate::layout::middle(ctx, s),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let live = st.cfg.general.alt_tab_style == SwitchStyle::Live;
    let pad = if live { PAD / 2.0 } else { PAD };
    let mut a = ui.p.area().inset(pad, pad);
    if !st.draft(Field::Filter).is_empty() {
        let mut f = a.cut_top(34.0);
        a.cut_top(6.0);
        ui.p.icon(g::SEARCH, f.cut_left(28.0), 14.0, c.dim);
        ui.edit(f, Field::Filter, "", 14.0);
    }
    if st.switch.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if st.draft(Field::Filter).is_empty() { "" } else { tr("Nothing matches") });
    }
    // If one has something to tell, all leave room for it, so that the pictures stay equally large.
    let tells = st.switch.iter().any(|h| st.doing(*h).is_some());
    if live {
        let (n, w, h) = strip(st.switch.len(), ui.ctx);
        let first = st.selected / n * n;
        let left = a.cx() - n as f32 * w / 2.0;
        for (i, hwnd) in st.switch.iter().enumerate().skip(first).take(n) {
            tile(ui, i, *hwnd, rect(left + (i - first) as f32 * w, a.y, w, h), tells);
        }
        return;
    }
    if !st.switch_groups.is_empty() {
        let (most, w, h, _) = groups(&lens(st), ui.ctx);
        let foot = a.cut_bottom(FOOT);
        ui.center(tr("Click a name to change it, or drag a window to another group"), rect(foot.x, foot.y + 6.0, foot.w, foot.h - 6.0), 12.0, 400, c.faint);
        let mut i = 0;
        let cards = cards(st, ui.ctx);
        let to = st.switch_move.as_ref().and_then(|m| m.1.as_deref());
        // It goes from group to group with the pointer.
        let mark = |ui: &mut Ui, card: Rect| {
            ui.plate("over", card, 20.0, 0.0, c.accent.alpha(0.18));
            ui.plate("mark", card, 20.0, 2.0, c.accent);
        };
        if let Some(r) = cards.last() {
            ui.plate("+", *r, 20.0, 0.0, c.card);
            if to == Some("+") {
                mark(ui, *r);
            }
            ui.spot(*r, tr("New group"), 20.0, Act::NewGroup).tip = Some(tr("New group").into());
            ui.p.icon(g::ADD, *r, 16.0, c.dim);
        }
        for (Group { key, name, wins: all }, card) in st.switch_groups.iter().zip(cards) {
            let cols = most.min(all.len());
            let on = (i..i + all.len()).contains(&st.selected);
            ui.plate(key, card, 20.0, 0.0, if on { c.track } else { c.card });
            if to == Some(key) {
                mark(ui, card);
            }
            if all.is_empty() {
                ui.center(tr("Drag a window here"), card.inset(8.0, 0.0), 12.0, 400, c.faint);
            }
            let head = rect(card.x + IN, card.y + IN, card.w - 2.0 * IN, NAME - 4.0);
            let text = head.inset(8.0, 0.0);
            if st.renaming.as_ref() == Some(key) {
                ui.p.fill(head, 10.0, c.track);
                let s = ui.spot(head, name, 10.0, Act::Field(Field::Group));
                s.role = Role::Field;
                s.glow = None;
                ui.edit(text, Field::Group, group_name(key), 13.5);
            } else {
                ui.spot(head, name, 10.0, Act::Rename(key.clone()));
                ui.text(name, text, 13.5, 600, if on { c.text } else { c.dim });
            }
            for (n, hwnd) in all.iter().enumerate() {
                tile(ui, i, *hwnd, rect(card.x + IN + (n % cols) as f32 * w, card.y + IN + NAME + (n / cols) as f32 * h, w, h), tells);
                i += 1;
            }
        }
        return;
    }
    let (cols, w, h) = grid(st.switch.len(), ui.ctx);
    let left = a.cx() - cols as f32 * w / 2.0;
    for (i, hwnd) in st.switch.iter().enumerate() {
        tile(ui, i, *hwnd, rect(left + (i % cols) as f32 * w, a.y + (i / cols) as f32 * h, w, h), false);
    }
}
/// One window. `tells`: with a line below for what goes on in it.
fn tile(ui: &mut Ui, i: usize, hwnd: isize, r: Rect, tells: bool) {
    let (st, c) = (ui.st, ui.c);
    let Some(win) = st.win(hwnd) else { return };
    let own = st.sheet.as_ref().is_some_and(|o| o.1.hwnd == hwnd);
    let id = st.owner.get(&hwnd).cloned().unwrap_or_default();
    let r = r.inset(4.0, 4.0);
    let on = i == st.selected;
    if on {
        ui.out.ring = Some((r, 16.0));
    }
    let doing = st.doing(hwnd).filter(|_| tells);
    let s = ui.spot(r, &win.title, 16.0, Act::Window(hwnd));
    s.role = Role::Radio(on);
    s.glow = None;
    s.detail = doing.as_ref().map_or(String::new(), |d| format!("{} {}", d.who, d.words).trim_end().into());
    let mut t = rect(r.x + 10.0, r.y + 5.0, r.w - 14.0, 22.0);
    let face = |ui: &mut Ui, r: Rect| if own { ui.p.icon(g::SETTINGS, r, r.w, c.text) } else { ui.picture(&IconRef::App(id.clone()), r) };
    face(ui, t.cut_left(18.0).center(17.0, 17.0));
    t.cut_left(7.0);
    if r.w > 110.0 {
        let x = t.cut_right(22.0).center(22.0, 22.0);
        ui.icon_button(x, g::CLOSE, &format!("{} {}", tr("Close"), win.title), Act::CloseWindow(hwnd));
    }
    if i < 9 {
        ui.center(&(i + 1).to_string(), t.cut_right(18.0), 11.0, 600, c.faint);
    }
    ui.text(&win.title, t, 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
    let mut shot = rect(r.x + 7.0, r.y + 30.0, r.w - 14.0, r.h - 37.0);
    if tells && shot.h > 60.0 {
        let mut q = shot.cut_bottom(DOING).inset(3.0, 0.0);
        q.cut_top(5.0);
        if let Some(d) = doing {
            if d.more > 0 {
                let more = format!("+{}", d.more);
                ui.right(&more, q.cut_right(ui.p.measure(&more, 12.0, 400) + 8.0), 12.0, 400, c.faint);
            }
            let most = if d.words.is_empty() { q.w } else { q.w * 0.6 };
            let who = q.cut_left((ui.p.measure(&d.who, 12.0, 600) + 1.0).min(most));
            ui.text(&d.who, who, 12.0, 600, if d.waits { c.warn } else { c.text });
            q.cut_left(7.0);
            if q.w > 24.0 {
                ui.text(&d.words, q, 12.0, 400, c.dim);
            }
        }
    }
    ui.p.fill(shot, 11.0, c.card);
    // Of a minimised window Windows has the last picture, if it was ever seen; it goes over the icon.
    if win.minimized {
        face(ui, shot.center(48.0_f32.min(shot.h), 48.0_f32.min(shot.h)));
    }
    // The one that is carried has its picture on the pointer.
    if !own && st.switch_move.as_ref().is_none_or(|m| m.0 != hwnd) {
        ui.out.thumbs.push((hwnd, shot));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn any_number_of_windows_fits_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..60 {
                let (cols, tw, th) = grid(n, ctx);
                assert!(cols as f32 * tw + 2.0 * PAD <= w && n.div_ceil(cols) as f32 * th + 2.0 * PAD <= h * 0.8, "{n} on {w}x{h}");
                assert!(tw > 40.0, "{n} on {w}x{h}: {tw}");
            }
        }
    }

    #[test]
    fn wide_rather_than_tall() {
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let cols = |n| grid(n, ctx).0;
        assert_eq!((cols(1), cols(2), cols(3), cols(4)), (1, 2, 3, 2));
        assert_eq!((cols(5), cols(6), cols(7), cols(8), cols(9)), (3, 3, 4, 4, 3));
    }

    #[test]
    fn the_strip_and_the_groups_fit_too() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..60 {
                let (at_once, tw, th) = strip(n, ctx);
                assert!(at_once <= n && at_once as f32 * tw + PAD <= w && tw >= 120.0 && th < h / 4.0, "{n} on {w}x{h}");
            }
            for all in [vec![1], vec![2, 2, 3, 1], vec![5, 3, 2], vec![1; 7], vec![12, 1, 1], vec![30], vec![9, 9, 9, 9]] {
                let (c, tw, th, rows) = groups(&all, ctx);
                let wide: f32 = all.iter().map(|n| c.min(*n) as f32 * tw + 2.0 * IN).sum::<f32>() + GAP * all.len() as f32 + NEW + 2.0 * PAD;
                assert!(wide <= w * 0.95 && rows as f32 * th + 2.0 * PAD + FIND + NAME + 2.0 * IN + FOOT <= h * 0.87, "{all:?} on {w}x{h}");
                assert!(tw > 40.0 && all.iter().all(|n| n.div_ceil(c.min(*n)) <= rows), "{all:?} on {w}x{h}: {tw}");
            }
        }
    }
}

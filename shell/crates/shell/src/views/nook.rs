//! The slit on the desktop, just above the dock: a line of glass that rises under the pointer and leads to the wallpapers.
use crate::state::*;
use crate::ui::*;
use vitral_compose::Bitmap;
use vitral_core::color::{accent as accent_of, Color};
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};

const LINE: (f32, f32) = (120.0, 6.0);
const OPEN: (f32, f32) = (236.0, 58.0);
/// A line is hard to hit: this much above and below belongs to it.
const AROUND: f32 = 9.0;
const PETALS: usize = 7;

pub fn size(open: bool) -> (f32, f32) {
    if open { OPEN } else { LINE }
}
/// It stands on the same line in both sizes. `dock`: the apps, while they are there.
pub fn place(open: bool, dock: Option<Rect>, ctx: Ctx) -> Rect {
    let (w, h) = size(open);
    // Clear of the last pixels of the screen: those call the bar.
    let foot = dock.map_or(ctx.h - 4.0, |d| d.y) - AROUND - 1.0;
    rect(((ctx.w - w) / 2.0).round(), (foot - h).round(), w, h)
}
/// Where the pointer counts. When it is open that is more than when it is not, so it cannot flicker.
pub fn reach(r: Rect) -> Rect {
    r.inset(0.0, -AROUND)
}

/// The colours of the wallpaper from left to right; where it has none, relatives of the accent.
fn tones(wall: Option<&Bitmap>, accent: Color) -> [Color; PETALS] {
    let (l, c, h) = accent.oklch();
    std::array::from_fn(|i| {
        let own = wall.and_then(|b| {
            let (w, h) = (b.w as usize, b.h as usize);
            let mut some = vec![];
            for y in (0..h).step_by((h / 24).max(1)) {
                for x in (i * w / PETALS..(i + 1) * w / PETALS).step_by((w / 80).max(1)) {
                    let p = &b.bgra[(y * w + x) * 4..][..4];
                    some.extend([p[2], p[1], p[0], 255]);
                }
            }
            accent_of(&some)
        });
        own.unwrap_or_else(|| Color::from_oklch(l, c, h + (i as f32 - 3.0) * 0.2))
    })
}

pub fn draw(ui: &mut Ui, open: bool) {
    let a = ui.p.area();
    let tones = tones(ui.st.wallpaper.as_deref(), ui.c.accent);
    let label = tr("Change wallpaper");
    if open {
        let hub = (a.x + 46.0, a.bottom() - 11.0);
        // Half a window: the other half would be below the line it stands on.
        ui.p.clip(rect(a.x, a.y, 92.0, hub.1 - a.y));
        let petals: Vec<_> = tones.iter().enumerate().map(|(i, c)| (*c, (i as f32 - 3.0) * 28f32.to_radians(), 1.0)).collect();
        ui.p.rose(hub, 0.62, vitral_compose::fan::Side::Bottom, 1.0, &petals);
        ui.p.unclip();
        ui.text(label, rect(a.x + 94.0, a.y, a.w - 106.0, a.h), 13.5, 600, ui.c.text);
    } else {
        let stops: Vec<_> = tones.iter().enumerate().map(|(i, c)| (i as f32 / (PETALS - 1) as f32, c.alpha(0.85))).collect();
        ui.p.fill_gradient(a, a.h / 2.0, &stops, true);
    }
    ui.spot(a, label, a.h / 2.0, Act::Walls).glow = open.then_some(a.h / 2.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_stands_above_the_dock_and_opens_where_the_pointer_is() {
        for (w, h) in [(1366.0, 768.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 1, w, h };
            for dock in [None, Some(rect(w / 2.0 - 200.0, h - 56.0, 400.0, 80.0))] {
                let [line, open] = [false, true].map(|o| place(o, dock, ctx));
                let (small, large) = (reach(line), reach(open));
                assert_eq!((line.bottom(), line.cx(), small.h), (open.bottom(), w / 2.0, 24.0));
                assert!(large.x <= small.x && large.y <= small.y && large.right() >= small.right() && large.bottom() >= small.bottom());
                // It takes nothing from the dock, nor from the edge that calls it.
                assert!(small.bottom() <= dock.map_or(h - 3.0, |d| d.y));
            }
        }
    }
    #[test]
    fn a_black_wallpaper_gets_colours_too() {
        let accent = vitral_core::color::rgb(0x7aa2f7);
        let black = Bitmap::new(8, 8, [0, 0, 0, 255].repeat(64));
        let t = tones(Some(&black), accent);
        assert_eq!(t, tones(None, accent));
        assert!(t.windows(2).all(|p| p[0] != p[1]) && t.iter().all(|c| c.luminance() > 0.1));
    }
}

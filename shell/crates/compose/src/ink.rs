//! Letters that fill from left to right, one line after the other. They are painted once, faint and full; how full
//! they are and how they shine is up to the compositor.
use crate::gfx::{Gfx, Layer};
use crate::glass::{span, ui_color};
use crate::painter::{Align, Painter, TextStyle};
use vitral_shapes::color::Color;
use vitral_shapes::Rect;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub const WEIGHT: u16 = 700;
/// How far one line is from the next, in sizes of the letters.
pub const LINE: f32 = 1.14;
/// How soft the edge of the colour is, and how far back the light on it reaches; in units of the interface.
const SOFT: f32 = 5.0;
const LIGHT: f32 = 60.0;
/// How much of the full letters the empty ones are.
const FAINT: f32 = 0.48;

/// The largest letters, from `most` down to `least`, in which `text` fits a place `w`×`h`, and its lines.
/// `wide`: how wide something is in letters of a size.
pub fn fit(text: &str, (w, h): (f32, f32), (most, least): (f32, f32), wide: impl Fn(&str, f32) -> f32) -> (f32, Vec<String>) {
    let mut size = most;
    loop {
        let size_now = size.max(least);
        let lines = wrap(text, |s| wide(s, size_now) <= w);
        let room = ((h / (size_now * LINE)) as usize).max(1);
        if lines.len() <= room && lines.iter().all(|l| wide(l, size_now) <= w) {
            return (size_now, lines);
        }
        if size <= least {
            // Not even so: what is left over is cut off.
            let mut lines = lines;
            if lines.len() > room {
                let rest = lines.split_off(room - 1).join(" ");
                let mut n = rest.chars().count();
                while n > 1 && wide(&rest.chars().take(n).chain(['…']).collect::<String>(), size_now) > w {
                    n -= 1;
                }
                lines.push(rest.chars().take(n).chain(['…']).collect());
            }
            return (size_now, lines);
        }
        size -= (size * 0.05).max(0.5);
    }
}
/// Between words; a word alone too long, or a text without spaces, anywhere.
fn wrap(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for word in text.split_whitespace() {
        if let Some(last) = lines.last_mut() {
            let more = format!("{last} {word}");
            if fits(&more) {
                *last = more;
                continue;
            }
        }
        lines.push(String::new());
        for c in word.chars() {
            let last = lines.last_mut().unwrap();
            let more = format!("{last}{c}");
            if last.is_empty() || fits(&more) {
                *last = more;
            } else {
                lines.push(c.to_string());
            }
        }
    }
    lines
}

/// What is to be seen, in units of the interface.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    /// One with the same name takes the place of the one before it.
    pub key: &'static str,
    pub r: Rect,
    pub size: f32,
    pub lines: Vec<String>,
    pub color: Color,
}
impl Ink {
    /// The place of each line, and how wide it is; in the middle of the height there is.
    pub fn rows(&self, wide: impl Fn(&str) -> f32) -> Vec<Rect> {
        let h = self.size * LINE;
        let y = self.r.cy() - h * self.lines.len() as f32 / 2.0;
        self.lines.iter().enumerate().map(|(i, l)| vitral_shapes::rect(self.r.x, y + h * i as f32, wide(l).min(self.r.w), h)).collect()
    }
    /// Line `i`, with some room around it.
    fn paint(&self, p: &Painter, i: usize, row: Rect, strength: f32) {
        let style = TextStyle { size: self.size, weight: WEIGHT, align: Align::Left, color: self.color.alpha(self.color.a * strength), wrap: false };
        p.text(&self.lines[i], vitral_shapes::rect(ROOM, ROOM, row.w + ROOM, row.h), style);
    }
    /// All of it at once, `done` 0–1 of it full; for pictures.
    pub fn draw(&self, p: &mut Painter, done: f32) {
        let rows = self.rows(|l| p.measure(l, self.size, WEIGHT));
        let mut left = done * rows.iter().map(|r| r.w).sum::<f32>();
        for (i, row) in rows.iter().enumerate() {
            let all = row.inset(-ROOM, -ROOM);
            let front = if left <= 0.0 { 0.0 } else if left >= row.w { all.w } else { left + ROOM };
            left -= row.w;
            for (from, to, strength) in [(0.0, front, 1.0), (front, all.w, FAINT)] {
                p.inner(all, |p| {
                    p.clip(vitral_shapes::rect(from, 0.0, to - from, all.h));
                    self.paint(p, i, *row, strength);
                    p.unclip();
                });
            }
        }
    }
}
/// Around the letters, for what hangs out of their line.
const ROOM: f32 = 6.0;

/// The letters on the screen.
pub struct Letters {
    pub visual: ContainerVisual,
    pub ink: Ink,
    /// `p`: how much is full; `beat`: how brightly its edge shines.
    props: CompositionPropertySet,
    _layers: Vec<[Layer; 2]>,
    ends: Option<Instant>,
    done: f32,
}
impl Letters {
    /// `r`: the place of the ink in pixels.
    pub fn new(gfx: &Rc<Gfx>, ink: &Ink, scale: f32) -> Result<Letters> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        let props = c.CreatePropertySet()?;
        props.InsertScalar(h!("p"), 0.0)?;
        props.InsertScalar(h!("beat"), 0.0)?;
        let rows = ink.rows(|l| gfx.shared.measure(l, ink.size, WEIGHT, None).0);
        let all = rows.iter().map(|r| r.w).sum::<f32>().max(1.0);
        let (mut before, mut layers) = (0.0, vec![]);
        for (i, row) in rows.iter().enumerate() {
            let (w, h) = (((row.w + ROOM * 2.0) * scale).ceil(), ((row.h + ROOM * 2.0) * scale).ceil());
            let at = Vector3 { X: ((row.x - ROOM) * scale).round(), Y: ((row.y - ROOM) * scale).round(), Z: 0.0 };
            let make = |strength: f32| -> Result<Layer> {
                let l = gfx.layer()?;
                // Half a pixel less, or rounding might make it one larger than its place.
                l.paint((w - 0.5) / scale, (h - 0.5) / scale, scale, |p| ink.paint(p, i, *row, strength))?;
                l.visual.SetOffset(at)?;
                visual.Children()?.InsertAtTop(&l.visual)?;
                Ok(l)
            };
            let two = [make(FAINT)?, make(1.0)?];
            // Where the colour ends in this line, in pixels of the line. Before it begins and after it is over, out of sight.
            let (soft, light, room) = (SOFT * scale, LIGHT * scale, ROOM * scale);
            let front = format!("(p.p * {all} <= {before} ? {} : (p.p * {all} >= {} ? {} : {room} + (p.p * {all} - {before}) * {scale}))", -light, before + row.w - 0.01, w + light);
            let edge = |stops: &[(f32, f32)]| -> Result<CompositionLinearGradientBrush> {
                let g = c.CreateLinearGradientBrush()?;
                g.SetMappingMode(CompositionMappingMode::Absolute)?;
                g.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
                g.SetEndPoint(Vector2 { X: light, Y: 0.0 })?;
                for (at, a) in stops {
                    g.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(*at, ui_color(Color::WHITE.alpha(*a)))?)?;
                }
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector2({front} - {light}, 0)")))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                g.StartAnimation(h!("Offset"), &e)?;
                Ok(g)
            };
            let cut = |source: &Layer, mask: &CompositionLinearGradientBrush| -> Result<CompositionMaskBrush> {
                let b = c.CreateMaskBrush()?;
                b.SetSource(source.brush())?;
                b.SetMask(mask)?;
                Ok(b)
            };
            // The empty ones make way where the full ones are, or their edges would show around them.
            two[0].visual.SetBrush(&cut(&two[0], &edge(&[(1.0 - soft / light, 0.0), (1.0, 1.0)])?)?)?;
            two[1].visual.SetBrush(&cut(&two[1], &edge(&[(1.0 - soft / light, 1.0), (1.0, 0.0)])?)?)?;
            // And the same letters once more, as light near the edge, as loud as the basses.
            let shine = c.CreateSpriteVisual()?;
            shine.SetSize(Vector2 { X: w, Y: h })?;
            shine.SetOffset(at)?;
            let white = c.CreateMaskBrush()?;
            white.SetSource(&edge(&[(0.0, 0.0), (1.0 - soft / light, 0.75), (1.0, 0.0)])?)?;
            white.SetMask(two[1].brush())?;
            shine.SetBrush(&white)?;
            let e = c.CreateExpressionAnimationWithExpression(h!("p.beat"))?;
            e.SetReferenceParameter(h!("p"), &props)?;
            shine.StartAnimation(h!("Opacity"), &e)?;
            visual.Children()?.InsertAtTop(&shine)?;
            before += row.w;
            layers.push(two);
        }
        Ok(Letters { visual, ink: ink.clone(), props, _layers: layers, ends: None, done: -1.0 })
    }
    /// `done` of it is full, and the rest will be in `left`; without that it stays so.
    pub fn go(&mut self, done: f32, left: Option<Duration>) -> Result<()> {
        let ends = left.map(|l| Instant::now() + l);
        let same = match (self.ends, ends) {
            // The players tell the time a little differently every time.
            (Some(a), Some(b)) => a.max(b) - a.min(b) < Duration::from_millis(350),
            (None, None) => self.done == done,
            _ => false,
        };
        if same {
            return Ok(());
        }
        (self.ends, self.done) = (ends, done);
        self.props.StopAnimation(h!("p"))?;
        self.props.InsertScalar(h!("p"), done)?;
        let Some(left) = left.filter(|l| !l.is_zero() && done < 1.0) else { return Ok(()) };
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, done)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &c.CreateLinearEasingFunction()?)?;
        a.SetDuration(span(left))?;
        self.props.StartAnimation(h!("p"), &a)
    }
    /// It takes no time: see `parts::Wave::set`.
    pub fn beat(&self, v: &[f32; 5]) -> Result<()> {
        self.props.InsertScalar(h!("beat"), (v[0] * 0.7 + v[1] * 0.3).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_shapes::rect;

    /// Letters as wide as half their height.
    fn wide(s: &str, size: f32) -> f32 {
        s.chars().count() as f32 * size * 0.5
    }

    #[test]
    fn as_large_as_there_is_room() {
        let at = |t: &str| fit(t, (300.0, 60.0), (44.0, 18.0), wide);
        assert_eq!(at("Zen"), (44.0, vec!["Zen".to_string()]));
        let (size, lines) = at("Domingo sin apuro");
        assert!(size < 44.0 && size > 30.0 && lines.len() == 1, "{size} {lines:?}");
        // Two smaller lines, whole.
        let (size, lines) = at("The slow rivers of the north and the light that they keep");
        assert!(lines.len() == 2 && size >= 18.0 && lines.join(" ").ends_with("they keep"), "{size} {lines:?}");
        // Without spaces, and far too long: cut off, never outside.
        for t in ["八月、某、月明かり".repeat(9), "word ".repeat(80)] {
            let (size, lines) = at(&t);
            assert!(size == 18.0 && lines.len() == 2 && lines[1].ends_with('…') && lines.iter().all(|l| wide(l, size) <= 300.0), "{lines:?}");
        }
        assert!(at("").1.is_empty());
    }

    #[test]
    fn rows_stand_in_the_middle() {
        let i = Ink { key: "t", r: rect(10.0, 20.0, 300.0, 60.0), size: 20.0, lines: vec!["ab".into(), "abcd".into()], color: Color::WHITE };
        let r = i.rows(|l| wide(l, 20.0));
        assert!((r[0].y + r[1].bottom() - 100.0).abs() < 0.01 && r[1].y == r[0].bottom() && (r[0].w, r[1].w) == (20.0, 40.0));
    }
}

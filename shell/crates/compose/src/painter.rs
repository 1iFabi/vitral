//! A small vocabulary for drawing interface: rounded boxes, text, icons, rings, charts.
//! All coordinates are device-independent pixels.
use crate::gfx::Gfx;
use vitral_shapes::color::Color;
use vitral_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

const ICONS: &str = "Segoe Fluent Icons";
const ICONS_FALLBACK: &str = "Segoe MDL2 Assets";
/// Vitral's own typeface: Google Sans Flex (OFL 1.1), cut down to Latin letters, with its axis of weight.
const OWN: &[u8] = include_bytes!("gsf.ttf");
const OWN_NAME: &str = "Google Sans Flex";
/// Vitral's icons: Material Symbols (Apache-2.0), a name and an outline of 24×24 a line. They go by characters
/// no font has: the first line is U+F0000, and so on.
const DRAWN: &str = include_str!("icons.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    pub color: Color,
    /// Break into lines instead of ending with an ellipsis.
    pub wrap: bool,
}

type Key = (u32, u16, Align, bool, bool);

/// Fonts; the same for every device.
pub struct Shared {
    dwrite: IDWriteFactory,
    own: Option<IDWriteFontCollection>,
    formats: RefCell<HashMap<Key, IDWriteTextFormat>>,
    family: RefCell<(HSTRING, HSTRING)>,
    round: ID2D1StrokeStyle,
    /// Figures of equal width, so clocks and percentages do not wobble.
    tabular: IDWriteTypography,
    widths: RefCell<Widths>,
    /// Light letters bring a soft shadow of their own: clear glass does not darken what is behind them enough.
    pub halo: Cell<bool>,
}

/// The size of a line of text, by its text, size and weight.
type Widths = HashMap<(String, u32, u16), (f32, f32)>;

impl Shared {
    pub(crate) fn new(factory: &ID2D1Factory1) -> Result<Self> {
        unsafe {
            let cap = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                own: own_font(&dwrite).inspect_err(|e| eprintln!("font: {e}")).ok(),
                dwrite,
                tabular,
                widths: Default::default(),
                halo: Cell::new(false),
                formats: Default::default(),
                family: RefCell::new((OWN_NAME.into(), OWN_NAME.into())),
                round: factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&cap, None)?,
            })
        }
    }
    /// Empty name, or one that is not installed: Vitral's own typeface.
    pub fn set_family(&self, name: &str) {
        let name = if name.is_empty() || !self.has_family(name) { OWN_NAME } else { name };
        *self.family.borrow_mut() = if name.starts_with("Segoe UI") { ("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into()) } else { (name.into(), name.into()) };
        self.formats.borrow_mut().clear();
        self.widths.borrow_mut().clear();
    }
    pub fn has_family(&self, name: &str) -> bool {
        unsafe {
            let mut c = None;
            let (mut i, mut ok) = (0, BOOL(0));
            self.dwrite.GetSystemFontCollection(&mut c, false).is_ok() && c.is_some_and(|c: IDWriteFontCollection| c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).is_ok()) && ok.as_bool()
        }
    }
    fn format(&self, size: f32, weight: u16, align: Align, wrap: bool, icon: bool) -> Result<IDWriteTextFormat> {
        let key = ((size * 100.0) as u32, weight, align, wrap, icon);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        unsafe {
            let fam = self.family.borrow();
            let name = if icon {
                HSTRING::from(if self.has_family(ICONS) { ICONS } else { ICONS_FALLBACK })
            } else if size >= 18.0 {
                fam.1.clone()
            } else {
                fam.0.clone()
            };
            let from = self.own.as_ref().filter(|_| !icon && name == OWN_NAME);
            let f = self.dwrite.CreateTextFormat(&name, from, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !icon {
                let dots = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }
    fn layout(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.format(size, weight, Align::Left, wrap.is_some(), false)?;
            let l = self.dwrite.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &f, wrap.unwrap_or(1e5), 1e5)?;
            l.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
            Ok(l)
        }
    }
    /// Width and height of one line, or of a wrapped paragraph.
    pub fn measure(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        let key = (text.to_string(), (size * 100.0) as u32, weight);
        if let Some(m) = self.widths.borrow().get(&key).filter(|_| wrap.is_none()) {
            return *m;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let Ok(()) = self.layout(text, size, weight, wrap).and_then(|l| unsafe { l.GetMetrics(&mut m) }) else { return (0.0, 0.0) };
        let out = (m.widthIncludingTrailingWhitespace, m.height);
        if wrap.is_none() {
            let mut w = self.widths.borrow_mut();
            if w.len() > 2000 {
                w.clear();
            }
            w.insert(key, out);
        }
        out
    }
    /// Which character is at `x`.
    pub fn char_at(&self, text: &str, size: f32, weight: u16, x: f32) -> usize {
        unsafe {
            let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            let Ok(l) = self.layout(text, size, weight, None) else { return 0 };
            if l.HitTestPoint(x, 1.0, &mut trail, &mut inside, &mut m).is_err() {
                return 0;
            }
            let u16s = m.textPosition as usize + if trail.as_bool() { m.length as usize } else { 0 };
            let mut n = 0;
            text.chars()
                .take_while(|c| {
                    n += c.len_utf16();
                    n <= u16s
                })
                .count()
        }
    }
}

/// The typeface that comes with the program, without installing it.
unsafe fn own_font(f: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    let f: IDWriteFactory5 = f.cast()?;
    let loader = f.CreateInMemoryFontFileLoader()?;
    f.RegisterFontFileLoader(&loader)?;
    // Without an owner DirectWrite keeps a copy of its own.
    let file = loader.CreateInMemoryFontFileReference(&f, OWN.as_ptr() as _, OWN.len() as u32, None)?;
    let set: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?;
    set.AddFontFile(&file)?;
    f.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
}

/// One step of an outline, in absolute places.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Move(f32, f32),
    Line(f32, f32),
    Bend(f32, f32, f32, f32),
}
/// The outlines of an SVG path made of M, L, H, V, Q, T and Z. Anything else ends it.
fn outline(d: &str) -> Vec<Step> {
    let mut out = vec![];
    let mut nums: Vec<f32> = vec![];
    let (mut x, mut y, mut from, mut bend) = (0.0f32, 0.0f32, (0.0, 0.0), None::<(f32, f32)>);
    let mut rest = d;
    while let Some(cmd) = rest.chars().next() {
        let body = &rest[cmd.len_utf8()..];
        let end = body.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(body.len());
        nums.clear();
        // A minus begins a number, and so does a second point.
        let mut at = String::new();
        for c in body[..end].chars().chain([' ']) {
            if c == '-' || c == ' ' || c == ',' || c == '.' && at.contains('.') {
                nums.extend(at.parse::<f32>().ok());
                at.clear();
            }
            if c == '-' || c == '.' || c.is_ascii_digit() {
                at.push(c);
            }
        }
        rest = &body[end..];
        let own = cmd.is_ascii_lowercase();
        let n = match cmd.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'Q' => 4,
            'Z' => {
                (x, y) = from;
                bend = None;
                continue;
            }
            _ => break,
        };
        for (i, v) in nums.chunks_exact(n).enumerate() {
            let (ox, oy) = if own { (x, y) } else { (0.0, 0.0) };
            let was = (x, y);
            (x, y) = match cmd.to_ascii_uppercase() {
                'H' => (ox + v[0], y),
                'V' => (x, oy + v[0]),
                _ => (ox + v[n - 2], oy + v[n - 1]),
            };
            let turn = match cmd.to_ascii_uppercase() {
                'Q' => Some((ox + v[0], oy + v[1])),
                // It goes on the way the last bend ended.
                'T' => Some(bend.map_or(was, |b| (2.0 * was.0 - b.0, 2.0 * was.1 - b.1))),
                _ => None,
            };
            out.push(match turn {
                Some((a, b)) => Step::Bend(a, b, x, y),
                None if cmd.eq_ignore_ascii_case(&'M') && i == 0 => {
                    from = (x, y);
                    Step::Move(x, y)
                }
                None => Step::Line(x, y),
            });
            bend = turn;
        }
    }
    out
}

/// An image in main memory; uploaded once per device.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied BGRA.
    pub bgra: Vec<u8>,
    gpu: RefCell<Option<(u64, ID2D1Bitmap1)>>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Rc<Bitmap> {
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        Rc::new(Bitmap { w, h, bgra, gpu: RefCell::new(None) })
    }
}

pub struct Painter<'a> {
    dc: &'a ID2D1DeviceContext,
    gfx: &'a Gfx,
    base: Matrix3x2,
    pub scale: f32,
    pub size: (f32, f32),
    /// What can be seen of the area; anything outside is not worth drawing.
    seen: Rect,
    clips: Vec<Rect>,
}

fn c(v: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v.r, g: v.g, b: v.b, a: v.a }
}
fn r(v: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: v.x, top: v.y, right: v.right(), bottom: v.bottom() }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl<'a> Painter<'a> {
    pub(crate) fn new(dc: &'a ID2D1DeviceContext, gfx: &'a Gfx, base: Matrix3x2, scale: f32, size: (f32, f32)) -> Self {
        unsafe {
            dc.SetTransform(&base);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Self { dc, gfx, base, scale, size, seen: rect(0.0, 0.0, size.0, size.1), clips: vec![] }
    }
    pub fn shared(&self) -> &'a Shared {
        &self.gfx.shared
    }
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// Whether any of `a` shows.
    pub fn sees(&self, a: Rect) -> bool {
        a.x < self.seen.right() && a.right() > self.seen.x && a.y < self.seen.bottom() && a.bottom() > self.seen.y
    }
    fn brush(&self, col: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c(col), None).ok() }
    }
    fn gradient(&self, stops: &[(f32, Color)], a: (f32, f32), b: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let s: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
            let col = self.dc.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a.0, a.1), endPoint: v2(b.0, b.1) }, None, &col).ok()
        }
    }
    pub fn fill(&self, a: Rect, radius: f32, col: Color) {
        if col.a <= 0.0 || a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        let q = radius.min(a.w / 2.0).min(a.h / 2.0);
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b) }
        }
    }
    pub fn fill_gradient(&self, a: Rect, radius: f32, stops: &[(f32, Color)], horizontal: bool) {
        let q = radius.min(a.w / 2.0).min(a.h / 2.0);
        let end = if horizontal { (a.right(), a.y) } else { (a.x, a.bottom()) };
        if let Some(b) = self.gradient(stops, (a.x, a.y), end) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b) }
        }
    }
    pub fn stroke(&self, a: Rect, radius: f32, width: f32, col: Color) {
        let a = a.inset(width / 2.0, width / 2.0);
        let q = (radius - width / 2.0).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b, width, None) }
        }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, col: Color) {
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b) }
        }
    }
    fn path(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let g = self.gfx.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            build(&s);
            s.Close().ok()?;
            Some(g)
        }
    }
    /// A line from place to place with round ends; `soft` goes round the corners, for what is drawn by hand.
    pub fn line(&self, at: &[(f32, f32)], width: f32, soft: bool, col: Color) {
        let (Some(first), Some(last)) = (at.first(), at.last()) else { return };
        if at.iter().all(|p| p == first) {
            return self.circle(first.0, first.1, width / 2.0, col);
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(first.0, first.1), D2D1_FIGURE_BEGIN_HOLLOW);
            for p in at[1..].windows(2).filter(|_| soft) {
                let mid = v2((p[0].0 + p[1].0) / 2.0, (p[0].1 + p[1].1) / 2.0);
                s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v2(p[0].0, p[0].1), point2: mid });
            }
            for p in at[1..].iter().filter(|_| !soft) {
                s.AddLine(v2(p.0, p.1));
            }
            s.AddLine(v2(last.0, last.1));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// An arc from twelve o'clock, clockwise; `from` and `to` in 0..=1.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, to: f32, col: Color) {
        let len = (to - from).clamp(0.0, 1.0);
        if len <= 0.002 {
            return;
        }
        if len >= 0.999 {
            if let Some(b) = self.brush(col) {
                unsafe { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b, width, None) }
            }
            return;
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            v2(x + radius * s, y - radius * c)
        };
        let g = self.path(|s| unsafe {
            s.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + len),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if len > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// A piece of a ring between two radii with rounded corners: `mid` is its middle from twelve o'clock, `wide` how much of
    /// the circle it takes, both in radians. A little less is filled, so that two of them never touch.
    pub fn wedge(&self, (x, y): (f32, f32), (inner, outer): (f32, f32), mid: f32, wide: f32, col: Color) {
        const ROUND: f32 = 7.0;
        if wide >= std::f32::consts::TAU - 0.01 {
            return self.arc(x, y, (inner + outer) / 2.0, outer - inner, 0.0, 1.0, col);
        }
        let at = |r: f32, a: f32| v2(x + r * a.sin(), y - r * a.cos());
        // From its middle to its side, there and where the corner begins.
        let (i, o) = (wide / 2.0 - 1.0 / inner, wide / 2.0 - 1.0 / outer);
        let (ic, oc) = (i - ROUND / inner, o - ROUND / outer);
        let size = |half: f32| if half * 2.0 > std::f32::consts::PI { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL };
        let g = self.path(|p| unsafe {
            let bend = |r: f32, a: f32, to| p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(r, a), point2: to });
            let round = |r: f32, a: f32, half: f32, way| p.AddArc(&D2D1_ARC_SEGMENT { point: at(r, a), size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: way, arcSize: size(half) });
            p.BeginFigure(at(outer, mid - oc), D2D1_FIGURE_BEGIN_FILLED);
            round(outer, mid + oc, oc, D2D1_SWEEP_DIRECTION_CLOCKWISE);
            bend(outer, mid + o, at(outer - ROUND, mid + o));
            p.AddLine(at(inner + ROUND, mid + i));
            bend(inner, mid + i, at(inner, mid + ic));
            round(inner, mid - ic, ic, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE);
            bend(inner, mid - i, at(inner + ROUND, mid - i));
            p.AddLine(at(outer - ROUND, mid - o));
            bend(outer, mid - o, at(outer, mid - oc));
            p.EndFigure(D2D1_FIGURE_END_CLOSED);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.FillGeometry(&g, &b, None) }
        }
    }
    /// The mark of Vitral: three panes of glass that open upwards from one point, `h` high.
    pub fn panes(&self, (x, y): (f32, f32), h: f32, col: Color) {
        for (angle, high, a) in [(-0.62f32, 0.88, 0.5), (0.62, 0.88, 0.5), (0.0, 1.0, 1.0)] {
            let (s, c) = angle.sin_cos();
            let at = |across: f32, along: f32| v2(x + (along * s * high + across * c) * h, y - (along * c * high - across * s) * h);
            let g = self.path(|p| unsafe {
                p.BeginFigure(at(0.0, 0.1), D2D1_FIGURE_BEGIN_FILLED);
                p.AddLine(at(-0.2, 0.66));
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(-0.17, 0.9), point2: at(0.0, 1.0) });
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(0.17, 0.9), point2: at(0.2, 0.66) });
                p.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (Some(g), Some(b)) = (g, self.brush(col.alpha(a))) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
    }
    /// The rose window the panes of the fan come from: colour, angle and light of every petal. `u`: how large.
    pub fn rose(&self, (x, y): (f32, f32), u: f32, side: crate::fan::Side, there: f32, petals: &[(Color, f32, f32)]) {
        let (dark, [ax, ay, ix, iy]) = (vitral_shapes::color::rgb(0x0d0f17), side.axes());
        for (r, a) in [(63.0, 0.10), (60.0, 0.22)] {
            self.circle(x, y, r * u, Color::BLACK.alpha(a * there));
        }
        self.circle(x, y, 57.0 * u, dark.alpha(there));
        for (col, angle, light) in petals {
            let (s, c) = angle.sin_cos();
            // Along the petal and across it.
            let at = |across: f32, along: f32| {
                let (a, i) = ((along * s + across * c) * u, (along * c - across * s) * u);
                v2(x + a * ax + i * ix, y + a * ay + i * iy)
            };
            let g = self.path(|p| unsafe {
                p.BeginFigure(at(-3.0, 13.0), D2D1_FIGURE_BEGIN_FILLED);
                p.AddLine(at(-12.0, 46.0));
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(0.0, 59.0), point2: at(12.0, 46.0) });
                p.AddLine(at(3.0, 13.0));
                p.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            let l = (light + 0.12).min(1.0);
            if let (Some(g), Some(b), Some(d)) = (g, self.brush(Color { r: col.r * l, g: col.g * l, b: col.b * l, a: there }), self.brush(dark.alpha(there))) {
                unsafe {
                    self.dc.FillGeometry(&g, &b, None);
                    self.dc.DrawGeometry(&g, &d, 1.6 * u, None);
                }
            }
        }
        self.arc(x, y, 57.0 * u, 1.4 * u, 0.0, 1.0, Color::WHITE.alpha(0.42 * there));
        self.circle(x, y, 11.0 * u, dark.alpha(there));
        self.arc(x, y, 11.0 * u, 1.3 * u, 0.0, 1.0, Color::WHITE.alpha(0.5 * there));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, value: f32, col: Color, track: Color) {
        self.arc(x, y, radius, width, 0.0, 1.0, track);
        self.arc(x, y, radius, width, 0.0, value.clamp(0.0, 1.0), col);
    }
    /// A smooth line through `values` (0..=1, left to right), optionally with a soft fill below.
    pub fn chart(&self, a: Rect, values: &[f32], width: f32, col: Color, fill: bool) {
        if values.len() < 2 {
            return;
        }
        let step = a.w / (values.len() - 1) as f32;
        let p = |i: usize| (a.x + i as f32 * step, a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
        let curve = |s: &ID2D1GeometrySink| unsafe {
            for i in 1..values.len() {
                let (p0, p1) = (p(i - 1), p(i));
                let mx = (p0.0 + p1.0) / 2.0;
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(mx, p0.1), point2: v2(mx, p1.1), point3: v2(p1.0, p1.1) });
            }
        };
        if fill {
            let g = self.path(|s| unsafe {
                s.BeginFigure(v2(a.x, a.bottom()), D2D1_FIGURE_BEGIN_FILLED);
                s.AddLine(v2(p(0).0, p(0).1));
                curve(s);
                s.AddLine(v2(a.right(), a.bottom()));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (Some(g), Some(b)) = (g, self.gradient(&[(0.0, col.alpha(col.a * 0.35)), (1.0, col.alpha(0.0))], (a.x, a.y), (a.x, a.bottom()))) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(p(0).0, p(0).1), D2D1_FIGURE_BEGIN_HOLLOW);
            curve(s);
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// The shadow of light letters: the same letters in black, thin, around their place. Painting on the
    /// processor keeps some 4 MB for every pass, so there are few, and on whole pixels: every fraction of
    /// one is another copy of each letter.
    fn halo(&self, col: Color, draw: impl Fn(f32, f32, &ID2D1SolidColorBrush)) {
        if !self.gfx.shared.halo.get() || col.luminance() < 0.4 {
            return;
        }
        let whole = |d: f32| (d * self.scale).round() / self.scale;
        for (x, y, dark) in [(1.0, 1.0, 0.3), (-1.0, 1.0, 0.3), (0.0, -1.0, 0.24), (0.0, 2.0, 0.24)] {
            let Some(b) = self.brush(Color::BLACK.alpha(dark * col.a)) else { return };
            draw(whole(x), whole(y), &b);
        }
    }
    /// One line, vertically centred in `a`, ending with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, a: Rect, t: TextStyle) {
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(t.color) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let Ok(f) = sh.format(t.size, t.weight, t.align, t.wrap, false) else { return };
            let utf: Vec<u16> = s.encode_utf16().collect();
            let Ok(l) = sh.dwrite.CreateTextLayout(&utf, &f, a.w, a.h) else { return };
            let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
            self.halo(t.color, |x, y, b| self.dc.DrawTextLayout(v2(a.x + x, a.y + y), &l, b, D2D1_DRAW_TEXT_OPTIONS_CLIP));
            self.dc.DrawTextLayout(v2(a.x, a.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.gfx.shared.measure(s, size, weight, None).0
    }
    /// How high the text gets when it is broken into lines of this width.
    pub fn height(&self, s: &str, size: f32, weight: u16, w: f32) -> f32 {
        self.gfx.shared.measure(s, size, weight, Some(w)).1
    }
    /// A glyph from the system icon font, centred in `a`.
    pub fn icon(&self, glyph: char, a: Rect, size: f32, col: Color) {
        if !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(col) else { return };
        if let Some(d) = (glyph as u32).checked_sub(0xF0000).and_then(|i| DRAWN.lines().nth(i as usize)?.split_once('\t')) {
            return self.drawn(d.1, a.center(size, size), &b);
        }
        unsafe {
            let Ok(f) = self.gfx.shared.format(size, 400, Align::Center, false, true) else { return };
            let mut buf = [0u16; 2];
            let grow = a.inset(-size, -size);
            let glyph = &*glyph.encode_utf16(&mut buf);
            self.halo(col, |x, y, b| self.dc.DrawText(glyph, &f, &r(rect(grow.x + x, grow.y + y, grow.w, grow.h)), b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL));
            self.dc.DrawText(glyph, &f, &r(grow), &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    /// An outline of 24×24 as large as `a`.
    fn drawn(&self, d: &str, a: Rect, b: &ID2D1SolidColorBrush) {
        let g = self.path(|s| unsafe {
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for step in outline(d) {
                match step {
                    Step::Move(x, y) => {
                        if std::mem::replace(&mut open, true) {
                            s.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        s.BeginFigure(v2(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    }
                    _ if !open => {}
                    Step::Line(x, y) => s.AddLine(v2(x, y)),
                    Step::Bend(a, b, x, y) => s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v2(a, b), point2: v2(x, y) }),
                }
            }
            if open {
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        });
        let (Some(g), m, k) = (g, self.base, a.w / 24.0) else { return };
        unsafe {
            self.dc.SetTransform(&Matrix3x2 { M11: m.M11 * k, M22: m.M22 * k, M31: m.M31 + a.x * m.M11, M32: m.M32 + a.y * m.M22, ..m });
            self.dc.FillGeometry(&g, b, None);
            self.dc.SetTransform(&m);
        }
    }
    fn upload(&self, b: &Bitmap) -> Option<ID2D1Bitmap1> {
        let gen = self.gfx.generation();
        if let Some((g, x)) = b.gpu.borrow().as_ref() {
            if *g == gen {
                return Some(x.clone());
            }
        }
        let made = unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: b.w, height: b.h },
                Some(b.bgra.as_ptr() as _),
                b.w * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        }
        .ok()?;
        *b.gpu.borrow_mut() = Some((gen, made.clone()));
        Some(made)
    }
    /// The image covering `a` (cropped, never stretched), with rounded corners.
    pub fn image(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32) {
        self.image_in(b, a, a, radius, opacity);
    }
    /// The same, with the corners of `outer`, for a picture that reaches the edge of it. Clip to `a` first.
    pub fn image_in(&self, b: &Bitmap, a: Rect, outer: Rect, radius: f32, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let k = (a.w / b.w as f32).max(a.h / b.h as f32);
        let (w, h) = (b.w as f32 * k, b.h as f32 * k);
        let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: a.cx() - w / 2.0, M32: a.cy() - h / 2.0 };
        unsafe {
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let bp = D2D1_BRUSH_PROPERTIES { opacity, transform: m };
            if let Ok(br) = self.dc.CreateBitmapBrush(&img, Some(&props), Some(&bp)) {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(outer), radiusX: radius, radiusY: radius }, &br);
            }
        }
    }
    /// The whole image inside `a`, keeping its shape.
    pub fn image_fit(&self, b: &Bitmap, a: Rect, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let k = (a.w / b.w as f32).min(a.h / b.h as f32);
        let to = r(a.center(b.w as f32 * k, b.h as f32 * k));
        unsafe { self.dc.DrawBitmap(&img, Some(&to), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// Draw inside `r` as if it were a painter of its own.
    pub fn inner(&mut self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale, (r.w, r.h));
        // Things may stick out of `r`, so only the outer limits count.
        p.seen = self.seen.offset(-r.x, -r.y);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// The same, everything in it `k` times as large.
    pub fn scaled(&mut self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M11: self.base.M11 * k, M22: self.base.M22 * k, M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale * k, (r.w / k, r.h / k));
        let s = self.seen.offset(-r.x, -r.y);
        p.seen = rect(s.x / k, s.y / k, s.w / k, s.h / k);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    pub fn clip(&mut self, a: Rect) {
        unsafe { self.dc.PushAxisAlignedClip(&r(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
        self.clips.push(self.seen);
        let s = self.seen;
        let (x, y) = (s.x.max(a.x), s.y.max(a.y));
        self.seen = rect(x, y, (s.right().min(a.right()) - x).max(0.0), (s.bottom().min(a.bottom()) - y).max(0.0));
    }
    pub fn unclip(&mut self) {
        if let Some(s) = self.clips.pop() {
            self.seen = s;
            unsafe { self.dc.PopAxisAlignedClip() }
        }
    }
    /// Black pixels of a rounded, blurred box: the shadow texture.
    pub(crate) fn raw(&self, w: u32, h: u32, bgra: &[u8]) {
        let b = Bitmap { w, h, bgra: bgra.to_vec(), gpu: RefCell::new(None) };
        if let Some(img) = self.upload(&b) {
            unsafe { self.dc.DrawBitmap(&img, Some(&r(rect(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale))), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
        }
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outlines_are_read_as_browsers_do() {
        use Step::*;
        assert_eq!(outline("M1 2h3v-1l-.5.5Z"), [Move(1.0, 2.0), Line(4.0, 2.0), Line(4.0, 1.0), Line(3.5, 1.5)]);
        assert_eq!(outline("M0 0q1 0 1 1t1 1T4 4"), [Move(0.0, 0.0), Bend(1.0, 0.0, 1.0, 1.0), Bend(1.0, 2.0, 2.0, 2.0), Bend(3.0, 2.0, 4.0, 4.0)]);
        // After closing, the next outline starts from where this one did.
        assert_eq!(outline("M5 5h1ZM1 1zm2 2"), [Move(5.0, 5.0), Line(6.0, 5.0), Move(1.0, 1.0), Move(3.0, 3.0)]);
        for l in DRAWN.lines() {
            let (name, d) = l.split_once('\t').unwrap();
            assert!(d.chars().all(|c| !c.is_ascii_alphabetic() || "MLHVQTZmlhvqtz".contains(c)), "{name}");
            let all = outline(d);
            assert!(all.len() > 3 && all.iter().all(|s| matches!(s, Move(x, y) | Line(x, y) | Bend(_, _, x, y) if (0.0..=24.0).contains(x) && (0.0..=24.0).contains(y))), "{name}");
        }
    }
    #[test]
    fn the_own_typeface_has_real_weights() {
        let sh = Gfx::fonts().unwrap();
        assert!(sh.own.is_some());
        let w = |t: &str, weight| sh.measure(t, 40.0, weight, None).0;
        let all = [400, 500, 600, 700, 800].map(|n| w("Vitral añade", n));
        assert!(all.windows(2).all(|p| p[1] > p[0] + 0.5), "{all:?}");
        assert_eq!(w("11111", 600), w("88888", 600));
        sh.set_family("Segoe UI");
        assert!((w("Vitral añade", 600) - all[2]).abs() > 1.0);
    }
}

//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::effect::{Effect, BLUR};
use crate::gfx::Gfx;
use vitral_motion::{Animated, Spring};
use vitral_shapes::color::{Color, Palette};
use vitral_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    /// The desktop, bent and blurred by us; see `liquid`. Placed like the wallpaper. And whether it takes its colour
    /// there, so that only a stronger tint covers it.
    Liquid(CompositionBrush, bool),
    Solid,
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    /// How far glass on other glass blurs that.
    frost: f32,
    shades: Rc<Shades>,
}
/// The shadows, by depth and corner. Each is made when the first piece needs it.
struct Shades {
    strength: f32,
    made: RefCell<HashMap<(u32, u32), (CompositionNineGridBrush, f32)>>,
}

impl GlassStyle {
    pub fn new(backdrop: Backdrop, scale: f32, strength: f32) -> GlassStyle {
        GlassStyle { backdrop, frost: 20.0 * scale, shades: Rc::new(Shades { strength, made: Default::default() }) }
    }
}

/// The shadow of a card, `k` times as deep as that of the player on the desktop: how far it reaches, how far in from
/// there it no longer changes, and its pixels. Two layers, as light makes them: a wide one that falls down, and a thin one where it rests.
fn card_shadow(k: f32, corner: f32, strength: f32) -> (f32, f32, u32, Vec<u8>) {
    let layers = [(20.0 * k, 14.0 * k, 0.42 * strength), (3.5 * k, 2.0 * k, 0.20 * strength)];
    let reach = (layers[0].0 * 3.0 + layers[0].1).ceil();
    let inset = reach + corner.max(layers[0].0 * 2.5).ceil();
    let n = inset as usize * 2 + 2;
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut left = vec![1.0f32; n * n];
    for (soft, down, dark) in layers {
        let shape = |x: usize, y: usize| {
            let (qx, qy) = ((x as f32 + 0.5 - half).abs() - edge + corner, (y as f32 + 0.5 - half - down).abs() - edge + corner);
            (0.5 - (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner)).clamp(0.0, 1.0)
        };
        let far = (soft * 3.0).ceil() as usize;
        let mut bell: Vec<f32> = (0..=2 * far).map(|i| (-((i as f32 - far as f32) / soft).powi(2) / 2.0).exp()).collect();
        let sum: f32 = bell.iter().sum();
        bell.iter_mut().for_each(|b| *b /= sum);
        // Along the rows, then along the columns. Beyond the picture there is nothing, and its right half is its left one.
        let blur = |at: &dyn Fn(usize, usize) -> f32, wide: usize, high: usize| -> Vec<f32> {
            let mut out = Vec::with_capacity(n * n / 2);
            for a in 0..high {
                let line: Vec<f32> = (0..n).map(|b| at(b, a)).collect();
                out.extend((0..wide).map(|b| (b.saturating_sub(far)..(b + far + 1).min(n)).map(|i| line[i] * bell[i + far - b]).sum::<f32>()));
            }
            out
        };
        let rows = blur(&shape, n / 2, n);
        // Turned over once more, so this comes out column by column.
        let all = blur(&|y, x| rows[y * (n / 2) + x], n, n / 2);
        for y in 0..n {
            for x in 0..n {
                left[y * n + x] *= 1.0 - dark * all[x.min(n - 1 - x) * n + y];
            }
        }
    }
    (reach, inset, n as u32, left.into_iter().flat_map(|l| [0, 0, 0, ((1.0 - l) * 255.0).round() as u8]).collect())
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    shadow: SpriteVisual,
    shades: RefCell<Option<Rc<Shades>>>,
    card: Cell<(u32, u32)>,
    rim: ShapeVisual,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    lifted: Cell<f32>,
    /// Light where it is pressed; only liquid glass shows it.
    glow: Cell<Animated>,
    lit: Cell<(f32, f32)>,
    bare: Cell<bool>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
    /// Takes its content out of focus.
    haze: RefCell<Option<(SpriteVisual, CompositionEffectBrush)>>,
}

const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay")]) {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        const POS: &str = "Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay)";
        let pos2 = expr(&HSTRING::from(POS))?;
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let radius = expr(h!("Vector2(Min(g.r, g.h / 2), Min(g.r, g.h / 2))"))?;

        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &pos2)?;
        geo.StartAnimation(h!("Size"), &size)?;
        geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let (backdrop, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        for v in [&backdrop, &tint] {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        let rim = c.CreateShapeVisual()?;
        rim.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        let line = c.CreateRoundedRectangleGeometry()?;
        line.StartAnimation(h!("Offset"), &expr(h!("Vector2(g.px - g.w * g.ax + 0.5, g.py - g.h * g.ay + 0.5)"))?)?;
        line.StartAnimation(h!("Size"), &expr(h!("Vector2(Max(g.w - 1, 0), Max(g.h - 1, 0))"))?)?;
        line.StartAnimation(h!("CornerRadius"), &expr(h!("Vector2(Min(g.r, g.h / 2) - 0.5, Min(g.r, g.h / 2) - 0.5)"))?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&line)?;
        shape.SetStrokeThickness(1.0)?;
        rim.Shapes()?.Append(&shape)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            tint,
            shadow,
            shades: Default::default(),
            card: Default::default(),
            rim,
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            lifted: Cell::new(0.0),
            glow: Cell::new(Animated::new(0.0)),
            lit: Cell::new((0.0, 0.0)),
            bare: Cell::new(false),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
            haze: RefCell::new(None),
        })
    }

    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.sheet()?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// Whether there is such glass under it now. Without any, its own blur only takes away what is left to see of the desktop.
    pub fn lies_on_glass(&self, on: bool) -> Result<()> {
        self.frost.borrow().as_ref().map_or(Ok(()), |f| f.SetIsVisible(on))
    }
    /// Something as large as the glass, wherever that goes.
    fn sheet(&self) -> Result<SpriteVisual> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        Ok(v)
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    /// Without any line around it, as far as its glass is the clear one. Before `style`.
    pub fn bare(&self) {
        self.bare.set(true);
    }
    /// Whether it casts a shadow.
    pub fn shade(&self, on: bool) -> Result<()> {
        self.shadow.SetIsVisible(on)
    }

    pub fn style(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        let c = &self.gfx.compositor;
        match &s.backdrop {
            Backdrop::Live => {
                if let Ok(behind) = c.CreateHostBackdropBrush() {
                    // Raw blur washes colours out; put some life back.
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let src = src.cast::<IGraphicsEffectSource>()?;
                    let fx = match p.held {
                        true => Effect::saturation(Effect::hold(src).cast()?, 1.9),
                        false => Effect::saturation(src, if p.dark { 1.55 } else { 1.35 }),
                    };
                    let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.backdrop.SetBrush(&brush)?;
                } else {
                    self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
                }
            }
            Backdrop::Wallpaper(b) | Backdrop::Liquid(b, _) => self.backdrop.SetBrush(b)?,
            Backdrop::Solid => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?,
        }
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live | Backdrop::Liquid(..));
            if live {
                let src = CompositionEffectSourceParameter::Create(h!("below"))?;
                let brush = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, s.frost))?.CreateBrush()?;
                brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
                f.SetBrush(&brush)?;
            }
            f.SetIsVisible(live)?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        if let Backdrop::Wallpaper(_) | Backdrop::Liquid(..) = s.backdrop {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            self.backdrop.SetSize(self.rim.Size()?)?;
        } else {
            self.backdrop.StartAnimation(h!("Offset"), &expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
            self.backdrop.StartAnimation(h!("Size"), &expr(h!("Vector2(g.w, g.h)"))?)?;
        }
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        // Clear liquid glass takes its colour in the shader: only a stronger tint than the least covers it, and what one chose.
        let least = if p.dark { 0.3 } else { 0.566 };
        let thin = |t: Color| {
            if !matches!(s.backdrop, Backdrop::Liquid(_, true)) {
                return t;
            }
            let a = ((t.a - least).max(0.0) / (0.95 - least)).powi(2).min(1.0);
            t.alpha(a + (1.0 - a) * p.cover)
        };
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(thin(p.tint.0)))?)?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(thin(p.tint.1)))?)?;
        self.tint.SetBrush(&tint)?;

        // Liquid glass brings its own edge.
        let edge = p.rim.alpha(p.rim.a * match s.backdrop {
            Backdrop::Liquid(_, true) if self.bare.get() => 0.0,
            Backdrop::Liquid(..) => 0.4,
            _ => 1.0,
        });
        let rim = c.CreateLinearGradientBrush()?;
        rim.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(edge))?)?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(edge.alpha(edge.a * 0.3)))?)?;
        self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?.SetStrokeBrush(&rim)?;

        self.shades.replace(Some(s.shades.clone()));
        self.cast()
    }

    /// How deep its shadow is, and the corners of that in pixels.
    pub fn as_card(&self, k: f32, corner: f32) -> Result<()> {
        let card = (((k * 64.0).round() as u32).max(1), corner.round() as u32);
        if self.card.replace(card) == card {
            return Ok(());
        }
        self.cast()
    }
    fn cast(&self) -> Result<()> {
        let (shades, card) = (self.shades.borrow(), self.card.get());
        let Some(s) = shades.as_ref().filter(|_| card.0 > 0) else { return Ok(()) };
        let made = s.made.borrow().get(&card).cloned();
        let (brush, r) = match made {
            Some(m) => m,
            None => {
                let (r, inset, n, px) = card_shadow(card.0 as f32 / 64.0, card.1 as f32, s.strength);
                let layer = self.gfx.layer()?;
                layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
                layer.stretch()?;
                let nine = self.gfx.compositor.CreateNineGridBrush()?;
                nine.SetInsets(inset)?;
                nine.SetSource(layer.brush())?;
                s.made.borrow_mut().insert(card, (nine.clone(), r));
                (nine, r)
            }
        };
        self.shadow.SetBrush(&brush)?;
        self.shadow.StartAnimation(h!("Offset"), &self.expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {r}, g.py - g.h * g.ay - {r}, 0)")))?)?;
        self.shadow.StartAnimation(h!("Size"), &self.expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", r * 2.0, r * 2.0)))?)
    }

    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.rim.SetSize(s)?;
        self.content.Parent()?.cast::<Visual>()?.SetSize(s)
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    /// The same, but the content is as large as the glass at any moment, and fills it.
    pub fn pin_along(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        self.pin(v, w, h)?;
        let (ax, ay) = self.anchor.get();
        v.SetCenterPoint(Vector3 { X: w * ax, Y: h * ay, Z: 0.0 })?;
        for n in SIDES {
            v.StartAnimation(n, &self.expr(&HSTRING::from(format!("Max(g.w / {w}, g.h / {h})")))?)?;
        }
        Ok(())
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn pane(&self) -> crate::liquid::Pane {
        crate::liquid::Pane { values: *self.values.borrow(), anchor: self.anchor.get(), rainbow: false, turns: false, glow: self.glow.get(), lit: self.lit.get(), bare: self.bare.get() }
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Swell a little under the finger, by as much on the largest as on the smallest: `by` pixels on each side.
    pub fn press(&self, down: bool, by: f32, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 1.0 + (2.0 * by / r.w.max(r.h).max(1.0)).min(0.08) } else { 1.0 }, on, Duration::ZERO)
    }
    /// Light up at a point of the window; `None` when it is let go. Without a spring there is no light.
    pub fn light(&self, at: Option<(f32, f32)>, on: Option<Spring>) {
        let mut glow = self.glow.get();
        glow.go(Instant::now(), if at.is_some() && on.is_some() { 1.0 } else { 0.0 }, on);
        self.glow.set(glow);
        if let Some(at) = at {
            self.lit.set(at);
        }
    }
    /// The light goes along with the finger.
    pub fn lead(&self, at: (f32, f32)) {
        self.lit.set(at);
    }
    /// Rise towards the pointer by `dy` pixels; 0 to lie down again.
    pub fn lift(&self, dy: f32, on: Option<Spring>) -> Result<()> {
        if self.lifted.replace(dy) == dy {
            return Ok(());
        }
        go(&self.root, h!("Offset.Y"), None, dy, on, Duration::ZERO)
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub(crate) fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner, with a bounce if there is a spring for it.
    pub fn pop_in(&self, from: (f32, f32), time: Duration, on: Option<Spring>) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        match on {
            Some(_) => scale(&self.root, Some(0.88), 1.0, on, Duration::ZERO),
            None => zoom(&self.root, Some(0.93), 1.0, time),
        }
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        zoom(&self.root, None, 0.96, time)
    }
    /// Its content goes out of focus by `from`, or is, and comes to `to`.
    pub fn haze(&self, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
        if time.is_zero() {
            return Ok(());
        }
        let c = &self.gfx.compositor;
        let mut haze = self.haze.borrow_mut();
        if haze.is_none() {
            let v = self.sheet()?;
            let src = CompositionEffectSourceParameter::Create(h!("below"))?;
            let names: windows_collections::IIterable<HSTRING> = vec![BLUR.clone()].into();
            let b = c.CreateEffectFactoryWithProperties(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, 0.0), &names)?.CreateBrush()?;
            b.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
            v.SetBrush(&b)?;
            self.content.Parent()?.Children()?.InsertAtTop(&v)?;
            *haze = Some((v, b));
        }
        let (v, b) = haze.as_ref().unwrap();
        // Slower to begin with than what moves, or nobody would see it.
        let soft = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.3, Y: 1.0 })?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        if let Some(f) = from {
            a.InsertKeyFrame(0.0, f)?;
        }
        a.InsertKeyFrameWithEasingFunction(1.0, to, &soft)?;
        a.SetDuration(span(time))?;
        b.Properties()?.StartAnimation(BLUR, &a)?;
        // In focus again, it costs nothing.
        let a = c.CreateScalarKeyFrameAnimation()?;
        [(0.0, 1.0), (0.99, 1.0), (1.0, if to > 0.0 { 1.0 } else { 0.0 })].iter().try_for_each(|(t, o)| a.InsertKeyFrame(*t, *o))?;
        a.SetDuration(span(time))?;
        v.StartAnimation(h!("Opacity"), &a)
    }
    /// Its shape, made so small that it fits into `r`.
    fn inside(&self, r: Rect) -> Shape {
        let s = self.target();
        let k = (r.w / s.rect.w).min(r.h / s.rect.h).min(1.0);
        Shape { rect: r.center(s.rect.w * k, s.rect.h * k), radius: s.radius * k }
    }
    /// Grow out of `from`. `seen`: something that looked like this was just there.
    pub fn unfold(&self, from: Rect, seen: bool, on: Option<Spring>, time: Duration) -> Result<()> {
        self.show()?;
        let to = self.target();
        self.move_to(self.inside(from), None)?;
        self.move_to(to, on)?;
        fade(&self.root, Some(if seen { 1.0 } else { 0.0 }), 1.0, time, Duration::ZERO)
    }
    /// Go back into it, and be gone after `time`.
    pub fn fold(&self, into: Rect, on: Option<Spring>, time: Duration) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        self.move_to(self.inside(into), on)?;
        fade(&self.root, None, 0.0, time.mul_f32(0.4), time.mul_f32(0.6))
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Be where it was heading, whatever has become of the way there: see `Carrier::settle`.
    pub fn settle(&self) -> Result<()> {
        let now = Instant::now();
        for (a, name) in self.values.borrow_mut().iter_mut().zip(NAMES) {
            let to = a.target();
            drive(&self.gfx.compositor, &self.props, name, a, to, None, now)?;
        }
        put(&self.root, h!("Offset.Y"), self.lifted.get())?;
        if self.visible() { self.show() } else { Ok(()) }
    }
    /// Finish a `pop_out`. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None),
            other => Ok(other),
        }
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    let from = a.value(now);
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            x.SetInitialValue(&single(from)?)?;
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            props.StartAnimation(name, &x)
        }
        _ => {
            props.InsertScalar(name, target)?;
            put(props, name, target)
        }
    }
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| v.StartAnimation(n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    o.StartAnimation(name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// It once was made for smaller corners than the card has, and stuck out behind them.
    #[test]
    fn the_shadow_has_the_shape_of_the_card() {
        let (reach, inset, n, px) = card_shadow(1.0, 47.0, 1.0);
        let at = |x: f32, y: f32| px[(y as usize * n as usize + x as usize) * 4 + 3];
        let (r, far) = (reach, n as f32 - 1.0);
        assert!(inset - reach < 173.0, "the player is 346 wide");
        // Just outside its corners it is fainter than beside its edges, and it ends before the picture does.
        assert!(at(r + 6.0, r + 6.0) < at(r - 1.0, n as f32 / 2.0) && at(r + 6.0, far - r - 6.0) < at(n as f32 / 2.0, far - r + 1.0));
        assert!((0..n).all(|i| at(i as f32, 0.0) <= 1 && at(0.0, i as f32) <= 1 && at(i as f32, far) <= 1));
        // More of it below than above, the same on both sides, and never a black line.
        assert!(at(n as f32 / 2.0, far - r + 1.0) > at(n as f32 / 2.0, r - 1.0));
        assert!((0..n).all(|y| at(3.0 + r / 2.0, y as f32) == at(far - (3.0 + r / 2.0).floor(), y as f32)));
        assert!(at(n as f32 / 2.0, far - r + 1.0) < 128);
    }
}

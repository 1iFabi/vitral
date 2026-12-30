//! Draws the fan of wallpapers over a whole screen, on the graphics card.
use crate::gfx::Gfx;
use crate::liquid::{self, Lens};
use crate::painter::{Align, Painter, TextStyle};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows::UI::Composition::*;
use windows_numerics::Matrix3x2;

/// The edge of the screen the hub is at: the panes reach into the screen from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}
impl Side {
    /// The edge nearest to this point, by its share of the screen, so that a wide one is not all top and bottom.
    /// In the very middle it is the bottom.
    pub fn near((x, y): (f32, f32), (w, h): (f32, f32)) -> Side {
        let all = [(Side::Bottom, 1.0 - y / h), (Side::Top, y / h), (Side::Left, x / w), (Side::Right, 1.0 - x / w)];
        all.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(Side::Bottom, |s| s.0)
    }
    /// The way angles grow, and the way into the screen.
    pub(crate) fn axes(self) -> [f32; 4] {
        match self {
            Side::Top => [1.0, 0.0, 0.0, 1.0],
            Side::Bottom => [1.0, 0.0, 0.0, -1.0],
            Side::Left => [0.0, 1.0, 1.0, 0.0],
            Side::Right => [0.0, 1.0, -1.0, 0.0],
        }
    }
    /// Where the hub is, this far from its edge.
    fn hub(self, (w, h): (f32, f32), off: f32) -> (f32, f32) {
        match self {
            Side::Top => (w / 2.0, off),
            Side::Bottom => (w / 2.0, h - off),
            Side::Left => (off, h / 2.0),
            Side::Right => (w - off, h / 2.0),
        }
    }
    /// The angle and the distance of a point from the hub.
    pub fn polar(self, (x, y): (f32, f32), size: (f32, f32), off: f32) -> (f32, f32) {
        let ((hx, hy), a) = (self.hub(size, off), self.axes());
        let (x, y) = (x - hx, y - hy);
        let (across, into) = (x * a[0] + y * a[1], x * a[2] + y * a[3]);
        (across.atan2(into), across.hypot(into))
    }
    pub fn upright(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

/// A picture on the graphics card.
#[derive(Clone)]
pub struct Pic {
    view: ID3D11ShaderResourceView,
    w: f32,
    h: f32,
}
/// Puts pictures there, from any thread.
#[derive(Clone)]
pub struct Loader(ID3D11Device);
impl Loader {
    pub fn load(&self, w: u32, h: u32, bgra: &[u8]) -> Result<Pic> {
        if w == 0 || h == 0 || bgra.len() < w as usize * h as usize * 4 {
            return Err(E_INVALIDARG.into());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
        let mut t = None;
        unsafe { self.0.CreateTexture2D(&desc, Some(&data), Some(&mut t))? };
        Ok(Pic { view: liquid::view(&self.0, &t.ok_or(E_FAIL)?)?, w: w as f32, h: h as f32 })
    }
}

/// What a pane shows: a small picture first, the whole one when it is there.
#[derive(Clone, Copy, Default)]
pub struct Sight<'a> {
    pub small: Option<&'a Pic>,
    pub full: Option<&'a Pic>,
    /// How far the one has become the other, and how far anything can be seen at all.
    pub sharp: f32,
    pub seen: f32,
}
pub struct Pane<'a> {
    pub from: f32,
    pub to: f32,
    pub light: f32,
    pub front: f32,
    pub tint: Color,
    pub sight: Sight<'a>,
}
/// What can be pressed besides the panes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Search,
    Take,
    Left,
    Right,
    Tab,
    /// Part of a sign that does nothing.
    Rest,
}
pub struct Scene<'a> {
    pub panes: Vec<Pane<'a>>,
    /// The picture that runs into all others, once it does.
    pub flood: Option<Sight<'a>>,
    pub lines: f32,
    pub melt: f32,
    pub accent: Color,
    /// Seconds, for the light on what is still to come.
    pub age: f32,
    /// How much there is of the hub and of the name.
    pub there: f32,
    /// Colour, angle and light.
    pub petals: Vec<(Color, f32, f32)>,
    /// What was typed, what the one in the middle is, and the key that takes it.
    pub words: [&'a str; 3],
    /// What stands where nothing was typed yet.
    pub hint: &'a str,
    /// What the arrows and the wheel do, and what Tab does; empty: nothing.
    pub signs: [&'a str; 2],
    /// The search was pressed: it shows where the letters go.
    pub writing: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    size: [f32; 2],
    unit: f32,
    far: f32,
    span: [f32; 2],
    light: f32,
    front: f32,
    flood: f32,
    reach: f32,
    melt: f32,
    seen: f32,
    accent: [f32; 3],
    sharp: f32,
    tint: [f32; 3],
    age: f32,
    fit: [f32; 4],
    mid_fit: [f32; 4],
    mid_sharp: f32,
    hub: [f32; 2],
    pad: f32,
    axes: [f32; 4],
}

/// How high the name's glass is, and the signs beside it.
const TALL: f32 = 46.0;
const SIGNS: f32 = 38.0;

/// Everything but where it goes to.
struct Brush {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    params: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    lens: Lens,
    gfx: Rc<Gfx>,
    dc: ID2D1DeviceContext,
    w: u32,
    h: u32,
    scale: f32,
    side: Side,
    hub: f32,
    icons: RefCell<Option<ID2D1Bitmap1>>,
    /// Where the signs were drawn, the small ones before what they lie on.
    places: RefCell<Vec<(Sign, Rect)>>,
}
impl Brush {
    fn new(gfx: &Rc<Gfx>, d: &ID3D11Device, (w, h): (u32, u32), scale: f32, side: Side, hub: f32) -> Result<Brush> {
        unsafe {
            let shader = |entry, target| liquid::compile(include_str!("fan.hlsl"), entry, target);
            let (mut vs, mut ps, mut params, mut sampler, mut blend, mut raster) = (None, None, None, None, None, None);
            d.CreateVertexShader(&shader(s!("vs_main"), s!("vs_4_0"))?, None, Some(&mut vs))?;
            d.CreatePixelShader(&shader(s!("ps_pane"), s!("ps_4_0"))?, None, Some(&mut ps))?;
            d.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut params))?;
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            d.CreateSamplerState(
                &D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: clamp, AddressV: clamp, AddressW: clamp, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() },
                Some(&mut sampler),
            )?;
            let over = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut all = D3D11_BLEND_DESC::default();
            all.RenderTarget[0] = over;
            d.CreateBlendState(&all, Some(&mut blend))?;
            d.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ..Default::default() }, Some(&mut raster))?;
            let paint = gfx.factory.CreateDevice(&d.cast::<IDXGIDevice>()?)?;
            Ok(Brush {
                ctx: d.GetImmediateContext()?,
                vs: vs.ok_or(E_FAIL)?,
                ps: ps.ok_or(E_FAIL)?,
                params: params.ok_or(E_FAIL)?,
                sampler: sampler.ok_or(E_FAIL)?,
                blend: blend.ok_or(E_FAIL)?,
                raster: raster.ok_or(E_FAIL)?,
                lens: Lens::new(d, w, h, scale)?,
                gfx: gfx.clone(),
                dc: paint.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
                device: d.clone(),
                w,
                h,
                scale,
                side,
                hub,
                icons: Default::default(),
                places: Default::default(),
            })
        }
    }
    /// How much of a picture fits, filling the screen the way Windows does.
    fn fit(&self, s: &Sight) -> [f32; 4] {
        let one = |p: Option<&Pic>| {
            let Some(p) = p else { return [1.0, 1.0] };
            let (sx, sy) = (self.w as f32 / p.w, self.h as f32 / p.h);
            let k = sx.max(sy);
            [sx / k, sy / k]
        };
        let (a, b) = (one(s.small.or(s.full)), one(s.full));
        [a[0], a[1], b[0], b[1]]
    }
    fn draw(&self, to: &ID3D11Texture2D, s: &Scene) -> Result<()> {
        unsafe {
            let c = &self.ctx;
            let target = liquid::target(&self.device, to)?;
            c.ClearRenderTargetView(&target, &[0.0, 0.0, 0.0, 0.38 * s.lines]);
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.RSSetState(&self.raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.w as f32, Height: self.h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.params.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let mid = s.flood.unwrap_or_default();
            let three = |v: Color| [v.r, v.g, v.b];
            // A fan that goes all the way round leaves nothing open behind its hub, where the last two meet.
            let ends = s.panes.iter().fold((-1.85f32, 1.85f32), |e, p| (e.0.min(p.from), e.1.max(p.to)));
            // A few panes leave the sides of the screen open: there the picture that was chosen runs in behind them.
            let open = ends.0 == -1.85 || ends.1 == 1.85;
            let behind = s.flood.filter(|_| open).zip(s.panes.first()).map(|(sight, p)| Pane {
                from: -4.0,
                to: 4.0,
                light: 1.0,
                front: s.panes.iter().fold(1.0, |f, p| p.front.min(f)),
                tint: p.tint,
                sight: Sight { seen: 1.0, ..sight },
            });
            let unit = self.h as f32 / 720.0;
            let size = (self.w as f32 / unit, 720.0);
            let hub = self.side.hub(size, self.hub);
            // From the side of a very wide screen it is further to the other end than anywhere else.
            let far = (hub.0.max(size.0 - hub.0).hypot(hub.1.max(size.1 - hub.1)) + 60.0).max(1750.0);
            // The one in the middle last: its lines lie over its neighbours.
            for (p, flood) in behind.iter().map(|p| (p, false)).chain(s.panes.iter().rev().map(|p| (p, s.flood.is_some()))) {
                let v = Params {
                    size: [self.w as f32, self.h as f32],
                    unit,
                    far,
                    span: [if p.from == ends.0 { -4.0 } else { p.from }, if p.to == ends.1 { 4.0 } else { p.to }],
                    light: p.light,
                    front: p.front,
                    flood: flood as u8 as f32,
                    reach: s.lines,
                    melt: s.melt,
                    seen: if p.sight.small.or(p.sight.full).is_some() { p.sight.seen } else { 0.0 },
                    accent: three(s.accent),
                    sharp: if p.sight.full.is_some() { p.sight.sharp } else { 0.0 },
                    tint: three(p.tint),
                    age: s.age,
                    fit: self.fit(&p.sight),
                    mid_fit: self.fit(&mid),
                    mid_sharp: if mid.full.is_some() { mid.sharp } else { 0.0 },
                    hub: [hub.0, hub.1],
                    pad: 0.0,
                    axes: self.side.axes(),
                };
                c.UpdateSubresource(&self.params, 0, None, &v as *const _ as _, 0, 0);
                let of = |p: Option<&Pic>| p.map(|p| p.view.clone());
                c.PSSetShaderResources(0, Some(&[of(p.sight.small.or(p.sight.full)), of(p.sight.full), of(mid.small.or(mid.full)), of(mid.full)]));
                c.Draw(3, 0);
            }
            c.PSSetShaderResources(0, Some(&[None, None, None, None]));
            if let (Some(i), true) = (&*self.icons.borrow(), s.flood.is_some() && s.melt > 0.0) {
                c.OMSetRenderTargets(None, None);
                self.on_sheet(to, || self.dc.DrawBitmap(i, None, s.melt, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None))?;
            }
            if s.there > 0.01 {
                self.name(to, &target, s)?;
            }
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetRenderTargets(None, None);
            c.Flush();
            Ok(())
        }
    }
    /// Direct2D draws on the same picture.
    unsafe fn on_sheet(&self, to: &ID3D11Texture2D, draw: impl FnOnce()) -> Result<()> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let sheet = self.dc.CreateBitmapFromDxgiSurface(&to.cast::<IDXGISurface>()?, Some(&props))?;
        self.dc.SetTarget(&sheet);
        self.dc.BeginDraw();
        self.dc.SetTransform(&Matrix3x2::identity());
        draw();
        let r = self.dc.EndDraw(None, None);
        self.dc.SetTarget(None);
        r
    }
    /// What lies on the desktop comes back with the picture that was chosen: BGRA, premultiplied.
    fn icons(&self, w: u32, h: u32, bgra: &[u8]) -> Result<()> {
        if bgra.len() < w as usize * h as usize * 4 {
            return Err(E_INVALIDARG.into());
        }
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        let b = unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(bgra.as_ptr() as _), w * 4, &props)? };
        *self.icons.borrow_mut() = Some(b);
        Ok(())
    }
    /// The hub, and the glass with the name.
    unsafe fn name(&self, to: &ID3D11Texture2D, target: &ID3D11RenderTargetView, s: &Scene) -> Result<()> {
        let (k, sh) = (self.scale, &self.gfx.shared);
        let (w, h) = (self.w as f32 / k, self.h as f32 / k);
        let [typed, name, key] = s.words;
        const SIZE: f32 = 16.5;
        let long = |t: &str, size, weight| if t.is_empty() { 0.0 } else { sh.measure(t, size, weight, None).0.ceil() + 1.0 };
        let first = if typed.is_empty() { s.hint } else { typed };
        let glass = if s.hint.is_empty() { 0.0 } else { 26.0 };
        let (a, c) = (long(first, SIZE, 600), long(key, 12.0, 600));
        let b = long(name, SIZE, 600).min(w * 0.5).min((w - 180.0 - a - c).max(80.0));
        let gaps = [first, name].iter().filter(|t| !t.is_empty()).count() as f32 * 12.0;
        let wide = 44.0 + glass + a + b + if key.is_empty() { gaps - 12.0 } else { c + 16.0 + gaps };
        let up = self.side == Side::Bottom;
        let y = if up { h * 0.055 } else { h * 0.945 - TALL };
        let (pw, ph) = (wide * (0.8 + 0.2 * s.there), TALL * (0.8 + 0.2 * s.there));
        let pill = rect((w - pw) / 2.0, y + (TALL - ph) / 2.0, pw, ph);
        let named = !(first.is_empty() && name.is_empty());
        if named {
            let px = rect(pill.x * k, pill.y * k, pill.w * k, pill.h * k);
            let near = liquid::cut(px, 60.0 * k, self.w, self.h, 1.0);
            let from = D3D11_BOX { left: near.left as u32, top: near.top as u32, front: 0, right: near.right as u32, bottom: near.bottom as u32, back: 1 };
            self.lens.copy(to, &from);
            self.lens.draw(target, &[liquid::Place::new(px, px.h / 2.0, true)], (liquid::Shade::Dark, Color::WHITE, false), s.there - 3.0);
        }
        self.ctx.OMSetRenderTargets(None, None);
        self.places.borrow_mut().clear();
        self.on_sheet(to, || {
            let base = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 };
            let p = Painter::new(&self.dc, &self.gfx, base, k, (w, h));
            let u = h / 720.0;
            p.rose(self.side.hub((w, h), self.hub * u), u * (0.5 + 0.5 * s.there), self.side, s.there, &s.petals);
            if named {
                // A shadow around it, not under it: the glass is there already.
                for i in 0..9 {
                    let by = i as f32 * 1.5 + 1.5;
                    p.stroke(rect(pill.x - by, pill.y - by * 0.7, pill.w + 2.0 * by, pill.h + by * 1.9), pill.h, 1.5, Color::BLACK.alpha(0.15 * s.there * (1.0 - i as f32 / 9.0).powi(2)));
                }
                p.stroke(pill, pill.h / 2.0, 1.2, Color::WHITE.alpha(0.42 * s.there));
            }
            let ink = Color::WHITE.alpha(s.there * s.there);
            let mut x = pill.cx() - wide / 2.0 + 22.0;
            if glass > 0.0 {
                p.icon('\u{E721}', rect(x, pill.y, 16.0, pill.h), 16.0, ink.alpha(ink.a * 0.7));
                x += glass;
                if s.writing && typed.is_empty() {
                    p.fill(rect(x - 4.0, pill.cy() - 10.0, 1.6, 20.0), 0.8, ink);
                }
                self.keys(&p, if up { y + TALL + 12.0 } else { y - 12.0 - SIGNS }, w, s);
            }
            let mut put = |t: &str, long: f32, size: f32, col: Color| {
                if !t.is_empty() {
                    p.text(t, rect(x, pill.y, long, pill.h), TextStyle { size, weight: 600, align: Align::Left, color: col, wrap: false });
                    x += long + 12.0;
                }
            };
            put(first, a, SIZE, if typed.is_empty() { ink.alpha(ink.a * 0.72) } else { s.accent.mix(ink, 0.7).alpha(ink.a) });
            put(name, b, SIZE, ink);
            if !key.is_empty() {
                let cap = rect(x, pill.cy() - 11.0, c + 16.0, 22.0);
                p.stroke(cap, 7.0, 1.0, ink.alpha(ink.a * 0.45));
                p.text(key, cap, TextStyle { size: 12.0, weight: 600, align: Align::Center, color: ink.alpha(ink.a * 0.85), wrap: false });
                self.places.borrow_mut().push((Sign::Take, cap));
            }
            self.places.borrow_mut().push((Sign::Search, pill));
        })
    }
    /// What turns the fan and what Tab does: the arrow keys and the wheel of the mouse, each with its word.
    fn keys(&self, p: &Painter, y: f32, w: f32, s: &Scene) {
        const PAD: f32 = 7.0;
        const KEY: f32 = SIGNS - 2.0 * PAD;
        let there = s.there * s.there;
        let (ink, line) = (Color::WHITE.alpha(0.94 * there), Color::WHITE.alpha(0.5 * there));
        let style = |align| TextStyle { size: 13.5, weight: 600, align, color: ink, wrap: false };
        let long = |t: &str| p.measure(t, 13.5, 600).ceil() + 2.0;
        let cap = |a: Rect| {
            p.fill(a, 6.0, Color::WHITE.alpha(0.08 * there));
            p.stroke(a, 6.0, 1.2, line);
        };
        let [turn, tab] = s.signs;
        let one = PAD + KEY * 2.0 + 4.0 + 12.0 + 27.0 + 10.0 + long(turn) + 14.0;
        let two = if tab.is_empty() { 0.0 } else { PAD + 40.0 + 10.0 + long(tab) + 14.0 };
        let mut x = (w - one - two - if two > 0.0 { 10.0 } else { 0.0 }) / 2.0;
        // Dark enough for white letters on a white picture.
        let strip = |x: f32, long: f32| p.fill(rect(x, y, long, SIGNS), 13.0, Color::BLACK.alpha(0.56 * there));
        let top = y + PAD;
        strip(x, one);
        let mut places = self.places.borrow_mut();
        for (i, arrow) in if self.side.upright() { ['\u{E74A}', '\u{E74B}'] } else { ['\u{E72B}', '\u{E72A}'] }.into_iter().enumerate() {
            let a = rect(x + PAD + i as f32 * (KEY + 4.0), top, KEY, KEY);
            cap(a);
            p.icon(arrow, a, 12.0, ink);
            places.push(([Sign::Left, Sign::Right][i], a));
        }
        places.push((Sign::Rest, rect(x, y, one, SIGNS)));
        // The mouse: two buttons, the wheel between them, and the ways it turns.
        let m = rect(x + PAD + KEY * 2.0 + 16.0, top, 17.0, KEY);
        p.stroke(m, 8.5, 1.5, ink);
        p.fill(rect(m.cx() - 1.5, m.y + 5.0, 3.0, 7.0), 1.5, ink);
        for (glyph, at) in [('\u{E70E}', m.y), ('\u{E70D}', m.cy())] {
            p.icon(glyph, rect(m.right() + 3.0, at, 9.0, KEY / 2.0), 9.0, ink);
        }
        p.text(turn, rect(m.right() + 20.0, y, long(turn), SIGNS), style(Align::Left));
        if two > 0.0 {
            x += one + 10.0;
            strip(x, two);
            places.push((Sign::Tab, rect(x, y, two, SIGNS)));
            let a = rect(x + PAD, top, 40.0, KEY);
            cap(a);
            p.text("Tab", a, style(Align::Center));
            p.text(tab, rect(a.right() + 10.0, y, long(tab), SIGNS), style(Align::Left));
        }
    }
}

/// The screen it is drawn on.
pub struct Stage {
    brush: Brush,
    swap: IDXGISwapChain1,
    visual: SpriteVisual,
    gfx: Rc<Gfx>,
}
impl Stage {
    /// The size is in pixels. `show` is the visual that goes into the window.
    pub fn new(gfx: &Rc<Gfx>, monitor: isize, (w, h): (u32, u32), scale: f32, side: Side, hub: f32) -> Result<Stage> {
        let device = liquid::device_for(monitor).map(|d| d.0).or_else(|_| any_device(D3D_DRIVER_TYPE_HARDWARE)).or_else(|_| any_device(D3D_DRIVER_TYPE_WARP))?;
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let dx = device.cast::<IDXGIDevice1>()?;
            dx.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dx.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForComposition(&device, &desc, None)?;
            let surface = gfx.compositor.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&swap)?;
            let visual = gfx.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
            visual.SetSize(windows_numerics::Vector2 { X: w as f32, Y: h as f32 })?;
            Ok(Stage { brush: Brush::new(gfx, &device, (w, h), scale, side, hub)?, swap, visual, gfx: gfx.clone() })
        }
    }
    pub fn visual(&self) -> &SpriteVisual {
        &self.visual
    }
    /// The same picture once more, for another window.
    pub fn twin(&self) -> Result<SpriteVisual> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.SetBrush(&self.visual.Brush()?)?;
        v.SetSize(self.visual.Size()?)?;
        Ok(v)
    }
    pub fn icons(&self, w: u32, h: u32, bgra: &[u8]) -> Result<()> {
        self.brush.icons(w, h, bgra)
    }
    /// The sign at this point, in pixels.
    pub fn sign(&self, x: i32, y: i32) -> Option<Sign> {
        let (x, y) = (x as f32 / self.brush.scale, y as f32 / self.brush.scale);
        self.brush.places.borrow().iter().find(|p| p.1.contains(x, y)).map(|p| p.0)
    }
    pub fn loader(&self) -> Loader {
        Loader(self.brush.device.clone())
    }
    /// Draws, and waits until the screen can show it.
    pub fn draw(&self, s: &Scene) -> Result<()> {
        unsafe {
            self.brush.draw(&self.swap.GetBuffer(0)?, s)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
    /// One of its two places fades away in this time.
    pub fn fade(&self, v: &SpriteVisual, time: std::time::Duration) -> Result<()> {
        let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, 0.0)?;
        a.SetDuration(time.into())?;
        v.StartAnimation(h!("Opacity"), &a)
    }
}
pub(crate) fn any_device(kind: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut d = None;
    unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, None)? };
    d.ok_or(E_FAIL.into())
}

/// One picture of it in memory, drawn on the processor: BGRA. The pictures are put there by `make`.
pub fn offscreen<R>(gfx: &Rc<Gfx>, (w, h): (u32, u32), scale: f32, side: Side, hub: f32, make: impl FnOnce(&Loader, &dyn Fn(&Scene) -> Result<Vec<u8>>) -> Result<R>) -> Result<R> {
    let d = any_device(D3D_DRIVER_TYPE_WARP)?;
    let brush = Brush::new(gfx, &d, (w, h), scale, side, hub)?;
    let to = liquid::texture(&d, w, h, D3D11_BIND_RENDER_TARGET)?;
    let shot = |s: &Scene| unsafe {
        brush.draw(&to, s)?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut t = None;
        d.CreateTexture2D(&desc, None, Some(&mut t))?;
        let t = t.ok_or(E_FAIL)?;
        brush.ctx.CopyResource(&t, &to);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        brush.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let out = (0..h as usize).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4).to_vec()).collect();
        brush.ctx.Unmap(&t, 0);
        Ok(out)
    };
    make(&Loader(d.clone()), &shot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::fan::{Fan, Phase, HUB};
    use windows::Win32::System::WinRT::*;

    const ALL: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];

    #[test]
    fn it_comes_out_of_the_nearest_edge() {
        for (w, h) in [(1920.0, 1080.0), (5120.0, 1440.0), (1080.0, 1920.0)] {
            let near = |x: f32, y: f32| Side::near((x * w, y * h), (w, h));
            assert_eq!([near(0.5, 0.1), near(0.5, 0.9), near(0.1, 0.5), near(0.9, 0.5)], ALL);
            assert_eq!(near(0.5, 0.5), Side::Bottom);
            assert_eq!([near(0.3, 0.4), near(0.02, 0.05)], [Side::Left; 2]);
        }
    }
    /// What is pressed is the pane that is seen there, on every side and on every shape of screen; none ends too early.
    #[test]
    fn a_press_meets_the_pane_that_is_drawn_there() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let f = open(1.5);
        let cols: Vec<Color> = (0..16).map(|i| Color { r: (i % 4) as f32 / 3.0, g: (i / 4) as f32 / 3.0, b: 0.4, a: 1.0 }).collect();
        for (w, h) in [(640u32, 360u32), (1280, 360), (360, 640)] {
            for side in ALL {
                offscreen(&gfx, (w, h), 1.0, side, HUB, |put, shot| {
                    let pics: Vec<Pic> = cols.iter().map(|c| put.load(1, 1, &[c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8)).unwrap()).collect();
                    let sight = |i: usize| Sight { small: Some(&pics[i]), full: Some(&pics[i]), sharp: 1.0, seen: 1.0 };
                    let got = shot(&Scene { there: 0.0, ..scene(&f, &cols, &sight, [""; 3]) })?;
                    let u = h as f32 / 720.0;
                    let mut seen = 0;
                    for (x, y) in (0..h).step_by(9).flat_map(|y| (0..w).step_by(9).map(move |x| (x, y))) {
                        let (a, r) = side.polar((x as f32 / u, y as f32 / u), (w as f32 / u, 720.0), HUB);
                        let Some(p) = f.panes().into_iter().find(|p| a > p.from && a < p.to) else { continue };
                        // Not at the lines between them, where the glass bends the light.
                        if r < 230.0 || (a - p.from).min(p.to - a).sin() * r < 40.0 {
                            continue;
                        }
                        let c = cols[f.item(p.at).unwrap()];
                        let grey = c.r * 0.3 + c.g * 0.6 + c.b * 0.1;
                        let want = [c.b, c.g, c.r].map(|v| (v + (grey - v) * (1.0 - p.light) * 0.55) * p.light * 255.0);
                        let px = &got[((y * w + x) * 4) as usize..][..4];
                        assert!(px[3] == 255 && (0..3).all(|i| (px[i] as f32 - want[i]).abs() < 14.0), "{side:?} {w}x{h} at {x},{y}: {px:?}, not {want:?}");
                        seen += 1;
                    }
                    assert!(seen > 300, "{seen}");
                    Ok(())
                })
                .unwrap();
            }
        }
    }
    /// The compositor wants one on its thread.
    fn queue() -> windows::System::DispatcherQueueController {
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap() }
    }
    /// As the shell makes them.
    fn vivid(c: Color) -> Color {
        let (h, s, l) = c.hsl();
        Color::from_hsl(h, if s < 0.08 { s } else { s.clamp(0.5, 0.85) }, l.clamp(0.52, 0.68))
    }
    fn after(f: &mut Fan, s: f32) {
        (0..(s * 240.0).round() as i32).for_each(|_| f.step(1.0 / 240.0));
    }
    fn open(s: f32) -> Fan {
        let mut f = Fan::new(16, false);
        after(&mut f, s);
        f
    }
    fn flood(s: f32) -> Fan {
        let mut f = open(1.5);
        f.choose();
        while f.phase == Phase::Open {
            f.step(1.0 / 240.0);
        }
        after(&mut f, s);
        f
    }
    /// The scene as the shell puts it together.
    fn scene<'a>(f: &Fan, cols: &[Color], sight: &dyn Fn(usize) -> Sight<'a>, words: [&'a str; 3]) -> Scene<'a> {
        let item = |at| f.item(at).unwrap();
        Scene {
            panes: f.panes().iter().map(|p| Pane { from: p.from, to: p.to, light: p.light, front: p.front, tint: cols[item(p.at)], sight: sight(item(p.at)) }).collect(),
            flood: (f.phase == Phase::Flood).then(|| sight(f.middle())),
            lines: f.lines(),
            melt: f.melt(),
            accent: vivid(cols[f.middle()]),
            age: f.t,
            there: f.there(),
            petals: f.petals().iter().map(|&(i, a, l)| (vivid(cols[i]), a, l)).collect(),
            words,
            hint: "",
            signs: [""; 2],
            writing: false,
        }
    }
    fn mean(px: &[u8]) -> Color {
        let sum = |c: usize| px.iter().skip(c).step_by(4).map(|v| *v as f32).sum::<f32>() / (px.len() / 4) as f32 / 255.0;
        Color { r: sum(2), g: sum(1), b: sum(0), a: 1.0 }
    }

    #[test]
    fn it_starts_from_the_desktop_and_ends_as_the_picture() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let (w, h) = (640u32, 360u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, ((i % w + i / w) % 97 * 2) as u8, 255]).collect();
        let cols = [Color { r: 0.3, g: 0.5, b: 0.7, a: 1.0 }; 16];
        offscreen(&gfx, (w, h), 1.0, Side::Top, HUB, |put, shot| {
            let pic = put.load(w, h, &px)?;
            let sight = |_| Sight { small: Some(&pic), full: Some(&pic), sharp: 1.0, seen: 1.0 };
            // Three panes leave the sides of the screen alone.
            let mut few = scene(&open(1.5), &cols, &sight, [""; 3]);
            few.panes.truncate(3);
            let got = shot(&few)?;
            let at = |x: u32, y: u32| &got[((y * w + x) * 4) as usize..][..4];
            for x in [4, w - 5] {
                assert_eq!(at(x, 100), [0, 0, 0, 97]);
            }
            assert_eq!(at(w / 2, 200)[3], 255);
            let got = shot(&scene(&flood(0.9), &cols, &sight, [""; 3]))?;
            let most = got.iter().zip(&px).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(most <= Some(2), "{most:?}");
            // Also when a search has found only this one.
            let mut one = scene(&flood(0.9), &cols, &sight, [""; 3]);
            one.panes.truncate(1);
            let most = shot(&one)?.iter().zip(&px).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(most <= Some(2), "one pane: {most:?}");
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn the_signs_are_pressed_where_they_are_drawn() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let d = any_device(D3D_DRIVER_TYPE_WARP).unwrap();
        let (w, h) = (1280, 720);
        for side in ALL {
            let brush = Brush::new(&gfx, &d, (w, h), 1.0, side, HUB).unwrap();
            let to = liquid::texture(&d, w, h, D3D11_BIND_RENDER_TARGET).unwrap();
            let s = Scene { hint: "Search", signs: ["Turn", "Switch"], ..scene(&open(1.5), &[Color::WHITE; 16], &|_| Sight::default(), ["", "A picture", "Enter"]) };
            brush.draw(&to, &s).unwrap();
            brush.draw(&to, &s).unwrap();
            let all = brush.places.borrow();
            assert_eq!(all.iter().map(|p| p.0).collect::<Vec<_>>(), [Sign::Left, Sign::Right, Sign::Rest, Sign::Tab, Sign::Take, Sign::Search]);
            assert!(all.iter().all(|p| p.1.x > 0.0 && p.1.right() < w as f32 && p.1.y > 0.0 && p.1.bottom() < h as f32), "{all:?}");
        }
    }
    #[test]
    fn at_the_bottom_the_panes_are_in_the_same_places() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let (w, h) = (640usize, 360usize);
        let cols: Vec<Color> = (0..16).map(|i| Color { r: i as f32 / 16.0, g: 0.5, b: 1.0 - i as f32 / 16.0, a: 1.0 }).collect();
        let shot = |side| {
            offscreen(&gfx, (w as u32, h as u32), 1.0, side, HUB, |_, shot| {
                let mut s = scene(&open(1.5), &cols, &|_| Sight::default(), [""; 3]);
                s.there = 0.0;
                shot(&s)
            })
            .unwrap()
        };
        let (a, b) = (shot(Side::Top), shot(Side::Bottom));
        let most = (0..h).flat_map(|y| a[y * w * 4..][..w * 4].iter().zip(&b[(h - 1 - y) * w * 4..][..w * 4])).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most <= Some(2), "{most:?}");
    }
    /// What one picture costs the graphics card, without a window: `FAN_PICS` as below.
    #[test]
    #[ignore]
    fn cost() {
        let pics = std::env::var("FAN_PICS").unwrap();
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let (w, h) = (2560, 1440);
        let d = any_device(D3D_DRIVER_TYPE_HARDWARE).unwrap();
        let brush = Brush::new(&gfx, &d, (w, h), 4.0 / 3.0, Side::Top, HUB).unwrap();
        let to = liquid::texture(&d, w, h, D3D11_BIND_RENDER_TARGET).unwrap();
        let put = Loader(d.clone());
        let load = |w: u32, h: u32, i: usize| put.load(w, h, &std::fs::read(format!("{pics}/{w}-{i}.bgra")).unwrap()).unwrap();
        let all: Vec<(Pic, Pic)> = (0..16).map(|i| (load(432, 243, i), load(w, h, i))).collect();
        let cols = [Color::WHITE; 16];
        unsafe {
            println!("{}", String::from_utf16_lossy(&d.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().GetDesc().unwrap().Description).trim_end_matches('\0'));
            let ask = |kind| {
                let mut q = None;
                d.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut q)).unwrap();
                q.unwrap()
            };
            let (span, start, end) = (ask(D3D11_QUERY_TIMESTAMP_DISJOINT), ask(D3D11_QUERY_TIMESTAMP), ask(D3D11_QUERY_TIMESTAMP));
            for (name, f, sharp) in [("still", open(1.5), 1.0), ("pictures getting sharp", open(1.5), 0.5), ("flood", flood(0.3), 1.0)] {
                let s = scene(&f, &cols, &|i| Sight { small: Some(&all[i].0), full: Some(&all[i].1), sharp, seen: 1.0 }, ["", "Noche violeta", "Enter"]);
                let mut ms: Vec<(f64, f64)> = (0..200)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        brush.ctx.Begin(&span);
                        brush.ctx.End(&start);
                        brush.draw(&to, &s).unwrap();
                        let cpu = t.elapsed().as_secs_f64() * 1000.0;
                        brush.ctx.End(&end);
                        brush.ctx.End(&span);
                        let (mut a, mut b, mut j) = (0u64, 0u64, D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default());
                        // Not there yet is not an error, only an empty answer.
                        while j.Frequency == 0 {
                            brush.ctx.GetData(&span, Some(&mut j as *mut _ as _), size_of_val(&j) as u32, 0).unwrap();
                        }
                        while a == 0 || b == 0 {
                            brush.ctx.GetData(&start, Some(&mut a as *mut _ as _), 8, 0).unwrap();
                            brush.ctx.GetData(&end, Some(&mut b as *mut _ as _), 8, 0).unwrap();
                        }
                        ((b - a) as f64 * 1000.0 / j.Frequency as f64, cpu)
                    })
                    .collect();
                ms.sort_by(|a, b| a.0.total_cmp(&b.0));
                println!("{name}: {} panes, card {:.2} ms (worst of 200: {:.2}), processor {:.2} ms", s.panes.len(), ms[100].0, ms[199].0, ms.iter().map(|m| m.1).sum::<f64>() / 200.0);
            }
        }
    }

    /// The search and its signs on the screens people have: over pictures, over plain white and over plain black.
    #[test]
    #[ignore]
    fn signs() {
        let (pics, out) = (std::env::var("FAN_PICS").unwrap(), std::env::var("FAN_OUT").unwrap());
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        for (w, h, scale) in [(1366u32, 768u32, 1.0), (1920, 1080, 1.0), (1920, 1080, 1.5), (2560, 1440, 1.0), (1080, 1920, 1.0), (3840, 1080, 1.0)] {
            for side in ALL {
                offscreen(&gfx, (w, h), scale, side, HUB, |put, shot| {
                    let white = put.load(1, 1, &[255; 4])?;
                    let black = put.load(1, 1, &[0, 0, 0, 255])?;
                    let some: Vec<Pic> = (0..16).map(|i| put.load(1920, 1080, &std::fs::read(format!("{pics}/1920-{i}.bgra")).unwrap()).unwrap()).collect();
                    for (kind, words, hint, signs) in [
                        ("pics", ["", "", ""], "Buscar en Wallpaper Engine (descargados)", ["Girar", "Cambiar a Wallhaven"]),
                        ("white", ["rei\u{258f}", "Rei Ayanami", "Enter \u{21b5}"], "Buscar en Wallhaven", ["Girar", "Cambiar a Wallpaper Engine"]),
                        ("black", ["", "Anime girls, blue hair  \u{b7}  3840 \u{d7} 2160", "Enter \u{21b5}"], "Search in Wallhaven", ["Turn", ""]),
                    ] {
                        let sight = |i: usize| {
                            let p = match kind {
                                "white" => &white,
                                "black" => &black,
                                _ => &some[i],
                            };
                            Sight { small: Some(p), full: Some(p), sharp: 1.0, seen: 1.0 }
                        };
                        let f = open(1.5);
                        let s = Scene { hint, signs, ..scene(&f, &[Color::WHITE; 16], &sight, words) };
                        std::fs::write(format!("{out}/{w}x{h}-{scale}-{side:?}-{kind}.bgra"), shot(&s)?).unwrap();
                    }
                    Ok(())
                })
                .unwrap();
            }
        }
    }

    /// `FAN_PICS` has 16 raw pictures of each size, `FAN_OUT` gets the moments; `FAN_ONLY` is part of their names.
    #[test]
    #[ignore]
    fn moments() {
        let (pics, out) = (std::env::var("FAN_PICS").unwrap(), std::env::var("FAN_OUT").unwrap());
        let only = std::env::var("FAN_ONLY").unwrap_or_default();
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let mut half = open(1.5);
        half.pos = 0.5;
        let mut fold = open(1.5);
        fold.fold();
        after(&mut fold, 0.15);
        let moments = [("open20", open(0.2)), ("open35", open(0.35)), ("open50", open(0.5)), ("still", open(1.5)), ("half", half), ("flood30", flood(0.3)), ("flood45", flood(0.45)), ("end", flood(0.9)), ("fold15", fold)];
        for ((w, h), side) in [((1920u32, 1080u32), Side::Top), ((1920, 1080), Side::Bottom), ((1920, 1080), Side::Left), ((1920, 1080), Side::Right), ((2560, 1440), Side::Top), ((2560, 1440), Side::Bottom)] {
            offscreen(&gfx, (w, h), h as f32 / 1080.0, side, HUB, |put, shot| {
                let read = |w: u32, i: usize| std::fs::read(format!("{pics}/{w}-{i}.bgra")).unwrap();
                let cols: Vec<Color> = (0..16).map(|i| mean(&read(432, i))).collect();
                let small: Vec<Pic> = (0..16).map(|i| put.load(432, 243, &read(432, i)).unwrap()).collect();
                let full: Vec<Pic> = (0..16).map(|i| put.load(w, h, &read(w, i)).unwrap()).collect();
                for (name, f) in &moments {
                    for kind in ["full", "small", "wait"] {
                        let file = format!("{w}-{side:?}-{name}-{kind}");
                        if !file.contains(&only) {
                            continue;
                        }
                        let sight = |i: usize| match kind {
                            "full" => Sight { small: Some(&small[i]), full: Some(&full[i]), sharp: 1.0, seen: 1.0 },
                            "small" => Sight { small: Some(&small[i]), full: None, sharp: 0.0, seen: 1.0 },
                            _ => Sight::default(),
                        };
                        let words = if side == Side::Bottom { ["luna", "La casa en el agua", "Enter \u{21b5}"] } else { ["", "Noche violeta", "Enter \u{21b5}"] };
                        std::fs::write(format!("{out}/{file}.bgra"), shot(&scene(f, &cols, &sight, words))?).unwrap();
                    }
                }
                Ok(())
            })
            .unwrap();
        }
    }
}

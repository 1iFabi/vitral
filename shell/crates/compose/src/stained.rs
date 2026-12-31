//! Draws the window switcher of stained glass, and brings it the live pictures of all windows.
use crate::fan::any_device;
use crate::gfx::Gfx;
use crate::liquid;
use crate::painter::{Align, Bitmap, Painter, TextStyle};
use crate::thumbs::shared;
use vitral_shapes::color::Color;
use vitral_shapes::{rect, Rect};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::IDCompositionDesktopDevice;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Matrix3x2, Vector2, Vector3};

/// How many panes the shader has room for.
const ROOM: usize = 16;

/// A compositor of the kind the system's own window switcher runs on: the pictures of windows can be parts of its tree.
/// Not in the documentation, like those pictures themselves.
fn compositor() -> Result<Compositor> {
    const PARTNER: GUID = GUID::from_u128(0x22118adf_23f1_4801_bcfa_66cbf48cc51b);
    type Make = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    unsafe {
        let factory: IInspectable = RoGetActivationFactory(h!("Windows.UI.Composition.Compositor"))?;
        let mut p = std::ptr::null_mut();
        factory.query(&PARTNER, &mut p).ok()?;
        let partner = IUnknown::from_raw(p);
        // The first method after those of IInspectable.
        let make: Make = std::mem::transmute(*(*(partner.as_raw() as *const *const *const c_void)).add(6));
        let mut c = std::ptr::null_mut();
        make(partner.as_raw(), std::ptr::null_mut(), std::ptr::null_mut(), &Compositor::IID, &mut c).ok()?;
        Ok(Compositor::from_raw(c))
    }
}

/// One window in the picture of all.
struct Slot {
    key: isize,
    /// Which of the places; the large one has none.
    place: Option<usize>,
    visual: Visual,
    id: isize,
    /// In parts of the whole picture.
    at: Rect,
    size: (f32, f32),
    since: Instant,
    /// How many pictures there had been.
    before: u64,
    used: u64,
}

/// All windows side by side in one picture on the graphics card, as they are now. Also those that are minimised: of them
/// Windows keeps the last thing they showed.
pub struct Live {
    win: isize,
    dev: IDCompositionDesktopDevice,
    root: ContainerVisual,
    back: SpriteVisual,
    _target: DesktopWindowTarget,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: ID3D11Device,
    last: Option<(Direct3D11CaptureFrame, ID3D11ShaderResourceView)>,
    slots: Vec<Slot>,
    large: Option<Slot>,
    /// Of these there is no picture.
    none: Vec<isize>,
    /// The large place; the small ones are a third as wide and high.
    big: (f32, f32),
    all: (f32, f32),
    frames: u64,
    turn: u64,
}
/// Three in a row.
const PLACES: usize = 12;
impl Live {
    /// `win`: a window of ours that is on the screen, however small. The size is that of the screen.
    fn new(device: &ID3D11Device, win: isize, (w, h): (u32, u32)) -> Result<Live> {
        let k = (2560.0 / w.max(h) as f32).min(1.0);
        let big = ((w as f32 * k).round(), (h as f32 * k).round());
        let all = (big.0, big.1 + (big.1 / 3.0).floor() * (PLACES / 3) as f32);
        let c = compositor()?;
        let dev: IDCompositionDesktopDevice = c.cast()?;
        let size = Vector2 { X: all.0, Y: all.1 };
        let root = c.CreateContainerVisual()?;
        root.SetSize(size)?;
        let back = c.CreateSpriteVisual()?;
        back.SetSize(size)?;
        back.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 24, G: 26, B: 34 })?)?;
        root.Children()?.InsertAtBottom(&back)?;
        unsafe {
            let _target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(HWND(win as _), true)?;
            _target.SetRoot(&root)?;
            dev.Commit()?;
            let d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let size = SizeInt32 { Width: all.0 as i32, Height: all.1 as i32 };
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let session = pool.CreateCaptureSession(&GraphicsCaptureItem::CreateFromVisual(&root)?)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            session.StartCapture()?;
            Ok(Live { win, dev, root, back, _target, pool, session, device: device.clone(), last: None, slots: vec![], large: None, none: vec![], big, all, frames: 0, turn: 0 })
        }
    }
    /// Pictures of these, and a large one of the one that is chosen.
    pub fn want(&mut self, keys: &[isize], chosen: isize) {
        self.turn += 1;
        for key in keys {
            if let Some(s) = self.slots.iter_mut().find(|s| s.key == *key) {
                s.used = self.turn;
                continue;
            }
            if self.none.contains(key) {
                continue;
            }
            let free = (0..PLACES).find(|p| self.slots.iter().all(|s| s.place != Some(*p))).or_else(|| {
                let old = (0..self.slots.len()).filter(|i| self.slots[*i].used < self.turn).min_by_key(|i| self.slots[*i].used)?;
                let s = self.slots.remove(old);
                self.drop_slot(&s);
                s.place
            });
            let Some(place) = free else { continue };
            match self.add(*key, Some(place)) {
                Some(s) => self.slots.push(s),
                None => self.none.push(*key),
            }
        }
        if self.large.as_ref().map(|s| s.key) != Some(chosen) {
            if let Some(s) = self.large.take() {
                self.drop_slot(&s);
            }
            self.large = if self.none.contains(&chosen) { None } else { self.add(chosen, None) };
        }
        unsafe {
            let _ = self.dev.Commit();
        }
    }
    fn drop_slot(&self, s: &Slot) {
        if let Ok(c) = self.root.Children() {
            let _ = c.Remove(&s.visual);
        }
        unsafe {
            let _ = DwmUnregisterThumbnail(s.id);
        }
    }
    fn add(&self, key: isize, place: Option<usize>) -> Option<Slot> {
        const ENABLE_3D: u32 = 0x400_0000;
        let (win, from) = (HWND(self.win as _), HWND(key as _));
        let room = match place {
            None => rect(0.0, 0.0, self.big.0, self.big.1),
            Some(i) => {
                let (w, h) = ((self.big.0 / 3.0).floor(), (self.big.1 / 3.0).floor());
                rect((i % 3) as f32 * w, self.big.1 + (i / 3) as f32 * h, w, h)
            }
        };
        unsafe {
            let plain = DwmRegisterThumbnail(win, from).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            let _ = DwmUnregisterThumbnail(plain);
            // One that started minimised has never been drawn: all there is of it is a stump of a title bar.
            if size.cx <= 0 || size.cy <= 60 {
                return None;
            }
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                rcDestination: whole,
                rcSource: whole,
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
            if shared()?(win, from, 2, &p, self.dev.as_raw(), &mut v, &mut id).is_err() || v.is_null() {
                return None;
            }
            let v = IUnknown::from_raw(v);
            let put = || -> Result<(Visual, Rect)> {
                let v: Visual = v.cast()?;
                let (w, h) = (size.cx as f32, size.cy as f32);
                let k = (room.w / w).min(room.h / h).min(1.0);
                v.SetScale(Vector3 { X: k, Y: k, Z: 1.0 })?;
                v.SetOffset(Vector3 { X: room.x, Y: room.y, Z: 0.0 })?;
                self.root.Children()?.InsertAtTop(&v)?;
                Ok((v, rect(room.x / self.all.0, room.y / self.all.1, w * k / self.all.0, h * k / self.all.1)))
            };
            let Ok((visual, at)) = put() else {
                let _ = DwmUnregisterThumbnail(id);
                return None;
            };
            Some(Slot { key, place, visual, id, at, size: (size.cx as f32, size.cy as f32), since: Instant::now(), before: self.frames, used: self.turn })
        }
    }
    fn ready(&self, s: &Slot) -> bool {
        self.frames >= s.before + 2 && s.since.elapsed() > Duration::from_millis(30)
    }
    /// Takes the newest picture. Says whether there was one.
    fn catch(&mut self) -> bool {
        // Nothing may have moved since a window was put there, and then there would be no picture of it.
        if self.slots.iter().chain(&self.large).any(|s| !self.ready(s)) {
            self.turn += 1;
            let _ = self.back.SetOpacity(if self.turn % 2 == 0 { 1.0 } else { 0.98 });
            unsafe {
                let _ = self.dev.Commit();
            }
        }
        let mut new = false;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            let view = || -> Result<ID3D11ShaderResourceView> {
                let t: ID3D11Texture2D = unsafe { f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
                liquid::view(&self.device, &t)
            };
            if let Ok(v) = view() {
                self.frames += 1;
                if let Some((old, _)) = self.last.replace((f, v)) {
                    let _ = old.Close();
                }
                new = true;
            }
        }
        new
    }
    /// Where the picture of a window is, if there is one yet, and how large the window is.
    pub fn slot(&self, key: isize) -> Option<(Rect, (f32, f32))> {
        self.slots.iter().find(|s| s.key == key && self.ready(s)).map(|s| (s.at, s.size))
    }
    pub fn large(&self, key: isize) -> Option<Rect> {
        self.large.as_ref().filter(|s| s.key == key && self.ready(s)).map(|s| s.at)
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.session.Close();
        if let Some((f, _)) = self.last.take() {
            let _ = f.Close();
        }
        let _ = self.pool.Close();
        for s in std::mem::take(&mut self.slots).iter().chain(&self.large.take()) {
            self.drop_slot(s);
        }
        unsafe {
            let _ = self.dev.Commit();
        }
    }
}

/// What a pane looks like. Lengths in heights of the screen, from its middle.
#[derive(Clone, Copy)]
pub struct Pane {
    pub seed: [f32; 3],
    /// How far it has turned over.
    pub over: f32,
    /// What is left of the screen for it.
    pub cell: Rect,
    pub jewel: Color,
    pub lit: f32,
    pub near: f32,
    /// Where its window lies, and where in the picture of all that is.
    pub pic: Rect,
    pub slot: Rect,
    pub seen: f32,
    pub sharp: f32,
    pub number: f32,
}
/// The name of a window on its pane.
pub struct Label<'a> {
    pub key: isize,
    /// The middle, in points of the screen.
    pub at: (f32, f32),
    pub name: &'a str,
    /// The key that takes it.
    pub digit: Option<usize>,
    pub icon: Option<&'a Bitmap>,
    pub there: f32,
    pub chosen: bool,
    /// There is a button to close it, and the pointer is on that.
    pub close: Option<bool>,
    /// No wider than this.
    pub room: f32,
    /// Its window has no picture: the icon stands for it.
    pub bare: bool,
}
pub struct Scene<'a> {
    pub panes: Vec<Pane>,
    pub there: f32,
    pub age: f32,
    pub sun: (f32, f32),
    pub warm: Color,
    pub large: Rect,
    pub labels: Vec<Label<'a>>,
    /// What was typed, or something to be said.
    pub words: &'a str,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    size: [f32; 2],
    wide: f32,
    there: f32,
    time: f32,
    count: f32,
    pad: [f32; 2],
    sun: [f32; 4],
    warm: [f32; 4],
    big: [f32; 4],
    seed: [[f32; 4]; ROOM],
    cell: [[f32; 4]; ROOM],
    jewel: [[f32; 4]; ROOM],
    pic: [[f32; 4]; ROOM],
    slot: [[f32; 4]; ROOM],
    more: [[f32; 4]; ROOM],
}

struct Brush {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: [ID3D11VertexShader; 2],
    ps: [ID3D11PixelShader; 2],
    params: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    dc: ID2D1DeviceContext,
    gfx: Rc<Gfx>,
    w: u32,
    h: u32,
    scale: f32,
}
impl Brush {
    fn new(gfx: &Rc<Gfx>, d: &ID3D11Device, (w, h): (u32, u32), scale: f32) -> Result<Brush> {
        let code = |entry, target| liquid::compile(include_str!("stained.hlsl"), entry, target);
        let vs = |entry| -> Result<ID3D11VertexShader> {
            let mut s = None;
            unsafe { d.CreateVertexShader(&code(entry, s!("vs_4_0"))?, None, Some(&mut s))? };
            s.ok_or(E_FAIL.into())
        };
        let ps = |entry| -> Result<ID3D11PixelShader> {
            let mut s = None;
            unsafe { d.CreatePixelShader(&code(entry, s!("ps_4_0"))?, None, Some(&mut s))? };
            s.ok_or(E_FAIL.into())
        };
        unsafe {
            let (mut params, mut sampler, mut blend, mut raster) = (None, None, None, None);
            d.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut params))?;
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            d.CreateSamplerState(
                &D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: clamp, AddressV: clamp, AddressW: clamp, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() },
                Some(&mut sampler),
            )?;
            let mut all = D3D11_BLEND_DESC::default();
            all.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            d.CreateBlendState(&all, Some(&mut blend))?;
            d.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ..Default::default() }, Some(&mut raster))?;
            Ok(Brush {
                ctx: d.GetImmediateContext()?,
                vs: [vs(s!("vs_all"))?, vs(s!("vs_pane"))?],
                ps: [ps(s!("ps_ground"))?, ps(s!("ps_pane"))?],
                params: params.ok_or(E_FAIL)?,
                sampler: sampler.ok_or(E_FAIL)?,
                blend: blend.ok_or(E_FAIL)?,
                raster: raster.ok_or(E_FAIL)?,
                dc: gfx.factory.CreateDevice(&d.cast::<IDXGIDevice>()?)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
                device: d.clone(),
                gfx: gfx.clone(),
                w,
                h,
                scale,
            })
        }
    }
    /// A picture as large as the screen: BGRA.
    fn picture(&self, w: u32, h: u32, bgra: &[u8]) -> Result<ID3D11ShaderResourceView> {
        if w == 0 || h == 0 || bgra.len() < w as usize * h as usize * 4 {
            return Err(E_INVALIDARG.into());
        }
        let t = liquid::texture(&self.device, w, h, D3D11_BIND_SHADER_RESOURCE)?;
        unsafe { self.ctx.UpdateSubresource(&t, 0, None, bgra.as_ptr() as _, w * 4, 0) };
        liquid::view(&self.device, &t)
    }
    /// Returns where the buttons to close them are.
    fn draw(&self, to: &ID3D11Texture2D, screen: &ID3D11ShaderResourceView, live: Option<&ID3D11ShaderResourceView>, s: &Scene) -> Result<Vec<(isize, Rect)>> {
        let mid = |r: Rect| [r.cx(), r.cy(), r.w, r.h];
        let three = |c: Color, a: f32| [c.r, c.g, c.b, a];
        let mut p = Params {
            size: [self.w as f32, self.h as f32],
            wide: self.w as f32 / self.h as f32,
            there: s.there,
            time: s.age,
            count: s.panes.len().min(ROOM) as f32,
            sun: [s.sun.0, s.sun.1, 0.0, 0.0],
            warm: three(s.warm, 0.0),
            big: [s.large.x, s.large.y, s.large.w, s.large.h],
            ..Default::default()
        };
        // Those that are turning lie over the others.
        let turning = |a: &Pane| a.over > 0.001 && a.over < 0.999;
        let panes = s.panes.iter().filter(|a| !turning(a)).chain(s.panes.iter().filter(|a| turning(a)));
        for (i, a) in panes.take(ROOM).enumerate() {
            p.seed[i] = [a.seed[0], a.seed[1], a.seed[2], a.over];
            p.cell[i] = [a.cell.cx(), a.cell.cy(), a.cell.w / 2.0, a.cell.h / 2.0];
            p.jewel[i] = three(a.jewel, a.lit);
            p.pic[i] = mid(a.pic);
            p.slot[i] = [a.slot.x, a.slot.y, a.slot.w, a.slot.h];
            p.more[i] = [a.sharp, a.number, a.near, if live.is_some() { a.seen } else { 0.0 }];
        }
        unsafe {
            let c = &self.ctx;
            let target = liquid::target(&self.device, to)?;
            c.UpdateSubresource(&self.params, 0, None, &p as *const _ as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(target)]), None);
            c.RSSetState(&self.raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.w as f32, Height: self.h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.VSSetConstantBuffers(0, Some(&[Some(self.params.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.params.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[Some(screen.clone()), live.cloned()]));
            for (i, (kind, points, count)) in [(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, 3, 1), (D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, 4, p.count as u32)].into_iter().enumerate() {
                c.OMSetBlendState(if i == 0 { None } else { Some(&self.blend) }, None, u32::MAX);
                c.IASetPrimitiveTopology(kind);
                c.VSSetShader(&self.vs[i], None);
                c.PSSetShader(&self.ps[i], None);
                c.DrawInstanced(points, count, 0, 0);
            }
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetRenderTargets(None, None);
            let out = self.names(to, s);
            c.Flush();
            out
        }
    }
    unsafe fn names(&self, to: &ID3D11Texture2D, s: &Scene) -> Result<Vec<(isize, Rect)>> {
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
        let k = self.scale;
        let (w, h) = (self.w as f32 / k, self.h as f32 / k);
        let p = Painter::new(&self.dc, &self.gfx, Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 }, k, (w, h));
        let mut out = vec![];
        for l in s.labels.iter().filter(|l| l.there > 0.01) {
            let (size, tall) = if l.chosen { (15.0, 38.0) } else { (13.0, 30.0) };
            let pic = if l.icon.is_some() { tall * 0.56 } else { 0.0 };
            let gap = if pic > 0.0 { 8.0 } else { 0.0 };
            let x = if l.close.is_some() { tall - 6.0 } else { 0.0 };
            let all = p.measure(l.name, size, 600).ceil() + 1.0;
            let long = all.min((l.room - pic - gap - x - 26.0).max(0.0));
            let num = if l.digit.is_some() { 15.0 } else { 0.0 };
            let long = if long < all.min(26.0) { 0.0 } else { long };
            let wide = (pic + if long > 0.0 { gap + long } else { 0.0 } + num + x + 26.0).max(tall);
            let y = l.at.1.clamp(tall / 2.0 + 6.0, h - tall / 2.0 - 6.0);
            let r = rect((l.at.0 - wide / 2.0).clamp(6.0, (w - wide - 6.0).max(6.0)), y - tall / 2.0, wide, tall);
            if let (true, Some(i)) = (l.bare, l.icon) {
                let side = (l.room * 0.4).clamp(28.0, 84.0);
                p.image_fit(i, rect(r.cx() - side / 2.0, r.y - side - 14.0, side, side), l.there);
            }
            p.fill(r, tall / 2.0, Color { r: 0.04, g: 0.055, b: 0.08, a: 1.0 }.alpha(l.there * if l.chosen { 0.9 } else { 0.72 }));
            let mut x0 = r.x + 13.0;
            if let Some(i) = l.icon {
                p.image_fit(i, rect(x0, r.cy() - pic / 2.0, pic, pic), l.there);
                x0 += pic + gap;
            }
            let ink = Color::WHITE.alpha(l.there);
            if let Some(n) = l.digit {
                p.text(&n.to_string(), rect(r.right() - 11.0 - x - num, r.y, num, tall), TextStyle { size: 11.5, weight: 600, align: Align::Center, color: ink.alpha(0.55 * l.there), wrap: false });
            }
            if long > 0.0 {
                p.text(l.name, rect(x0, r.y, long, tall), TextStyle { size, weight: 600, align: Align::Left, color: ink, wrap: false });
            }
            if let Some(on) = l.close {
                let b = rect(r.right() - tall + 4.0, r.y + 4.0, tall - 8.0, tall - 8.0);
                p.fill(b, b.h / 2.0, if on { Color { r: 0.86, g: 0.2, b: 0.24, a: l.there } } else { Color::WHITE.alpha(0.14 * l.there) });
                p.icon('\u{E711}', b, b.h * 0.46, ink);
                out.push((l.key, rect(b.x * k, b.y * k, b.w * k, b.h * k)));
            }
        }
        if !s.words.is_empty() && s.there > 0.01 {
            let long = (p.measure(s.words, 17.0, 600).ceil() + 1.0).min(w * 0.6);
            let r = rect((w - long) / 2.0 - 40.0, h * 0.06, long + 64.0, 44.0);
            p.fill(r, 22.0, Color { r: 0.04, g: 0.055, b: 0.08, a: 0.92 * s.there });
            p.icon('\u{E721}', rect(r.x + 18.0, r.y, 18.0, r.h), 15.0, Color::WHITE.alpha(0.7 * s.there));
            p.text(s.words, rect(r.x + 44.0, r.y, long, r.h), TextStyle { size: 17.0, weight: 600, align: Align::Left, color: Color::WHITE.alpha(s.there), wrap: false });
        }
        drop(p);
        let r = self.dc.EndDraw(None, None);
        self.dc.SetTarget(None);
        r.map(|_| out)
    }
}

/// The screen it is drawn on.
pub struct Stage {
    brush: Brush,
    swap: IDXGISwapChain1,
    visual: SpriteVisual,
    screen: Option<ID3D11ShaderResourceView>,
    pub live: Option<Live>,
}
impl Stage {
    /// The size is in pixels.
    pub fn new(gfx: &Rc<Gfx>, monitor: isize, (w, h): (u32, u32), scale: f32) -> Result<Stage> {
        let device = liquid::device_for(monitor).map(|d| d.0).or_else(|_| any_device(D3D_DRIVER_TYPE_HARDWARE))?;
        unsafe {
            // The pictures of the windows arrive on a thread of the system.
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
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
            visual.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
            Ok(Stage { brush: Brush::new(gfx, &device, (w, h), scale)?, swap, visual, screen: None, live: None })
        }
    }
    pub fn visual(&self) -> &SpriteVisual {
        &self.visual
    }
    /// Begins with the screen as it is: BGRA. `win`: see `Live::new`.
    pub fn open(&mut self, (w, h): (u32, u32), bgra: &[u8], win: isize) -> Result<()> {
        self.screen = Some(self.brush.picture(w, h, bgra)?);
        if self.live.is_none() {
            self.live = Some(Live::new(&self.brush.device, win, (self.brush.w, self.brush.h))?);
        }
        Ok(())
    }
    /// Everything that is only needed while it is seen.
    pub fn close(&mut self) {
        (self.live, self.screen) = (None, None);
        unsafe {
            self.brush.ctx.ClearState();
            self.brush.ctx.Flush();
            if let Ok(d) = self.brush.device.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
    pub fn catch(&mut self) -> bool {
        self.live.as_mut().is_some_and(|l| l.catch())
    }
    /// Draws, and waits until the screen can show it. Returns where the buttons are, in pixels.
    pub fn draw(&self, s: &Scene) -> Result<Vec<(isize, Rect)>> {
        let live = self.live.as_ref().and_then(|l| l.last.as_ref()).map(|l| &l.1);
        unsafe {
            let out = self.brush.draw(&self.swap.GetBuffer(0)?, self.screen.as_ref().ok_or(E_FAIL)?, live, s)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
            Ok(out)
        }
    }
}

/// One picture of it in memory: BGRA. `live` is a picture of all windows side by side.
pub fn offscreen(gfx: &Rc<Gfx>, (w, h): (u32, u32), scale: f32, screen: &[u8], live: (u32, u32, &[u8]), s: &Scene) -> Result<Vec<u8>> {
    let d = any_device(D3D_DRIVER_TYPE_WARP)?;
    let brush = Brush::new(gfx, &d, (w, h), scale)?;
    let to = liquid::texture(&d, w, h, D3D11_BIND_RENDER_TARGET)?;
    brush.draw(&to, &brush.picture(w, h, screen)?, Some(&brush.picture(live.0, live.1, live.2)?), s)?;
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        to.GetDesc(&mut desc);
        (desc.Usage, desc.BindFlags, desc.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
        let mut t = None;
        d.CreateTexture2D(&desc, None, Some(&mut t))?;
        let t = t.ok_or(E_FAIL)?;
        brush.ctx.CopyResource(&t, &to);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        brush.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let out = (0..h as usize).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4).to_vec()).collect();
        brush.ctx.Unmap(&t, 0);
        Ok(out)
    }
}

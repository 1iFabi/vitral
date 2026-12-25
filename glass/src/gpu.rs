use windows::{core::*, Foundation::TimeSpan, Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}, SizeInt32},
    Win32::{Foundation::*, Graphics::{Direct3D::{Fxc::*, *}, Direct3D11::*, DirectComposition::*, Dwm::*, Dxgi::{Common::*, *}},
        System::WinRT::{Direct3D11::*, Graphics::Capture::*}, UI::WindowsAndMessaging::*}};

const HLSL: &str = include_str!("glass.hlsl");
const MAP: &[u8] = include_bytes!("map.bin"); // red and blue of the library's displacementMap, 128x128
pub const AROUND: f32 = 48.; // CSS px of app kept around a pill: what the edges bend in, and room for the shadow

#[repr(C)] #[derive(Clone, Copy, Default, PartialEq)]
struct Params { pill: [f32; 4], reg: [f32; 4], val: [f32; 4], mouse: [f32; 2], r: [f32; 2], k: f32, src: f32, hover: f32, blur: [f32; 2], spin: f32, pad: [f32; 2] }

pub struct Gpu { dev: ID3D11Device, ctx: ID3D11DeviceContext, rt: IDirect3DDevice, dxgi: IDXGIFactory2, comp: IDCompositionDevice, vs: ID3D11VertexShader, blur: ID3D11PixelShader, main: ID3D11PixelShader, buf: ID3D11Buffer, map: ID3D11ShaderResourceView }

unsafe fn shader(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut err) = (None, None);
    if let Err(e) = D3DCompile(HLSL.as_ptr() as _, HLSL.len(), None, None, None, entry, target, 0, 0, &mut code, Some(&mut err)) {
        let text = err.map(|b| String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())).into_owned()).unwrap_or_default();
        return Err(Error::new(e.code(), text));
    }
    let b = code.unwrap();
    Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
}
impl Gpu {
    pub unsafe fn new() -> Result<Self> {
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
        let d: IDXGIDevice = dev.cast()?;
        let rt = CreateDirect3D11DeviceFromDXGIDevice(&d)?.cast()?;
        let dxgi = d.GetAdapter()?.GetParent()?;
        let comp = DCompositionCreateDevice(&d)?;
        let (mut vs, mut blur, mut main, mut buf, mut samp, mut map) = (None, None, None, None, None, None);
        dev.CreateVertexShader(&shader(s!("vs"), s!("vs_5_0"))?, None, Some(&mut vs))?;
        dev.CreatePixelShader(&shader(s!("blur"), s!("ps_5_0"))?, None, Some(&mut blur))?;
        dev.CreatePixelShader(&shader(s!("main"), s!("ps_5_0"))?, None, Some(&mut main))?;
        dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut buf))?;
        dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut samp))?;
        ctx.PSSetSamplers(0, Some(&[samp]));
        let mut t = None;
        dev.CreateTexture2D(&tex(128, 128, DXGI_FORMAT_R8G8_UNORM), Some(&D3D11_SUBRESOURCE_DATA { pSysMem: MAP.as_ptr() as _, SysMemPitch: 256, SysMemSlicePitch: 0 }), Some(&mut t))?;
        dev.CreateShaderResourceView(&t.unwrap(), None, Some(&mut map))?;
        Ok(Self { dev, ctx, rt, dxgi, comp, vs: vs.unwrap(), blur: blur.unwrap(), main: main.unwrap(), buf: buf.unwrap(), map: map.unwrap() })
    }
}
fn tex(w: u32, h: u32, f: DXGI_FORMAT) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: f, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, ..Default::default() }
}

/// Live picture of one app window. Nothing is stored or sent: only the piece under each pill is copied, on the GPU.
pub struct Tap { cap: Option<(Direct3D11CaptureFramePool, GraphicsCaptureSession)>, size: SizeInt32, frame: Option<(Direct3D11CaptureFrame, ID3D11Texture2D)>, origin: (i32, i32), pub serial: u64, hwnd: HWND, since: std::time::Instant }
impl Tap {
    pub unsafe fn new(g: &Gpu, hwnd: HWND) -> Self {
        let mut t = Self { cap: None, size: SizeInt32::default(), frame: None, origin: (0, 0), serial: 1, hwnd, since: std::time::Instant::now() };
        let _ = t.start(g); // an app that forbids it gets plain dark glass
        t
    }
    unsafe fn start(&mut self, g: &Gpu) -> Result<()> {
        let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(self.hwnd)?;
        self.size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&g.rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, self.size)?;
        let s = pool.CreateCaptureSession(&item)?;
        let _ = s.SetIsCursorCaptureEnabled(false);
        let _ = s.SetIsBorderRequired(false);
        let _ = s.SetMinUpdateInterval(TimeSpan { Duration: 330_000 });
        s.StartCapture()?;
        self.cap = Some((pool, s));
        Ok(())
    }
    /// Its first picture is on the way. Not for ever: some windows never give one.
    fn coming(&self) -> bool { self.cap.is_some() && self.frame.is_none() && self.since.elapsed() < std::time::Duration::from_millis(500) }
    pub unsafe fn next(&mut self, g: &Gpu) {
        let Some((pool, _)) = &self.cap else { return };
        let mut new = None;
        while let Ok(f) = pool.TryGetNextFrame() { if let Some(old) = new.replace(f) { let _ = old.Close(); } }
        let Some(f) = new else { return };
        let got = (|| -> Result<(ID3D11Texture2D, SizeInt32)> { Ok((f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?, f.ContentSize()?)) })();
        let Ok((t, size)) = got else { return };
        if size != self.size && size.Width > 0 && size.Height > 0 {
            self.size = size;
            let _ = pool.Recreate(&g.rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size);
        }
        let (mut r, mut e) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(self.hwnd, &mut r);
        let _ = DwmGetWindowAttribute(self.hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut e as *mut _ as _, 16);
        // the picture is the whole window or only its visible frame, depending on the app
        self.origin = if (size.Width - (r.right - r.left)).abs() <= 1 { (r.left, r.top) } else { (e.left, e.top) };
        if let Some((old, _)) = self.frame.replace((f, t)) { let _ = old.Close(); }
        self.serial += 1;
    }
}
impl Tap {
    /// The shapes in a picture of a Seelen window.
    pub unsafe fn islands(&self, g: &Gpu, mid: i32) -> Option<Vec<crate::layout::Island>> {
        self.read(g, |p, pitch, w, h| crate::layout::islands(w, h, mid.min(h - 1), |x, y| *p.add(y as usize * pitch + x as usize * 4 + 3)))
    }
    /// The window as it is now, once its first picture has come.
    pub unsafe fn photo(&self, g: &Gpu) -> Option<crate::curtain::Photo> {
        self.read(g, |p, pitch, w, h| {
            let px = (0..h as usize).flat_map(|y| std::slice::from_raw_parts(p.add(y * pitch), w as usize * 4)).copied().collect();
            (POINT { x: self.origin.0, y: self.origin.1 }, SIZE { cx: w, cy: h }, px)
        })
    }
    /// The picture in 12 x 12 averages: tells a cover that came from a line that moves.
    pub unsafe fn coarse(&self, g: &Gpu) -> Option<Vec<[u8; 4]>> { self.photo(g).map(|(_, s, px)| crate::curtain::coarse(&px, s.cx as usize, s.cy as usize)) }
    unsafe fn read<T>(&self, g: &Gpu, with: impl FnOnce(*const u8, usize, i32, i32) -> T) -> Option<T> {
        let (_, t) = self.frame.as_ref()?;
        let mut d = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut d);
        let mut copy = None;
        g.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d }, None, Some(&mut copy)).ok()?;
        let copy = copy?;
        g.ctx.CopyResource(&copy, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m)).ok()?;
        let v = with(m.pData as _, m.RowPitch as usize, self.size.Width.min(d.Width as i32), self.size.Height.min(d.Height as i32));
        g.ctx.Unmap(&copy, 0);
        Some(v)
    }
}
impl Drop for Tap { fn drop(&mut self) { if let Some((old, _)) = self.frame.take() { let _ = old.Close(); } if let Some((p, s)) = self.cap.take() { let _ = s.Close(); let _ = p.Close(); } } }

/// The light (mouse x, mouse y, hover) on its way to where it should be: a jump looks like a flicker.
fn ease(now: [f32; 3], to: [f32; 3], secs: f32) -> [f32; 3] {
    let f = 1. - (-secs / 0.12).exp();
    let v: [f32; 3] = std::array::from_fn(|i| now[i] + (to[i] - now[i]) * f);
    if (0..3).all(|i| (to[i] - v[i]).abs() < [0.5, 0.5, 0.01][i]) { to } else { v } // arrived: no more drawing
}
#[test]
fn light_never_jumps() {
    let (mut v, to) = ([0f32; 3], [50., -50., 1.]);
    for n in 0..60 {
        let next = ease(v, to, 0.033);
        assert!((next[2] - v[2]).abs() < 0.25 && (next[0] - v[0]).abs() < 12.5, "{n}: {v:?} {next:?}");
        v = next;
    }
    assert_eq!(v, to);
}

type Target = (ID3D11Texture2D, ID3D11ShaderResourceView, ID3D11RenderTargetView);
pub struct Surface { hwnd: HWND, chain: Option<IDXGISwapChain1>, _tree: Option<(IDCompositionTarget, IDCompositionVisual)>, tex: Vec<Target>, r: RECT, win: RECT, last: Option<(Vec<(isize, u64)>, Params)>, shown: bool, light: [f32; 3], drawn: std::time::Instant, new: bool, moved: bool }
impl Surface {
    pub unsafe fn new(_g: &Gpu, inst: HINSTANCE) -> Result<Self> {
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("VitralGlass"), w!("Vitral Glass"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
        Ok(Self { hwnd, chain: None, _tree: None, tex: vec![], r: RECT::default(), win: RECT::default(), last: None, shown: false, light: [0.; 3], drawn: std::time::Instant::now(), new: false, moved: false })
    }
    pub unsafe fn place(&mut self, g: &Gpu, r: RECT, k: f32, over: HWND) -> Result<()> {
        if r != self.r {
            let m = (AROUND * k).ceil() as i32;
            let win = RECT { left: r.left - m, top: r.top - m, right: r.right + m, bottom: r.bottom + m };
            let (w, h) = ((win.right - win.left) as u32, (win.bottom - win.top) as u32);
            if (w, h) != ((self.win.right - self.win.left) as u32, (self.win.bottom - self.win.top) as u32) {
                self.tex.clear();
                for _ in 0..3 {
                    let (mut t, mut v, mut rt) = (None, None, None);
                    g.dev.CreateTexture2D(&tex(w, h, DXGI_FORMAT_B8G8R8A8_UNORM), None, Some(&mut t))?;
                    let t = t.unwrap();
                    g.dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
                    g.dev.CreateRenderTargetView(&t, None, Some(&mut rt))?;
                    self.tex.push((t, v.unwrap(), rt.unwrap()));
                }
                let c = g.dxgi.CreateSwapChainForComposition(&g.dev, &DXGI_SWAP_CHAIN_DESC1 { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() }, None)?;
                if self._tree.is_none() {
                    let (t, v) = (g.comp.CreateTargetForHwnd(self.hwnd, true)?, g.comp.CreateVisual()?);
                    t.SetRoot(&v)?;
                    self._tree = Some((t, v));
                }
                (self.chain, self.new) = (Some(c), true);
            }
            (self.r, self.win, self.last, self.moved) = (r, win, None, true);
        }
        // directly below Seelen's own window, whatever else moved
        let mut up = GetWindow(self.hwnd, GW_HWNDPREV).ok();
        while let Some(h) = up { // the other pills of the same window may lie between
            let mut c = [0u16; 16];
            let n = GetClassNameW(h, &mut c);
            if String::from_utf16_lossy(&c[..n as usize]) != "VitralGlass" { break; }
            up = GetWindow(h, GW_HWNDPREV).ok();
        }
        if up != Some(over) { let _ = SetWindowPos(self.hwnd, Some(over), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); }
        Ok(())
    }
    pub unsafe fn draw(&mut self, g: &Gpu, taps: &[(isize, &Tap)], screen: RECT, top: f32, bottom: f32, k: f32, cur: POINT, spin: f32) -> Result<()> {
        // a window has just come behind: without its picture the glass would show what is under it, for one frame
        if self.last.is_some() && taps.iter().any(|(_, t)| t.coming()) { return Ok(()) }
        let (w, h) = ((self.win.right - self.win.left) as f32, (self.win.bottom - self.win.top) as f32);
        let (pw, ph) = ((self.r.right - self.r.left) as f32, (self.r.bottom - self.r.top) as f32);
        let (px, py) = ((self.r.left - self.win.left) as f32, (self.r.top - self.win.top) as f32);
        // like the library: the light follows the mouse near the glass
        let (dx, dy) = (cur.x as f32 - (self.r.left as f32 + pw / 2.), cur.y as f32 - (self.r.top as f32 + ph / 2.));
        let near = (dx.abs() - pw / 2.).max(0.).hypot((dy.abs() - ph / 2.).max(0.)) < 200. * k;
        let mouse = if near { [(dx / pw * 100.).round().clamp(-50., 50.), (dy / ph * 100.).round().clamp(-50., 50.)] } else { [0., 0.] };
        let inside = dx.abs() < pw / 2. && dy.abs() < ph / 2.;
        let secs = std::mem::replace(&mut self.drawn, std::time::Instant::now()).elapsed().as_secs_f32();
        self.light = ease(self.light, [mouse[0], mouse[1], inside as u8 as f32], secs);
        let [mx, my, hover] = self.light;
        let mut p = Params { pill: [px, py, pw, ph], reg: [0., 0., w, h], val: [0., 0., w, h], mouse: [mx, my], r: [top, bottom], k, src: 0., hover, spin, ..Default::default() };
        // what is behind, from back to front: the wallpaper and the windows over it
        let pieces: Vec<_> = taps.iter().filter_map(|(_, tap)| tap.frame.as_ref().and_then(|(_, t)| {
            let (ox, oy) = (self.win.left - tap.origin.0, self.win.top - tap.origin.1);
            let mut d = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut d);
            let b = D3D11_BOX { left: ox.max(0) as u32, top: oy.max(0) as u32, right: (ox + w as i32).clamp(0, d.Width as i32) as u32, bottom: (oy + h as i32).clamp(0, d.Height as i32) as u32, front: 0, back: 1 };
            (b.right > b.left && b.bottom > b.top).then_some((t, b, (b.left as i32 - ox) as u32, (b.top as i32 - oy) as u32))
        })).collect();
        if !pieces.is_empty() {
            let own = |v: i32, o: i32, most: f32| ((v - o) as f32).clamp(0., most);
            p.src = 1.;
            p.val = [own(screen.left, self.win.left, w), own(screen.top, self.win.top, h), own(screen.right, self.win.left, w), own(screen.bottom, self.win.top, h)];
        }
        let now: Vec<(isize, u64)> = taps.iter().map(|(id, t)| (*id, t.serial)).collect();
        if matches!(&self.last, Some((l, q)) if *l == now && *q == p) { return Ok(()); }
        let fresh = !matches!(&self.last, Some((l, _)) if *l == now);
        let c = &g.ctx;
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w, Height: h, MaxDepth: 1., ..Default::default() }]));
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.VSSetShader(&g.vs, None);
        c.PSSetConstantBuffers(0, Some(&[Some(g.buf.clone())]));
        let pass = |ps: &ID3D11PixelShader, p: &Params, from: &ID3D11ShaderResourceView, to: &ID3D11RenderTargetView| {
            c.UpdateSubresource(&g.buf, 0, None, p as *const _ as _, 0, 0);
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            c.PSSetShaderResources(0, Some(&[Some(from.clone()), Some(g.map.clone())]));
            c.PSSetShader(ps, None);
            c.Draw(3, 0);
        };
        if fresh && !pieces.is_empty() {
            c.OMSetRenderTargets(None, None);
            c.ClearRenderTargetView(&self.tex[0].2, &[0.1, 0.1, 0.1, 1.]);
            for (t, b, x, y) in pieces { c.CopySubresourceRegion(&self.tex[0].0, 0, x, y, 0, t, 0, Some(&b)); }
            pass(&g.blur, &Params { blur: [1., 0.], ..p }, &self.tex[0].1, &self.tex[1].2);
            pass(&g.blur, &Params { blur: [0., 1.], ..p }, &self.tex[1].1, &self.tex[2].2);
        }
        let chain = self.chain.as_ref().unwrap();
        let back: ID3D11Texture2D = chain.GetBuffer(0)?;
        let mut rt = None;
        g.dev.CreateRenderTargetView(&back, None, Some(&mut rt))?;
        pass(&g.main, &p, &self.tex[2].1, &rt.unwrap());
        chain.Present(0, DXGI_PRESENT(0)).ok()?;
        // only now that it has a picture: an empty one would show for a frame each time the dock grows
        if std::mem::take(&mut self.moved) { SetWindowPos(self.hwnd, None, self.win.left, self.win.top, w as i32, h as i32, SWP_NOACTIVATE | SWP_NOZORDER)?; }
        if std::mem::take(&mut self.new) { self._tree.as_ref().unwrap().1.SetContent(chain)?; g.comp.Commit()?; }
        self.last = Some((now, p));
        if !self.shown { self.shown = true; let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
        Ok(())
    }
}
impl Drop for Surface { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }

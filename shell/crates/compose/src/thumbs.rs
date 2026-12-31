//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use vitral_motion::{Animated, Spring};
use vitral_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;

pub(crate) type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
pub(crate) fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    /// How large the window is, how much smaller it is shown, and how round that is.
    size: (f32, f32),
    k: f32,
    radius: f32,
    id: isize,
    /// Only with rounded corners.
    page: Option<Page>,
}
struct Page {
    visual: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    scale: IDCompositionScaleTransform,
    /// Left, top and size as they are on the screen.
    now: [Animated; 3],
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![] }
    }
    fn tree(&mut self) -> Option<&Tree> {
        if self.tree.is_none() {
            self.tree = unsafe {
                (|| -> Result<Tree> {
                    let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                    let _target = dev.CreateTargetForHwnd(self.win, true)?;
                    let host = dev.CreateVisual()?;
                    _target.SetRoot(&host)?;
                    Ok(Tree { dev, host, _target })
                })()
                .ok()
            };
        }
        self.tree.as_ref()
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    /// `on`: how one that is there already gets to its new place; at once without it.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32, on: Option<Spring>) {
        if self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.source == b.0 && a.at == b.1) {
            return;
        }
        let mut old = std::mem::take(&mut self.shown);
        for (n, (source, at)) in list.iter().enumerate() {
            // Starting over makes it blink, so the one that is there goes to its new place.
            let pic = match old.iter().position(|p| p.source == *source) {
                Some(i) => {
                    let mut p = old.remove(i);
                    if p.at != *at {
                        p.go(*at, self.tree.as_ref(), on);
                        // What hangs on the pointer comes last in the list, and lies on top.
                        if let (Some(t), Some(v), true) = (&self.tree, &p.page, n + 1 == list.len()) {
                            unsafe {
                                let _ = t.host.RemoveVisual(&v.visual);
                                let _ = t.host.AddVisual(&v.visual, false, None);
                            }
                        }
                    }
                    Some(p)
                }
                None => self.add(*source, *at, radius),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            unsafe {
                let _ = t.dev.Commit();
            }
        }
    }
    pub fn any(&self) -> bool {
        !self.shown.is_empty()
    }
    pub fn clear(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            unsafe {
                let _ = t.dev.Commit();
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v.visual);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            // One that started minimised has never been drawn: all there is of it is a stump of a title bar.
            if size.cx <= 0 || size.cy <= 60 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let (q, k) = fit(at, (w, h));
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if let (Some(f), Some(t)) = (shared(), self.tree()) {
                const ENABLE_3D: u32 = 0x400_0000;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: whole,
                    rcSource: whole,
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                    let v = IUnknown::from_raw(v);
                    if let Ok(page) = place(t, &v, q, k, (w, h)) {
                        let _ = round(&page.clip, radius / k);
                        let _ = DwmUnregisterThumbnail(plain);
                        return Some(Pic { source: src, at, fills: q, size: (w, h), k, radius, id, page: Some(page) });
                    }
                    let _ = DwmUnregisterThumbnail(id);
                }
            }
            let p = Pic { source: src, at, fills: q, size: (w, h), k, radius, id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

/// Where a window of this size stands in its place, and how much smaller it is there.
fn fit(at: Rect, (w, h): (f32, f32)) -> (Rect, f32) {
    let k = (at.w / w).min(at.h / h).min(1.0);
    let q = at.center((w * k).round(), (h * k).round());
    (rect(q.x.round(), q.y.round(), q.w, q.h), k)
}
/// The way of a spring in pieces the compositor can run: when each begins, and its curve from there.
fn pieces(from: (f32, f32), to: f32, s: Spring) -> (Vec<(f32, [f32; 4])>, f32) {
    const N: usize = 24;
    let end = s.settle(0.0005);
    let d = end / N as f32;
    let at = |i: usize| s.sample(from.0, from.1, to, i as f32 * d);
    let piece = |i: usize| {
        let ((a, va), (b, vb)) = (at(i), at(i + 1));
        (i as f32 * d, [a, va, (3.0 * (b - a) / d - 2.0 * va - vb) / d, (2.0 * (a - b) / d + va + vb) / (d * d)])
    };
    ((0..N).map(piece).collect(), end)
}

impl Pic {
    fn go(&mut self, at: Rect, t: Option<&Tree>, on: Option<Spring>) {
        (self.fills, self.k) = fit(at, self.size);
        self.at = at;
        let (q, k, radius) = (self.fills, self.k, self.radius);
        if let (Some(p), Some(t)) = (&mut self.page, t) {
            let _ = round(&p.clip, radius / k);
            let _ = p.go(t, [q.x, q.y, k], on);
        } else {
            self.put();
        }
    }
    /// Without rounded corners there is no gliding either.
    fn put(&self) {
        let q = self.fills;
        let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
        let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
        unsafe {
            let _ = DwmUpdateThumbnailProperties(self.id, &p);
        }
    }
}
impl Page {
    fn go(&mut self, t: &Tree, to: [f32; 3], on: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        for (i, to) in to.into_iter().enumerate() {
            let (from, v) = self.now[i].at(now);
            self.now[i].go(now, to, on);
            unsafe {
                let Some(s) = on.filter(|_| !self.now[i].settled(now)) else {
                    match i {
                        0 => self.visual.SetOffsetX2(to)?,
                        1 => self.visual.SetOffsetY2(to)?,
                        _ => {
                            self.scale.SetScaleX2(to)?;
                            self.scale.SetScaleY2(to)?;
                        }
                    }
                    continue;
                };
                let a = t.dev.CreateAnimation()?;
                let (all, end) = pieces((from, v), to, s);
                for (at, [c, l, q, u]) in all {
                    a.AddCubic(at as f64, c, l, q, u)?;
                }
                a.End(end as f64, to)?;
                match i {
                    0 => self.visual.SetOffsetX(&a)?,
                    1 => self.visual.SetOffsetY(&a)?,
                    _ => {
                        self.scale.SetScaleX(&a)?;
                        self.scale.SetScaleY(&a)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn round(clip: &IDCompositionRectangleClip, q: f32) -> Result<()> {
    unsafe {
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)
    }
}
fn place(t: &Tree, v: &IUnknown, at: Rect, k: f32, size: (f32, f32)) -> Result<Page> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        let scale = t.dev.CreateScaleTransform()?;
        scale.SetScaleX2(k)?;
        scale.SetScaleY2(k)?;
        let visual = t.dev.CreateVisual()?;
        visual.SetOffsetX2(at.x)?;
        visual.SetOffsetY2(at.y)?;
        visual.SetTransform(&scale)?;
        visual.SetClip(&clip)?;
        visual.AddVisual(&v, false, None)?;
        t.host.AddVisual(&visual, false, None)?;
        Ok(Page { visual, clip, scale, now: [at.x, at.y, k].map(Animated::new) })
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_pieces_are_the_spring() {
        let s = Spring::new(15.0, 0.78);
        let (all, end) = pieces((100.0, -300.0), 700.0, s);
        for i in 0..400 {
            let t = i as f32 / 400.0 * end;
            let (at, [c, l, q, u]) = *all.iter().rev().find(|p| p.0 <= t).unwrap();
            let d = t - at;
            let (is, wants) = (c + d * (l + d * (q + d * u)), s.sample(100.0, -300.0, 700.0, t).0);
            assert!((is - wants).abs() < 0.5, "{t}: {is} for {wants}");
        }
    }
}

//! Pictures in and out of memory: icons, files, bitmaps.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PROPBAG2, PROPVARIANT};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

impl Pixels {
    pub fn rgba(&self) -> Vec<u8> {
        self.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
    }
    /// Shrink by averaging; used for colour extraction and blurring.
    pub fn shrink(&self, w: u32, h: u32) -> Pixels {
        let (w, h) = (w.clamp(1, self.w.max(1)), h.clamp(1, self.h.max(1)));
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let mut s = [0u32; 4];
                for yy in y0..y1 {
                    for p in self.bgra[((yy * self.w + x0) * 4) as usize..((yy * self.w + x1) * 4) as usize].as_chunks::<4>().0 {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                out.extend(s.map(|v| (v / n) as u8));
            }
        }
        Pixels { w, h, bgra: out }
    }
    /// Three box passes: close to a Gaussian and fast.
    pub fn blur(&mut self, radius: usize) {
        let (w, h) = (self.w as usize, self.h as usize);
        if w == 0 || h == 0 || radius == 0 {
            return;
        }
        let mut tmp = vec![0u8; self.bgra.len()];
        let pass = |src: &[u8], dst: &mut [u8], n: usize, lines: usize, step: usize, line: usize| {
            for l in 0..lines {
                let at = |i: isize| l * line + (i.clamp(0, n as isize - 1) as usize) * step;
                for c in 0..4 {
                    let r = radius as isize;
                    let mut sum: u32 = (-r..=r).map(|i| src[at(i) + c] as u32).sum();
                    for i in 0..n as isize {
                        dst[at(i) + c] = (sum / (2 * r as u32 + 1)) as u8;
                        sum = sum + src[at(i + r + 1) + c] as u32 - src[at(i - r) + c] as u32;
                    }
                }
            }
        };
        for _ in 0..3 {
            pass(&self.bgra, &mut tmp, w, h, 4, w * 4);
            pass(&tmp, &mut self.bgra, h, w, w * 4, 4);
        }
    }
}

pub(crate) fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn copy_out(f: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<Pixels> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(E_FAIL.into());
        }
        let mut src = src.clone();
        if max > 0 && w.max(h) > max {
            let k = max as f64 / w.max(h) as f64;
            (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            src = s.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        c.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra })
    }
}
/// The biggest picture in a file; icon files hold several sizes.
fn biggest(f: &IWICImagingFactory, path: &str) -> Result<IWICBitmapFrameDecode> {
    unsafe {
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let mut best: Option<(u32, IWICBitmapFrameDecode)> = None;
        for i in 0..d.GetFrameCount()?.min(16) {
            let fr = d.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            fr.GetSize(&mut w, &mut h)?;
            if best.as_ref().is_none_or(|b| w > b.0) {
                best = Some((w, fr));
            }
        }
        best.map(|b| b.1).ok_or(E_FAIL.into())
    }
}
/// Decode a picture file, scaled down so that its longer side is at most `max` (0: as it is).
pub fn load(path: &str, max: u32) -> Result<Pixels> {
    let f = wic()?;
    copy_out(&f, &biggest(&f, path)?.cast()?, max)
}
/// The same the way up it was taken, and the size it has in the file.
pub fn photo(path: &str, max: u32) -> Result<(Pixels, (u32, u32))> {
    unsafe {
        let f = wic()?;
        let fr = biggest(&f, path)?;
        let way = held(&fr);
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        let p = turn(copy_out(&f, &fr.cast()?, max)?, way);
        Ok((p, if way > 4 { (h, w) } else { (w, h) }))
    }
}
fn held(fr: &IWICBitmapFrameDecode) -> u16 {
    let way = || unsafe {
        let mut v = PROPVARIANT::default();
        fr.GetMetadataQueryReader()?.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)?;
        u16::try_from(&v)
    };
    way().unwrap_or(1)
}
/// Cameras do not turn the picture, they note how it was held: 1 to 8, as in EXIF.
fn turn(p: Pixels, way: u16) -> Pixels {
    if !(2..=8).contains(&way) {
        return p;
    }
    let (w, h) = if way > 4 { (p.h, p.w) } else { (p.w, p.h) };
    let mut bgra = Vec::with_capacity(p.bgra.len());
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match way {
                2 => (p.w - 1 - x, y),
                3 => (p.w - 1 - x, p.h - 1 - y),
                4 => (x, p.h - 1 - y),
                5 => (y, x),
                6 => (y, p.h - 1 - x),
                7 => (p.w - 1 - y, p.h - 1 - x),
                _ => (p.w - 1 - y, x),
            };
            let i = ((sy * p.w + sx) * 4) as usize;
            bgra.extend_from_slice(&p.bgra[i..i + 4]);
        }
    }
    Pixels { w, h, bgra }
}
pub fn decode(bytes: &[u8], max: u32) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        copy_out(&f, &d.GetFrame(0)?.cast()?, max)
    }
}
/// The same as large as this, whatever its proportions were.
pub fn scaled(p: &Pixels, w: u32, h: u32) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?, w.max(1), h.max(1), WICBitmapInterpolationModeFant)?;
        copy_out(&f, &s.cast()?, 0)
    }
}
/// The colours of a picture that brings a profile of its own, as all programs take them.
fn common(f: &IWICImagingFactory, fr: &IWICBitmapFrameDecode) -> Result<IWICBitmapSource> {
    unsafe {
        let (own, srgb, mut n) = (f.CreateColorContext()?, f.CreateColorContext()?, 0);
        fr.GetColorContexts(&mut [Some(own.clone())], &mut n)?;
        if n == 0 {
            return Err(E_FAIL.into());
        }
        srgb.InitializeFromExifColorSpace(1)?;
        let t = f.CreateColorTransformer()?;
        t.Initialize(fr, &own, &srgb, &GUID_WICPixelFormat32bppBGRA)?;
        t.cast()
    }
}
/// Write a picture file again as `jpg`, `png`, `tiff` or `bmp`: upright, its longer side at most `max` (0: as it is).
/// `quality`, 0–1, is for a JPEG.
pub fn convert(from: &str, to: &std::path::Path, format: &str, max: u32, quality: f32) -> Result<()> {
    let f = wic()?;
    let fr = biggest(&f, from)?;
    let src = common(&f, &fr).or_else(|_| fr.cast())?;
    let mut p = turn(copy_out(&f, &src, max)?, held(&fr));
    if matches!(format, "jpg" | "bmp") {
        // Nothing shows through in these: on white.
        for q in p.bgra.as_chunks_mut::<4>().0 {
            let rest = 255 - q[3];
            *q = [q[0].saturating_add(rest), q[1].saturating_add(rest), q[2].saturating_add(rest), 255];
        }
    }
    save(to, &p, format, quality)
}
pub fn save_png(path: &std::path::Path, p: &Pixels) -> Result<()> {
    save(path, p, "png", 1.0)
}
fn save(path: &std::path::Path, p: &Pixels, format: &str, quality: f32) -> Result<()> {
    let (file, pixel) = match format {
        "jpg" => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
        "bmp" => (GUID_ContainerFormatBmp, GUID_WICPixelFormat24bppBGR),
        "tiff" => (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA),
        _ => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
    };
    unsafe {
        let f = wic()?;
        let bmp = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&bmp, &pixel, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&file, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let (mut fr, mut bag) = (None, None);
        e.CreateNewFrame(&mut fr, &mut bag)?;
        let fr = fr.ok_or(Error::from(E_FAIL))?;
        if let Some(b) = bag.as_ref().filter(|_| format == "jpg") {
            b.Write(1, &PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr() as _), ..Default::default() }, &VARIANT::from(quality))?;
        }
        fr.Initialize(bag.as_ref())?;
        fr.SetSize(p.w, p.h)?;
        let mut fmt = pixel;
        fr.SetPixelFormat(&mut fmt)?;
        fr.WriteSource(&c, std::ptr::null())?;
        fr.Commit()?;
        e.Commit()
    }
}

/// Pixels of a GDI bitmap. Frees nothing.
pub fn from_hbitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n != 0).then_some(Pixels { w: w as u32, h: h as u32, bgra })
    }
}
pub(crate) fn premultiply(p: &mut Pixels) {
    for q in p.bgra.as_chunks_mut::<4>().0 {
        let a = q[3] as u32;
        for c in &mut q[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
}
pub fn from_hicon(icon: HICON) -> Option<Pixels> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(icon, &mut i).ok()?;
        let color = (!i.hbmColor.is_invalid()).then(|| from_hbitmap(i.hbmColor)).flatten();
        let mask = from_hbitmap(i.hbmMask);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        let mut p = color?;
        if p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 0) {
            // An old icon without alpha: the mask says what is transparent.
            let m = mask?;
            for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
                q[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        premultiply(&mut p);
        Some(p)
    }
}
/// Trim transparent margins, so icons from different sources end up the same size.
pub fn trim(p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let on = |x: usize, y: usize| p.bgra[(y * w + x) * 4 + 3] > 12;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if on(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 {
        return p;
    }
    // Keep it square and centred.
    let s = (x1 - x0).max(y1 - y0);
    if s * 100 >= w.max(h) * 92 {
        return p;
    }
    let (cx, cy) = (x0 + x1, y0 + y1);
    let mut out = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let (sx, sy) = ((cx + 2 * x) as isize - s as isize, (cy + 2 * y) as isize - s as isize);
            let (sx, sy) = (sx / 2, sy / 2);
            if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                let i = (sy as usize * w + sx as usize) * 4;
                out[(y * s + x) * 4..][..4].copy_from_slice(&p.bgra[i..i + 4]);
            }
        }
    }
    Pixels { w: s as u32, h: s as u32, bgra: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trimming_keeps_the_drawing() {
        let mut p = Pixels { w: 32, h: 32, bgra: vec![0; 32 * 32 * 4] };
        for y in 12..20 {
            for x in 8..24 {
                p.bgra[(y * 32 + x) * 4 + 3] = 255;
            }
        }
        let t = trim(p);
        assert_eq!((t.w, t.h), (16, 16));
        assert_eq!(t.bgra.as_chunks::<4>().0.iter().filter(|q| q[3] == 255).count(), 8 * 16);
    }
    #[test]
    fn photos_the_right_way_up() {
        // Two wide, three tall, numbered in reading order.
        let p = || Pixels { w: 2, h: 3, bgra: (1..=6u8).flat_map(|n| [n; 4]).collect() };
        let seen = |way| {
            let t = turn(p(), way);
            (t.w, t.bgra.iter().step_by(4).copied().collect::<Vec<_>>())
        };
        assert_eq!(seen(1), (2, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(seen(3), (2, vec![6, 5, 4, 3, 2, 1]));
        // Held upright: a quarter turn to the right, and to the left.
        assert_eq!(seen(6), (3, vec![5, 3, 1, 6, 4, 2]));
        assert_eq!(seen(8), (3, vec![2, 4, 6, 1, 3, 5]));
    }
    #[test]
    fn a_picture_in_every_format() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("vitral-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The left half is red, nothing is in the right one.
        let p = Pixels { w: 40, h: 20, bgra: (0..800).flat_map(|i| if i % 40 < 20 { [0, 0, 255, 255] } else { [0; 4] }).collect() };
        let png = dir.join("a.png");
        save_png(&png, &p).unwrap();
        for f in ["jpg", "bmp", "tiff", "png"] {
            let to = dir.join(format!("b.{f}"));
            convert(png.to_str().unwrap(), &to, f, 20, 0.9).unwrap();
            let q = load(to.to_str().unwrap(), 0).unwrap();
            let at = |x: u32| q.bgra[(5 * q.w + x) as usize * 4..][..4].to_vec();
            assert_eq!((q.w, q.h), (20, 10), "{f}");
            assert!(at(3)[2] > 240 && at(3)[1] < 20, "{f}: {:?}", at(3));
            assert!(if matches!(f, "jpg" | "bmp") { at(17).iter().all(|v| *v > 240) } else { at(17)[3] == 0 }, "{f}: {:?}", at(17));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn blur_keeps_brightness() {
        let mut p = Pixels { w: 40, h: 20, bgra: vec![100; 40 * 20 * 4] };
        p.blur(6);
        assert!(p.bgra.iter().all(|v| *v == 100));
        assert_eq!(p.shrink(4, 4).bgra, vec![100; 64]);
    }
}

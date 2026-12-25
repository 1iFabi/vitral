//! Keeps the pictures of the lock screen and of Windows' PIN screen the same as the wallpaper, whichever program draws it.
use std::{collections::hash_map::DefaultHasher, fs, hash::{Hash, Hasher}, path::{Path, PathBuf}, time::Duration};
use windows::{core::*, Graphics::Imaging::*, Storage::{StorageFile, Streams::*}, System::UserProfile::LockScreen,
    Win32::{Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::*}, Storage::Xps::*, System::{Registry::*, WinRT::*}, UI::WindowsAndMessaging::*}};

pub struct Pic { pub w: usize, pub h: usize, pub px: Vec<u8> } // BGRA

pub fn home() -> PathBuf { Path::new(&std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Packages/Microsoft.LockApp_cw5n1h2txyewy/LocalState") }
pub fn log(text: &str) {
    use std::io::Write;
    let file = std::env::temp_dir().join("vitral-curtain.log");
    let long = fs::metadata(&file).is_ok_and(|m| m.len() > 200_000);
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut f) = fs::File::options().create(true).append(!long).write(true).truncate(long).open(file) { let _ = writeln!(f, "{:02}-{:02} {:02}:{:02}:{:02}.{:03} {text}", t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds); }
}

pub fn watch() {
    std::thread::spawn(|| {
        let dir = home();
        if !dir.join("vitral-wall.jpg").exists() { return } // the lock screen is not installed
        unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
        let (note, mut before) = (dir.join("vitral-wall.txt"), String::new());
        loop {
            let now = stamp();
            // twice the same: the program has finished changing it. The new one gets a moment to load
            if now == before && fs::read_to_string(&note).unwrap_or_default() != now {
                std::thread::sleep(Duration::from_secs(3));
                match unsafe { shot() }.and_then(|p| save(&dir, &p)) {
                    Ok(()) => { let _ = fs::write(&note, &now); log("the wallpaper changed: lock and PIN screens updated") }
                    Err(e) => { log(&format!("FAILED wallpaper: {e:?}")); std::thread::sleep(Duration::from_secs(20)) }
                }
            }
            before = now;
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
/// Changes when the wallpaper does: Windows' own, or what Wallpaper Engine has chosen.
fn stamp() -> String {
    let mut h = DefaultHasher::new();
    if let Ok(m) = fs::metadata(Path::new(&std::env::var("APPDATA").unwrap_or_default()).join("Microsoft/Windows/Themes/TranscodedWallpaper")) { (m.len(), m.modified().ok()).hash(&mut h) }
    let (mut b, mut n) = ([0u16; 512], 1024u32);
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\WallpaperEngine"), w!("installPath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok() {
        let exe = String::from_utf16_lossy(&b).trim_end_matches('\0').to_string();
        if let Ok(all) = Path::new(&exe).parent().ok_or(()).and_then(|d| fs::read_to_string(d.join("config.json")).map_err(|_| ())) { chosen(&all).hash(&mut h) }
    }
    format!("{:016x}", h.finish())
}
fn chosen(config: &str) -> &str {
    let Some((_, rest)) = config.split_once("\"wallpaperconfig\"") else { return "" };
    rest.split_once("\"wallpaperconfigrecent\"").map_or(rest, |v| v.0)
}

/// The main screen's wallpaper, without the desktop's icons: they go out for the moment the picture takes.
pub unsafe fn shot() -> Result<Pic> {
    let desk = FindWindowW(w!("Progman"), None)?;
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, &mut c);
        if String::from_utf16_lossy(&c[..n as usize]) != "SHELLDLL_DefView" { return true.into() }
        *(l.0 as *mut HWND) = h;
        false.into()
    }
    let mut view = HWND::default();
    let _ = EnumChildWindows(Some(desk), Some(each), LPARAM(&mut view as *mut _ as _));
    if view.is_invalid() { let _ = EnumWindows(Some(over), LPARAM(&mut view as *mut _ as _)); } // some programs move it to a window of its own
    unsafe extern "system" fn over(h: HWND, l: LPARAM) -> BOOL { let _ = EnumChildWindows(Some(h), Some(each), l); (*(l.0 as *mut HWND)).is_invalid().into() }
    let icons = FindWindowExW(Some(view), None, w!("SysListView32"), None).ok().filter(|h| !view.is_invalid() && IsWindowVisible(*h).as_bool());
    struct Back(Option<HWND>);
    impl Drop for Back { fn drop(&mut self) { if let Some(h) = self.0 { unsafe { let _ = ShowWindowAsync(h, SW_SHOWNA); } } } }
    let back = Back(icons);
    if let Some(h) = icons { let _ = ShowWindowAsync(h, SW_HIDE); std::thread::sleep(Duration::from_millis(60)); for _ in 0..3 { let _ = DwmFlush(); } }
    let mut r = RECT::default();
    GetWindowRect(desk, &mut r)?;
    let (all, w, h) = (r, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let screen = GetDC(None);
    let (from, to) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
    let (big, small) = (CreateCompatibleBitmap(screen, all.right - all.left, all.bottom - all.top), CreateCompatibleBitmap(screen, w, h));
    let (a, b) = (SelectObject(from, big.into()), SelectObject(to, small.into()));
    let ok = PrintWindow(desk, from, PRINT_WINDOW_FLAGS(2)).as_bool(); // PW_RENDERFULLCONTENT
    drop(back);
    let _ = BitBlt(to, 0, 0, w, h, Some(from), -all.left, -all.top, SRCCOPY);
    SelectObject(from, a); SelectObject(to, b);
    let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let rows = GetDIBits(screen, small, 0, h as u32, Some(px.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
    let _ = (DeleteDC(from), DeleteDC(to), DeleteObject(big.into()), DeleteObject(small.into()), ReleaseDC(None, screen));
    let plain = px.chunks_exact(4 * 97).all(|p| p[..3] == px[..3]);
    if !ok || rows != h || plain { return Err(Error::new(E_FAIL, "no picture of the desktop")) }
    Ok(Pic { w: w as usize, h: h as usize, px })
}
/// The same three files make.py prepares, and Windows' own lock picture, which the PIN screen shows.
fn save(dir: &Path, p: &Pic) -> Result<()> {
    let dark = |p: &Pic, by: f32| Pic { w: p.w, h: p.h, px: p.px.chunks_exact(4).flat_map(|c| [(c[0] as f32 * by) as u8, (c[1] as f32 * by) as u8, (c[2] as f32 * by) as u8, 255]).collect() };
    let mut soft = half(p);
    blur(&mut soft, 20. * p.h as f32 / 1440. / 2.);
    let sharp = encode(BitmapEncoder::JpegEncoderId()?, &dark(p, 0.9))?;
    put(&dir.join("vitral-blur.jpg"), &encode(BitmapEncoder::JpegEncoderId()?, &dark(&soft, 0.68))?)?;
    put(&dir.join("vitral-wall.jpg"), &sharp)?;
    let own = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("lock-wall.jpg"))).ok_or(E_FAIL)?;
    put(&own, &sharp)?;
    LockScreen::SetImageFileAsync(&StorageFile::GetFileFromPathAsync(&HSTRING::from(own.as_path()))?.get()?)?.get()
}
fn put(to: &Path, bytes: &[u8]) -> Result<()> {
    let new = to.with_extension("new");
    fs::write(&new, bytes)?;
    Ok(fs::rename(new, to)?)
}
pub fn encode(kind: GUID, p: &Pic) -> Result<Vec<u8>> {
    let mem = InMemoryRandomAccessStream::new()?;
    let to = BitmapEncoder::CreateAsync(kind, &mem)?.get()?;
    let alpha = if kind == BitmapEncoder::PngEncoderId()? { BitmapAlphaMode::Premultiplied } else { BitmapAlphaMode::Ignore };
    to.SetPixelData(BitmapPixelFormat::Bgra8, alpha, p.w as u32, p.h as u32, 96., 96., &p.px)?;
    to.FlushAsync()?.get()?;
    let read = DataReader::CreateDataReader(&mem.GetInputStreamAt(0)?)?;
    let mut out = vec![0u8; read.LoadAsync(mem.Size()? as u32)?.get()? as usize];
    read.ReadBytes(&mut out)?;
    Ok(out)
}
pub fn decode(file: &Path) -> Result<Pic> {
    let mem = InMemoryRandomAccessStream::new()?;
    let to = DataWriter::CreateDataWriter(&mem)?;
    to.WriteBytes(&fs::read(file)?)?;
    to.StoreAsync()?.get()?;
    let from = BitmapDecoder::CreateAsync(&mem)?.get()?;
    let px = from.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, &BitmapTransform::new()?, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.get()?.DetachPixelData()?;
    Ok(Pic { w: from.PixelWidth()? as usize, h: from.PixelHeight()? as usize, px: px.to_vec() })
}
fn half(p: &Pic) -> Pic {
    let (w, h) = (p.w / 2, p.h / 2);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h { for x in 0..w { for c in 0..4 {
        let at = |x: usize, y: usize| p.px[(y * p.w + x) * 4 + c] as u16;
        px.push(((at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1)) / 4) as u8)
    } } }
    Pic { w, h, px }
}
/// A Gaussian blur, as three averages one after the other.
fn blur(p: &mut Pic, sigma: f32) {
    let r = (((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.).round().max(1.) as isize;
    let mut line = Vec::new();
    let mut run = |px: &mut [u8], from: usize, step: usize, n: usize| {
        line.clear();
        line.extend((0..n).map(|i| px[from + i * step] as i32));
        let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
        let mut sum: i32 = (-r..=r).map(at).sum();
        for i in 0..n as isize { px[from + i as usize * step] = (sum / (2 * r as i32 + 1)) as u8; sum += at(i + r + 1) - at(i - r) }
    };
    for _ in 0..3 {
        for y in 0..p.h { for c in 0..3 { run(&mut p.px, y * p.w * 4 + c, 4, p.w) } }
        for x in 0..p.w { for c in 0..3 { run(&mut p.px, x * 4 + c, p.w * 4, p.h) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_wallpaper_engine_chose() {
        let of = |a: &str, b: &str| format!("{{\"wallpaperconfig\" : {{\"file\" : \"{a}\"}}, \"wallpaperconfigrecent\" : \"{b}\"}}");
        assert_eq!(chosen(&of("a.mp4", "1")), chosen(&of("a.mp4", "2")));
        assert_ne!(chosen(&of("a.mp4", "1")), chosen(&of("b.mp4", "1")));
    }
    #[test] #[ignore] // takes the real desktop's picture: VITRAL_SHOTS=<folder> cargo test --release -- --ignored
    fn takes_the_wallpaper() {
        let to = PathBuf::from(std::env::var("VITRAL_SHOTS").unwrap());
        unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let t = std::time::Instant::now();
        let p = unsafe { shot() }.unwrap();
        println!("{}x{} in {} ms, stamp {}", p.w, p.h, t.elapsed().as_millis(), stamp());
        fs::write(to.join("desk.png"), encode(BitmapEncoder::PngEncoderId().unwrap(), &p).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let mut soft = half(&p); blur(&mut soft, 10.);
        println!("blurred in {} ms", t.elapsed().as_millis());
        fs::write(to.join("desk-soft.jpg"), encode(BitmapEncoder::JpegEncoderId().unwrap(), &soft).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let back = decode(&to.join("desk-soft.jpg")).unwrap();
        println!("read {}x{} in {} ms", back.w, back.h, t.elapsed().as_millis());
    }
    #[test]
    fn blurs_without_moving_or_darkening() {
        let mut p = Pic { w: 101, h: 61, px: vec![0; 101 * 61 * 4] };
        for y in 20..41 { for x in 40..61 { p.px[(y * 101 + x) * 4] = 255 } }
        blur(&mut p, 4.);
        let at = |x: usize, y: usize| p.px[(y * 101 + x) * 4] as i32;
        assert!(at(50, 30) > 200 && (at(40, 30) - 128).abs() < 20 && at(5, 5) == 0, "{} {}", at(50, 30), at(40, 30));
        assert!((at(35, 30) - at(65, 30)).abs() <= 2);
        let mut flat = Pic { w: 30, h: 20, px: vec![90; 2400] };
        blur(&mut flat, 9.);
        assert!(flat.px.iter().all(|v| *v == 90));
    }
}

//! Pictures of the desktop as it stands: the wallpaper, whichever program draws it, and the icons.
use crate::image::Pixels;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapEncoder, BitmapPixelFormat};
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Changes when the wallpaper does: Windows' own, or what Wallpaper Engine has chosen.
pub(crate) fn stamp() -> String {
    let mut h = DefaultHasher::new();
    if let Ok(m) = fs::metadata(PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft/Windows/Themes/TranscodedWallpaper")) {
        (m.len(), m.modified().ok()).hash(&mut h);
    }
    if let Some(exe) = crate::util::reg_text(HKEY_CURRENT_USER, r"Software\WallpaperEngine", "installPath") {
        if let Some(all) = Path::new(&exe).parent().and_then(|d| fs::read_to_string(d.join("config.json")).ok()) {
            chosen(&all).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}
pub(crate) fn chosen(config: &str) -> &str {
    let Some((_, rest)) = config.split_once("\"wallpaperconfig\"") else { return "" };
    rest.split_once("\"wallpaperconfigrecent\"").map_or(rest, |v| v.0)
}

/// The icons of the desktop, out of the picture until this is dropped.
struct Icons(Option<HWND>);
impl Icons {
    /// Their window, unless the user has them hidden.
    unsafe fn find(desk: HWND) -> Option<HWND> {
        unsafe extern "system" fn view(h: HWND, l: LPARAM) -> BOOL {
            let mut c = [0u16; 32];
            let n = GetClassNameW(h, &mut c);
            if String::from_utf16_lossy(&c[..n as usize]) != "SHELLDLL_DefView" {
                return true.into();
            }
            *(l.0 as *mut HWND) = h;
            false.into()
        }
        unsafe extern "system" fn top(h: HWND, l: LPARAM) -> BOOL {
            let _ = EnumChildWindows(Some(h), Some(view), l);
            (*(l.0 as *mut HWND)).is_invalid().into()
        }
        let mut found = HWND::default();
        let _ = EnumChildWindows(Some(desk), Some(view), LPARAM(&mut found as *mut _ as _));
        if found.is_invalid() {
            // Some programs move it to a window of its own.
            let _ = EnumWindows(Some(top), LPARAM(&mut found as *mut _ as _));
        }
        FindWindowExW(Some(found), None, w!("SysListView32"), None).ok().filter(|h| !found.is_invalid() && IsWindowVisible(*h).as_bool())
    }
    unsafe fn hide(desk: HWND) -> Icons {
        let list = Icons::find(desk);
        if let Some(h) = list {
            let _ = ShowWindowAsync(h, SW_HIDE);
            std::thread::sleep(Duration::from_millis(60));
            for _ in 0..3 {
                let _ = DwmFlush();
            }
        }
        Icons(list)
    }
}
impl Drop for Icons {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            unsafe {
                let _ = ShowWindowAsync(h, SW_SHOWNA);
            }
        }
    }
}
/// The wallpaper of a screen, whichever program draws it. `clean`: without the icons, which are away for a moment.
pub(crate) unsafe fn shot_of(x: i32, y: i32, w: i32, h: i32, clean: bool) -> Result<Pixels> {
    let desk = FindWindowW(w!("Progman"), None)?;
    let icons = if clean { Icons::hide(desk) } else { Icons(None) };
    // PW_RENDERFULLCONTENT
    let p = print(desk, (x, y, w, h), 2, || drop(icons))?;
    if p.bgra.chunks_exact(4 * 97).all(|c| c[..3] == p.bgra[..3]) {
        return Err(Error::new(E_FAIL, "the desktop shows nothing"));
    }
    Ok(p)
}
/// The icons of a screen's desktop and nothing else, with premultiplied alpha.
pub(crate) unsafe fn icons_of(x: i32, y: i32, w: i32, h: i32) -> Result<Pixels> {
    let list = Icons::find(FindWindowW(w!("Progman"), None)?).ok_or(E_FAIL)?;
    let p = print(list, (x, y, w, h), 0, || ())?;
    // A Windows that says nothing about what is see-through would cover the picture.
    if p.bgra.chunks_exact(4).filter(|c| c[3] > 250).count() * 2 > p.bgra.len() / 4 || p.bgra.chunks_exact(4).any(|c| c[..3].iter().any(|v| *v > c[3])) {
        return Err(Error::new(E_FAIL, "the icons are not alone"));
    }
    Ok(p)
}
/// What a window draws in this part of the screen. `done`: it has drawn.
unsafe fn print(from_window: HWND, (x, y, w, h): (i32, i32, i32, i32), how: u32, done: impl FnOnce()) -> Result<Pixels> {
    let mut all = RECT::default();
    GetWindowRect(from_window, &mut all)?;
    let screen = GetDC(None);
    let (from, to) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
    let (big, small) = (CreateCompatibleBitmap(screen, all.right - all.left, all.bottom - all.top), CreateCompatibleBitmap(screen, w, h));
    let (a, b) = (SelectObject(from, big.into()), SelectObject(to, small.into()));
    let ok = PrintWindow(from_window, from, PRINT_WINDOW_FLAGS(how)).as_bool();
    done();
    let _ = BitBlt(to, 0, 0, w, h, Some(from), x - all.left, y - all.top, SRCCOPY);
    SelectObject(from, a);
    SelectObject(to, b);
    let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let rows = GetDIBits(screen, small, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
    let _ = (DeleteDC(from), DeleteDC(to), DeleteObject(big.into()), DeleteObject(small.into()), ReleaseDC(None, screen));
    if !ok || rows != h {
        return Err(Error::new(E_FAIL, "the window draws nothing"));
    }
    Ok(Pixels { w: w as u32, h: h as u32, bgra })
}
/// A window as it is, whatever lies over it. Its place on the screen: what is seen of it, without the edges to grab.
pub(crate) fn window(h: HWND, at: (i32, i32, i32, i32)) -> Result<Pixels> {
    // PW_RENDERFULLCONTENT
    let mut p = unsafe { print(h, at, 2, || ()) }?;
    if p.bgra.chunks_exact(4).all(|c| c[..3] == p.bgra[..3]) {
        return Err(Error::new(E_FAIL, "the window shows nothing"));
    }
    p.bgra.chunks_exact_mut(4).for_each(|c| c[3] = 255);
    Ok(p)
}
pub(crate) fn jpeg(p: &Pixels) -> Result<Vec<u8>> {
    let mem = InMemoryRandomAccessStream::new()?;
    let to = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &mem)?.join()?;
    to.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, p.w, p.h, 96.0, 96.0, &p.bgra)?;
    to.FlushAsync()?.join()?;
    let read = DataReader::CreateDataReader(&mem.GetInputStreamAt(0)?)?;
    let mut out = vec![0u8; read.LoadAsync(mem.Size()? as u32)?.join()? as usize];
    read.ReadBytes(&mut out)?;
    Ok(out)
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
    #[test]
    fn makes_a_jpeg_that_can_be_read() {
        let p = Pixels { w: 40, h: 20, bgra: [30, 120, 200, 255].repeat(800) };
        let back = crate::image::decode(&jpeg(&p).unwrap(), 0).unwrap();
        assert_eq!((back.w, back.h), (40, 20));
        assert!(back.bgra[0].abs_diff(30) < 6 && back.bgra[2].abs_diff(200) < 6);
    }
}

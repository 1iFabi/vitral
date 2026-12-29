//! The window without the title bar of Windows: the page reaches the top and draws its own buttons. Everything the bar did
//! stays: moving, sizes, double click, the menu of the window, snapping.
use super::*;
use winapi::shared::windef::{HWND, POINT, RECT};

impl App {
    /// Takes the title bar away, and keeps the size the page had with it.
    pub fn take_frame(&self, hwnd: HWND, size: (u32, u32)) {
        const KEEP: u32 = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, KEEP | SWP_NOSIZE | SWP_FRAMECHANGED);
            let (mut outer, mut page): (RECT, RECT) = std::mem::zeroed();
            GetWindowRect(hwnd, &mut outer);
            GetClientRect(hwnd, &mut page);
            let px = |v: u32| (v as f64 * self.scale).round() as i32;
            let (w, h) = (outer.right - outer.left - page.right + px(size.0), outer.bottom - outer.top - page.bottom + px(size.1));
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h, KEEP);
        }
    }

    /// WM_NCCALCSIZE: the sides stay those of Windows, invisible and good to pull; the top is the page's.
    pub fn frame_size(&self, hwnd: HWND, w: usize, l: isize) -> isize {
        unsafe {
            let r = l as *mut RECT; // the first thing in NCCALCSIZE_PARAMS too
            let top = (*r).top;
            let out = DefWindowProcW(hwnd, WM_NCCALCSIZE, w, l);
            // a window over the whole screen hangs over its edges by its frame
            let over = if IsZoomed(hwnd) != 0 { GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER) } else { 0 };
            (*r).top = top + over;
            out
        }
    }

    /// WM_NCHITTEST.
    pub fn frame_hit(&self, hwnd: HWND, l: isize) -> isize {
        let was = unsafe { DefWindowProcW(hwnd, WM_NCHITTEST, 0, l) };
        let Ok(ui) = self.ui.try_borrow() else { return was };
        if was != HTCLIENT as isize {
            return was;
        }
        let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
        let whole = unsafe {
            ScreenToClient(hwnd, &mut p);
            IsZoomed(hwnd) != 0
        };
        let Some(lay) = &ui.lay else { return was };
        let edge = (6.0 * self.scale) as i32;
        if !whole && p.y < edge {
            return if p.x < edge { HTTOPLEFT } else if p.x >= lay.client.r - edge { HTTOPRIGHT } else { HTTOP };
        }
        match self.hit_test(&ui, p.x, p.y) {
            Hit::Caption(1) => HTMAXBUTTON, // Windows 11 shows its places for the window over it
            Hit::None if !ui.run && p.y < lay.title.b => HTCAPTION,
            _ => was,
        }
    }

    /// The pointer over what Windows takes for its own part: only the whole screen button looks different.
    pub fn frame_hover(&self, hwnd: HWND, over: isize) {
        let hit = if over == HTMAXBUTTON { Hit::Caption(1) } else { Hit::None };
        let Ok(mut ui) = self.ui.try_borrow_mut() else { return };
        let (changed, tip) = (ui.hit != hit, ui.tip.take().is_some());
        ui.hit = hit;
        ui.hover_list = false;
        drop(ui);
        unsafe {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        if changed || tip {
            self.invalidate();
        }
    }

    pub fn toggle_whole(&self, hwnd: HWND) {
        unsafe { PostMessageW(hwnd, WM_SYSCOMMAND, if IsZoomed(hwnd) != 0 { SC_RESTORE } else { SC_MAXIMIZE }, 0) };
    }
}

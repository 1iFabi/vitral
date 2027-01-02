//! Files and text dragged onto the bar from other programs.
use crate::win::{push, Ev};
use vitral_platform::{apps, clipboard};
use vitral_platform::util::hwnd;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;

/// The dragged picture is not drawn: it would lie over what the wheel offers.
pub static PLAIN: AtomicBool = AtomicBool::new(false);

#[implement(IDropTarget)]
struct Target {
    win: isize,
    /// It only wants to know what is being dragged, and takes nothing.
    asks: bool,
    /// Whether there is anything we can keep in what is being dragged.
    good: Cell<bool>,
    /// Ours go their own way, and are told about elsewhere.
    ours: Cell<bool>,
    /// What its source lets us do with it: programs from the lists of Windows can only be linked to.
    how: Cell<DROPEFFECT>,
    /// Draws the dragged picture under the pointer, as Explorer does.
    helper: Option<IDropTargetHelper>,
    /// It was told when this came in, and has to hear the rest as well.
    drawn: Cell<bool>,
}

fn format(cf: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC { cfFormat: cf.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
fn files(d: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = d.GetData(&format(CF_HDROP)) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::dropped(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v
    }
}
fn text(d: &IDataObject) -> Option<String> {
    unsafe {
        let mut m = d.GetData(&format(CF_UNICODETEXT)).ok()?;
        let s = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::text_in(m.u.hGlobal) } else { None };
        ReleaseStgMedium(&mut m);
        s
    }
}

impl Target {
    fn picture(&self) -> Option<&IDropTargetHelper> {
        self.helper.as_ref().filter(|_| self.drawn.get())
    }
    fn over(&self, pt: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(hwnd(self.win), &mut p);
        }
        (p.x, p.y)
    }
    fn effect(&self) -> DROPEFFECT {
        // Never a move: whoever drags it would delete the original.
        [DROPEFFECT_COPY, DROPEFFECT_LINK].into_iter().find(|e| self.good.get() && self.how.get().contains(*e)).unwrap_or(DROPEFFECT_NONE)
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        if self.asks {
            self.good.set(false);
            push(Ev::Carried(d.as_ref().filter(|_| !crate::take::OURS.load(Relaxed)).map(files).unwrap_or_default()));
            unsafe { *out = DROPEFFECT_NONE };
            return Ok(());
        }
        unsafe {
            let ours = crate::take::OURS.load(Relaxed);
            let pins = d.as_ref().filter(|_| !ours).map(apps::dragged).unwrap_or_default();
            let ok = !ours && (!pins.is_empty() || d.as_ref().is_some_and(|d| [CF_HDROP, CF_UNICODETEXT].iter().any(|f| d.QueryGetData(&format(*f)).is_ok())));
            self.good.set(ok);
            self.ours.set(ours);
            self.how.set(*out);
            if !ours {
                // Also what we cannot keep, such as an attachment of a mail: it may be on its way to an app.
                push(Ev::Bring(pins, ok));
            }
            *out = self.effect();
            self.drawn.set(!PLAIN.load(Relaxed));
            if let (Some(h), Some(d)) = (self.picture(), d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, self.effect());
            }
        }
        if !self.ours.get() {
            push(Ev::Drag(self.win, Some(self.over(pt))));
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *out = self.effect();
            if let Some(h) = self.picture() {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, self.effect());
            }
        }
        if !self.ours.get() {
            push(Ev::Drag(self.win, Some(self.over(pt))));
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = self.picture() {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        if !self.ours.get() {
            push(Ev::Drag(self.win, None));
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe { *out = self.effect() };
        if let Some(d) = d.as_ref().filter(|_| self.good.get()) {
            if let Some(h) = self.picture() {
                unsafe {
                    let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, self.effect());
                }
            }
            let f = files(d);
            let t = if f.is_empty() { text(d) } else { None };
            push(Ev::Drop(self.win, f, t));
        }
        Ok(())
    }
}

/// Let things be dropped on a window.
pub fn accept(win: isize) {
    target(win, false)
}
/// Learn which files are being dragged over a window.
pub fn ask(win: isize) {
    target(win, true)
}
fn target(win: isize, asks: bool) {
    let _ = unsafe { RegisterDragDrop(hwnd(win), &made(win, asks)) };
}
pub(crate) fn made(win: isize, asks: bool) -> IDropTarget {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        Target { win, asks, good: Cell::new(false), ours: Cell::new(true), how: Cell::new(DROPEFFECT_NONE), helper, drawn: Cell::new(false) }.into()
    }
}
pub fn refuse(win: isize) {
    unsafe {
        let _ = RevokeDragDrop(hwnd(win));
    }
}

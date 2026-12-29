use std::ptr::null_mut;
use winapi::shared::windef::{HBRUSH, HDC, HGDIOBJ, POINT, RECT};
use winapi::um::{wingdi::*, winuser::*};
use super::{Font, Fonts, R, Rgb, Theme};
use windows_sys::Win32::Graphics::GdiPlus as gp;

/// GDI+ draws the edges soft; GDI cannot.
fn gdiplus() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| unsafe {
        let mut token = 0;
        let input = gp::GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        gp::GdiplusStartup(&mut token, &input, null_mut()) == 0
    })
}

fn argb(c: Rgb, a: u8) -> u32 {
    (a as u32) << 24 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}

/// Контекст рисования: DC + масштаб + тема + шрифты.
pub struct G<'a> {
    pub dc: HDC,
    /// The window itself, as far as it has to be painted.
    pub seen: HDC,
    pub s: f64,
    pub th: Theme,
    pub fonts: &'a Fonts,
}

impl<'a> G<'a> {
    pub fn px(&self, v: f64) -> i32 {
        (v * self.s).round() as i32
    }

    /// Is any of this painted now? The rest would be drawn for nothing.
    pub fn shown(&self, r: R) -> bool {
        self.seen.is_null() || unsafe { RectVisible(self.seen, &r.rc()) != 0 }
    }

    pub fn fill(&self, r: R, c: Rgb) {
        unsafe {
            let prev = SetDCBrushColor(self.dc, c.c());
            FillRect(self.dc, &r.rc(), GetStockObject(DC_BRUSH as i32) as HBRUSH);
            SetDCBrushColor(self.dc, prev);
        }
    }

    pub fn hline(&self, x0: i32, x1: i32, y: i32, c: Rgb) {
        self.fill(R::new(x0, y, x1, y + 1.max(self.px(1.0) / 2)), c)
    }

    pub fn vline(&self, x: i32, y0: i32, y1: i32, c: Rgb) {
        self.fill(R::new(x, y0, x + 1.max(self.px(1.0) / 2), y1), c)
    }

    /// A pen and brush with soft edges on this DC, within its clip.
    fn soft(&self, draw: impl FnOnce(*mut gp::GpGraphics)) {
        let mut g = null_mut();
        unsafe {
            if gdiplus() && gp::GdipCreateFromHDC(self.dc as _, &mut g) == 0 {
                gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
                gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
                draw(g);
                gp::GdipDeleteGraphics(g);
            }
        }
    }

    fn path(r: (f32, f32, f32, f32), radius: f32, draw: impl FnOnce(*mut gp::GpPath)) {
        let (l, t, w, h) = r;
        let d = (radius * 2.0).min(w).min(h).max(0.1);
        let mut p = null_mut();
        unsafe {
            if gp::GdipCreatePath(gp::FillModeAlternate, &mut p) != 0 {
                return;
            }
            for (x, y, a) in [(l, t, 180.0), (l + w - d, t, 270.0), (l + w - d, t + h - d, 0.0), (l, t + h - d, 90.0)] {
                gp::GdipAddPathArc(p, x, y, d, d, a, 90.0);
            }
            gp::GdipClosePathFigure(p);
            draw(p);
            gp::GdipDeletePath(p);
        }
    }

    pub fn round(&self, r: R, radius: i32, c: Rgb) {
        if r.w() <= 0 || r.h() <= 0 || !self.shown(r) {
            return;
        }
        self.soft(|g| Self::path((r.l as f32, r.t as f32, r.w() as f32, r.h() as f32), radius as f32, |p| unsafe {
            let mut b = null_mut();
            gp::GdipCreateSolidFill(argb(c, 255), &mut b);
            gp::GdipFillPath(g, b as _, p);
            gp::GdipDeleteBrush(b as _);
        }));
    }

    /// The outline of what is chosen, inside `r`.
    pub fn ring(&self, r: R, radius: i32, c: Rgb) {
        let w = (2.0 * self.s) as f32;
        let r = (r.l as f32 + w / 2.0, r.t as f32 + w / 2.0, r.w() as f32 - w, r.h() as f32 - w);
        self.soft(|g| Self::path(r, radius as f32 - w / 2.0, |p| unsafe {
            let mut pen = null_mut();
            gp::GdipCreatePen1(argb(c, 255), w, gp::UnitPixel, &mut pen);
            gp::GdipDrawPath(g, pen, p);
            gp::GdipDeletePen(pen);
        }));
    }

    /// Darkens what is already there.
    pub fn veil(&self, r: R, alpha: u8) {
        self.soft(|g| unsafe {
            let mut b = null_mut();
            gp::GdipCreateSolidFill(argb(Rgb(0, 0, 0), alpha), &mut b);
            gp::GdipFillRectangleI(g, b as _, r.l, r.t, r.w(), r.h());
            gp::GdipDeleteBrush(b as _);
        });
    }

    /// Текст в прямоугольнике. `flags` — DT_*; по умолчанию слева, по центру по вертикали, с многоточием.
    pub fn text_in(&self, r: R, s: &str, f: Font, c: Rgb, flags: u32) {
        if s.is_empty() {
            return;
        }
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, c.c());
            if !self.line(r, &w, f, flags) {
                let mut rc = r.rc();
                DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut rc, flags | DT_NOPREFIX);
            }
            SelectObject(self.dc, old);
        }
    }

    /// One line that fits, as DrawTextW would show it, for a fraction of the price. false: it has to do it itself.
    fn line(&self, r: R, w: &[u16], f: Font, flags: u32) -> bool {
        flags & (DT_SINGLELINE | DT_VCENTER) == DT_SINGLELINE | DT_VCENTER && self.fonts.with_run(self.dc, f, w, |run| {
            let free = r.w() - run.width;
            if free < 0 || run.height > r.h() {
                return false;
            }
            let x = r.l + if flags & DT_RIGHT != 0 { free } else if flags & DT_CENTER != 0 { free / 2 } else { 0 };
            let y = r.t + (r.h() - run.height) / 2;
            unsafe { ExtTextOutW(self.dc, x, y, ETO_GLYPH_INDEX | ETO_CLIPPED, &r.rc(), run.glyphs.as_ptr(), run.glyphs.len() as u32, run.steps.as_ptr()) != 0 }
        })
    }

    pub fn text(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    pub fn text_right(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    pub fn text_center(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    /// Высота текста с переносом по словам при заданной ширине; слово длиннее строки (путь) тоже переносится.
    pub fn wrap_h(&self, s: &str, f: Font, w: i32) -> i32 {
        let ws: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let mut rc = RECT { left: 0, top: 0, right: w.max(10), bottom: 0 };
            DrawTextW(self.dc, ws.as_ptr(), ws.len() as i32, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
            SelectObject(self.dc, old);
            rc.bottom
        }
    }

    pub fn text_wrapped(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EDITCONTROL);
    }

    pub fn text_w(&self, s: &str, f: Font) -> i32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let mut sz = std::mem::zeroed();
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut sz);
            SelectObject(self.dc, old);
            sz.cx
        }
    }

    /// Символ из шрифта значков по центру прямоугольника.
    pub fn glyph(&self, r: R, ch: char, c: Rgb, small: bool) {
        let mut b = [0u8; 4];
        self.text_center(r, ch.encode_utf8(&mut b), if small { Font::IconsSm } else { Font::Icons }, c);
    }

    pub fn polyline(&self, pts: &[POINT], c: Rgb, width: i32) {
        if pts.len() < 2 {
            return;
        }
        self.soft(|g| unsafe {
            let mut pen = null_mut();
            gp::GdipCreatePen1(argb(c, 255), width as f32, gp::UnitPixel, &mut pen);
            gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
            gp::GdipDrawLinesI(g, pen, pts.as_ptr() as _, pts.len() as i32);
            gp::GdipDeletePen(pen);
        });
    }

    pub fn polygon(&self, pts: &[POINT], c: Rgb) {
        if pts.len() < 3 {
            return;
        }
        self.soft(|g| unsafe {
            let mut b = null_mut();
            gp::GdipCreateSolidFill(argb(c, 255), &mut b);
            gp::GdipFillPolygonI(g, b as _, pts.as_ptr() as _, pts.len() as i32, gp::FillModeAlternate);
            gp::GdipDeleteBrush(b as _);
        });
    }

    pub fn icon(&self, hicon: isize, x: i32, y: i32, size: i32) {
        if hicon != 0 {
            unsafe { DrawIconEx(self.dc, x, y, hicon as _, size, size, 0, null_mut(), 3 /*DI_NORMAL*/) };
        }
    }

    pub fn clip(&self, r: R) {
        unsafe {
            let rgn = CreateRectRgn(r.l, r.t, r.r, r.b);
            SelectClipRgn(self.dc, rgn);
            DeleteObject(rgn as HGDIOBJ);
        }
    }

    pub fn unclip(&self) {
        unsafe { SelectClipRgn(self.dc, null_mut()) };
    }

    /// The same, with round corners.
    pub fn with_round_clip(&self, r: R, radius: i32, f: impl FnOnce()) {
        self.with_clip(r, || {
            unsafe {
                let rgn = CreateRoundRectRgn(r.l, r.t, r.r + 1, r.b + 1, radius * 2, radius * 2);
                ExtSelectClipRgn(self.dc, rgn, RGN_AND);
                DeleteObject(rgn as HGDIOBJ);
            }
            f()
        });
    }

    /// Intersects `r` with the current DC clip region and restores the previous clip on return.
    pub fn with_clip(&self, r: R, f: impl FnOnce()) {
        let saved = unsafe {
            let s = SaveDC(self.dc);
            IntersectClipRect(self.dc, r.l, r.t, r.r, r.b);
            s
        };
        f();
        if saved != 0 {
            unsafe { RestoreDC(self.dc, saved) };
        }
    }
}

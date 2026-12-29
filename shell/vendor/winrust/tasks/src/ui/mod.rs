//! Тема, шрифты и примитивы рисования (GDI) в стиле диспетчера задач Windows 11.
use winapi::shared::windef::{HFONT, HGDIOBJ, RECT};
use smooth_shapes::color::{Color, Palette, rgb};
use winapi::um::wingdi::*;

mod canvas;
mod contrast;
mod run;
pub use canvas::G;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn c(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
    pub fn lerp(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Rgb,       // the window
    pub card: Rgb,     // what tables, graphs and settings lie on
    pub panel: Rgb,    // fields, and the ground of a graph
    pub raised: Rgb,   // the chosen row, the box over the window
    pub track: Rgb,    // buttons, and a switch that is off
    pub text: Rgb,
    pub dim: Rgb,      // приглушённый текст
    pub faint: Rgb,
    pub border: Rgb,
    pub hover: Rgb,    // a row or a page under the pointer
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub label: (Rgb, Rgb), // a tip: its ground and its letters
    pub heat0: Rgb, // «тепловая» подсветка ячеек: от малого значения
    pub heat1: Rgb, // … до большого
    pub warn: Rgb,
    pub bad: Rgb,
}

/// What Vitral wears now: dark or light, the colour everything comes from, and the user's own typeface.
/// Vitral leaves it in this file of the window's folder; without it, as Windows is, in Vitral's first blue.
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub dark: bool,
    pub seed: Color,
    pub font: String,
}

const LOOK: &str = "look.txt";

pub fn write_look(dir: &std::path::Path, look: &Look) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(LOOK), format!("{}\n{}\n{}", if look.dark { "dark" } else { "light" }, look.seed.hex(), look.font))
}

fn parse_look(text: &str) -> Option<Look> {
    let mut l = text.lines();
    let dark = match l.next()? {
        "dark" => true,
        "light" => false,
        _ => return None,
    };
    Some(Look { dark, seed: Color::parse(l.next()?)?, font: l.next().unwrap_or("").to_string() })
}

pub fn look() -> Look {
    let kept = std::fs::read_to_string(crate::store::dir().join(LOOK)).ok();
    kept.and_then(|t| parse_look(&t)).unwrap_or_else(|| Look { dark: crate::sys::system_dark(), seed: rgb(0x7aa7ff), font: String::new() })
}

pub fn current_theme() -> Theme {
    let l = look();
    theme_of(l.dark, l.seed)
}

#[cfg(test)]
pub fn theme(dark: bool) -> Theme {
    theme_of(dark, rgb(0x7aa7ff))
}

/// Vitral's palette, each colour laid over the one below it: GDI has no glass.
fn theme_of(dark: bool, seed: Color) -> Theme {
    let p = Palette::new(dark, seed, 0.3);
    let q = |c: Color| { let v = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8; Rgb(v(c.r), v(c.g), v(c.b)) };
    let over = |under: Rgb, c: Color| under.lerp(q(c), c.a);
    let bg = q(p.solid);
    let card = over(bg, p.card);
    let accent = q(p.accent);
    Theme {
        dark,
        bg,
        card,
        // twice in the dark, where once is hard to see
        panel: if dark { over(over(bg, p.well), p.well) } else { over(bg, p.well) },
        raised: over(card, p.raised.alpha(0.75)),
        track: over(bg, p.track),
        text: q(p.text),
        dim: over(card, p.dim),
        faint: over(card, p.faint),
        border: over(card, p.line),
        hover: over(card, p.glow.alpha(p.glow.a * 0.5)),
        accent,
        on_accent: q(p.on_accent),
        label: (q(p.label.0), q(p.label.1)),
        heat0: card,
        heat1: card.lerp(accent, 0.32),
        warn: q(p.warn),
        bad: q(p.bad),
    }
}

/// The colours of the graphs: the accent first, then others as light and as strong as it, further round the wheel.
pub fn series(th: &Theme, i: usize) -> Rgb {
    let a = th.accent;
    let (l, c, h) = Color { r: a.0 as f32 / 255.0, g: a.1 as f32 / 255.0, b: a.2 as f32 / 255.0, a: 1.0 }.oklch();
    if i == 0 {
        return a;
    }
    let turn = [0.0f32, 45.0, 130.0, 200.0, 290.0][i.min(4)];
    let k = Color::from_oklch(l, c.max(0.1), h + turn.to_radians());
    let v = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb(v(k.r), v(k.g), v(k.b))
}

#[derive(Clone, Copy, PartialEq)]
pub struct R {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl R {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> R {
        R { l, t, r, b }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn inset(&self, d: i32) -> R {
        R::new(self.l + d, self.t + d, self.r - d, self.b - d)
    }
    pub fn rc(&self) -> RECT {
        RECT { left: self.l, top: self.t, right: self.r, bottom: self.b }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Font {
    Ui,       // основной текст
    Small,    // мелкий
    Semibold, // заголовки колонок/разделов
    Title,    // заголовок страницы
    Big,      // крупные числа
    Icons,    // значки (Segoe Fluent Icons)
    IconsSm,
    Group,    // the name over a group of pages
}

pub struct Fonts {
    f: [HFONT; 8],
    runs: [std::cell::RefCell<run::Runs>; 8],
}

fn mk(face: &str, px: i32, weight: i32) -> HFONT {
    let w: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
    unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, w.as_ptr()) }
}

/// Есть ли в системе шрифт значков Windows 11.
fn icon_face() -> &'static str {
    // Segoe Fluent Icons есть в Windows 11; в Windows 10 — Segoe MDL2 Assets (те же коды символов)
    winrust_common::style::icon_face()
}

/// Vitral's own typeface, for this program only: GDI knows its weights by name.
fn own_face() -> &'static str {
    const GSF: &[u8] = include_bytes!("../../../../../crates/compose/src/gsf.ttf");
    static FACE: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    FACE.get_or_init(|| {
        let mut n = 0;
        let kept = unsafe { AddFontMemResourceEx(GSF.as_ptr() as _, GSF.len() as u32, std::ptr::null_mut(), &mut n) };
        if kept.is_null() { "Segoe UI" } else { "Google Sans Flex" }
    })
}

impl Fonts {
    pub fn new(s: f64) -> Fonts {
        let p = |x: f64| (x * s).round() as i32;
        let chosen = look().font;
        let face = if chosen.is_empty() { own_face() } else { &chosen };
        Fonts {
            f: [
                mk(face, p(13.0), 400),
                mk(face, p(12.0), 400),
                mk(face, p(13.0), 600),
                mk(face, p(20.0), 600),
                mk(face, p(17.0), 600),
                mk(icon_face(), p(15.0), 400),
                mk(icon_face(), p(12.0), 400),
                mk(face, p(11.0), 600),
            ],
            runs: Default::default(),
        }
    }
    pub fn get(&self, f: Font) -> HFONT {
        self.f[f as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.f {
            unsafe { DeleteObject(f as HGDIOBJ) };
        }
    }
}

/// Цвет «тепловой» подсветки ячейки по доле от шкалы (корень — чтобы малые значения были заметны).
pub fn heat(th: &Theme, value: f64, scale: f64) -> Rgb {
    th.heat0.lerp(th.heat1, ((value / scale).max(0.0).sqrt()) as f32)
}

/// Человекочитаемые единицы.
pub fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { tf!("{} МБ", "{} MB", ar: "{} MB", ja: "{} MB", pt: "{} MB", zh: "{} MB", es: "{} MB", fr: "{} Mo", tw: "{} MB", uk: "{} МБ", de: "{} MB", pl: "{} MB", group_thousands(mb as u64)) } else if mb >= 100.0 { tf!("{:.0} МБ", "{:.0} MB", ar: "{:.0} MB", ja: "{:.0} MB", pt: "{:.0} MB", zh: "{:.0} MB", es: "{:.0} MB", fr: "{ :.0} Mo", tw: "{:.0} MB", uk: "{:.0} МБ", de: "{:.0} MB", pl: "{:.0} MB", mb) } else { tf!("{:.1} МБ", "{:.1} MB", ar: "{:.1} MB", ja: "{:.1} MB", pt: "{:.1} MB", zh: "{:.1} MB", es: "{:.1} MB", fr: "{ :.1} Mo", tw: "{:.1} MB", uk: "{:.1} МБ", de: "{:.1} MB", pl: "{:.1} MB", mb) }
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}




pub fn fmt_uptime(secs: u64) -> String {
    format!("{}:{:02}:{:02}:{:02}", secs / 86400, secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(group_thousands(3572), "3,572");
        assert_eq!(group_thousands(12), "12");
        assert_eq!(fmt_mem(3_746_000_000), "3,572 МБ");
        assert_eq!(fmt_uptime(2 * 86400 + 18 * 3600 + 27 * 60 + 54), "2:18:27:54");
    }

    #[test]
    fn heat_is_monotonic_and_clamped() {
        let t = theme(true);
        assert_eq!(heat(&t, 0.0, 50.0), t.heat0);
        assert_eq!(heat(&t, 500.0, 50.0), t.heat1);
        let (a, b) = (heat(&t, 5.0, 50.0), heat(&t, 25.0, 50.0));
        assert!(b.2 > a.2);
    }

    #[test]
    fn the_look_vitral_leaves_is_read_back() {
        let l = Look { dark: false, seed: rgb(0xd76689), font: "Segoe UI".into() };
        let dir = std::env::temp_dir().join(format!("vitral-look-{}", std::process::id()));
        write_look(&dir, &l).unwrap();
        assert_eq!(parse_look(&std::fs::read_to_string(dir.join(LOOK)).unwrap()), Some(l));
        let _ = std::fs::remove_dir_all(dir);
        for bad in ["", "dark", "grey\n#ffffff", "dark\nred"] {
            assert_eq!(parse_look(bad), None);
        }
    }

    #[test]
    fn everything_written_can_be_read_in_every_colour() {
        for hue in (0..360).step_by(30) {
            for dark in [true, false] {
                let th = theme_of(dark, Color::from_hsl(hue as f32, 0.7, 0.6));
                for back in [th.bg, th.card, th.raised, th.hover, th.track, th.panel, th.heat1] {
                    assert!(th.text.contrast(back) >= 4.0, "hue {hue} dark {dark}: {:?} on {back:?}", th.text);
                }
                assert!(th.dim.contrast(th.card) >= 4.0, "hue {hue} dark {dark}");
                assert!(th.on_accent.contrast(th.accent) >= 3.0, "hue {hue} dark {dark}");
            }
        }
    }

    #[test]
    fn lerp_endpoints() {
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 0.0), Rgb(0, 0, 0));
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 1.0), Rgb(100, 200, 50));
    }

    #[test]
    fn with_clip_intersects_and_restores_outer_clip() {
        let fonts = Fonts::new(1.0);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let bmp = CreateBitmap(200, 200, 1, 32, null_mut());
            let old = SelectObject(dc, bmp as HGDIOBJ);
            let g = G { dc, seen: null_mut(), s: 1.0, th: theme(true), fonts: &fonts };
            let clip_box = || {
                let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetClipBox(dc, &mut rc);
                (rc.left, rc.top, rc.right, rc.bottom)
            };
            assert_eq!(clip_box(), (0, 0, 200, 200));
            g.with_clip(R::new(10, 20, 150, 160), || {
                assert_eq!(clip_box(), (10, 20, 150, 160));
                g.with_clip(R::new(0, 0, 100, 80), || {
                    assert_eq!(clip_box(), (10, 20, 100, 80));
                });
                assert_eq!(clip_box(), (10, 20, 150, 160));
            });
            assert_eq!(clip_box(), (0, 0, 200, 200));
            SelectObject(dc, old);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(dc);
        }
    }
}

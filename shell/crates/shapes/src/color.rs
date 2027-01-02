//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    /// Lightness, chroma and hue as in CSS `oklch()`, the hue in radians.
    pub fn oklch(self) -> (f32, f32, f32) {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (f(self.r), f(self.g), f(self.b));
        let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let (x, y) = (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
        (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, x.hypot(y), y.atan2(x))
    }
    pub fn from_oklch(l: f32, c: f32, h: f32) -> Color {
        let (a, b) = (c * h.cos(), c * h.sin());
        let q = |x: f32, y: f32| (l + x * a + y * b).powi(3);
        let (l, m, s) = (q(0.396_337_78, 0.215_803_76), q(-0.105_561_346, -0.063_854_17), q(-0.089_484_18, -1.291_485_5));
        let f = |v: f32| (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0);
        Color {
            r: f(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
            g: f(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
            b: f(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
            a: 1.0,
        }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours; pale if the image is.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    let (mut colour, mut light) = (0f32, 0f32);
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let max = c.r.max(c.g).max(c.b);
        colour += max - c.r.min(c.g).min(c.b);
        light += max;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    let (l, k, h) = vivid(c).oklch();
    let pale = 1.0 - ((colour / light - 0.06) / 0.16).clamp(0.0, 1.0);
    Some(Color::from_oklch(l + (0.93 - l) * pale, k * (1.0 - 0.88 * pale), h))
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// What coloured glass takes: as light on light glass as on dark.
    pub glass: Color,
    /// The names of things pointed at: what they lie on, and the letters.
    pub label: (Color, Color),
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// What is behind is held back first, for letters to be read on it: see `panel`.
    pub held: bool,
    /// How much of clear liquid glass its tint covers, 0–1: it looks through more than any other.
    pub cover: f32,
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    /// Everything from one colour: that of a cover, of the wallpaper or of the user's choice.
    pub fn new(dark: bool, seed: Color, strength: f32) -> Self {
        let (_, chroma, h) = seed.oklch();
        let strength = strength.clamp(0.3, 1.0);
        let tone = |l: f32, c: f32| Color::from_oklch(l, chroma.min(c), h);
        // The less colour there is, the nearer to white.
        let accent = tone(0.765 + 0.155 * (1.0 - chroma / 0.05).max(0.0), 0.16);
        let label = (tone(0.93, 0.035), tone(0.26, 0.05));
        if dark {
            let (surface, low, high, ink) = (tone(0.283, 0.045), tone(0.245, 0.04), tone(0.335, 0.06), tone(0.9, 0.03));
            Self {
                dark,
                text: ink,
                dim: ink.alpha(0.72),
                faint: ink.alpha(0.5),
                card: high.alpha(0.6),
                track: ink.alpha(0.14),
                well: low.alpha(0.5),
                raised: tone(0.42, 0.07),
                glow: Color::WHITE.alpha(0.14),
                line: ink.alpha(0.18),
                accent,
                on_accent: tone(0.29, 0.06),
                glass: accent,
                label,
                tint: (surface.alpha(strength), surface.alpha(strength)),
                held: false,
                cover: 0.0,
                solid: surface,
                rim: Color::WHITE.alpha(0.3),
                good: rgb(0x4ade80),
                warn: rgb(0xfbbf24),
                bad: rgb(0xff8a80),
            }
        } else {
            // White glass needs more body than black, or a dark wallpaper makes it look dirty.
            let strength = 1.0 - (1.0 - strength) * 0.62;
            let (h, ..) = accent.hsl();
            let base = Color::from_hsl(h, 0.30, 0.97);
            let glass = accent;
            // Deeper, not dirtier: black mixed in would take the colour away.
            let (mut accent, mut l) = (accent, 0.92);
            while accent.contrast(Color::WHITE) < 4.5 {
                l -= 0.01;
                accent = tone(l, 0.16);
            }
            Self {
                dark,
                text: rgb(0x16161a),
                dim: Color::BLACK.alpha(0.62),
                faint: Color::BLACK.alpha(0.44),
                card: Color::WHITE.alpha(0.46),
                track: Color::BLACK.alpha(0.08),
                well: Color::BLACK.alpha(0.055),
                raised: Color::WHITE.alpha(0.88),
                glow: Color::BLACK.alpha(0.045),
                line: Color::BLACK.alpha(0.08),
                accent,
                on_accent: Color::WHITE,
                glass,
                label,
                tint: (base.alpha(strength), base.mix(Color::from_hsl(h, 0.35, 0.9), 0.6).alpha((strength + 0.06).min(1.0))),
                held: false,
                cover: 0.0,
                solid: Color::from_hsl(h, 0.16, 0.95),
                rim: Color::WHITE.alpha(0.7),
                good: rgb(0x16a34a),
                warn: rgb(0xb45309),
                bad: rgb(0xdc2626),
            }
        }
    }
    /// The same for panels and menus: they hold more to read than islands, so they let less through. What Windows blurs (`live`)
    /// has lost its contrast already, and a grey veil would make one plain colour of it: dark glass holds it back instead and
    /// needs hardly any veil, light glass gets no more of it. The colour of the veil stays the same, however much shows.
    pub fn panel(mut self, live: bool) -> Self {
        let least = if self.dark { 0.3 } else { 0.566 };
        let clearest = match (live, self.dark) {
            (true, true) => 0.05,
            (true, false) => least,
            _ => least + 0.15,
        };
        let more = self.tint.1.a - self.tint.0.a;
        let a = 1.0 - (1.0 - self.tint.0.a) * (1.0 - clearest) / (1.0 - least);
        self.tint = (self.tint.0.alpha(a), self.tint.1.alpha((a + more).min(1.0)));
        self.held = live && self.dark;
        self
    }
    /// Light glass that shows its colour: so do the cards on it, and what a stronger tint covers it with.
    pub fn coloured(self) -> Self {
        let (_, chroma, h) = self.glass.oklch();
        let tone = |l: f32, c: f32| Color::from_oklch(l, chroma.min(c), h);
        let cover = tone(0.88, 0.08);
        // Letters in the accent stand on glass of that same colour here.
        let (mut accent, mut l) = (self.accent, 0.6);
        while accent.contrast(self.glass) < 3.0 && l > 0.2 {
            l -= 0.01;
            accent = tone(l, 0.16);
        }
        Self { accent, card: tone(0.955, 0.035).alpha(0.4), tint: (cover.alpha(self.tint.0.a), cover.alpha(self.tint.1.a)), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert!(accent(&px).unwrap().hsl().1 > 0.4);
        // White with a little blue in it: nearly white, and so is what is made of it.
        let mut px = img(0xe8e6ea, 800);
        px.extend(img(0x8494b8, 200));
        let c = accent(&px).unwrap();
        assert!(c.luminance() > 0.7 && c.oklch().1 < 0.03, "{}", c.hex());
        assert!(Palette::new(true, c, 0.3).accent.luminance() > 0.6);
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn a_colour_gives_the_palette() {
        for c in [0x336699, 0xffcc00, 0x808080, 0xd76689, 0x000000, 0xffffff] {
            let (l, k, h) = rgb(c).oklch();
            assert_eq!(Color::from_oklch(l, k, h).hex(), rgb(c).hex());
        }
        // What browsers say about oklch(0.7 0.1 200deg).
        assert_eq!(Color::from_oklch(0.7, 0.1, 200f32.to_radians()).hex(), "#40b1b7");
        let p = Palette::new(true, rgb(0x808080), 0.3);
        assert!(p.accent.hsl().1 < 0.02 && p.label.0.contrast(p.label.1) > 9.0);
    }
    #[test]
    fn a_thinner_veil_only_shows_more() {
        for (dark, live) in [(true, true), (true, false), (false, true), (false, false)] {
            let of = |strength| Palette::new(dark, rgb(0x336699), strength).panel(live);
            let veils: Vec<Color> = [1.0, 0.825, 0.65, 0.475, 0.3].map(|s| of(s).tint.0).into();
            assert_eq!((veils[0].a, of(1.0).tint.1.a), (1.0, 1.0), "nothing shows through the strongest");
            let step = veils[0].a - veils[1].a;
            for w in veils.windows(2) {
                assert_eq!(w[0].alpha(1.0), w[1].alpha(1.0), "its colour stays");
                assert!(step > 0.05 && (w[0].a - w[1].a - step).abs() < 1e-4, "every step counts the same");
            }
            assert_eq!(of(0.3).held, dark && live);
            assert!(of(0.3).tint.0.a <= Palette::new(dark, rgb(0x336699), 0.3).panel(false).tint.0.a);
        }
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                assert!(p.text.contrast(p.solid) > 7.0);
                let q = p.coloured();
                assert!(dark || q.text.contrast(q.tint.0.alpha(1.0)) > 7.0 && q.text.contrast(q.card.alpha(1.0)) > 7.0);
                assert!(dark || q.accent.contrast(q.glass) >= 3.0 && q.on_accent.contrast(q.accent) > 4.5);
                assert!(p.accent.oklch().1 > 0.09, "hue {h} dark {dark}: a dull accent");
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
}

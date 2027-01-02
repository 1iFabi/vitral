//! The words in a picture, read by Windows itself. Nothing leaves this PC.
use crate::image::{scaled, Pixels};
use vitral_core::wheel::Seen;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Small letters are read far better enlarged, and below some 40 pixels nothing is read at all.
fn enlarged(w: u32, h: u32, most: u32) -> (u32, u32) {
    let (short, long) = (w.min(h).max(1) as f32, w.max(h).max(1) as f32);
    let k = (48.0 / short).clamp(2.0, 8.0).min(most as f32 / long);
    let to = |v: u32| ((v as f32 * k) as u32).clamp(1, most);
    (to(w), to(h))
}
/// One line under the other. Windows puts a space after every sign of Chinese and Japanese.
pub fn joined(lines: &[String], spaceless: bool) -> String {
    let line = |l: &String| {
        let c: Vec<char> = l.trim().chars().collect();
        let keep = |i: usize| !(spaceless && c[i] == ' ' && !(c[i - 1].is_ascii() && c[i + 1].is_ascii()));
        (0..c.len()).filter(|i| keep(*i)).map(|i| c[i]).collect::<String>()
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\r\n").trim().to_string()
}

/// Fails if Windows has no reading for the languages of the user. Needs COM, and takes a moment.
pub fn read(p: &Pixels) -> Result<String> {
    let (lines, spaceless) = lines(p)?;
    Ok(joined(&lines.into_iter().map(|l| l.0).collect::<Vec<_>>(), spaceless))
}
/// The lines with how high their middle is, in heights of a line; and whether the language knows no spaces.
pub fn lines(p: &Pixels) -> Result<(Vec<Seen>, bool)> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let (w, h) = enlarged(p.w, p.h, OcrEngine::MaxImageDimension()?);
    let big = scaled(p, w, h)?;
    let to = DataWriter::new()?;
    to.WriteBytes(&big.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&to.DetachBuffer()?, BitmapPixelFormat::Bgra8, big.w as i32, big.h as i32)?;
    let found = engine.RecognizeAsync(&b)?.join()?;
    let line = |l: windows::Media::Ocr::OcrLine| {
        let r: Vec<_> = l.Words().ok()?.into_iter().filter_map(|w| w.BoundingRect().ok()).collect();
        let n = r.len().max(1) as f32;
        let (y, h) = (r.iter().map(|r| r.Y + r.Height / 2.0).sum::<f32>() / n, r.iter().map(|r| r.Height).fold(1.0, f32::max));
        Some((l.Text().ok()?.to_string(), y, h))
    };
    let found: Vec<(String, f32, f32)> = found.Lines()?.into_iter().filter_map(line).collect();
    // The usual height, so that two lines can be compared.
    let mut all: Vec<f32> = found.iter().map(|l| l.2).collect();
    all.sort_by(f32::total_cmp);
    let usual = all.get(all.len() / 2).copied().unwrap_or(1.0);
    let lines = found.into_iter().map(|(t, y, _)| (t, y / usual)).collect();
    let tag = engine.RecognizerLanguage()?.LanguageTag()?.to_string();
    Ok((lines, ["zh", "ja"].iter().any(|t| tag.starts_with(t))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_are_enlarged_within_the_limit() {
        assert_eq!(enlarged(400, 100, 10_000), (800, 200));
        assert_eq!(enlarged(300, 12, 10_000), (1200, 48));
        let (w, h) = enlarged(8000, 1000, 10_000);
        assert!(w <= 10_000 && h > 1000);
        assert!(enlarged(20_000, 10, 10_000).0 <= 10_000);
    }
    #[test]
    fn lines_stay_lines() {
        let l = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(joined(&l(&["One two ", "three"]), false), "One two\r\nthree");
        assert_eq!(joined(&l(&["日 本 語 is fine"]), true), "日本語is fine");
        assert_eq!(joined(&[], false), "");
    }
}

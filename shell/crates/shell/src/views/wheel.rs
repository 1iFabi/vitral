//! The wheel for files that are being dragged: one disc of glass, and the accent slides to what the pointer is on.
use crate::ui::*;
use vitral_core::i18n::tr;
use vitral_core::rect;
use vitral_core::wheel::{Do, Mode};
use std::f32::consts::TAU;

pub const SIZE: f32 = 330.0;
/// The places are between these; the file itself is in the middle.
const INNER: f32 = 78.0;
const OUTER: f32 = 159.0;

pub fn name(d: Do) -> String {
    match d {
        Do::Convert(f) => return f.to_uppercase(),
        Do::Compress => tr("Compress"),
        Do::Clean => tr("Metadata"),
        Do::Level => tr("Even out"),
        Do::Join => tr("Join"),
        Do::Zip => "ZIP",
        Do::Unzip => tr("Extract"),
        Do::Share => tr("Share"),
        Do::Copy => tr("Copy"),
        Do::Move => tr("Move"),
        Do::Path => tr("Path"),
        Do::Terminal => tr("Terminal"),
        Do::Show => tr("Show"),
    }
    .into()
}
/// For a format, what it is good for rather than six times a picture.
fn glyph(d: Do) -> char {
    match d {
        Do::Convert(f) => match f {
            "jpg" => '\u{EB9F}',
            "png" => '\u{E81E}',
            "webp" | "webm" => '\u{E774}',
            "avif" => '\u{E790}',
            "tiff" => '\u{E749}',
            "bmp" | "xlsx" => '\u{E80A}',
            "mp3" => '\u{E8D6}',
            "m4a" => '\u{E8EA}',
            "wav" => '\u{E9D9}',
            "flac" => '\u{E7F6}',
            "ogg" => '\u{E7F5}',
            "opus" => '\u{E720}',
            "aiff" => '\u{E958}',
            "wma" => '\u{E96A}',
            "mp4" => '\u{E768}',
            "mov" => '\u{E714}',
            "mkv" => '\u{E7F0}',
            "avi" => '\u{E8B2}',
            "wmv" => '\u{E7F4}',
            "gif" => '\u{E8EE}',
            "pdf" => '\u{EA90}',
            "pptx" => '\u{E786}',
            "docx" => '\u{F000}',
            "rtf" => '\u{E8D2}',
            "html" => '\u{E943}',
            "md" => '\u{E8FD}',
            "csv" => '\u{E71D}',
            "txt" => '\u{E8E4}',
            _ => '\u{E8A5}',
        },
        Do::Compress => '\u{E73F}',
        Do::Clean => '\u{E8EC}',
        Do::Level => '\u{E767}',
        Do::Join => '\u{E81E}',
        Do::Zip => '\u{E7B8}',
        Do::Unzip => g::FOLDER,
        Do::Share => '\u{E72D}',
        Do::Copy => g::COPY,
        Do::Move => '\u{E8DE}',
        Do::Path => g::LINK,
        Do::Terminal => '\u{E756}',
        Do::Show => '\u{E838}',
    }
}

pub fn draw(ui: &mut Ui) {
    let Some(d) = &ui.st.disc else { return };
    let (c, n) = (SIZE / 2.0, d.offers.len());
    let (c, far, part) = ((c, c), if n < 5 { 112.0 } else { 121.5 }, TAU / n.max(1) as f32);
    for i in 0..n {
        ui.p.wedge(c, (INNER, OUTER), i as f32 * part, part, ui.c.card);
    }
    if d.hot.is_some() {
        ui.p.wedge(c, (INNER, OUTER), d.turn * part, part, ui.c.accent);
    }
    for (i, o) in d.offers.iter().enumerate() {
        let (s, k) = (i as f32 * part).sin_cos();
        let r = rect(c.0 + far * s - 37.0, c.1 - far * k - 23.0, 74.0, 46.0);
        let ink = if d.hot == Some(i) { ui.c.on_accent } else { ui.c.text };
        ui.p.icon(glyph(*o), rect(r.x, r.y, r.w, 26.0), 23.0, ink);
        ui.center(&name(*o), rect(r.x, r.y + 28.0, r.w, 17.0), 12.5, 650, ink);
        if !d.fetches(*o).is_empty() {
            ui.p.icon(g::DOWNLOAD, rect(r.cx() + 14.0, r.y - 3.0, 12.0, 12.0), 9.5, ink.alpha(ink.a * 0.75));
        }
    }
    let (head, more) = match d.hot.map(|i| d.offers[i]) {
        Some(o) => {
            let mb: usize = d.fetches(o).iter().map(|e| e.mb()).sum();
            (name(o), if mb > 0 { [tr("{} MB to fetch,").replace("{}", &mb.to_string()), tr("only once").into()] } else { Default::default() })
        }
        None if n == 0 => (tr("Nothing for this").into(), Default::default()),
        None => (
            match d.mode {
                Mode::Convert => tr("Convert to"),
                Mode::Tools => tr("Tools"),
                Mode::Actions => tr("Actions"),
            }
            .into(),
            Default::default(),
        ),
    };
    carried(ui, &d.files, (c.0, c.1 - 18.0));
    // With nothing around it the text has the whole disc.
    let wide = if n == 0 { 240.0 } else { 116.0 };
    let size = 14.5 * (wide / ui.p.shared().measure(&head, 14.5, 680, None).0.max(1.0)).min(1.0);
    ui.center(&head, rect(c.0 - wide / 2.0, c.1 + 18.0, wide, 20.0), size, 680, ui.c.text);
    for (i, s) in more.iter().enumerate() {
        ui.center(s, rect(c.0 - 50.0, c.1 + 38.0 + 13.0 * i as f32, 100.0, 13.0), 10.5, 500, ui.c.dim);
    }
}
/// What is being dragged, as Windows shows it, around a point; of several the first, and how many there are.
fn carried(ui: &Ui, files: &[String], at: (f32, f32)) {
    let Some(b) = files.first().and_then(|f| ui.st.icon(&format!("preview:{f}"))) else { return };
    let k = (92.0 / b.w as f32).min(64.0 / b.h as f32);
    let r = rect(at.0, at.1, 0.0, 0.0).center(b.w as f32 * k, b.h as f32 * k);
    for i in (1..files.len().min(3)).rev() {
        let by = 5.0 * i as f32;
        ui.p.fill(r.inset(by, 0.0).offset(0.0, -by), 7.0, ui.c.text.alpha(0.34 / i as f32));
    }
    ui.p.image(&b, r, 7.0, 1.0);
    if files.len() > 1 {
        let s = files.len().to_string();
        let w = (ui.p.measure(&s, 11.0, 700) + 12.0).max(20.0);
        let q = rect(r.right() - w / 2.0 - 2.0, r.bottom() - 13.0, w, 20.0);
        ui.p.fill(q, 10.0, ui.c.accent);
        ui.center(&s, q, 11.0, 700, ui.c.on_accent);
    }
}

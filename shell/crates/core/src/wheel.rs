//! The wheel for files that are being dragged: what it offers for them, and how each of it is done. Taken over from
//! Mandarine (github.com/1iFabi/Mandarine, MIT).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Shift.
    Convert,
    /// Ctrl.
    Tools,
    /// Alt.
    Actions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Into another format, by its ending.
    Convert(&'static str),
    Compress,
    /// Take out what a file says about its maker.
    Clean,
    /// Bring a sound to the usual loudness.
    Level,
    /// Several into one.
    Join,
    Zip,
    Unzip,
    Share,
    Copy,
    Move,
    Path,
    Terminal,
    Show,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Picture,
    Sound,
    Film,
    Gif,
    Words,
    Sheet,
    Pdf,
}

/// A program that is fetched the first time it is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    FFmpeg,
    WordCraft,
    GridCraft,
    PdfCraft,
}
impl Engine {
    pub const ALL: [Engine; 4] = [Engine::FFmpeg, Engine::WordCraft, Engine::GridCraft, Engine::PdfCraft];
    pub fn name(self) -> &'static str {
        ["FFmpeg", "WordCraft", "GridCraft", "PdfCraft"][self as usize]
    }
    /// What has to be downloaded for it.
    pub fn mb(self) -> usize {
        [36, 61, 11, 53][self as usize]
    }
}
/// Who does something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Windows,
    Word,
    Excel,
    Engine(Engine),
}
/// What of Microsoft Office is installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Office {
    pub word: bool,
    pub excel: bool,
}

/// The ending of a file in small letters; a folder has none.
pub fn ending(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(String::new(), |n| n.1.to_lowercase())
}
/// Some formats go by two endings.
fn plain(e: &str) -> &str {
    match e {
        "jpeg" => "jpg",
        "tif" => "tiff",
        "aif" => "aiff",
        "htm" => "html",
        "markdown" => "md",
        e => e,
    }
}
fn kind(e: &str) -> Option<Kind> {
    Some(match e {
        "jpg" | "jpeg" | "png" | "webp" | "heic" | "heif" | "tif" | "tiff" | "avif" | "bmp" => Kind::Picture,
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "aif" | "aiff" | "wma" => Kind::Sound,
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" => Kind::Film,
        "gif" => Kind::Gif,
        "docx" | "docm" | "doc" | "odt" | "rtf" | "html" | "htm" | "md" | "markdown" | "txt" => Kind::Words,
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" | "csv" | "tsv" => Kind::Sheet,
        "pdf" => Kind::Pdf,
        _ => return None,
    })
}
/// Something with files in it, or one that was only packed.
pub fn packed(e: &str) -> bool {
    matches!(e, "zip" | "rar" | "7z" | "tar") || squeezed(e)
}
/// These hold one file, which may be a `tar`.
pub fn squeezed(e: &str) -> bool {
    matches!(e, "gz" | "bz2" | "xz" | "tgz" | "tbz2" | "txz")
}
pub fn picture(e: &str) -> bool {
    matches!(kind(e), Some(Kind::Picture))
}
pub fn film(e: &str) -> bool {
    matches!(kind(e), Some(Kind::Film))
}
fn formats(e: &str) -> &'static [&'static str] {
    match kind(e) {
        Some(Kind::Picture) => &["jpg", "png", "webp", "avif", "tiff", "bmp", "pdf"],
        Some(Kind::Sound) => &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aiff", "wma"],
        Some(Kind::Film) => &["mp4", "mov", "mkv", "webm", "avi", "wmv", "gif", "mp3"],
        // It has no sound.
        Some(Kind::Gif) => &["mp4", "mov", "mkv", "webm", "avi", "wmv"],
        Some(Kind::Words) => &["pdf", "docx", "odt", "rtf", "html", "md", "txt"],
        Some(Kind::Sheet) => &["xlsx", "pdf", "csv", "html"],
        Some(Kind::Pdf) => &["docx", "pptx", "txt", "jpg", "png"],
        None => &[],
    }
}
fn tools(e: &str) -> &'static [Do] {
    match e {
        "jpg" | "jpeg" | "png" => &[Do::Compress, Do::Clean],
        "webp" => &[Do::Compress],
        "pdf" => &[Do::Compress, Do::Clean, Do::Join],
        e if packed(e) => &[Do::Unzip],
        e => match kind(e) {
            Some(Kind::Sound) => &[Do::Level, Do::Clean],
            Some(Kind::Film) => &[Do::Compress, Do::Clean],
            _ => &[],
        },
    }
}

/// What can be done with all of them at once. `ends`: of every file its ending, nothing for a folder.
pub fn offers(mode: Mode, ends: &[String]) -> Vec<Do> {
    let Some(first) = ends.first() else { return vec![] };
    match mode {
        Mode::Convert => {
            let fits = |f: &str| ends.iter().all(|e| plain(e) != f && formats(e).contains(&f));
            formats(first).iter().filter(|f| fits(f)).map(|f| Do::Convert(f)).collect()
        }
        Mode::Tools => tools(first).iter().filter(|t| ends.iter().all(|e| tools(e).contains(t))).copied().chain([Do::Zip]).collect(),
        Mode::Actions => vec![Do::Share, Do::Copy, Do::Move, Do::Path, Do::Terminal, Do::Show],
    }
}

/// Which place of the wheel a point is on, `n` of them clockwise with the first at the top. `None` in the middle.
pub fn place(dx: f32, dy: f32, n: usize) -> Option<usize> {
    use std::f32::consts::TAU;
    let far = dx.hypot(dy) > HOLE;
    (far && n > 0).then(|| (dx.atan2(-dy).rem_euclid(TAU) / (TAU / n as f32)).round() as usize % n)
}
/// From here on outwards something is chosen.
const HOLE: f32 = 70.0;

/// Who does this best with a file of that ending. Office shows its own files as nobody else does, and is used for what
/// has to look the same: a PDF, or its own formats.
pub fn by(what: Do, e: &str, office: Office) -> By {
    let plain_text = matches!(e, "html" | "htm" | "md" | "markdown" | "txt" | "csv" | "tsv");
    match what {
        Do::Convert(f) => match kind(e) {
            Some(Kind::Picture) if matches!(f, "jpg" | "png" | "tiff" | "bmp") => By::Windows,
            Some(Kind::Picture) if f == "pdf" => By::Engine(Engine::PdfCraft),
            Some(Kind::Pdf) if f == "txt" => By::Windows,
            Some(Kind::Pdf) => if office.word && f == "docx" { By::Word } else { By::Engine(Engine::PdfCraft) },
            Some(Kind::Words) if office.word && !plain_text && matches!(f, "pdf" | "docx" | "odt" | "rtf") => By::Word,
            Some(Kind::Words) => By::Engine(Engine::WordCraft),
            Some(Kind::Sheet) if office.excel && !plain_text && matches!(f, "pdf" | "xlsx") => By::Excel,
            Some(Kind::Sheet) => By::Engine(Engine::GridCraft),
            _ => By::Engine(Engine::FFmpeg),
        },
        Do::Compress | Do::Clean if matches!(e, "jpg" | "jpeg" | "png") => By::Windows,
        Do::Compress | Do::Clean if e == "pdf" => By::Engine(Engine::PdfCraft),
        Do::Join => By::Engine(Engine::PdfCraft),
        Do::Compress | Do::Clean | Do::Level => By::Engine(Engine::FFmpeg),
        _ => By::Windows,
    }
}

const H264: &str = "-c:v libx264 -crf 20 -preset medium -pix_fmt yuv420p -vf scale=trunc(iw/2)*2:trunc(ih/2)*2 -c:a aac -b:a 192k";

/// How FFmpeg is asked for it, between the file it reads and the one it writes, and the ending of that one.
pub fn ffmpeg(what: Do, e: &str) -> Option<(Vec<&'static str>, String)> {
    let (args, end): (&[&'static str], &str) = match what {
        Do::Convert(f) => (
            match f {
                "jpg" => &["-frames:v 1 -q:v 2"],
                "png" | "tiff" | "bmp" => &["-frames:v 1"],
                "webp" => &["-frames:v 1 -c:v libwebp -quality 85"],
                "avif" => &["-frames:v 1 -c:v libaom-av1 -still-picture 1 -crf 30"],
                "mp3" => &["-vn -c:a libmp3lame -q:a 2"],
                "m4a" => &["-vn -c:a aac -b:a 192k"],
                "wav" => &["-vn -c:a pcm_s16le"],
                "flac" => &["-vn -c:a flac"],
                "ogg" => &["-vn -c:a libvorbis -q:a 5"],
                "opus" => &["-vn -c:a libopus -b:a 128k"],
                "aiff" => &["-vn -c:a pcm_s16be"],
                "wma" => &["-vn -c:a wmav2 -b:a 192k"],
                "mp4" => &[H264, "-movflags +faststart"],
                "mov" | "mkv" => &[H264],
                // A GIF has colours that it does not take.
                "webm" => &["-c:v libvpx-vp9 -crf 32 -b:v 0 -pix_fmt yuv420p -c:a libopus -b:a 128k"],
                "avi" => &["-c:v mpeg4 -q:v 3 -vf scale=trunc(iw/2)*2:trunc(ih/2)*2 -c:a libmp3lame -q:a 2"],
                "wmv" => &["-c:v wmv2 -q:v 3 -vf scale=trunc(iw/2)*2:trunc(ih/2)*2 -c:a wmav2 -b:a 192k"],
                "gif" => &["-an -loop 0 -vf fps=15,scale='min(640,iw)':-2:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"],
                _ => return None,
            },
            f,
        ),
        // It turns the picture the right way up by itself.
        Do::Compress if kind(e) == Some(Kind::Picture) => (&["-frames:v 1 -vf scale='min(2048,iw)':'min(2048,ih)':force_original_aspect_ratio=decrease -q:v 5 -quality 75 -compression_level 9"], e),
        Do::Compress => (
            &["-c:v libx264 -crf 28 -preset medium -pix_fmt yuv420p -vf scale='min(1920,iw)':'min(1920,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2 -c:a aac -b:a 128k -movflags +faststart"],
            "mp4",
        ),
        Do::Clean => (&["-map 0 -map_metadata -1 -map_chapters -1 -c copy"], e),
        // It works at 192 kHz inside.
        // That one knows no quality, only how much it may take.
        Do::Level if e == "opus" => (&["-vn -af loudnorm=I=-16:TP=-1.5:LRA=11 -ar 48000 -b:a 160k"], e),
        Do::Level => (&["-vn -af loudnorm=I=-16:TP=-1.5:LRA=11 -ar 48000 -q:a 2"], e),
        _ => return None,
    };
    Some((args.iter().flat_map(|a| a.split(' ')).collect(), end.into()))
}

/// The first name next to the original that nobody has: `photo.png`, `photo (1).png`… Without an ending, a folder.
pub fn beside(path: &str, end: &str, taken: impl Fn(&str) -> bool) -> String {
    let cut = path.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (dir, name) = path.split_at(cut);
    let stem = name.rsplit_once('.').map_or(name, |n| n.0);
    let stem = if stem.is_empty() { name } else { stem };
    let end = if end.is_empty() { String::new() } else { format!(".{end}") };
    (0..).map(|i| if i == 0 { format!("{dir}{stem}{end}") } else { format!("{dir}{stem} ({i}){end}") }).find(|p| !taken(p)).unwrap_or_default()
}

/// A table with commas and points as the Excel of this user expects it: what is between two values, and before the
/// decimals, goes by the language of Windows.
pub fn csv(s: &str, between: char, point: char) -> String {
    let (mut out, mut it) = (String::with_capacity(s.len() + 3), s.chars().peekable());
    // Without it Excel takes the letters for others.
    if !s.is_ascii() {
        out.push('\u{FEFF}');
    }
    while it.peek().is_some() {
        let (mut v, mut inside, mut end) = (String::new(), false, None);
        while let Some(c) = it.next() {
            match c {
                '"' if inside && it.peek() == Some(&'"') => v.extend(it.next()),
                '"' => inside ^= true,
                ',' | '\n' if !inside => {
                    end = Some(c);
                    break;
                }
                // Of the end of a line.
                '\r' if !inside => {}
                c => v.push(c),
            }
        }
        if point == ',' && number(&v) {
            v = v.chars().map(|c| if c == '.' { ',' } else if c == ',' { '.' } else { c }).collect();
        }
        if v.contains([between, '"', '\n', '\r']) {
            v = format!("\"{}\"", v.replace('"', "\"\""));
        }
        out.push_str(&v);
        match end {
            Some(',') => out.push(between),
            Some(_) => out.push_str("\r\n"),
            None => {}
        }
    }
    out
}
/// `1234.5`, `-$ 1,234.50`, `12 %`: one point at most, and the commas before it.
fn number(v: &str) -> bool {
    let n: String = v.chars().filter(|c| !c.is_whitespace() && !"$€£¥%()+-".contains(*c)).collect();
    let (whole, part) = n.split_once('.').unwrap_or((&n, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or_default();
    !first.is_empty() && digits(first) && digits(part) && groups.all(|g| g.len() == 3 && digits(g))
}
/// Whether a table of text has codes like `007`, which become numbers in a spreadsheet.
pub fn has_codes(s: &str) -> bool {
    s.split([',', ';', '\t', '\n', '\r']).map(|v| v.trim_matches([' ', '"'])).any(|v| v.len() > 1 && v.starts_with('0') && v.bytes().all(|b| b.is_ascii_digit()))
}

/// A line somebody has read from a picture: its words, and how high on the page its middle is, in heights of a line.
pub type Seen = (String, f32);
/// The words as they are written in the PDF, which knows no lines, in the lines read from its picture. Nothing of the
/// text changes but the spaces.
pub fn in_lines(words: &str, read: &[Seen]) -> String {
    let a: Vec<&str> = words.split_whitespace().collect();
    let b: Vec<(&str, f32)> = read.iter().flat_map(|(l, y)| l.split_whitespace().map(|w| (w, *y))).collect();
    // shortcut: both by both, 32 MB for a page of 4,000 words; beyond that it stays one line.
    if a.len() * b.len() > 16_000_000 {
        return a.join(" ");
    }
    // The longest run of words both have in the same order.
    let wide = b.len() + 1;
    let mut best = vec![0u16; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i * wide + j] = if a[i] == b[j].0 { best[(i + 1) * wide + j + 1] + 1 } else { best[(i + 1) * wide + j].max(best[i * wide + j + 1]) };
        }
    }
    let (mut same, mut i, mut j) = (vec![], 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j].0 {
            same.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * wide + j] >= best[i * wide + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    // How high every word is. Of those that were misread as many are counted back from the next one that was not as its
    // line has before it.
    let mut high = vec![same.first().map_or(0.0, |s| b[s.1].1); a.len()];
    let (mut from, mut last) = (0, None);
    for &(i, j) in &same {
        let y = b[j].1;
        let before = b[last.map_or(0, |l| l + 1)..j].iter().rev().take_while(|w| w.1 == y).count();
        let old = last.map_or(y, |l: usize| b[l].1);
        // In a table the line may have been read in pieces, and then the word tells: the same one but for its accents.
        let here = |w: &&str| b.iter().enumerate().any(|(k, r)| (r.1 - y).abs() <= 0.5 && same.binary_search_by_key(&k, |s| s.1).is_err() && crate::groups::folded(r.0) == crate::groups::folded(w));
        let back = i.saturating_sub(before).max(from);
        let cut = if (y - old).abs() > 0.5 { a[from..back].iter().position(here).map_or(back, |k| from + k) } else { back };
        high[from..cut].fill(old);
        high[cut..=i].fill(y);
        (from, last) = (i + 1, Some(j));
    }
    high[from..].fill(last.map_or(0.0, |l| b[l].1));
    let mut out = String::with_capacity(words.len());
    for (i, w) in a.iter().enumerate() {
        if i > 0 {
            // The cells of a table are read one by one, but stand side by side.
            out.push_str(if (high[i] - high[i - 1]).abs() > 0.5 { "\r\n" } else { " " });
        }
        out.push_str(w);
    }
    out
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The same picture, byte for byte, without camera, place, dates and comments. `None` if it is no sound JPEG or PNG.
pub fn clean(b: &[u8]) -> Option<Vec<u8>> {
    if b.starts_with(PNG) {
        clean_png(b)
    } else if b.starts_with(&[0xFF, 0xD8]) {
        clean_jpeg(b)
    } else {
        None
    }
}
fn clean_png(b: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at) = (PNG.to_vec(), PNG.len());
    while at < b.len() {
        let n = u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize;
        let chunk = b.get(at..at.checked_add(n)?.checked_add(12)?)?;
        if !matches!(&chunk[4..8], b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
            out.extend_from_slice(chunk);
        }
        at += chunk.len();
        // What some programs put after the end is no picture.
        if &chunk[4..8] == b"IEND" {
            return Some(out);
        }
    }
    None
}
fn clean_jpeg(b: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut at, mut way, mut told) = (b[..2].to_vec(), 2, 1, false);
    loop {
        if *b.get(at)? != 0xFF {
            return None;
        }
        let m = *b.get(at + 1)?;
        if m == 0xFF {
            at += 1;
            continue;
        }
        // From here on it is the picture itself.
        let scan = m == 0xDA;
        let part = if scan { &b[at..] } else { b.get(at..at + 2 + u16::from_be_bytes([*b.get(at + 2)?, *b.get(at + 3)?]) as usize)? };
        if m == 0xE1 {
            way = part.get(4..).and_then(|p| p.strip_prefix(b"Exif\0\0")).and_then(orientation).unwrap_or(way);
        }
        // What stays of these: JFIF, the colours (E2) and how Adobe mixes them (EE).
        if !matches!(m, 0xE1 | 0xE3..=0xED | 0xEF | 0xFE) {
            // How the camera was held, or the photo would lie on its side. JFIF has to come first, and Exif may come after the
            // colours, so it is only known once the picture begins.
            if !told && !matches!(m, 0xE0..=0xEF) {
                told = true;
                if way != 1 {
                    out.extend_from_slice(b"\xFF\xE1\x00\x22Exif\0\0MM\x00\x2A\0\0\0\x08\x00\x01\x01\x12\x00\x03\0\0\0\x01\x00");
                    out.extend_from_slice(&[way as u8, 0, 0, 0, 0, 0, 0]);
                }
            }
            out.extend_from_slice(part);
        }
        if scan {
            return Some(out);
        }
        at += part.len().max(2);
    }
}
/// From the first list of a TIFF, 1 to 8.
fn orientation(t: &[u8]) -> Option<u16> {
    let small = t.first()? == &b'I';
    let n16 = |i: usize| -> Option<u16> {
        let b = [*t.get(i)?, *t.get(i + 1)?];
        Some(if small { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let (a, b) = (n16(4)? as usize, n16(6)? as usize);
    let at = if small { b << 16 | a } else { a << 16 | b };
    (0..n16(at)? as usize).map(|i| at + 2 + 12 * i).find(|e| n16(*e) == Some(0x0112)).and_then(|e| n16(e + 8)).filter(|w| (1..=8).contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ends(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }
    fn formats_for(s: &str) -> Vec<&'static str> {
        offers(Mode::Convert, &ends(s)).iter().map(|d| if let Do::Convert(f) = d { *f } else { panic!() }).collect()
    }
    #[test]
    fn only_what_fits_all_of_them() {
        assert_eq!(formats_for("jpeg"), ["png", "webp", "avif", "tiff", "bmp", "pdf"]);
        assert_eq!(formats_for("jpg png"), ["webp", "avif", "tiff", "bmp", "pdf"]);
        assert_eq!(formats_for("mp4 mov"), ["mkv", "webm", "avi", "wmv", "gif", "mp3"]);
        assert!(formats_for("jpg mp3").is_empty() && formats_for("exe").is_empty());
        assert_eq!(formats_for("htm"), ["pdf", "docx", "odt", "rtf", "md", "txt"]);
        assert_eq!(formats_for("docx xlsx"), ["pdf", "html"]);
        assert_eq!(formats_for("pdf"), ["docx", "pptx", "txt", "jpg", "png"]);
        assert_eq!(formats_for("docx pdf"), ["txt"]);
        assert_eq!(offers(Mode::Tools, &ends("pdf")), [Do::Compress, Do::Clean, Do::Join, Do::Zip]);
        // A folder has no ending.
        assert!(offers(Mode::Convert, &["jpg".into(), String::new()]).is_empty());
        assert_eq!(offers(Mode::Tools, &ends("png webp")), [Do::Compress, Do::Zip]);
        assert_eq!(offers(Mode::Tools, &[String::new()]), [Do::Zip]);
        for e in ["zip", "rar 7z", "tar gz"] {
            assert_eq!(offers(Mode::Tools, &ends(e)), [Do::Unzip, Do::Zip]);
        }
        assert_eq!(offers(Mode::Actions, &ends("x")).len(), 6);
        assert!(offers(Mode::Actions, &[]).is_empty());
    }
    #[test]
    fn everything_offered_can_be_done() {
        for e in "jpg jpeg png webp heic heif tif tiff avif bmp mp3 m4a aac wav flac ogg opus aif aiff wma mp4 m4v mov mkv webm avi wmv gif".split(' ') {
            for d in [Mode::Convert, Mode::Tools].into_iter().flat_map(|m| offers(m, &[e.into()])) {
                assert!(by(d, e, Office::default()) != By::Engine(Engine::FFmpeg) || ffmpeg(d, e).is_some_and(|f| !f.0.is_empty() && !f.1.is_empty()), "{d:?} of {e}");
            }
        }
    }
    #[test]
    fn office_does_what_has_to_look_the_same() {
        let (all, none) = (Office { word: true, excel: true }, Office::default());
        let to = |e, f, o| by(Do::Convert(f), e, o);
        assert_eq!([to("docx", "pdf", all), to("xls", "xlsx", all), to("pdf", "docx", all)], [By::Word, By::Excel, By::Word]);
        assert_eq!([to("docx", "pdf", none), to("xls", "xlsx", none), to("pdf", "docx", none)], [Engine::WordCraft, Engine::GridCraft, Engine::PdfCraft].map(By::Engine));
        // It would read these in its own way, and the rest it does no better.
        assert_eq!([to("md", "pdf", all), to("csv", "xlsx", all), to("docx", "txt", all), to("xlsx", "csv", all)], [Engine::WordCraft, Engine::GridCraft, Engine::WordCraft, Engine::GridCraft].map(By::Engine));
        assert_eq!([to("pdf", "txt", none), to("png", "jpg", none), by(Do::Zip, "docx", none)], [By::Windows; 3]);
        assert_eq!([to("pdf", "pptx", all), to("pdf", "jpg", all), to("heic", "pdf", all), by(Do::Compress, "pdf", all), by(Do::Join, "pdf", all)], [By::Engine(Engine::PdfCraft); 5]);
        assert_eq!([to("png", "webp", all), by(Do::Level, "mp3", all)], [By::Engine(Engine::FFmpeg); 2]);
    }
    #[test]
    fn tables_as_excel_reads_them_here() {
        let s = "a,b\n\"Ñ, x\",1234.5\n\"$ 2,469.00\",\"say \"\"hi\"\"\"\n17-03-2023,1.2.3\n,\"1\n2\"\n";
        assert_eq!(csv(s, ';', ','), "\u{FEFF}a;b\r\nÑ, x;1234,5\r\n$ 2.469,00;\"say \"\"hi\"\"\"\r\n17-03-2023;1.2.3\r\n;\"1\n2\"\r\n");
        assert_eq!(csv("a,\"1,234.5\"\n", ',', '.'), "a,\"1,234.5\"\r\n");
        assert_eq!((csv("", ';', ','), csv("x", ';', ',')), (String::new(), "x".into()));
        assert!(["5", "-1.5", "1,234", "12 %", "$ 1,234.50"].iter().all(|n| number(n)) && !["", "-", "1.2.3", "1,23", "a1", ".", "192.168.0.1"].iter().any(|n| number(n)));
        assert!(has_codes("x;007\r\n") && has_codes("\"01\",a") && !has_codes("0,0.5,10,a0,2007-01-02"));
    }
    #[test]
    fn exact_words_in_the_lines_that_were_read() {
        let seen = |l: &[(&str, f32)]| l.iter().map(|(s, y)| (s.to_string(), *y)).collect::<Vec<Seen>>();
        assert_eq!(in_lines("One two three four five", &seen(&[("One two", 1.0), ("three four five", 2.2)])), "One two\r\nthree four five");
        // The cells of a table, and a word at the beginning of a line that was misread.
        let table = seen(&[("Name", 1.0), ("Nunoa", 2.2), ("Value", 1.1), ("10 m", 2.3)]);
        assert_eq!(in_lines("Name Value Ñuñoa 10 m", &table), "Name Value\r\nÑuñoa 10 m");
        // Missing and in another order: no word is lost or changed.
        let words = "El niño comió ñoquis. Nombre Valor Ñuñoa 10 Maipú 25";
        let out = in_lines(words, &seen(&[("El nino comio", 1.0), ("ñoquis.", 2.2), ("Maipú", 5.0), ("Nombre", 3.4), ("Valor 10 25", 4.1)]));
        assert_eq!(out.split_whitespace().collect::<Vec<_>>().join(" "), words);
        assert!(out.starts_with("El niño comió\r\nñoquis.\r\nNombre"), "{out}");
        assert_eq!((in_lines("a b", &[]), in_lines("", &seen(&[("a b", 1.0)]))), ("a b".into(), String::new()));
    }
    #[test]
    fn places_go_round_from_the_top() {
        assert_eq!([(0.0, -90.0), (90.0, 0.0), (0.0, 90.0), (-90.0, 0.0), (-3.0, -90.0)].map(|(x, y)| place(x, y, 4)), [Some(0), Some(1), Some(2), Some(3), Some(0)]);
        assert_eq!((place(0.0, -60.0, 4), place(0.0, -90.0, 0)), (None, None));
    }
    #[test]
    fn nothing_is_written_over() {
        let there = [r"C:\a.b\photo.png", r"C:\a.b\photo (1).png"];
        let name = |p: &str, e: &str| beside(p, e, |p| there.contains(&p));
        assert_eq!(name(r"C:\a.b\photo.jpg", "png"), r"C:\a.b\photo (2).png");
        assert_eq!(name(r"C:\a.b\photo.jpg", "webp"), r"C:\a.b\photo.webp");
        assert_eq!(name(r"C:\a.b\folder", "zip"), r"C:\a.b\folder.zip");
        assert_eq!(name(r"C:\a.b\.env", "zip"), r"C:\a.b\.env.zip");
        assert_eq!(name(r"C:\a.b\x.zip", ""), r"C:\a.b\x");
        assert_eq!((ending(r"C:\a.b\folder"), ending("X.JPEG")), (String::new(), "jpeg".into()));
    }
    #[test]
    fn a_photo_keeps_only_its_picture_and_its_way_up() {
        let part = |m: u8, body: &[u8]| [&[0xFF, m], &(body.len() as u16 + 2).to_be_bytes()[..], body].concat();
        let exif = b"Exif\0\0II\x2A\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0SECRET";
        let (jfif, icc, frame, scan) = (part(0xE0, b"JFIF"), part(0xE2, b"ICC"), part(0xC0, b"frame"), b"\xFF\xDA\x00\x04xxpixels\xFF\xD9");
        let photo = [&[0xFF, 0xD8][..], &jfif, &icc, &part(0xE1, exif), &part(0xFE, b"SECRET"), &frame, scan].concat();
        let c = clean(&photo).unwrap();
        assert!(!c.windows(6).any(|w| w == b"SECRET") && c.ends_with(&[&frame[..], scan].concat()));
        assert!(c.starts_with(&[&[0xFF, 0xD8][..], &jfif, &icc, &[0xFF, 0xE1]].concat()));
        // What was written can be read, and cleaning once more changes nothing.
        let at = c.windows(6).position(|w| w == b"Exif\0\0").unwrap();
        assert_eq!(orientation(&c[at + 6..]), Some(6));
        assert_eq!(clean(&c).unwrap(), c);
        assert!((3..photo.len() - scan.len()).all(|n| clean(&photo[..n]).is_none()), "a broken one is left alone");

        let chunk = |t: &[u8], b: &[u8]| [&(b.len() as u32).to_be_bytes()[..], t, b, b"CRC!"].concat();
        let png = [PNG, &chunk(b"IHDR", b"head"), &chunk(b"tEXt", b"SECRET"), &chunk(b"IDAT", b"pixels"), &chunk(b"IEND", b"")].concat();
        assert_eq!(clean(&png).unwrap(), [PNG, &chunk(b"IHDR", b"head"), &chunk(b"IDAT", b"pixels"), &chunk(b"IEND", b"")].concat());
        assert!(clean(&png[..png.len() - 3]).is_none() && clean(b"GIF89a").is_none());
    }
}

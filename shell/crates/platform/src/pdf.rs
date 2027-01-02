//! The words of a PDF: as they are written in it, or read from the picture of a page that is only scanned. Windows does
//! both. What a stranger has made is read here, so it belongs in a process of its own.
use crate::ocr;
use crate::viewer;
use std::collections::HashMap;
use vitral_core::wheel::in_lines;
use windows::core::*;
use windows::Data::Pdf::PdfDocument;
use windows::Storage::StorageFile;
use windows::Win32::Foundation::ERROR_WRONG_PASSWORD;
use windows::Win32::Storage::IndexServer::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

/// Windows' own filter for the search, whatever else may be registered for PDF.
const FILTER: GUID = GUID::from_u128(0x6C337B26_3E38_4F98_813B_FBA18BAB64F5);

/// The text of each page that has any, by its number.
fn written(path: &str) -> Result<HashMap<u32, String>> {
    unsafe {
        let f: IFilter = CoCreateInstance(&FILTER, None, CLSCTX_INPROC_SERVER)?;
        let s = SHCreateStreamOnFileEx(&HSTRING::from(path), (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None)?;
        f.cast::<IPersistStream>()?.Load(&s)?;
        let mut flags = 0;
        HRESULT(f.Init((IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_SPACES.0 | IFILTER_INIT_APPLY_INDEX_ATTRIBUTES.0 | IFILTER_INIT_APPLY_OTHER_ATTRIBUTES.0) as u32, &[], &mut flags)).ok()?;
        let (mut out, mut first) = (HashMap::new(), None);
        loop {
            let mut c = STAT_CHUNK::default();
            if f.GetChunk(&mut c) != 0 {
                return Ok(out);
            }
            if c.flags.0 & CHUNK_TEXT.0 == 0 {
                continue;
            }
            // One piece for each page, numbered one after the other.
            let n = c.idChunk - *first.get_or_insert(c.idChunk);
            let to: &mut String = out.entry(n).or_default();
            loop {
                let (mut b, mut n) = ([0u16; 4096], 4096u32);
                if f.GetText(&mut n, PWSTR(b.as_mut_ptr())) < 0 {
                    break;
                }
                to.push_str(&String::from_utf16_lossy(&b[..(n as usize).min(b.len())]).replace('\0', ""));
            }
        }
    }
}

/// Measured with AES of 256 bits, which Windows.Data.Pdf does not read.
const SEALED: HRESULT = HRESULT(0x80048040u32 as i32);

#[derive(Debug, PartialEq)]
pub enum Trouble {
    Password,
    /// Kept in a way that Windows does not know: of the newest kind, with a password or only with things forbidden.
    Sealed,
    Damaged,
    /// There is nothing to read on any page.
    Nothing,
    /// Windows cannot read in the languages of the user.
    Unable,
}
/// A PDF is opened, and nobody has to be asked for a password.
pub fn open(path: &str) -> std::result::Result<PdfDocument, Trouble> {
    let d = StorageFile::GetFileFromPathAsync(&HSTRING::from(path)).and_then(|f| f.join()).and_then(|f| PdfDocument::LoadFromFileAsync(&f)).and_then(|d| d.join());
    d.map_err(|e| match e.code() {
        c if c == ERROR_WRONG_PASSWORD.to_hresult() => Trouble::Password,
        SEALED => Trouble::Sealed,
        _ => Trouble::Damaged,
    })
}
/// Whether it is more than pictures of pages.
pub fn has_words(path: &str) -> std::result::Result<bool, Trouble> {
    open(path)?;
    Ok(written(path).is_ok_and(|w| w.values().any(|t| !t.trim().is_empty())))
}
/// Needs COM. Takes a moment for every page.
pub fn words(path: &str) -> std::result::Result<String, Trouble> {
    let d = open(path)?;
    let written = written(path).unwrap_or_default();
    let (mut out, mut unable) = (String::new(), false);
    for n in 0..d.PageCount().map_err(|_| Trouble::Damaged)? {
        // Some 200 dots to an inch of a usual page.
        let read = viewer::page(&d, n, (2200, 2200)).and_then(|p| ocr::lines(&p));
        let text = match (written.get(&n).filter(|t| !t.trim().is_empty()), read) {
            (Some(w), r) => in_lines(w, &r.unwrap_or_default().0),
            (None, Ok((l, spaceless))) => ocr::joined(&l.into_iter().map(|l| l.0).collect::<Vec<_>>(), spaceless),
            (None, Err(_)) => {
                unable = true;
                continue;
            }
        };
        if !out.is_empty() && !text.is_empty() {
            out.push_str("\r\n\r\n");
        }
        out.push_str(&text);
    }
    match out.is_empty() {
        false => Ok(out),
        true if unable => Err(Trouble::Unable),
        true => Err(Trouble::Nothing),
    }
}

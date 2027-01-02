//! Archives of every kind, read by the library that came with Windows for its own `tar`: RAR, 7z, tar and what is packed
//! with gzip and the like. `tar` itself skips names it cannot write in the letters of this PC; the library does not.
use std::ffi::{c_char, c_int, c_void, CStr, OsString};
use std::fs::{self, File, FileTimes};
use std::io::Write;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::System::LibraryLoader::*;

#[derive(Debug)]
pub enum Trouble {
    Password,
    /// Or a part of it is missing.
    Damaged,
    /// What Windows said, in the language of the user.
    Said(String),
}
impl From<std::io::Error> for Trouble {
    fn from(e: std::io::Error) -> Self {
        Trouble::Said(e.to_string())
    }
}

type P = *mut c_void;
macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $out:ty)?;)+) => {
        struct Library { $($name: unsafe extern "C" fn($($arg),*) $(-> $out)?),+ }
        impl Library {
            fn load() -> Result<Library> {
                unsafe {
                    // Only from the folder of Windows, and it stays for the next time.
                    let m = LoadLibraryExW(w!("archiveint.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
                    Ok(Library { $($name: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($arg),*) $(-> $out)?>(
                        GetProcAddress(m, PCSTR(concat!(stringify!($name), "\0").as_ptr())).ok_or_else(Error::from_thread)?)),+ })
                }
            }
        }
    };
}
library! {
    archive_read_new: fn() -> P;
    archive_read_free: fn(P) -> c_int;
    archive_read_support_filter_all: fn(P) -> c_int;
    archive_read_support_format_zip: fn(P) -> c_int;
    archive_read_support_format_7zip: fn(P) -> c_int;
    archive_read_support_format_rar: fn(P) -> c_int;
    archive_read_support_format_rar5: fn(P) -> c_int;
    archive_read_support_format_tar: fn(P) -> c_int;
    archive_read_support_format_raw: fn(P) -> c_int;
    archive_read_open_filenames_w: fn(P, *const *const u16, usize) -> c_int;
    archive_read_next_header: fn(P, *mut P) -> c_int;
    archive_read_data: fn(P, *mut c_void, usize) -> isize;
    archive_read_has_encrypted_entries: fn(P) -> c_int;
    archive_format: fn(P) -> c_int;
    archive_filter_code: fn(P, c_int) -> c_int;
    archive_error_string: fn(P) -> *const c_char;
    archive_entry_pathname_w: fn(P) -> *const u16;
    archive_entry_pathname: fn(P) -> *const c_char;
    archive_entry_hardlink_w: fn(P) -> *const u16;
    archive_entry_hardlink: fn(P) -> *const c_char;
    archive_entry_filetype: fn(P) -> u32;
    archive_entry_is_data_encrypted: fn(P) -> c_int;
    archive_entry_mtime: fn(P) -> i64;
}
const END: c_int = 1;
/// Worse than this is an error, and the rest cannot be trusted.
const WARN: c_int = -20;
/// A single file that was only packed.
const RAW: c_int = 0x90000;

/// Everything in it into `to`, a folder that is there already. `single`: the name of what is in it if it is one packed
/// file, which has none of its own. Gives back how many links were left out. After an error `to` holds a part of it.
pub fn extract(path: &str, to: &Path, single: Option<&str>) -> std::result::Result<usize, Trouble> {
    let l = Library::load().map_err(|e| Trouble::Said(e.message()))?;
    unsafe {
        let a = (l.archive_read_new)();
        let done = all(&l, a, path, to, single);
        (l.archive_read_free)(a);
        done
    }
}
unsafe fn all(l: &Library, a: P, path: &str, to: &Path, single: Option<&str>) -> std::result::Result<usize, Trouble> {
    // `open`: it knows what kind it is. Asked about passwords before that, the library brings the whole program down.
    let why = |open: bool| {
        let said = (l.archive_error_string)(a);
        let said = if said.is_null() { String::new() } else { CStr::from_ptr(said).to_string_lossy().to_lowercase() };
        if said.contains("encrypt") || said.contains("passphrase") || open && (l.archive_read_has_encrypted_entries)(a) > 0 { Trouble::Password } else { Trouble::Damaged }
    };
    (l.archive_read_support_filter_all)(a);
    // Not all that it knows: with those of plain text almost anything would be an archive.
    (l.archive_read_support_format_zip)(a);
    (l.archive_read_support_format_7zip)(a);
    (l.archive_read_support_format_rar)(a);
    (l.archive_read_support_format_rar5)(a);
    (l.archive_read_support_format_tar)(a);
    if single.is_some() {
        (l.archive_read_support_format_raw)(a);
    }
    // Somebody else may have it open, or it is gone: Windows says that better.
    drop(File::open(path)?);
    let parts = parts(path);
    if !parts.iter().any(|p| p.eq_ignore_ascii_case(path)) {
        return Err(Trouble::Damaged);
    }
    let parts: Vec<Vec<u16>> = parts.iter().map(|p| Path::new(p).as_os_str().encode_wide().chain([0]).collect()).collect();
    let names: Vec<*const u16> = parts.iter().map(|p| p.as_ptr()).chain([std::ptr::null()]).collect();
    if (l.archive_read_open_filenames_w)(a, names.as_ptr(), 1 << 16) < WARN {
        return Err(why(false));
    }
    let (mut links, mut some, mut block) = (0, false, vec![0u8; 1 << 18]);
    loop {
        let mut e = std::ptr::null_mut();
        match (l.archive_read_next_header)(a, &mut e) {
            END if some => return Ok(links),
            END => return Err(why(true)),
            r if r < WARN => return Err(why(true)),
            _ => some = true,
        }
        // The `tar` of Linux does not say that its names are UTF-8, and the library takes them for letters of this PC.
        let called = |p: *const c_char, w: *const u16| {
            let plain = (!p.is_null()).then(|| CStr::from_ptr(p));
            let utf8 = plain.and_then(|p| p.to_str().ok()).filter(|s| !s.is_ascii()).map(str::to_string);
            let wide = || (!w.is_null()).then(|| OsString::from_wide(PCWSTR(w).as_wide()).to_string_lossy().into_owned());
            utf8.or_else(wide).or_else(|| Some(plain?.to_string_lossy().into_owned()))
        };
        let name = match single {
            Some(s) if (l.archive_format)(a) & 0xff0000 == RAW => {
                // Not even packed: anything at all would do.
                if (l.archive_filter_code)(a, 0) == 0 {
                    return Err(Trouble::Damaged);
                }
                s.to_string()
            }
            _ => called((l.archive_entry_pathname)(e), (l.archive_entry_pathname_w)(e)).ok_or(Trouble::Damaged)?,
        };
        let Some(at) = inside(to, &name) else { return Err(Trouble::Damaged) };
        // The root of the archive itself.
        if at == to {
            continue;
        }
        let kind = (l.archive_entry_filetype)(e) & 0o170000;
        if kind == 0o040000 {
            fs::create_dir_all(&at)?;
            continue;
        }
        let same = called((l.archive_entry_hardlink)(e), (l.archive_entry_hardlink_w)(e));
        if kind != 0o100000 && same.is_none() {
            links += 1;
            continue;
        }
        if let Some(p) = at.parent() {
            fs::create_dir_all(p)?;
        }
        if let Some(s) = same {
            fs::copy(inside(to, &s).ok_or(Trouble::Damaged)?, &at)?;
            continue;
        }
        if (l.archive_entry_is_data_encrypted)(e) > 0 {
            return Err(Trouble::Password);
        }
        let mut f = File::create(&at)?;
        loop {
            match (l.archive_read_data)(a, block.as_mut_ptr().cast(), block.len()) {
                0 => break,
                n if n < 0 => return Err(why(true)),
                n => f.write_all(&block[..n as usize])?,
            }
        }
        let when = (l.archive_entry_mtime)(e);
        if when > 0 {
            let _ = f.set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(when as u64)));
        }
    }
}
/// Of `a.part2.rar`: `a`, and how the number is written.
pub fn volume(path: &str) -> Option<(&str, &str)> {
    let (rest, n) = path.get(..path.len().checked_sub(4)?).filter(|_| path.to_lowercase().ends_with(".rar"))?.rsplit_once('.')?;
    let n = n.get(4..).filter(|d| n.to_lowercase().starts_with("part") && !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))?;
    Some((rest, n))
}
/// The files that make up the archive, from the first on, whichever of them it is.
fn parts(path: &str) -> Vec<String> {
    let Some((rest, n)) = volume(path) else { return vec![path.into()] };
    let word = &path[rest.len()..rest.len() + 5];
    (1..).map(|i| format!("{rest}{word}{i:0w$}{}", &path[path.len() - 4..], w = n.len())).take_while(|p| Path::new(p).exists()).collect()
}
/// Where something called so belongs, never outside of `to`. What Windows does not allow in a name becomes `_`.
fn inside(to: &Path, name: &str) -> Option<PathBuf> {
    let mut at = to.to_path_buf();
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        // Windows leaves these out at the end, and `.. ` would be `..`.
        let part = part.trim_end_matches(['.', ' ']);
        if part.is_empty() {
            return None;
        }
        let mut part: String = part.chars().map(|c| if c < ' ' || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
        let stem = part.split('.').next().unwrap_or_default().trim_end().to_uppercase();
        let port = stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
        if port || matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL") {
            part.insert(0, '_');
        }
        at.push(part);
    }
    Some(at)
}

/// What came from the internet says so, and what was in it has to say so too, or Windows would trust it.
pub fn mark(from: &str, to: &Path) {
    if let Ok(zone) = fs::read(format!("{from}:Zone.Identifier")) {
        mark_all(&zone, to);
    }
}
fn mark_all(zone: &[u8], dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => mark_all(zone, &e.path()),
            Ok(t) if t.is_file() => {
                let mut stream = e.path().into_os_string();
                stream.push(":Zone.Identifier");
                let _ = fs::write(stream, zone);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_leaves_its_folder() {
        let to = Path::new(r"C:\x");
        let at = |n| inside(to, n).map(|p| p.display().to_string());
        assert_eq!(at("a/b.txt").unwrap(), r"C:\x\a\b.txt");
        assert_eq!(at(r"./a\ñ 日.txt").unwrap(), r"C:\x\a\ñ 日.txt");
        assert_eq!(at("/Windows/x").unwrap(), r"C:\x\Windows\x");
        assert_eq!(at(r"D:\x:y").unwrap(), r"C:\x\D_\x_y");
        assert_eq!(at("a. /nul.txt").unwrap(), r"C:\x\a\_nul.txt");
        assert_eq!(at("./").unwrap(), r"C:\x");
        for n in ["../a", r"a\..\..\b", "a/.. /b", "..."] {
            assert_eq!(at(n), None, "{n}");
        }
    }
    #[test]
    fn one_part_finds_the_others() {
        assert_eq!(volume(r"C:\a.b.part02.RAR"), Some((r"C:\a.b", "02")));
        for p in ["a.rar", "part1.rar", "a.part.rar", "a.partx.rar", "a.part1.zip", "ñ"] {
            assert_eq!(volume(p), None, "{p}");
        }
        let d = std::env::temp_dir().join(format!("vitral-parts-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = |n: u32| d.join(format!("x.part{n:02}.rar")).to_str().unwrap().to_string();
        for n in [1, 2, 4] {
            fs::write(p(n), "").unwrap();
        }
        assert_eq!(parts(&p(2)), [p(1), p(2)]);
        let _ = fs::remove_dir_all(d);
    }
    #[test]
    fn what_tar_of_windows_packs_comes_out_again() {
        let d = std::env::temp_dir().join(format!("vitral-archive-{}", std::process::id()));
        fs::create_dir_all(d.join("in/año")).unwrap();
        fs::write(d.join("in/año/ñandú.txt"), "hola").unwrap();
        fs::write(d.join("in/b.bin"), vec![7u8; 700_000]).unwrap();
        for e in ["7z", "tar", "tar.gz", "tar.xz"] {
            let pack = d.join(format!("x.{e}"));
            let ok = std::process::Command::new(r"C:\Windows\System32\tar.exe").args(["-a", "-cf"]).arg(&pack).arg("-C").arg(d.join("in")).arg(".").status().unwrap();
            assert!(ok.success(), "{e}");
            fs::write(format!("{}:Zone.Identifier", pack.display()), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
            let to = d.join(format!("out-{e}"));
            fs::create_dir(&to).unwrap();
            assert_eq!(extract(pack.to_str().unwrap(), &to, None).unwrap(), 0);
            assert_eq!(fs::read_to_string(to.join("año/ñandú.txt")).unwrap(), "hola", "{e}");
            assert_eq!(fs::metadata(to.join("b.bin")).unwrap().len(), 700_000);
            mark(pack.to_str().unwrap(), &to);
            assert!(fs::read_to_string(format!("{}:Zone.Identifier", to.join("año/ñandú.txt").display())).unwrap().contains("ZoneId=3"));
        }
        // Cut short, and something else altogether.
        let whole = fs::read(d.join("x.7z")).unwrap();
        fs::write(d.join("half.7z"), &whole[..whole.len() / 2]).unwrap();
        fs::write(d.join("no.rar"), "nothing").unwrap();
        fs::write(d.join("no.part2.rar"), "nothing").unwrap();
        fs::write(d.join("text.7z"), "some words\n").unwrap();
        for n in ["half.7z", "no.rar", "no.part2.rar", "text.7z"] {
            assert!(matches!(extract(d.join(n).to_str().unwrap(), &d.join("out-tar"), None), Err(Trouble::Damaged)), "{n}");
        }
        let _ = fs::remove_dir_all(d);
    }
}

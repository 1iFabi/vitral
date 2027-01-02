//! Updating. The new version is fetched, checked and tried before anything is replaced. The old file
//! stays next to it, and that old program watches over the first seconds of the new one: if it does not
//! start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{guard, win};
use vitral_core::i18n::tr;
use vitral_core::release::{self, Memory, Release, LARGEST, REPO};
use vitral_core::store;
use vitral_platform::util::{sha256, thread};
use vitral_platform::web;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

/// What came of looking for a new version.
pub enum Answer {
    Newest(Release),
    /// There is no release, or none this program could use.
    Nothing,
    /// Why not, in words for the user.
    Silence(&'static str),
}

/// What is remembered between two runs.
pub fn memory_file() -> PathBuf {
    crate::app::file("update.json")
}
fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// The files next to the program that updating needs: the one to come and the one before.
fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}
fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}
/// Once nobody needs them any more.
pub fn clean() {
    for f in [new(&exe()), old(&exe())] {
        let _ = std::fs::remove_file(f);
    }
}

/// GitHub shows a private repository only to those who have signed in, and `gh` has, if it is there.
/// Smooth itself never sees a password or a token.
fn gh(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("gh").arg("api").args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// GitHub counts the questions of a whole connection, 60 in an hour, and those of others on it too.
fn busy(said: &str) -> bool {
    matches!(said, "HTTP 403" | "HTTP 429")
}
fn why(said: &str) -> &'static str {
    if busy(said) {
        tr("GitHub asks to wait: too many questions came from your connection. Try again in an hour")
    } else if said.starts_with("HTTP") {
        tr("GitHub has a problem right now. Try again later")
    } else {
        tr("GitHub could not be reached. Look at your internet, or whether an antivirus or a VPN is in the way")
    }
}

pub fn look(link: &Link) {
    let link = link.clone();
    thread("update", move || {
        let path = format!("repos/{REPO}/releases/latest");
        let ask = || web::get(&format!("https://api.github.com/{path}"));
        let first = match ask() {
            // A short cut is over by then.
            Err(e) if !web::missing(&e) && !busy(&e.message()) => {
                std::thread::sleep(Duration::from_secs(3));
                ask()
            }
            r => r,
        };
        let text = match first {
            Err(e) if web::missing(&e) => Ok(gh(&[&path]).map(|b| String::from_utf8_lossy(&b).into_owned())),
            r => r.map(Some),
        };
        link.send(Msg::Release(match text {
            Ok(t) => t.and_then(|t| release::read(&t)).map_or(Answer::Nothing, Answer::Newest),
            Err(e) => Answer::Silence(why(&e.message())),
        }));
    });
}

/// Fetch it and put it in place. When that has worked, this program only has to end.
pub fn fetch(link: &Link, r: Release, trial: bool) {
    let link = link.clone();
    thread("update", move || {
        let done = bytes(&link, &r).and_then(|b| replace(&exe(), &b, &r, trial));
        link.send(Msg::Updated(done));
    });
}
fn bytes(link: &Link, r: &Release) -> Result<Vec<u8>, String> {
    let mut told = 0;
    let part = |n: usize| {
        let p = (n as u64 * 100 / r.size.max(1)).min(100);
        if p >= told + 2 {
            told = p;
            link.send(Msg::Fetched(p as f32 / 100.0));
        }
    };
    let b = match web::fetch(&r.url, LARGEST as usize, part) {
        Err(e) if web::missing(&e) => {
            let path = r.api.strip_prefix("https://api.github.com/").unwrap_or(&r.api);
            gh(&["-H", "Accept: application/octet-stream", path]).ok_or(e.message())?
        }
        b => b.map_err(|e| e.message())?,
    };
    if b.len() as u64 != r.size || sha256(&b) != r.sum {
        return Err(tr("What arrived is not what was published").into());
    }
    Ok(b)
}

fn replace(exe: &Path, bytes: &[u8], r: &Release, trial: bool) -> Result<(), String> {
    let (new, old) = (new(exe), old(exe));
    let write = || {
        use std::io::Write;
        let mut f = std::fs::File::create(&new)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    // A folder that belongs to administrators, for example.
    write().map_err(|e| format!("{} {e}", tr("Vitral cannot change its own file:")))?;
    if says(&new).as_deref() != Some(&format!("{} {}", vitral_core::APP, r.version)) {
        let _ = std::fs::remove_file(&new);
        return Err(tr("The new version does not start on this computer").into());
    }
    make_room(&old, Duration::from_secs(30));
    // Windows lets a program that is running be renamed, but not overwritten.
    let swapped = std::fs::rename(exe, &old).and_then(|_| std::fs::rename(&new, exe).inspect_err(|_| drop(std::fs::rename(&old, exe))));
    swapped.map_err(|e| format!("{} {e}", tr("Vitral cannot change its own file:")))?;
    let mut c = Command::new(&old);
    c.args(["--handover", &std::process::id().to_string(), &r.version.to_string()]).args(trial.then_some("--try"));
    c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
        let _ = std::fs::rename(exe, &new);
        let _ = std::fs::rename(&old, exe);
        e.to_string()
    })
}
/// The one before takes its place again, also where whoever looks for viruses has taken the new one away.
fn back(exe: &Path, old: &Path) -> std::io::Result<()> {
    std::fs::rename(exe, new(exe)).or_else(|e| if exe.exists() { Err(e) } else { Ok(()) })?;
    std::fs::rename(old, exe)
}
/// Right after an update the program before it still watches over this one, and Windows keeps the file of whatever is running.
fn make_room(old: &Path, time: Duration) {
    let since = Instant::now();
    while std::fs::remove_file(old).is_err() && old.exists() && since.elapsed() < time {
        std::thread::sleep(Duration::from_millis(200));
    }
}
/// What a program answers to `--version`, if it does so within a moment.
fn says(exe: &Path) -> Option<String> {
    let mut p = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    // Whoever looks for viruses wants to see a new program first, and may take a while.
    let end = wait(&mut p, Duration::from_secs(20));
    if end.is_none() {
        let _ = p.kill();
    }
    let out = p.wait_with_output().ok()?;
    end.filter(|ok| *ok).map(|_| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// `Some(true)`: it has ended well. `None`: it is still running after that time.
fn wait(p: &mut Child, time: Duration) -> Option<bool> {
    let since = Instant::now();
    loop {
        if let Ok(Some(s)) = p.try_wait() {
            return Some(s.success());
        }
        if since.elapsed() > time {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The old program, started under its new name: wait for the running copy to end, start the new one,
/// and take its place again if it ends badly or never gets anywhere.
pub fn hand_over(pid: u32, version: &str, args: &[String]) {
    if !guard::ended(pid, Duration::from_secs(20)) {
        vitral_platform::wins::end(pid);
    }
    let me = exe();
    // smooth.old.exe → smooth.exe
    let exe = me.with_extension("").with_extension("exe");
    if exe == me {
        return;
    }
    let start = || Command::new(&exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    let ok = start().is_ok_and(|mut p| match wait(&mut p, Duration::from_secs(20)) {
        // Somebody may have closed it already.
        Some(ok) => ok,
        None if win::there() => true,
        None => {
            let _ = p.kill();
            false
        }
    });
    if ok {
        return;
    }
    // Its guard may still be busy with the taskbar, so the file can be renamed but not deleted.
    let _ = std::fs::remove_file(new(&exe));
    if back(&exe, &me).is_ok() {
        let mut m: Memory = store::load(&memory_file());
        m.failed = version.into();
        let _ = store::save(&memory_file(), &m);
    }
    let _ = start();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_what_is_wrong() {
        assert!(why("HTTP 403").contains("wait") && why("HTTP 429").contains("wait"));
        assert!(why("HTTP 503").contains("has a problem"));
        // For real, from a place that is not there.
        let e = web::get("https://nobody.invalid/").unwrap_err();
        assert!(why(&e.message()).contains("could not be reached"), "{e:?}");
    }
    #[test]
    fn names_of_the_files() {
        let exe = Path::new(r"C:\Some.folder\vitral-shell.exe");
        assert_eq!(new(exe), Path::new(r"C:\Some.folder\vitral-shell.new.exe"));
        assert_eq!(old(exe).with_extension("").with_extension("exe"), exe);
    }
    /// Two updates in a row: the second one waits for the watch of the first to end.
    #[test]
    fn waits_for_a_file_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        let old = std::env::temp_dir().join(format!("smooth-room-{}.exe", std::process::id()));
        std::fs::write(&old, "the one before").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&old).unwrap();
        make_room(&old, Duration::from_millis(100));
        assert!(old.exists());
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        make_room(&old, Duration::from_secs(20));
        assert!(!old.exists());
        t.join().unwrap();
    }
    #[test]
    fn the_one_before_comes_back_even_if_the_new_one_is_gone() {
        let dir = std::env::temp_dir().join(format!("vitral-back-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("vitral-shell.exe");
        for there in [true, false] {
            std::fs::write(old(&exe), "the one before").unwrap();
            let _ = std::fs::remove_file(&exe);
            if there {
                std::fs::write(&exe, "the new one").unwrap();
            }
            back(&exe, &old(&exe)).unwrap();
            assert_eq!(std::fs::read_to_string(&exe).unwrap(), "the one before");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// Something that is not the program must leave the running one alone.
    #[test]
    fn a_wrong_file_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("smooth-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("vitral-shell.exe");
        std::fs::write(&exe, "the old one").unwrap();
        let r = Release { version: release::Version(9, 9, 9), notes: vec![], url: String::new(), api: String::new(), size: 0, sum: String::new(), page: String::new() };
        assert!(replace(&exe, b"not a program", &r, false).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "the old one");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

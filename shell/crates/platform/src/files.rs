//! Finding files by name. The names are kept in memory: read once from the disks, then kept up to date by what
//! Windows says about new, renamed and deleted files. Needs no administrator and writes nothing.
use vitral_core::search::fold;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Signing in is busy enough without reading the disk.
const WAIT: Duration = Duration::from_secs(4);
/// How often news from the disk is looked at.
const PAUSE: Duration = Duration::from_secs(2);
/// Reading everything again, after more happened than Windows could tell, is not done more often than this.
const AGAIN: Duration = Duration::from_secs(600);

struct Live {
    index: RwLock<Index>,
    on: AtomicBool,
    /// The disks have been read; until then their news has to wait.
    ready: AtomicBool,
    /// Something was missed.
    stale: AtomicBool,
    read_at: Mutex<Instant>,
}
static LIVE: Mutex<Option<Arc<Live>>> = Mutex::new(None);

/// Know the files from now on, or forget them.
pub fn keep(on: bool) {
    let mut l = LIVE.lock().unwrap();
    if on == l.is_some() {
        return;
    }
    if let Some(l) = l.take() {
        l.on.store(false, Relaxed);
        *l.index.write().unwrap() = Index::default();
    }
    if on {
        let live = Arc::new(Live { index: Default::default(), on: true.into(), ready: false.into(), stale: false.into(), read_at: Instant::now().into() });
        // Listening begins before reading, so that nothing falls in between.
        for disk in crate::stats::fixed().into_iter().filter(|d| !crate::stats::usb(*d)) {
            let live = live.clone();
            crate::util::thread("news", move || watch(&live, disk));
        }
        let other = live.clone();
        crate::util::thread("index", move || {
            std::thread::sleep(WAIT);
            read(&other);
        });
        *l = Some(live);
    }
}
/// Whether the disks have been read.
pub fn ready() -> bool {
    LIVE.lock().unwrap().as_ref().is_some_and(|l| l.ready.load(Relaxed))
}
/// Files and folders whose name contains the words of `query`; all but one may also be in the names of the folders
/// around them. The best first, then the latest.
pub fn search(query: &str, max: usize) -> Vec<Hit> {
    let Some(live) = LIVE.lock().unwrap().clone() else { return vec![] };
    let mut found: Vec<_> = {
        let x = live.index.read().unwrap();
        x.find(query, 60).into_iter().map(|(rank, i)| (rank, x.hit(i))).collect()
    };
    // The disk has the last word: some may be gone, and others were changed since.
    let mut found: Vec<_> = found.drain(..).filter_map(|(rank, h)| Some((rank, std::fs::symlink_metadata(&h.path).ok()?.last_write_time(), h))).collect();
    found.sort_by_key(|(rank, time, _)| std::cmp::Reverse((*rank, *time)));
    found.into_iter().take(max).map(|f| f.2).collect()
}

fn read(live: &Live) {
    // Windows then lets every other program go first, on the disk too.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    let mut x = Index::default();
    for disk in crate::stats::fixed() {
        let root = x.push(ROOT, &format!("{disk}:"), true, 0);
        x.walk(PathBuf::from(format!("{disk}:\\")), root, &live.on);
    }
    x.entries.shrink_to_fit();
    x.names.shrink_to_fit();
    let mut now = live.index.write().unwrap();
    if live.on.load(Relaxed) {
        *now = x;
        *live.read_at.lock().unwrap() = Instant::now();
        live.ready.store(true, Relaxed);
    }
}

/// Follow what happens on a disk until nobody wants to know.
fn watch(live: &Arc<Live>, disk: char) {
    let root = HSTRING::from(format!("{disk}:\\"));
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let Ok(h) = (unsafe { CreateFileW(&root, FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }) else { return };
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    let mut buf = vec![0u32; 32 * 1024];
    while live.on.load(Relaxed) {
        let Ok(news) = next(h, &mut buf) else { break };
        while !live.ready.load(Relaxed) && live.on.load(Relaxed) {
            std::thread::sleep(PAUSE);
        }
        if news.is_empty() {
            live.stale.store(true, Relaxed);
        }
        apply(live, disk, &news);
        if live.stale.load(Relaxed) && live.read_at.lock().unwrap().elapsed() > AGAIN && live.stale.swap(false, Relaxed) {
            live.ready.store(false, Relaxed);
            let live = live.clone();
            crate::util::thread("index", move || read(&live));
        }
        // Meanwhile Windows writes down what comes next.
        std::thread::sleep(PAUSE);
    }
    let _ = unsafe { CloseHandle(h) };
}
/// Wait for news: paths below the root, and whether something is there now. None at all means there were too many.
fn next(h: HANDLE, buf: &mut [u32]) -> windows::core::Result<Vec<(String, bool)>> {
    let mut n = 0;
    unsafe { ReadDirectoryChangesW(h, buf.as_mut_ptr() as _, size_of_val(buf) as u32, true, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME, Some(&mut n), None, None)? };
    let words: &[u16] = unsafe { std::slice::from_raw_parts(buf.as_ptr() as _, n as usize / 2) };
    Ok(news(words))
}
/// The list as Windows writes it: how far to the next, what happened, the length of the name, the name.
fn news(b: &[u16]) -> Vec<(String, bool)> {
    let (mut out, mut at) = (vec![], 0);
    while let Some(head) = b.get(at..at + 6) {
        let len = head[4] as usize / 2;
        let Some(name) = b.get(at + 6..at + 6 + len) else { break };
        let there = matches!(FILE_ACTION(head[2] as u32), FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME);
        out.push((String::from_utf16_lossy(name), there));
        let step = (head[0] as usize | (head[1] as usize) << 16) / 2;
        if step == 0 {
            break;
        }
        at += step;
    }
    out
}
fn apply(live: &Live, disk: char, news: &[(String, bool)]) {
    // Many files of one folder come together.
    let mut folders: HashMap<String, Option<u32>> = HashMap::new();
    for (path, there) in news {
        let full = format!("{disk}:\\{path}");
        let (dir, name) = full.rsplit_once('\\').unwrap_or_default();
        let depth = path.matches('\\').count();
        if path.split('\\').take(depth).enumerate().any(|(i, p)| of_no_use(p, i == 0)) {
            continue;
        }
        if !there {
            let mut x = live.index.write().unwrap();
            if let Some(i) = x.at(&full) {
                x.entries[i as usize].parent |= GONE;
                folders.clear();
            }
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&full) else { continue };
        if m.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0 || m.is_dir() && of_no_use(name, depth == 0) {
            continue;
        }
        let parent = *folders.entry(dir.to_string()).or_insert_with(|| live.index.read().unwrap().at(dir).filter(|_| !closed(Path::new(&format!("{dir}\\")))));
        let Some(parent) = parent else { continue };
        if live.index.read().unwrap().at(&full).is_some() {
            continue;
        }
        // A folder may have come with everything in it.
        let mut more = Index::default();
        let top = more.push(0, name, m.is_dir(), time(&m));
        if m.is_dir() {
            more.walk(PathBuf::from(&full), top, &live.on);
        }
        live.index.write().unwrap().graft(&more, parent);
    }
}

/// Folders that belong to programs and not to people. Those Windows hides are left out as well.
fn of_no_use(name: &str, top: bool) -> bool {
    let is = |l: &[&str]| l.iter().any(|x| x.eq_ignore_ascii_case(name));
    name.starts_with('.') || is(&["AppData", "node_modules", "__pycache__"]) || top && is(&["Windows", "Windows.old", "Program Files", "Program Files (x86)", "ProgramData", "$Recycle.Bin", "System Volume Information", "Recovery"])
}
/// What a tool has marked as its own: a cache that can be made again, or a copy of Python.
fn closed(dir: &Path) -> bool {
    dir.join("CACHEDIR.TAG").exists() || dir.join("pyvenv.cfg").exists()
}
/// Seconds since 1970.
fn time(m: &std::fs::Metadata) -> u32 {
    (m.last_write_time() / 10_000_000).saturating_sub(11_644_473_600) as u32
}

/// The highest bits of `parent`.
const FOLDER: u32 = 1 << 31;
const GONE: u32 = 1 << 30;
const ROOT: u32 = GONE - 1;

struct Entry {
    /// Always an earlier one.
    parent: u32,
    /// Where the name begins; it ends where the next one begins.
    at: u32,
    time: u32,
}
#[derive(Default)]
struct Index {
    entries: Vec<Entry>,
    names: String,
}
impl Index {
    fn push(&mut self, parent: u32, name: &str, folder: bool, time: u32) -> u32 {
        self.entries.push(Entry { parent: parent | if folder { FOLDER } else { 0 }, at: self.names.len() as u32, time });
        self.names.push_str(name);
        self.entries.len() as u32 - 1
    }
    fn name(&self, i: u32) -> &str {
        let end = self.entries.get(i as usize + 1).map_or(self.names.len(), |e| e.at as usize);
        &self.names[self.entries[i as usize].at as usize..end]
    }
    fn hit(&self, i: u32) -> Hit {
        let mut parts = vec![self.name(i)];
        let mut up = self.entries[i as usize].parent & ROOT;
        while up != ROOT {
            parts.push(self.name(up));
            up = self.entries[up as usize].parent & ROOT;
        }
        parts.reverse();
        Hit { name: self.name(i).into(), path: parts.join("\\"), folder: self.entries[i as usize].parent & FOLDER != 0 }
    }
    /// Everything below `dir`, which is `top` here.
    fn walk(&mut self, dir: PathBuf, top: u32, on: &AtomicBool) {
        let mut left = vec![(dir, top)];
        while let Some((dir, id)) = left.pop() {
            if !on.load(Relaxed) {
                return;
            }
            let Ok(list) = std::fs::read_dir(&dir) else { continue };
            let list: Vec<_> = list.flatten().collect();
            if list.iter().any(|e| e.file_name() == "CACHEDIR.TAG" || e.file_name() == "pyvenv.cfg") {
                continue;
            }
            let root = dir.parent().is_none();
            for e in list {
                // Both come with the list; the disk is not asked again.
                let (Ok(kind), Ok(m)) = (e.file_type(), e.metadata()) else { continue };
                let name = e.file_name();
                let name = name.to_string_lossy();
                if m.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0 || kind.is_dir() && of_no_use(&name, root) {
                    continue;
                }
                let i = self.push(id, &name, kind.is_dir(), time(&m));
                if kind.is_dir() {
                    left.push((e.path(), i));
                }
            }
        }
    }
    /// Take over another list, whose first entry belongs in `parent`.
    fn graft(&mut self, o: &Index, parent: u32) {
        // Not twice as much memory for one new file.
        if self.entries.capacity() - self.entries.len() < o.entries.len() {
            self.entries.reserve_exact(o.entries.len() + 4096);
        }
        if self.names.capacity() - self.names.len() < o.names.len() {
            self.names.reserve_exact(o.names.len() + 64 * 1024);
        }
        let base = self.entries.len() as u32;
        for (i, e) in o.entries.iter().enumerate() {
            let up = if i == 0 { parent } else { base + (e.parent & ROOT) };
            self.push(up, o.name(i as u32), e.parent & FOLDER != 0, e.time);
        }
    }
    /// The entry of a path. One look through the list is enough, as folders come before what is in them.
    fn at(&self, path: &str) -> Option<u32> {
        let mut parts = path.split('\\').peekable();
        let mut up = ROOT;
        for (i, e) in self.entries.iter().enumerate() {
            if e.parent & !FOLDER == up && parts.peek().is_some_and(|p| *p == self.name(i as u32)) {
                parts.next();
                up = i as u32;
                if parts.peek().is_none() {
                    return Some(up);
                }
            }
        }
        None
    }
    /// The best `max` entries, each with how well it fits.
    fn find(&self, query: &str, max: usize) -> Vec<(u32, u32)> {
        let words: Vec<String> = query.split_whitespace().take(15).map(|w| w.chars().map(fold).collect()).collect();
        let whole = words.join(" ");
        let all = (1u16 << words.len()) - 1;
        const LOST: u16 = 1 << 15;
        // Which words are in the names of an entry and the folders around it.
        let mut seen: Vec<u16> = Vec::with_capacity(self.entries.len());
        let mut out = vec![];
        let mut low = String::new();
        for (i, e) in self.entries.iter().enumerate() {
            let up = e.parent & ROOT;
            if up == ROOT {
                seen.push(0);
                continue;
            }
            let above = seen[up as usize];
            if e.parent & GONE != 0 || above & LOST != 0 {
                seen.push(LOST);
                continue;
            }
            let name = self.name(i as u32);
            let name = if name.is_ascii() {
                name
            } else {
                low.clear();
                low.extend(name.chars().map(fold));
                &low
            };
            let (mut own, mut rank) = (0, 0);
            for (n, w) in words.iter().enumerate() {
                let r = fits(name.as_bytes(), w.as_bytes());
                if r > 0 {
                    own |= 1 << n;
                    rank += r;
                }
            }
            seen.push(above | own);
            if own != 0 && above | own == all {
                let stem = name.rsplit_once('.').map_or(name, |s| s.0);
                if name.eq_ignore_ascii_case(&whole) || stem.eq_ignore_ascii_case(&whole) {
                    rank += 4;
                }
                out.push((rank, e.time, i as u32));
            }
        }
        if out.len() > max {
            out.select_nth_unstable_by(max, |a, b| b.cmp(a));
            out.truncate(max);
        }
        out.into_iter().map(|(rank, _, i)| (rank, i)).collect()
    }
}
/// 0 when `word`, in small letters, is not in `name`; 1 in the middle of a word, 2 at its start, 3 at the start of the name.
fn fits(name: &[u8], word: &[u8]) -> u32 {
    let mut best = 0;
    for i in 0..(name.len() + 1).saturating_sub(word.len()) {
        if name[i].to_ascii_lowercase() == word[0] && name[i..i + word.len()].eq_ignore_ascii_case(word) {
            if i == 0 {
                return 3;
            }
            let start = !name[i - 1].is_ascii_alphanumeric() && name[i - 1].is_ascii() || name[i].is_ascii_uppercase() && name[i - 1].is_ascii_lowercase();
            best = best.max(1 + start as u32);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> Index {
        let mut x = Index::default();
        let c = x.push(ROOT, "C:", true, 0);
        let docs = x.push(c, "Documentos", true, 5);
        x.push(docs, "Tesis final.docx", false, 10);
        x.push(docs, "Informe Año.pdf", false, 20);
        let v = x.push(c, "vitral", true, 5);
        x.push(v, "README.md", false, 30);
        x.push(v, "old readme.txt", false, 90);
        x
    }
    fn names(x: &Index, q: &str) -> Vec<String> {
        let mut v: Vec<_> = x.find(q, 10).into_iter().map(|(r, i)| (r, x.hit(i).path)).collect();
        v.sort_by(|a, b| b.cmp(a));
        v.into_iter().map(|v| v.1).collect()
    }

    #[test]
    fn finds_by_words() {
        let x = index();
        assert_eq!(names(&x, "readme"), [r"C:\vitral\README.md", r"C:\vitral\old readme.txt"]);
        assert_eq!(names(&x, "vitral read old"), [r"C:\vitral\old readme.txt"]);
        assert_eq!(names(&x, "ano"), [r"C:\Documentos\Informe Año.pdf"]);
        assert_eq!(names(&x, "AÑO inf"), [r"C:\Documentos\Informe Año.pdf"]);
        // Being in a folder of that name is not enough.
        assert_eq!(names(&x, "vitral"), [r"C:\vitral"]);
        assert!(names(&x, "nada").is_empty());
        assert!(names(&x, "a-name-longer-than-any-of-those-in-the-list").is_empty());
        assert!(names(&x, " ").is_empty());
    }
    #[test]
    fn gone_with_all_that_was_in_it() {
        let mut x = index();
        let v = x.at(r"C:\vitral").unwrap();
        x.entries[v as usize].parent |= GONE;
        assert!(names(&x, "readme").is_empty());
        assert_eq!(x.at(r"C:\vitral\README.md"), None);
        assert_eq!(names(&x, "tesis").len(), 1);
    }
    #[test]
    fn reads_the_list_of_windows() {
        let mut b: Vec<u16> = vec![];
        for (next, action, name) in [(24u16, 1u16, "a\\ñ"), (0, 2, "old.txt")] {
            b.extend([next, 0, action, 0, name.encode_utf16().count() as u16 * 2, 0]);
            b.extend(name.encode_utf16());
            b.resize(b.len().next_multiple_of(4), 0);
        }
        assert_eq!(news(&b), [("a\\ñ".to_string(), true), ("old.txt".to_string(), false)]);
        assert!(news(&[]).is_empty());
    }
    #[test]
    fn follows_the_disk() {
        let dir = std::env::temp_dir().join(format!("vitral-files-{}", std::process::id()));
        let put = |p: &str| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        for p in ["one.txt", "node_modules/two.txt", "built/CACHEDIR.TAG", "built/three.txt", "deep/er/four.txt"] {
            put(p);
        }
        let live = Live { index: Default::default(), on: true.into(), ready: true.into(), stale: false.into(), read_at: Instant::now().into() };
        // The folder stands for a disk of its own, so that nothing around it matters.
        let mut x = Index::default();
        let top = x.push(ROOT, "T", true, 0);
        x.walk(dir.clone(), top, &live.on);
        let paths = |x: &Index| {
            let mut v: Vec<_> = (1..x.entries.len() as u32).map(|i| x.hit(i).path).collect();
            v.sort();
            v
        };
        assert_eq!(paths(&x), [r"T\built", r"T\deep", r"T\deep\er", r"T\deep\er\four.txt", r"T\one.txt"]);
        let mut more = Index::default();
        let new = more.push(0, "deep", true, 0);
        more.walk(dir.join("deep"), new, &live.on);
        x.graft(&more, x.at(r"T\deep").unwrap());
        assert!(x.at(r"T\deep\deep\er\four.txt").is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

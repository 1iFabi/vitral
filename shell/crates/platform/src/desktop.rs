//! The right button on the desktop or in a folder window, on an empty part or on what lies there. Windows builds its own
//! menu from every program that hooks into it, which takes a while; this one only asks the folder how it stands. What is
//! no file, such as the recycle bin, stays with Windows.
use crate::util::{reg_keys, reg_text};
use crate::Post;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromPoint, IAccessible};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Size,
    Type,
    Date,
}
/// Something new to put there.
#[derive(Clone, Debug, PartialEq)]
pub enum New {
    Folder,
    Shortcut,
    /// Its ending, and what it starts as; nothing at all without one.
    File(&'static str, Option<PathBuf>),
}
/// How things are shown in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Look {
    #[default]
    Icons,
    List,
    Details,
    Other,
}
/// The files and folders the menu is about.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Picked {
    pub paths: Vec<String>,
    /// It is one folder.
    pub dir: bool,
    /// If it is only one: what it is on the bar.
    pub pin: Option<vitral_core::tasks::Shortcut>,
}
/// How the desktop or a folder stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct State {
    /// The folder of the window that was clicked; `None` for the desktop.
    pub folder: Option<PathBuf>,
    /// What was clicked, if it was no empty place.
    pub picked: Option<Picked>,
    pub look: Look,
    /// Icon size in pixels, as Windows counts: 96, 48 or 32.
    pub icons: i32,
    pub arrange: bool,
    pub grid: bool,
    /// The icons are there at all.
    pub shown: bool,
    pub sort: Option<Sort>,
    /// Files have been copied or cut.
    pub paste: bool,
    /// What can be made besides a folder, a shortcut and a text.
    pub office: Vec<New>,
    pub terminal: bool,
    /// The folder is one Git looks after.
    pub git: bool,
    /// The programs for coding agents that can open a folder, if they are there.
    pub orca: Option<PathBuf>,
    pub t3: Option<PathBuf>,
}
/// The right button was pressed at that pixel.
#[derive(Clone, Debug)]
pub struct Event {
    pub at: (i32, i32),
    pub state: State,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Icons(i32),
    Look(Look),
    Arrange,
    Grid,
    Show,
    Sort(Sort),
    Refresh,
    Paste,
    /// With the name it gets.
    New(New, String),
    /// Something Explorer does with what is picked, by the name it has there; by default it opens it.
    Verb(&'static str),
    Rename,
    /// The menu Windows has for this.
    Windows,
}
enum Job {
    /// Which press it was, and where.
    Press(u32, POINT),
    Do(Cmd),
}

/// Where the menu is ours.
pub static ON_DESKTOP: AtomicBool = AtomicBool::new(true);
pub static IN_FOLDERS: AtomicBool = AtomicBool::new(true);
static JOBS: Mutex<Option<Sender<Job>>> = Mutex::new(None);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Counts the presses, so that a late answer is not taken for a new one.
static TURN: AtomicU32 = AtomicU32::new(0);
static BUTTON: AtomicU8 = AtomicU8::new(FREE);
/// Windows gets the button.
const FREE: u8 = 0;
/// Pressed on the desktop, and nobody knows yet on what.
const ASKED: u8 = 1;
/// The same, and it has been let go in the meantime.
const ASKED_UP: u8 = 2;
/// It is ours: Windows does not hear of its release either.
const OURS: u8 = 3;
/// Marks what we press ourselves.
const TAG: usize = 0x5649_5452;

thread_local! {
    static OUT: RefCell<Option<Sender<Job>>> = const { RefCell::new(None) };
}

/// What the hook does with a press or a release. No system calls, so it can be tested.
fn step(button: &AtomicU8, down: bool, ours_there: impl FnOnce() -> bool) -> (bool, bool) {
    if down {
        // One is still being looked at: whatever is wrong there, the mouse goes on working.
        let ours = button.load(SeqCst) != ASKED && ours_there();
        button.store(if ours { ASKED } else { FREE }, SeqCst);
        return (ours, ours);
    }
    if button.compare_exchange(ASKED, ASKED_UP, SeqCst, SeqCst).is_ok() {
        return (true, false);
    }
    (button.compare_exchange(OURS, FREE, SeqCst, SeqCst).is_ok(), false)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let m = w.0 as u32;
        if code == HC_ACTION as i32 && matches!(m, WM_RBUTTONDOWN | WM_RBUTTONUP) {
            let e = &*(l.0 as *const MSLLHOOKSTRUCT);
            if e.dwExtraInfo != TAG {
                let (swallow, ask) = step(&BUTTON, m == WM_RBUTTONDOWN, || class_at(e.pt));
                if ask {
                    let turn = TURN.fetch_add(1, SeqCst) + 1;
                    OUT.with_borrow(|o| o.as_ref().map(|o| o.send(Job::Press(turn, e.pt))));
                }
                if swallow {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
pub(crate) fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
/// Whether the desktop or the list of a folder window is there. Quick, as the mouse waits for it.
fn class_at(p: POINT) -> bool {
    unsafe {
        let h = WindowFromPoint(p);
        match class(h).as_str() {
            "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman" => ON_DESKTOP.load(SeqCst) && matches!(class(GetAncestor(h, GA_ROOT)).as_str(), "WorkerW" | "Progman"),
            "DirectUIHWND" => IN_FOLDERS.load(SeqCst) && folder_view(h).is_some(),
            _ => false,
        }
    }
}
/// The view a list belongs to, if that is in a folder window and not in a dialog to open a file.
pub(crate) fn folder_view(list: HWND) -> Option<HWND> {
    unsafe {
        let v = GetParent(list).ok()?;
        (class(v) == "SHELLDLL_DefView" && class(GetAncestor(v, GA_ROOT)) == "CabinetWClass").then_some(v)
    }
}
/// The same for Home and the Gallery of Windows 11, whose files are drawn in an island inside the view.
pub(crate) fn island_view(focus: HWND) -> Option<HWND> {
    let mut h = focus;
    // The island is two or three windows up.
    for _ in 0..4 {
        if class(h) == "FileExplorer_FolderViewIsland" {
            return folder_view(h);
        }
        h = unsafe { GetParent(h) }.ok()?;
    }
    None
}

/// Listen to the right button. Does nothing if that is so already.
pub fn start(post: Post<Event>) {
    if THREAD.load(SeqCst) != 0 {
        return;
    }
    let Ok(mut jobs) = JOBS.lock() else { return };
    let out = jobs.get_or_insert_with(|| {
        let (tx, rx) = channel();
        sta("desktop", move || {
            let office = office();
            let terminal = std::env::var("LOCALAPPDATA").is_ok_and(|d| Path::new(&d).join(r"Microsoft\WindowsApps\wt.exe").symlink_metadata().is_ok());
            let mut at = (POINT::default(), None, vec![]);
            for j in rx {
                match j {
                    Job::Press(turn, p) => {
                        if TURN.load(SeqCst) != turn {
                            continue;
                        }
                        let folder = unsafe { folder_view(WindowFromPoint(p)) };
                        // A folder that is no real one, such as "This PC", has a menu only Windows knows.
                        let stands = match under(p, folder.is_some()) {
                            Under::Unknown => None,
                            Under::Nothing if folder.is_some() => state(folder).ok(),
                            Under::Nothing => Some(state(None).unwrap_or_default()),
                            // With the right button things can be dragged, too: that is for Windows to do.
                            Under::Item(a, n) => match pick(folder, &a, &n) {
                                Ok(k) if let_go(p) => Some(State { picked: Some(k), ..state(folder).unwrap_or_default() }),
                                _ => None,
                            },
                        };
                        let answer = if stands.is_some() { OURS } else { FREE };
                        if answer == FREE {
                            click(true);
                        }
                        if BUTTON.compare_exchange(ASKED, answer, SeqCst, SeqCst).is_err() && BUTTON.compare_exchange(ASKED_UP, FREE, SeqCst, SeqCst).is_ok() && answer == FREE {
                            click(false);
                        }
                        if let Some(s) = stands {
                            at = (p, folder, s.picked.as_ref().map(|k| k.paths.clone()).unwrap_or_default());
                            let git = match &s.picked {
                                Some(k) => k.dir && Path::new(&k.paths[0]).join(".git").exists(),
                                None => s.folder.as_ref().is_some_and(|f| f.join(".git").exists()),
                            };
                            let state = State { office: office.clone(), terminal, git, orca: orca(), t3: crate::agents::root().map(|r| r.join(r"bin\t3.cmd")).filter(|p| p.is_file()), ..s };
                            post(Event { at: (p.x, p.y), state });
                        }
                    }
                    Job::Do(c) => {
                        if let Err(e) = perform(&c, &at) {
                            eprintln!("desktop: {c:?}: {e}");
                        }
                    }
                }
            }
        });
        tx
    });
    let out = out.clone();
    let (tx, rx) = channel();
    crate::util::thread("mouse", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        OUT.set(Some(out));
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        BUTTON.store(FREE, SeqCst);
        THREAD.store(0, SeqCst);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Leave the mouse alone, for example while a game runs.
pub fn stop() {
    let t = THREAD.load(SeqCst);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(SeqCst) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}
pub fn send(c: Cmd) {
    if let Some(o) = JOBS.lock().ok().as_ref().and_then(|j| j.as_ref()) {
        let _ = o.send(Job::Do(c));
    }
}

pub(crate) fn sta(name: &str, f: impl FnOnce() + Send + 'static) {
    let made = std::thread::Builder::new().name(name.into()).spawn(move || unsafe {
        if OleInitialize(None).is_ok() {
            f();
            OleUninitialize();
        }
    });
    if let Err(e) = made {
        eprintln!("cannot start a thread: {e}");
    }
}

/// The right button, as if by hand.
fn click(down: bool) {
    unsafe {
        // Windows swaps the buttons of these, too.
        let left = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let flags = match (left, down) {
            (false, true) => MOUSEEVENTF_RIGHTDOWN,
            (false, false) => MOUSEEVENTF_RIGHTUP,
            (true, true) => MOUSEEVENTF_LEFTDOWN,
            (true, false) => MOUSEEVENTF_LEFTUP,
        };
        let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, dwExtraInfo: TAG, ..Default::default() } } };
        SendInput(&[i], size_of::<INPUT>() as i32);
    }
}
/// What lies at a point.
enum Under {
    Nothing,
    /// A file or folder, as the object that knows it and its number there.
    Item(IAccessible, VARIANT),
    /// When in doubt Windows does what it always did.
    Unknown,
}
fn under(p: POINT, folder: bool) -> Under {
    // The roles of a list and of what is in it.
    const LIST: i32 = 0x21;
    const ITEM: i32 = 0x22;
    unsafe {
        let (mut a, mut child) = (None, VARIANT::default());
        if AccessibleObjectFromPoint(p, &mut a, &mut child).is_err() {
            return Under::Unknown;
        }
        let Some(mut a) = a else { return Under::Unknown };
        if !folder {
            return match i32::try_from(&child) {
                Ok(n) if n > 0 => Under::Item(a, child),
                Ok(_) => Under::Nothing,
                Err(_) => Under::Unknown,
            };
        }
        // There every item is an object of its own, with its name and dates inside. So are the headings.
        for up in 0..4 {
            match a.get_accRole(&child).ok().and_then(|r| i32::try_from(&r).ok()) {
                Some(LIST) if up == 0 => return Under::Nothing,
                Some(ITEM) => return Under::Item(a, child),
                Some(_) => {}
                None => return Under::Unknown,
            }
            if i32::try_from(&child).is_ok_and(|n| n != 0) {
                child = VARIANT::from(0i32);
                continue;
            }
            let Some(above) = a.accParent().ok().and_then(|d| d.cast().ok()) else { return Under::Unknown };
            a = above;
        }
        Under::Unknown
    }
}
/// Pick what was clicked, as Windows does: alone, unless it is one of several that are picked already.
fn pick(folder: Option<HWND>, a: &IAccessible, n: &VARIANT) -> Result<Picked> {
    const SELECTED: i32 = 2;
    unsafe {
        let (_, f, _) = view(folder)?;
        if i32::try_from(&a.get_accState(n)?)? & SELECTED == 0 {
            if folder.is_some() {
                // Takes the focus and the selection.
                a.accSelect(1 | 2, n)?;
            } else {
                f.SelectItem(i32::try_from(n)? - 1, (SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_DESELECTOTHERS.0) as u32)?;
            }
        }
        let paths = picked(&f)?;
        let one = if let [p] = &paths[..] { Some(p) } else { None };
        Ok(Picked { dir: one.is_some_and(|p| Path::new(p).is_dir()), pin: one.and_then(|p| crate::apps::as_pin(p)), paths })
    }
}
/// The paths of what is picked; an error if there is nothing, or something without one.
pub(crate) fn picked(f: &IFolderView2) -> Result<Vec<String>> {
    unsafe {
        let all = f.GetSelection(false)?;
        let v = (0..all.GetCount()?).map(|i| all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH).map(crate::util::take)).collect::<Result<Vec<_>>>()?;
        if v.is_empty() { Err(E_FAIL.into()) } else { Ok(v) }
    }
}
/// Wait for the button to come up. `false` if the mouse is moved first.
fn let_go(from: POINT) -> bool {
    unsafe {
        let (dx, dy) = (GetSystemMetrics(SM_CXDRAG).max(4), GetSystemMetrics(SM_CYDRAG).max(4));
        while BUTTON.load(SeqCst) == ASKED {
            let mut p = from;
            let _ = GetCursorPos(&mut p);
            if (p.x - from.x).abs() > dx || (p.y - from.y).abs() > dy {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        BUTTON.load(SeqCst) == ASKED_UP
    }
}

/// The desktop as the folder it is, and its window; or the folder with that window.
pub(crate) fn view(folder: Option<HWND>) -> Result<(IShellView, IFolderView2, HWND)> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        if let Some(want) = folder {
            // Every tab is in the list, with the window it shares with the others.
            let one = |i: i32| -> Result<(IShellView, IFolderView2, HWND)> {
                let b: IShellBrowser = all.Item(&VARIANT::from(i))?.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
                let v = b.QueryActiveShellView()?;
                let h = v.GetWindow()?;
                Ok((v.clone(), v.cast()?, h))
            };
            return (0..all.Count()?).filter_map(|i| one(i).ok()).find(|v| v.2 == want).ok_or_else(|| Error::new(E_FAIL, "the folder is gone"));
        }
        let (at, root, mut h) = (VARIANT::from(0i32), VARIANT::default(), 0);
        let d = all.FindWindowSW(&at, &root, SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let b: IShellBrowser = d.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let v = b.QueryActiveShellView()?;
        let h = v.GetWindow()?;
        Ok((v.clone(), v.cast()?, h))
    }
}
fn list(view: HWND) -> HWND {
    unsafe { [w!("SysListView32"), w!("DirectUIHWND")].into_iter().find_map(|c| FindWindowExW(Some(view), None, c, None).ok()).unwrap_or_default() }
}
const SORTS: [(Sort, PROPERTYKEY, SORTDIRECTION); 4] = [
    (Sort::Name, PKEY_ItemNameDisplay, SORT_ASCENDING),
    (Sort::Size, PKEY_Size, SORT_DESCENDING),
    (Sort::Type, PKEY_ItemTypeText, SORT_ASCENDING),
    (Sort::Date, PKEY_DateModified, SORT_DESCENDING),
];
fn sorted(f: &IFolderView2) -> Option<(Sort, SORTDIRECTION)> {
    let mut c = [SORTCOLUMN::default()];
    unsafe { f.GetSortColumns(&mut c) }.ok()?;
    SORTS.iter().find(|s| s.1 == c[0].propkey).map(|s| (s.0, c[0].direction))
}
/// Where a folder window is; an error if that is no folder on a disk.
fn path_of(f: &IFolderView2) -> Result<PathBuf> {
    unsafe {
        let id = f.GetFolder::<IPersistFolder2>()?.GetCurFolder()?;
        let p = SHCreateItemFromIDList::<IShellItem>(id).and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)).map(crate::util::take);
        CoTaskMemFree(Some(id as _));
        // An archive has a path as well.
        p.map(PathBuf::from).and_then(|p| if p.is_dir() { Ok(p) } else { Err(E_FAIL.into()) })
    }
}
fn state(folder: Option<HWND>) -> Result<State> {
    unsafe {
        let (_, f, h) = view(folder)?;
        let path = folder.map(|_| path_of(&f)).transpose()?;
        let (mut mode, mut icons) = Default::default();
        f.GetViewModeAndIconSize(&mut mode, &mut icons)?;
        let flags = f.GetCurrentFolderFlags()? as i32;
        let arrange = flags & FWF_AUTOARRANGE.0 != 0;
        Ok(State {
            folder: path,
            look: match mode {
                m if m == FVM_ICON || m == FVM_SMALLICON => Look::Icons,
                m if m == FVM_LIST => Look::List,
                m if m == FVM_DETAILS => Look::Details,
                _ => Look::Other,
            },
            icons,
            arrange,
            grid: flags & FWF_SNAPTOGRID.0 != 0,
            shown: IsWindowVisible(list(h)).as_bool(),
            sort: sorted(&f).map(|s| s.0),
            paste: IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok(),
            ..Default::default()
        })
    }
}

/// Orca, where it says it opens its links.
fn orca() -> Option<PathBuf> {
    let line = reg_text(HKEY_CLASSES_ROOT, r"orca\shell\open\command", "")?;
    let exe = PathBuf::from(line.trim_start().strip_prefix('"')?.split('"').next()?);
    orca_cli(&exe).is_file().then_some(exe)
}
/// What takes its orders.
pub fn orca_cli(exe: &Path) -> PathBuf {
    exe.with_file_name(r"resources\bin\orca.exe")
}

/// The documents Office has brought a beginning for.
fn office() -> Vec<New> {
    let of = |ext: &'static str| {
        let root = format!(".{ext}");
        let file = reg_keys(HKEY_CLASSES_ROOT, &root).into_iter().find_map(|k| reg_text(HKEY_CLASSES_ROOT, &format!(r"{root}\{k}\ShellNew"), "FileName"))?;
        let file = PathBuf::from(file);
        file.is_file().then_some(New::File(ext, Some(file)))
    };
    ["docx", "xlsx", "pptx"].into_iter().filter_map(of).collect()
}
/// `name.ext`, or `name (2).ext` and so on where that is taken.
fn unused(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let of = |n: u32| {
        let name = if n > 1 { format!("{name} ({n})") } else { name.to_string() };
        dir.join(if ext.is_empty() { name } else { format!("{name}.{ext}") })
    };
    (1..).map(of).find(|p| p.symlink_metadata().is_err()).unwrap()
}
fn dir() -> Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(s?))
    }
}
fn io(e: std::io::Error) -> Error {
    Error::new(E_FAIL, e.to_string())
}

/// Make it as Explorer does, which asks for the rights where they are missing.
unsafe fn make(n: &New, to: &Path) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(FOF_ALLOWUNDO)?;
        let item = |p: &Path| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None::<&IBindCtx>);
        let (folder, name) = (item(to.parent().unwrap_or(to))?, HSTRING::from(to.file_name().unwrap_or_default()));
        match n {
            New::File(_, Some(from)) => op.CopyItem(&item(from)?, &folder, &name, None)?,
            New::File(_, None) => op.NewItem(&folder, FILE_ATTRIBUTE_NORMAL.0, &name, None, None)?,
            _ => op.NewItem(&folder, FILE_ATTRIBUTE_DIRECTORY.0, &name, None, None)?,
        }
        op.PerformOperations()
    }
}

/// Where the click was, in which folder window, and on what.
fn perform(c: &Cmd, (at, folder, on): &(POINT, Option<HWND>, Vec<String>)) -> Result<()> {
    unsafe {
        let (at, folder) = (*at, *folder);
        let (v, f, h) = view(folder)?;
        let dir = || if folder.is_some() { path_of(&f) } else { dir() };
        let flip = |flag: FOLDERFLAGS| {
            let on = f.GetCurrentFolderFlags()? & flag.0 as u32;
            f.SetCurrentFolderFlags(flag.0 as u32, on ^ flag.0 as u32)
        };
        match c {
            Cmd::Icons(n) => f.SetViewModeAndIconSize(FVM_ICON, *n),
            Cmd::Look(l) => f.SetCurrentViewMode(if *l == Look::Details { FVM_DETAILS } else { FVM_LIST }.0 as u32),
            Cmd::Arrange => flip(FWF_AUTOARRANGE),
            Cmd::Grid => flip(FWF_SNAPTOGRID),
            Cmd::Show => {
                // What the line "Show desktop icons" of Windows' own menu sends.
                const TOGGLE: usize = 0x7402;
                PostMessageW(Some(h), WM_COMMAND, WPARAM(TOGGLE), LPARAM(0))
            }
            Cmd::Sort(s) => {
                let Some((_, propkey, usual)) = SORTS.iter().find(|x| x.0 == *s) else { return Ok(()) };
                // The same once more turns it round.
                let direction = if sorted(&f) == Some((*s, *usual)) { SORTDIRECTION(-usual.0) } else { *usual };
                f.SetSortColumns(&[SORTCOLUMN { propkey: *propkey, direction }])
            }
            Cmd::Refresh => v.Refresh(),
            Cmd::Paste => {
                // Copying may take long, and the next click must not wait for it.
                let to = dir()?;
                sta("paste", move || {
                    if let Err(e) = paste(to) {
                        eprintln!("paste: {e}");
                    }
                });
                Ok(())
            }
            Cmd::New(New::Shortcut, name) => {
                let to = unused(&dir()?, name, "lnk");
                std::fs::write(&to, []).map_err(io)?;
                crate::util::run("rundll32.exe", &format!("appwiz.cpl,NewLinkHere {}", to.display()), false);
                Ok(())
            }
            Cmd::New(n, name) => {
                let to = unused(&dir()?, name, if let New::File(ext, _) = n { ext } else { "" });
                let made = match n {
                    New::File(_, Some(from)) => std::fs::copy(from, &to).map(|_| ()),
                    New::File(_, None) => std::fs::write(&to, []),
                    _ => std::fs::create_dir(&to),
                };
                match made {
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => make(n, &to)?,
                    r => r.map_err(io)?,
                }
                name_it(&f, h, &to, folder.is_none().then_some(at), matches!(n, New::Folder))
            }
            // Something else may have been picked since, and that must not be deleted.
            Cmd::Verb(_) | Cmd::Rename if picked(&f)? != *on => Err(Error::new(E_FAIL, "something else is picked now")),
            Cmd::Verb(name) => {
                // Explorer does it, so its windows have to be allowed to come up in front.
                forward(h);
                let name = std::ffi::CString::new(*name).unwrap_or_default();
                f.InvokeVerbOnSelection(if name.is_empty() { PCSTR::null() } else { PCSTR(name.as_ptr() as _) })
            }
            Cmd::Rename => {
                forward(h);
                f.SelectItem(f.GetFocusedItem()?, (SVSI_EDIT.0 | SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0) as u32)
            }
            Cmd::Windows => {
                if on.is_empty() {
                    let _ = f.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32);
                }
                forward(h);
                let l = list(h);
                let to = if IsWindowVisible(l).as_bool() { l } else { h };
                PostMessageW(Some(h), WM_CONTEXTMENU, WPARAM(to.0 as usize), LPARAM(((at.y as u16 as isize) << 16) | at.x as u16 as isize))
            }
        }
    }
}
fn forward(view: HWND) {
    unsafe {
        crate::util::earn_foreground();
        let _ = SetForegroundWindow(GetAncestor(view, GA_ROOT));
    }
}
/// Put what has just been made where the pointer was, if it can lie anywhere, and let the user write its name.
fn name_it(f: &IFolderView2, h: HWND, path: &Path, at: Option<POINT>, folder: bool) -> Result<()> {
    unsafe {
        let text = HSTRING::from(path.as_os_str());
        SHChangeNotify(if folder { SHCNE_MKDIR } else { SHCNE_CREATE }, SHCNF_PATHW | SHCNF_FLUSH, Some(text.as_ptr() as _), None);
        let mut id: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(&text, None::<&IBindCtx>, &mut id, 0, None)?;
        let child = ILFindLastID(id) as *const ITEMIDLIST;
        let l = list(h);
        let place = at.map(|mut p| {
            let _ = ScreenToClient(l, &mut p);
            p
        });
        forward(h);
        let flags = SVSI_EDIT.0 | SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | if place.is_some() { SVSI_POSITIONITEM.0 } else { 0 };
        let mut done = Ok(());
        // The desktop hears of it a moment later.
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            done = f.SelectAndPositionItems(1, &child, place.as_ref().map(|p| p as *const _), flags as u32);
            if done.is_ok() {
                break;
            }
        }
        CoTaskMemFree(Some(id as _));
        done
    }
}

/// Whether what is in the clipboard was cut, and the folder it is from.
fn clipped() -> (bool, Option<PathBuf>) {
    unsafe {
        if OpenClipboard(None).is_err() {
            return (false, None);
        }
        let effect = GetClipboardData(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT)).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u32;
            let v = (!p.is_null() && GlobalSize(g) >= 4).then(|| p.read_unaligned());
            let _ = GlobalUnlock(g);
            v
        });
        let from = GetClipboardData(CF_HDROP.0 as u32).ok().and_then(|h| {
            let mut b = vec![0u16; 32768];
            let n = DragQueryFileW(HDROP(h.0), 0, Some(&mut b)) as usize;
            PathBuf::from(String::from_utf16_lossy(&b[..n])).parent().map(Path::to_path_buf)
        });
        let _ = CloseClipboard();
        (effect.is_some_and(|e| e & DROPEFFECT_MOVE.0 != 0 && e & DROPEFFECT_COPY.0 == 0), from)
    }
}
fn paste(to: PathBuf) -> Result<()> {
    unsafe {
        let turn = GetClipboardSequenceNumber();
        let (cut, from) = clipped();
        let here = from.is_some_and(|f| f == to);
        if cut && here {
            return Ok(());
        }
        let what = OleGetClipboard()?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // A copy next to the original gets a name of its own.
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | if here { FOF_RENAMEONCOLLISION } else { Default::default() })?;
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(to.as_os_str()), None::<&IBindCtx>)?;
        if cut {
            op.MoveItems(&what, &folder)?;
        } else {
            op.CopyItems(&what, &folder)?;
        }
        op.PerformOperations()?;
        if cut && !op.GetAnyOperationsAborted()?.as_bool() && GetClipboardSequenceNumber() == turn && OpenClipboard(None).is_ok() {
            // They are here now, and cannot be moved again.
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_release_goes_where_its_press_went() {
        let b = AtomicU8::new(FREE);
        // Not on the desktop: nothing of ours.
        assert_eq!((step(&b, true, || false), step(&b, false, || true)), ((false, false), (false, false)));
        // On it, and still being looked at when it is let go.
        assert_eq!((step(&b, true, || true), step(&b, false, || true)), ((true, true), (true, false)));
        assert_eq!(b.load(SeqCst), ASKED_UP);
        // Ours: the release is swallowed once.
        b.store(OURS, SeqCst);
        assert_eq!((step(&b, false, || true), step(&b, false, || true)), ((true, false), (false, false)));
        // No answer came: the next press works as it always did.
        b.store(ASKED, SeqCst);
        assert_eq!((step(&b, true, || true), step(&b, false, || true)), ((false, false), (false, false)));
    }
    #[test]
    fn names_that_are_taken() {
        let d = std::env::temp_dir().join(format!("vitral-new-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(unused(&d, "Text", "txt"), d.join("Text.txt"));
        std::fs::write(d.join("Text.txt"), []).unwrap();
        std::fs::write(d.join("Text (2).txt"), []).unwrap();
        assert_eq!(unused(&d, "Text", "txt"), d.join("Text (3).txt"));
        assert_eq!(unused(&d, "Text", ""), d.join("Text"));
        let _ = std::fs::remove_dir_all(d);
    }
    /// `cargo test -- --ignored --nocapture how_it_stands`: what it says here, and how long that takes.
    #[test]
    #[ignore]
    fn how_it_stands() {
        unsafe { OleInitialize(None).unwrap() };
        for _ in 0..3 {
            let t = std::time::Instant::now();
            println!("{:?} in {:?}", state(None), t.elapsed());
            let t = std::time::Instant::now();
            println!("icon {} in {:?}", matches!(under(POINT { x: -900, y: 300 }, false), Under::Item(..)), t.elapsed());
        }
        println!("{:?}", office());
    }
    /// `cargo test -- --ignored --nocapture an_icon_of_the_desktop`: picks the last one, whatever windows lie over it.
    #[test]
    #[ignore]
    fn an_icon_of_the_desktop() {
        use windows::Win32::UI::Accessibility::AccessibleObjectFromWindow;
        unsafe {
            OleInitialize(None).unwrap();
            let (_, f, h) = view(None).unwrap();
            let mut a: *mut std::ffi::c_void = std::ptr::null_mut();
            AccessibleObjectFromWindow(list(h), OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut a).unwrap();
            let a = IAccessible::from_raw(a);
            let (n, mut right) = (f.ItemCount(SVGIO_ALLVIEW).unwrap(), 0);
            for n in 1..=n {
                let n = VARIANT::from(n);
                let t = std::time::Instant::now();
                let name = a.get_accName(&n).unwrap().to_string();
                let on = pick(None, &a, &n);
                let took = t.elapsed();
                // The recycle bin and its like have no path.
                let Ok(on) = on else { continue };
                let i: IShellItem = f.GetSelection(false).unwrap().GetItemAt(0).unwrap();
                let shown = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(crate::util::take).unwrap();
                assert_eq!((on.paths.len(), shown), (1, name));
                assert!(took.as_millis() < 500, "{took:?}");
                right += 1;
            }
            println!("{right} of {n} are files");
            let _ = f.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32);
        }
    }
    /// `cargo test -- --ignored --nocapture a_folder_window`: opens one for some seconds, and makes things in it.
    #[test]
    #[ignore]
    fn a_folder_window() {
        unsafe {
            let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
            OleInitialize(None).unwrap();
            let d = std::env::temp_dir().join(format!("vitral-window-{}", std::process::id()));
            std::fs::create_dir_all(d.join("inside")).unwrap();
            // Folders may open with another program, so Explorer is asked for by name.
            const EXPLORER: GUID = GUID::from_u128(0xC08AFD90_F2A1_11D1_8455_00A0C91F3880);
            let w: IWebBrowser2 = CoCreateInstance(&EXPLORER, None, CLSCTX_LOCAL_SERVER).unwrap();
            let no = Some(&VARIANT::default() as *const VARIANT);
            w.Navigate2(&VARIANT::from(d.display().to_string().as_str()), no, no, no, no).unwrap();
            w.SetVisible(VARIANT_TRUE).unwrap();
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).unwrap();
            let find = || {
                (0..all.Count().ok()?).find_map(|i| {
                    let b: IShellBrowser = all.Item(&VARIANT::from(i)).ok()?.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()?;
                    let v = b.QueryActiveShellView().ok()?;
                    (path_of(&v.cast().ok()?).ok()?.file_name() == d.file_name()).then(|| v.GetWindow().ok())?
                })
            };
            let h = (0..40).find_map(|_| {
                wait(200);
                find()
            });
            let h = h.expect("a folder window");
            wait(1200);
            // In front of whatever is open, or the points below would be in that.
            forward(h);
            wait(300);
            let mut r = RECT::default();
            GetWindowRect(list(h), &mut r).unwrap();
            println!("list {:?} {r:?}, its view found: {}", class(list(h)), folder_view(list(h)) == Some(h));
            let row = r.top + 45;
            for (what, p) in [("empty", POINT { x: r.right - 60, y: r.bottom - 60 }), ("item", POINT { x: r.left + 90, y: row })] {
                let t = std::time::Instant::now();
                let ours = class_at(p);
                let quick = t.elapsed();
                let (mut a, mut child, w) = (None, VARIANT::default(), WindowFromPoint(p));
                let _ = AccessibleObjectFromPoint(p, &mut a, &mut child);
                println!("  {p:?} is {} in {}, role {:?}", class(w), class(GetAncestor(w, GA_ROOT)), a.and_then(|a| a.get_accRole(&child).ok()).and_then(|r| i32::try_from(&r).ok()));
                println!("{what}: ours {ours} in {quick:?}, on something {} in {:?}", !matches!(under(p, true), Under::Nothing), t.elapsed());
            }
            let t = std::time::Instant::now();
            println!("{:?} in {:?}", state(Some(h)), t.elapsed());
            let Under::Item(a, n) = under(POINT { x: r.left + 90, y: row }, true) else { panic!("no item") };
            let on = pick(Some(h), &a, &n).unwrap();
            println!("{on:?}");
            assert!(on.dir && on.paths == [d.join("inside").display().to_string()]);
            let to = (POINT { x: r.left + 90, y: row }, Some(h), on.paths);
            assert!(perform(&Cmd::Verb("delete"), &(to.0, to.1, vec!["C:\\else".into()])).is_err());
            println!("shortcut {:?}", perform(&Cmd::Verb("link"), &to));
            wait(700);
            println!("now there: {:?}", std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
            let at = (POINT { x: r.right - 60, y: r.bottom - 60 }, Some(h), vec![]);
            for c in [Cmd::New(New::Folder, "One".into()), Cmd::New(New::File("txt", None), "Two".into()), Cmd::Look(Look::Details), Cmd::Sort(Sort::Date), Cmd::Refresh] {
                println!("{c:?}: {:?}", perform(&c, &at));
                wait(300);
            }
            println!("{:?}", state(Some(h)).map(|s| (s.look, s.sort)));
            println!("{:?}", perform(&Cmd::Windows, &at));
            wait(1500);
            println!("menu of Windows: {:?}", ["#32768", "Microsoft.UI.Content.PopupWindowSiteBridge"].map(|c| FindWindowW(&HSTRING::from(c), None).is_ok_and(|m| IsWindowVisible(m).as_bool())));
            let made = (d.join("One").is_dir(), d.join("Two.txt").is_file());
            let _ = PostMessageW(Some(GetAncestor(h, GA_ROOT)), WM_CLOSE, WPARAM(0), LPARAM(0));
            wait(800);
            let _ = std::fs::remove_dir_all(&d);
            assert_eq!(made, (true, true));
        }
    }
    /// `cargo test -- --ignored --nocapture in_the_islands`: what is picked in every open Home and Gallery.
    #[test]
    #[ignore = "needs a folder window at Home or in the Gallery"]
    fn in_the_islands() {
        unsafe {
            OleInitialize(None).unwrap();
            unsafe extern "system" fn all(h: HWND, to: LPARAM) -> BOOL {
                unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
                true.into()
            }
            let mut found = vec![];
            let mut top = None;
            while let Ok(w) = FindWindowExW(None, top, w!("CabinetWClass"), None) {
                top = Some(w);
                let _ = EnumChildWindows(Some(w), Some(all), LPARAM(&mut found as *mut Vec<HWND> as isize));
            }
            found.retain(|h| class(*h) == "InputSiteWindowClass");
            let views: Vec<HWND> = found.iter().filter_map(|h| island_view(*h)).collect();
            assert!(!views.is_empty());
            for v in views {
                println!("{:?}", view(Some(v)).and_then(|v| picked(&v.1)).map(|p| p.len()));
            }
        }
    }
    /// `cargo test -- --ignored windows_own_menu`: it comes up at that point of the screen, and leaves again.
    #[test]
    #[ignore]
    fn windows_own_menu() {
        unsafe {
            OleInitialize(None).unwrap();
            perform(&Cmd::Windows, &(POINT { x: -900, y: 300 }, None, vec![])).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    }
}

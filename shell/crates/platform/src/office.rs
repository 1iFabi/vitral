//! Microsoft Word and Excel, where they are installed, asked to write a file in another format. They run unseen, and
//! never longer than they may.
use crate::util::{process_path, reg_delete, reg_set_u32, reg_u32, thread};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Word,
    Excel,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// It did not even begin: not installed properly, or not ready to work.
    Absent,
    Password,
    /// It had to be ended.
    Slow,
    /// In its own words.
    Said(String),
}
impl App {
    fn id(self) -> PCWSTR {
        match self {
            App::Word => w!("Word.Application"),
            App::Excel => w!("Excel.Application"),
        }
    }
    fn exe(self) -> &'static str {
        match self {
            App::Word => r"\WINWORD.EXE",
            App::Excel => r"\EXCEL.EXE",
        }
    }
    pub fn installed(self) -> bool {
        unsafe { CLSIDFromProgID(self.id()).is_ok() }
    }
    fn running(self) -> Vec<u32> {
        let (mut b, mut n) = (vec![0u32; 4096], 0);
        unsafe {
            let _ = EnumProcesses(b.as_mut_ptr(), (b.len() * 4) as u32, &mut n);
        }
        b.truncate(n as usize / 4);
        b.retain(|p| process_path(*p).is_some_and(|x| x.to_uppercase().ends_with(self.exe())));
        b
    }
}

/// An object of theirs.
struct Thing(IDispatch);
impl Thing {
    fn ask(&self, name: &str, how: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT> {
        unsafe {
            let (word, mut id) = (HSTRING::from(name), 0);
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(word.as_ptr()), 1, 0, &mut id)?;
            // The last one comes first.
            let mut a: Vec<VARIANT> = args.iter().rev().cloned().collect();
            let mut put = DISPID_PROPERTYPUT;
            let mut p = DISPPARAMS { rgvarg: a.as_mut_ptr(), cArgs: a.len() as u32, ..Default::default() };
            if how == DISPATCH_PROPERTYPUT {
                (p.rgdispidNamedArgs, p.cNamedArgs) = (&mut put, 1);
            }
            let (mut out, mut why) = (VARIANT::default(), EXCEPINFO::default());
            match self.0.Invoke(id, &GUID::zeroed(), 0, how, &p, Some(&mut out), Some(&mut why), None) {
                Err(e) if e.code() == DISP_E_EXCEPTION => {
                    let said = why.bstrDescription.to_string();
                    let code = if why.scode != 0 { HRESULT(why.scode) } else { e.code() };
                    for s in [&mut why.bstrSource, &mut why.bstrDescription, &mut why.bstrHelpFile] {
                        std::mem::ManuallyDrop::drop(s);
                    }
                    Err(Error::new(code, said))
                }
                r => r.map(|_| out),
            }
        }
    }
    fn call(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT> {
        self.ask(name, DISPATCH_METHOD, args)
    }
    fn get(&self, name: &str) -> Result<VARIANT> {
        self.ask(name, DISPATCH_PROPERTYGET, &[])
    }
    fn part(&self, name: &str) -> Result<Thing> {
        Ok(Thing(IDispatch::try_from(&self.get(name)?)?))
    }
    fn set(&self, name: &str, v: impl Into<VARIANT>) -> Result<()> {
        self.ask(name, DISPATCH_PROPERTYPUT, &[v.into()]).map(|_| ())
    }
}

/// The process that was started for us. It ends with Vitral, whatever happens.
struct Held(HANDLE, Option<u32>);
unsafe impl Send for Held {}
impl Held {
    fn new(pid: Option<u32>) -> Option<Held> {
        unsafe {
            let j = CreateJobObjectW(None, None).ok()?;
            let h = Held(j, pid);
            h.bound(true);
            let p = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid?).ok()?;
            let _ = AssignProcessToJobObject(j, p);
            let _ = CloseHandle(p);
            Some(h)
        }
    }
    fn bound(&self, on: bool) {
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if on {
            l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        unsafe {
            let _ = SetInformationJobObject(self.0, JobObjectExtendedLimitInformation, &l as *const _ as _, size_of_val(&l) as u32);
        }
    }
    /// Give it a moment to leave by itself.
    fn gone(&self) -> bool {
        unsafe {
            let Some(p) = self.1.and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()) else { return true };
            let r = WaitForSingleObject(p, 8000) == WAIT_OBJECT_0;
            let _ = CloseHandle(p);
            r
        }
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        // Somebody works in it by now: it is no longer ours.
        if self.1.is_some_and(seen) {
            self.bound(false);
        }
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Whether the user can see a window of it.
fn seen(pid: u32) -> bool {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (want, mut pid) = (&mut *(l.0 as *mut (u32, bool)), 0);
            GetWindowThreadProcessId(h, Some(&mut pid));
            want.1 |= pid == want.0 && IsWindowVisible(h).as_bool();
            BOOL(!want.1 as i32)
        }
    }
    let mut want = (pid, false);
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut want as *mut _ as isize));
    }
    want.1
}

/// Write this file as another, in the format its ending says. Blocks; the original is only read.
pub fn convert(app: App, from: &str, to: &str, limit: Duration) -> std::result::Result<(), Trouble> {
    // One after the other: each is a program of several hundred megabytes.
    static ONE: Mutex<()> = Mutex::new(());
    let _only = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let before = app.running();
    let ((tx, rx), (from, to)) = (channel(), (from.to_string(), to.to_string()));
    let (began, started) = channel();
    thread("office", move || {
        let a = match unsafe { CLSIDFromProgID(app.id()).and_then(|id| CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER)) } {
            Ok(a) => Thing(a),
            Err(_) => return drop(tx.send(Err(Trouble::Absent))),
        };
        let _ = began.send(());
        let done = match app {
            App::Word => word(&a, &from, &to),
            App::Excel => excel(&a, &from, &to),
        };
        let _ = tx.send(done.map_err(|e| match e.code().0 as u32 {
            // Word has a number for it; Excel says so.
            0x800A_1520 => Trouble::Password,
            _ => Trouble::Said(e.message().trim().into()),
        }));
    });
    // The one that was not there before, unless the user has just opened another.
    let held = started.recv_timeout(Duration::from_secs(40)).ok().and_then(|_| {
        let new: Vec<u32> = app.running().into_iter().filter(|p| !before.contains(p) && !seen(*p)).collect();
        Held::new(if let [p] = new[..] { Some(p) } else { None })
    });
    let r = match rx.recv_timeout(limit) {
        Ok(r) => r,
        Err(RecvTimeoutError::Timeout) => Err(Trouble::Slow),
        Err(_) => Err(Trouble::Absent),
    };
    if let Some(h) = held.filter(|_| r != Err(Trouble::Slow)) {
        h.gone();
    }
    r
}
/// Leave, unless the user has opened something in it meanwhile.
fn leave(a: &Thing, open: &str, quit: &[VARIANT]) {
    let left = a.part(open).and_then(|o| i32::try_from(&o.get("Count")?)).unwrap_or(0);
    let _ = if left > 0 { a.set("Visible", true) } else { a.call("Quit", quit).map(|_| ()) };
}
fn word(a: &Thing, from: &str, to: &str) -> Result<()> {
    let work = || {
        a.set("DisplayAlerts", 0)?;
        // No macros, whatever the file says.
        a.set("AutomationSecurity", 3)?;
        // Word tells that a PDF becomes a document, whatever `DisplayAlerts` says, and waits where nobody sees it. This is
        // its own "Don't show this message again", for as long as it opens.
        const NOTICE: &str = "DisableConvertPdfWarning";
        let key = format!(r"Software\Microsoft\Office\{}\Word\Options", BSTR::try_from(&a.get("Version")?)?);
        let was = reg_u32(HKEY_CURRENT_USER, &key, NOTICE);
        let tells = from.to_lowercase().ends_with(".pdf") && was != Some(1);
        if tells {
            let _ = reg_set_u32(HKEY_CURRENT_USER, &key, NOTICE, 1);
        }
        // Without asking how to read it, to be read only, not among the latest. The password is wrong, so that it does
        // not ask for one.
        let d = a.part("Documents")?.call("Open", &[from.into(), false.into(), true.into(), false.into(), "-".into()]);
        match was {
            Some(v) if tells => drop(reg_set_u32(HKEY_CURRENT_USER, &key, NOTICE, v)),
            None if tells => reg_delete(HKEY_CURRENT_USER, &key, NOTICE),
            _ => {}
        }
        let d = Thing(IDispatch::try_from(&d?)?);
        let done = match to.rsplit('.').next() {
            Some("pdf") => d.call("ExportAsFixedFormat", &[to.into(), 17.into()]),
            Some("odt") => d.call("SaveAs2", &[to.into(), 23.into()]),
            Some("rtf") => d.call("SaveAs2", &[to.into(), 6.into()]),
            _ => d.call("SaveAs2", &[to.into(), 16.into()]),
        };
        let _ = d.call("Close", &[0.into()]);
        done.map(|_| ())
    };
    let r = work();
    leave(a, "Documents", &[0.into()]);
    r
}
/// What was not said.
fn missing() -> VARIANT {
    let mut v = VARIANT::default();
    unsafe {
        let v = &mut *v.Anonymous.Anonymous;
        (v.vt, v.Anonymous.scode) = (VT_ERROR, DISP_E_PARAMNOTFOUND.0);
    }
    v
}
fn excel(a: &Thing, from: &str, to: &str) -> Result<()> {
    let work = || {
        a.set("DisplayAlerts", false)?;
        a.set("AutomationSecurity", 3)?;
        // Links to other files stay as they are; to be read only.
        let b = a.part("Workbooks")?.call("Open", &[from.into(), 0.into(), true.into(), missing(), "-".into()])?;
        let b = Thing(IDispatch::try_from(&b)?);
        let done = if to.ends_with(".pdf") { b.call("ExportAsFixedFormat", &[0.into(), to.into()]) } else { b.call("SaveAs", &[to.into(), 51.into()]) };
        let _ = b.call("Close", &[false.into()]);
        done.map(|_| ())
    };
    let r = work();
    leave(a, "Workbooks", &[]);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_process_without_windows_is_not_seen() {
        assert!(!seen(0) && !seen(u32::MAX));
        // And what is not there is no trouble.
        assert!(Held::new(None).is_none());
    }
}

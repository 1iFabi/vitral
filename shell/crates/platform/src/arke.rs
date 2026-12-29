//! Asks Arke, a file manager, what is picked in it. Its documented way in for other programs: a question as JSON in a
//! `WM_COPYDATA`, and the answer as another one before the first returns.
use crate::desktop;
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;

const MARK: usize = 0x454B5241;

thread_local! {
    static ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
    static EAR: Cell<Option<HWND>> = const { Cell::new(None) };
}

pub(crate) fn is(h: HWND) -> bool {
    desktop::class(h) == "ArkeWindow"
}
/// The file picked in the window used last, `None` inside if there is none or its name is being changed. An error if
/// Arke does not answer.
pub(crate) fn picked(h: HWND) -> Result<Option<String>> {
    Ok(read(&ask(h, r#"{"v":1,"cmd":"state"}"#)?))
}
fn read(answer: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(answer).ok()?;
    let active = |v: &serde_json::Value, k: &str| v[k].as_array()?.iter().find(|x| x["active"] == true).cloned();
    let pane = active(&active(&active(&v, "windows")?, "tabs")?, "panes")?;
    let p = pane["selection"][0].as_str().filter(|_| pane.get("rename").is_none())?;
    // A file on a server is an address, which only Arke can read.
    std::path::Path::new(p).is_absolute().then(|| p.into())
}
fn ask(h: HWND, question: &str) -> Result<String> {
    unsafe {
        let ear = match EAR.get() {
            Some(e) => e,
            None => {
                let class = w!("VitralAsksArke");
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: class, ..Default::default() });
                let e = CreateWindowExW(Default::default(), class, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
                EAR.set(Some(e));
                e
            }
        };
        ANSWER.take();
        let c = COPYDATASTRUCT { dwData: MARK, cbData: question.len() as u32, lpData: question.as_ptr() as _ };
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(ear.0 as usize), LPARAM(&c as *const _ as isize), SMTO_ABORTIFHUNG, 500, None);
        ANSWER.take().ok_or_else(|| Error::new(E_FAIL, "Arke does not answer"))
    }
}
unsafe extern "system" fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_COPYDATA && l.0 != 0 {
            let c = &*(l.0 as *const COPYDATASTRUCT);
            if c.dwData == MARK && !c.lpData.is_null() {
                ANSWER.set(Some(String::from_utf8_lossy(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)).into_owned()));
                return LRESULT(1);
            }
        }
        DefWindowProcW(h, m, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_picked() {
        let state = |pane: &str| format!(r#"{{"v":1,"windows":[{{"active":true,"tabs":[{{"active":false,"panes":[]}},{{"active":true,"panes":[{{"active":false,"selection":["C:\\no"]}},{{"active":true,{pane}}}]}}]}}]}}"#);
        assert_eq!(read(&state(r#""selection":["C:\\a b\\ñ.txt","C:\\c"]"#)).as_deref(), Some(r"C:\a b\ñ.txt"));
        assert_eq!(read(&state(r#""selection":["C:\\a"],"rename":{"text":"a"}"#)), None);
        assert_eq!([read(&state(r#""selection":[]"#)), read(&state(r#""selection":["sftp://a/b"]"#)), read(r#"{"v":1,"windows":[]}"#), read("")], [None, None, None, None]);
    }
    /// `cargo test -- --ignored --nocapture arke::tests::asked`: whether something is picked, and how long it takes.
    #[test]
    #[ignore = "needs a window of Arke"]
    fn asked() {
        let h = unsafe { FindWindowW(w!("ArkeWindow"), None) }.unwrap();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            println!("{:?} in {:?}", picked(h).map(|p| p.is_some()), t.elapsed());
        }
    }
}

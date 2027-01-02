//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// At most `limit` bytes. A larger answer is an error. `so_far` hears how many bytes have been read.
/// For anything but 200 the HTTP error is returned without reading the body.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    request("GET", url, "", b"", limit, Mode::Fetch(&mut so_far)).map(|(_, b)| b)
}
/// Only the bytes from one place to another of something large, both of them included.
pub fn piece(url: &str, (from, to): (usize, usize), mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    request("GET", url, &format!("Range: bytes={from}-{to}"), b"", to + 1 - from, Mode::Piece(&mut so_far)).map(|(_, b)| b)
}
/// Any other request: the code and the text of the answer, whatever it says. `head`: one line.
/// A body larger than `LIMIT` is an error whatever the status code.
pub fn send(verb: &str, url: &str, head: &str, body: &[u8]) -> Result<(u32, String)> {
    request(verb, url, head, body, LIMIT, Mode::Send).map(|(c, b)| (c, String::from_utf8_lossy(&b).into_owned()))
}

enum Mode<'a> {
    Fetch(&'a mut dyn FnMut(usize)),
    Piece(&'a mut dyn FnMut(usize)),
    Send,
}
fn request(verb: &str, url: &str, head: &str, body: &[u8], limit: usize, mode: Mode<'_>) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(concat!("Vitral/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, &HSTRING::from(verb), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        let head: Vec<u16> = head.encode_utf16().collect();
        let n = body.len() as u32;
        WinHttpSendRequest(r.0, (!head.is_empty()).then_some(&head[..]), (n > 0).then_some(body.as_ptr() as _), n, n, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        response(code, limit, mode, |b| {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            Ok(n as usize)
        })
    }
}
fn response(code: u32, limit: usize, mut mode: Mode<'_>, mut read: impl FnMut(&mut [u8]) -> Result<usize>) -> Result<(u32, Vec<u8>)> {
    // A server that knows no pieces answers 200 and sends everything.
    if code != 200 && matches!(mode, Mode::Fetch(_)) || code != 206 && matches!(mode, Mode::Piece(_)) {
        return Err(Error::new(status(code), format!("HTTP {code}")));
    }
    let mut out = vec![];
    let mut b = [0u8; 16384];
    loop {
        let n = read(&mut b)?;
        if n == 0 {
            break;
        }
        if n > limit.saturating_sub(out.len()) {
            return Err(Error::new(E_FAIL, format!("HTTP response exceeds the limit of {limit} bytes")));
        }
        out.extend_from_slice(&b[..n]);
        if let Mode::Fetch(so_far) | Mode::Piece(so_far) = &mut mode {
            so_far(out.len());
        }
    }
    Ok((code, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(parts: &'static [&'static [u8]]) -> impl FnMut(&mut [u8]) -> Result<usize> {
        let mut parts = parts.iter();
        move |b| {
            let part = parts.next().expect("unexpected read");
            b[..part.len()].copy_from_slice(part);
            Ok(part.len())
        }
    }
    #[test]
    fn up_to_the_limit() {
        for limit in [5, 6] {
            let mut progress = vec![];
            let (_, b) = response(200, limit, Mode::Fetch(&mut |n| progress.push(n)), blocks(&[b"ab", b"cde", b""])).unwrap();
            assert_eq!(b, b"abcde");
            assert_eq!(progress, [2, 5]);
        }
    }
    #[test]
    fn too_much() {
        for (read, accepted) in [(blocks(&[b"ab", b"cde"]), 2), (blocks(&[b"abcd", b"e"]), 4)] {
            let mut progress = vec![];
            let e = response(200, 4, Mode::Fetch(&mut |n| progress.push(n)), read).unwrap_err();
            assert_eq!(e.code(), E_FAIL);
            assert_eq!(progress, [accepted]);
        }
    }
    #[test]
    fn a_piece_and_nothing_else() {
        let mut never = |_| panic!("unexpected progress");
        assert_eq!(response(200, 9, Mode::Piece(&mut never), |_| panic!("not read")).unwrap_err().code(), status(200));
        assert_eq!(response(206, 9, Mode::Piece(&mut |_| {}), blocks(&[b"ab", b""])).unwrap().1, b"ab");
    }
    #[test]
    fn no_room() {
        let mut never = |_| panic!("unexpected progress");
        assert!(response(200, 0, Mode::Fetch(&mut never), blocks(&[b""])).unwrap().1.is_empty());
        assert_eq!(response(200, 0, Mode::Fetch(&mut never), blocks(&[b"x"])).unwrap_err().code(), E_FAIL);
    }
    #[test]
    fn fetch_keeps_the_http_error() {
        for code in [404, 500] {
            let e = response(code, 0, Mode::Fetch(&mut |_| panic!("unexpected progress")), blocks(&[])).unwrap_err();
            assert_eq!(e.code(), status(code));
            assert_eq!(missing(&e), code == 404);
        }
    }
    #[test]
    fn send_reads_any_answer_within_the_limit() {
        for code in [200, 404, 500] {
            assert_eq!(response(code, 2, Mode::Send, blocks(&[b"ok", b""])).unwrap(), (code, b"ok".to_vec()));
            assert_eq!(response(code, 2, Mode::Send, blocks(&[b"abc"])).unwrap_err().code(), E_FAIL);
        }
    }
}

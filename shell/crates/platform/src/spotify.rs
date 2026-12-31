//! The songs to come. Windows does not know them, so Spotify's own service is asked, with the user's permission.
use crate::util::{sha256, thread};
use crate::{web, Post};
use smooth_core::search::encode;
use smooth_core::spotify::{answer, before, device, found, jump, plays, queue, steps, tokens, Next, Tokens};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

/// Where the browser brings the answer: this computer only.
pub const REDIRECT: &str = "http://127.0.0.1:43879/callback";
const PORT: u16 = 43879;
const SCOPE: &str = "user-read-currently-playing%20user-read-playback-state%20user-modify-playback-state";
const TOKENS: &str = "https://accounts.spotify.com/api/token";
const API: &str = "https://api.spotify.com/v1";

/// It takes a moment to notice that the song is another.
const NOTICE: Duration = Duration::from_millis(600);

pub enum Cmd {
    /// Ask the user, for the app with this client id.
    Link(String),
    Unlink,
    Queue,
    /// Go on to this one, which was at that place of the list.
    Play(usize, String),
    /// One that was heard before: its title and who sings it.
    Again(String, String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    /// The user, or Spotify, said no.
    No,
    /// Nobody answered.
    Silent,
    Premium,
}
pub enum Event {
    /// The page where the user says yes, or something for the program itself.
    Browser(String),
    Linked(Result<bool, Trouble>),
    Queue(Result<Vec<Next>, Trouble>),
}

/// The permission is kept in `file`, readable by this user of Windows only.
pub fn start(file: PathBuf, post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    thread("spotify", move || {
        let mut me = Client { file, client: String::new(), refresh: String::new(), access: None };
        if let Some((c, r)) = std::fs::read(&me.file).ok().and_then(|b| seal(&b, false)).and_then(|b| String::from_utf8(b).ok()).and_then(|t| t.split_once('\n').map(|(a, b)| (a.to_string(), b.to_string()))) {
            (me.client, me.refresh) = (c, r);
            post(Event::Linked(Ok(true)));
        }
        let mut waiting = None;
        while let Some(cmd) = waiting.take().or_else(|| rx.recv().ok()) {
            match cmd {
                Cmd::Link(client) => {
                    let r = me.link(client, &post, &rx, &mut waiting);
                    if waiting.is_none() {
                        post(Event::Linked(r.map(|_| true)));
                    }
                }
                Cmd::Unlink => {
                    me.forget();
                    post(Event::Linked(Ok(false)));
                }
                Cmd::Again(title, artist) => {
                    if let Err(other) = me.again(&title, &artist) {
                        post(Event::Browser(other));
                    }
                    if !me.refresh.is_empty() {
                        me.tell(&post);
                    }
                }
                Cmd::Queue | Cmd::Play(..) if me.refresh.is_empty() => {}
                Cmd::Queue => me.tell(&post),
                Cmd::Play(at, uri) => {
                    match me.play(at, &uri) {
                        Ok(()) => {}
                        Err(t) => post(Event::Queue(Err(t))),
                    }
                    me.tell(&post);
                }
            }
        }
    });
    tx
}

struct Client {
    file: PathBuf,
    client: String,
    refresh: String,
    /// What opens the door, and until when.
    access: Option<(String, Instant)>,
}
impl Client {
    fn forget(&mut self) {
        let _ = std::fs::remove_file(&self.file);
        (self.refresh, self.access) = (String::new(), None);
    }
    fn tell(&mut self, post: &Post<Event>) {
        let r = self.queue();
        let lost = r.is_err() && self.refresh.is_empty();
        post(Event::Queue(r));
        if lost {
            post(Event::Linked(Err(Trouble::No)));
        }
    }
    fn take(&mut self, t: Tokens) {
        if let Some(r) = t.refresh {
            self.refresh = r;
            if let Some(b) = seal(format!("{}\n{}", self.client, self.refresh).as_bytes(), true) {
                let _ = smooth_core::store::write_atomic(&self.file, &b);
            }
        }
        self.access = Some((t.access, Instant::now() + Duration::from_secs(t.seconds.saturating_sub(60))));
    }
    fn link(&mut self, client: String, post: &Post<Event>, rx: &Receiver<Cmd>, other: &mut Option<Cmd>) -> Result<(), Trouble> {
        let door = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| Trouble::Silent)?;
        door.set_nonblocking(true).map_err(|_| Trouble::Silent)?;
        let (secret, state) = (random(48).ok_or(Trouble::Silent)?, random(16).ok_or(Trouble::Silent)?);
        post(Event::Browser(format!(
            "https://accounts.spotify.com/authorize?response_type=code&client_id={client}&scope={SCOPE}&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={}",
            encode(REDIRECT),
            challenge(&secret)
        )));
        let end = Instant::now() + Duration::from_secs(300);
        let code = loop {
            // Starting over, or giving up.
            if let Ok(c @ (Cmd::Link(_) | Cmd::Unlink)) = rx.try_recv() {
                *other = Some(c);
                return Err(Trouble::No);
            }
            if Instant::now() > end {
                return Err(Trouble::Silent);
            }
            let Ok((mut s, _)) = door.accept() else {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            let _ = s.set_nonblocking(false);
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut b = [0u8; 4096];
            let n = s.read(&mut b).unwrap_or(0);
            let a = answer(&String::from_utf8_lossy(&b[..n]), &state);
            let (code, say) = match &a {
                Some(Ok(_)) => ("200 OK", smooth_core::i18n::tr("Spotify is connected. You can close this page.")),
                Some(Err(())) => ("200 OK", smooth_core::i18n::tr("Spotify is not connected. You can close this page.")),
                None => ("404 Not Found", ""),
            };
            let page = format!("<!doctype html><meta charset=utf-8><title>Vitral</title><body style=\"font:18px system-ui;background:#10131c;color:#eee;display:grid;place-items:center;height:90vh\">{say}");
            let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
            match a {
                Some(Ok(code)) => break code,
                Some(Err(())) => return Err(Trouble::No),
                None => {}
            }
        };
        let body = format!("grant_type=authorization_code&code={code}&redirect_uri={}&client_id={client}&code_verifier={secret}", encode(REDIRECT));
        let t = Self::ask_tokens(&body)?;
        self.client = client;
        self.take(t);
        Ok(())
    }
    fn ask_tokens(body: &str) -> Result<Tokens, Trouble> {
        let (code, text) = web::send("POST", TOKENS, "Content-Type: application/x-www-form-urlencoded", body.as_bytes()).map_err(|_| Trouble::Silent)?;
        match code {
            200 => tokens(&text).ok_or(Trouble::Silent),
            400 | 401 | 403 => Err(Trouble::No),
            _ => Err(Trouble::Silent),
        }
    }
    fn call(&mut self, verb: &str, path: &str, body: &str) -> Result<String, Trouble> {
        for again in [true, false] {
            let access = match self.access.clone().filter(|a| a.1 > Instant::now()) {
                Some(a) => a.0,
                None => {
                    match Self::ask_tokens(&format!("grant_type=refresh_token&refresh_token={}&client_id={}", self.refresh, self.client)) {
                        Ok(t) => self.take(t),
                        Err(t) => {
                            if t == Trouble::No {
                                // The permission has been taken back.
                                self.forget();
                            }
                            return Err(t);
                        }
                    }
                    self.access.clone().ok_or(Trouble::Silent)?.0
                }
            };
            let (code, text) = web::send(verb, &format!("{API}{path}"), &format!("Authorization: Bearer {access}\r\nContent-Type: application/json"), body.as_bytes()).map_err(|_| Trouble::Silent)?;
            match code {
                200..=299 => return Ok(text),
                401 if again => self.access = None,
                403 => return Err(Trouble::Premium),
                _ => return Err(Trouble::Silent),
            }
        }
        Err(Trouble::Silent)
    }
    fn queue(&mut self) -> Result<Vec<Next>, Trouble> {
        let t = self.call("GET", "/me/player/queue", "")?;
        // Nothing at all: no player is awake.
        if t.is_empty() { Ok(vec![]) } else { queue(&t).ok_or(Trouble::Silent) }
    }
    /// Play it now and go on with what was to come. If that cannot be, what to open instead.
    fn again(&mut self, title: &str, artist: &str) -> Result<(), String> {
        let name = encode(&format!("{artist} {title}"));
        let look = format!("spotify:search:{name}");
        if self.refresh.is_empty() {
            return Err(look);
        }
        let list = self.call("GET", &format!("/search?type=track&limit=10&q={name}"), "");
        let uri = list.ok().and_then(|t| found(&t, title, artist)).ok_or(look)?;
        let body = before(&uri, &self.queue().unwrap_or_default());
        if self.call("PUT", "/me/player/play", &body).is_err() {
            // Nothing has played for a while, and then it has to be said where.
            let there = self.call("GET", "/me/player/devices", "").ok().and_then(|t| device(&t));
            let done = there.is_some_and(|d| self.call("PUT", &format!("/me/player/play?device_id={d}"), &body).is_ok());
            if !done {
                return Err(uri);
            }
        }
        std::thread::sleep(NOTICE);
        Ok(())
    }
    /// Straight there, without playing what lies between.
    fn play(&mut self, at: usize, uri: &str) -> Result<(), Trouble> {
        let list = self.queue()?;
        if steps(&list, uri, at) == Some(1) {
            self.call("POST", "/me/player/next", "")?;
            std::thread::sleep(NOTICE);
            return Ok(());
        }
        let player = self.call("GET", "/me/player", "")?;
        let mut r = Err(Trouble::Silent);
        for body in jump(&player, &list, uri, at) {
            r = self.call("PUT", "/me/player/play", &body).map(|_| ());
            std::thread::sleep(NOTICE);
            // One that was added by hand is not in the playlist, and then the playlist starts somewhere else.
            if r.is_ok() && self.call("GET", "/me/player/currently-playing", "").ok().and_then(|t| plays(&t)).is_none_or(|u| u == uri) {
                break;
            }
        }
        r
    }
}

/// Small hexadecimal letters nobody can guess.
pub(crate) fn random(n: usize) -> Option<String> {
    let mut b = vec![0u8; n];
    let ok = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    ok.then(|| b.iter().map(|b| format!("{b:02x}")).collect())
}
/// What is shown of a secret beforehand, so that only we can use what it brings.
pub(crate) fn challenge(secret: &str) -> String {
    let sum: Vec<u8> = sha256(secret.as_bytes()).as_bytes().chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    base64url(&sum)
}
fn base64url(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).for_each(|i| s.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    s
}
/// Lock with the key Windows keeps for this user, or open again.
pub(crate) fn seal(b: &[u8], close: bool) -> Option<Vec<u8>> {
    unsafe {
        let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
        let mut to = CRYPT_INTEGER_BLOB::default();
        if close { CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) } else { CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) }.ok()?;
        let v = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `SPOTIFY=…\\spotify.bin`, while no Vitral runs, as the key may be changed. Only looks; plays nothing.
    #[test]
    #[ignore]
    fn what_the_real_one_says() {
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let to = start(std::env::var("SPOTIFY").unwrap().into(), std::sync::Arc::new(move |e| tx.lock().unwrap().send(e).unwrap()));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Linked(Ok(true))));
        to.send(Cmd::Queue).unwrap();
        let Event::Queue(r) = rx.recv_timeout(Duration::from_secs(20)).unwrap() else { panic!() };
        let covers = r.as_ref().map(|v| v.iter().filter(|n| !n.cover.is_empty()).count());
        println!("songs to come: {:?}, with a cover: {covers:?}", r.as_ref().map(|v| v.len()));
    }
    #[test]
    fn the_permission_is_kept_locked() {
        let b = seal(b"client\nsecret", true).unwrap();
        assert!(!b.windows(6).any(|w| w == b"secret"));
        assert_eq!(seal(&b, false).unwrap(), b"client\nsecret");
        assert!(seal(b"rubbish", false).is_none());
        // The example of RFC 7636.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(random(48).unwrap().len() == 96 && random(16) != random(16));
    }
    /// Everything up to Spotify itself: the page that opens, the answer of the browser, and somebody else's answer.
    #[test]
    fn the_browser_brings_the_answer() {
        let (etx, erx) = channel();
        let etx = std::sync::Mutex::new(etx);
        let file = std::env::temp_dir().join(format!("vitral-spotify-{}", std::process::id()));
        let tx = start(file.clone(), std::sync::Arc::new(move |e| etx.lock().unwrap().send(e).unwrap()));
        tx.send(Cmd::Link("id".into())).unwrap();
        let Event::Browser(url) = erx.recv_timeout(Duration::from_secs(5)).unwrap() else { panic!() };
        assert!(url.contains("client_id=id&") && url.contains("127.0.0.1%3A43879%2Fcallback"), "{url}");
        let state = url.split("&state=").nth(1).unwrap().split('&').next().unwrap().to_string();
        let visit = |q: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", PORT)).unwrap();
            write!(s, "GET /callback?{q} HTTP/1.1\r\n\r\n").unwrap();
            let mut t = String::new();
            let _ = s.read_to_string(&mut t);
            t
        };
        assert!(visit("code=1&state=wrong").starts_with("HTTP/1.1 404"));
        assert!(visit(&format!("error=access_denied&state={state}")).starts_with("HTTP/1.1 200"));
        assert!(matches!(erx.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Linked(Err(Trouble::No))));
        assert!(!file.exists());
    }
}

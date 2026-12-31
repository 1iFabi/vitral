//! The call in Discord: who is in it, and being silent. Discord's own program answers on this computer, once the user
//! has said yes there.
use crate::spotify::{challenge, random, seal};
use crate::util::{now, thread};
use crate::{web, Post};
use smooth_core::discord::{ask, deafen, leave, mute, unwrap, volume, wrap, Call, Talk};
use smooth_core::spotify::{tokens, Tokens};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{Owned, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

const TOKENS: &str = "https://discord.com/api/oauth2/token";
const SCOPES: [&str; 4] = ["identify", "rpc", "rpc.voice.read", "rpc.voice.write"];
/// Discord is not running, or went away: when to look again.
const AGAIN: Duration = Duration::from_secs(10);

pub enum Cmd {
    /// Ask the user, for the app with this id.
    Link(String),
    Unlink,
    /// Whether anything of it is on show.
    Want(bool),
    Mute(bool),
    Deafen(bool),
    Leave,
    Volume(String, f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    /// The user, or Discord, said no.
    No,
    /// Nobody answered.
    Silent,
    /// Discord is not running.
    Closed,
    /// The app has no address to come back to, which Discord insists on although nobody goes there.
    Redirect,
}
/// That address.
pub const REDIRECT: &str = "http://127.0.0.1";
pub enum Event {
    Linked(Result<bool, Trouble>),
    Call(Option<Call>),
}

/// Wakes the thread that listens to Discord.
struct Bell(Owned<HANDLE>);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}

pub struct To {
    tx: Sender<Cmd>,
    bell: Arc<Bell>,
}
impl To {
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
        unsafe {
            let _ = SetEvent(*self.bell.0);
        }
    }
}

/// The permission is kept in `file`, readable by this user of Windows only.
pub fn start(file: PathBuf, post: Post<Event>) -> windows::core::Result<To> {
    let (tx, rx) = channel();
    let bell = Arc::new(Bell(unsafe { Owned::new(CreateEventW(None, false, false, None)?) }));
    let to = To { tx, bell: bell.clone() };
    thread("discord", move || {
        let mut me = Client { file, post, rx, bell, client: String::new(), refresh: String::new(), access: None, want: false, asked: None };
        me.remember();
        me.run();
    });
    Ok(to)
}

/// Why a conversation ended.
enum End {
    Trouble(Trouble),
    /// The user wants something else now.
    Other,
}
impl From<windows::core::Error> for End {
    fn from(_: windows::core::Error) -> End {
        End::Trouble(Trouble::Closed)
    }
}

struct Client {
    file: PathBuf,
    post: Post<Event>,
    rx: Receiver<Cmd>,
    bell: Arc<Bell>,
    client: String,
    refresh: String,
    /// What opens the door, and until when.
    access: Option<(String, i64)>,
    want: bool,
    /// The app the user is being asked for.
    asked: Option<String>,
}
impl Client {
    fn remember(&mut self) {
        let Some(t) = std::fs::read(&self.file).ok().and_then(|b| seal(&b, false)).and_then(|b| String::from_utf8(b).ok()) else { return };
        if let [client, refresh, access, until] = t.split('\n').collect::<Vec<_>>()[..] {
            (self.client, self.refresh) = (client.into(), refresh.into());
            self.access = Some((access.into(), until.parse().unwrap_or(0)));
            (self.post)(Event::Linked(Ok(true)));
        }
    }
    fn forget(&mut self) {
        let _ = std::fs::remove_file(&self.file);
        (self.refresh, self.access) = (String::new(), None);
    }
    fn take(&mut self, t: Tokens) {
        self.refresh = t.refresh.unwrap_or(std::mem::take(&mut self.refresh));
        let until = now() + t.seconds.saturating_sub(300) as i64;
        if let Some(b) = seal(format!("{}\n{}\n{}\n{until}", self.client, self.refresh, t.access).as_bytes(), true) {
            let _ = smooth_core::store::write_atomic(&self.file, &b);
        }
        self.access = Some((t.access, until));
    }
    /// What can be done without Discord. Whether it changes who we talk to.
    fn note(&mut self, c: &Cmd) -> bool {
        match c {
            Cmd::Link(id) => self.asked = Some(id.clone()),
            Cmd::Unlink => {
                self.asked = None;
                self.forget();
                (self.post)(Event::Linked(Ok(false)));
            }
            Cmd::Want(on) => {
                self.want = *on;
                return !on;
            }
            _ => return false,
        }
        true
    }
    fn run(&mut self) {
        loop {
            if self.asked.is_none() && (!self.want || self.refresh.is_empty()) {
                let Ok(c) = self.rx.recv() else { return };
                self.note(&c);
                continue;
            }
            let end = self.talk();
            (self.post)(Event::Call(None));
            let End::Trouble(t) = end else { continue };
            if self.asked.take().is_some() || t == Trouble::No {
                (self.post)(Event::Linked(Err(t)));
            }
            match self.rx.recv_timeout(AGAIN) {
                Ok(c) => {
                    self.note(&c);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    }
    /// One conversation, until somebody ends it.
    fn talk(&mut self) -> End {
        match self.enter().and_then(|(mut pipe, me)| {
            let (mut talk, first) = Talk::begin(&me);
            for v in first {
                pipe.say(1, &v)?;
            }
            loop {
                match pipe.listen(INFINITE)? {
                    Heard::Bell => {
                        for c in self.rx.try_iter().collect::<Vec<_>>() {
                            let v = match &c {
                                Cmd::Mute(on) => mute(*on),
                                Cmd::Deafen(on) => deafen(*on),
                                Cmd::Leave => leave(),
                                Cmd::Volume(id, v) => volume(id, *v),
                                c if self.note(c) => return Err(End::Other),
                                _ => continue,
                            };
                            pipe.say(1, &v)?;
                        }
                    }
                    Heard::Message(v) => {
                        let was = talk.call.clone();
                        for v in talk.hear(&v) {
                            pipe.say(1, &v)?;
                        }
                        if talk.call != was {
                            (self.post)(Event::Call(talk.call.clone()));
                        }
                    }
                    Heard::Nothing => {}
                }
            }
        }) {
            Ok(never) => never,
            Err(e) => e,
        }
    }
    /// The answer to `cmd`. Meanwhile the user may change their mind.
    fn answer(&mut self, pipe: &mut Pipe, cmd: &str, wait: u32) -> Result<Value, End> {
        loop {
            match pipe.listen(wait)? {
                Heard::Bell => {
                    for c in self.rx.try_iter().collect::<Vec<_>>() {
                        if self.note(&c) {
                            return Err(End::Other);
                        }
                    }
                }
                Heard::Nothing => return Err(End::Trouble(Trouble::Silent)),
                Heard::Message(v) if v["evt"] == "ERROR" => {
                    let why = v["data"]["message"].as_str().unwrap_or_default();
                    return Err(End::Trouble(if why.contains("redirect_uri") { Trouble::Redirect } else { Trouble::No }));
                }
                Heard::Message(v) if v["cmd"] == cmd => return Ok(v["data"].clone()),
                Heard::Message(_) => {}
            }
        }
    }
    /// Through the door: the pipe, and whose Discord it is.
    fn enter(&mut self) -> Result<(Pipe, String), End> {
        const SOON: u32 = 15_000;
        let id = self.asked.clone().unwrap_or(self.client.clone());
        let mut pipe = Pipe::open(self.bell.clone())?;
        pipe.say(0, &json!({ "v": 1, "client_id": id }))?;
        self.answer(&mut pipe, "DISPATCH", SOON)?;
        if self.asked.is_some() {
            let secret = random(48).ok_or(End::Trouble(Trouble::Silent))?;
            pipe.say(1, &ask("AUTHORIZE", json!({ "client_id": id, "scopes": SCOPES, "code_challenge": challenge(&secret), "code_challenge_method": "S256" })))?;
            let code = self.answer(&mut pipe, "AUTHORIZE", 300_000)?["code"].as_str().unwrap_or_default().to_string();
            if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(End::Trouble(Trouble::No));
            }
            let t = ask_tokens(&format!("grant_type=authorization_code&code={code}&client_id={id}&code_verifier={secret}")).map_err(End::Trouble)?;
            self.client = id;
            self.take(t);
        }
        for again in [true, false] {
            if self.access.as_ref().is_none_or(|a| a.1 < now()) {
                match ask_tokens(&format!("grant_type=refresh_token&refresh_token={}&client_id={}", self.refresh, self.client)) {
                    Ok(t) => self.take(t),
                    Err(t) => {
                        if t == Trouble::No {
                            // The permission has been taken back.
                            self.forget();
                        }
                        return Err(End::Trouble(t));
                    }
                }
            }
            pipe.say(1, &ask("AUTHENTICATE", json!({ "access_token": self.access.as_ref().map(|a| &a.0) })))?;
            match self.answer(&mut pipe, "AUTHENTICATE", SOON) {
                Ok(d) => {
                    if self.asked.take().is_some() {
                        (self.post)(Event::Linked(Ok(true)));
                    }
                    return Ok((pipe, d["user"]["id"].as_str().unwrap_or_default().into()));
                }
                Err(End::Trouble(Trouble::No)) if again => self.access = None,
                Err(End::Trouble(Trouble::No)) => {
                    self.forget();
                    return Err(End::Trouble(Trouble::No));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }
}
fn ask_tokens(body: &str) -> Result<Tokens, Trouble> {
    let (code, text) = web::send("POST", TOKENS, "Content-Type: application/x-www-form-urlencoded", body.as_bytes()).map_err(|_| Trouble::Silent)?;
    match code {
        200 => tokens(&text).ok_or(Trouble::Silent),
        400 | 401 | 403 => Err(Trouble::No),
        _ => Err(Trouble::Silent),
    }
}

enum Heard {
    Message(Value),
    Bell,
    Nothing,
}
/// Discord's end of it. Reading goes on in the background, or nothing could be said in the meantime.
struct Pipe {
    file: Owned<HANDLE>,
    bell: Arc<Bell>,
    came: Owned<HANDLE>,
    went: Owned<HANDLE>,
    /// Windows writes to these while a read is under way.
    reading: Option<Box<(OVERLAPPED, [u8; 4096])>>,
    bytes: Vec<u8>,
}
impl Pipe {
    fn open(bell: Arc<Bell>) -> windows::core::Result<Pipe> {
        Self::open_as(if cfg!(test) { "vitral-test-ipc" } else { "discord-ipc" }, bell)
    }
    fn open_as(name: &str, bell: Arc<Bell>) -> windows::core::Result<Pipe> {
        let mut r = Err(ERROR_FILE_NOT_FOUND.into());
        for n in 0..10 {
            // Whoever answers may know who we are, but not act for us.
            let how = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            r = unsafe { CreateFileW(&HSTRING::from(format!(r"\\.\pipe\{name}-{n}")), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, how, None) };
            if r.is_ok() {
                break;
            }
        }
        unsafe {
            let file = Owned::new(r?);
            Ok(Pipe { file, bell, came: Owned::new(CreateEventW(None, true, false, None)?), went: Owned::new(CreateEventW(None, true, false, None)?), reading: None, bytes: vec![] })
        }
    }
    fn say(&mut self, kind: u32, v: &Value) -> windows::core::Result<()> {
        let b = wrap(kind, v);
        let mut o = OVERLAPPED { hEvent: *self.went, ..Default::default() };
        let mut n = 0;
        unsafe {
            if let Err(e) = WriteFile(*self.file, Some(&b), None, Some(&mut o)) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(e);
                }
            }
            if WaitForSingleObject(*self.went, 5000) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(*self.file, Some(&o));
            }
            GetOverlappedResult(*self.file, &o, &mut n, true)
        }
    }
    /// The next message, or the bell, for at most so many milliseconds.
    fn listen(&mut self, wait: u32) -> windows::core::Result<Heard> {
        loop {
            match unwrap(&mut self.bytes) {
                Err(()) => return Err(ERROR_INVALID_DATA.into()),
                Ok(Some((1, v))) => return Ok(Heard::Message(v)),
                // It hangs up right after saying why: there is no such app, for example.
                Ok(Some((2, v))) => return Ok(Heard::Message(json!({ "evt": "ERROR", "data": v }))),
                Ok(Some((3, v))) => {
                    self.say(4, &v)?;
                    continue;
                }
                Ok(Some(_)) => continue,
                Ok(None) => {}
            }
            unsafe {
                if self.reading.is_none() {
                    ResetEvent(*self.came)?;
                    let r = self.reading.insert(Box::new((OVERLAPPED { hEvent: *self.came, ..Default::default() }, [0; 4096])));
                    let (o, b) = &mut **r;
                    if let Err(e) = ReadFile(*self.file, Some(&mut b[..]), None, Some(o)) {
                        if e.code() != ERROR_IO_PENDING.to_hresult() {
                            self.reading = None;
                            return Err(e);
                        }
                    }
                }
                match WaitForMultipleObjects(&[*self.came, *self.bell.0], false, wait) {
                    WAIT_OBJECT_0 => {
                        let Some(r) = self.reading.take() else { continue };
                        let mut n = 0;
                        GetOverlappedResult(*self.file, &r.0, &mut n, false)?;
                        self.bytes.extend_from_slice(&r.1[..n as usize]);
                    }
                    WAIT_TIMEOUT => return Ok(Heard::Nothing),
                    WAIT_FAILED => return Err(windows::core::Error::from_thread()),
                    _ => return Ok(Heard::Bell),
                }
            }
        }
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        if let Some(r) = &self.reading {
            unsafe {
                let _ = CancelIoEx(*self.file, Some(&r.0));
                // Until Windows has let go of the memory.
                let _ = GetOverlappedResult(*self.file, &r.0, &mut 0, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(name: *const u16, open: u32, mode: u32, most: u32, out: u32, input: u32, wait: u32, who: *const u8) -> RawHandle;
        fn ConnectNamedPipe(pipe: RawHandle, o: *const u8) -> i32;
    }
    /// What Discord does, as its documentation tells it.
    struct Fake(File, Vec<u8>);
    impl Fake {
        fn new() -> Fake {
            let name = HSTRING::from(r"\\.\pipe\vitral-test-ipc-0");
            Fake(unsafe { File::from_raw_handle(CreateNamedPipeW(name.as_ptr(), 3, 0, 1, 4096, 4096, 0, std::ptr::null())) }, vec![])
        }
        fn wait(&self) {
            unsafe { ConnectNamedPipe(self.0.as_raw_handle(), std::ptr::null()) };
        }
        fn hear(&mut self) -> (u32, Value) {
            loop {
                if let Some(m) = unwrap(&mut self.1).unwrap() {
                    return m;
                }
                let mut b = [0; 512];
                let n = self.0.read(&mut b).unwrap();
                self.1.extend(&b[..n]);
            }
        }
        fn say(&mut self, kind: u32, v: Value) {
            self.0.write_all(&wrap(kind, &v)).unwrap();
        }
    }
    const SOON: Duration = Duration::from_secs(20);

    #[test]
    fn a_conversation_through_the_pipe() {
        let file = std::env::temp_dir().join(format!("vitral-discord-{}.bin", std::process::id()));
        std::fs::write(&file, seal(format!("77\nr\ntoken\n{}", now() + 9999).as_bytes(), true).unwrap()).unwrap();
        let mut d = Fake::new();
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let to = start(file.clone(), Arc::new(move |e| drop(tx.lock().unwrap().send(e)))).unwrap();
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Linked(Ok(true)))));
        to.send(Cmd::Want(true));
        d.wait();
        assert_eq!(d.hear(), (0, json!({ "v": 1, "client_id": "77" })));
        d.say(1, json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }));
        let (_, v) = d.hear();
        assert_eq!((&v["cmd"], &v["args"]["access_token"]), (&json!("AUTHENTICATE"), &json!("token")));
        d.say(1, json!({ "cmd": "AUTHENTICATE", "evt": null, "data": { "user": { "id": "1" } } }));
        for _ in 0..4 {
            d.hear();
        }
        d.say(3, json!(5));
        assert_eq!(d.hear(), (4, json!(5)));
        // Longer than one read.
        let people: Vec<_> = (1..60).map(|n| json!({ "nick": format!("Person {n}"), "voice_state": {}, "user": { "id": n.to_string(), "username": "u" } })).collect();
        d.say(1, json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "evt": null, "data": { "id": "5", "name": "Sala", "voice_states": people } }));
        let Ok(Event::Call(Some(c))) = rx.recv_timeout(SOON) else { panic!("no call") };
        assert_eq!((c.people.len(), c.others().len()), (59, 58));
        for _ in 0..5 {
            assert_eq!(d.hear().1["cmd"], "SUBSCRIBE");
        }
        // Said while a read is under way.
        to.send(Cmd::Mute(true));
        assert_eq!(d.hear().1["args"], json!({ "mute": true }));
        d.say(1, json!({ "cmd": "SET_VOICE_SETTINGS", "evt": null, "data": { "mute": true, "deaf": false } }));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Call(Some(c))) if c.muted));
        to.send(Cmd::Want(false));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Call(None))));
        drop(d);

        // There is no such app.
        let mut d = Fake::new();
        to.send(Cmd::Link("88".into()));
        d.wait();
        assert_eq!(d.hear().1["client_id"], "88");
        d.say(2, json!({ "code": 4000, "message": "Invalid Client ID" }));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Call(None))));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Linked(Err(Trouble::No)))));
        drop(d);

        // It has no address to come back to.
        let mut d = Fake::new();
        to.send(Cmd::Link("99".into()));
        d.wait();
        d.hear();
        d.say(1, json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }));
        assert_eq!(d.hear().1["cmd"], "AUTHORIZE");
        d.say(1, json!({ "cmd": "AUTHORIZE", "evt": "ERROR", "data": { "code": 5000, "message": "OAuth2 Error: invalid_request: Missing \"redirect_uri\" in request." } }));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Call(None))));
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Linked(Err(Trouble::Redirect)))));
        let _ = std::fs::remove_file(file);
    }
}

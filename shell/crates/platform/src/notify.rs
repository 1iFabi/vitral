//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::util::{reg_bytes, reg_delete, reg_keys, reg_set_text, reg_set_u32, reg_text, reg_u32};
use crate::Post;
use vitral_core::toast::{face, lines, link, Face};
use std::collections::HashSet;
use std::ffi::CStr;
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    pub link: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The apps that sent some lately, as id and name, the latest first.
    Senders(Vec<(String, String)>),
    /// Whether Windows lets us read them.
    Access(bool),
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    /// Look more often: a sound should not come long after its message.
    Often(bool),
    Remove(u32),
    Clear,
}

/// Where Windows keeps what it knows about each program that sends notifications.
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
/// How many of the latest senders are looked at; only those that are open are offered.
const SENDERS: usize = 40;

fn senders() -> Vec<(String, String)> {
    let last = |id: &String| reg_bytes(HKEY_CURRENT_USER, &format!(r"{SETTINGS}\{id}"), "LastNotificationAddedTime").and_then(|b| Some(u64::from_le_bytes(b.try_into().ok()?)));
    // Windows makes up an id for every program with a balloon; those reach us from the tray, under their real one.
    let mut v: Vec<_> = reg_keys(HKEY_CURRENT_USER, SETTINGS).into_iter().filter(|id| !id.starts_with("NotifyIconGeneratedAumid") && !id.starts_with("Windows.")).filter_map(|id| Some((last(&id)?, id))).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().map(|(_, id)| (crate::apps::sender_name(&id), id)).filter(|(name, _)| !name.is_empty()).map(|(name, id)| (id, name)).take(SENDERS).collect()
}

/// What the ids of the Snipping Tool begin with.
pub const SNIPPING: &str = "Microsoft.ScreenSketch_";
/// The warnings of Windows itself, alarms, and calls of the phone: there is something to press in them.
const KEPT: [&str; 3] = ["Windows.", "Microsoft.WindowsAlarms_", "Microsoft.YourPhone_"];
/// What the pill shows, Windows need not show in its corner as well. It still plays its sound and keeps the notification
/// in its list. A mark of our own beside the setting of Windows says that it was us, so that it can be given back whatever
/// happens to this process.
pub fn hide_banners(hide: impl Fn(&str) -> bool) {
    hide_in(SETTINGS, hide);
}
// shortcut: only the ids without a backslash, a few old programs have their path as one; go through the keys below when somebody meets it.
fn hide_in(settings: &str, hide: impl Fn(&str) -> bool) {
    const BANNER: &str = "ShowBanner";
    const OURS: &str = "HiddenByVitral";
    // That one is known before its first notification.
    for id in reg_keys(HKEY_CURRENT_USER, settings).into_iter().chain([format!("{SNIPPING}8wekyb3d8bbwe!App")]) {
        let key = format!(r"{settings}\{id}");
        let shown = reg_u32(HKEY_CURRENT_USER, &key, BANNER) != Some(0);
        let ours = reg_u32(HKEY_CURRENT_USER, &key, OURS).is_some();
        match (hide(&id) && !KEPT.iter().any(|k| id.starts_with(k)), ours, shown) {
            // With the mark first, a banner is never hidden without anybody knowing why.
            (true, false, true) => {
                if reg_set_u32(HKEY_CURRENT_USER, &key, OURS, 1).is_ok() {
                    let _ = reg_set_u32(HKEY_CURRENT_USER, &key, BANNER, 0);
                }
            }
            (false, true, false) => {
                reg_delete(HKEY_CURRENT_USER, &key, BANNER);
                reg_delete(HKEY_CURRENT_USER, &key, OURS);
            }
            // Hidden or shown by the user, in the settings of Windows: that stays.
            _ => {}
        }
    }
}

/// Windows plays no sound for these apps, and again its own for all others that we have silenced before. As above, a mark
/// says that it was us. It holds what there was.
pub fn silence(ids: &[&str]) {
    silence_in(SETTINGS, ids);
}
fn silence_in(settings: &str, ids: &[&str]) {
    const SOUND: &str = "SoundFile";
    const OURS: &str = "SoundBeforeVitral";
    const NOTHING: &str = "-";
    for id in reg_keys(HKEY_CURRENT_USER, settings) {
        let key = format!(r"{settings}\{id}");
        let (now, before) = (reg_text(HKEY_CURRENT_USER, &key, SOUND), reg_text(HKEY_CURRENT_USER, &key, OURS));
        let silent = now.as_deref() == Some("");
        match (ids.contains(&id.as_str()), before) {
            (true, None) if !silent => {
                if reg_set_text(HKEY_CURRENT_USER, &key, OURS, now.as_deref().unwrap_or(NOTHING)).is_ok() {
                    let _ = reg_set_text(HKEY_CURRENT_USER, &key, SOUND, "");
                }
            }
            (false, Some(was)) => {
                // Unless the user has chosen another in the meantime.
                if silent && was == NOTHING {
                    reg_delete(HKEY_CURRENT_USER, &key, SOUND);
                } else if silent {
                    let _ = reg_set_text(HKEY_CURRENT_USER, &key, SOUND, &was);
                }
                reg_delete(HKEY_CURRENT_USER, &key, OURS);
            }
            _ => {}
        }
    }
}
/// Play a wave file, and nothing if that does not work.
pub fn play(wave: &'static [u8]) {
    unsafe {
        let _ = PlaySoundW(PCWSTR(wave.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Read them from the list that Windows itself keeps. The official way to the words of a notification brings
/// some builds of Windows 11 down, along with whoever asked, as soon as there are three of them. It also leaves
/// out the pictures. `None` when the list cannot be read or looks different than expected. `known` are those
/// from the last time.
fn read(ids: &[u32], known: &[Note]) -> Option<Vec<Note>> {
    const ONE: &CStr = c"SELECT n.Payload, h.PrimaryId, n.ArrivalTime FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Id = ?1 ORDER BY n.ArrivalTime DESC LIMIT 1";
    let dir = std::env::var_os("LOCALAPPDATA")?;
    let db = Db::open(&Path::new(&dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))?;
    let mut out = vec![];
    for id in ids {
        let Some([xml, sender, at]) = db.rows(ONE, *id as i64)?.pop().and_then(|r| <[String; 3]>::try_from(r).ok()) else { continue };
        let mut lines = lines(&xml);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        out.push(Note {
            id: *id,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| crate::apps::sender_name(&sender), |n| n.app.clone()),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / 10_000_000 - 11_644_473_600,
            face: face(&xml),
            link: link(&xml),
        });
    }
    Some(out)
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
        face: None,
        link: None,
    })
}

/// A program that shows a notification again gives it another number, and so does the phone that says the same as the PC.
fn same(a: &Note, b: &Note) -> bool {
    a.title == b.title && a.body == b.body
}
/// For this long, what was put away and comes back word for word stays away.
const AWAY: Duration = Duration::from_secs(120);
/// Two of the same from different programs, this many seconds apart, are one.
const TWICE: i64 = 120;

/// What was told and what was put away.
#[derive(Default)]
struct Told {
    /// Every number there has been. `None` before the first look: what was there before we started is not news.
    seen: Option<HashSet<u32>>,
    /// Numbers that are not shown any more, even if Windows still has them.
    gone: HashSet<u32>,
    away: Vec<(Note, Instant)>,
    last: Vec<Note>,
}
impl Told {
    /// The user has put this one away. Says which numbers go with it.
    fn remove(&mut self, id: u32, now: Instant) -> Vec<u32> {
        self.gone.insert(id);
        let Some(n) = self.last.iter().find(|n| n.id == id).cloned() else { return vec![id] };
        let ids: Vec<u32> = self.last.iter().filter(|m| m.id == id || same(m, &n)).map(|m| m.id).collect();
        self.gone.extend(&ids);
        self.last.retain(|m| !ids.contains(&m.id));
        self.away.push((n, now));
        ids
    }
    fn clear(&mut self, now: Instant) {
        self.gone.extend(self.last.iter().map(|n| n.id));
        self.away.extend(self.last.drain(..).map(|n| (n, now)));
    }
    /// What there is to show of `all`, the latest first, which of it is news, and what came back and should go again.
    fn look(&mut self, all: Vec<Note>, now: Instant) -> (Vec<Note>, Vec<u32>, Vec<u32>) {
        self.away.retain(|a| now.duration_since(a.1) < AWAY);
        let back: Vec<u32> = all.iter().filter(|n| !self.gone.contains(&n.id) && self.seen.as_ref().is_some_and(|s| !s.contains(&n.id)) && self.away.iter().any(|a| a.0.aumid == n.aumid && same(&a.0, n))).map(|n| n.id).collect();
        self.gone.extend(&back);
        let here: HashSet<u32> = all.iter().map(|n| n.id).collect();
        let list: Vec<Note> = all.into_iter().filter(|n| !self.gone.contains(&n.id)).collect();
        // One that took the place of another with the same words was told already.
        let again = |n: &Note| self.last.iter().any(|m| m.aumid == n.aumid && same(m, n) && !here.contains(&m.id));
        let new = self.seen.as_ref().map_or(vec![], |s| list.iter().filter(|n| !s.contains(&n.id) && !again(n)).map(|n| n.id).collect());
        self.seen.get_or_insert_default().extend(&here);
        self.last.clone_from(&list);
        (list, new, back)
    }
}
/// Without those that another program has said already; the latest come first.
fn once(list: &[Note]) -> Vec<Note> {
    let said = |i: usize, n: &Note| list[i + 1..].iter().any(|m| m.aumid != n.aumid && same(m, n) && n.at - m.at <= TWICE);
    list.iter().enumerate().filter(|(i, n)| !said(*i, n)).map(|(_, n)| n.clone()).collect()
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        post(Event::Senders(senders()));
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Access(false)) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        let mut open = allowed(l.GetAccessStatus()) || allowed(l.RequestAccessAsync().and_then(|a| a.join()));
        post(Event::Access(open));
        let (mut told, mut shown) = (Told::default(), Vec::<Note>::new());
        // What there was at the last look, words or not.
        let (mut looked, mut late): (Vec<u32>, u32) = (vec![], 0);
        let mut every = 1500;
        loop {
            // The change event only works for packaged apps, so look every now and then.
            // One look costs well under a millisecond when nothing changed.
            match rx.recv_timeout(Duration::from_millis(every)) {
                Ok(Cmd::Remove(id)) => {
                    for id in told.remove(id, Instant::now()) {
                        let _ = l.RemoveNotification(id);
                    }
                    shown = once(&told.last);
                }
                Ok(Cmd::Clear) => {
                    told.clear(Instant::now());
                    shown.clear();
                    let _ = l.ClearNotifications();
                }
                Ok(Cmd::Often(yes)) => every = if yes { 400 } else { 1500 },
                Ok(Cmd::Look) | Err(RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            let yes = allowed(l.GetAccessStatus());
            if yes != open {
                open = yes;
                post(Event::Access(open));
            }
            if !open {
                continue;
            }
            let Ok(list) = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()) else { continue };
            let ids: Vec<u32> = (&list).into_iter().filter_map(|n| n.Id().ok()).collect();
            if told.seen.is_some() && ids.len() == looked.len() && ids.iter().all(|i| looked.contains(i)) {
                continue;
            }
            let mut now = match read(&ids, &told.last) {
                Some(v) => v,
                None if late < 5 => {
                    late += 1;
                    continue;
                }
                None => list.into_iter().filter_map(|n| ask(&n).ok()).collect(),
            };
            // One that is not written down yet is there the next time. If it never is, that is that.
            late = if now.len() < ids.len() && late < 5 { late + 1 } else { 0 };
            looked = if late == 0 { ids } else { vec![] };
            now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
            now.sort_by_key(|n| std::cmp::Reverse(n.at));
            let (now, new, back) = told.look(now, Instant::now());
            for id in back {
                let _ = l.RemoveNotification(id);
            }
            let now = once(&now);
            if now != shown {
                shown.clone_from(&now);
                post(Event::All(now, new));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    const NONE: [u32; 0] = [];
    fn note(id: u32, from: &str, body: &str) -> Note {
        Note { id, app: from.into(), aumid: from.into(), title: "Ana".into(), body: body.into(), at: id as i64, face: None, link: None }
    }
    fn ids(v: &[Note]) -> Vec<u32> {
        v.iter().map(|n| n.id).collect()
    }
    #[test]
    fn a_hidden_banner_comes_back() {
        let root = format!(r"Software\VitralTestBanner{}", std::process::id());
        let key = |id: &str| format!(r"{root}\{id}");
        let banner = |id: &str| reg_u32(HKEY_CURRENT_USER, &key(id), "ShowBanner");
        let all = || ["chat", "muted", "off", "Windows.Defender.SecurityCenter"].map(banner);
        for id in ["chat", "muted", "Windows.Defender.SecurityCenter"] {
            reg_set_u32(HKEY_CURRENT_USER, &key(id), "x", 1).unwrap();
        }
        reg_set_u32(HKEY_CURRENT_USER, &key("off"), "ShowBanner", 0).unwrap();
        hide_in(&root, |id| id != "muted");
        let hidden = all();
        hide_in(&root, |id| id != "muted");
        let again = all();
        hide_in(&root, |_| false);
        let back = all();
        // Wanted back by the user, in the settings of Windows: not hidden once more.
        hide_in(&root, |id| id == "chat");
        reg_set_u32(HKEY_CURRENT_USER, &key("chat"), "ShowBanner", 1).unwrap();
        hide_in(&root, |id| id == "chat");
        let wanted = banner("chat");
        crate::util::reg_delete_tree(HKEY_CURRENT_USER, &root);
        assert_eq!(hidden, [Some(0), None, Some(0), None]);
        assert_eq!(again, hidden);
        assert_eq!(back, [None, None, Some(0), None], "what the user had hidden stays hidden");
        assert_eq!(wanted, Some(1));
    }
    #[test]
    fn a_silenced_app_gets_its_sound_back() {
        let root = format!(r"Software\VitralTest{}", std::process::id());
        let key = |id: &str| format!(r"{root}\{id}");
        let sound = |id: &str| reg_text(HKEY_CURRENT_USER, &key(id), "SoundFile");
        reg_set_u32(HKEY_CURRENT_USER, &key("plain"), "x", 1).unwrap();
        reg_set_text(HKEY_CURRENT_USER, &key("own"), "SoundFile", "ding.wav").unwrap();
        reg_set_text(HKEY_CURRENT_USER, &key("quiet"), "SoundFile", "").unwrap();
        for _ in 0..2 {
            silence_in(&root, &["plain", "own", "quiet", "not there"]);
            assert_eq!((sound("plain"), sound("own"), sound("quiet")), (Some("".into()), Some("".into()), Some("".into())));
        }
        silence_in(&root, &["own"]);
        assert_eq!((sound("plain"), sound("own")), (None, Some("".into())));
        silence_in(&root, &[]);
        // What the user had silenced stays silent.
        let all = (sound("plain"), sound("own"), sound("quiet"));
        let left = reg_text(HKEY_CURRENT_USER, &key("own"), "SoundBeforeVitral");
        crate::util::reg_delete_tree(HKEY_CURRENT_USER, &root);
        assert_eq!((all, left), ((None, Some("ding.wav".into()), Some("".into())), None));
    }
    #[test]
    fn what_is_put_away_stays_away() {
        let (mut t, now) = (Told::default(), Instant::now());
        let (a, b) = (note(1, "chat", "hi"), note(2, "chat", "there"));
        assert_eq!(t.look(vec![a.clone()], now).1, NONE, "it was there before us");
        assert_eq!(t.look(vec![b.clone(), a.clone()], now).1, [2]);
        // Shown again by its program, under another number.
        assert_eq!(t.look(vec![note(3, "chat", "there"), a.clone()], now).1, NONE);
        assert_eq!(t.remove(3, now), [3]);
        // Windows still has it, or its program shows it once more.
        let (list, new, back) = t.look(vec![note(4, "chat", "there"), note(3, "chat", "there"), a.clone()], now);
        assert_eq!((ids(&list), new, back), (vec![1], NONE.to_vec(), vec![4]));
        // One that Windows left out for a moment is not news.
        assert_eq!(ids(&t.look(vec![], now).0), NONE);
        assert_eq!(t.look(vec![a.clone()], now).1, NONE);
        // Later the same words are a message like any other.
        assert_eq!(t.look(vec![note(5, "chat", "there"), a], now + AWAY).1, [5]);
        t.clear(now);
        assert_eq!(ids(&t.look(vec![note(5, "chat", "there")], now).0), NONE);
    }
    #[test]
    fn twice_the_same_is_two_messages_but_the_phone_repeats() {
        let (mut t, now) = (Told::default(), Instant::now());
        t.look(vec![], now);
        assert_eq!(t.look(vec![note(1, "chat", "ok")], now).1, [1]);
        assert_eq!(t.look(vec![note(2, "chat", "ok"), note(1, "chat", "ok")], now).1, [2]);
        let all = vec![note(3, "phone", "ok"), note(2, "chat", "ok"), note(1, "chat", "ok")];
        let list = t.look(all, now).0;
        assert_eq!(ids(&once(&list)), [2, 1]);
        assert_eq!(t.remove(2, now), [3, 2, 1]);
    }
}

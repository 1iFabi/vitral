//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// The title or the cover of the player with this key changed.
    Song(u64),
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the next app that has something to play.
    Other,
    /// Follow this one.
    Follow(u64),
    Players,
    Preview(u64, Button),
    /// Time to look at Spotify's window.
    Look,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Everything that offers something to play, also what is not current.
#[derive(Clone, Debug)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

fn same(a: &Option<Arc<Pixels>>, b: &Option<Arc<Pixels>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}
impl PartialEq for Player {
    fn eq(&self, o: &Self) -> bool {
        same(&self.cover, &o.cover)
            && (self.key, &self.app, &self.title, &self.artist, self.playing, self.can_play_pause, self.can_prev, self.can_next)
                == (o.key, &o.app, &o.title, &o.artist, o.playing, o.can_play_pause, o.can_prev, o.can_next)
    }
}

#[derive(Clone, Default)]
struct Song {
    title: String,
    artist: String,
    cover: Option<Arc<Pixels>>,
    /// The file the cover came from, to know it again without unpacking it.
    file: Vec<u8>,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    song: Song,
    tokens: [i64; 2],
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Sender<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let (a, b) = (tx.clone(), tx.clone());
        let tokens = [
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(Cmd::Players);
                Ok(())
            }))?,
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = b.send(Cmd::Song(key));
                Ok(())
            }))?,
        ];
        Ok(Self { key, app, session, song: Default::default(), tokens })
    }
    fn spotify(&self) -> bool {
        self.app.starts_with("Spotify")
    }

    /// Ask for title, artist and cover. Pictures stay the same object when nothing changed, so nothing is redrawn.
    fn ask(&self) -> Option<Song> {
        let p = self.session.TryGetMediaPropertiesAsync().and_then(|a| a.join()).ok()?;
        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
        let file = p.Thumbnail().ok().and_then(|t| cover(&t)).unwrap_or_default();
        let cover = if file == self.song.file { self.song.cover.clone() } else { image::decode(&file, 400).ok().map(Arc::new) };
        Some(Song { title, artist, cover, file })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            title: self.song.title.clone(),
            artist: self.song.artist.clone(),
            cover: self.song.cover.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[0]);
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[1]);
    }
}

const TICKS: f64 = 1e7;
/// How often Spotify's window is looked at while it is open.
const LOOK: Duration = Duration::from_millis(200);

fn cover(r: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    Some(b)
}

struct Watch {
    session: Session,
    tokens: [i64; 2],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = || {
            let tx = tx.clone();
            move || {
                let _ = tx.send(Cmd::Changed);
                Ok(())
            }
        };
        let (a, b) = (send(), send());
        let tokens = [
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| b()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[0]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[1]);
    }
}

/// Spotify reports pauses and new songs to Windows up to 20 s late (measured 2026-12-25), while the title of its window
/// changes at once, also when the window is hidden: "Artist - Song" while it plays, "Spotify Premium" (or Free) when paused.
/// Here that title corrects what Windows says.
#[derive(Default)]
struct Spotify {
    window: isize,
    title: String,
    /// "Artist - Song", kept while paused.
    song: String,
    playing: bool,
    /// Our own clock: where the song was, and when (seconds since 1970).
    base: (f64, f64),
    /// When it last began, stopped or changed; 0 = before we looked. What Windows says is of use only if it is younger.
    changed: f64,
    /// The song is new and Windows still has the length of the one before.
    new: bool,
    /// Since when title and cover are being asked for, and when last.
    asking: Option<(Instant, Instant)>,
}

/// "Artist - Song" in two; none while paused. shortcut: an advert has no such title and shows as paused.
fn playing(title: &str) -> Option<(&str, &str)> {
    title.split_once(" - ").filter(|(a, s)| !a.is_empty() && !s.is_empty())
}

impl Spotify {
    /// The title of its window; empty when it is closed.
    fn look(&mut self) -> String {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let text = |h: isize| unsafe {
            let mut b = [0u16; 512];
            let n = InternalGetWindowText(crate::util::hwnd(h), &mut b);
            String::from_utf16_lossy(&b[..n.max(0) as usize])
        };
        if self.window != 0 {
            let t = text(self.window);
            if !t.is_empty() {
                return t;
            }
        }
        self.window = crate::wins::find(|h, class| class.starts_with("Chrome_WidgetWin") && !text(h).is_empty() && crate::util::process_path(crate::wins::pid(crate::util::hwnd(h))).is_some_and(|p| p.to_lowercase().ends_with("\\spotify.exe")));
        if self.window == 0 { String::new() } else { text(self.window) }
    }
    fn clock(&self, now: f64) -> f64 {
        self.base.0 + if self.playing { (now - self.base.1).max(0.0) } else { 0.0 }
    }
    /// Take in a title. Whether it says anything new.
    fn hear(&mut self, title: String, now: f64) -> bool {
        if title == self.title {
            return false;
        }
        let (first, on) = (self.title.is_empty(), playing(&title).is_some());
        if !first && on != self.playing {
            (self.base, self.changed) = ((self.clock(now), now), now);
        }
        self.playing = on;
        if on && self.song != title {
            if !self.song.is_empty() {
                (self.base, self.changed, self.new) = ((0.0, now), now, true);
            }
            self.song = title.clone();
            let t = Instant::now();
            self.asking = Some((t, t.checked_sub(Duration::from_secs(1)).unwrap_or(t)));
        }
        self.title = title;
        true
    }
    /// The cover may come after the title: ask often at first, then now and then.
    fn ask_again(&mut self) -> bool {
        let Some((since, last)) = &mut self.asking else { return false };
        let age = since.elapsed().as_secs();
        if age > 30 {
            self.asking = None;
        } else if last.elapsed() > Duration::from_millis(if age < 5 { 200 } else { 2000 }) {
            *last = Instant::now();
            return true;
        }
        false
    }
    /// Title and artist; Windows knows where the artist ends in "A - B - C", but only when it speaks of the same song.
    fn name(&self, song: &Song) -> (String, String) {
        if let Some(a) = self.song.strip_suffix(&song.title).and_then(|a| a.strip_suffix(" - ")).filter(|_| !song.title.is_empty()) {
            return (song.title.clone(), a.into());
        }
        playing(&self.song).map_or((song.title.clone(), song.artist.clone()), |(a, s)| (s.into(), a.into()))
    }
    /// `stamp`: when Windows heard where the song is.
    fn correct(&mut self, t: &mut Track, stamp: f64, now: f64) {
        if self.title.is_empty() {
            return;
        }
        if stamp > self.changed {
            (self.base, self.new) = ((t.position, now), false);
        } else {
            t.position = self.clock(now);
            if self.new {
                (t.duration, t.can_seek) = (0.0, false);
            }
        }
        t.playing = self.playing;
    }
}

fn unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// What plays there, and when Windows heard of it.
fn read(s: &Session, song: &Song, sources: usize) -> Result<(Track, f64)> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let age = if playing && stamp > 1e9 { (unix() - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    let track = Track {
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        cover: song.cover.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    };
    Ok((track, stamp))
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        // Right after signing in, or on a slow PC, Windows may not be ready for this yet.
        let ready = (0..10).find_map(|n| {
            let m = Manager::RequestAsync().and_then(|a| a.join()).ok();
            if m.is_none() {
                std::thread::sleep(Duration::from_secs(1 << n));
            }
            m
        });
        let Some(m) = ready else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let mut watch: Option<Watch> = None;
        let mut picked: Option<String> = None;
        let mut last: Option<Track> = None;
        let mut cmd = Cmd::Sessions;
        let mut transports: Vec<Transport> = Vec::new();
        let mut spotify = Spotify::default();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        loop {
            if cmd == Cmd::Sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                // A stale preview click must never control a replacement session.
                transports = all
                    .iter()
                    .filter_map(|s| {
                        sequence += 1;
                        let mut t = Transport::new(sequence, s.clone(), &own).ok()?;
                        if let Some(old) = transports.iter().find(|o| o.app == t.app) {
                            t.song = old.song.clone();
                        }
                        // One that has no title to give yet tells when it has.
                        if let Some(s) = t.ask() {
                            t.song = s;
                        }
                        Some(t)
                    })
                    .collect();
                if !transports.iter().any(|t| t.spotify()) {
                    spotify = Default::default();
                }
            }
            if let Some(t) = transports.iter_mut().find(|t| t.spotify()) {
                let title = spotify.look();
                let heard = spotify.hear(title, unix());
                let ask = spotify.ask_again();
                if ask {
                    if let Some(s) = t.ask() {
                        t.song = s;
                    }
                }
                if cmd == Cmd::Look && !heard && !ask {
                    cmd = match rx.recv_timeout(LOOK) {
                        Ok(c) => c,
                        Err(RecvTimeoutError::Timeout) => Cmd::Look,
                        Err(_) => break,
                    };
                    continue;
                }
            }
            if let Cmd::Song(key) = cmd {
                if let Some(t) = transports.iter_mut().find(|t| t.key == key) {
                    if let Some(s) = t.ask() {
                        t.song = s;
                    }
                }
            }
            if let Cmd::Preview(key, button) = cmd {
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Players | Cmd::Song(_) | Cmd::Look) {
                let next: Vec<_> = transports
                    .iter()
                    .filter_map(|p| {
                        let mut s = p.state().ok()?;
                        if p.spotify() && !spotify.title.is_empty() {
                            s.playing = spotify.playing;
                            (s.title, s.artist) = spotify.name(&p.song);
                        }
                        Some(s)
                    })
                    .collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if cmd == Cmd::Other && all.len() > 1 {
                let at = watch.as_ref().and_then(|w| all.iter().position(|s| name(s) == name(&w.session))).unwrap_or(0);
                picked = Some(name(&all[(at + 1) % all.len()]));
            }
            if let Cmd::Follow(key) = cmd {
                picked = transports.iter().find(|t| t.key == key).map(|t| t.app.clone()).or(picked);
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Other | Cmd::Follow(_)) || watch.is_none() {
                let chosen = picked.as_ref().and_then(|p| all.iter().find(|s| name(s) == *p).cloned()).or_else(|| m.GetCurrentSession().ok()).or_else(|| all.first().cloned());
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c);
                if !same {
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                }
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match cmd {
                    Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Cmd::Next => s.TrySkipNextAsync().map(|_| ()),
                    Cmd::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                    Cmd::Seek(t) if name(s).starts_with("Spotify") => {
                        (spotify.base, spotify.changed) = ((t, unix()), unix());
                        s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ())
                    }
                    Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
            }
            let now = watch.as_ref().and_then(|w| {
                let app = name(&w.session);
                let from = transports.iter().find(|t| t.app == app)?;
                let (mut t, stamp) = read(&w.session, &from.song, all.len()).ok()?;
                if from.spotify() && !spotify.title.is_empty() {
                    spotify.correct(&mut t, stamp, unix());
                    (t.title, t.artist) = spotify.name(&from.song);
                }
                Some(t).filter(|t| !t.title.is_empty())
            });
            if now != last {
                last = now.clone();
                post(now);
            }
            let next = if transports.iter().any(|t| t.spotify()) { rx.recv_timeout(LOOK) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            cmd = match next {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => Cmd::Look,
                Err(_) => break,
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(position: f64, playing: bool) -> Track {
        Track { app: "Spotify.exe".into(), title: "One".into(), artist: "A".into(), cover: None, playing, position, duration: 200.0, at: Instant::now(), can_next: true, can_prev: true, can_seek: true, sources: 1 }
    }
    #[test]
    fn titles_of_spotify() {
        assert_eq!(playing("SiM - The Rumbling"), Some(("SiM", "The Rumbling")));
        assert_eq!(playing("A - B - Remastered"), Some(("A", "B - Remastered")));
        for t in ["Spotify Premium", "Spotify Free", "Spotify", "Advertisement", ""] {
            assert_eq!(playing(t), None);
        }
    }
    #[test]
    fn the_window_corrects_what_windows_says() {
        let mut s = Spotify::default();
        s.hear("A - One".into(), 1000.0);
        // Nothing has changed since we look: Windows is right.
        let mut t = track(50.0, true);
        s.correct(&mut t, 990.0, 1000.0);
        assert_eq!((t.position, t.playing, t.duration), (50.0, true, 200.0));
        // Paused after 10 s; Windows goes on counting.
        assert!(s.hear("Spotify Premium".into(), 1010.0) && !s.hear("Spotify Premium".into(), 1011.0));
        let mut t = track(65.0, true);
        s.correct(&mut t, 990.0, 1015.0);
        assert_eq!((t.position, t.playing), (60.0, false));
        // The next song: from the start, its length still unknown, and the name from the window.
        s.hear("B - Two - Live".into(), 1020.0);
        let mut t = track(80.0, true);
        s.correct(&mut t, 990.0, 1023.0);
        assert_eq!((t.position, t.duration, t.playing), (3.0, 0.0, true));
        let song = |title: &str, artist: &str| Song { title: title.into(), artist: artist.into(), ..Default::default() };
        assert_eq!(s.name(&song("One", "A")), ("Two - Live".into(), "B".into()));
        assert_eq!(s.name(&song("Live", "B - Two")), ("Live".into(), "B - Two".into()));
        // Windows has caught up.
        let mut t = track(5.0, true);
        s.correct(&mut t, 1024.0, 1025.0);
        assert_eq!((t.position, t.duration), (5.0, 200.0));
    }
}

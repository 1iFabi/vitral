//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use vitral_core::config::Island;
use vitral_core::edit::TextBox;
use vitral_core::feeds::Town;
use vitral_core::i18n::tr;
use vitral_core::removal::Remove;
use vitral_core::stash::StashKind;
use vitral_core::store::{OwnEvent, Todo};
use vitral_core::{quickadd, Rect};
use vitral_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Ends the taskbar of Windows, and starts it again if Windows does not.
fn restart_explorer() {
    util::thread("explorer", || {
        let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
        pids.dedup();
        for p in pids {
            wins::end(p);
        }
        // Windows usually starts it again by itself.
        std::thread::sleep(Duration::from_secs(3));
        if taskbar::explorer_bars().is_empty() {
            util::run("explorer.exe", "", false);
        }
    });
}

impl App {
    pub fn act(&mut self, a: Act, at: At) {
        // Further in, the menu stays.
        if let (Act::Open(what @ What::Menu(Menu::Desk(_))), Slot::Menu) = (&a, at.slot) {
            return self.open_sub(what.clone(), at.from);
        }
        // From a menu, what counts is where it was called, not where its line is.
        let called = self.shown.menu.as_ref().filter(|_| at.slot == Slot::Menu).and_then(|p| {
            let s = self.screen(p.monitor)?;
            Some((s.m.x + (p.from.x * s.scale) as i32, s.m.y + (p.from.y * s.scale) as i32))
        });
        // A menu is gone once something was chosen from it.
        // One about an island stays: what it does is seen behind it, and there may be a name to type.
        let stays = matches!(self.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::Island(_)))) && matches!(a, Act::Set(_) | Act::Field(_) | Act::None);
        if matches!(at.slot, Slot::Menu | Slot::Sub) && !matches!(a, Act::Hex) && !stays {
            self.close_menu();
        }
        // Back to where one was; only their own list leads to the first page.
        let a = match a {
            Act::Open(What::Settings(Page::General)) if at.slot != Slot::Own => Act::Open(What::Settings(self.page)),
            Act::Toggle(What::Settings(Page::General)) => {
                if self.own_front && self.shown.window.as_ref().is_some_and(|w| w.monitor == at.monitor && matches!(w.what, What::Settings(_))) {
                    return self.close_settings();
                }
                Act::Open(What::Settings(self.page))
            }
            a => a,
        };
        match a {
            Act::Close if at.slot == Slot::Own => self.close_settings(),
            Act::Minimise => self.minimise_own(),
            Act::Desk(c) => vitral_platform::desktop::send(c),
            Act::Terminal(dir) => self.open_terminal(dir),
            Act::Orca(dir, new) => self.open_orca(dir, new),
            Act::T3(dir) => self.open_t3(dir),
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => self.open_menu_at(m, at),
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(w @ What::Shot) => self.open_soft(w, at.monitor, at.from),
            Act::Open(w) => self.open_from(w, at),
            Act::Try(t) => self.show_try(t, at),
            Act::Chapter(n) => {
                self.st.chapter = n;
                self.dirty |= topic::VIEW;
            }
            Act::Toggle(w) => self.toggle(w, at),
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Show(id) => self.show(&id),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => self.pin_app(id),
            Act::Unpin(id) => self.unpin_app(id),
            Act::Uninstall(id) => self.uninstall_app(id),
            Act::Fetch(engines, what, files) => self.wheel_fetch(engines, what, files),
            Act::Unfetch(e) => self.wheel_remove(e),
            Act::Work(what, files) => self.wheel_do(what, files),
            Act::Hex => {
                self.st.hex ^= true;
                self.show_hex();
                self.set_field(self.st.hex.then_some(Field::Accent));
                self.dirty |= topic::VIEW;
            }
            Act::Carry(i, low) => self.move_island(i, low),
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => self.choose_icon(id),
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => self.close_app(id, at),
            Act::EndTask(id) => self.end_app(id),
            Act::EndProcess(pid) => self.end_process(pid),
            Act::Window(h) => self.go_to_window(h),
            Act::CloseWindow(h) => self.close_window(h),
            Act::Rename(group) => self.rename(group),
            Act::NewGroup => self.new_group(None),

            Act::Peek(d) => self.peek_do(d),
            Act::Media(c) => self.media_do(c),
            Act::Player(source) => self.go_to_player(source, at),
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::FocusFor(m) => self.timer(m * 60, true),
            Act::TimerPause => self.pause_timer(),
            Act::TimerStop => self.stop_timer(),

            Act::Tab(t) => self.show_tab(t),
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::Words(p) => {
                self.close(true);
                crate::read::start(&self.link, self.st.pal.accent, crate::read::Ask::File(p));
            }
            Act::StashPin(id) => self.pin_clip(id),
            Act::StashDelete(id) => self.delete_clip(id),
            Act::StashClear => self.clear_clips(),
            Act::TodoDone(i) => self.tick_todo(i),
            Act::TodoDelete(i) => self.delete_todo(i),
            Act::Agent(id) => self.open_agent(id, at),
            Act::NoteOpen(id) => self.open_note(id, at),
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => self.clear_notes(),
            Act::CopyCode => self.copy_code(),

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => self.delete_event(i),
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => self.open_result(i, at),

            Act::Session(s) => self.end_session(s),

            Act::Wifi(on) => self.set_wifi(on),
            Act::Bluetooth(on) => self.set_bluetooth(on),
            Act::Connect(ssid, ask) => self.connect_wifi(ssid, ask),
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => self.set_output(id),
            Act::MuteMic(m) => self.mute_mic(m),
            Act::Mute => {
                self.toggle_mute();
                self.keep_mixer();
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                self.keep_mixer();
                self.dirty |= topic::SOUND;
            }
            Act::Louder(by) => {
                self.louder(by);
                self.keep_mixer();
            }
            Act::MuteApp(exe, on) => self.mute_app(exe, on),
            Act::Mode(m) => self.set_mode(m),
            Act::Plan(id) => self.set_plan(id),
            // Windows says when it is so.
            Act::Saver(on) if power::set_saver(on) => {}
            Act::Saver(_) => self.open_url("ms-settings:powersleep".into()),
            Act::Night(on) if power::set_night(on) => {
                self.st.night = power::night();
                self.dirty |= topic::POWER;
            }
            Act::Night(_) => self.open_url("ms-settings:nightlight".into()),

            Act::Tray(i) => self.click_tray(i, at),
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::take(&p, crate::fan::tell);
            }),
            Act::Walls => self.open_walls(called.unwrap_or_else(util::cursor)),
            Act::WallsBack => {
                self.close(false);
                util::thread("wallpaper back", || wallpaper::back(crate::fan::tell));
            }
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => self.open_url(u),
            Act::Control(id) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    vitral_platform::apps::open_control(&id);
                });
            }
            Act::Tasks => self.open_tasks(),
            Act::Arke(q) => self.search_arke(q),
            Act::Reveal(p) => self.reveal_file(p),
            Act::SongTab(t) => self.show_song_tab(t),
            Act::Tool(t) => {
                if at.slot != Slot::Own || self.page != Page::Tools {
                    self.open_from(What::Settings(Page::Tools), at);
                }
                self.st.tool = t;
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Act::Isles(window) => {
                self.st.isles_window = window;
                self.dirty |= topic::VIEW;
            }
            Act::SpotifyIn => self.link_spotify(),
            Act::SpotifyOut => {
                let _ = self.to.spotify.send(vitral_platform::spotify::Cmd::Unlink);
            }
            Act::SpotifyPlay(i, uri) => self.play_queued(i, uri),
            Act::SpotifyAgain(title, artist) => {
                let _ = self.to.spotify.send(vitral_platform::spotify::Cmd::Again(title, artist));
            }
            Act::DiscordIn => self.link_discord(),
            Act::DiscordOut => self.to.discord.send(vitral_platform::discord::Cmd::Unlink),
            Act::Steps(f) => {
                let here = at.slot == Slot::Own && self.page == Page::Links;
                let linked = if f == Field::Discord { self.st.discord.linked } else { self.st.spotify.linked };
                self.st.steps = Some(f).filter(|_| !linked && (!here || self.st.steps != Some(f)));
                self.dirty |= topic::VIEW;
                if !here {
                    self.open_from(What::Settings(Page::Links), at);
                }
            }
            Act::CallMute(on) => self.to.discord.send(vitral_platform::discord::Cmd::Mute(on)),
            Act::CallDeafen(on) => self.to.discord.send(vitral_platform::discord::Cmd::Deafen(on)),
            Act::CallLeave => self.to.discord.send(vitral_platform::discord::Cmd::Leave),
            Act::Share(s) => self.share(s),
            Act::ShareStop => {
                if !self.st.discord.share.busy() {
                    self.st.discord.share.ends = true;
                    let _ = self.to.share.send(vitral_platform::share::Cmd::Stop);
                    self.dirty |= topic::CALL;
                    self.chosen();
                }
            }
            Act::Folder(f) => self.show_folder(f),
            Act::Sleep(when) => self.sleep_music(when),
            Act::HeardClear => self.clear_heard(),
            Act::Copy(t) => self.copy_and_say(t),
            Act::Town(t) => self.choose_town(t),
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) if self.st.setup => {
                self.st.autostart = on;
                self.dirty |= topic::VIEW;
            }
            Act::Autostart(on) => self.set_autostart(on),
            Act::ClaudeSetup => self.connect_claude(),
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => self.fetch_update(),
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::Again => {
                self.again = true;
                self.quit();
            }
            Act::Setup => self.open_setup(),
            Act::Install => self.install(),
            Act::Desktop => {
                self.close(false);
                taskbar::show_desktop();
            }
            Act::RestartExplorer => restart_explorer(),
        }
    }

    pub fn open_terminal(&mut self, dir: Option<PathBuf>) {
        self.expect();
        util::thread("terminal", || {
            let dir = dir.map(|d| d.display().to_string()).or_else(|| apps::Folder::Desktop.path()).unwrap_or_default();
            // The root of a disk ends in a backslash, which would hide the quote after it.
            util::run("wt.exe", &format!("-d \"{}\"", if dir.ends_with('\\') { dir.clone() + "." } else { dir }), false);
        });
    }
    fn open_orca(&mut self, dir: PathBuf, new: bool) {
        let Some(exe) = self.st.desk.orca.clone() else { return };
        self.expect();
        let name = exe.to_string_lossy().to_lowercase();
        if let Some(w) = self.st.wins.iter().find(|w| w.exe.to_lowercase() == name) {
            wins::activate(w.hwnd);
        }
        jobs::in_orca(&self.link, exe, dir, self.st.desk.git, new);
    }
    fn open_menu_at(&mut self, m: Menu, at: At) {
        // A menu of the bar has nothing to do with the panel that is open next to it.
        if matches!(at.slot, Slot::Bar(_)) && self.panel().is_some() {
            self.close(false);
        }
        self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
    }
    pub fn snap(&mut self, what: crate::read::Ask) {
        crate::read::start(&self.link, self.st.pal.accent, what);
    }
    /// An app on the bar, one with windows if there is any, and where it is.
    fn on_the_bar(&self, monitor: isize) -> Option<(String, isize, Rect)> {
        let first = self.screens.iter().filter(|s| s.m.id == monitor).chain(&self.screens);
        let all = first.filter_map(|s| Some((s.m.id, s.surface(Slot::Bar(Island::Apps))?)));
        let mut all: Vec<_> = all.flat_map(|(m, f)| f.page.out.spots.iter().filter_map(move |s| if let Act::App(id) = &s.act { Some((id.clone(), m, s.r.offset(f.rect.x, f.rect.y))) } else { None })).collect();
        let open = |id: &str| self.st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty());
        let n = all.iter().position(|a| open(&a.0)).unwrap_or(0);
        (n < all.len()).then(|| all.swap_remove(n))
    }
    /// What the tour shows, where it always is.
    fn show_try(&mut self, t: Try, at: At) {
        let m = Some(at.monitor);
        match t {
            Try::Home => self.open(What::Home, m, None),
            Try::Quick => self.open(What::Quick(Quick::Main), m, None),
            Try::Start => self.open(What::Start, m, None),
            Try::Notes => self.open(What::Notes, m, None),
            Try::Clips => self.open(What::Clips, m, None),
            Try::Walls => self.open_walls(util::cursor()),
            Try::Tasks => self.open_tasks(),
            Try::Snap => self.snap(crate::read::Ask::Shot),
            Try::Windows | Try::Menu => {
                let Some((id, m, r)) = self.on_the_bar(at.monitor) else { return };
                self.close(false);
                if t == Try::Menu {
                    self.open_menu(What::Menu(Menu::App(id)), m, r.cx(), r.y);
                } else if self.st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty()) {
                    self.open(What::Windows(id), Some(m), Some(r));
                }
            }
        }
    }
    fn open_from(&mut self, w: What, at: At) {
        let from = match (&w, &self.shown.panel) {
            (What::Windows(_), _) => Some(at.from),
            // Further into the panel it already is.
            (What::Share(_) | What::Widget(Island::Discord), Some(p)) if at.slot == Slot::Pop && matches!(p.what, What::Share(_) | What::Widget(Island::Discord)) => Some(p.from),
            (What::Quick(_), Some(p)) if matches!(at.slot, Slot::Pop | Slot::Bead(_)) && matches!(p.what, What::Quick(_)) => Some(p.from),
            _ => None,
        };
        self.open(w, Some(at.monitor), from)
    }
    fn share(&mut self, s: Source) {
        let goal = self.st.goal(s);
        if goal.is_none() || self.st.discord.share.busy() {
            return;
        }
        self.st.discord.share.next = goal;
        let _ = self.to.share.send(vitral_platform::share::Cmd::Put(s));
        self.dirty |= topic::CALL;
        self.chosen();
    }
    /// Back to where the choice was opened.
    fn chosen(&mut self) {
        match self.shown.panel.as_ref().map(|p| (&p.what, p.from)) {
            Some((What::Share(false), _)) => self.close(true),
            Some((What::Share(true), from)) => self.open(What::Widget(Island::Discord), None, Some(from)),
            _ => {}
        }
    }
    fn toggle(&mut self, w: What, at: At) {
        if self.is_open(&w, &at) && !self.soft {
            self.close(true)
        } else {
            self.open(w, Some(at.monitor), Some(at.from))
        }
    }
    fn pin_app(&mut self, id: String) {
        let mut v = self.st.pins().to_vec();
        if !v.contains(&id) {
            v.push(id.clone());
        }
        self.set(|c| {
            c.bar.hidden_apps.retain(|h| *h != id);
            c.bar.pins = Some(v);
        });
    }
    fn uninstall_app(&mut self, id: String) {
        self.expect();
        self.close(false);
        if let Some(a) = self.st.app(&id).cloned() {
            if matches!(a.remove, Remove::Package(_)) {
                self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
            }
            jobs::uninstall(&self.link, a);
        }
    }
    fn end_app(&mut self, id: String) {
        let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
        if failed > 0 {
            self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
        }
    }
    fn media_do(&mut self, c: media::Cmd) {
        if c == media::Cmd::Toggle {
            // Do not wait for the player to answer.
            if let Some(t) = &mut self.st.track {
                (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                self.dirty |= topic::MEDIA;
            }
        }
        if let (media::Cmd::Seek(to), Some(t)) = (c, &mut self.st.track) {
            (t.position, t.at) = (to, Instant::now());
            self.strayed = None;
            self.dirty |= topic::MEDIA;
        }
        let _ = self.to.media.send(c);
    }
    fn go_to_player(&mut self, source: String, at: At) {
        if let Some(id) = self.st.player_app(&source).map(String::from) {
            self.close(false);
            match self.st.windows_on(&id, at.monitor).first().map(|w| w.hwnd) {
                Some(h) => wins::activate(h),
                None => self.launch(id, false),
            }
        }
    }
    fn pause_timer(&mut self) {
        if let Some(t) = &mut self.st.timer {
            match t.paused.take() {
                Some(left) => t.ends = Instant::now() + left,
                None => t.paused = Some(t.left()),
            }
        }
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
    }
    fn open_agent(&mut self, id: String, at: At) {
        self.st.told(|t| t.to == To::Thread(id.clone()));
        self.dirty |= topic::NOTES;
        if let Some(link) = vitral_platform::agents::root().and_then(|r| vitral_platform::agents::link(&r, &id)) {
            self.act(Act::Url(link), at);
        }
    }
    fn open_note(&mut self, id: u32, at: At) {
        let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note).filter(|n| n.id == id)).cloned();
        self.dismiss(id);
        match note {
            Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
            Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
            _ => {}
        }
    }
    fn copy_code(&mut self) {
        if let Some(c) = self.st.code.clone() {
            if self.copy(&c.digits) {
                self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                self.dirty |= topic::PILL;
            }
        }
    }
    fn open_result(&mut self, i: usize, at: At) {
        match self.st.results.get(i).map(|h| h.act.clone()) {
            // To its window, if it is open.
            Some(Act::Launch(id)) => self.show(&id),
            Some(a) => self.act(a, at),
            None => {}
        }
    }
    fn end_session(&mut self, s: Session) {
        self.close(false);
        self.save();
        match s {
            Session::Lock => util::session::lock(),
            Session::Sleep => util::session::sleep(),
            Session::SignOut => util::session::sign_out(),
            Session::Restart => util::session::restart(),
            Session::ShutDown => util::session::shut_down(),
        }
    }
    fn connect_wifi(&mut self, ssid: String, ask: bool) {
        if ask {
            self.st.drafts.insert(Field::WifiPassword, TextBox::default());
            self.st.wifi_ask = Some(ssid);
            self.set_field(Some(Field::WifiPassword));
            self.reveal = true;
            self.dirty |= topic::VIEW;
        } else {
            self.st.wifi_ask = None;
            let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
        }
    }
    fn click_tray(&mut self, i: usize, at: At) {
        let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
        if !again {
            self.tray_click = Some((i, Instant::now()));
            self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
        }
        self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
    }
    fn open_url(&mut self, u: String) {
        self.expect();
        self.close(false);
        let shot = u.starts_with("ms-screenclip:");
        // Our own panel should not be in the picture.
        const GONE: u64 = 350;
        if shot && self.st.cfg.general.snap {
            return self.after(Tick::Shot, GONE);
        }
        util::thread("open", move || {
            if shot {
                std::thread::sleep(Duration::from_millis(GONE));
            }
            util::open(&u);
        });
    }
    fn open_tasks(&mut self) {
        self.expect();
        self.close(false);
        self.dress_tasks();
        // A process of its own: it outlives the bar, and the bar outlives it.
        util::thread("tasks", || {
            let exe = std::env::current_exe().unwrap_or_default();
            if !util::run(&exe.to_string_lossy(), vitral_tasks::FLAG, false) {
                util::open("taskmgr.exe");
            }
        });
    }
    fn search_arke(&mut self, q: String) {
        self.expect();
        self.close(false);
        if let Some(exe) = self.st.arke.clone() {
            util::thread("open", move || {
                util::run(&exe, &format!("--search \"{}\"", q.replace(['"', '\\'], " ")), false);
            });
        }
    }
    fn link_spotify(&mut self) {
        self.commit_field();
        let id = self.st.cfg.feeds.spotify.clone();
        if !app_id(Field::Spotify, &id) {
            self.say(tr("First paste the Client ID"), "");
        } else {
            (self.st.spotify.waiting, self.st.spotify.trouble) = (true, None);
            self.dirty |= topic::VIEW;
            let _ = self.to.spotify.send(vitral_platform::spotify::Cmd::Link(id));
        }
    }
    pub fn link_discord(&mut self) {
        self.commit_field();
        let id = self.st.cfg.feeds.discord.clone();
        if !app_id(Field::Discord, &id) {
            self.say(tr("First paste the Application ID"), "");
        } else {
            (self.st.discord.waiting, self.st.discord.trouble) = (true, None);
            self.dirty |= topic::VIEW;
            self.to.discord.send(vitral_platform::discord::Cmd::Link(id));
        }
    }
    fn play_queued(&mut self, i: usize, uri: String) {
        // Shown at once; the true list comes when Spotify is there.
        if let Some(q) = &mut self.st.spotify.queue {
            q.drain(..(i + 1).min(q.len()));
        }
        self.dirty |= topic::SONG;
        let _ = self.to.spotify.send(vitral_platform::spotify::Cmd::Play(i, uri));
    }
    fn sleep_music(&mut self, when: Option<u64>) {
        self.cancel(Tick::Sleep);
        self.st.sleep = match when {
            None => None,
            Some(0) => {
                let left = self.st.track.as_ref().map_or(0.0, |t| (t.duration - t.now()).max(0.0));
                self.after(Tick::Sleep, (left as u64 + 120) * 1000);
                self.st.track.as_ref().map(|t| Sleep::Song(t.title.clone()))
            }
            Some(m) => {
                self.after(Tick::Sleep, m * 60_000);
                Some(Sleep::At(Instant::now() + Duration::from_secs(m * 60)))
            }
        };
        self.dirty |= topic::SONG;
    }
    fn copy_and_say(&mut self, t: String) {
        if self.copy(&t) {
            if self.panel() != Some(&What::Players) {
                self.close(true);
            }
            self.say(tr("Copied"), &t);
        }
    }
    fn set_autostart(&mut self, on: bool) {
        if let Err(e) = crate::install::set_autostart(on) {
            self.say(tr("That did not work"), &e.message());
        }
        self.st.autostart = crate::install::autostart();
        self.dirty |= topic::VIEW;
    }
    fn connect_claude(&mut self) {
        match crate::install::claude_setup() {
            Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
            Err(e) => self.say(tr("That did not work"), &e),
        }
        self.st.claude_ready = crate::install::claude_ready();
        self.dirty |= topic::VIEW | topic::LIMITS;
    }
    fn fetch_update(&mut self) {
        if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
            self.st.update.stage = Stage::Fetching(0.0);
            self.dirty |= topic::UPDATE;
            crate::update::fetch(&self.link, r, self.run.trial);
        }
    }
    fn minimise_own(&mut self) {
        if let Some(h) = self.screens.iter().find_map(|s| s.own()) {
            self.set_field(None);
            crate::win::minimise(h);
        }
    }
    fn unpin_app(&mut self, id: String) {
        let mut v = self.st.pins().to_vec();
        v.retain(|p| *p != id);
        self.set(|c| c.bar.pins = Some(v));
    }
    fn choose_icon(&mut self, id: String) {
        self.close(false);
        jobs::choose_icon(&self.link, id);
    }
    fn close_app(&mut self, id: String, at: At) {
        for h in self.windows_of(&id, at.monitor) {
            wins::close(h);
        }
    }
    fn end_process(&mut self, pid: u32) {
        if !wins::end_task(pid) {
            self.say(tr("Windows did not allow it"), "");
        }
    }
    fn go_to_window(&mut self, h: isize) {
        self.close(false);
        wins::activate(h);
    }
    fn close_window(&mut self, h: isize) {
        wins::close(h);
        self.gone_from_switcher(h);
        self.after(Tick::Windows, 200);
    }
    fn open_t3(&mut self, dir: PathBuf) {
        let Some(cli) = self.st.desk.t3.clone() else { return };
        self.expect();
        jobs::in_t3(&self.link, cli, dir);
    }
    fn stop_timer(&mut self) {
        self.st.timer = None;
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
    }
    fn show_tab(&mut self, t: Tab) {
        self.set_field(None);
        self.st.tab = t;
        self.dirty |= topic::VIEW;
    }
    fn pin_clip(&mut self, id: u64) {
        if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
            i.pinned ^= true;
        }
        self.forget_pictures(vec![]);
    }
    fn delete_clip(&mut self, id: u64) {
        let gone = self.st.stash.remove(id);
        self.forget_pictures(gone);
    }
    fn clear_clips(&mut self) {
        let gone = self.st.stash.clear();
        self.forget_pictures(gone);
    }
    fn tick_todo(&mut self, i: usize) {
        if let Some(t) = self.st.todos.get_mut(i) {
            t.done ^= true;
        }
        self.todos_changed();
    }
    fn delete_todo(&mut self, i: usize) {
        if i < self.st.todos.len() {
            self.st.todos.remove(i);
        }
        self.todos_changed();
    }
    fn clear_notes(&mut self) {
        let _ = self.to.notes.send(notify::Cmd::Clear);
        self.st.notes.clear();
        self.st.told(|_| true);
        self.dirty |= topic::NOTES;
    }
    fn delete_event(&mut self, i: usize) {
        if i < self.st.own.len() {
            self.st.own.remove(i);
        }
        self.events_changed();
    }
    fn set_wifi(&mut self, on: bool) {
        self.st.net.wifi = Some(on);
        let _ = self.to.net.send(net::Cmd::WifiPower(on));
        self.dirty |= topic::NET;
    }
    fn set_bluetooth(&mut self, on: bool) {
        self.st.net.bluetooth = Some(on);
        let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
        self.dirty |= topic::NET;
    }
    fn set_output(&mut self, id: String) {
        self.st.sound.device.clone_from(&id);
        let _ = self.to.audio.send(audio::Cmd::Device(id));
        self.dirty |= topic::SOUND;
    }
    fn mute_mic(&mut self, m: bool) {
        self.st.sound.mic = Some(m);
        let _ = self.to.audio.send(audio::Cmd::MuteMic(m));
        self.dirty |= topic::SOUND;
    }
    fn toggle_mute(&mut self) {
        self.st.sound.muted ^= true;
        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
        self.dirty |= topic::SOUND;
    }
    fn mute_app(&mut self, exe: String, on: bool) {
        for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
            s.muted = on;
        }
        let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
        self.dirty |= topic::SOUND;
    }
    fn set_mode(&mut self, m: power::Mode) {
        power::set_mode(m);
        self.st.mode = power::mode();
        self.dirty |= topic::POWER;
    }
    fn set_plan(&mut self, id: u128) {
        power::set_plan(id);
        self.st.plans = power::plans();
        self.st.mode = power::mode();
        self.dirty |= topic::POWER;
    }
    fn open_walls(&mut self, at: (i32, i32)) {
        self.expect();
        self.close(false);
        crate::fan::launch(at);
    }
    pub fn reveal_file(&mut self, p: String) {
        self.expect();
        self.close(false);
        util::thread("open", move || util::reveal(&p));
    }
    fn show_song_tab(&mut self, t: SongTab) {
        self.st.song_tab = t;
        (self.sung, self.strayed) = (None, None);
        let _ = self.to.audio.send(audio::Cmd::Watch(t == SongTab::Mix));
        self.ask_queue();
        self.dirty |= topic::SONG;
    }
    fn show_folder(&mut self, f: Option<apps::Folder>) {
        (self.st.folder, self.st.files) = (f, None);
        self.dirty |= topic::VIEW;
        if let Some(f) = f {
            jobs::folder(&self.link, f);
        }
    }
    fn clear_heard(&mut self) {
        self.st.heard.clear();
        self.unsaved.heard = true;
        self.after(Tick::Save, 400);
        self.dirty |= topic::SONG;
    }
    fn choose_town(&mut self, t: Town) {
        self.st.drafts.insert(Field::Town, TextBox::default());
        self.set_field(None);
        self.set(|c| c.weather.town = Some(t));
    }
    fn open_setup(&mut self) {
        self.expect();
        let exe = std::env::current_exe().unwrap_or_default();
        util::run(&exe.to_string_lossy(), "--setup", false);
    }
    fn install(&mut self) {
        self.st.setup = false;
        self.st.cfg.general.welcomed = true;
        self.unsaved.config = true;
        crate::install::wish(self.st.autostart);
        self.quit();
    }
    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        // Our own window always counts as minimised in the list.
        let away = front.is_some_and(|i| if self.st.is_own(w[i]) { crate::win::minimised(w[i]) } else { self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized) });
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    pub fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = vitral_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            let _ = self.to.notes.send(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if id != 0 {
            self.st.told(|t| t.note.id == id);
        } else if self.st.toast.as_ref().is_some_and(|t| t.note.id == 0) {
            // Those without a number are not all the same one.
            self.st.toast = self.st.under.pop();
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips | Field::Setting | Field::Cut(_) => {}
            Field::Accent => self.close_menu(),
            Field::Github if self.shown.menu.is_some() => self.close_menu(),
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github | Field::Spotify | Field::Discord | Field::Group => self.set_field(None),
        }
    }
    /// The number of the colour there is now, ready to be typed over.
    pub fn show_hex(&mut self) {
        let mut t = TextBox::new(&self.st.accent_now().hex());
        t.select_all();
        self.st.drafts.insert(Field::Accent, t);
        self.dirty |= topic::EDIT;
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Group => self.name_group(&t),
            Field::Spotify => self.set(|c| c.feeds.spotify = t.chars().filter(|c| c.is_ascii_alphanumeric()).collect()),
            Field::Discord => self.set(|c| c.feeds.discord = t.chars().filter(|c| c.is_ascii_digit()).collect()),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(vitral_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}

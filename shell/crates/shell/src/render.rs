//! Draws any view into a file, without touching the screen: `smooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use vitral_compose::{Bitmap, Gfx, Painter, TextStyle};
use vitral_core::agents::{Agent, Phase};
use vitral_core::color::{rgb, Color};
use vitral_core::config::{Agents, Config, Glass, Island, SwitchStyle};
use vitral_core::date::Date;
use vitral_core::edit::TextBox;
use vitral_core::feeds::{Sky, Town, Weather};
use vitral_core::i18n::tr;
use vitral_core::ics::Event;
use vitral_core::release::{Note, Release, Version};
use vitral_core::removal::{Entry, Remove};
use vitral_core::stash::{Picture, Sort, StashKind};
use vitral_core::store::{OwnEvent, Todo};
use vitral_core::tasks::Task;
use vitral_core::usage::{Plan, Window};
use vitral_core::{rect, Rect};
use vitral_platform as os;
use vitral_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [tools] [pl] [bare] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb]`; with an accent the
/// picture is used as it is, so that several views can be put back into one scene. `bare`: without glass and wallpaper;
/// where the glass goes and where windows are seen is in `out.png.json`.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        if args.first().is_some_and(|a| a == "stained") {
            return crate::stained::sample(&args[1..]);
        }
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        vitral_core::i18n::set_spanish(has("es"));
        if has("fr") {
            vitral_core::i18n::set_french();
        }
        let gfx = Gfx::new()?;
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        // `glass=live`: another glass than the one it comes with.
        if let Some(g) = val("glass") {
            let glass = match g {
                "live" => Glass::Live,
                "wallpaper" => Glass::Wallpaper,
                "solid" => Glass::Solid,
                _ => Glass::Liquid,
            };
            st.cfg.look.set_glass(glass, g == "frosted");
            // `sheer=0.5`: how much shows through it.
            if let Some(v) = val("sheer").and_then(|v| v.parse().ok()) {
                st.cfg.look.set_sheer(v);
            }
            st.pal = st.cfg.look.palette(!has("light"), st.accent);
        }
        // `cover=picture.jpg`, `played=0.5` and `title=Slow_rivers` for the song.
        if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
            st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra)));
        }
        if let Some((v, t)) = val("played").and_then(|v| v.parse::<f64>().ok()).zip(st.track.as_mut()) {
            t.position = t.duration * v;
        }
        if let (Some(v), Some(t)) = (val("title"), st.track.as_mut()) {
            t.title = v.replace('_', " ");
        }
        // `size=800x548` for the settings.
        st.cfg.general.settings = val("size").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])).or(st.cfg.general.settings);
        // `find=dark`: something typed in the search of the settings.
        if let Some(f) = val("find") {
            st.drafts.insert(Field::Setting, TextBox::new(f));
        }
        if has("tools") {
            st.cfg.only_tools(true);
        }
        if has("taskbar") {
            st.cfg.general.replace_taskbar = false;
        }
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && *a != "es" && *a != "fr" && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| vitral_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra)));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            let (w, h, px, parts) = paint(&gfx, &st, &list, scale, has("bare"))?;
            if has("bare") {
                let _ = std::fs::write(format!("{out}.json"), parts);
            }
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                // The wallpaper of whoever draws this has no place in a picture.
                let own = val("wall").filter(|_| k.starts_with(crate::icons::NOW));
                let i = own.map_or_else(|| crate::icons::load(&k), |w| os::image::load(w, 1400).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        Ok(())
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" | "foot" | "mixed" | "strip" | "second" | "keys" | "words" | "words-strip" => {
            // The code would stand in for the music, which is what is there most of the time.
            st.code = None;
            st.timer = None;
            st.cfg.bar.order = Config::default().bar.order;
            match name {
                "strip" => st.wide = vec![1],
                "foot" => st.cfg.bar.below = Island::ALL.iter().copied().filter(|i| *i != Island::Apps).collect(),
                "mixed" => st.cfg.bar.below = vec![Island::Pill, Island::Cpu],
                "words" | "words-strip" => {
                    st.cfg.widgets.island = true;
                    st.lyrics = vitral_core::lyrics::parse("[00:00.00] and carries it slowly out to sea");
                    if let Some(t) = &mut st.track {
                        t.position = 2.0;
                    }
                    if name == "words-strip" {
                        st.wide = vec![1];
                    }
                }
                "second" => st.main = 2,
                "keys" => {
                    st.keys = Some(1);
                    st.cfg.bar.balance = vitral_core::config::Balance::Sides;
                }
                _ => {}
            }
            return Some(vec![]);
        }
        "home" => What::Home,
        // The user silent, and hearing nobody.
        "call-silent" => {
            if let Some(c) = &mut st.discord.call {
                (c.muted, c.deaf, c.people[0].muted) = (true, true, true);
            }
            st.cfg.bar.order = vec![Island::Status, Island::Discord, Island::Clock];
            What::Widget(Island::Discord)
        }
        "call-full" | "call-full-bar" => {
            if let Some(c) = &mut st.discord.call {
                let p = c.people[2].clone();
                c.people[0].speaks = true;
                c.people.extend((5..=25).map(|n| vitral_core::discord::Person { id: n.to_string(), name: format!("{} {n}", ["Rui", "Ines", "Tom"][n % 3]), muted: n % 4 == 0, speaks: n == 19, ..p.clone() }));
                c.arrange();
            }
            if name == "call-full-bar" {
                st.cfg.bar.order = Config::default().bar.order;
                st.cfg.bar.order.push(Island::Discord);
                return Some(vec![]);
            }
            What::Widget(Island::Discord)
        }
        // What can be shared, and while it is.
        "share" | "share-back" | "share-on" | "shared" | "shared-bar" | "share-starts" => {
            st.views = vec![(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
            st.cfg.bar.order = vec![Island::Status, Island::Discord, Island::Clock];
            match name {
                "share" | "share-back" => return Some(vec![What::Share(name == "share-back")]),
                "share-on" => {
                    (st.discord.share.on, st.discord.share.what) = (true, st.window_goals().into_iter().nth(1));
                    return Some(vec![What::Share(false)]);
                }
                "share-starts" => st.discord.share.next = st.screen_goal(2),
                _ => (st.discord.share.on, st.discord.share.what) = (true, st.screen_goal(1)),
            }
            if name == "shared-bar" {
                return Some(vec![]);
            }
            What::Widget(Island::Discord)
        }
        // Kept where they are, one was held down until it came loose.
        "loose" | "loose-said" => {
            st.cfg.bar.locked = true;
            st.loose = Some((st.main, Island::Clock));
            return Some(if name == "loose" { vec![] } else { vec![What::Tip(tr("Now you can move it").into())] });
        }
        // A notice too long for the pill, on the bar: as it comes, and while it is pointed at.
        "long" | "long-open" | "long-low" | "long-low-open" => {
            let body = format!("{0} {0} {0}", st.notes[0].body);
            st.toast = Some(Toast { note: vitral_platform::notify::Note { body, ..st.notes[0].clone() }, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
            st.wide = if name.contains("low") { vec![1] } else { vec![] };
            st.unrolled = name.ends_with("open").then_some(1);
            return Some(vec![]);
        }
        // The connections with the steps of one of them open, and once both are there.
        "links-discord" | "links-spotify" | "links-done" => {
            let done = name == "links-done";
            st.discord = Discord { linked: done, trouble: Some(os::discord::Trouble::Redirect).filter(|_| !done), ..Default::default() };
            st.spotify.linked = done;
            st.steps = Some(if name == "links-spotify" { Field::Spotify } else { Field::Discord });
            What::Settings(Page::Links)
        }
        "notices" => What::Notes,
        "players" | "mix" | "heard" => {
            st.song_tab = match name {
                "mix" => SongTab::Mix,
                "heard" => SongTab::Heard,
                _ => SongTab::Words,
            };
            let words = ["The river keeps the light we gave it", "and carries it slowly out to sea", "", "We were only passing through the valley", "when the evening opened like a door and nobody asked us where we were going", "Hold the lantern a little higher", "so the water knows our names"];
            st.lyrics = words.iter().enumerate().map(|(i, w)| vitral_core::lyrics::Line { at: if i < 3 { i as f64 } else { 900.0 + i as f64 }, words: w.to_string() }).collect();
            let song = |title: &str, artist: &str, ago| vitral_core::heard::Song { title: title.into(), artist: artist.into(), app: "Spotify.exe".into(), at: os::util::now() - ago };
            st.heard = vec![song("Slow Rivers", "Paper Boats", 20), song("Northern Lights", "The Quiet Hours", 400), song("Lantern", "Paper Boats", 9000)];
            let p = |key, app: &str, title: &str, artist: &str, playing| os::media::Player { key, app: app.into(), title: title.into(), artist: artist.into(), cover: None, playing, can_play_pause: true, can_prev: true, can_next: true };
            st.players = vec![p(1, "MSEdge", "Northern Lights", "The Quiet Hours", true), p(2, "Spotify.exe", "Slow Rivers", "Paper Boats", false), p(3, "Brave", "A rather long title of a video about gardens", "", true)];
            What::Players
        }
        "next" | "connect" => {
            st.song_tab = SongTab::Next;
            if let Some(t) = &mut st.track {
                t.app = "Spotify.exe".into();
            }
            let song = |title: &str, artist: &str, seconds| vitral_core::spotify::Next { uri: title.into(), title: title.into(), artist: artist.into(), cover: String::new(), seconds };
            let v = vec![song("Northern Lights", "The Quiet Hours", 214), song("Lantern", "Paper Boats", 187), song("A rather long title of a song that does not fit in its line", "Somebody, Somebody Else", 301), song("Tide", "Paper Boats", 243), song("Harbour", "The Quiet Hours", 199), song("Embers", "Low Sun", 222)];
            st.spotify = Spotify { linked: name == "next", queue: Some(v), ..Default::default() };
            What::Players
        }
        "user" => {
            st.folder = Some(os::apps::Folder::Recent);
            st.files = Some(["Notes.docx", "Plan for the garden.pdf", "Photo.png"].iter().map(|n| (n.to_string(), format!(r"C:\none\{n}"))).collect());
            What::User
        }
        "hidden" => What::Quick(Quick::Hidden),
        "nook" => What::Nook(false),
        "nook-open" => What::Nook(true),
        // `music-plain`: without words; `music-volume`: the volume is open; `music-classic`: the other player.
        "music" | "music-plain" | "music-volume" | "music-classic" => {
            st.mixer = name == "music-volume";
            if name == "music-classic" {
                st.cfg.widgets.player = vitral_core::config::Player::Classic;
            }
            st.lyrics = if name != "music" && name != "music-classic" { vec![] } else { vitral_core::lyrics::parse("[00:01.00] The river keeps the light we gave it\n[09:00.00] and carries it slowly out to sea") };
            // Without them it would say why there are none.
            st.cfg.widgets.lyrics &= name != "music-plain";
            What::Music
        }
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        "notes" => {
            st.tab = Tab::Notes;
            What::Home
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "found" | "found-none" => {
            let word = tr("garden");
            let names = [format!("{word}.pdf"), format!("{word} 2026.docx"), word.into(), format!("{word}.png")];
            let hits: Vec<_> = names.iter().map(|n| os::files::Hit { name: n.clone(), path: format!(r"C:\Users\Ada\Documents\{n}"), folder: !n.contains('.') }).collect();
            st.drafts.insert(Field::Search, TextBox::new(word));
            st.field = Some(Field::Search);
            st.results = if name == "found" { hits.iter().enumerate().map(crate::search::file_hit).collect() } else { crate::search::results(&st, word) };
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("GitHub could not be reached. Look at your internet, or whether an antivirus or a VPN is in the way").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::General)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        // `peek:C:\\some\\file`
        _ if name.starts_with("peek:") => {
            let f = os::peek::file(&name[5..], (1800, 1000));
            st.peek = Some(Peek::new(f, 1.0, Rc::new(Gfx::fonts().ok()?)));
            What::Peek
        }
        "switcher" => What::Switcher,
        "switcher-live" | "switcher-groups" | "switcher-arrange" => {
            st.cfg.general.alt_tab_style = if name == "switcher-live" { SwitchStyle::Live } else { SwitchStyle::Groups };
            for w in &mut st.wins {
                match w.hwnd {
                    41 => w.title = "cargo build - vitral - Terminal".into(),
                    61 => w.title = "Ideas - vitral - Notes".into(),
                    _ => {}
                }
            }
            // Mail from two people, a song, and a window that calls.
            st.owner.insert(42, "MSEdge".into());
            let mut second = st.notes[0].clone();
            (second.id, second.at) = (90, second.at - 60);
            st.notes.push(second);
            let id = st.owner[&21].clone();
            st.players = vec![os::media::Player { key: 1, app: id, title: "Slow Rivers".into(), artist: "Paper Boats".into(), cover: None, playing: true, can_play_pause: true, can_prev: true, can_next: true }];
            let all = st.switch.clone();
            st.sort_switch(&all);
            // The name of a new group is being written, and a window is on its way there.
            if name == "switcher-arrange" {
                st.new_group();
                st.sort_switch(&all);
            }
            if let (true, Some(g)) = (name == "switcher-arrange", st.switch_groups.last()) {
                let mut t = TextBox::new(&g.name);
                t.select_all();
                st.renaming = Some(g.key.clone());
                st.field = Some(Field::Group);
                st.switch_move = st.switch.first().map(|h| (*h, Some(g.key.clone())));
                st.drafts.insert(Field::Group, t);
            }
            What::Switcher
        }
        "switcher-find" => {
            st.drafts.insert(Field::Filter, TextBox::new("notes"));
            for w in &mut st.wins {
                match w.hwnd {
                    41 => w.title = "~/notes".into(),
                    61 => w.title = "Field notes".into(),
                    _ => {}
                }
            }
            st.switch = vec![61, 41];
            st.selected = 0;
            What::Switcher
        }
        "windows" => What::Windows("Notes".into()),
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player { key: 1, app: id.into(), title: String::new(), artist: String::new(), cover: None, playing: name == "media-preview", can_play_pause: true, can_prev: true, can_next: true });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights – The Quiet Hours".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: true, monitor: 1 });
            What::Windows(id.into())
        }
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "tray-pins" | "tray-bar" => {
            for (id, label) in [
                ("Microsoft.Windows.Explorer", "Explorer"),
                (r"C:\Windows\System32\notepad.exe", "Notepad"),
                (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
                ("MSEdge", "Microsoft Edge"),
                (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
                (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
            ] {
                let Some(p) = crate::icons::load(id) else { continue };
                let i = st.tray.len();
                st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
                let mut icon = os::tray::Icon::default();
                icon.tip = label.into();
                icon.pin_key = id.into();
                icon.image = Some(Arc::new(p));
                st.tray.push(icon);
                if matches!(i, 0 | 2 | 3) {
                    st.cfg.bar.tray_pins.get_or_insert_default().push(id.into());
                }
            }
            match name {
                "tray-bar" => {
                    st.cfg.bar.order.retain(|i| !matches!(i, Island::Wallpaper | Island::Github | Island::Ai));
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                _ => What::Quick(Quick::Tray(false)),
            }
        }
        "quick-sound" => What::Quick(Quick::Open(Bead::Sound)),
        "quick-light" => What::Quick(Quick::Open(Bead::Light)),
        "quick-net" | "only-wifi" | "only-bluetooth" => {
            let more = st.net.networks[1].clone();
            st.net.networks.extend((1..9).map(|n| os::net::Wifi { ssid: format!("Guest {n}"), ..more.clone() }));
            st.wifi_ask = None;
            What::Quick(match name {
                "quick-net" => Quick::Open(Bead::Net),
                "only-wifi" => Quick::Only(Bead::Wifi),
                _ => Quick::Only(Bead::Bluetooth),
            })
        }
        "only-sound" => What::Quick(Quick::Only(Bead::Sound)),
        "bar-plug" | "bar-full" | "bar-saver" | "bar-saver-plug" | "bar-low" | "quick-saver" => {
            let b = st.battery.as_mut().unwrap();
            (b.charging, b.plugged) = (name.ends_with("plug"), name.ends_with("plug") || name == "bar-full");
            b.percent = match name {
                "bar-full" => 100,
                "bar-low" => 14,
                _ => 62,
            };
            st.saver = name.contains("saver");
            st.night = Some(st.saver);
            if name.starts_with("bar") {
                return Some(vec![]);
            }
            What::Quick(Quick::Main)
        }
        "only-power" => What::Quick(Quick::Only(Bead::Power)),
        "quick-power" => What::Quick(Quick::Open(Bead::Power)),
        "quick-quiet" => What::Quick(Quick::Open(Bead::Quiet)),
        "quick-mic" => {
            st.in_use.microphone = vec!["Notes".into()];
            What::Quick(Quick::Main)
        }
        "ai-hour" => {
            st.cfg.ai.until = vitral_core::config::Until::Hour;
            What::Widget(Island::Ai)
        }
        "weather" => What::Weather,
        "gpu" => What::Graphics,
        "desk" | "desk-view" | "desk-sort" | "desk-new" | "desk-more" | "desk-item" | "desk-item-more" | "desk-many" | "desk-archive" | "folder" | "folder-view" => {
            use os::desktop::{New, Picked, Sort, State};
            let one = Picked { paths: vec![r"C:\Photos".into()], dir: true, pin: Some(vitral_core::tasks::Shortcut { id: r"C:\Photos".into(), file: r"C:\Photos".into(), ..Default::default() }) };
            let picked = match name {
                "desk-item" | "desk-item-more" => Some(one),
                "desk-archive" => Some(Picked { paths: vec![r"C:\Photos.rar".into()], ..Default::default() }),
                "desk-many" => Some(Picked { paths: vec!["a".into(), "b".into()], ..Default::default() }),
                _ => None,
            };
            st.walls_back = true;
            st.desk = State { picked, icons: 48, arrange: false, grid: true, shown: true, sort: Some(Sort::Name), paste: true, office: ["docx", "xlsx", "pptx"].map(|e| New::File(e, None)).into(), terminal: true, git: true, orca: Some("Orca.exe".into()), t3: Some("t3.cmd".into()), folder: name.starts_with("folder").then(|| r"C:\Photos".into()), ..Default::default() };
            What::Menu(Menu::Desk(match name {
                "desk-view" | "folder-view" => Desk::View,
                "desk-sort" => Desk::Sort,
                "desk-new" => Desk::New,
                "desk-more" | "desk-item-more" => Desk::More,
                _ => Desk::Main,
            }))
        }
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-cpu" => What::Menu(Menu::Island(Island::Cpu)),
        "menu-ai" => What::Menu(Menu::Island(Island::Ai)),
        "menu-discord" => What::Menu(Menu::Island(Island::Discord)),
        "menu-github" => What::Menu(Menu::Island(Island::Github)),
        "menu-colour" => What::Menu(Menu::Colour),
        "menu-power" => What::Menu(Menu::Power),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-fetch" => What::Menu(Menu::Fetch(vec![vitral_core::wheel::Engine::WordCraft, vitral_core::wheel::Engine::GridCraft], vitral_core::wheel::Do::Zip, vec![])),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        // For a film, a photo with the colour on its way, tools, many of them, documents, and a program nothing can be done with.
        "wheel" | "wheel-hot" | "wheel-tools" | "wheel-actions" | "wheel-none" | "wheel-words" | "wheel-pdf" | "wheel-pdfs" => {
            use vitral_core::wheel::Mode;
            let (mode, file) = match name {
                "wheel-hot" => (Mode::Convert, "photo.jpg"),
                "wheel-tools" => (Mode::Tools, "photo.jpg"),
                "wheel-actions" => (Mode::Actions, "photo.jpg"),
                "wheel-none" => (Mode::Convert, "program.exe"),
                "wheel-words" => (Mode::Convert, "letter.docx"),
                "wheel-pdf" => (Mode::Convert, "letter.pdf"),
                "wheel-pdfs" => (Mode::Tools, "a.pdf;b.pdf"),
                _ => (Mode::Convert, "film.mov"),
            };
            // Real files show their picture, and then nothing has to be fetched.
            let real = std::env::var("VITRAL_FILES").ok();
            let here = if real.is_some() { vitral_core::wheel::Engine::ALL.to_vec() } else { vec![] };
            let files = real.unwrap_or(file.into()).split(';').map(String::from).collect();
            let mut d = Disc::new(mode, files, here, Default::default());
            (d.hot, d.turn) = if name == "wheel" || name == "wheel-none" { (None, 0.0) } else { (Some(1), 1.0) };
            st.disc = Some(d);
            What::Wheel
        }
        "tip" => What::Tip("Visual Studio Code".into()),
        "caps" => return Some([(0x5B, true), (0x10, true), (0x53, true), (0x09, false), (0x2E, false)].map(|k| What::Cap(k.0, k.1)).into()),
        _ if name.starts_with("setup") || name.starts_with("welcome") => {
            st.setup = name.starts_with("setup");
            st.cfg.only_tools(name.contains("tools"));
            // `welcome17.3`: the tour, at its fourth chapter.
            let (page, chapter) = name.split_once('.').unwrap_or((name, "0"));
            st.chapter = chapter.parse().ok()?;
            What::Welcome(page.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().ok()?)
        }
        // One shortcut changed, another about to be.
        "keys-asked" | "keys-new" | "keys-one" | "keys-two" => {
            use vitral_core::config::{Combo, Cut, Refused};
            st.cfg.general.rekey(Cut::Tray, Combo(Combo::CTRL | Combo::ALT | 0x42));
            st.field = Some(Field::Cut(Cut::Home));
            st.refused = (name == "keys-asked").then_some((Combo(Combo::WIN | 0x41), Refused::Cut(Cut::Quick)));
            st.holding = match name {
                "keys-one" => vec![Combo::ALT],
                "keys-two" => vec![Combo::ALT, Combo::CTRL],
                _ => vec![],
            };
            What::Settings(Page::Keys)
        }
        // All the tools at once, for the picture in the news.
        "tools-on" => {
            let g = &mut st.cfg.general;
            (g.wheel, g.tiles, g.pin, g.snap, g.read) = (true, true, true, true, true);
            What::Settings(Page::Tools)
        }
        _ => match name.split_once('-') {
            Some(("settings", "engines")) => {
                st.cfg.general.wheel = true;
                st.engines = vec![vitral_core::wheel::Engine::FFmpeg, vitral_core::wheel::Engine::WordCraft];
                st.tool = Some(Tool::Wheel);
                What::Settings(Page::Tools)
            }
            // `settings-tool-snap`, and `settings-only-tools` without the rest of Vitral.
            Some(("settings", p)) if p.starts_with("tool-") || p.starts_with("only-") => {
                st.cfg.only_tools(p.starts_with("only-"));
                st.tool = [Tool::Start, Tool::Tabs, Tool::Tiles, Tool::Pin, Tool::Snap, Tool::Wheel, Tool::Clips, Tool::Walls, Tool::Volume, Tool::Tasks].into_iter().find(|t| p.ends_with(&format!("{t:?}").to_lowercase()));
                What::Settings(Page::Tools)
            }
            // The other half of that page.
            Some(("settings", "islands-window")) => {
                st.isles_window = true;
                What::Settings(Page::Islands)
            }
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("island", i)) => What::Island(island(i)?),
            Some(("widget", i)) => What::Widget(island(i)?),
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                match mode {
                    "low" => {
                        st.wide = vec![1];
                        st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender });
                    }
                    "toast" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "code" => {}
                    "idle" => (st.events, st.agents) = (vec![], None),
                    "volume" => st.volume_until = Some(soon),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false, latest: true });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&what, r), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Vitral updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), api: String::new(), size: 1, sum: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

pub fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if st.pal.dark { 0.018 } else { 0.007 }));
    }
    p.fill_gradient(r, radius, &[(0.0, st.pal.tint.0), (1.0, st.pal.tint.1)], false);
    p.stroke(r, radius, 1.0, st.pal.rim);
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        ui.flat = true;
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.accent);
        }
        for s in out.sprites.iter().rev() {
            draw_sprite(p, &st.pal, &s.draw, s.r);
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                let step = r.w / 5.0;
                p.fill(rect(r.x + (i as f32 + 0.19) * step, r.cy() - h / 2.0, step * 0.62, h), step * 0.31, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(s) = &out.sung {
            let w = p.measure(&s.words, s.style.size, s.style.weight) + 2.0;
            for (style, r) in [(s.style, s.r), (TextStyle { color: s.color, ..s.style }, rect(s.r.x, s.r.y, (w * s.done).min(s.r.w), s.r.h))] {
                p.clip(r);
                p.text(&s.words, rect(s.r.x, s.r.y, w, s.r.h), style);
                p.unclip();
            }
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            p.inner(rect(r.x, r.y, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                let o = ui.out;
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32, bare: bool) -> Result<(u32, u32, Vec<u8>, String)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    let column = match list.first() {
        Some(What::Quick(q)) => q.column(),
        _ => None,
    };
    if column.is_some() {
        ctx.w = 480.0;
    }
    let (w, h) = match list.first() {
        None => (ctx.w, ctx.h),
        _ if column.is_some() => (ctx.w, ctx.h),
        Some(What::Cap(..)) => (640.0, 160.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let (mut glasses, mut windows) = (vec![], vec![]);
    let mut show = |p: &mut Painter, ctx: Ctx, what: &What, r: Rect| {
        let q = views::radius(what, r);
        if !bare {
            glass(p, st, r, q);
        }
        let out = view(p, st, ctx, what, r);
        glasses.push([r.x, r.y, r.w, r.h, q]);
        windows.extend(out.thumbs.iter().map(|(_, t)| [r.x + t.x, r.y + t.y, t.w, t.h]));
    };
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            _ if bare => {}
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        if let Some(open) = column {
            for (b, r) in views::quick::column(st, ctx, rect(300.0, 10.0, 160.0, views::bar::H), open) {
                show(p, ctx, &What::Bead(b, open == Some(b)), r);
            }
            return;
        }
        match list.first() {
            None => {
                let all = layout::islands(st, sh, &mut ctx, None);
                for (i, r) in all {
                    show(p, ctx, &What::Island(i), r);
                }
            }
            Some(What::Cap(..)) => {
                let keys: Vec<u16> = list.iter().filter_map(|w| if let What::Cap(k, _) = w { Some(*k) } else { None }).collect();
                for (w, r) in list.iter().zip(views::caps::row(sh, &keys, w / 2.0, h / 2.0)) {
                    show(p, ctx, w, r);
                }
            }
            Some(x) => {
                show(p, ctx, x, rect(40.0, 40.0, w - 80.0, h - 80.0));
            }
        }
    })?;
    Ok((pw, ph, px, serde_json::json!({ "glass": glasses, "windows": windows }).to_string()))
}

/// The same day for the settings, in the language of the user.
pub fn sample(st: &State) -> State {
    let mut s = demo(st.pal.dark, None, None);
    (s.user, s.face, s.look, s.apps) = (st.user.clone(), st.face.clone(), st.look, st.apps.clone());
    let words = ["The river keeps the light we gave it", "and carries it slowly out to sea", "We were only passing through the valley", "Hold the lantern a little higher", "so the water knows our names"];
    s.lyrics = words.iter().enumerate().map(|(i, w)| vitral_core::lyrics::Line { at: [0.0, 80.0, 900.0, 910.0, 920.0][i], words: w.to_string() }).collect();
    let song = |title: &str, artist: &str, ago| vitral_core::heard::Song { title: title.into(), artist: artist.into(), app: String::new(), at: os::util::now() - ago };
    s.heard = vec![song("Slow Rivers", "Paper Boats", 20), song("Northern Lights", "The Quiet Hours", 400), song("Lantern", "Paper Boats", 9000)];
    if vitral_core::i18n::spanish() {
        for (n, t, b) in [(0, "Ana Rojas", "¿Sigue en pie lo de mañana? Llevo las fotos."), (1, "Reunión", "Empieza en 15 minutos")] {
            (s.notes[n].title, s.notes[n].body) = (t.into(), b.into());
        }
        for (e, t) in s.events.iter_mut().zip(["Reunión", "Cena con Ana", "Dentista", "Entrega"]) {
            (e.title, e.place) = (t.into(), String::new());
        }
        for (e, t) in s.todos.iter_mut().zip(["Enviar la boleta", "Regar las plantas", "Comprar los pasajes"]) {
            e.text = t.into();
        }
        s.own[0].title = "Llamar al banco".into();
        for i in &mut s.stash.items {
            if let StashKind::Text(t) = &mut i.kind {
                if t.starts_with("Meet") {
                    *t = "Nos vemos en la entrada, a las 13:00".into();
                }
            }
        }
    }
    s
}

/// A made-up day, so that every view has something to show.
fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![Island::Wallpaper, Island::Github, Island::Cpu, Island::Memory, Island::Pill, Island::Clock, Island::Apps, Island::Ai, Island::Status];
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, spanish: false, accent: None });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    st.main = 1;
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = vitral_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = st.cfg.look.palette(dark, st.accent);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone())));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        others: 0,
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        mic: Some(false),
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy };
    st.stats = os::stats::Stats { cpu: 0.41, gpu: 0.12, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)], down: 1.4e6, up: 9.2e4 };
    st.gpu = (0..60).map(|i| 0.12 + 0.08 * (i as f32 * 0.2).cos()).collect();
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20, gpu: p.1 / 2.0 })
        .collect();
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
    };
    st.senders = [("Mail", "Mail"), ("Notes", "Notes")].map(|(id, name)| (id.into(), name.into())).into();
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent { title: "Call the bank".into(), start: day.at(17 * 60 + 30) }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), orca: Some(2), gemini: None, own: vec![] };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    let who = |id: &str, name: &str, speaks, muted, volume, me| vitral_core::discord::Person { id: id.into(), name: name.into(), face: String::new(), speaks, muted, deaf: name == "Sofia", volume, me, ..Default::default() };
    let people = vec![who("1", "Ada", false, false, 1.0, true), who("2", "Olek", true, false, 1.3, false), who("3", "Mila", false, true, 0.9, false), who("4", "Sofia", false, true, 1.0, false)];
    let mut call = vitral_core::discord::Call { channel: "Lounge".into(), server: "Sunday sailors".into(), people, ..Default::default() };
    call.arrange();
    st.discord = Discord { linked: true, call: Some(call), ..Default::default() };
    st
}

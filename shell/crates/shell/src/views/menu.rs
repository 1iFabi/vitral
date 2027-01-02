//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use vitral_compose::painter::Shared;
use vitral_core::config::{Island, Part, Player};
use vitral_core::i18n::tr;
use vitral_core::color::Color;
use vitral_core::{rect, Rect};
use vitral_core::removal::{self, Remove};
use vitral_core::stash::StashKind;
use vitral_core::wheel::{self, Do};

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
    /// At the right end: that it leads further, or that it is so.
    mark: Option<char>,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// What is wanted most stands on top as round buttons with a word under each.
const HEAD: f32 = 76.0;
const ROUND: f32 = 40.0;
const WORD: (f32, u16) = (11.5, 500);
const LINE: (f32, u16) = (13.0, 450);
/// Marks a line that only says something.
const QUESTION: char = ' ';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
/// What to ask before the computer is no longer at hand, and the word for yes.
pub fn ask(s: Session) -> (&'static str, char, &'static str) {
    match s {
        Session::Lock => (tr("Lock"), g::LOCKED, tr("Lock")),
        Session::Sleep => (tr("Put the PC to sleep?"), g::BEDTIME, tr("Sleep")),
        Session::SignOut => (tr("Sign out?"), g::SIGN_OUT, tr("Sign out")),
        Session::Restart => (tr("Restart the PC?"), g::RESTART_ALT, tr("Restart")),
        Session::ShutDown => (tr("Shut down the PC?"), g::POWER_NEW, tr("Shut down")),
    }
}
/// What is asked before something is downloaded, and how much that is.
pub fn fetching(e: &[vitral_core::wheel::Engine]) -> (String, String) {
    let (names, mb): (Vec<_>, usize) = (e.iter().map(|e| e.name()).collect(), e.iter().map(|e| e.mb()).sum());
    (tr("Download {} for this?").replace("{}", &names.join(" + ")), tr("{} MB, only once").replace("{}", &mb.to_string()))
}
/// The buttons on top, and the rows below them in groups.
type Items = (Vec<Item>, Vec<Option<Item>>);
fn items(st: &State, monitor: isize, m: &Menu) -> Items {
    let top = |glyph, label: &str, act| Item { glyph, label: label.into(), act, bad: false, mark: None };
    let red = |glyph, label: &str, act| Item { bad: true, ..top(glyph, label, act) };
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, mark: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, mark: None });
    let rows = match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            // A folder or a document that was pinned.
            let thing = id.contains(":\\") && ![".exe", ".lnk", ".bat", ".cmd", ".com", ".msc"].iter().any(|e| id.to_lowercase().ends_with(e));
            let pinned = t.is_some_and(|t| t.pinned);
            let admin = (!game && !thing).then(|| Act::Admin(id.clone()));
            let place = search::place(st, id);
            let mut head = vec![];
            if !open {
                head.push(top(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            } else if !game {
                head.push(top(g::ADD, tr("Window"), Act::NewWindow(id.clone())));
            }
            head.push(if pinned { top(g::UNPIN, tr("Unpin"), Act::Unpin(id.clone())) } else { top(g::PIN, tr("Pin"), Act::Pin(id.clone())) });
            let mut v = vec![];
            if open {
                head.push(top(g::CLOSE, tr("Close"), Act::CloseApp(id.clone())));
                // Explorer is also the desktop, and Vitral all that is here.
                if !id.eq_ignore_ascii_case(vitral_core::tasks::EXPLORER) && !st.windows_on(id, monitor).iter().any(|w| st.is_own(w.hwnd)) {
                    head.push(red(g::STOP, tr("End"), Act::EndTask(id.clone())));
                }
                v.extend(admin.map(|a| i(g::SHIELD, tr("Run as administrator"), a)));
                v.extend(place.map(|(glyph, label, act)| i(glyph, label, act)));
                if windows > 1 {
                    // The way to them without a mouse to hover with.
                    v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
                }
                if !v.is_empty() {
                    v.push(None);
                }
            } else {
                head.extend(admin.map(|a| top(g::SHIELD, tr("Admin"), a)));
                head.extend(place.map(|(glyph, _, act)| top(glyph, tr("Folder"), act)));
            }
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            // One that is pinned leaves by being unpinned. This is for those that come whenever they are open.
            if !pinned {
                v.push(i(g::HIDE, tr("Never show on the bar"), Act::HideApp(id.clone())));
            }
            return (head, v);
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut head = vec![top(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            head.extend(pins.into_iter().map(|(glyph, _, act)| top(glyph, if glyph == g::UNPIN { tr("Unpin") } else { tr("Pin") }, act)));
            let (admin, run): (Vec<_>, Vec<_>) = run.into_iter().partition(|r| matches!(r.2, Act::Admin(_)));
            head.extend(admin.into_iter().map(|(glyph, _, act)| top(glyph, tr("Admin"), act)));
            head.extend(gone.into_iter().map(|(glyph, _, act)| red(glyph, tr("Uninstall"), act)));
            return (head, run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)).collect());
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, mark: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Fetch(engines, what, files) => {
            let (question, how) = fetching(engines);
            let line = |label| Some(Item { glyph: QUESTION, label, act: Act::None, bad: false, mark: None });
            vec![line(question), line(how), line(tr("Free; removed in Settings, Tools").into()), None, i(g::DOWNLOAD, tr("Download it"), Act::Fetch(engines.clone(), *what, files.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Ask(s) => {
            let (question, glyph, yes) = ask(*s);
            vec![Some(Item { glyph: QUESTION, label: question.into(), act: Act::None, bad: false, mark: None }), None, i(g::CLOSE, tr("Cancel"), Act::None), i(glyph, yes, Act::Session(*s))]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Off(what) => {
            let act = match what.clone() {
                Off::Island(x) => {
                    let window = st.cfg.bar.with_window.is_some() && crate::layout::with_window(st, monitor);
                    Act::Set(std::rc::Rc::new(move |c| c.bar.put(x, window, false)))
                }
                Off::Part(p) => Act::Set(std::rc::Rc::new(move |c| c.bar.show(p, false))),
                Off::Tray(key) => super::quick::toggle_pin(st, &key),
            };
            // Where what it shows is chosen.
            let page = match &what {
                Off::Island(Island::Ai) => Page::Ai,
                Off::Island(Island::Discord) if !st.discord.linked => Page::Links,
                Off::Part(Part::Music) => Page::Music,
                Off::Part(Part::Weather) => Page::Home,
                Off::Part(Part::Notifications) => Page::Alerts,
                Off::Part(Part::Desktop | Part::Bin) => Page::Bar,
                _ => Page::Islands,
            };
            let mut v = vec![i(g::HIDE, tr("Remove from the bar"), act)];
            let island = match &what {
                Off::Island(i) => Some(*i),
                Off::Part(Part::Music) => Some(Island::Pill),
                Off::Part(Part::Cpu | Part::Gpu) => Some(Island::Cpu),
                Off::Part(Part::Desktop | Part::Bin) => None,
                _ => Some(Island::Status),
            };
            if let Some(x) = island.filter(|_| crate::layout::both(st, monitor)) {
                let low = st.cfg.bar.below.contains(&x);
                v.push(if low { i(g::UP, tr("Move to the top"), Act::Carry(x, false)) } else { i(g::DOWN, tr("Move to the bottom"), Act::Carry(x, true)) });
            }
            v.push(i(g::SETTINGS, tr("Vitral settings"), Act::Open(What::Settings(page))));
            v
        }
        Menu::Power => {
            let ask = |s| Act::Open(What::Menu(Menu::Ask(s)));
            return (
                vec![top(g::LOCK, tr("Lock"), Act::Session(Session::Lock)), top(g::MOON, tr("Sleep"), ask(Session::Sleep)), top(g::RESTART, tr("Restart"), ask(Session::Restart)), top(g::POWER, tr("Shut down"), ask(Session::ShutDown))],
                vec![i(g::SIGN_OUT, tr("Sign out"), ask(Session::SignOut)), None, i(g::SETTINGS, tr("Vitral settings"), Act::Open(What::Settings(Page::General)))],
            );
        }
        Menu::Desk(d) => return desk(st, *d),
        // It is painted by itself.
        Menu::Colour | Menu::Island(_) => return Default::default(),
        Menu::Music => {
            let other = if st.cfg.widgets.player == Player::Classic { Player::Liquid } else { Player::Classic };
            vec![
                i(g::MUSIC_NOTE, if other == Player::Classic { tr("Use the classic player") } else { tr("Use the liquid player") }, Act::Set(std::rc::Rc::new(move |c| c.widgets.player = other))),
                None,
                i(g::HIDE, tr("Remove this widget"), Act::Set(std::rc::Rc::new(|c| c.widgets.music = false))),
            ]
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.out_of_tray().contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(st, key))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Sleep => {
            let mut v: Vec<_> = [15, 30, 45, 60].into_iter().map(|m| i(g::BEDTIME, &format!("{} {m} min", tr("Stop in")), Act::Sleep(Some(m)))).collect();
            if st.track.as_ref().is_some_and(|t| t.playing) {
                v.push(i(g::MUSIC_NOTE, tr("Stop after this song"), Act::Sleep(Some(0))));
            }
            if st.sleep.is_some() {
                v.extend([None, i(g::CLOSE, tr("Keep playing"), Act::Sleep(None))]);
            }
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return Default::default() };
            let head = vec![
                top(g::PASTE, tr("Paste"), Act::Paste(*id)),
                top(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                if x.pinned { top(g::UNPIN, tr("Unpin"), Act::StashPin(*id)) } else { top(g::PIN, tr("Pin"), Act::StashPin(*id)) },
                red(g::DELETE, tr("Delete"), Act::StashDelete(*id)),
            ];
            let mut v = vec![];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            return (head, v);
        }
    };
    (vec![], rows)
}

/// The menu of the desktop, or of what lies on it.
fn desk(st: &State, d: Desk) -> Items {
    use vitral_platform::desktop::{Cmd, Look, New, Sort};
    let s = &st.desk;
    let item = |glyph, label: &str, act, mark| Some(Item { glyph, label: label.into(), act, bad: false, mark });
    let i = |glyph, label: &str, act| item(glyph, label, act, None);
    let to = |glyph, label: &str, d| item(glyph, label, Act::Open(What::Menu(Menu::Desk(d))), Some(g::RIGHT));
    let is = |glyph, label: &str, on: bool, act| item(glyph, label, act, on.then_some(g::CHECK));
    let new = |glyph, label: &str, n, name: &str| i(glyph, label, Act::Desk(Cmd::New(n, name.into())));
    let top = |glyph, label: &str, act| Item { glyph, label: label.into(), act, bad: false, mark: None };
    // It keeps its place while there is nothing to paste, so that the others keep theirs.
    let paste = || top(g::PASTE, tr("Paste"), if s.paste { Act::Desk(Cmd::Paste) } else { Act::None });
    let refresh = || top(g::REFRESH, tr("Refresh"), Act::Desk(Cmd::Refresh));
    let layout = || vec![to(g::ADD, tr("New"), Desk::New), to(g::APPS, tr("View"), Desk::View), to(g::SORT, tr("Sort by"), Desk::Sort), None];
    let windows = || i(g::MORE, tr("More options of Windows"), Act::Desk(Cmd::Windows));
    // What works with coding agents can take a folder over.
    let code = |dir: &std::path::Path| {
        let mut v = vec![];
        if s.orca.is_some() {
            v.push(i(g::CODE, tr("Open in Orca"), Act::Orca(dir.into(), false)));
            if s.git {
                v.push(i(g::ADD, tr("New workspace in Orca"), Act::Orca(dir.into(), true)));
            }
        }
        if s.t3.is_some() {
            v.push(i(g::CODE, tr("Open in T3 Code"), Act::T3(dir.into())));
        }
        v
    };
    let rows = match d {
        Desk::Main if let Some(k) = &s.picked => {
            let verb = |glyph, label, v| i(glyph, label, Act::Desk(Cmd::Verb(v)));
            let does = |glyph, label, v| top(glyph, label, Act::Desk(Cmd::Verb(v)));
            let mut head = vec![does(g::CUT, tr("Cut"), "cut"), does(g::COPY, tr("Copy"), "copy")];
            let mut v = vec![verb(g::WINDOW, tr("Open"), "")];
            // A whole disk is no folder to pack.
            if !k.dir && k.paths.iter().all(|p| wheel::packed(&wheel::ending(p))) {
                v.push(i(g::PACK, tr("Extract here"), Act::Work(Do::Unzip, k.paths.clone())));
            } else if (k.dir || k.paths.len() > 1) && k.paths.iter().all(|p| p.len() > 3) {
                v.push(i(g::PACK, tr("Compress to ZIP"), Act::Work(Do::Zip, k.paths.clone())));
            }
            if let [path] = &k.paths[..] {
                head.push(top(g::RENAME, tr("Rename"), Act::Desk(Cmd::Rename)));
                let runs = |p: &str| [".exe", ".bat", ".cmd", ".msc"].iter().any(|e| p.to_lowercase().ends_with(e));
                let program = runs(path) || k.pin.as_ref().is_some_and(|p| runs(&p.program));
                if program {
                    v.push(verb(g::SHIELD, tr("Run as administrator"), "runas"));
                } else if !k.dir && ![".lnk", ".url"].iter().any(|e| path.to_lowercase().ends_with(e)) {
                    v.push(verb(g::APPS, tr("Open with…"), "openas"));
                }
                if k.dir && s.terminal {
                    v.push(i(g::CODE, tr("Open a terminal here"), Act::Terminal(Some(path.into()))));
                }
                if k.dir {
                    v.extend(code(path.as_ref()));
                }
                if let Some(id) = k.pin.as_ref().map(|p| st.pin_of(p)) {
                    v.push(None);
                    v.push(if st.pins().contains(&id) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id)) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id)) });
                }
            }
            head.push(Item { bad: true, ..does(g::DELETE, tr("Delete"), "delete") });
            v.extend([None, verb(g::INFO, tr("Properties"), "properties"), to(g::MORE, tr("More options"), Desk::More)]);
            return (head, v);
        }
        Desk::More if let Some(k) = &s.picked => {
            let mut v = vec![];
            if k.dir && s.paste {
                v.push(i(g::PASTE, tr("Paste inside"), Act::Desk(Cmd::Verb("paste"))));
            }
            v.extend([i(g::COPY, tr("Copy the path"), Act::Copy(k.paths.join("\n"))), i(g::LINK, tr("Create a shortcut"), Act::Desk(Cmd::Verb("link"))), None, windows()]);
            v
        }
        // In a folder there is nothing about the screen or the bar.
        Desk::Main if let Some(f) = &s.folder => {
            let mut head = vec![paste(), refresh()];
            if s.terminal {
                head.push(top(g::CODE, tr("Terminal"), Act::Terminal(Some(f.clone()))));
            }
            head.push(top(g::COPY, tr("Path"), Act::Copy(f.display().to_string())));
            let mut v = layout();
            v.extend(code(f));
            v.push(windows());
            return (head, v);
        }
        Desk::View if s.folder.is_some() => {
            let icons = |label, n| is(g::APPS, label, s.look == Look::Icons && s.icons == n, Act::Desk(Cmd::Icons(n)));
            let look = |glyph, label, l| is(glyph, label, s.look == l, Act::Desk(Cmd::Look(l)));
            vec![icons(tr("Large icons"), 96), icons(tr("Medium icons"), 48), look(g::SORT, tr("List"), Look::List), look(g::TEXT, tr("Details"), Look::Details)]
        }
        Desk::Main => {
            let mut head = vec![paste(), refresh()];
            if s.terminal {
                head.push(top(g::CODE, tr("Terminal"), Act::Terminal(None)));
            }
            head.push(top(g::PICTURE, tr("Background"), if st.cfg.general.fan { Act::Walls } else { Act::Url("ms-settings:personalization-background".into()) }));
            let mut v = layout();
            v.extend([i(g::SPEED, tr("Task Manager"), Act::Tasks), i(g::SETTINGS, tr("Vitral settings"), Act::Open(What::Settings(Page::General))), None, to(g::MORE, tr("More options"), Desk::More)]);
            return (head, v);
        }
        Desk::More => {
            let mut v = vec![];
            if st.walls_back {
                v.push(i(g::BACK, tr("Back to the last wallpaper"), Act::WallsBack));
            }
            v.extend([i(g::SCREEN, tr("Display"), Act::Url("ms-settings:display".into())), i(g::BRUSH, tr("Personalise"), Act::Url("ms-settings:personalization".into())), None, windows()]);
            v
        }
        Desk::View => {
            let size = |label, n| is(g::APPS, label, s.icons == n, Act::Desk(Cmd::Icons(n)));
            vec![
                size(tr("Large icons"), 96),
                size(tr("Medium icons"), 48),
                size(tr("Small icons"), 32),
                None,
                is(g::SORT, tr("Arrange by themselves"), s.arrange, Act::Desk(Cmd::Arrange)),
                is(g::EVEN, tr("Align to the grid"), s.grid, Act::Desk(Cmd::Grid)),
                is(g::SCREEN, tr("Show the icons"), s.shown, Act::Desk(Cmd::Show)),
            ]
        }
        Desk::Sort => {
            let by = |glyph, label, k| is(glyph, label, s.sort == Some(k), Act::Desk(Cmd::Sort(k)));
            vec![by(g::TEXT, tr("Name"), Sort::Name), by(g::DISK, tr("Size"), Sort::Size), by(g::FILE, tr("Kind"), Sort::Type), by(g::CLOCK, tr("Date"), Sort::Date)]
        }
        Desk::New => {
            let mut v = vec![new(g::FOLDER, tr("Folder"), New::Folder, tr("New folder")), new(g::LINK, tr("Shortcut"), New::Shortcut, tr("New shortcut")), None];
            v.push(new(g::TEXT, tr("Text document"), New::File("txt", None), tr("New text document")));
            for n in &s.office {
                let (label, name) = match n {
                    New::File("docx", _) => (tr("Word document"), tr("New Word document")),
                    New::File("xlsx", _) => (tr("Excel sheet"), tr("New Excel sheet")),
                    _ => (tr("PowerPoint presentation"), tr("New PowerPoint presentation")),
                };
                v.push(new(g::FILE, label, n.clone(), name));
            }
            v
        }
    };
    (vec![], rows)
}

/// What is going to be made has the icon it will have here. Of a shortcut Windows only knows an empty page.
fn kind(act: &Act) -> Option<String> {
    use vitral_platform::desktop::{Cmd, New};
    let ext = match act {
        Act::Desk(Cmd::New(New::Folder, _)) => "",
        Act::Desk(Cmd::New(New::File(ext, _), _)) => ext,
        _ => return None,
    };
    Some(format!("{}{ext}", crate::icons::KIND))
}

/// The wheel of colours, and the row under it.
const WHEEL: f32 = 200.0;
const PAD: f32 = 14.0;
/// The most colour anything of the interface has, as in `Palette`.
const CHROMA: f32 = 0.16;
/// The colour at an angle, that far (0–1) from the middle: exactly the one that buttons and rings will have.
pub fn wheel_at(angle: f32, out: f32) -> Color {
    Color::from_oklch(0.765 + 0.155 * (1.0 - out * CHROMA / 0.05).max(0.0), out * CHROMA, angle)
}
/// Where on the wheel the colour of now is.
pub fn wheel_place(st: &State) -> (f32, f32) {
    let now = st.accent_now();
    // Not every colour of the wheel can be shown as it is: where the pointer left it counts.
    if wheel_at(st.wheel.0, st.wheel.1).hex() == now.hex() {
        return st.wheel;
    }
    let (_, c, h) = now.oklch();
    (h, (c / CHROMA).min(1.0))
}
fn wheel(n: u32) -> std::rc::Rc<vitral_compose::Bitmap> {
    let half = n as f32 / 2.0;
    let px = (0..n * n).flat_map(|i| {
        let (x, y) = ((i % n) as f32 + 0.5 - half, (i / n) as f32 + 0.5 - half);
        let c = wheel_at(y.atan2(x), (x.hypot(y) / half).min(1.0));
        [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0).round() as u8)
    });
    vitral_compose::Bitmap::new(n, n, px.collect())
}
/// The one that leads to it.
pub fn wheel_small(st: &State) -> std::rc::Rc<vitral_compose::Bitmap> {
    st.wheel_small.get_or_init(|| wheel(40)).clone()
}
fn colour(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let r = a.cut_top(WHEEL).center(WHEEL, WHEEL);
    let pic = st.wheel_pic.borrow_mut().get_or_insert_with(|| wheel(400)).clone();
    ui.p.image(&pic, r, WHEEL / 2.0, 1.0);
    let (angle, out) = wheel_place(st);
    let (x, y) = (r.cx() + angle.cos() * out * WHEEL / 2.0, r.cy() + angle.sin() * out * WHEEL / 2.0);
    ui.p.circle(x, y, 13.0, Color::BLACK.alpha(0.25));
    ui.p.circle(x, y, 12.0, Color::WHITE);
    ui.p.circle(x, y, 9.0, wheel_at(angle, out));
    let s = ui.spot(r, tr("Any colour"), WHEEL / 2.0, Act::Slide(Slide::Wheel));
    (s.role, s.glow, s.value) = (Role::Slider, None, angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU);
    a.cut_top(12.0);
    let r = a.cut_top(34.0);
    let button = rect(r.right() - 34.0, r.y, 34.0, 34.0);
    ui.p.fill(button, 12.0, if st.hex { c.accent } else { c.track });
    ui.center("#", button, 15.0, 600, if st.hex { c.on_accent } else { c.dim });
    let s = ui.spot(button, tr("Its number"), 12.0, Act::Hex);
    (s.role, s.tip) = (Role::Toggle(st.hex), Some(tr("Its number").into()));
    let left = rect(r.x, r.y, r.w - 42.0, r.h);
    if st.hex {
        ui.field(left, Field::Accent, "#7aa2f7", None, 13.0);
    } else {
        ui.p.fill(left, 12.0, c.accent);
        ui.center(tr("Your colour"), left, 13.0, 600, c.on_accent);
    }
}

/// The buttons of the call, in their order on the island.
const BUTTONS: [Part; 4] = [Part::Mute, Part::Deafen, Part::Share, Part::Leave];
const BUTTON: f32 = 38.0;

/// What an island shows, behind the gear of its tile in the settings.
fn island(ui: &mut Ui, i: Island) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let name = super::settings::island_name(i);
    let title = a.cut_top(20.0);
    ui.text(name, title, 13.5, 600, c.text);
    a.cut_top(10.0);
    if let Some((what, v)) = super::settings::choices(&st.cfg, i) {
        ui.right(what, title, 12.0, 400, c.faint);
        let from = ui.out.spots.len();
        ui.segments(a.cut_top(34.0), &v.into_iter().map(|(l, on, f)| (l.to_string(), on, Act::Set(f))).collect::<Vec<_>>());
        ui.out.spots[from..].iter_mut().for_each(|s| s.detail = format!("{name}, {what}"));
    } else if i == Island::Discord {
        ui.right(tr("Buttons on the island"), title, 12.0, 400, c.faint);
        for p in BUTTONS {
            let (r, on, label) = (a.cut_top(BUTTON), st.cfg.bar.has(p), super::settings::part_name(p));
            ui.p.icon(super::settings::part_glyph(st, p), rect(r.x, r.y, 20.0, r.h), 15.0, c.dim);
            ui.text(label, rect(r.x + 32.0, r.y, r.w - 80.0, r.h), 13.0, 400, c.text);
            ui.toggle(r, 0.0, 10.0, on, label, Act::Set(std::rc::Rc::new(move |c| c.bar.show(p, !on))));
        }
    } else {
        ui.field(a.cut_top(34.0), Field::Github, tr("GitHub user name"), None, 13.0);
    }
    a.cut_top(10.0);
    match i {
        Island::Github => drop(ui.para(tr("Shows public contributions of this user"), a, 12.0, c.faint)),
        Island::Discord => drop(ui.button(a.cut_top(32.0), None, tr("Connections"), Kind::Normal, Act::Open(What::Settings(Page::Links)))),
        Island::Ai => drop(ui.button(a.cut_top(32.0), None, tr("Accounts and numbers"), Kind::Normal, Act::Open(What::Settings(Page::Ai)))),
        _ => {}
    }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if let Menu::Island(i) = m {
        let more = match i {
            Island::Github => 10.0 + sh.measure(tr("Shows public contributions of this user"), 12.0, 400, Some(300.0 - 2.0 * PAD)).1,
            Island::Ai => 42.0,
            Island::Discord => BUTTONS.len() as f32 * BUTTON - 34.0 + 42.0,
            _ => 0.0,
        };
        return (300.0, 64.0 + 2.0 * PAD + more);
    }
    if *m == Menu::Colour {
        return (WHEEL + 2.0 * PAD, WHEEL + 12.0 + 34.0 + 2.0 * PAD);
    }
    let (head, v) = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, LINE.0, if i.glyph == QUESTION { 600 } else { LINE.1 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0).ceil() + 68.0 + if v.iter().flatten().any(|i| i.mark.is_some()) { 26.0 } else { 0.0 };
    // All of them as wide as the longest word.
    let word = head.iter().map(|i| sh.measure(&i.label, WORD.0, WORD.1, None).0.ceil() + 8.0).fold(58.0, f32::max);
    let top = if head.is_empty() { 0.0 } else { HEAD + if v.is_empty() { 0.0 } else { GAP } };
    (w.max(word * head.len() as f32 + 14.0), top + v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

fn line(ui: &Ui, r: Rect) {
    ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, ui.c.line);
}
pub fn draw(ui: &mut Ui, m: &Menu) {
    if *m == Menu::Colour {
        return colour(ui);
    }
    if let Menu::Island(i) = m {
        return island(ui, *i);
    }
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    let (head, rows) = items(ui.st, ui.ctx.monitor, m);
    let grouped = !head.is_empty();
    if grouped {
        let r = a.cut_top(HEAD);
        let w = r.w / head.len() as f32;
        for (n, i) in head.into_iter().enumerate() {
            let q = rect(r.x + n as f32 * w, r.y, w, r.h);
            let off = matches!(i.act, Act::None);
            let faded = |col: Color| if off { c.faint } else { col };
            let disc = rect(q.cx() - ROUND / 2.0, q.y + 7.0, ROUND, ROUND);
            ui.p.fill(disc, ROUND / 2.0, c.card);
            ui.p.icon(i.glyph, disc, 16.0, faded(if i.bad { c.bad } else { c.text }));
            ui.center(&i.label, rect(q.x, disc.bottom() + 4.0, q.w, 18.0), WORD.0, WORD.1, faded(c.dim));
            if !off {
                ui.spot(q.inset(1.0, 0.0), &i.label, 13.0, i.act);
            }
        }
        if !rows.is_empty() {
            line(ui, a.cut_top(GAP));
        }
    }
    // Under the buttons only the first of a group has its picture: the groups are seen at a glance.
    // What works on archives has one too, to be told from what only opens them.
    let mut first = true;
    for i in rows {
        let Some(i) = i else {
            line(ui, a.cut_top(GAP));
            first = true;
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), LINE.0, 600, c.text);
            continue;
        }
        let own = kind(&i.act).and_then(|k| ui.st.icon(&k));
        let work = matches!(i.act, Act::Work(..));
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let pic = q.cut_left(16.0);
        if let Some(b) = own {
            ui.p.image_fit(&b, pic.center(20.0, 20.0), 1.0);
        } else if first || work || !grouped {
            ui.p.icon(i.glyph, pic, 14.0, if i.bad { c.bad } else { c.dim });
        }
        first = false;
        q.cut_left(12.0);
        if let Some(m) = i.mark {
            ui.p.icon(m, q.cut_right(14.0), if m == g::CHECK { 13.0 } else { 10.0 }, if m == g::CHECK { c.accent } else { c.faint });
        }
        ui.text(&i.label, q, LINE.0, LINE.1, if i.bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_platform::desktop::{Cmd, Picked};
    #[test]
    fn the_wheel_gives_back_the_colour_it_was_asked_for() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        for n in 0..24 {
            let at = (n as f32 * 0.26, n as f32 / 23.0);
            st.cfg.look.accent = wheel_at(at.0, at.1).hex();
            st.wheel = at;
            assert_eq!(wheel_place(&st), at, "the knob stays under the pointer");
            assert!(vitral_core::color::Palette::new(true, wheel_at(at.0, at.1), 0.5).accent.contrast(Color::BLACK) > 5.0);
        }
        // One that was typed has its place too, on the wheel.
        st.cfg.look.accent = "#ff0000".into();
        let (_, out) = wheel_place(&st);
        assert!((0.0..=1.0).contains(&out));
    }
    #[test]
    fn what_is_new_has_its_own_icon() {
        use vitral_platform::desktop::New;
        let of = |n| kind(&Act::Desk(Cmd::New(n, String::new())));
        assert_eq!(of(New::Folder).as_deref(), Some("kind:"));
        assert_eq!(of(New::File("xlsx", None)).as_deref(), Some("kind:xlsx"));
        assert_eq!((of(New::Shortcut), kind(&Act::Tasks)), (None, None));
    }
    /// Fewer rows, but nothing that could be done before is out of reach.
    #[test]
    fn everything_is_still_there() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        st.desk.paste = true;
        st.desk.terminal = true;
        st.desk.picked = Some(Picked { paths: vec![r"C:\Photos".into()], dir: true, ..Default::default() });
        let all = |st: &State| [Desk::Main, Desk::More].into_iter().flat_map(|d| { let (h, r) = desk(st, d); h.into_iter().chain(r.into_iter().flatten()) }).map(|i| i.act).collect::<Vec<_>>();
        let acts = all(&st);
        for v in ["", "cut", "copy", "paste", "link", "delete", "properties"] {
            assert!(acts.iter().any(|a| matches!(a, Act::Desk(Cmd::Verb(x)) if *x == v)), "{v}");
        }
        assert!(acts.iter().any(|a| matches!(a, Act::Desk(Cmd::Rename))) && acts.iter().any(|a| matches!(a, Act::Desk(Cmd::Windows))) && acts.iter().any(|a| matches!(a, Act::Terminal(Some(_)))));
        // Orca and T3 Code only where they are, and a workspace only of what Git looks after.
        let orca = |st: &State| [false, true].map(|new| all(st).iter().any(|a| matches!(a, Act::Orca(p, n) if *n == new && p.ends_with("Photos"))));
        let t3 = |st: &State| all(st).iter().any(|a| matches!(a, Act::T3(_)));
        assert!(orca(&st) == [false; 2] && !t3(&st));
        (st.desk.orca, st.desk.t3) = (Some("Orca.exe".into()), Some("t3.cmd".into()));
        assert!(orca(&st) == [true, false] && t3(&st));
        st.desk.git = true;
        assert_eq!(orca(&st), [true; 2]);
        let file = st.desk.picked.replace(Picked { paths: vec![r"C:\Photos".into()], ..Default::default() });
        assert!(orca(&st) == [false; 2] && !t3(&st), "a file is no folder");
        (st.desk.picked, st.desk.folder) = (None, Some(r"C:\Photos".into()));
        assert!(orca(&st) == [true; 2] && t3(&st));
        (st.desk.picked, st.desk.folder) = (file, None);
        // Several at once have no one name.
        st.desk.picked = Some(Picked { paths: vec!["a".into(), "b".into()], ..Default::default() });
        assert!(!all(&st).iter().any(|a| matches!(a, Act::Desk(Cmd::Rename))));
        for folder in [None, Some(r"C:\Photos".into())] {
            (st.desk.picked, st.desk.folder) = (None, folder);
            let main = desk(&st, Desk::Main).0;
            st.desk.paste = false;
            let bare = desk(&st, Desk::Main).0;
            assert_eq!(main.iter().map(|i| &i.label).collect::<Vec<_>>(), bare.iter().map(|i| &i.label).collect::<Vec<_>>(), "nothing moves");
            assert!(matches!(bare[0].act, Act::None));
            st.desk.paste = true;
        }
    }
}

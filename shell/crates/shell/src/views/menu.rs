//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;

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
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, mark: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, mark: None });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, mark: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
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
                Off::Island(x) => Act::Set(std::rc::Rc::new(move |c| c.bar.order.retain(|i| *i != x))),
                Off::Part(p) => Act::Set(std::rc::Rc::new(move |c| c.bar.show(p, false))),
                Off::Tray(key) => super::quick::toggle_pin(st, &key),
            };
            vec![i(g::HIDE, tr("Remove from the bar"), act)]
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Open(What::Menu(Menu::Ask(Session::Sleep)))),
            i(g::SIGN_OUT, tr("Sign out"), Act::Open(What::Menu(Menu::Ask(Session::SignOut)))),
            None,
            i(g::RESTART, tr("Restart"), Act::Open(What::Menu(Menu::Ask(Session::Restart)))),
            i(g::POWER, tr("Shut down"), Act::Open(What::Menu(Menu::Ask(Session::ShutDown)))),
            None,
            i(g::SETTINGS, tr("Vitral settings"), Act::Open(What::Settings(Page::General))),
        ],
        Menu::Desk(d) => desk(st, *d),
        Menu::Music => vec![i(g::HIDE, tr("Remove this widget"), Act::Set(std::rc::Rc::new(|c| c.widgets.music = false)))],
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
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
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
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// The menu of the empty desktop.
fn desk(st: &State, d: Desk) -> Vec<Option<Item>> {
    use smooth_core::config::Balance;
    use smooth_platform::desktop::{Cmd, New, Sort};
    let s = &st.desk;
    let item = |glyph, label: &str, act, mark| Some(Item { glyph, label: label.into(), act, bad: false, mark });
    let i = |glyph, label: &str, act| item(glyph, label, act, None);
    let to = |glyph, label: &str, d| item(glyph, label, Act::Open(What::Menu(Menu::Desk(d))), Some(g::RIGHT));
    let is = |glyph, label: &str, on: bool, act| item(glyph, label, act, on.then_some(g::CHECK));
    let new = |glyph, label: &str, n, name: &str| i(glyph, label, Act::Desk(Cmd::New(n, name.into())));
    match d {
        Desk::Main => {
            let mut v = vec![to(g::APPS, tr("View"), Desk::View), to(g::SORT, tr("Sort by"), Desk::Sort), i(g::REFRESH, tr("Refresh"), Act::Desk(Cmd::Refresh)), None];
            if s.paste {
                v.push(i(g::PASTE, tr("Paste"), Act::Desk(Cmd::Paste)));
            }
            v.extend([to(g::ADD, tr("New"), Desk::New), None]);
            if s.terminal {
                v.push(i(g::CODE, tr("Open a terminal here"), Act::Terminal));
            }
            v.extend([
                i(g::SCREEN, tr("Display"), Act::Url("ms-settings:display".into())),
                i(g::PICTURE, tr("Personalise"), Act::Url("ms-settings:personalization".into())),
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                None,
                to(g::EVEN, tr("Symmetry of the bar"), Desk::Bar),
                i(g::SETTINGS, tr("Vitral settings"), Act::Open(What::Settings(Page::General))),
                None,
                i(g::MORE, tr("More options of Windows"), Act::Desk(Cmd::Windows)),
            ]);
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
        Desk::Bar => {
            let way = |glyph, label, b: Balance| is(glyph, label, st.cfg.bar.balance == b, Act::Set(std::rc::Rc::new(move |c| c.bar.balance = b)));
            let all = super::settings::balances();
            all.into_iter().zip([g::EDIT, g::EVEN, g::SORT, g::FOCUS]).map(|((b, words), glyph)| way(glyph, words, b)).collect()
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0 + if v.iter().flatten().any(|i| i.mark.is_some()) { 26.0 } else { 0.0 }, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        ui.p.icon(i.glyph, q.cut_left(16.0), 14.0, if i.bad { c.bad } else { c.dim });
        q.cut_left(12.0);
        if let Some(m) = i.mark {
            ui.p.icon(m, q.cut_right(14.0), if m == g::CHECK { 13.0 } else { 10.0 }, if m == g::CHECK { c.accent } else { c.faint });
        }
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

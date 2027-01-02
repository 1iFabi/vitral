//! The first run, for somebody who knows nothing of computers: one question a page, a summary, and what to try. Of a downloaded file, this is the installer.
use crate::icons::SHOW;
use crate::state::*;
use crate::ui::*;
use vitral_compose::{Align, TextStyle};
use vitral_core::color::Color;
use vitral_core::config::{Config, Cut, Glass, Island, MotionStyle, Player, Size, SwitchStyle, Theme};
use vitral_core::i18n::{spanish, tr};
use vitral_core::{rect, Rect};
use std::rc::Rc;

pub const SIZE: (f32, f32) = (900.0, 650.0);

/// The page that sums it up and has the button that ends it.
pub const LAST: u8 = 16;
/// What one can do with it, once it is there.
pub const GUIDE: u8 = LAST + 1;
/// All of Vitral, or only some of its tools.
const WHICH: u8 = GUIDE + 1;
const TASKS: u8 = WHICH + 1;
const FAN: u8 = TASKS + 1;
/// The end of the installer: one button.
const READY: u8 = FAN + 1;
/// A look at a file with the space bar.
const PEEK: u8 = READY + 1;
/// The search without the Windows key.
const SEARCH: u8 = PEEK + 1;
/// The islands above or below, how Alt+Tab looks, and which player.
const WHERE: u8 = SEARCH + 1;
const STYLE: u8 = WHERE + 1;
const PLAYER: u8 = STYLE + 1;
/// Tools that are off until they are chosen, all on one page.
const MORE: u8 = PLAYER + 1;
/// What can be done with a file that is being dragged.
const WHEEL: u8 = MORE + 1;
/// What is new since the last version, one thing a page. These come after an update, not in the installer.
pub const NEWS: u8 = WHEEL + 1;
/// How many of them have a picture. One more lists what works better.
const PICTURED: u8 = 6;
const LAST_NEWS: u8 = NEWS + PICTURED;

pub fn size(step: u8) -> (f32, f32) {
    if is_news(step) { (640.0, 612.0) } else { SIZE }
}
/// The scale at which the installer leaves some of the screen to be seen, `h` pixels tall. Its letters stay readable.
/// The `size` that is chosen in it is always to be seen, as long as the window is on the screen.
pub fn fitting(scale: f32, size: f32, h: f32) -> f32 {
    (scale.min((0.7 * h / SIZE.1).max(0.9)) * size).min(0.95 * h / SIZE.1)
}
pub fn is_news(step: u8) -> bool {
    (NEWS..=LAST_NEWS).contains(&step)
}
/// Whether leaving this page is leaving before the end.
pub fn skips(step: u8) -> bool {
    is_news(step) && step != LAST_NEWS
}

/// The pages from first to last. What the answers make pointless is left out.
fn flow(st: &State) -> Vec<u8> {
    let mut v = vec![0];
    if st.setup {
        v.push(WHICH);
    }
    if st.cfg.general.only {
        v.extend([FAN, TASKS, SEARCH, 7, PEEK, 11, 9, MORE, WHEEL, 8, 2]);
        if !st.cfg.general.search_key {
            v.retain(|p| *p != 7);
        }
    } else {
        v.extend(1..=8);
        v.push(PEEK);
        v.extend(9..=13);
        v.extend([FAN, MORE, WHEEL, 14]);
        if !st.cfg.general.win_key {
            // Without Vitral's search there is nothing that would find files.
            v.retain(|p| *p != 7);
        }
    }
    let g = &st.cfg.general;
    for (after, more, wanted) in [(5, WHERE, g.replace_taskbar), (9, STYLE, g.alt_tab), (13, PLAYER, st.cfg.widgets.music)] {
        if let Some(i) = v.iter().position(|p| *p == after).filter(|_| wanted) {
            v.insert(i + 1, more);
        }
    }
    v.extend([15, LAST]);
    v.push(if st.setup { READY } else { GUIDE });
    v
}
/// The page before this one.
fn back(st: &State, step: u8) -> u8 {
    let v = flow(st);
    match v.iter().position(|p| *p == step) {
        Some(i) => v[i.saturating_sub(1)],
        None => LAST,
    }
}
/// Which of the questions this is, and how many there are.
fn count(st: &State, step: u8) -> Option<(usize, usize)> {
    let v: Vec<u8> = flow(st).into_iter().filter(|p| !matches!(*p, 0 | 1 | WHICH | LAST | READY | GUIDE)).collect();
    Some((v.iter().position(|p| *p == step)? + 1, v.len()))
}

/// Where the words end and the things to look at begin.
const SPLIT: f32 = 427.0;
const CORNER: f32 = 28.0;
/// The strip along the bottom with the buttons.
const FOOT: f32 = 66.0;

pub fn draw(ui: &mut Ui, step: u8) {
    if is_news(step) {
        // No cross: it is easily pressed by mistake.
        return news(ui, step);
    }
    page(ui, step);
    let a = ui.p.area();
    for (i, (icon, name, act)) in [(g::CLOSE, tr("Close"), leave(step, ui.st.setup)), (g::MINIMISE, tr("Minimize"), Act::Minimise)].into_iter().enumerate() {
        let r = rect(a.right() - 48.0 - i as f32 * 38.0, a.y + 14.0, 34.0, 34.0);
        // They can lie on a picture.
        ui.p.circle(r.cx(), r.cy(), 15.0, Color::BLACK.alpha(0.42));
        ui.p.icon(icon, r, 12.0, Color::WHITE);
        ui.spot(r, name, 17.0, act);
    }
}
fn go(n: u8) -> Act {
    Act::Open(What::Welcome(n))
}
fn page(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let all = ui.p.area();
    if step == 0 {
        shown(ui, "cover", all, 1.0);
        // The picture is dark whatever the theme.
        ui.p.fill_gradient(all, CORNER, &[(0.0, Color::BLACK.alpha(0.45)), (0.55, Color::BLACK.alpha(0.0))], true);
        ui.c.text = Color::WHITE;
        let mut a = rect(all.x + 52.0, all.y + 188.0, 420.0, 260.0);
        a.cut_top(110.0);
        let r = a.cut_top(66.0);
        let w = ui.p.measure("Vitral ", 54.0, 700);
        ui.text("Vitral ", r, 54.0, 700, Color::WHITE);
        ui.text("Shell", rect(r.x + w, r.y, r.w - w, r.h), 54.0, 300, Color::WHITE);
        ui.button(rect(all.right() - 182.0, all.bottom() - 76.0, 150.0, 44.0), None, tr("Let’s begin"), Kind::Primary, next(st, step));
        return;
    }
    if step == READY {
        shown(ui, "cover", all, 1.0);
        ui.button(all.center(220.0, 58.0), None, tr("Install"), Kind::Primary, next(st, step));
        return;
    }
    // Where the glass is chosen it is seen as it is; elsewhere it is calmer, to read on.
    if step != 3 {
        ui.p.fill(all, CORNER, c.solid.alpha(0.6));
    }
    let mut right = all;
    let mut foot = right.cut_bottom(FOOT);
    ui.p.fill(rect(foot.x, foot.y, foot.w, 1.0), 0.0, c.line);
    foot.cut_left(40.0);
    foot.cut_right(24.0);
    let mut foot = foot.center(foot.w, 42.0);
    let mut a = right.cut_left(SPLIT);
    a.cut_left(40.0);
    a.cut_right(28.0);
    a.cut_top(36.0);
    a.cut_bottom(24.0);
    // The way on is always in the same place, and the way back beside it.
    let (name, wide) = match step {
        1 => (tr("Step by step"), 150.0),
        LAST if st.cfg.general.only && chosen(st).next().is_none() => (tr("Choose a tool"), 170.0),
        LAST => (tr("Done"), 132.0),
        GUIDE => (if ended(st) { tr("Done") } else { tr("Next") }, 132.0),
        _ => (tr("Continue"), 132.0),
    };
    ui.button(foot.cut_right(wide), None, name, Kind::Primary, next(st, step));
    foot.cut_right(8.0);
    if step == LAST && st.setup {
        ui.button(foot.cut_right(176.0), None, tr("Try without installing"), Kind::Normal, go(GUIDE));
        foot.cut_right(8.0);
    }
    if step == GUIDE && st.chapter > 0 {
        ui.button(foot.cut_right(84.0), None, tr("Back"), Kind::Quiet, Act::Chapter(st.chapter - 1));
        foot.cut_right(16.0);
    } else if step != GUIDE || st.setup {
        let to = if step == LAST && flow(st).contains(&st.asked_at) && !matches!(st.asked_at, 0 | READY | GUIDE) { st.asked_at } else { back(st, step) };
        ui.button(foot.cut_right(84.0), None, tr("Back"), Kind::Quiet, go(to));
        foot.cut_right(16.0);
    }
    if st.setup && step != 1 {
        let note = if step == GUIDE { tr("You are trying it out and nothing is saved. To install it, open the installer again.") } else if step == LAST { tr("Nothing is installed yet. If you only try it, what you chose is lost when you quit.") } else if st.cfg.general.only { tr("Nothing is installed yet.") } else { tr("What you see around this window is a preview: it changes as you choose. Nothing is installed yet.") };
        // Two lines of about the same length.
        let r = foot.cut_left(foot.w.min(400.0));
        let high = ui.p.shared().measure(note, 13.0, 400, Some(r.w)).1;
        ui.para(note, r.center(r.w, high), 13.0, c.dim);
    }
    if step == GUIDE && !st.setup {
        // The way out from any chapter.
        let name = tr("Go to Settings");
        let wide = ui.p.measure(name, 13.0, 600) + 32.0;
        ui.button(foot.cut_left(wide), None, name, Kind::Normal, Act::Open(What::Settings(Page::General)));
    }
    let asked = count(st, step);
    if step == LAST || asked.is_some() {
        let mut top = a.cut_top(30.0);
        let (name, to) = if step == LAST { (tr("Back to the start"), flow(st)[1]) } else { (tr("Go to the summary"), LAST) };
        ui.button(top.cut_right(146.0), None, name, Kind::Normal, go(to));
        if let Some((n, of)) = asked {
            ui.text(&format!("{n} {} {of}", tr("of")), top, 13.0, 600, c.dim);
        }
        a.cut_top(16.0);
    }
    match step {
        1 => {
            title(ui, &mut a, tr("A new face for your Windows"));
            say(ui, &mut a, tr("Vitral changes how Windows looks and is used: the bar with your apps, the search, the messages, the volume. Your files and programs are not touched."), c.text);
            let had = if st.setup { crate::install::is_there() } else { st.cfg.general.welcomed };
            say(ui, &mut a, if had { tr("You have it already: your settings are kept.") } else { tr("You choose what changes, and nothing is installed until you say so at the end.") }, c.dim);
            say(ui, &mut a, tr("You can go back: quit Vitral and your usual taskbar returns."), c.dim);
            if st.setup {
                say(ui, &mut a, tr("What you see around this window is a preview, not the full version yet: it changes as you choose, so that you see how each thing looks. The Windows taskbar and keys stay as they are until you install. If you close this window, the preview goes."), c.text);
            }
            let mut hurry = a.cut_bottom(58.0);
            ui.button(hurry.cut_right(146.0).center(146.0, 36.0), None, tr("Go to the summary"), Kind::Normal, go(LAST));
            hurry.cut_right(12.0);
            ui.text(tr("In a hurry?"), hurry.cut_top(21.0), 14.0, 600, c.text);
            ui.para(tr("Everything is already chosen."), hurry, 13.0, c.dim);
            fast(ui, right);
        }
        WHICH => {
            title(ui, &mut a, tr("What do you want to install?"));
            say(ui, &mut a, tr("All of Vitral changes how Windows looks. If you like it as it is, take only the tools that are of use to you."), c.text);
            say(ui, &mut a, tr("The tools show nothing on the screen: each one opens with its keys, and the rest of Vitral is not there."), c.dim);
            say(ui, &mut a, tr("It can be changed later by opening the installer again."), c.dim);
            made(ui, a, tr("Rust is a language for programs that are fast and light. Vitral talks straight to Windows, with no browser inside: that is why everything opens at once and uses so little. At rest, all of Vitral uses 25 MB of memory; the bar, Start and search of Windows, 140 MB."));
            let only = st.cfg.general.only;
            let which = |o: bool| set(move |c| c.only_tools(o));
            halves(ui, right, [("taskbar", tr("All of Vitral"), tr("The bar, the search, the messages and the tools."), !only, which(false)), ("fan", tr("Only the tools"), tr("Windows stays as it is; you choose which ones."), only, which(true))]);
        }
        2 => {
            title(ui, &mut a, tr("How should it look?"));
            say(ui, &mut a, tr("Only the colours change. Choose the one that is easiest for you to read; it can be changed later."), c.text);
            let mut q = a.cut_bottom(114.0);
            ui.text(tr("Colour of the details"), q.cut_top(22.0), 14.0, 600, c.text);
            let mut line = q.cut_top(36.0);
            super::settings::swatches(ui, line.cut_left(340.0));
            ui.para(tr("With A, Vitral takes it from your wallpaper. The wheel has all the others, and there you can also write the code of one, like #7aa2f7."), q, 13.0, c.dim);
            let t = st.cfg.look.theme;
            let set = |t: Theme| set(move |c| c.look.theme = t);
            let all = vec![
                Tile("dark", tr("Dark"), tr("Easier on the eyes at night."), t == Theme::Dark, set(Theme::Dark)),
                Tile("light", tr("Light"), tr("Clear glass and dark letters."), t == Theme::Light, set(Theme::Light)),
                Tile("auto", tr("Like Windows"), tr("Changes when Windows does."), t == Theme::Auto, set(Theme::Auto)),
            ];
            rows(ui, right, 1.42, true, all);
        }
        3 => {
            title(ui, &mut a, tr("What should the glass be like?"));
            say(ui, &mut a, tr("It is what the bar and every window of Vitral are made of. This very window changes as you choose."), c.text);
            say(ui, &mut a, tr("Live and Wallpaper look the same while there is only the wallpaper behind. The difference shows when Vitral is over a window, as in the pictures."), c.dim);
            say(ui, &mut a, tr("If your PC is old or runs on battery, Wallpaper or Solid suit it best."), c.dim);
            let now = (st.cfg.look.glass, st.cfg.look.frosted());
            let all = [
                ("glass-liquid", tr("Liquid"), tr("Thick glass: things bend at the edges. The prettiest, and the most work for the PC."), Glass::Liquid, false),
                ("glass-frosted", tr("Frosted"), tr("Between Liquid and Live: blurred in the middle, and things bend at the edges."), Glass::Liquid, true),
                ("glass-live", tr("Live"), tr("Steamed-up glass: what is behind shows blurred, even while it moves."), Glass::Live, false),
                ("glass-wallpaper", tr("Wallpaper"), tr("Always your wallpaper, blurred, even over a window. Less work for the PC."), Glass::Wallpaper, false),
                ("glass-solid", tr("Solid"), tr("One plain colour. The easiest to read and the least work."), Glass::Solid, false),
            ];
            rows(ui, right, 1.62, true, all.into_iter().map(|(pic, name, what, g, frosted)| Tile(pic, name, what, now == (g, frosted), set(move |c| c.look.set_glass(g, frosted)))).collect());
        }
        4 => {
            title(ui, &mut a, tr("What is comfortable for you?"));
            say(ui, &mut a, tr("It changes at once, so try them."), c.text);
            let mut q = right;
            ui.p.fill(rect(q.x, q.y, 1.0, q.h), 0.0, c.line);
            q.cut_left(32.0);
            q.cut_right(32.0);
            q.cut_top(40.0);
            ui.text(tr("Size of the letters and buttons of Vitral"), q.cut_top(28.0), 13.0, 600, c.dim);
            let size = st.cfg.general.size;
            let room = ui.ctx.h * size.factor();
            for (s, name) in [(Size::Small, tr("Small")), (Size::Normal, tr("Normal")), (Size::Large, tr("Large")), (Size::Larger, tr("Larger"))] {
                // One in which this window does not fit could not be undone here. The installer always fits.
                if !st.setup && s != size && room / s.factor() < SIZE.1 + 24.0 {
                    continue;
                }
                let r = q.cut_top(66.0);
                option(ui, r, name, "", s == size, set(move |c| c.general.size = s));
                ui.right("Aa", r, 30.0 * s.factor() / size.factor(), 600, if s == size { c.text } else { c.dim });
            }
            q.cut_top(30.0);
            ui.text(tr("How things move"), q.cut_top(28.0), 13.0, 600, c.dim);
            let style = st.cfg.look.style;
            for (s, name, what) in [
                (MotionStyle::Springy, tr("Springy"), tr("Things open with a small bounce. Livelier.")),
                (MotionStyle::Calm, tr("Calm"), tr("Things open softly, without bouncing.")),
            ] {
                option(ui, q.cut_top(72.0), name, what, s == style, set(move |c| c.look.style = s));
            }
        }
        WHERE => {
            title(ui, &mut a, tr("Where do you want the islands?"));
            say(ui, &mut a, tr("The islands are the small capsules with the clock, the music and the network. Your apps are always at the bottom."), c.text);
            say(ui, &mut a, tr("If you are used to having everything below, as in Windows, choose the bottom."), c.dim);
            say(ui, &mut a, tr("Later you can also move them one by one: drag an island up or down, or right-click it."), c.dim);
            let (top, below) = above_or_below(st);
            let all = || Island::ALL.iter().copied().filter(|i| *i != Island::Apps).collect();
            halves(ui, right, [("taskbar", tr("At the top"), tr("The islands above, and your apps below."), top, set(|c| c.bar.below.clear())), ("where-below", tr("At the bottom"), tr("Everything in one row, beside your apps."), below, set(move |c| c.bar.below = all()))]);
        }
        STYLE => {
            title(ui, &mut a, tr("Which Alt+Tab do you like best?"));
            say(ui, &mut a, tr("All four do the same: hold Alt, press Tab until you reach the window you want, and let go."), c.text);
            say(ui, &mut a, tr("If you are not sure, leave the first one: it is the one we recommend."), c.dim);
            say(ui, &mut a, tr("It can be changed later: Settings > Tools."), c.dim);
            let now = st.cfg.general.alt_tab_style;
            let all = [
                ("alttab", tr("Side by side"), tr("Recommended. All the windows as pictures, the latest first."), SwitchStyle::Grid),
                ("alttab-live", tr("The real window"), tr("You see the chosen one where it is, and the others in a row below."), SwitchStyle::Live),
                ("alttab-groups", tr("In groups"), tr("Sorted by what they are for: work, chats, music. You can change the groups."), SwitchStyle::Groups),
                ("alttab-glass", tr("As stained glass"), tr("The screen breaks into panes, one for each window. The most showy."), SwitchStyle::Glass),
            ];
            rows(ui, right, 1.62, true, all.into_iter().map(|(pic, name, what, s)| Tile(pic, name, what, now == s, set(move |c| c.general.alt_tab_style = s))).collect());
        }
        PLAYER => {
            title(ui, &mut a, tr("Which music player do you want?"));
            say(ui, &mut a, tr("Both show the song that is playing on the wallpaper, and can pause, skip and change the volume."), c.text);
            say(ui, &mut a, tr("Drag it to where you want it. To change to the other one, right-click it."), c.dim);
            let now = st.cfg.widgets.player;
            let which = |p: Player| set(move |c| c.widgets.player = p);
            halves(ui, right, [("song", tr("Liquid"), tr("The title fills with colour as the song goes on."), now == Player::Liquid, which(Player::Liquid)), ("song-classic", tr("Classic"), tr("With a bar for the song and one for the volume."), now == Player::Classic, which(Player::Classic))]);
        }
        MORE => {
            title(ui, &mut a, tr("Do you want any of these?"));
            say(ui, &mut a, tr("Press the ones you want, or none. Side by side arranges your windows as soon as Vitral is open; the other two wait for their keys."), c.text);
            say(ui, &mut a, tr("In the settings each one has a page of its own, with what can be changed in it."), c.dim);
            rows(ui, right, 1.05, false, more(st).into_iter().filter(|t| t.step == MORE).map(|t| Tile(if t.pic == "tiles" { "tiles-tall" } else { t.pic }, t.name, t.what, t.on, set(t.turn))).collect());
        }
        WHEEL => {
            title(ui, &mut a, tr("Do you want the file wheel?"));
            say(ui, &mut a, tr(super::tools::WHEEL), c.text);
            say(ui, &mut a, tr("When it converts or compresses, your file stays as it is: the new one lies beside it."), c.dim);
            let on = st.cfg.general.wheel;
            let mut q = a.cut_bottom(132.0);
            for (name, yes) in [(tr("Yes"), true), (tr("No"), false)] {
                option(ui, q.cut_top(66.0), name, "", on == yes, set(move |c| c.general.wheel = yes));
            }
            rows(ui, right, 1.2, false, super::tools::wheel().into_iter().map(|(pic, key, name, what)| Tile(pic, name, what, false, Act::None).with(key)).collect());
        }
        14 => {
            title(ui, &mut a, tr("What do you want to see on the bar?"));
            say(ui, &mut a, tr("The islands are small capsules, each with one fact. Press the ones you want, or none."), c.text);
            let cfg = &st.cfg;
            let all = islands().map(|i| {
                let on = cfg.bar.order.contains(&i);
                let (pic, what) = island(i);
                Tile(pic, super::settings::island_name(i), what, on, set(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) }))
            });
            rows(ui, right, 1.88, false, all.collect());
        }
        15 => {
            title(ui, &mut a, tr("Two last questions"));
            say(ui, &mut a, tr("Press the ones you want."), c.text);
            let updates = st.cfg.general.updates;
            ui.p.fill(rect(right.x, right.y, 1.0, right.h), 0.0, c.line);
            let all = [
                (tr("Open Vitral when the PC turns on"), tr("With this, Vitral is there every time you turn the PC on. Without it, you see the usual Windows until you open Vitral yourself."), st.autostart, Act::Autostart(!st.autostart)),
                (tr("Tell me when there is a new Vitral"), tr("Asks GitHub, the page where Vitral is published, a few times a day and shows a notice. Nothing is installed by itself."), updates, set(|c| c.general.updates ^= true)),
            ];
            for (i, (name, what, on, act)) in all.into_iter().enumerate() {
                let half = rect(right.x, right.y + i as f32 * right.h / 2.0, right.w, right.h / 2.0);
                if i > 0 {
                    ui.p.fill(rect(half.x, half.y, half.w, 1.0), 0.0, c.line);
                }
                let mut q = half.inset(32.0, 0.0).center(half.w - 64.0, 118.0);
                let mut t = q.cut_top(30.0);
                tick(ui, t.x + 11.0, t.cy(), 11.0, on);
                t.cut_left(34.0);
                ui.text(name, t, 18.0, 600, c.text);
                q.cut_top(6.0);
                q.cut_left(34.0);
                ui.para(what, q, 14.0, c.dim);
                ui.spot(half.inset(8.0, 8.0), name, 20.0, act).role = Role::Toggle(on);
            }
        }
        LAST => {
            title(ui, &mut a, tr("This is how it will be"));
            say(ui, &mut a, tr("Press a line to read about it or change it."), c.text);
            say(ui, &mut a, if st.cfg.general.only { tr("All of this can be changed later: open Vitral Shell from the Start menu.") } else { tr("All of this can be changed later: right-click the wallpaper or the bar and choose the settings of Vitral.") }, c.dim);
            let theme = match st.cfg.look.theme {
                Theme::Dark => tr("Dark"),
                Theme::Light => tr("Light"),
                Theme::Auto => tr("Like Windows"),
            };
            let yes = |on: bool| if on { tr("Yes") } else { tr("No") };
            let glass = match st.cfg.look.glass {
                Glass::Liquid if st.cfg.look.frosted() => tr("Frosted"),
                Glass::Liquid => tr("Liquid"),
                Glass::Live => tr("Live"),
                Glass::Wallpaper => tr("Wallpaper"),
                Glass::Solid => tr("Solid"),
            };
            let mut all = vec![(2, tr("Colours"), theme.to_string(), true)];
            let there = flow(st);
            if st.setup {
                all.insert(0, (WHICH, tr("What to install"), if st.cfg.general.only { tr("Only the tools") } else { tr("All of Vitral") }.to_string(), true));
            }
            if there.contains(&3) {
                all.push((3, tr("Glass"), glass.to_string(), true));
            }
            for &n in &there {
                match n {
                    WHERE => {
                        let what = match above_or_below(st) {
                            (true, _) => tr("At the top"),
                            (_, true) => tr("At the bottom"),
                            _ => tr("Some above, some below"),
                        };
                        all.push((n, tr("Place of the islands"), what.into(), true));
                    }
                    STYLE => {
                        let what = match st.cfg.general.alt_tab_style {
                            SwitchStyle::Grid => tr("Side by side"),
                            SwitchStyle::Live => tr("The real window"),
                            SwitchStyle::Groups => tr("In groups"),
                            SwitchStyle::Glass => tr("As stained glass"),
                        };
                        all.push((n, tr("Kind of Alt+Tab"), what.into(), true));
                    }
                    WHEEL => all.push((n, tr("File wheel"), yes(st.cfg.general.wheel).into(), st.cfg.general.wheel)),
                    MORE => {
                        let many = more(st).iter().filter(|t| t.on && t.step == MORE).count();
                        all.push((n, tr("Other tools"), if many > 0 { many.to_string() } else { tr("None").into() }, many > 0));
                    }
                    PLAYER => all.push((n, tr("Kind of player"), if st.cfg.widgets.player == Player::Classic { tr("Classic") } else { tr("Liquid") }.into(), true)),
                    _ => all.extend(ask(st, n).map(|q| (n, q.name, if q.replaces { if q.on { "Vitral" } else { "Windows" } } else { yes(q.on) }.to_string(), q.on))),
                }
            }
            let many = islands().filter(|i| st.cfg.bar.order.contains(i)).count();
            if there.contains(&14) {
                all.push((14, tr("Islands on the bar"), many.to_string(), many > 0));
            }
            all.push((15, tr("Open when the PC turns on"), yes(st.autostart).into(), st.autostart));
            all.push((15, tr("Tell me about new versions"), yes(st.cfg.general.updates).into(), st.cfg.general.updates));
            ui.p.fill(rect(right.x, right.y, 1.0, right.h), 0.0, c.line);
            let mut q = right;
            // Below the cross.
            q.cut_top(54.0);
            q.cut_bottom(10.0);
            let h = (q.h / all.len() as f32).min(48.0);
            for (i, (n, name, what, on)) in all.into_iter().enumerate() {
                let r = q.cut_top(h);
                let line = rect(r.x + 28.0, r.y, r.w - 56.0, r.h);
                if i > 0 {
                    ui.p.fill(rect(line.x, line.y, line.w, 1.0), 0.0, c.line);
                }
                ui.text(name, line, 14.0, 400, c.text);
                ui.right(&what, line, 14.0, 600, if on { c.text } else { c.dim });
                ui.spot(rect(line.x - 12.0, r.y + 2.0, line.w + 24.0, r.h - 3.0), &format!("{name}: {what}"), 10.0, go(n));
            }
        }
        GUIDE => {
            let all = chapters(st);
            let now = st.chapter.min(all.len() - 1);
            title(ui, &mut a, all[now].name);
            say(ui, &mut a, all[now].what, c.text);
            say(ui, &mut a, tr("You only have to read it. What has a switch can be turned on and off right here."), c.dim);
            let mut q = a.cut_bottom(36.0 * all.len() as f32);
            for (i, ch) in all.iter().enumerate() {
                let r = q.cut_top(36.0);
                let on = i == now;
                if on {
                    ui.p.fill(rect(r.x - 12.0, r.y + 1.0, r.w + 24.0, 34.0), 11.0, c.accent.alpha(0.18));
                }
                ui.p.icon(ch.icon, rect(r.x, r.y, 22.0, r.h), 16.0, if on { c.accent } else { c.dim });
                ui.text(ch.name, rect(r.x + 34.0, r.y, r.w - 34.0, r.h), 14.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
                ui.spot(rect(r.x - 12.0, r.y + 1.0, r.w + 24.0, 34.0), ch.name, 11.0, Act::Chapter(i)).role = Role::Radio(on);
            }
            let stops = all.into_iter().nth(now).map(|c| c.stops).unwrap_or_default();
            walk(ui, right, stops);
        }
        _ => {
            if let Some(q) = ask(st, step) {
                question(ui, a, right, q, gain(step));
            }
        }
    }
}

/// One new thing. The keys that open it, or where it is; and how to do without it.
struct New {
    pic: &'static str,
    title: &'static str,
    what: &'static str,
    keys: String,
    on: Option<bool>,
    flip: fn(&mut Config),
}
fn new(st: &State, i: u8) -> New {
    let n = |pic, title, what, keys: &str| New { pic, title, what, keys: keys.into(), on: None, flip: |_| () };
    let tool = |t: Tool, what, keys: &str| {
        let a = super::tools::about(st, t);
        New { on: Some(a.on), flip: a.turn, ..n(a.pic, a.name, what, keys) }
    };
    let keys = |c: Cut| super::caps::combo(st.cfg.general.combo(c), "+");
    match i {
        0 => tool(Tool::Wheel, tr("Drag a file and press Shift to convert it, Ctrl to compress it or Alt to send it."), tr("Drag+Shift")),
        1 => tool(Tool::Tiles, tr("They share the screen without covering each other, and make room for each new one. Drag one onto another to swap them; Win+F leaves one out."), tr("Win+arrows")),
        2 => tool(Tool::Snap, tr("Take an area, a window or the whole screen, draw on it, or copy the words of a picture or a video."), &keys(Cut::Snap)),
        3 => tool(Tool::Pin, tr("The window you are using stays over all the others until you let it go."), &keys(Cut::Pin)),
        4 => n("news-tools", tr("All your tools, in pictures"), tr("You see what each one does before you switch it on, and each has a page with its own choices."), tr("Settings > Tools")),
        _ => n("news-share", tr("Share your screen from the island"), tr("In a Discord call, press the button with the screen and choose a screen or a program. Change it or stop there, without opening Discord."), tr("Settings > Connections")),
    }
}
fn news(ui: &mut Ui, step: u8) {
    let (st, c, i) = (ui.st, ui.c, step - NEWS);
    let all = ui.p.area();
    ui.p.fill(all, CORNER, c.solid.alpha(0.6));
    let mut a = all;
    let head = a.cut_top(74.0).inset(26.0, 0.0);
    ui.text(&tr("What is new in Vitral {}").replace("{}", &vitral_core::release::Version::own().to_string()), rect(head.x, 15.0 + head.y, head.w - 170.0, 26.0), 19.0, 700, c.text);
    ui.text(tr("What there is and how to use it"), rect(head.x, 41.0 + head.y, head.w - 170.0, 20.0), 13.0, 400, c.dim);
    let mut x = head.right();
    for n in (0..=PICTURED).rev() {
        let w = if n == i { 20.0 } else { 8.0 };
        x -= w;
        ui.p.fill(rect(x, head.cy() - 4.0, w, 8.0), 4.0, if n == i { c.accent } else { c.track });
        ui.spot(rect(x - 3.0, head.cy() - 12.0, w + 6.0, 24.0), &format!("{} {} {}", n + 1, tr("of"), PICTURED + 1), 8.0, go(NEWS + n));
        x -= 6.0;
    }
    let mut foot = a.cut_bottom(FOOT).inset(26.0, 0.0);
    foot = foot.center(foot.w, 40.0);
    ui.button(foot.cut_right(122.0), None, if step == LAST_NEWS { tr("Done") } else { tr("Next") }, Kind::Primary, next(st, step));
    foot.cut_right(6.0);
    if i > 0 {
        ui.button(foot.cut_right(84.0), None, tr("Back"), Kind::Quiet, go(step - 1));
    }
    let count = format!("{} {} {}", i + 1, tr("of"), PICTURED + 1);
    ui.text(&count, foot.cut_left(56.0), 13.0, 600, c.dim);
    if skips(step) {
        ui.button(foot.cut_left(84.0), None, tr("Skip"), Kind::Quiet, Act::Close);
    }
    if step == LAST_NEWS {
        let all = [
            (tr("Extract and compress with a right click"), tr("On the files of the desktop and of your folders, without another program.")),
            (tr("Glass as clear as you like"), tr("Liquid, Frosted, Live and Wallpaper, each with its own: Settings > Appearance.")),
            (tr("When your AI is back"), tr("In how long or at what time, as you prefer: Settings > AI limits.")),
            (tr("Pin an app by dragging it"), tr("Drag its shortcut to the dock, wait until it tells you, and let go.")),
            (tr("Shortcuts of your own"), tr("The wallpapers now open with Win+Shift+W. Change it in Settings > Shortcuts.")),
            (tr("Gemini in your AI limits"), tr("If you use the Antigravity CLI: Settings > Connections.")),
        ];
        let mut q = a.inset(26.0, 0.0);
        q.cut_top(8.0);
        ui.text(tr("And there is more"), q.cut_top(44.0), 17.0, 600, c.text);
        for (name, what) in all {
            let r = q.cut_top(68.0);
            ui.p.fill(rect(r.x, r.y, r.w, 1.0), 0.0, c.line);
            tick(ui, r.x + 13.0, r.cy(), 11.0, true);
            ui.text(name, rect(r.x + 42.0, r.cy() - 23.0, r.w - 42.0, 23.0), 15.5, 600, c.text);
            ui.text(what, rect(r.x + 42.0, r.cy() + 1.0, r.w - 42.0, 21.0), 14.0, 400, c.dim);
        }
        return;
    }
    let n = new(st, i);
    shown(ui, n.pic, a.cut_top(345.0), 1.0);
    let mut t = a.inset(26.0, 0.0);
    t.cut_top(14.0);
    let mut line = t.cut_bottom(28.0);
    if let Some(on) = n.on {
        let r = line.cut_right(132.0);
        ui.right(if on { tr("On") } else { tr("Off") }, rect(r.x, r.y, 80.0, r.h), 13.0, 600, c.dim);
        ui.toggle(r, 0.0, 12.0, on, n.title, set(n.flip));
    }
    for (k, key) in n.keys.split('+').filter(|k| !k.is_empty()).enumerate() {
        if k > 0 {
            ui.center("+", line.cut_left(16.0), 13.0, 600, c.dim);
        }
        let r = line.cut_left(ui.p.measure(key, 12.5, 600) + 20.0);
        ui.p.fill(r.center(r.w, 26.0), 8.0, c.track);
        ui.center(key, r, 12.5, 600, c.text);
    }
    ui.text(n.title, t.cut_top(26.0), 18.0, 600, c.text);
    t.cut_top(3.0);
    ui.para(n.what, t, 14.5, c.dim);
}

/// One thing to decide, told to somebody who has never heard of it.
struct Ask {
    name: &'static str,
    /// How it looks with it, and without.
    pic: &'static str,
    was: &'static str,
    title: &'static str,
    /// What it is, what changes, and for whom.
    is: &'static str,
    does: &'static str,
    good: &'static str,
    yes: &'static str,
    no: &'static str,
    /// Windows has its own, which stays when the answer is no.
    replaces: bool,
    on: bool,
    set: fn(&mut Config, bool),
}

fn ask(st: &State, step: u8) -> Option<Ask> {
    let (cfg, g) = (&st.cfg, &st.cfg.general);
    Some(match step {
        5 => Ask {
            name: tr("Taskbar"),
            pic: "taskbar",
            was: "win-taskbar",
            title: tr("Do you want Vitral's bar?"),
            is: tr("The taskbar is the strip at the bottom of the screen, with your apps and the clock."),
            does: tr("The Windows one hides. In its place your apps float below, and the clock, the volume and the network in small islands."),
            good: tr("It is for you if you want your PC to look different: it is what you notice most. If you are used to yours, leave it."),
            yes: tr("The Windows one hides while Vitral is open."),
            no: tr("Your taskbar stays where it is."),
            replaces: true,
            on: g.replace_taskbar,
            set: |c, on| c.general.replace_taskbar = on,
        },
        6 => Ask {
            name: tr("Start button and search"),
            pic: "start",
            was: "win-start",
            title: tr("Which menu should the Windows key open?"),
            is: tr("The key with the Windows logo, next to the space bar, opens the menu where you look for your programs."),
            does: tr("It opens Vitral's search. Type a few letters and press Enter to open an app, or write a sum and see the result."),
            good: tr("It is for you if you would rather type a name than look for an icon. If you like the Start menu, leave it."),
            yes: tr("The key opens Vitral's search."),
            no: tr("The key opens the usual Start menu."),
            replaces: true,
            on: g.win_key,
            set: |c, on| c.general.win_key = on,
        },
        7 => Ask {
            name: tr("Find files"),
            pic: "files",
            was: "files-none",
            title: tr("Should the search find your files too?"),
            is: tr("Your files are your documents, photos, music and whatever you download."),
            does: tr("When you type in Vitral's search, the files with that name appear below the apps, and a press opens them."),
            good: tr("It is for you if you often forget where you saved something. The names are looked up on this PC and are not sent anywhere."),
            yes: tr("Apps and files appear together."),
            no: tr("Only apps appear."),
            replaces: false,
            on: cfg.search.files,
            set: |c, on| c.search.files = on,
        },
        8 => Ask {
            name: tr("Right click on the desktop and in folders"),
            pic: "menu",
            was: "win-menu",
            title: tr("Which menu do you want on the desktop?"),
            is: tr("The list that opens when you press the right button of the mouse on the wallpaper, a file or a folder."),
            does: tr("The same things, easier to read: new folder, paste, change the wallpaper. Also extract or compress a file. The last line opens the rest of the Windows ones."),
            good: tr("It is for you if you want it to match the rest. If you never use that button, it makes no difference."),
            yes: tr("Vitral's menu opens."),
            no: tr("The usual Windows menu opens."),
            replaces: true,
            on: g.desktop_menu,
            set: |c, on| c.general.desktop_menu = on,
        },
        9 => Ask {
            name: tr("Switch windows (Alt+Tab)"),
            pic: "alttab",
            was: "win-alttab",
            title: tr("How do you want to jump between windows?"),
            is: tr("With several things open, hold the Alt key and press Tab: you see them all and choose where to go."),
            does: tr("You see the windows live, large and numbered. Type part of a name and only those are left, press the number to go, or Delete to close one."),
            good: tr("It is for you if you usually have many windows open. If you change them with the mouse, it makes no difference."),
            yes: tr("Live, and you can type to find one."),
            no: tr("Live too, but you go one by one."),
            replaces: true,
            on: g.alt_tab,
            set: |c, on| c.general.alt_tab = on,
        },
        10 => Ask {
            name: tr("Volume"),
            pic: "volume",
            was: "win-volume",
            title: tr("Which volume notice do you want?"),
            is: tr("What appears on the screen when you turn the sound up or down with the keyboard."),
            does: tr("You see it for a moment in the island with the music. The keys and the sound are the same."),
            good: tr("It is for you if the Windows box gets in your way. It is only a matter of looks."),
            yes: tr("It appears in the island."),
            no: tr("The usual Windows box appears."),
            replaces: true,
            on: g.media_keys,
            set: |c, on| c.general.media_keys = on,
        },
        11 => Ask {
            name: tr("What you copied (Win+V)"),
            pic: "clips",
            was: "win-clips",
            title: tr("Should Vitral remember what you copy?"),
            is: tr("When you copy something (Ctrl+C), the PC only remembers the last thing. This keeps the earlier ones too."),
            does: tr("Hold the Windows key and press V: you see the texts and pictures you copied, and choose which one to paste."),
            good: tr("It is for you if you copy and paste a lot. It stays on this PC, but if others use it with your account, they could see it."),
            yes: tr("A list of what you copied is kept."),
            no: tr("Win+V opens the Windows one, which comes turned off."),
            replaces: false,
            on: g.clips_key && cfg.feeds.clipboard,
            set: |c, on| (c.general.clips_key, c.feeds.clipboard) = (on, on),
        },
        12 => Ask {
            name: tr("Messages"),
            pic: "messages",
            was: "win-messages",
            title: tr("Do you want your messages in the pill?"),
            is: tr("The notices of your apps: a WhatsApp message, an e-mail, a reminder."),
            does: tr("They also appear in the island with the music, and a press opens them. Windows goes on showing its own in the corner, unless you turn them off in its settings."),
            good: tr("It is for you if you miss notices in the corner. They are the same ones you get today."),
            yes: tr("They appear in the island."),
            no: tr("Only the Windows one, in the corner."),
            replaces: false,
            on: cfg.alerts.in_pill,
            set: |c, on| c.alerts.in_pill = on,
        },
        13 => Ask {
            name: tr("Music on the desktop"),
            pic: "song",
            was: "song-none",
            title: tr("Do you want a music player on the desktop?"),
            is: tr("A small box over the wallpaper with the song that is playing, on Spotify or in the browser, for example."),
            does: tr("You see the cover and can pause or skip. If the song has lyrics, they appear too: Vitral asks lrclib.net for them with the name of the song. You can turn that off in the settings."),
            good: tr("It is for you if you listen to music on the PC. If you do not, leave it out."),
            yes: tr("It appears when something is playing."),
            no: tr("The wallpaper stays clear."),
            replaces: false,
            on: cfg.widgets.music,
            set: |c, on| c.widgets.music = on,
        },
        TASKS => Ask {
            name: tr("Task Manager"),
            pic: "tasks",
            was: "win-tasks",
            title: tr("Which Task Manager do you want?"),
            is: tr("It shows what is open on your PC and how much each thing uses. It is where you close a program that hangs."),
            does: tr("Hold Ctrl and Shift and press Esc. You see the same as in the Windows one, and also a page that says what makes the PC slow."),
            good: tr("It is for you if your PC gets slow and you want to know why."),
            yes: tr("Ctrl+Shift+Esc opens Vitral's."),
            no: tr("Ctrl+Shift+Esc opens the usual one."),
            replaces: true,
            on: g.tasks,
            set: |c, on| c.general.tasks = on,
        },
        SEARCH => Ask {
            name: tr("Search (Windows key)"),
            pic: "start",
            was: "win-start",
            title: tr("Which search do you want?"),
            is: tr("A box to open a program or a file by typing its name, instead of looking for it."),
            does: tr("Press the Windows key. Type a few letters and press Enter to open an app, or write a sum and see the result. The usual menu still opens with a click on the Start button."),
            good: tr("It is for you if you would rather type a name than look for an icon."),
            yes: tr("The key opens Vitral's search."),
            no: tr("The key opens the usual Start menu."),
            replaces: true,
            on: g.search_key,
            // Without the search nobody needs the list of files.
            set: |c, on| (c.general.search_key, c.search.files) = (on, on),
        },
        PEEK => Ask {
            name: tr("A look at files (space bar)"),
            pic: "peek",
            was: "peek-none",
            title: tr("Do you want to see files with the space bar?"),
            is: tr("Click a file once, on the desktop or in a folder, and press the space bar: you see it large without opening any program."),
            does: tr("It works with photos, videos, music, PDF and texts. With the arrows you go to the next file, and space or Esc closes it."),
            good: tr("It is for you if you look through many photos or documents to find one. While you type a name, space is still a space."),
            yes: tr("Click and space show the file."),
            no: tr("The space bar does what it always did."),
            replaces: false,
            on: g.peek,
            set: |c, on| c.general.peek = on,
        },
        FAN => Ask {
            name: tr("Choose wallpapers"),
            pic: "fan",
            was: "song-none",
            title: tr("Do you want the wallpaper picker?"),
            is: tr("It opens like a fan over the screen, with your wallpapers and many from the internet, and you see each one as it would look."),
            does: if g.only { tr("Hold the Windows key and Shift and press W. Turn the wheel of the mouse, or type what you are looking for, and press Enter.") } else { tr("Hold the Windows key and Shift and press W, or right-click the wallpaper. Turn the wheel of the mouse, or type what you are looking for, and press Enter.") },
            good: tr("It is for you if you like to change the wallpaper. The new ones come from wallhaven.cc, only when you open it."),
            yes: if g.only { tr("Win+Shift+W opens it.") } else { tr("The keys and the menu open it.") },
            no: tr("It is left out; the wallpaper is changed in Windows."),
            replaces: false,
            on: g.fan,
            set: |c, on| {
                c.general.fan = on;
                // Its island is only for whoever adds it in the settings.
                if !on {
                    c.bar.order.retain(|i| *i != Island::Wallpaper);
                }
            },
        },
        _ => return None,
    })
}

/// Something the tour tells about: its picture, its key or where it is, its name and what it is.
struct Stop {
    pic: &'static str,
    key: String,
    name: &'static str,
    what: &'static str,
    on: bool,
    /// On and off; not for what is always there.
    turn: Option<Act>,
    /// Opens it, and the tour stays.
    act: Act,
}
struct Chapter {
    icon: char,
    name: &'static str,
    what: &'static str,
    stops: Vec<Stop>,
}
/// Whether the tour is at its end.
pub fn ended(st: &State) -> bool {
    st.chapter + 1 >= chapters(st).len()
}
/// All that Vitral does. What is off can be turned on right there; without the bar what belongs to it is left out.
fn chapters(st: &State) -> Vec<Chapter> {
    let g = &st.cfg.general;
    let bar = !g.only && g.replace_taskbar;
    let keys = |c: Cut| super::caps::combo(g.combo(c), "+");
    let there = |pic, key: &str, name, what, act| Stop { pic, key: key.into(), name, what, on: true, turn: None, act };
    let tool = |t: Tool, key: &str, name, what, act| {
        let a = super::tools::about(st, t);
        Stop { pic: a.pic, key: key.into(), name, what, on: a.on, turn: Some(set(a.turn)), act }
    };
    let asked = |step: u8, key: &str, name, what| {
        let q = ask(st, step);
        let (pic, on) = q.as_ref().map_or(("", false), |q| (q.pic, q.on));
        Stop { pic, key: key.into(), name, what, on, turn: q.map(|q| { let f = q.set; set(move |c| f(c, !on)) }), act: Act::None }
    };
    // Only where it is: going there would be leaving the tour.
    let place = |pic, p: Page, name, what| there(pic, &format!("{} > {}", tr("Settings"), super::settings::page(p).1), name, what, Act::None);
    let mut v = vec![];
    if bar {
        v.push(Chapter {
            icon: g::APPS,
            name: tr("The bar"),
            what: tr("Your apps are in the middle. The capsules around them are the islands: press one and it shows more."),
            stops: vec![
                there("home", &keys(Cut::Home), tr("The island with the music"), tr("Press it: your music, a timer, your to-do list, the messages and the calendar."), Act::Try(Try::Home)),
                there("quick", &keys(Cut::Quick), tr("Wi-Fi, sound and power"), tr("Also Bluetooth, the brightness and turning the PC off."), Act::Try(Try::Quick)),
                there("preview", tr("Point"), tr("The windows of an app"), tr("Rest the pointer on an app and you see them. If it plays music, pause it right there."), Act::Try(Try::Windows)),
                there("app", tr("Right button"), tr("What an app can do"), tr("Keep it on the bar, close it or change its icon. It works on the islands too."), Act::Try(Try::Menu)),
            ],
        });
    }
    let mut find = vec![
        tool(Tool::Start, tr("Windows key"), tr("Search anything"), tr("An app, a sum, or “timer 10” to be told in ten minutes."), Act::Try(Try::Start)),
        tool(Tool::Clips, &keys(Cut::Clips), tr("What you copied"), tr("Texts and pictures you copied before, to paste them again."), Act::Try(Try::Clips)),
    ];
    let mut files = asked(7, tr("In the search"), tr("Your files"), tr("Type a part of the name and it finds it on the whole PC."));
    if !find[0].on {
        // There is no search to find them with.
        (files.on, files.turn) = (false, None);
    }
    find.insert(1, files);
    if bar {
        find.push(there("messages", tr("On the bar"), tr("Your messages"), tr("They appear in the pill. Press one to go to its app."), Act::Try(Try::Notes)));
    }
    v.push(Chapter { icon: g::SEARCH, name: tr("Search and copy"), what: tr("To open things without looking for them, and to get back what you copied a while ago."), stops: find });
    v.push(Chapter {
        icon: g::WINDOW,
        name: tr("Your windows"),
        what: tr("To go from one to another, have several in sight, and close one that hangs."),
        stops: vec![
            tool(Tool::Tabs, "Alt+Tab", tr("Switch windows"), tr("Hold Alt and press Tab until you are on the one you want."), Act::None),
            tool(Tool::Tiles, tr("Win+arrows"), tr("Windows side by side"), tr("They share the screen without covering each other. The arrows take you from one to the next."), Act::None),
            tool(Tool::Pin, &keys(Cut::Pin), tr("Keep a window on top"), tr("The window you are using stays over all the others until you let it go."), Act::None),
            tool(Tool::Tasks, &keys(Cut::Tasks), tr("Task Manager"), tr("What uses your PC, and the way to close what does not answer."), Act::Try(Try::Tasks)),
        ],
    });
    v.push(Chapter {
        icon: g::FILE,
        name: tr("Files and screenshots"),
        what: tr("To look at a file, convert it or compress it without opening another program."),
        stops: vec![
            asked(PEEK, tr("Space"), tr("A look at files"), tr("Pick a file and press Space: you see it without opening it.")),
            tool(Tool::Wheel, tr("Drag+Shift"), tr("File wheel"), tr("Drag a file and press Shift to convert it, Ctrl to compress it or Alt to send it."), Act::None),
            tool(Tool::Snap, &keys(Cut::Snap), tr("Screenshots and text"), tr("Take an area or a window, or copy the words of a picture."), Act::Try(Try::Snap)),
            asked(8, tr("Right button"), tr("The menu of your files"), tr("On the desktop and in folders: new folder, extract here, compress in ZIP.")),
        ],
    });
    if !g.only {
        let mut play = vec![asked(13, tr("Desktop"), tr("Music player"), tr("On the wallpaper, with the cover, the volume and the next songs."))];
        if bar {
            play.push(tool(Tool::Volume, tr("Volume keys"), tr("The volume"), tr("It shows in the pill instead of the bubble of Windows."), Act::None));
        }
        play.push(place("news-discord", Page::Links, tr("Discord and Spotify"), tr("Who is in your call and which song comes next. You connect them once, step by step.")));
        play.push(place("ai", Page::Ai, tr("Your AI limits"), tr("How much of Claude or Codex you have left, and when it comes back.")));
        v.push(Chapter { icon: g::MUSIC_NOTE, name: tr("Music, calls and AI"), what: tr("What you listen to, who you talk to and how much AI you have left, always in sight."), stops: play });
    }
    let mut yours = vec![];
    if !g.only {
        yours.push(place("glass-liquid", Page::Look, tr("Colours and glass"), tr("Dark or light, your own colour, and how transparent everything is.")));
    }
    if bar {
        yours.push(place("cpu", Page::Islands, tr("Your islands"), tr("Which ones you see. If you want one somewhere else, it can be dragged there.")));
    }
    yours.push(tool(Tool::Walls, &keys(Cut::Walls), tr("Choose wallpapers"), tr("A fan with yours and many from the internet; you see each one before you choose it."), Act::Try(Try::Walls)));
    yours.push(place("news-keys", Page::Keys, tr("Your shortcuts"), tr("If some keys do not suit you, choose others.")));
    v.push(Chapter { icon: g::BRUSH, name: tr("Make it yours"), what: tr("All of this can be changed whenever you like, in the settings of Vitral."), stops: yours });
    v
}
/// The stops of a chapter, one under the other.
fn walk(ui: &mut Ui, area: Rect, all: Vec<Stop>) {
    let c = ui.c;
    let h = area.h / all.len().max(1) as f32;
    for (i, s) in all.into_iter().enumerate() {
        let mut q = rect(area.x, area.y + i as f32 * h, area.w, h);
        shown(ui, s.pic, q.cut_left(184.0), if s.on { 1.0 } else { 0.62 });
        if i > 0 {
            ui.p.fill(rect(q.x, q.y, q.w, 1.0), 0.0, c.line);
        }
        q.cut_left(18.0);
        q.cut_right(18.0);
        let high = ui.p.shared().measure(s.what, 13.0, 400, Some(q.w)).1;
        let mut q = q.center(q.w, (high + 61.0).min(h));
        let mut top = q.cut_top(34.0);
        top.h = 26.0;
        let w = ui.p.measure(&s.key, 12.5, 600) + 18.0;
        let cap = top.cut_left(w);
        ui.p.fill(cap, 8.0, c.track);
        ui.center(&s.key, cap, 12.5, 600, c.text);
        if s.on && !matches!(s.act, Act::None) {
            let label = tr("Open");
            top.cut_left(8.0);
            let b = top.cut_left(ui.p.measure(label, 12.5, 600) + 24.0);
            ui.p.fill(b, 13.0, c.accent.alpha(0.2));
            ui.center(label, b, 12.5, 600, c.accent);
            ui.spot(b, &format!("{label}: {}", s.name), 13.0, s.act);
        }
        let mut line = q.cut_top(27.0);
        if let Some(turn) = s.turn {
            ui.toggle(line.cut_right(50.0).center(50.0, 30.0).offset(0.0, -3.0), 4.0, 15.0, s.on, s.name, turn);
        }
        ui.text(s.name, line.offset(0.0, -1.0), 15.5, 600, if s.on { c.text } else { c.dim });
        ui.para(s.what, q, 13.0, c.dim);
    }
}
/// One of those that are off until they are chosen.
struct More {
    step: u8,
    pic: &'static str,
    name: &'static str,
    what: &'static str,
    on: bool,
    turn: fn(&mut Config),
}
fn more(st: &State) -> [More; 4] {
    let g = &st.cfg.general;
    [
        More { step: MORE, pic: "tiles", name: tr("Windows side by side"), what: tr("They share the screen without covering each other, and make room for each new one"), on: g.tiles, turn: |c| c.general.tiles ^= true },
        More { step: MORE, pic: "pin", name: tr("Keep a window on top"), what: tr("The window you are using stays over all the others until you let it go."), on: g.pin, turn: |c| c.general.pin ^= true },
        More {
            step: MORE,
           
            pic: "snap",
            name: tr("Screenshots and text"),
            what: tr("Take an area, a window or the whole screen, draw on it, or copy the words of a picture or a video."),
            on: g.snap || g.read,
            turn: |c| {
                let on = c.general.snap || c.general.read;
                (c.general.snap, c.general.read) = (!on, !on);
            },
        },
        More { step: WHEEL, pic: "wheel", name: tr("File wheel"), what: "", on: g.wheel, turn: |c| c.general.wheel ^= true },
    ]
}
/// The pages of the tools that can be had without the rest of Vitral.
const TOOLS: [u8; 7] = [FAN, TASKS, SEARCH, PEEK, 11, 9, 8];
/// The pages of those that were chosen.
fn chosen(st: &State) -> impl Iterator<Item = u8> + '_ {
    let more = more(st).into_iter().filter(|t| t.on).map(|t| t.step);
    TOOLS.into_iter().filter(|t| ask(st, if *t == SEARCH && !st.cfg.general.only { 6 } else { *t }).is_some_and(|q| q.on)).chain(more)
}
/// What it gains from the way it is made. Only what was measured or can be seen in the code.
fn gain(step: u8) -> Option<&'static str> {
    Some(match step {
        5 => tr("At rest all of Vitral uses 25 MB of memory. The bar, Start and search of Windows use 140 MB."),
        6 => tr("There is no web browser hidden inside, as in the Windows one, so it opens at once and uses little."),
        7 | SEARCH => tr("It finds a file among 167,000 in 0.02 seconds at most."),
        8 | 9 | 11 => tr("It is small and direct: it opens at once, and does nothing while it is closed."),
        PEEK => tr("It shows the file at once, without loading the program that opens it."),
        TASKS | FAN => tr("It opens at once, and only runs while you look at it: closed, it uses no memory."),
        _ => return None,
    })
}

/// With it and without, one over the other as large as they fit, and beside them what there is to know.
fn question(ui: &mut Ui, mut a: Rect, right: Rect, q: Ask, gain: Option<&str>) {
    let c = ui.c;
    title(ui, &mut a, q.title);
    say(ui, &mut a, q.is, c.dim);
    say(ui, &mut a, q.does, c.text);
    say(ui, &mut a, q.good, c.dim);
    if let Some(s) = gain {
        made(ui, a, s);
    }
    let (yes, no) = if q.replaces { (tr("Yes, use Vitral's"), tr("No, keep the Windows one")) } else { (tr("Yes, I want it"), tr("No, thanks")) };
    let f = q.set;
    halves(ui, right, [(q.pic, yes, q.yes, q.on, set(move |c| f(c, true))), (q.was, no, q.no, !q.on, set(move |c| f(c, false)))]);
}
/// What it is made in and what that gives, at the foot of the words.
fn made(ui: &mut Ui, mut a: Rect, what: &str) {
    let c = ui.c;
    let h = ui.p.shared().measure(what, 14.0, 400, Some(a.w - 32.0)).1 + 54.0;
    let r = a.cut_bottom(h);
    ui.p.fill(r, 16.0, c.accent.alpha(0.16));
    let mut t = r.inset(16.0, 14.0);
    let mut top = t.cut_top(26.0);
    ui.p.icon(g::SPEED, top.cut_left(18.0), 17.0, c.accent);
    top.cut_left(7.0);
    ui.text(tr("Made in Rust"), top, 15.0, 700, c.accent);
    ui.para(what, t, 14.0, c.text);
}
/// Two to choose from: picture, name, what it is, whether it is the one, and what a press does.
fn halves(ui: &mut Ui, right: Rect, two: [(&str, &str, &str, bool, Act); 2]) {
    let c = ui.c;
    for (i, (pic, name, what, on, act)) in two.into_iter().enumerate() {
        let half = rect(right.x, right.y + i as f32 * right.h / 2.0, right.w, right.h / 2.0);
        let mut r = half;
        let foot = r.cut_bottom(52.0);
        shown(ui, pic, r, if on { 1.0 } else { 0.62 });
        tick(ui, foot.x + 27.0, foot.cy(), 11.0, on);
        let t = rect(foot.x + 50.0, foot.y + 5.0, foot.w - 66.0, 22.0);
        ui.text(name, t, 15.0, 600, if on { c.text } else { c.dim });
        ui.text(what, rect(t.x, t.y + 21.0, t.w, 18.0), 13.0, 400, c.dim);
        ui.spot(half.inset(6.0, 6.0), &format!("{name}. {what}"), 20.0, act).role = Role::Radio(on);
    }
}
fn title(ui: &Ui, a: &mut Rect, s: &str) {
    const SIZE: f32 = 29.0;
    let h = ui.p.shared().measure(s, SIZE, 600, Some(a.w)).1;
    ui.p.text(s, a.cut_top(h + 1.0), TextStyle { wrap: true, ..Ui::style(SIZE, 600, ui.c.text, Align::Left) });
    a.cut_top(16.0);
}
fn say(ui: &Ui, a: &mut Rect, s: &str, color: Color) {
    let h = ui.para(s, *a, 14.5, color);
    a.cut_top(h + 12.0);
}
/// Whether all islands are above, or all below. Moved one by one, neither.
fn above_or_below(st: &State) -> (bool, bool) {
    let b = &st.cfg.bar;
    (b.below.is_empty(), !b.below.is_empty() && b.order.iter().all(|i| *i == Island::Apps || b.below.contains(i)))
}
/// Those one can do without. The gear is not among them: there would be no way to change one's mind. The wallpaper has a
/// page of its own, and Discord has to be connected first.
fn islands() -> impl Iterator<Item = Island> {
    Island::ALL.iter().copied().filter(|i| !i.fixed() && !matches!(i, Island::Gear | Island::Wallpaper | Island::User | Island::Discord))
}
/// What the cross does, and Escape. Leaving the installer half way leaves nothing behind.
pub fn leave(step: u8, setup: bool) -> Act {
    if setup && step != GUIDE { Act::Quit } else { Act::Close }
}
/// What the button on the right does, and Enter.
pub fn next(st: &State, step: u8) -> Act {
    if is_news(step) {
        return if step == LAST_NEWS { Act::Close } else { go(step + 1) };
    }
    let v = flow(st);
    if step == LAST && st.cfg.general.only && chosen(st).next().is_none() {
        // Installing nothing at all makes no sense.
        return go(FAN);
    }
    match v.iter().position(|p| *p == step).and_then(|i| v.get(i + 1)) {
        Some(n) => go(*n),
        None if step == READY => Act::Install,
        None if step == GUIDE && !ended(st) => Act::Chapter(st.chapter + 1),
        None => Act::Close,
    }
}
fn set(f: impl Fn(&mut Config) + 'static) -> Act {
    Act::Set(Rc::new(f))
}
/// What an island is for, and its picture.
fn island(i: Island) -> (&'static str, &'static str) {
    match i {
        Island::Memory => ("memory", tr("How full the RAM is")),
        Island::Cpu => ("cpu", tr("How hard the PC is working")),
        Island::Disk => ("disk", tr("Room left on your disks")),
        Island::Network => ("network", tr("Speed of the internet right now")),
        Island::Ai => ("ai", tr("How much of your AI plan is used")),
        Island::Github => ("github", tr("Your work on GitHub, day by day")),
        Island::ScreenTime => ("screentime", tr("How long you used each app today")),
        _ => ("clock", tr("The time; opens the calendar")),
    }
}
/// Picture, name, what it is, whether it is chosen, and what a press does.
struct Tile(&'static str, &'static str, &'static str, bool, Act);
/// As it is, or with a key that belongs to it.
struct Row(Tile, &'static str);
impl Tile {
    fn with(self, key: &'static str) -> Row {
        Row(self, key)
    }
}
impl From<Tile> for Row {
    fn from(t: Tile) -> Row {
        t.with("")
    }
}

/// Pictures down the side of the window, each with its words. `one`: only one can be chosen.
fn rows<R: Into<Row>>(ui: &mut Ui, area: Rect, shape: f32, one: bool, all: Vec<R>) {
    let c = ui.c;
    let h = area.h / all.len() as f32;
    for (i, r) in all.into_iter().enumerate() {
        let Row(Tile(pic, name, what, on, act), key) = r.into();
        let row = rect(area.x, area.y + i as f32 * h, area.w, h);
        let to_choose = !matches!(act, Act::None);
        let mut q = row;
        shown(ui, pic, q.cut_left(h * shape), if on || !to_choose { 1.0 } else { 0.62 });
        if i > 0 {
            ui.p.fill(rect(q.x, q.y, q.w, 1.0), 0.0, c.line);
        }
        q.cut_left(18.0);
        q.cut_right(18.0);
        let (big, small) = if h < 70.0 { (14.0, 12.5) } else { (15.5, 13.0) };
        let high = ui.p.shared().measure(what, small, 400, Some(q.w)).1;
        let mut q = q.center(q.w, (high + 24.0 + if key.is_empty() { 0.0 } else { 34.0 }).min(h));
        if !key.is_empty() {
            let w = ui.p.measure(key, 13.0, 600) + 20.0;
            let cap = q.cut_top(34.0).cut_left(w);
            ui.p.fill(rect(cap.x, cap.y, w, 26.0), 8.0, c.track);
            ui.center(key, rect(cap.x, cap.y, w, 26.0), 13.0, 600, c.text);
        }
        let mut top = q.cut_top(23.0);
        if to_choose {
            tick(ui, top.x + 8.0, top.cy(), 8.0, on);
            top.cut_left(25.0);
        }
        ui.text(name, top, big, 600, if on || !to_choose { c.text } else { c.dim });
        ui.para(what, q, small, c.dim);
        if to_choose {
            ui.spot(row.inset(4.0, 4.0), name, 16.0, act).role = if one { Role::Radio(on) } else { Role::Toggle(on) };
        }
    }
}
/// A line to choose, with nothing to show.
fn option(ui: &mut Ui, r: Rect, name: &str, what: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(rect(r.x, r.y, r.w, 1.0), 0.0, c.line);
    tick(ui, r.x + 11.0, r.cy(), 11.0, on);
    let y = if what.is_empty() { r.cy() - 11.0 } else { r.cy() - 21.0 };
    ui.text(name, rect(r.x + 36.0, y, r.w - 36.0, 22.0), 15.5, 600, if on { c.text } else { c.dim });
    ui.text(what, rect(r.x + 36.0, y + 22.0, r.w - 36.0, 20.0), 13.0, 400, c.dim);
    ui.spot(rect(r.x - 10.0, r.y + 4.0, r.w + 20.0, r.h - 7.0), &format!("{name} {what}"), 14.0, act).role = Role::Radio(on);
}
/// What it costs, next to what it replaces, to scale. Only what was measured is said; the README tells how.
fn fast(ui: &mut Ui, area: Rect) {
    let (c, all) = (ui.c, ui.p.area());
    let mut a = area;
    a.cut_top(56.0);
    let mut words = a.cut_top(150.0).inset(28.0, 0.0);
    ui.text(tr("0.02 seconds"), words.cut_top(60.0), 50.0, 700, c.text);
    words.cut_top(4.0);
    ui.para(tr("is the most it takes to find a file by its name among 167,000. Measured on the PC where Vitral is made."), words, 14.5, c.dim);
    ui.p.clip(a);
    for (r, (mb, name, col, ink)) in a.columns(2, 0.0).into_iter().zip([(25.0, tr("of memory is what Vitral uses at rest"), c.accent, c.on_accent), (140.0, tr("is what the bar, Start and search of Windows use"), c.track, c.text)]) {
        let h = a.h * mb / 140.0;
        let bar = rect(r.x, r.bottom() - h, r.w, h);
        // As tall as the window, so that its corner is that of the window.
        ui.p.clip(bar);
        ui.p.fill(all, CORNER, col);
        ui.p.unclip();
        // A low one has its words above it.
        let (t, ink) = if h < 130.0 { (rect(r.x + 22.0, bar.y - 116.0, r.w - 44.0, 116.0), c.text) } else { (bar.inset(22.0, 16.0), ink) };
        ui.text(&format!("{mb} MB"), rect(t.x, t.y, t.w + 10.0, 60.0), 46.0, 700, ink);
        ui.para(name, rect(t.x, t.y + 62.0, t.w, 60.0), 14.5, ink);
    }
    ui.p.unclip();
}
/// A picture that came with the program, up to the edge of the window; those with much to read are there in both languages.
fn shown(ui: &mut Ui, pic: &str, r: Rect, opacity: f32) {
    let own = format!("{pic}-{}", if spanish() { "es" } else { "en" });
    let key = format!("{SHOW}{}", if crate::icons::comes_with(&own) { &own } else { pic });
    let all = ui.p.area();
    ui.p.clip(r);
    ui.p.fill(all, CORNER, if opacity < 1.0 { Color::BLACK } else { ui.c.track });
    if let Some(b) = ui.st.icon(&key) {
        ui.p.image_in(&b, r, all, CORNER, opacity);
    }
    ui.p.unclip();
}
pub fn tick(ui: &Ui, x: f32, y: f32, radius: f32, on: bool) {
    if !on {
        return ui.p.ring(x, y, radius - 1.0, 1.5, 1.0, ui.c.faint, ui.c.faint);
    }
    ui.p.circle(x, y, radius, ui.c.accent);
    ui.p.icon(g::CHECK, rect(x - radius, y - radius, radius * 2.0, radius * 2.0), radius * 1.15, ui.c.on_accent);
}
/// The picture of the app, round, the same as its icon in Windows.
pub fn mark(ui: &Ui, r: Rect) {
    if let Some(b) = ui.st.icon(&format!("{SHOW}logo")) {
        ui.p.image(&b, r, r.w / 2.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_installer_leaves_room() {
        // 1080 lines at 125, 150 and 175 %; a large screen and a small one stay as they were.
        for s in [1.25, 1.5, 1.75] {
            assert!((fitting(s, 1.0, 1080.0) * SIZE.1 / 1080.0 - 0.7).abs() < 0.001);
        }
        assert_eq!((fitting(1.5, 1.0, 1440.0), fitting(1.0, 1.0, 1440.0), fitting(1.0, 0.88, 1440.0)), (1.5, 1.0, 0.88));
        // Every size is another one to look at, and none is larger than the screen.
        for (scale, h) in [(1.0, 768.0), (1.25, 768.0), (1.0, 1080.0), (1.25, 1080.0), (1.5, 1080.0), (1.0, 1440.0), (1.5, 2160.0)] {
            let all = [Size::Small, Size::Normal, Size::Large, Size::Larger].map(|s| fitting(scale, s.factor(), h));
            assert!(all.windows(2).all(|p| p[1] > p[0] * 1.08) && all[3] * SIZE.1 < h, "{scale} {h} {all:?}");
        }
    }
    #[test]
    fn the_pages_follow_the_answers() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        let walk = |st: &State| {
            let mut v = vec![0];
            while let Act::Open(What::Welcome(n)) = next(st, *v.last().unwrap()) {
                assert_eq!(back(st, n), *v.last().unwrap());
                v.push(n);
            }
            v
        };
        st.cfg.general.win_key = true;
        assert_eq!(walk(&st), [0, 1, 2, 3, 4, 5, WHERE, 6, 7, 8, PEEK, 9, STYLE, 10, 11, 12, 13, PLAYER, FAN, MORE, WHEEL, 14, 15, LAST, GUIDE]);
        st.setup = true;
        st.cfg.general.win_key = false;
        // Whoever keeps what Windows has is not asked what kind of it they want.
        (st.cfg.general.replace_taskbar, st.cfg.general.alt_tab, st.cfg.widgets.music) = (false, false, false);
        assert_eq!(walk(&st), [0, WHICH, 1, 2, 3, 4, 5, 6, 8, PEEK, 9, 10, 11, 12, 13, FAN, MORE, WHEEL, 14, 15, LAST, READY]);
        assert_eq!((count(&st, WHICH), count(&st, 2), count(&st, 15)), (None, Some((1, 17)), Some((17, 17))));
        assert!(matches!(next(&st, READY), Act::Install));
        st.cfg.general.alt_tab = true;
        st.cfg.only_tools(true);
        assert_eq!(walk(&st), [0, WHICH, FAN, TASKS, SEARCH, 7, PEEK, 11, 9, STYLE, MORE, WHEEL, 8, 2, 15, LAST, READY]);
        // Every tool has its page there; with none of them there is nothing to install.
        for t in TOOLS {
            assert!(flow(&st).contains(&t));
            (ask(&st, t).unwrap().set)(&mut st.cfg, false);
        }
        assert!(!flow(&st).contains(&7) && matches!(next(&st, LAST), Act::Open(What::Welcome(FAN))));
        // Any of the others is enough, and a second press takes it back.
        for i in 0..4 {
            (more(&st)[i].turn)(&mut st.cfg);
            assert_eq!(chosen(&st).collect::<Vec<_>>(), [more(&st)[i].step]);
            assert!(!matches!(next(&st, LAST), Act::Open(What::Welcome(FAN))));
            (more(&st)[i].turn)(&mut st.cfg);
        }
        assert_eq!(chosen(&st).count(), 0);
    }
    #[test]
    fn the_tour_shows_all_it_can_and_ends() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        for (bar, only) in [(true, false), (false, false), (true, true)] {
            let mut st = State::new(Default::default(), look);
            st.cfg.only_tools(only);
            (st.cfg.general.replace_taskbar, st.cfg.general.fan, st.cfg.general.pin) = (bar, true, true);
            let all = chapters(&st);
            assert_eq!(all.len(), if only { 4 } else if bar { 6 } else { 5 });
            for s in all.iter().flat_map(|c| &c.stops) {
                assert!([s.pic.to_string(), format!("{}-en", s.pic)].iter().any(|p| crate::icons::comes_with(p)), "{}", s.name);
                // Off, it can be turned on right there; files wait for the search.
                if let (false, Some(Act::Set(f))) = (s.on, &s.turn) {
                    f(&mut st.cfg);
                }
                assert!(s.on || s.turn.is_some() || s.pic == "files", "{}", s.name);
                assert!(!matches!(s.act, Act::Open(_)), "{} leaves the tour", s.name);
            }
            assert!(all.iter().all(|c| (1..=4).contains(&c.stops.len())) && chapters(&st).iter().flat_map(|c| &c.stops).all(|s| s.on));
            // And off again, one at a time.
            for n in 0..all.iter().map(|c| c.stops.len()).sum::<usize>() {
                let flip = |st: &mut State| match chapters(st).into_iter().flat_map(|c| c.stops).nth(n).and_then(|s| s.turn) {
                    Some(Act::Set(f)) => f(&mut st.cfg),
                    _ => (),
                };
                let on = |st: &State| chapters(st).into_iter().flat_map(|c| c.stops).nth(n).map(|s| (s.name, s.on, s.turn.is_some()));
                let was = on(&st).unwrap();
                flip(&mut st);
                assert_eq!(on(&st), Some((was.0, was.1 != was.2, was.2)));
                flip(&mut st);
                assert_eq!(on(&st), Some(was));
            }
            for i in 1..all.len() {
                assert!(matches!(next(&st, GUIDE), Act::Chapter(n) if n == i));
                st.chapter = i;
            }
            assert!(ended(&st) && matches!(next(&st, GUIDE), Act::Close));
        }
    }
    #[test]
    fn the_news_are_read_one_by_one() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        for i in 0..PICTURED {
            assert!(matches!(next(&st, NEWS + i), Act::Open(What::Welcome(n)) if n == NEWS + i + 1) && skips(NEWS + i));
            let n = new(&st, i);
            assert!([n.pic.to_string(), format!("{}-en", n.pic)].iter().any(|p| crate::icons::comes_with(p)), "{}", n.pic);
            if let Some(on) = n.on {
                (n.flip)(&mut st.cfg);
                assert_eq!(new(&st, i).on, Some(!on));
            }
        }
        assert!(matches!(next(&st, LAST_NEWS), Act::Close) && !skips(LAST_NEWS) && !skips(GUIDE) && !is_news(PLAYER));
    }
    #[test]
    fn every_question_remembers_both_answers() {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        for step in [5, 6, 7, 8, PEEK, 9, 10, 11, 12, 13, FAN, TASKS, SEARCH] {
            for answer in [false, true, false] {
                let q = ask(&st, step).expect("a question on every page");
                (q.set)(&mut st.cfg, answer);
                assert_eq!(ask(&st, step).unwrap().on, answer, "page {step}");
            }
        }
        assert!([0, 1, 2, 3, 4, 14, 15, LAST, GUIDE, WHICH, READY, WHERE, STYLE, PLAYER, MORE, WHEEL].iter().all(|s| ask(&st, *s).is_none()));
    }
}

//! The tools in the settings: all of them as pictures, and the beginning of the page each one has of its own.
use super::caps::combo;
use super::stage::picture;
use crate::state::*;
use crate::ui::*;
use vitral_core::config::{Config, Cut, SwitchStyle};
use vitral_core::i18n::tr;
use vitral_core::{rect, Rect};
use std::rc::Rc;

pub const WHEEL: &str = "Drag a file and, without letting it go, press a key: a wheel opens around it. Let it go on what you want done.";
/// What the wheel does with each key: its picture, the key, and what it is good for.
pub fn wheel() -> [(&'static str, &'static str, &'static str, &'static str); 3] {
    [
        ("wheel-convert", tr("Shift"), tr("Change its format"), tr("A Word file to PDF, a photo to PNG, a video to MP3.")),
        ("wheel-tools", "Ctrl", tr("Make it lighter or clean it"), tr("So that it weighs less, tells nothing about you, or goes into a ZIP. Archives are extracted here too.")),
        ("wheel-actions", "Alt", tr("Send it or take it elsewhere"), tr("Share it, copy it, move it to another folder or copy its path.")),
    ]
}

pub struct About {
    /// With it, and without if Windows has something of its own.
    pub pic: &'static str,
    was: &'static str,
    pub name: &'static str,
    pub what: String,
    pub on: bool,
    pub turn: fn(&mut Config),
}

/// Those there are, in threes. Without the bar nobody needs the volume in it, and the Task Manager has no other page.
pub fn all(st: &State) -> [Tool; 9] {
    let last = if st.cfg.general.only { Tool::Tasks } else { Tool::Volume };
    [Tool::Start, Tool::Tabs, Tool::Tiles, Tool::Pin, Tool::Snap, Tool::Wheel, Tool::Clips, Tool::Walls, last]
}
pub fn about(st: &State, t: Tool) -> About {
    let (cfg, g) = (&st.cfg, &st.cfg.general);
    let a = |pic, was, name, what: &str, on, turn| About { pic, was, name, what: what.into(), on, turn };
    match t {
        Tool::Start if g.only => a("start", "win-start", tr("Windows key"), tr("The search, also with Win+S; the Start button opens the menu of Windows"), g.search_key, |c| c.general.search_key ^= true),
        Tool::Start => a("start", "win-start", tr("Windows key"), tr("Opens Vitral’s search instead of the Start menu, also with Win+S. Other shortcuts with that key come along."), g.win_key, |c| c.general.win_key ^= true),
        Tool::Tabs => {
            let pic = match g.alt_tab_style {
                SwitchStyle::Grid => "alttab",
                SwitchStyle::Live => "alttab-live",
                SwitchStyle::Groups => "alttab-groups",
                SwitchStyle::Glass => "alttab-glass",
            };
            a(pic, "win-alttab", "Alt+Tab", tr("Live window switcher; type to filter, the X or Del closes"), g.alt_tab, |c| c.general.alt_tab ^= true)
        }
        Tool::Tiles => a("tiles", "", tr("Windows side by side"), tr("They share the screen without covering each other, and make room for each new one"), g.tiles, |c| c.general.tiles ^= true),
        Tool::Pin => a("pin", "", tr("Keep a window on top"), &tr("{} keeps the window in front over all the others, with a bright edge. Again, and it lets go.").replace("{}", &combo(g.combo(Cut::Pin), "+")), g.pin, |c| c.general.pin ^= true),
        Tool::Snap => a("snap", "", tr("Screenshots and text"), tr("Take an area, a window or the whole screen, draw on it, or copy the words of a picture or a video."), g.snap || g.read, |c| {
            let on = c.general.snap || c.general.read;
            (c.general.snap, c.general.read) = (!on, !on);
        }),
        Tool::Wheel => a("wheel", "", tr("File wheel"), tr(WHEEL), g.wheel, |c| c.general.wheel ^= true),
        // It has nothing to show unless what is copied is remembered.
        Tool::Clips => a("clips", "win-clips", tr("What you copied"), tr("All that you copied before, with pictures and a search."), cfg.feeds.clipboard && g.clips_key, |c| {
            let on = c.feeds.clipboard && c.general.clips_key;
            (c.general.clips_key, c.feeds.clipboard) = (!on, c.feeds.clipboard || !on);
        }),
        Tool::Walls => a("fan", "", tr("Choose wallpapers"), tr("It opens like a fan over the screen, with your wallpapers and many from the internet, and you see each one as it would look."), g.fan, |c| c.general.fan ^= true),
        Tool::Volume => a("volume", "win-volume", tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), g.media_keys, |c| c.general.media_keys ^= true),
        Tool::Tasks => a("tasks", "win-tasks", tr("Task Manager"), tr("It shows what is open on your PC and how much each thing uses. It is where you close a program that hangs."), g.tasks, |c| c.general.tasks ^= true),
    }
}

fn shown(ui: &Ui, t: &About, r: Rect, round: f32) {
    picture(ui, if t.on || t.was.is_empty() { t.pic } else { t.was }, r, round);
    if !t.on {
        ui.p.fill(r, round, ui.c.solid.alpha(if t.was.is_empty() { 0.6 } else { 0.35 }));
    }
}
/// Whether it is on, and what changes that. How wide it is, for what stands before it.
fn state(ui: &mut Ui, right: f32, cy: f32, h: f32, t: &About) -> f32 {
    let (label, size) = (if t.on { tr("On") } else { tr("Turn on") }, h * 0.44);
    let w = (ui.p.measure(label, size, 600) + h * 0.9).ceil();
    let r = rect(right - w, cy - h / 2.0, w, h);
    ui.p.fill(r, h / 2.0, if t.on { ui.c.accent.alpha(0.16) } else { ui.c.track });
    ui.center(label, r, size, 600, if t.on { ui.c.accent } else { ui.c.text });
    let s = ui.spot(r, t.name, h / 2.0, Act::Set(Rc::new(t.turn)));
    (s.role, s.tip) = (Role::Toggle(t.on), t.on.then(|| tr("Turn off").into()));
    w
}

pub fn gallery(ui: &mut Ui, a: Rect) {
    const GAP: f32 = 12.0;
    const LABEL: f32 = 42.0;
    let st = ui.st;
    let (w, h) = ((a.w - 2.0 * GAP) / 3.0, (a.h - 8.0 - 2.0 * GAP) / 3.0);
    for (n, tool) in all(st).into_iter().enumerate() {
        let t = about(st, tool);
        let r = rect(a.x + (n % 3) as f32 * (w + GAP), a.y + (n / 3) as f32 * (h + GAP), w, h);
        ui.p.fill(r, 16.0, ui.c.card);
        shown(ui, &t, rect(r.x + 5.0, r.y + 5.0, r.w - 10.0, r.h - LABEL - 5.0), 12.0);
        if t.on {
            ui.p.stroke(r, 16.0, 1.5, ui.c.accent.alpha(0.6));
        }
        let s = ui.spot(r, t.name, 16.0, Act::Tool(Some(tool)));
        s.detail = t.what.clone();
        let y = r.bottom() - LABEL / 2.0;
        let taken = state(ui, r.right() - 8.0, y, 27.0, &t);
        let room = r.w - taken - 30.0;
        let long = ui.p.measure(t.name, 13.5, 600);
        // That there is more behind it.
        let more = long + 16.0 <= room;
        ui.text(t.name, rect(r.x + 14.0, y - 12.0, if more { long + 2.0 } else { room }, 24.0), 13.5, 600, if t.on { ui.c.text } else { ui.c.dim });
        if more {
            ui.p.icon(g::RIGHT, rect(r.x + 18.0 + long, y - 11.0, 12.0, 24.0), 9.0, ui.c.faint);
        }
    }
}
/// Where one is, and the way back to all of them.
pub fn path(ui: &mut Ui, mut head: Rect, tool: Tool) {
    let c = ui.c;
    let all = super::settings::page(Page::Tools).1;
    let w = ui.p.measure(all, 20.0, 600) + 2.0;
    let r = head.cut_left(w);
    ui.text(all, r, 20.0, 600, c.dim);
    ui.spot(rect(r.x - 9.0, r.cy() - 16.0, w + 16.0, 32.0), all, 10.0, Act::Tool(None));
    head.cut_left(9.0);
    ui.p.icon(g::RIGHT, head.cut_left(13.0), 12.0, c.faint);
    head.cut_left(9.0);
    ui.text(about(ui.st, tool).name, head, 20.0, 600, c.text);
}
/// What it looks like, what it does, and whether it is on.
pub fn hero(ui: &mut Ui, r: Rect, tool: Tool) {
    let t = about(ui.st, tool);
    let words = r.w - 36.0;
    let high = ui.p.shared().measure(&t.what, 14.0, 400, Some(words)).1;
    let pic = ((r.w - 12.0) / 1.875).min(r.h - high - 90.0);
    ui.p.fill(rect(r.x, r.y, r.w, pic + high + 84.0), 16.0, ui.c.card);
    shown(ui, &t, rect(r.x + 6.0, r.y + 6.0, r.w - 12.0, pic), 12.0);
    let y = r.y + pic + 20.0;
    ui.para(&t.what, rect(r.x + 18.0, y, words, high + 2.0), 14.0, ui.c.text);
    let label = if t.on { tr("On") } else { tr("Turn on") };
    let w = (ui.p.measure(label, 34.0 * 0.44, 600) + 34.0 * 0.9).ceil();
    state(ui, r.x + 18.0 + w, y + high + 30.0, 34.0, &t);
}

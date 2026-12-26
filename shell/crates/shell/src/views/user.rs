//! What opens from the user's picture: their folders with what is new in them, and the way out.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_platform::apps::Folder;

const W: f32 = 352.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 60.0;
const ROW: f32 = 40.0;
const FILE: f32 = 34.0;
const FOOT: f32 = 44.0;
const GAP: f32 = 12.0;

fn name(f: Folder) -> (&'static str, char) {
    match f {
        Folder::Recent => (tr("Recent"), g::CLOCK),
        Folder::Desktop => (tr("Desktop"), g::SCREEN),
        Folder::Downloads => (tr("Downloads"), g::DOWNLOAD),
        Folder::Documents => (tr("Documents"), g::FILE),
        Folder::Pictures => (tr("Pictures"), g::PICTURE),
        Folder::Music => (tr("Music"), g::MUSIC_NOTE),
        Folder::Videos => (tr("Videos"), g::PLAY),
    }
}
/// How tall the list is; while it is being read there is one line.
fn tall(st: &State) -> f32 {
    let open = st.folder.map_or(0, |_| st.files.as_ref().map_or(1, |f| f.len().max(1)));
    Folder::ALL.len() as f32 * ROW + if open > 0 { open as f32 * FILE + 6.0 } else { 0.0 }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + HEAD + FOOT + GAP * 2.0 + tall(st)).min(ctx.h - 110.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    let face = head.cut_left(56.0).center(56.0, 56.0);
    match st.face.as_ref().and_then(|p| st.icon(&format!("{}{p}", crate::icons::FACE))) {
        Some(b) => ui.p.image(&b, face, 28.0, 1.0),
        None => {
            ui.p.fill(face, 28.0, c.track);
            ui.p.icon(g::PERSON, face, 26.0, c.dim);
        }
    }
    head.cut_left(14.0);
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    for (glyph, label, act) in [(g::PERSON, tr("Account settings"), Act::Url("ms-settings:accounts".into())), (g::FOLDER, tr("Your user folder"), Act::Url(home))] {
        ui.icon_button(head.cut_right(36.0).center(34.0, 34.0), glyph, label, act).tip = Some(label.into());
    }
    ui.text(&super::bar::greeting(st), head, 15.0, 650, c.text);
    a.cut_top(GAP);

    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(GAP);
    ui.p.fill(rect(foot.x, foot.y - GAP / 2.0, foot.w, 1.0), 0.0, c.line);
    for ((glyph, label, act), r) in [
        (g::LOCKED, tr("Lock"), Act::Session(Session::Lock)),
        // The others ask first.
        (g::BEDTIME, tr("Sleep"), Act::Open(What::Menu(Menu::Ask(Session::Sleep)))),
        (g::SIGN_OUT, tr("Sign out"), Act::Open(What::Menu(Menu::Ask(Session::SignOut)))),
        (g::RESTART_ALT, tr("Restart"), Act::Open(What::Menu(Menu::Ask(Session::Restart)))),
        (g::POWER_NEW, tr("Shut down"), Act::Open(What::Menu(Menu::Ask(Session::ShutDown)))),
    ]
    .into_iter()
    .zip(foot.columns(5, 6.0))
    {
        let r = r.center(44.0, 40.0);
        ui.p.icon(glyph, r, if glyph == g::SIGN_OUT { 18.0 } else { 22.0 }, c.text);
        ui.spot(r, label, 20.0, act).tip = Some(label.into());
    }
    ui.out.body = Some((a, tall(st)));
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for f in Folder::ALL {
        let mut r = a.cut_top(ROW).inset(0.0, 1.0);
        let on = st.folder == Some(f);
        let (label, glyph) = name(f);
        let more = r.cut_right(40.0);
        ui.spot(r, label, 12.0, f.path().map_or(Act::None, Act::Url));
        let mut q = r.inset(10.0, 0.0);
        ui.p.icon(glyph, q.cut_left(20.0), 16.0, c.accent);
        q.cut_left(12.0);
        ui.text(label, q, 13.5, if on { 600 } else { 500 }, c.text);
        let s = ui.icon_button(more.center(34.0, 34.0), if on { g::UP } else { g::DOWN }, tr("Show what is in it"), Act::Folder((!on).then_some(f)));
        s.role = Role::Toggle(on);
        s.detail = label.into();
        if !on {
            continue;
        }
        match st.files.as_deref() {
            Some([]) | None => {
                let say = if st.files.is_some() { tr("Nothing here") } else { tr("Looking…") };
                ui.text(say, a.cut_top(FILE).inset(42.0, 0.0), 12.5, 400, c.faint);
            }
            Some(v) => {
                for (name, path) in v {
                    let mut r = a.cut_top(FILE);
                    r.cut_left(22.0);
                    ui.spot(r, name, 10.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                    let mut q = r.inset(10.0, 0.0);
                    ui.picture(&IconRef::File(path.clone()), q.cut_left(20.0).center(20.0, 20.0));
                    q.cut_left(10.0);
                    ui.text(name, q, 12.5, 400, c.text.alpha(0.9));
                }
            }
        }
        a.cut_top(6.0);
    }
}

//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout::{self, Edge};
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface, HAZE, SWELL};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use vitral_compose::parts::{Frame, Lens};
use vitral_compose::liquid::{Pane, Shade};
use vitral_compose::play::{Away, Carrier, Held, Touch};
use vitral_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Liquid, Thumbs};
use vitral_core::config::{Island, LightGlass, LiquidStyle, ShowKeys};
use vitral_core::{rect, Rect};
use vitral_motion::Motion;
use vitral_platform::taskbar::Strip;
use vitral_platform::util::Monitor;
use vitral_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Switcher | What::Peek | What::Wheel)
}

/// How much of the bar an edge shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

/// What a screen shows of the bar: what is at the top and what is beside the apps come and go each on their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sides {
    pub top: Side,
    pub low: Side,
    /// The islands at the lower edge, a bit for each.
    lows: u32,
}
impl Sides {
    pub fn new(st: &State, ctx: Ctx, of: impl Fn(Edge) -> Side) -> Sides {
        let lows = Island::ALL.iter().filter(|i| layout::edge(st, ctx, **i) == Edge::Bottom).fold(0, |v, i| v | 1 << *i as u32);
        Sides { top: of(Edge::Top), low: of(Edge::Bottom), lows }
    }
    /// The one an island belongs to.
    pub fn of(self, i: Island) -> Side {
        if self.lows >> i as u32 & 1 == 1 { self.low } else { self.top }
    }
    pub fn shows(self, i: Island) -> bool {
        self.of(i).shows(i)
    }
    pub fn here(self) -> bool {
        self.top == Side::Here || self.low == Side::Here
    }
    fn gone(self) -> bool {
        self.top == Side::Gone && self.low == Side::Gone
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island that is being dragged.
    pub held: Option<layout::Held>,
    pub cargo: Option<Cargo>,
    /// What a line of the menu leads to; `from` is that line.
    pub sub: Option<Panel>,
    /// The settings, which stay open beside everything else.
    pub window: Option<Panel>,
    /// Where the settings were carried to; without it they are in the middle.
    pub sheet: Option<(f32, f32)>,
    /// They are being carried. Every screen they reach shows its part.
    pub tow: Option<Tow>,
    /// They fill the screen.
    pub full: bool,
    /// The player of the desktop, on its way to another place or screen. Its grip is a share of its size.
    pub song: Option<Tow>,
}
/// Where the pointer is on the desktop, and where on the window it took hold.
#[derive(Clone, Copy, Debug)]
pub struct Tow {
    pub at: (i32, i32),
    pub grip: (f32, f32),
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Further into the menu.
    Sub,
    Menu,
    Sheet,
    Pop,
    /// One of the pieces of the quick settings.
    Bead(Bead),
    Bar(Island),
    /// The settings: a window among those of the programs.
    Own,
    /// Under all windows.
    Desk,
    /// The slit, there too.
    Nook,
}

/// What lies on the desktop, in windows of its own under all others. They cover the same pixels as
/// those above, so the glass can come from the same picture.
struct Desk {
    show: isize,
    input: isize,
    _target: DesktopWindowTarget,
    surface: Surface,
    region: Rect,
    /// It is being dragged, over everything else.
    carried: bool,
    /// In front of the desktop that "show desktop" has brought forward.
    lifted: bool,
    /// Nobody can see it, and this is what it has missed.
    covered: bool,
    owed: u32,
}
impl Drop for Desk {
    fn drop(&mut self) {
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

/// The keys of a shortcut, each a piece of glass, in a window that takes no clicks: on the desktop or over everything.
struct Caps {
    show: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    keys: Vec<(u16, Surface)>,
    leaving: Vec<Surface>,
    top: bool,
}
impl Caps {
    fn new(gfx: &Gfx, m: &Monitor, top: bool) -> Result<Caps> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h, top)?;
        win::destroy(input);
        let made = (|| {
            let c = &gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(vitral_platform::util::hwnd(show), false)? };
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok((target, root))
        })();
        let (target, root) = made.inspect_err(|_: &Error| win::destroy(show))?;
        vitral_compose::liquid::leave_out(show);
        Ok(Caps { show, _target: target, root, keys: vec![], leaving: vec![], top })
    }
    fn surfaces(&self) -> impl Iterator<Item = &Surface> {
        self.keys.iter().map(|k| &k.1).chain(&self.leaving)
    }
}
impl Drop for Caps {
    fn drop(&mut self) {
        win::destroy(self.show);
    }
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    touch: Touch,
    style: GlassStyle,
    wall: Option<Layer>,
    liquid: Option<Liquid>,
    lens: Lens,
    /// The pointer is over the apps.
    near: std::cell::Cell<bool>,
    /// The pointer is in a window on the desktop. What lies above that, folded or behind a program, is not under it.
    pub low: std::cell::Cell<bool>,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    strip: Option<Strip>,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    /// The quick settings, which are not one panel but several pieces.
    beads: Vec<(Bead, Surface)>,
    sheet: Option<Surface>,
    /// The distances, while an island is being moved.
    ruler: Option<Layer>,
    menu: Option<Surface>,
    sub: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    desk: Option<Desk>,
    nook: Option<Desk>,
    caps: Option<Caps>,
    /// The pointer is on it.
    risen: bool,
    own: Option<Desk>,
    /// The same, fading away.
    parting: Option<Desk>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Sides,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    /// The edge that belongs to the bar. The lower one brings the dock back.
    edge: Option<Edge>,
    hide_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h, true)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let size = st.cfg.general.size.factor();
        let scale = if st.setup { views::welcome::fitting(m.scale, size, m.h as f32) } else { m.scale * size };
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(vitral_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            touch,
            style: GlassStyle::new(Backdrop::Solid, scale, Self::shadow(st)),
            wall: None,
            liquid: None,
            lens: Lens::new(gfx)?,
            near: Default::default(),
            low: Default::default(),
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            strip: None,
            bar: vec![],
            carriers: vec![],
            pop: None,
            beads: vec![],
            sheet: None,
            ruler: None,
            menu: None,
            sub: None,
            tip: None,
            cargo: None,
            target: None,
            desk: None,
            nook: None,
            caps: None,
            risen: false,
            own: None,
            parting: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Sides { top: Side::Here, low: Side::Here, lows: 0 },
            alone: false,
            unseen: false,
            kept_off: false,
            edge: layout::strip(st, m.id).map(|s| s.0),
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            1.0
        } else {
            0.55
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        let liquid = !solid && wall.is_none() && st.cfg.look.glass == vitral_core::config::Glass::Liquid;
        if !liquid {
            self.liquid = None;
        } else if self.liquid.is_none() {
            let m = &self.m;
            // Without it, what Windows blurs does.
            self.liquid = Liquid::new(&self.gfx, self.show, m.id, (m.x, m.y, m.w, m.h), self.scale).inspect_err(|e| eprintln!("liquid: {e}")).ok();
        }
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => self.liquid.as_ref().map_or(Ok(Backdrop::Live), |l| l.brush.cast().map(|b| Backdrop::Liquid(b, st.cfg.look.liquid == LiquidStyle::Clear)))?,
        };
        self.style = GlassStyle::new(backdrop, self.scale, Self::shadow(st));
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let desk = [&mut self.desk, &mut self.nook, &mut self.own].into_iter().flatten().map(|d| &mut d.surface);
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain(self.beads.iter_mut().map(|b| &mut b.1)).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.sub, &mut self.tip, &mut self.cargo].into_iter().flatten()).chain(desk) {
            s.redo(&cx, &self.style)?;
        }
        for (_, s) in self.caps.iter_mut().flat_map(|c| &mut c.keys) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// Put everything where it belongs, without a transition.
    pub fn steady(&self) {
        let below = self.desk.iter().chain(&self.nook).flat_map(|d| [d.show, d.input]);
        for h in [self.show, self.input].into_iter().chain(below).chain(self.caps.iter().map(|c| c.show)) {
            win::cover(h, &self.m);
        }
        for (_, c) in &self.carriers {
            let _ = c.settle();
        }
        let desk = [&self.desk, &self.nook, &self.own].into_iter().flatten().map(|d| &d.surface);
        for s in self.bar.iter().map(|b| &b.1).chain(self.beads.iter().map(|b| &b.1)).chain([&self.pop, &self.sheet, &self.menu, &self.sub, &self.tip].into_iter().flatten()).chain(desk) {
            let _ = s.glass.settle();
        }
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, strip: Option<(Edge, f32)>) {
        let Some((edge, h)) = strip else {
            self.strip = None;
            return;
        };
        let height = (h * self.scale).round() as i32;
        self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP)).set(&self.m, edge == Edge::Top, height);
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, (edge, h): (Edge, f32)) -> (i32, i32, i32, i32) {
        let (m, h) = (&self.m, (h * self.scale).round() as i32);
        let y = if edge == Edge::Top { m.y } else { m.y + m.h - h };
        (m.x, y, m.x + m.w, y + h)
    }
    pub fn forget_strip(&mut self) {
        self.strip = None;
    }

    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let sub = mine(&shown.sub).filter(|_| menu.is_some());
        let on_pointer = shown.held.as_ref().filter(|h| h.monitor == self.m.id);
        let mut places = layout::islands(st, &sh, &mut self.ctx, on_pointer);
        if self.alone {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
            }
        }
        let foot = |e: Edge| if e == Edge::Bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        // What opens belongs to where it was opened from.
        let ctx = self.ctx;
        let side = |p: &Option<Panel>| match p {
            // It grows downwards, as the list gets longer.
            Some(p) if p.what == What::Start => (0.5, 0.0),
            _ => foot(p.as_ref().map_or(Edge::Bottom, |p| layout::edge_at(ctx, p.from.cy()))),
        };
        let (pop_foot, tip_foot) = (side(&panel), side(&tip));
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = What::Island(*i);
            // One that changes edges leaves the one and comes in at the other.
            // One on the pointer goes all the way with it.
            let edge = layout::edge_at(ctx, r.cy());
            let held = on_pointer.is_some_and(|h| h.island == *i);
            let stays = |b: &(Island, Surface)| b.0 == *i && (held || layout::edge_at(ctx, b.1.rect.cy()) == edge);
            match old.iter().position(stays) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let turned = layout::edge_at(ctx, s.rect.cy()) != edge;
                    // Growing swings a little, going back does not.
                    let spring = match () {
                        // Where there is no room it waits beside the others, and hops over them.
                        _ if held && on_pointer.is_some_and(|h| (r.x - h.x).abs() > 0.5) => motion.feedback(),
                        _ if held || unseen => None,
                        _ if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    if turned {
                        let (x, y) = foot(edge);
                        s.glass.set_anchor(x, y)?;
                    }
                    s.update(&cx, &what, *r, dirty, spring)?;
                    if held {
                        s.glass.lift(0.0, motion.feedback())?;
                        // It lies above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, foot(layout::edge(st, self.ctx, *i)))?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    if first || !self.side.shows(*i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover(), motion.pop())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            s.glass.pop_out(motion.popover())?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        if first {
            self.carry(st, motion, None, |i| self.side.shows(i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // The quick settings hang from their island, each piece on its own.
        let column = panel.as_ref().and_then(|p| match p.what {
            What::Quick(q) => q.column().map(|open| (open, p.from)),
            _ => None,
        });
        let panel = panel.filter(|_| column.is_none());
        match column {
            Some((open, from)) => {
                let from = places.iter().find(|i| i.0 == Island::Status && i.1.w > 0.0).map_or(from, |i| i.1);
                let start = (from.cx(), if layout::edge_at(ctx, from.cy()) == Edge::Bottom { from.y } else { from.bottom() });
                let side = if from.cx() * 2.0 > ctx.w { 1.0 } else { 0.0 };
                // When one opens, all go at the same pace, or they would touch on the way.
                let turns = self.beads.iter().any(|(b, s)| s.what != What::Bead(*b, open == Some(*b)));
                for (b, r) in views::quick::column(st, ctx, from, open) {
                    let what = What::Bead(b, open == Some(b));
                    if let Some((_, s)) = self.beads.iter_mut().find(|s| s.0 == b) {
                        s.update(&cx, &what, r, dirty, motion.follow().filter(|_| !turns).or(motion.panel()))?;
                        continue;
                    }
                    // Its top stays where it is while it grows.
                    let s = Surface::new(&cx, &self.style, size, &what, r, (side, 0.0))?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    s.glass.pop_in((start.0 * self.scale, start.1 * self.scale), motion.popover(), motion.pop())?;
                    self.beads.push((b, s));
                }
            }
            None => {
                for (_, s) in self.beads.drain(..) {
                    s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    self.leaving.push((s, None));
                }
            }
        }

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        // Magnified apps, and the number on them, reach above the bar.
        let reach = |p: &Panel, clear: f32, usual: f32| if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { clear } else { usual };
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                What::Switcher => views::switcher::place(st, cx.ctx, s),
                // Around the pointer.
                What::Wheel => layout::inside(cx.ctx, (p.from.x - s.0 / 2.0, p.from.y - s.1 / 2.0), s),
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(Menu::Desk(d)) if *d != crate::state::Desk::Main => layout::beside(cx.ctx, p.from, s),
                What::Menu(_) => layout::at(cx.ctx, p.from.x, p.from.y, s),
                What::Tip(_) => layout::above(cx.ctx, p.from, s, reach(p, 16.0, 9.0)),
                What::Start => layout::launcher(cx.ctx, s),
                _ => layout::above(cx.ctx, p.from, s, reach(p, 22.0, layout::GAP)),
            }
        };
        // The icon of the file that is looked at, if it is on this screen.
        let icon = st.peek_at.map(|r| r.offset(-self.m.x as f32, -self.m.y as f32)).filter(|r| rect(0.0, 0.0, size.0, size.1).contains(r.cx(), r.cy())).filter(|_| !motion.reduced);
        let slots = [(&mut self.pop, floating(&panel, false), pop_foot), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.sub, sub, (0.0, 0.0)), (&mut self.tip, tip, tip_foot)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_) | What::Tip(_)) && s.what != p.what;
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what && p.what != What::Switcher).or(motion.panel()) })?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) || p.what == What::Start => (r.cx(), r.cy()),
                        _ => (p.from.cx(), if anchor == (0.5, 1.0) { r.bottom() } else { r.y }),
                    };
                    if p.what == What::Peek {
                        if cx.st.cfg.peek.blur {
                            s.glass.haze(Some(HAZE * self.scale), 0.0, motion.content_in() * 2)?;
                        }
                        // One that is still on its way back turns around where it is.
                        let was = self.leaving.iter().position(|l| l.0.what == What::Peek && !motion.reduced).map(|i| self.leaving.remove(i).0);
                        if let Some(w) = &was {
                            self.panels.Children()?.Remove(&w.glass.root)?;
                        }
                        let seen = was.map(|w| w.glass.shape(Instant::now()).rect);
                        if let Some(from) = seen.or(icon) {
                            s.glass.unfold(from, seen.is_some(), motion.unfold(), motion.content_in())?;
                            *slot = Some(s);
                            continue;
                        }
                    }
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    // A name that follows the pointer, and what is only held for a moment, are there at once.
                    let on = motion.pop().filter(|_| !matches!(p.what, What::Tip(_) | What::Switcher | What::Peek));
                    s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time, on)?;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    let peek = s.what == What::Peek;
                    if peek && cx.st.cfg.peek.blur {
                        s.glass.haze(None, HAZE * self.scale, motion.popover() * 2)?;
                    }
                    match icon.filter(|_| peek) {
                        Some(i) => s.glass.fold(i, motion.retreat(), motion.popover() * 2)?,
                        None => s.glass.pop_out(motion.popover().mul_f32(0.8))?,
                    }
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        // Liquid menus keep their own blur; what Windows blurs needs more only where other glass of this window is under it.
        let live = matches!(self.style.backdrop, Backdrop::Live);
        if live || matches!(self.style.backdrop, Backdrop::Liquid(..)) {
            let mut below: Vec<Rect> = self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| b.1.rect).chain(self.beads.iter().map(|b| b.1.rect)).chain([&self.pop, &self.sheet].into_iter().flatten().map(|s| s.rect)).collect();
            for s in [&self.menu, &self.sub].into_iter().flatten() {
                let r = s.rect;
                s.glass.lies_on_glass(!live || below.iter().any(|b| b.x < r.right() && r.x < b.right() && b.y < r.bottom() && r.y < b.bottom()))?;
                below.push(r);
            }
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.furnish(st, motion, shown, dirty)?;
        self.slit(st, motion, dirty)?;
        self.settle(st, motion, shown, dirty)?;
        self.caps(st, motion)?;
        self.measure(st, &places, shown.held.as_ref().filter(|h| h.monitor == self.m.id).map(|h| h.island))?;
        self.mask();
        self.pour(st);
        Ok(())
    }

    /// The settings go along with the pointer, all of them or one of their sides.
    pub fn shift(&mut self, st: &State, motion: Motion, to: (f32, f32), size: Option<(f32, f32)>) {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        if let Some(d) = &mut self.own {
            let (what, r) = (d.surface.what.clone(), layout::inside(self.ctx, to, size.unwrap_or((d.surface.rect.w, d.surface.rect.h))));
            let _ = d.surface.update(&cx, &what, r, 0, None);
            d.cut(self.scale);
        }
        self.pour(st);
    }
    /// While an island is being moved: how much room there is, in pixels of the screen.
    fn measure(&mut self, st: &State, all: &[(Island, Rect)], held: Option<Island>) -> Result<()> {
        let Some(held) = held else {
            if let Some(l) = self.ruler.take() {
                self.panels.Children()?.Remove(&l.visual)?;
            }
            return Ok(());
        };
        let l = match self.ruler.take() {
            Some(l) => l,
            None => {
                let l = self.gfx.layer()?;
                self.panels.Children()?.InsertAtBottom(&l.visual)?;
                l
            }
        };
        let Some(row) = all.iter().find(|p| p.0 == held).map(|p| p.1) else { return Ok(()) };
        let (ctx, k, size) = (self.ctx, self.scale, (self.m.w, self.m.h));
        let mode = layout::mode(st, ctx, held);
        let free = layout::free(all, ctx, mode);
        let ghost = layout::nearest_even(all, held, ctx, mode);
        let h = views::bar::RULER;
        let y = if mode == layout::Mode::Top { 0.0 } else { ctx.h - h };
        l.paint(ctx.w, h, k, |p| views::bar::ruler(p, st, ctx, row.offset(0.0, -y), &free, ghost, k, size))?;
        l.visual.SetOffset(windows_numerics::Vector3 { X: 0.0, Y: (y * k).round(), Z: 0.0 })?;
        self.ruler = Some(l);
        Ok(())
    }

    /// What lies on the desktop of one of the screens.
    fn furnish(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let w = &st.cfg.widgets;
        let r = match shown.song {
            Some(t) => views::music::carried(w.player, self.point(t.at.0 - self.m.x, t.at.1 - self.m.y), t.grip, self.ctx, self.scale),
            None => views::music::place(w.player, w.at, self.ctx),
        };
        // While it is carried the first window stays, wherever it is: it has the pointer.
        let here = if shown.song.is_some() { self.desk.is_some() || self.reached(r) } else { self.m.id == views::music::screen(st) };
        if !w.music || !here {
            self.desk = None;
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        // Glass that nobody sees costs nothing: a window over the whole screen is over this as well.
        let covered = self.kept_off || st.wide.contains(&self.m.id) && shown.song.is_none();
        if self.desk.is_none() {
            let m = &self.m;
            let d = Desk::new(&cx, &self.style, (m.w as f32, m.h as f32), win::pair(m.x, m.y, m.w, m.h, false)?, &What::Music, r)?;
            d.surface.glass.show()?;
            let (show, input) = (d.show, d.input);
            for h in [show, input] {
                win::sink(h);
                win::visible(h, !self.kept_off);
            }
            self.desk = Some(d);
        }
        let d = self.desk.as_mut().unwrap();
        d.owed |= dirty;
        d.covered = covered;
        let was = std::mem::replace(&mut d.carried, shown.song.is_some());
        if !covered || was {
            // Let go over an edge, it comes back onto the screen.
            let spring = if was && !d.carried { motion.panel() } else { None };
            d.surface.update(&cx, &What::Music, r, std::mem::take(&mut d.owed), spring)?;
        }
        d.cut(self.scale);
        if was != d.carried {
            d.lifted = false;
            let to = if d.carried { win::raise } else { win::sink };
            [d.show, d.input].into_iter().for_each(to);
            self.raise();
        }
        Ok(())
    }
    /// The slit that leads to the wallpapers, on every screen that has a bar.
    fn slit(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        if !st.cfg.widgets.walls || !st.cfg.general.fan {
            self.nook = None;
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let dock = self.island(Island::Apps).filter(|_| self.side.shows(Island::Apps));
        let (what, r) = (What::Nook(self.risen), views::nook::place(self.risen, dock, self.ctx));
        if self.nook.is_none() {
            let m = &self.m;
            let d = Desk::new(&cx, &self.style, (m.w as f32, m.h as f32), win::pair(m.x, m.y, m.w, m.h, false)?, &what, r)?;
            // It grows up from its line.
            d.surface.glass.set_anchor(0.5, 1.0)?;
            d.surface.glass.show()?;
            for h in [d.show, d.input] {
                win::sink(h);
                win::visible(h, !self.kept_off);
            }
            self.nook = Some(d);
        }
        let d = self.nook.as_mut().unwrap();
        d.owed |= dirty;
        d.covered = self.kept_off || st.wide.contains(&self.m.id);
        if !d.covered {
            d.surface.update(&cx, &what, r, std::mem::take(&mut d.owed), if self.risen { motion.panel() } else { motion.retreat() })?;
        }
        d.cut(self.scale);
        Ok(())
    }
    /// The keys of the shortcut that is being pressed, on the main screen only.
    pub fn caps(&mut self, st: &State, motion: Motion) -> Result<()> {
        let mode = st.cfg.general.show_keys;
        // Without fading: a screenshot would still find them there.
        if mode == ShowKeys::Off || st.chord.snaps() {
            self.caps = None;
            return Ok(());
        }
        let top = mode == ShowKeys::Everywhere;
        // In the settings one tries what one has just picked there.
        let trying = self.own.as_ref().is_some_and(|d| d.input == vitral_platform::wins::foreground());
        let here = self.m.id == st.main && (trying || top || st.chord_desk && !self.kept_off && !st.wide.contains(&self.m.id));
        let mut keys: Vec<(u16, bool)> = st.chord.keys().filter(|k| here && !views::caps::label(k.0).is_empty()).collect();
        let names: Vec<u16> = keys.iter().map(|k| k.0).collect();
        let dock = self.island(Island::Apps).filter(|r| layout::edge_at(self.ctx, r.cy()) == Edge::Bottom);
        let places = views::caps::place(&self.gfx.shared, &names, dock, self.ctx);
        // What the shortcut has opened matters more.
        let open = [&self.pop, &self.sheet, &self.menu].into_iter().flatten();
        let hides = |o: Rect| places.iter().any(|r| r.x < o.right() && o.x < r.right() && r.y < o.bottom() && o.y < r.bottom());
        if open.map(|s| s.rect).any(hides) {
            keys.clear();
        }
        if self.caps.as_ref().is_some_and(|c| c.top != top) {
            self.caps = None;
        }
        if self.caps.is_none() {
            if keys.is_empty() {
                return Ok(());
            }
            self.caps = Some(Caps::new(&self.gfx, &self.m, top)?);
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let c = self.caps.as_mut().unwrap();
        if !keys.is_empty() && c.surfaces().next().is_none() {
            if !top {
                win::sink(c.show);
            }
            win::visible(c.show, true);
            // "Show desktop" has put the desktop in front of what lies on it.
            if top || trying || vitral_platform::wins::under_desktop(c.show) {
                win::raise(c.show);
            }
        }
        let mut old = std::mem::take(&mut c.keys);
        for ((k, held), r) in keys.into_iter().zip(places) {
            let what = What::Cap(k, held);
            if let Some(i) = old.iter().position(|o| o.0 == k) {
                let mut s = old.remove(i).1;
                s.update(&cx, &what, r, 0, motion.panel())?;
                c.keys.push((k, s));
                continue;
            }
            let s = Surface::new(&cx, &self.style, (self.m.w as f32, self.m.h as f32), &what, r, (0.5, 0.5))?;
            c.root.Children()?.InsertAtTop(&s.glass.root)?;
            s.glass.pop_in(px(r, self.scale).center_point(), motion.popover(), None)?;
            c.keys.push((k, s));
        }
        for (_, s) in old {
            s.glass.pop_out(motion.popover())?;
            c.leaving.push(s);
        }
        Ok(())
    }
    /// The pointer has come to the slit, or has left it.
    pub fn rise(&mut self, st: &State, motion: Motion, up: bool) {
        if std::mem::replace(&mut self.risen, up) != up {
            let _ = self.slit(st, motion, 0);
            self.pour(st);
        }
    }
    /// The settings on this screen, in their own window.
    fn settle(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        // While it is carried the first window stays, wherever it is: it has the pointer.
        let here = |p: &&Panel| p.monitor == self.m.id || shown.tow.is_some_and(|t| self.own.is_some() || self.reached(self.towed(st, &p.what, t)));
        let Some(p) = shown.window.as_ref().filter(here) else {
            if let Some(d) = self.own.take() {
                win::region(d.input, &[]);
                d.surface.glass.pop_out(motion.popover().mul_f32(0.8))?;
                self.parting = Some(d);
            }
            return Ok(());
        };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let s = self.sized(st, &p.what);
        let mut r = match (shown.tow, shown.sheet) {
            (Some(t), _) => self.towed(st, &p.what, t),
            _ if shown.full && matches!(p.what, What::Settings(_)) => self.whole(),
            (_, Some(at)) => layout::inside(self.ctx, at, s),
            _ => layout::middle(self.ctx, s),
        };
        // Their pages are at the bottom: not under the dock.
        if shown.tow.is_none() && matches!(p.what, What::Settings(_)) {
            r.y = r.y.min(self.whole().bottom() - r.h).max(layout::MARGIN);
        }
        match &mut self.own {
            None => {
                let m = &self.m;
                let name = match p.what {
                    What::Welcome(_) if st.setup => vitral_core::i18n::tr("Vitral installer"),
                    What::Welcome(_) => vitral_core::APP,
                    _ => vitral_core::i18n::tr("Vitral settings"),
                };
                let d = Desk::new(&cx, &self.style, (m.w as f32, m.h as f32), win::window(m.x, m.y, m.w, m.h, name)?, &p.what, r)?;
                win::visible(d.input, true);
                win::visible(d.show, true);
                if shown.tow.is_some() {
                    d.surface.glass.show()?;
                } else {
                    d.surface.glass.pop_in((r.cx() * self.scale, r.cy() * self.scale), motion.popover(), motion.pop())?;
                }
                self.own = Some(d);
            }
            Some(d) => {
                d.owed |= dirty;
                d.covered = st.sheet_covered;
                // What nobody sees can wait.
                if !d.covered {
                    let spring = if shown.tow.is_some() { None } else { motion.follow().filter(|_| d.surface.what == p.what).or(motion.panel()) };
                    d.surface.update(&cx, &p.what, r, std::mem::take(&mut d.owed), spring)?;
                }
            }
        }
        self.own.iter_mut().for_each(|d| d.cut(self.scale));
        Ok(())
    }
    /// The settings go along with the pointer, over the edge of the screen too.
    pub fn tow(&mut self, st: &State, motion: Motion, shown: &Shown) {
        let _ = self.settle(st, motion, shown, 0);
        self.pour(st);
    }
    fn towed(&self, st: &State, what: &What, t: Tow) -> Rect {
        let s = self.sized(st, what);
        let (x, y) = self.point(t.at.0 - self.m.x, t.at.1 - self.m.y);
        rect(x - t.grip.0, y - t.grip.1, s.0, s.1)
    }
    /// How big their window is here: the settings leave the dock its place.
    fn sized(&self, st: &State, what: &What) -> (f32, f32) {
        let (w, h) = views::size(st, &self.gfx.shared, self.ctx, what);
        (w, if matches!(what, What::Settings(_)) { h.min(self.whole().h.max(views::settings::LEAST.1)) } else { h })
    }
    fn reached(&self, r: Rect) -> bool {
        r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h
    }
    /// All that windows may take of this screen.
    fn whole(&self) -> Rect {
        let (m, k) = (&self.m, self.scale);
        let (l, t, r, b) = vitral_platform::util::work_area(m.id).unwrap_or((m.x, m.y, m.x + m.w, m.y + m.h));
        let (l, t, r, b) = (l.max(m.x) - m.x, t.max(m.y) - m.y, r.min(m.x + m.w) - m.x, b.min(m.y + m.h) - m.y);
        rect(l as f32 / k, t as f32 / k, (r - l) as f32 / k, (b - t) as f32 / k).inset(layout::MARGIN, layout::MARGIN)
    }
    /// The side of the settings that is at this point. The installer has one size.
    pub fn side_of_own(&self, x: f32, y: f32) -> Option<(i8, i8)> {
        let s = self.surface(Slot::Own).filter(|s| matches!(s.what, What::Settings(_)))?;
        layout::side(s.rect, x, y)
    }
    /// The window of the settings, or of the installer.
    pub fn own(&self) -> Option<isize> {
        self.own.as_ref().map(|d| d.input)
    }
    /// Is the song on the desktop to be seen?
    pub fn sings(&self) -> bool {
        self.desk.as_ref().is_some_and(|d| !d.covered)
    }
    /// Does it not know yet that it is covered, or no longer is?
    pub fn stale(&self, covered: bool) -> bool {
        self.desk.iter().chain(&self.nook).any(|d| d.covered != covered)
    }
    /// Is this a window that takes the clicks on the desktop?
    pub fn below(&self, h: isize) -> bool {
        self.desk.iter().chain(&self.nook).any(|d| d.input == h)
    }
    #[cfg(test)]
    pub fn under(&self) -> Option<isize> {
        self.desk.iter().chain(&self.nook).map(|d| d.input).next()
    }
    /// The player goes along with the pointer, over the edge of the screen too.
    pub fn slip(&mut self, st: &State, motion: Motion, shown: &Shown) {
        let _ = self.furnish(st, motion, shown, 0);
        self.pour(st);
    }
    /// "Show desktop" puts the desktop in front of what lies on it; there it comes along, until
    /// something else is in front again, or a game lies over it, which may not have the keyboard yet.
    pub fn stay_on_the_desktop(&mut self, desktop_in_front: bool) {
        let mut lifted = false;
        for d in self.desk.iter_mut().chain(&mut self.nook) {
            if d.carried {
                continue;
            }
            let lift = !self.kept_off && if d.lifted { desktop_in_front } else { vitral_platform::wins::under_desktop(d.show) };
            if lift == d.lifted {
                continue;
            }
            d.lifted = lift;
            lifted |= lift;
            for h in [d.show, d.input] {
                if lift {
                    win::raise(h);
                } else {
                    win::sink(h);
                }
            }
        }
        if lifted {
            self.raise();
        }
    }
    /// Tell the liquid glass where glass is.
    pub fn pour(&self, st: &State) {
        let Some(l) = &self.liquid else { return };
        let bar = self.bar.iter().filter(|b| self.side.shows(b.0)).map(|(i, s)| Pane { rainbow: *i == Island::Apps && st.look.animations, turns: *i == Island::Apps && st.look.animations && self.near.get(), ..s.glass.pane() });
        // All glass is one picture, and a panel shows whatever is painted where it is. So what lies on panels, or is
        // on its way out, is painted before them, or its outline would show through them while it fades.
        let first = self.leaving.iter().map(|x| &x.0).chain([&self.sub, &self.menu].into_iter().flatten());
        let above = [&self.pop, &self.sheet, &self.cargo].into_iter().flatten().chain(self.beads.iter().map(|b| &b.1));
        let desk = self.desk.iter().chain(&self.nook).chain(&self.own).chain(&self.parting).filter(|d| !d.covered).map(|d| &d.surface).chain(self.caps.iter().flat_map(|c| c.surfaces())).map(|s| s.glass.pane());
        let theme = match st.cfg.look.light(st.pal.dark) {
            Some(LightGlass::Strong) => (Shade::Strong, st.pal.glass),
            Some(LightGlass::Soft) => (Shade::Soft, st.pal.glass),
            _ => (if st.pal.dark { Shade::Dark } else { Shade::White }, st.pal.accent),
        };
        // A tip is one plain colour and needs no glass.
        l.panes(first.filter(|s| !matches!(s.what, What::Tip(_))).map(|s| s.glass.pane()).chain(bar).chain(above.map(|s| s.glass.pane())).chain(desk).collect(), (theme.0, theme.1, st.cfg.look.liquid == LiquidStyle::Early));
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                if self.sheet.is_none() {
                    self.thumbs.clear();
                }
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale, None);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = if layout::edge_at(self.ctx, r.cy()) == Edge::Bottom { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else if self.sheet.is_some() && self.thumbs.any() {
            // They are there already, and go to their new places.
            self.thumbs_at = None;
            self.thumbs.show(&list, 9.0 * self.scale, motion.panel());
        } else {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k)))).collect()
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if !self.kept_off && self.edge == Some(Edge::Bottom) && self.side.low != Side::Here {
            // A thread at the edge brings the dock back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            v.push((0, self.m.h - strip, self.m.w, self.m.h, 0));
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.side.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| b.1.rect).collect();
        for r in resting {
            // Without an edge of our own there is the taskbar of Windows.
            let r = px(if self.edge.is_some() { self.to_the_edge(r) } else { r }, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| &b.1).chain(self.beads.iter().map(|b| &b.1)).chain([&self.pop, &self.sheet, &self.menu, &self.sub].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    fn to_the_edge(&self, r: Rect) -> Rect {
        match layout::edge_at(self.ctx, r.cy()) {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (b, s) in &mut self.beads {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bead(*b));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu), (Slot::Sub, &mut self.sub)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        if self.own.as_mut().is_some_and(|d| std::mem::take(&mut d.surface.swapped)) {
            out.push(Slot::Own);
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    /// The pieces of the quick settings on this screen, in their order.
    pub fn beads(&self) -> impl Iterator<Item = Slot> + '_ {
        self.beads.iter().map(|b| Slot::Bead(b.0))
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sub => self.sub.as_ref(),
            Slot::Own => self.own.as_ref().map(|d| &d.surface),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bead(b) => self.beads.iter().find(|x| x.0 == b).map(|x| &x.1),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
            Slot::Desk => self.desk.as_ref().map(|d| &d.surface),
            Slot::Nook => self.nook.as_ref().map(|d| &d.surface),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sub => self.sub.as_mut(),
            Slot::Own => self.own.as_mut().map(|d| &mut d.surface),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bead(b) => self.beads.iter_mut().find(|x| x.0 == b).map(|x| &mut x.1),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
            Slot::Desk => self.desk.as_mut().map(|d| &mut d.surface),
            Slot::Nook => self.nook.as_mut().map(|d| &mut d.surface),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Sub, Slot::Menu, Slot::Sheet, Slot::Pop];
        slots.extend(self.beads());
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.extend([Slot::Own, Slot::Nook, Slot::Desk]);
        slots.into_iter().filter(|s| !self.low.get() || matches!(s, Slot::Nook | Slot::Desk)).find_map(|s| {
            let f = self.surface(s)?;
            let below = || matches!(f.what, What::Island(_)).then(|| self.to_the_edge(f.rect)).filter(|e| e.contains(x, y)).map(|_| (x - f.rect.x, f.rect.h / 2.0));
            let near = || (s == Slot::Nook && views::nook::reach(f.rect).contains(x, y)).then(|| (x - f.rect.x, f.rect.h / 2.0));
            let (lx, ly) = f.local(x, y).or_else(below).or_else(near)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    /// Where the islands would stand if this one were let go now, for both rows: what one leaves behind keeps its gaps.
    pub fn settled(&self, st: &State, held: &layout::Held) -> Vec<(String, Vec<vitral_core::config::Place>)> {
        let mut ctx = self.ctx;
        let mode = layout::mode(st, ctx, held.island);
        let mut all = layout::islands(st, &self.gfx.shared, &mut ctx, Some(&layout::Held { down: true, y: None, ..held.clone() }));
        if !layout::balanced(st, mode) {
            layout::couple(&mut all, held.island, ctx, mode);
        }
        let other = if mode == layout::Mode::Top { layout::Mode::Foot } else { layout::Mode::Top };
        let two = layout::both(st, self.m.id).then_some(other);
        [mode].into_iter().chain(two).map(|m| layout::keep(st, &all, ctx, m, held.island)).collect()
    }
    /// Where all stand now, if the bar has chosen that itself.
    pub fn frozen(&self, st: &State, held: &layout::Held) -> Option<Vec<(String, Vec<vitral_core::config::Place>)>> {
        // Over a window it is only for there, and the desktop keeps its symmetry.
        (layout::balanced(st, layout::mode(st, self.ctx, held.island)) && !layout::over(st, self.m.id)).then(|| self.settled(st, held)).filter(|p| !p.is_empty())
    }
    /// Where the music would be if it were not wider for a line of its song.
    pub fn music_at_rest(&self, st: &State) -> Option<Rect> {
        views::bar::line_width(st, &self.gfx.shared)?;
        layout::at_rest(st, &self.gfx.shared, &mut self.ctx.clone(), None).into_iter().find(|p| p.0 == Island::Pill).map(|p| p.1)
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&self, st: &State, x: Option<f32>, motion: Motion) {
        if self.near.replace(x.is_some()) != x.is_some() {
            self.pour(st);
        }
        let _ = match x {
            Some(x) => {
                let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
                self.lens.follow((x - left) * self.scale)
            }
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
        let _ = self.lens.follow((x - left) * self.scale);
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
        if let Some(d) = self.desk.as_ref().filter(|d| !d.covered) {
            d.surface.page.levels(v, time);
        }
    }
    /// Whether that is where the music has its bars, or its keys.
    pub fn on_keys(&self, x: f32) -> bool {
        self.island(Island::Pill).is_some_and(|r| x > r.right() - views::bar::KEYS)
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave()) || self.desk.as_ref().is_some_and(|d| !d.covered && d.surface.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let dy = if layout::edge(st, self.ctx, i) == Edge::Bottom { 76.0 } else { -76.0 } * self.scale;
            let pull = if self.alone { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull, y: dy, scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6, y: dy, scale: 0.72 }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Sides, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        if side.shows(Island::Pill) {
            let alone = side.of(Island::Pill) == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        // One that changes edges at the same time leaves and comes as that is drawn.
        let stays = |i: Island| self.island(i).is_none_or(|r| layout::edge_at(self.ctx, r.cy()) == layout::edge(st, self.ctx, i));
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i) && stays(i)));
        if side.gone() {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was.gone() {
            self.wake();
        }
        self.mask();
        self.pour(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    /// `edge`: the one of the bar.
    pub fn keep_off(&mut self, on: bool, edge: Option<Edge>) {
        if (self.kept_off, self.edge) != (on, edge) {
            (self.kept_off, self.edge) = (on, edge);
            self.mask();
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, motion: Motion, x: f32) {
        let time = motion.bloom();
        if time.is_zero() || self.side.low == Side::Here {
            return;
        }
        if self.side.gone() {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, self.m.h as f32, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        let dy = if layout::edge(st, self.ctx, i) == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st, self.ctx)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = vitral_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, SWELL * self.scale, None).and_then(|_| s.glass.press(false, 0.0, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        for h in [self.input].into_iter().chain(self.desk.iter().chain(&self.nook).chain(&self.own).flat_map(|d| [d.input, d.show])) {
            win::visible(h, !gone);
        }
        // They come back by themselves with the next shortcut.
        self.caps.iter().filter(|_| gone).for_each(|c| win::visible(c.show, false));
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, st: &State, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        let desk = [&mut self.desk, &mut self.nook, &mut self.own].into_iter().flatten().map(|d| &mut d.surface);
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain(self.beads.iter_mut().map(|b| &mut b.1)).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.sub, &mut self.tip, &mut self.cargo].into_iter().flatten()).chain(desk) {
            soon(s.tick(now));
        }
        let glasses = self.leaving.len() + self.parting.iter().len();
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if let Some(d) = &mut self.parting {
            soon(d.surface.tick(now));
            if !d.surface.glass.leaving() {
                self.parting = None;
            }
        }
        let mut parted = false;
        if let Some(c) = &mut self.caps {
            c.keys.iter_mut().for_each(|k| soon(k.1.tick(now)));
            let root = &c.root;
            c.leaving.retain_mut(|s| {
                soon(s.tick(now));
                let keep = s.glass.leaving();
                if !keep {
                    let _ = root.Children().and_then(|r| r.Remove(&s.glass.root));
                    parted = true;
                }
                keep
            });
            if parted && c.surfaces().next().is_none() {
                win::visible(c.show, false);
            }
        }
        // The painter of the glass keeps what it was last told: the outline of what is gone would show through the panel below.
        if self.leaving.len() + self.parting.iter().len() < glasses || parted {
            self.pour(st);
        }
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale, None);
        }
        soon(self.thumbs_at);
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if !self.side.gone() {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Desk {
    fn new(cx: &Cx, style: &GlassStyle, size: (f32, f32), (show, input): (isize, isize), what: &What, r: Rect) -> Result<Desk> {
        let made = (|| {
            let c = &cx.gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(vitral_platform::util::hwnd(show), false)? };
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let surface = Surface::new(cx, style, size, what, r, (0.5, 0.5))?;
            root.Children()?.InsertAtTop(&surface.glass.root)?;
            Ok((target, surface))
        })();
        let (target, surface) = made.inspect_err(|_: &Error| {
            win::destroy(input);
            win::destroy(show);
        })?;
        // The glass looks at what is behind it, not at itself.
        vitral_compose::liquid::leave_out(show);
        Ok(Desk { show, input, _target: target, surface, region: Rect::default(), carried: false, lifted: false, covered: false, owed: 0 })
    }
    /// Take clicks where the glass is.
    fn cut(&mut self, k: f32) {
        let s = &self.surface;
        let (r, round) = if matches!(s.what, What::Nook(_)) { (views::nook::reach(s.rect), 0.0) } else { (s.rect, views::radius(&s.what, s.rect) * k) };
        let r = px(r, k);
        if std::mem::replace(&mut self.region, r) != r {
            win::region(self.input, &[(r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, round as i32)]);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.desk = None;
        self.nook = None;
        self.caps = None;
        self.own.iter().for_each(|d| crate::uia::forget(d.input));
        self.own = None;
        self.parting = None;
        self.thumbs.clear();
        self.strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Frames of a file coming out of its icon and going back, from a window beside all screens.
    /// `PEEK`: the file, `ICON`: its icon as `x,y,side`, `OUT`: a folder for the frames, `VITRAL_EXE`: the program.
    #[test]
    #[ignore = "needs a desktop"]
    fn out_of_the_icon() {
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
        use windows::Win32::System::WinRT::*;
        let var = |n: &str| std::env::var(n).unwrap();
        vitral_platform::viewer::PROGRAM.get_or_init(|| var("VITRAL_EXE").into());
        let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap() };
        win::register().unwrap();
        let gfx = Gfx::new().unwrap();
        let mut st = State::new(Default::default(), vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: true, accent: None });
        let (w, h) = (1600, 900);
        let m = Monitor { id: 1, name: String::new(), x: 30000, y: 0, w, h, scale: 1.0, primary: false };
        let motion = Motion::default();
        let mut o = Overlay::new(&gfx, &st, &m).unwrap();
        o.restyle(&st, motion, true, None).unwrap();
        o.refresh(&st, motion, &Shown::default(), u32::MAX).unwrap();
        let shot = |name: String| unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let b = CreateCompatibleBitmap(screen, w, h);
            let was = SelectObject(dc, b.into());
            // PW_RENDERFULLCONTENT
            assert!(PrintWindow(vitral_platform::util::hwnd(o_show()), dc, PRINT_WINDOW_FLAGS(2)).as_bool());
            SelectObject(dc, was);
            let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = vec![0u8; (w * h * 4) as usize];
            GetDIBits(screen, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
            let _ = (DeleteDC(dc), DeleteObject(b.into()), ReleaseDC(None, screen));
            std::fs::write(format!("{}/{name}.bgra", var("OUT")), px).unwrap();
        };
        SHOW.set(o.show);
        fn o_show() -> isize {
            SHOW.get()
        }
        let mut f = vitral_platform::peek::file(&var("PEEK"), (1200, 720));
        let icon: Vec<f32> = var("ICON").split(',').map(|n| n.parse().unwrap()).collect();
        st.peek_at = Some(rect(30000.0 + icon[0], icon[1], icon[2], icon[2]));
        f.at = None;
        let mut p = Peek::new(f, 1.0, gfx.shared.clone());
        if let Some(f) = &p.film {
            f.mute(true);
            f.play(true);
            let since = Instant::now();
            while p.surface.is_none() && since.elapsed() < Duration::from_secs(5) {
                p.surface = f.surface(&gfx.compositor).map(|s| s.unwrap());
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("film on screen after {:?}, {:?}", since.elapsed(), f.size());
        }
        st.peek = Some(p);
        let open = Shown { panel: Some(Panel { what: What::Peek, monitor: 1, from: Rect::default() }), ..Default::default() };
        let run = |o: &mut Overlay, st: &State, name: &str, ms: u64| {
            let since = Instant::now();
            while since.elapsed() < Duration::from_millis(ms) {
                // As in `main_loop`: only this sends what was changed.
                unsafe {
                    use windows::Win32::UI::WindowsAndMessaging::*;
                    SetTimer(None, 0, 8, None);
                    let mut m = MSG::default();
                    let _ = GetMessageW(&mut m, None, 0, 0);
                    DispatchMessageW(&m);
                }
                o.tick(st, Instant::now());
                shot(format!("{name}-{:04}", since.elapsed().as_millis()));
            }
        };
        let t = Instant::now();
        o.refresh(&st, motion, &open, u32::MAX).unwrap();
        println!("painted in {:?}", t.elapsed());
        run(&mut o, &st, "a", 800);
        if let Ok(next) = std::env::var("NEXT") {
            st.peek = Some(Peek::new(vitral_platform::peek::file(&next, (1200, 720)), 1.0, gfx.shared.clone()));
            o.refresh(&st, motion, &open, u32::MAX).unwrap();
            run(&mut o, &st, "c", 500);
        }
        st.peek = None;
        o.refresh(&st, motion, &Shown::default(), u32::MAX).unwrap();
        run(&mut o, &st, "b", 400);
        assert!(o.leaving.is_empty() && o.sheet.is_none());
    }
    thread_local!(static SHOW: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
        // The dock is away, the clock at the top stays, and the music beside the apps comes out for its news.
        let s = Sides { top: Side::Here, low: Side::Pill, lows: 1 << Island::Apps as u32 | 1 << Island::Pill as u32 };
        assert!(s.shows(Island::Clock) && s.shows(Island::Pill) && !s.shows(Island::Apps) && s.here() && !s.gone());
    }
}

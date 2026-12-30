//! The other Alt+Tab: the screen breaks into panes of stained glass, one for every open window. It is a process of its
//! own, so that the graphics card's memory goes with it. The shell keeps the keyboard and decides; it says over a pipe
//! what there is, and hears what the mouse did.
use crate::jobs::{Link, Msg};
use crate::win::{self, Button, Ev};
use smooth_compose::stained::{self as glass, Label, Scene, Stage};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::color::{self, Color};
use smooth_core::config::{Config, Lang};
use smooth_core::stained::{cell, Cell, Stained, MOST};
use smooth_core::{rect, Rect};
use smooth_platform::image::Pixels;
use smooth_platform::util::{self, hwnd, thread, Monitor};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentThreadId, CREATE_NO_WINDOW};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

/// The option this program is started with to be that process.
pub const FLAG: &str = "--stained";
/// Ready for the next time for so long.
const LINGER: Duration = Duration::from_secs(60);

/// What the mouse did there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Take(isize),
    Close(isize),
    /// The process is no more; `true` when all was well.
    Gone(bool),
}
/// The shell's end of it.
pub struct Glass {
    to: ChildStdin,
    pub number: u32,
    pub shown: bool,
    said: String,
}
impl Glass {
    pub fn start(link: &Link, monitor: isize, number: u32) -> Option<Glass> {
        let exe = std::env::current_exe().ok()?;
        let mut child = Command::new(exe).args([FLAG, &monitor.to_string()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
        let (to, from) = (child.stdin.take()?, child.stdout.take()?);
        // What is clicked there brings a window forward, and only who has that right can pass it on.
        let link = Mutex::new(link.clone());
        thread("stained", move || {
            let say = |a| link.lock().unwrap().send(Msg::Glass(number, a));
            for l in BufReader::new(from).lines().map_while(|l| l.ok()) {
                if let Some((what, h)) = l.split_once('\t').and_then(|(w, h)| Some((w, h.parse().ok()?))) {
                    say(if what == "close" { Answer::Close(h) } else { Answer::Take(h) });
                }
            }
            say(Answer::Gone(child.wait().is_ok_and(|s| s.success())));
        });
        Some(Glass { to, number, shown: false, said: String::new() })
    }
    /// `false` when nobody listens any more.
    pub fn say(&mut self, line: String) -> bool {
        if self.said == line {
            return true;
        }
        let ok = writeln!(self.to, "{line}").and_then(|_| self.to.flush()).is_ok();
        self.said = line;
        ok
    }
}

/// All there is to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub monitor: isize,
    pub chosen: usize,
    /// The number of the first one; only the first nine have keys.
    pub first: usize,
    pub words: String,
    pub wins: Vec<Shown>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub key: isize,
    pub icon: String,
    pub name: String,
}
/// Titles are other people's text: nothing in them may look like the end of a part.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect()
}
impl Told {
    pub fn line(&self) -> String {
        let mut s = format!("show\t{}\t{}\t{}\t{}", self.monitor, self.chosen, self.first, clean(&self.words));
        for w in &self.wins {
            s += &format!("\t{}\t{}\t{}", w.key, clean(&w.icon), clean(&w.name));
        }
        s
    }
    fn read(line: &str) -> Option<Told> {
        let mut p = line.split('\t').skip(1);
        let mut t = Told { monitor: p.next()?.parse().ok()?, chosen: p.next()?.parse().ok()?, first: p.next()?.parse().ok()?, words: p.next()?.into(), wins: vec![] };
        while let (Some(k), Some(i), Some(n)) = (p.next(), p.next(), p.next()) {
            t.wins.push(Shown { key: k.parse().ok()?, icon: i.into(), name: n.into() });
        }
        Some(t)
    }
}

enum In {
    Line(String),
    Icon(String, Option<Pixels>),
    End,
}
/// The icon of an app, and the colour of its glass.
struct Face {
    icon: Option<Rc<Bitmap>>,
    jewel: Color,
}
fn jewel(p: Option<&Pixels>, name: &str) -> Color {
    let own = p.and_then(|p| color::accent(&p.bgra.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0], c[3]]).collect::<Vec<_>>())).map(|c| c.hsl()).filter(|c| c.1 > 0.2);
    let hue = own.map_or_else(|| name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as f32 * 137.5 % 360.0, |c| c.0);
    Color::from_hsl(hue, own.map_or(0.6, |c| c.1.clamp(0.65, 0.9)), 0.52)
}

/// A piece of the desktop as it looks now.
fn grab(m: &Monitor) -> Option<Pixels> {
    unsafe {
        let from = GetDC(None);
        let to = CreateCompatibleDC(Some(from));
        let b = CreateCompatibleBitmap(from, m.w, m.h);
        let was = SelectObject(to, b.into());
        let ok = BitBlt(to, 0, 0, m.w, m.h, Some(from), m.x, m.y, SRCCOPY).is_ok();
        SelectObject(to, was);
        let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: m.w, biHeight: -m.h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bgra = vec![0u8; (m.w * m.h * 4) as usize];
        let rows = GetDIBits(from, b, 0, m.h as u32, Some(bgra.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
        let _ = (DeleteDC(to), DeleteObject(b.into()), ReleaseDC(None, from));
        (ok && rows == m.h).then_some(Pixels { w: m.w as u32, h: m.h as u32, bgra })
    }
}

/// Where a window will be when the show is over, if it nearly fills the screen: then its picture ends right on it.
fn landing(key: isize, m: &Monitor) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe {
        if IsIconic(hwnd(key)).as_bool() {
            return None;
        }
        DwmGetWindowAttribute(hwnd(key), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?;
    }
    let (l, t, rr, b) = (r.left.max(m.x), r.top.max(m.y), r.right.min(m.x + m.w), r.bottom.min(m.y + m.h));
    let seen = (rr - l).max(0) as f32 * (b - t).max(0) as f32;
    if seen < 0.85 * (m.w * m.h) as f32 {
        return None;
    }
    let u = m.h as f32;
    Some(rect((r.left - m.x) as f32 / u - m.w as f32 / u / 2.0, (r.top - m.y) as f32 / u - 0.5, (r.right - r.left) as f32 / u, (r.bottom - r.top) as f32 / u))
}
/// A window of this shape over the whole cell.
fn cover(c: &Cell, (w, h): (f32, f32)) -> Rect {
    let (cw, ch) = (c.right - c.left, c.bottom - c.top);
    let k = (cw / w).max(ch / h).max(1e-6);
    rect((c.left + c.right - w * k) / 2.0, (c.top + c.bottom - h * k) / 2.0, w * k, h * k)
}

/// Everything about the picture that is not in the panes themselves.
struct Look<'a> {
    s: &'a Stained,
    m: &'a Monitor,
    told: &'a Told,
    faces: &'a HashMap<String, Face>,
    looks: &'a HashMap<isize, (Shown, Color, f32, f32)>,
    /// The button to close a window that the pointer is on.
    on_close: Option<isize>,
    near: Option<isize>,
    /// Where the picture of a window is and how large the window is, and where the large one is.
    slot: &'a dyn Fn(isize) -> Option<(Rect, (f32, f32))>,
    large: Option<Rect>,
    land: Option<Rect>,
}
/// How much larger a window is than what would fit into its pane.
const CORNERS: f32 = 1.45;
fn scene<'a>(l: &'a Look) -> Scene<'a> {
    let (s, m) = (l.s, l.m);
    let (wide, k) = (m.w as f32 / m.h as f32, m.h as f32 / m.scale);
    let seeds = s.seeds();
    let (mut sun, mut warm, mut all) = ((0.0, 0.0), Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 0.0);
    let (mut panes, mut labels) = (vec![], vec![]);
    for (i, p) in s.panes.iter().enumerate() {
        let c = cell(&seeds, i, wide);
        let Some((what, jewel, seen, sharp)) = l.looks.get(&p.key) else { continue };
        sun = (sun.0 + c.cx * p.lit, sun.1 + c.cy * p.lit);
        warm = Color { r: warm.r + jewel.r * p.lit, g: warm.g + jewel.g * p.lit, b: warm.b + jewel.b * p.lit, a: 1.0 };
        all += p.lit;
        let at = (l.slot)(p.key);
        let size = at.map_or((m.w as f32, m.h as f32), |a| a.1);
        let mut pic = cover(&c, size);
        // All of a window is to be seen, not a piece of it from close by. Only its corners go under the lead.
        let less = (smooth_core::stained::inside(&seeds, i, wide, &c, size.0 / size.1).1 * CORNERS / pic.h).min(1.0);
        pic = rect(c.cx - pic.w * less / 2.0, c.cy - pic.h * less / 2.0, pic.w * less, pic.h * less);
        let chosen = p.key == s.chosen;
        if let (true, true, Some(to)) = (s.going(), chosen, l.land) {
            let t = s.grown();
            let mix = |a: f32, b: f32| a + (b - a) * t;
            pic = rect(mix(pic.x, to.x), mix(pic.y, to.y), mix(pic.w, to.w), mix(pic.h, to.h));
        }
        panes.push(glass::Pane {
            seed: [seeds[i].x, seeds[i].y, seeds[i].w],
            over: p.over(),
            cell: rect(c.left, c.top, c.right - c.left, c.bottom - c.top),
            jewel: *jewel,
            lit: p.lit,
            near: p.near,
            pic,
            slot: at.map(|a| a.0).unwrap_or_default(),
            seen: *seen,
            sharp: if chosen && l.large.is_some() { *sharp } else { 0.0 },
            number: (p.key as u32).wrapping_mul(2_654_435_769) as f32 / u32::MAX as f32,
        });
        let there = ((p.over() - 0.8) * 5.0).clamp(0.0, 1.0) * if s.going() { 0.0f32.max(1.0 - s.grown() * 6.0) } else { 1.0 } * ((c.area - 0.012) / 0.02).clamp(0.0, 1.0);
        let y = (c.bottom - 0.05).min(c.cy + (c.bottom - c.cy) * 0.7);
        let number = l.told.wins.iter().position(|w| w.key == p.key).map(|n| n + l.told.first + 1);
        labels.push(Label {
            key: p.key,
            at: ((c.cx + wide / 2.0) * k, (y + 0.5) * k),
            name: &what.name,
            digit: number.filter(|n| *n < 10),
            icon: l.faces.get(&what.icon).and_then(|f| f.icon.as_deref()),
            there,
            chosen,
            close: (chosen || l.near == Some(p.key)).then_some(l.on_close == Some(p.key)),
            room: (c.right - c.left) * k * if chosen { 0.82 } else { 0.55 },
            bare: *seen < 0.5 && at.is_none(),
        });
    }
    let all = all.max(0.001);
    Scene {
        panes,
        there: s.lead(),
        age: s.age,
        sun: (sun.0 / all, sun.1 / all),
        warm: Color { r: warm.r / all, g: warm.g / all, b: warm.b / all, a: 1.0 },
        large: l.large.unwrap_or_default(),
        labels,
        words: if s.going() { "" } else { &l.told.words },
    }
}

fn pump(wait: Option<Duration>) {
    unsafe {
        if let Some(t) = wait {
            MsgWaitForMultipleObjectsEx(None, t.as_millis() as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// The windows on one screen, and what is drawn there.
struct Place {
    m: Monitor,
    show: isize,
    input: isize,
    /// The pictures of the windows need one of ours that is on the screen: a dot nobody can see.
    dot: isize,
    stage: Stage,
    _target: DesktopWindowTarget,
}
impl Place {
    fn new(gfx: &Rc<Gfx>, m: &Monitor) -> Result<Place> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h, true)?;
        let stage = Stage::new(gfx, m.id, (m.w as u32, m.h as u32), m.scale)?;
        unsafe {
            let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(show), false)?;
            target.SetRoot(stage.visual())?;
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST;
            let dot = CreateWindowExW(ex, win::CLASS, w!(""), WS_POPUP, m.x, m.y, 1, 1, None, None, None, None)?;
            let _ = SetLayeredWindowAttributes(dot, COLORREF(0), 1, LWA_ALPHA);
            win::region(input, &[(0, 0, m.w, m.h, 0)]);
            Ok(Place { m: m.clone(), show, input, dot: util::id(dot), stage, _target: target })
        }
    }
    fn hide(&mut self) {
        for h in [self.show, self.input, self.dot] {
            win::visible(h, false);
        }
        self.stage.close();
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        self.hide();
        for h in [self.show, self.input, self.dot] {
            win::destroy(h);
        }
    }
}

/// One time it is open.
struct Open {
    s: Stained,
    told: Told,
    looks: HashMap<isize, (Shown, Color, f32, f32)>,
    /// Where the pointer was; it counts once it has moved.
    from: Option<(i32, i32)>,
    at: (i32, i32),
    buttons: Vec<(isize, Rect)>,
    pressed: Option<(isize, bool)>,
    changed: Instant,
}
impl Open {
    fn near(&self, m: &Monitor) -> Option<isize> {
        if self.from.is_some() || self.s.going() {
            return None;
        }
        let u = m.h as f32;
        self.s.at((self.at.0 as f32 - m.w as f32 / 2.0) / u, self.at.1 as f32 / u - 0.5)
    }
    fn on_close(&self) -> Option<isize> {
        self.buttons.iter().find(|b| b.1.contains(self.at.0 as f32, self.at.1 as f32)).map(|b| b.0)
    }
    fn tell(&mut self, t: Told, faces: &HashMap<String, Face>) {
        let keys: Vec<isize> = t.wins.iter().map(|w| w.key).collect();
        for w in &t.wins {
            let col = faces.get(&w.icon).map_or_else(|| jewel(None, &w.icon), |f| f.jewel);
            self.looks.entry(w.key).or_insert_with(|| (w.clone(), col, 0.0, 0.0)).0 = w.clone();
        }
        self.s.show(&keys, t.chosen);
        self.told = t;
        self.changed = Instant::now();
    }
}

fn answer(what: &str, key: isize) {
    let mut o = std::io::stdout();
    let _ = writeln!(o, "{what}\t{key}").and_then(|_| o.flush());
}

/// The screen it will most likely be on.
pub fn run(args: &[String]) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    let (tx, rx) = channel::<In>();
    let me = unsafe { GetCurrentThreadId() };
    let post = move |tx: &Sender<In>, i: In| {
        let _ = tx.send(i);
        unsafe {
            let _ = PostThreadMessageW(me, WM_NULL, WPARAM(0), LPARAM(0));
        }
    };
    let to = tx.clone();
    thread("orders", move || {
        for l in std::io::stdin().lock().lines().map_while(|l| l.ok()) {
            post(&to, In::Line(l));
        }
        post(&to, In::End);
    });
    // Windows takes some 35 ms for one icon of a store app.
    let (ask, asked) = channel::<String>();
    let asked = Arc::new(Mutex::new(asked));
    for _ in 0..3 {
        let (asked, to) = (asked.clone(), tx.clone());
        thread("icons", move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            loop {
                let Ok(k) = asked.lock().unwrap().recv() else { break };
                let p = crate::icons::load(&k);
                post(&to, In::Icon(k, p));
            }
        });
    }
    let cfg = Config::load(&crate::app::file("config.toml"));
    match cfg.general.language {
        Lang::Es => smooth_core::i18n::set_spanish(true),
        Lang::En => smooth_core::i18n::set_spanish(false),
        Lang::Fr => smooth_core::i18n::set_french(),
        _ => {}
    }
    win::register()?;
    let gfx = Gfx::new()?;
    gfx.shared.set_family(&cfg.look.font);
    let screen = |id: Option<isize>| {
        let all = util::monitors();
        all.iter().find(|m| Some(m.id) == id).or(all.iter().find(|m| m.primary)).or(all.first()).cloned().ok_or(Error::from(E_FAIL))
    };
    let mut place = Place::new(&gfx, &screen(args.first().and_then(|a| a.parse().ok()))?)?;
    serve(&gfx, &mut place, &rx, &ask, &screen)
}

fn serve(gfx: &Rc<Gfx>, place: &mut Place, rx: &Receiver<In>, ask: &Sender<String>, screen: &dyn Fn(Option<isize>) -> Result<Monitor>) -> Result<()> {
    let mut faces: HashMap<String, Face> = HashMap::new();
    let mut open: Option<Open> = None;
    let (mut last, mut drawn, mut raised, mut rest) = (Instant::now(), Instant::now(), Instant::now(), Instant::now());
    loop {
        pump(match &open {
            None => Some(LINGER.saturating_sub(rest.elapsed()).max(Duration::from_millis(1))),
            Some(_) => None,
        });
        for i in rx.try_iter() {
            match i {
                In::End => return Ok(()),
                In::Icon(k, p) => {
                    let jewel = jewel(p.as_ref(), &k);
                    faces.insert(k, Face { icon: p.map(|p| Bitmap::new(p.w, p.h, p.bgra)), jewel });
                }
                In::Line(l) if l.starts_with("show") => {
                    let Some(t) = Told::read(&l) else { continue };
                    for w in &t.wins {
                        if !faces.contains_key(&w.icon) {
                            faces.insert(w.icon.clone(), Face { icon: None, jewel: jewel(None, &w.icon) });
                            let _ = ask.send(w.icon.clone());
                        }
                    }
                    if open.as_ref().is_some_and(|o| o.s.going()) {
                        // Again, before the last time was over. The picture of the screen is to be without it.
                        place.hide();
                        open = None;
                        unsafe {
                            let _ = DwmFlush();
                        }
                    }
                    if open.is_none() {
                        if place.m.id != t.monitor {
                            *place = Place::new(gfx, &screen(Some(t.monitor))?)?;
                        }
                        let m = &place.m;
                        let p = grab(m).ok_or(E_FAIL)?;
                        // Before the pictures of the windows, which need it.
                        win::visible(place.dot, true);
                        win::raise(place.dot);
                        place.stage.open((p.w, p.h), &p.bgra, place.dot)?;
                        place.stage.visual().SetOpacity(1.0)?;
                        let c = util::cursor();
                        let at = (c.0 - m.x, c.1 - m.y);
                        open = Some(Open { s: Stained::new(m.w as f32 / m.h as f32), told: Told::default(), looks: HashMap::new(), from: Some(at), at, buttons: vec![], pressed: None, changed: Instant::now() });
                        last = Instant::now();
                    }
                    let o = open.as_mut().unwrap();
                    let fresh = o.s.panes.is_empty();
                    o.tell(t, &faces);
                    if let Some(l) = &mut place.stage.live {
                        l.want(&o.told.wins.iter().map(|w| w.key).collect::<Vec<_>>(), o.s.chosen);
                    }
                    if fresh {
                        draw(place, o, &faces)?;
                        for h in [place.show, place.input] {
                            win::visible(h, true);
                            win::raise(h);
                        }
                        win::cursor(IDC_HAND);
                    }
                }
                In::Line(l) => {
                    let Some(o) = &mut open else { continue };
                    // Whatever is behind it can be used at once.
                    win::visible(place.input, false);
                    let key = l.strip_prefix("take\t").and_then(|h| h.parse().ok());
                    // Nothing was chosen: back to the one in front.
                    let front = o.told.wins.first().filter(|_| o.told.first == 0).map(|w| w.key);
                    if let Some(k) = key.or(front) {
                        o.s.take(k);
                    } else {
                        o.s.take(o.s.chosen);
                    }
                }
            }
        }
        while let Some(e) = win::next() {
            if e == Ev::Display {
                // Another size, or one screen less: begin anew the next time.
                return Ok(());
            }
            if let Some(o) = &mut open {
                mouse(o, &place.m, e);
            }
        }
        let Some(o) = &mut open else {
            if rest.elapsed() >= LINGER {
                return Ok(());
            }
            continue;
        };
        let now = Instant::now();
        let time = (now - last).as_secs_f32().min(0.05);
        last = now;
        let near = o.near(&place.m);
        o.s.step(time, near);
        let new = place.stage.catch();
        for (key, (what, col, seen, sharp)) in &mut o.looks {
            let l = place.stage.live.as_ref();
            let soft = |v: &mut f32, on: bool, long: f32| *v = if on { (*v + time / long).min(1.0) } else { 0.0 };
            soft(seen, l.is_some_and(|l| l.slot(*key).is_some()), 0.06);
            soft(sharp, l.is_some_and(|l| l.large(*key).is_some()), 0.12);
            if let Some(f) = faces.get(&what.icon) {
                *col = col.mix(f.jewel, 1.0 - (-9.0 * time).exp());
            }
        }
        if o.s.over() {
            place.hide();
            open = None;
            rest = Instant::now();
            continue;
        }
        // At rest only the windows themselves move, and a little light.
        if !new && o.changed.elapsed() > Duration::from_millis(1800) && drawn.elapsed() < Duration::from_millis(30) {
            pump(Some(Duration::from_millis(4)));
            continue;
        }
        if o.s.going() {
            place.stage.visual().SetOpacity(o.s.there())?;
        }
        draw(place, o, &faces)?;
        drawn = Instant::now();
        // The bar puts itself on top now and then.
        if raised.elapsed() > Duration::from_millis(250) {
            raised = now;
            win::raise(place.show);
            win::raise(place.input);
        }
    }
}
fn draw(place: &Place, o: &mut Open, faces: &HashMap<String, Face>) -> Result<()> {
    let live = place.stage.live.as_ref();
    let slot = |k: isize| live.and_then(|l| l.slot(k));
    let l = Look {
        s: &o.s,
        m: &place.m,
        told: &o.told,
        faces,
        looks: &o.looks,
        on_close: o.on_close(),
        near: o.near(&place.m),
        slot: &slot,
        large: live.and_then(|l| l.large(o.s.chosen)),
        land: if o.s.going() { landing(o.s.chosen, &place.m) } else { None },
    };
    let b = place.stage.draw(&scene(&l))?;
    o.buttons = b;
    Ok(())
}
fn mouse(o: &mut Open, m: &Monitor, e: Ev) {
    match e {
        Ev::Move(_, x, y) => {
            o.at = (x, y);
            if o.from.is_some_and(|f| (f.0 - x).abs().max((f.1 - y).abs()) > 4) {
                o.from = None;
            }
            o.changed = Instant::now();
        }
        Ev::Press(_, b, x, y) if !o.s.going() => {
            (o.at, o.from) = ((x, y), None);
            o.pressed = match b {
                Button::Left => o.on_close().map(|k| (k, true)).or_else(|| o.near(m).map(|k| (k, false))),
                Button::Middle => o.near(m).map(|k| (k, true)),
                Button::Right => None,
            };
        }
        Ev::Release(_, b, x, y) => {
            o.at = (x, y);
            let Some((key, close)) = o.pressed.take() else { return };
            let still = if close && b == Button::Left { o.on_close() } else { o.near(m) };
            if still == Some(key) {
                answer(if close { "close" } else { "take" }, key);
            }
        }
        _ => {}
    }
}

/// `out.png [n=7] [t=1.5] [take] [size=1920x1080] [scale=1]`: a moment of it with pictures that came with the program.
pub fn sample(args: &[String]) -> Result<()> {
    let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
    let num = |f: &str, d: f32| val(f).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h) = val("size").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1920u32, 1080u32));
    let n = (num("n", 7.0) as usize).clamp(1, MOST);
    let gfx = Gfx::new()?;
    let m = Monitor { id: 0, name: String::new(), x: 0, y: 0, w: w as i32, h: h as i32, scale: num("scale", 1.0), primary: true };
    let names = ["cover", "ai", "clips-en", "files-en", "home-en", "peek-en", "quick-en", "start-en", "tasks-en", "github"];
    // `pics=a.png,b.png`: others instead, by their file names.
    let own: Vec<String> = val("pics").map_or(vec![], |v| v.split(',').map(str::to_string).collect());
    let stems: Vec<String> = own.iter().map(|f| smooth_platform::util::file_stem(f)).collect();
    let names: Vec<&str> = if own.is_empty() { names.to_vec() } else { stems.iter().map(|s| s.as_str()).collect() };
    let n = n.min(names.len());
    let load = |i: usize| if let Some(f) = own.get(i) { smooth_platform::image::load(f, 1400).ok() } else { crate::icons::load(&format!("{}{}", crate::icons::SHOW, names[i])) };
    let pics: Vec<Pixels> = (0..names.len()).filter_map(load).collect();
    // Side by side, as the live ones are.
    let (cw, ch) = (1400u32, 1000u32);
    let mut all = vec![30u8; (cw * 4 * ch * 3 * 4) as usize];
    let mut slots = vec![];
    for (i, p) in pics.iter().enumerate() {
        let (x, y) = (i as u32 % 4 * cw, i as u32 / 4 * ch);
        for row in 0..p.h.min(ch) {
            let (a, b) = (((y + row) * cw * 4 + x) as usize * 4, (row * p.w) as usize * 4);
            let long = p.w.min(cw) as usize * 4;
            all[a..a + long].copy_from_slice(&p.bgra[b..b + long]);
        }
        let (pw, ph) = (p.w.min(cw) as f32, p.h.min(ch) as f32);
        slots.push((rect(x as f32 / (cw * 4) as f32, y as f32 / (ch * 3) as f32, pw / (cw * 4) as f32, ph / (ch * 3) as f32), (pw, ph)));
    }
    let told = Told { monitor: 0, chosen: 1 % n, first: 0, words: val("words").unwrap_or("").into(), wins: (0..n).map(|i| Shown { key: i as isize + 1, icon: names[i].into(), name: names[i].into() }).collect() };
    let faces = names.iter().zip(&pics).map(|(n, p)| (n.to_string(), Face { icon: Some(Bitmap::new(p.w, p.h, p.bgra.clone())), jewel: jewel(Some(p), n) })).collect();
    let mut o = Open { s: Stained::new(w as f32 / h as f32), told: Told::default(), looks: HashMap::new(), from: Some((0, 0)), at: (0, 0), buttons: vec![], pressed: None, changed: Instant::now() };
    o.tell(told, &faces);
    o.looks.values_mut().for_each(|l| l.2 = 1.0);
    o.s.step(num("t", 1.8), None);
    if let Some(t) = val("take").and_then(|t| t.parse().ok()) {
        o.s.take(o.s.chosen);
        o.s.step(t, None);
    }
    let slot = |k: isize| slots.get(k as usize - 1).copied();
    let l = Look { s: &o.s, m: &m, told: &o.told, faces: &faces, looks: &o.looks, on_close: None, near: None, slot: &slot, large: None, land: None };
    let front = pics[0].shrink(w, h);
    let px = glass::offscreen(&gfx, (w, h), m.scale, &front.bgra, (cw * 4, ch * 3, &all), &scene(&l))?;
    smooth_platform::image::save_png(std::path::Path::new(args.first().map_or("out.png", |a| a.as_str())), &Pixels { w, h, bgra: px })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_said_is_what_is_heard() {
        let t = Told { monitor: -7, chosen: 1, first: 10, words: "ó b".into(), wins: vec![Shown { key: 5, icon: "C:\\a.exe".into(), name: "one\ttwo\nthree".into() }, Shown { key: 6, icon: String::new(), name: String::new() }] };
        let mut r = Told::read(&t.line()).unwrap();
        assert!(!t.line().contains('\n'));
        assert_eq!(r.wins[0].name, "one two three");
        r.wins[0].name = t.wins[0].name.clone();
        assert_eq!(r, t);
        assert_eq!(Told::read("show\tx"), None);
    }
    #[test]
    fn a_window_covers_its_pane() {
        let c = Cell { area: 0.2, cx: 0.1, cy: 0.0, left: -0.2, top: -0.3, right: 0.4, bottom: 0.3 };
        for size in [(1920.0, 1080.0), (400.0, 900.0)] {
            let r = cover(&c, size);
            assert!(r.x <= c.left + 1e-5 && r.y <= c.top + 1e-5 && r.right() >= c.right - 1e-5 && r.bottom() >= c.bottom - 1e-5);
            assert!((r.w / r.h - size.0 / size.1).abs() < 0.001);
        }
    }
}

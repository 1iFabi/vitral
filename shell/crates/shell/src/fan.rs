//! Choosing a wallpaper: a fan of panes over the whole screen, every one of them a window onto a picture as it would
//! lie on the desktop. It is a process of its own, so that the pictures and the graphics card's memory go with it.
use vitral_compose::fan::{Loader, Pane, Pic, Scene, Side, Sight, Sign, Stage};
use vitral_compose::Gfx;
use vitral_core::color::{self, Color};
use vitral_core::config::{Config, Lang};
use vitral_core::fan::{Fan, Phase, HUB};
use vitral_core::i18n::tr;
use vitral_core::walls::{self, Live, Wall};
use vitral_platform::image::{self, Pixels};
use vitral_platform::util::{self, thread, Monitor};
use vitral_platform::{scene, wallpaper, web};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent, WaitForSingleObject};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::win::{self, Button, Ev};

/// The option this program is started with to be that process.
pub const FLAG: &str = "--walls";

/// Tell Vitral that the wallpaper is another one, to take its colours from. `look`: from what is to be seen, not from
/// what Windows was given.
pub fn tell(look: bool) {
    win::call(if look { win::Call::Look } else { win::Call::Wall });
}

/// The panes come out of the edge nearest to this point of the desktop, in pixels.
pub fn launch((x, y): (i32, i32)) {
    thread("walls", move || {
        let exe = std::env::current_exe().unwrap_or_default();
        util::run(&exe.to_string_lossy(), &format!("{FLAG} {x} {y}"), false);
    });
}

/// As many as go round. The first is the one that is there now.
const MANY: usize = 25;
/// Of them, the ones that were chosen before.
const KEPT: usize = 6;
/// No picture is larger than this; the ones to either side of the middle are only fetched ahead up to the other.
const MOST: usize = 60 << 20;
const AHEAD: usize = 8 << 20;
/// Pictures this far from the middle are kept whole, and this far at all.
const NEAR: usize = 2;
const FAR: usize = 12;

#[derive(Clone, PartialEq)]
enum From {
    /// What the desktop shows.
    Now,
    File(String),
    Net(Box<Wall>),
    /// Of Wallpaper Engine.
    Live(Box<Live>),
    /// Not known yet.
    Later,
}
impl From {
    fn key(&self) -> String {
        match self {
            From::Now => "now".into(),
            From::File(p) => p.clone(),
            From::Net(w) => w.id.clone(),
            From::Live(l) => l.project.clone(),
            From::Later => String::new(),
        }
    }
}
struct Item {
    from: From,
    tint: Color,
    /// What Vitral will take from it.
    accent: Option<Color>,
    small: Option<Pic>,
    full: Option<Pic>,
    seen: f32,
    sharp: f32,
    /// The file as it came, to be kept if it is chosen.
    file: Option<Vec<u8>>,
    /// Width by height.
    size: (u32, u32),
    tags: Option<Vec<String>>,
    failed: bool,
}
impl Item {
    fn new(from: From, tint: Color) -> Item {
        let (size, tint) = if let From::Net(w) = &from { (w.size, w.colour) } else { ((0, 0), tint) };
        Item { from, tint, accent: None, small: None, full: None, seen: 0.0, sharp: 0.0, file: None, size, tags: None, failed: false }
    }
    fn sight(&self) -> Sight<'_> {
        Sight { small: self.small.as_ref(), full: self.full.as_ref(), sharp: soft(self.sharp), seen: soft(self.seen) }
    }
    fn name(&self) -> String {
        match &self.from {
            From::Now => String::new(),
            From::Later => tr("Looking…").into(),
            From::File(p) if walls::id_of(p).is_some() => self.about().unwrap_or_else(|| tr("You had this one before").into()),
            From::File(p) => util::file_stem(p),
            From::Live(l) => l.title.clone(),
            From::Net(w) => {
                let size = format!("{} × {}", w.size.0, w.size.1);
                self.about().map_or(size.clone(), |t| format!("{t}  ·  {size}"))
            }
        }
    }
    fn about(&self) -> Option<String> {
        let t = self.tags.as_ref()?.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
        let mut c = t.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect())
    }
}
fn soft(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}
/// The same colour, strong enough for light.
fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    Color::from_hsl(h, if s < 0.08 { s } else { s.clamp(0.5, 0.85) }, l.clamp(0.52, 0.68))
}

/// The one in the middle first, then the nearest to it on either side by turns, as they stand in a row that goes round.
fn around<T>(list: Vec<T>) -> Vec<T> {
    let mut ring = VecDeque::from(list);
    let mut left = VecDeque::new();
    let mut right = vec![];
    right.extend(ring.pop_front());
    for (i, x) in ring.into_iter().enumerate() {
        if i % 2 == 0 {
            right.push(x);
        } else {
            left.push_front(x);
        }
    }
    right.extend(left);
    right
}

// What is fetched, by a few threads.

#[derive(Clone, PartialEq, Eq, Hash)]
enum Part {
    Small,
    Full,
    Tags,
}
struct Job {
    from: From,
    part: Part,
    size: (u32, u32),
}
#[derive(Default)]
struct Orders {
    wanted: VecDeque<Job>,
    busy: HashSet<(String, Part)>,
}
type Shared = Arc<(Mutex<Orders>, Condvar)>;

enum News {
    /// The answer to the question with this number: what to show, and whether the one in the middle stays there.
    Found(u32, Vec<From>, bool),
    Small(String, Pic, [Color; 2], (u32, u32)),
    Full(String, Pic, Option<Vec<u8>>),
    Tags(String, Vec<String>),
    Failed(String, Part),
    /// The desktop has the picture, or cannot have it.
    Took(bool),
    Icons(Pixels),
}
#[derive(Clone)]
struct Post(Sender<News>, u32);
impl Post {
    fn send(&self, n: News) {
        let _ = self.0.send(n);
        unsafe {
            let _ = PostThreadMessageW(self.1, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

/// How long the longer side has to be for the picture to fill the screen; 0: as it is.
fn long((w, h): (u32, u32), m: (u32, u32)) -> u32 {
    if w == 0 || h == 0 {
        return m.0.max(m.1);
    }
    let k = (m.0 as f32 / w as f32).max(m.1 as f32 / h as f32);
    if k >= 1.0 {
        0
    } else {
        (w.max(h) as f32 * k).ceil() as u32
    }
}
fn colour(p: &Pixels) -> Color {
    let p = p.shrink(64, 36);
    let rgba = p.rgba();
    color::accent(&rgba).unwrap_or_else(|| {
        let s = p.shrink(1, 1);
        Color { r: s.bgra[2] as f32 / 255.0, g: s.bgra[1] as f32 / 255.0, b: s.bgra[0] as f32 / 255.0, a: 1.0 }
    })
}

fn fetch(j: &Job, m: &Monitor, load: &Loader) -> Result<News> {
    let (key, screen) = (j.from.key(), (m.w as u32, m.h as u32));
    let up = |p: &Pixels| load.load(p.w, p.h, &p.bgra);
    let small = |p: Pixels, size| Ok(News::Small(key.clone(), up(&p)?, [colour(&p), crate::jobs::accent(&p.shrink(320, 180))], size));
    match (&j.part, &j.from) {
        (Part::Tags, From::Net(w)) => web::get(&walls::details(&w.id)).map(|t| News::Tags(key, walls::tags(&t))),
        (Part::Tags, From::File(p)) => web::get(&walls::details(&walls::id_of(p).unwrap_or_default())).map(|t| News::Tags(key, walls::tags(&t))),
        (Part::Small, From::Net(w)) => small(image::decode(&web::fetch(&w.small, 4 << 20, |_| {})?, 0)?, w.size),
        (Part::Small, From::File(_) | From::Live(_)) => {
            let p = image::load(if let From::Live(l) = &j.from { &l.picture } else { &key }, 640)?;
            let size = (p.w, p.h);
            small(p, size)
        }
        (Part::Small, From::Now) => small(wallpaper::seen(m.x, m.y, m.w, m.h, false)?.shrink(m.w as u32 / 3, m.h as u32 / 3), screen),
        (Part::Full, From::Net(w)) => {
            let b = web::fetch(&w.full, MOST, |_| {})?;
            Ok(News::Full(key, up(&image::decode(&b, long(w.size, screen))?)?, Some(b)))
        }
        // Its size is only known as the proportion of the small one.
        (Part::Full, From::File(p)) => {
            let k = if j.size.0 == 0 { 1.0 } else { let k = (screen.0 as f32 / j.size.0 as f32).max(screen.1 as f32 / j.size.1 as f32); j.size.0.max(j.size.1) as f32 * k / screen.0.max(screen.1) as f32 };
            Ok(News::Full(key, up(&image::load(p, (screen.0.max(screen.1) as f32 * k) as u32)?)?, None))
        }
        (Part::Full, From::Live(l)) => Ok(News::Full(key, up(&scene::live(l, screen.0.max(screen.1))?)?, None)),
        (Part::Full, From::Now) => Ok(News::Full(key, up(&wallpaper::seen(m.x, m.y, m.w, m.h, true)?)?, None)),
        _ => Err(E_INVALIDARG.into()),
    }
}
fn work(s: Shared, post: Post, m: Monitor, load: Loader) {
    loop {
        let job = {
            let mut o = s.0.lock().unwrap();
            loop {
                match o.wanted.pop_front() {
                    Some(j) => {
                        o.busy.insert((j.from.key(), j.part.clone()));
                        break j;
                    }
                    None => o = s.1.wait(o).unwrap(),
                }
            }
        };
        let news = fetch(&job, &m, &load).unwrap_or_else(|e| {
            eprintln!("walls: {}: {e}", job.from.key());
            News::Failed(job.from.key(), job.part.clone())
        });
        // Told before it is no longer busy, or it would be asked for again.
        post.send(news);
        s.0.lock().unwrap().busy.remove(&(job.from.key(), job.part));
    }
}

/// What to look for.
enum Ask {
    /// Like what is on the desktop.
    Start,
    Like(From, Color),
    Words(String),
    /// The ones of Wallpaper Engine with these words, or all of them.
    Live(String),
}
fn kept() -> Vec<From> {
    let mut v: Vec<_> = std::fs::read_dir(wallpaper::folder()).into_iter().flatten().flatten().filter(|f| walls::id_of(&f.file_name().to_string_lossy()).is_some()).collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
    v.into_iter().map(|f| From::File(f.path().to_string_lossy().into_owned())).collect()
}
/// Large enough for the largest screen that stands the same way, so that what was found serves them all.
fn large(m: &Monitor) -> (u32, u32) {
    let same = util::monitors().into_iter().filter(|o| (o.h > o.w) == (m.h > m.w)).map(|o| (o.w as u32, o.h as u32));
    same.max_by_key(|s| s.0 * s.1).unwrap_or((m.w as u32, m.h as u32))
}
fn find(c: Option<Color>, words: &str, page: u32, m: &Monitor) -> Vec<Wall> {
    web::get(&walls::search(c, words, page, large(m))).ok().and_then(|t| walls::found(&t)).map_or(vec![], |f| f.0)
}
/// Some like the one with this number, or else of this colour.
fn like(id: Option<&str>, c: Color, m: &Monitor) -> Vec<Wall> {
    let words = id.and_then(|id| web::get(&walls::details(id)).ok()).map_or(vec![], |t| walls::tags(&t)).into_iter().take(2).collect::<Vec<_>>().join(" ");
    let mut v = if words.is_empty() { vec![] } else { find(Some(c), &words, 1, m) };
    if v.len() < MANY {
        // Not the same ones every time.
        let more = match find(Some(c), "", 1 + (util::now() % 4) as u32, m) {
            some if !some.is_empty() => some,
            _ => find(Some(c), "", 1, m),
        };
        for w in more {
            if !v.iter().any(|x| x.id == w.id) {
                v.push(w);
            }
        }
    }
    v.retain(|w| Some(w.id.as_str()) != id);
    v
}
/// What is on the desktop: its file, its number, its colour, and what the ones looked for in advance are to be like.
fn there(m: &Monitor) -> (Option<String>, Option<String>, Color, String) {
    let file = match wallpaper::current(m.x + m.w / 2, m.y + m.h / 2) {
        wallpaper::Picture::File(p) => Some(p),
        _ => None,
    };
    let id = file.as_deref().and_then(walls::id_of);
    let c = wallpaper::seen(m.x, m.y, m.w, m.h, false).map_or(color::rgb(0x333399), |p| colour(&p));
    let (w, h) = large(m);
    let mark = format!("{} {w}x{h}", id.as_deref().unwrap_or(walls::nearest(c)));
    (file, id, c, mark)
}
/// Some searches take them ten seconds, so the ones for the next time are looked for when this time is over.
fn ahead(m: &Monitor) {
    let (_, id, c, mark) = there(m);
    let v = like(id.as_deref(), c, m);
    if !v.is_empty() {
        let _ = std::fs::write(crate::app::file("walls.txt"), format!("{mark}\n{}", walls::write(&v)));
    }
}
fn look_for(n: u32, ask: Ask, m: &Monitor, post: &Post) {
    let net = |v: Vec<Wall>| v.into_iter().map(|w| From::Net(Box::new(w))).collect::<Vec<_>>();
    match ask {
        Ask::Words(w) => post.send(News::Found(n, net(find(None, &w, 1, m)), false)),
        Ask::Live(w) => {
            let v = wallpaper::engine_has().into_iter().filter(|l| l.is(&w)).map(|l| From::Live(Box::new(l))).collect();
            post.send(News::Found(n, v, w.is_empty()));
        }
        Ask::Like(from, c) => {
            let id = match &from {
                From::Net(w) => Some(w.id.clone()),
                From::File(p) => walls::id_of(p),
                _ => None,
            };
            post.send(News::Found(n, net(like(id.as_deref(), c, m)), true));
        }
        Ask::Start => {
            let (there, id, c, mark) = there(m);
            let ready = std::fs::read_to_string(crate::app::file("walls.txt")).ok();
            let ready = ready.as_deref().and_then(|t| t.split_once('\n')).filter(|t| t.0 == mark).and_then(|t| walls::found(t.1)).map(|f| f.0);
            let mut v = net(ready.filter(|v| !v.is_empty()).unwrap_or_else(|| like(id.as_deref(), c, m)));
            let mut own: Vec<From> = kept().into_iter().filter(|f| Some(f.key()) != there).take(KEPT).collect();
            if v.is_empty() {
                // No internet: what is on this computer.
                own.extend(wallpaper::choices(MANY).into_iter().filter(|p| Some(p) != there.as_ref()).map(From::File).filter(|f| !own.contains(f)).collect::<Vec<_>>());
            }
            // The new ones first, and the ones from before not all in one place.
            for (i, f) in own.into_iter().enumerate() {
                v.retain(|x| !matches!(x, From::Net(w) if Some(&w.id) == walls::id_of(&f.key()).as_ref()));
                v.insert((5 + i * 3).min(v.len()), f);
            }
            post.send(News::Found(n, v, true));
        }
    }
}

struct Chooser {
    m: Monitor,
    side: Side,
    items: Vec<Item>,
    fan: Fan,
    typed: String,
    /// Can Wallpaper Engine be told something? And are its own looked through instead of the internet?
    engine: bool,
    live: bool,
    /// The number of the last question, whether it is still open, and when the next is to be asked.
    asked: u32,
    looking: bool,
    ask_at: Option<Instant>,
    /// Nothing was found.
    nothing: bool,
    /// Enter was pressed, and the picture is still on its way.
    wanted: bool,
    trouble: bool,
    turned: Instant,
    /// The state the orders were given for.
    ordered: Option<(i64, u32, bool)>,
    press: Option<(f32, f32, f32, bool)>,
    /// The sign that is held down, and whether the search was pressed.
    pressed: Option<Sign>,
    writing: bool,
    wheel: i32,
    accent: Color,
    orders: Shared,
    post: Post,
    born: Instant,
    told: bool,
    been_front: bool,
}

impl Chooser {
    fn ask(&mut self, a: Ask) {
        self.asked += 1;
        (self.looking, self.nothing, self.trouble) = (true, false, false);
        let (n, m, post) = (self.asked, self.m.clone(), self.post.clone());
        thread("look for walls", move || look_for(n, a, &m, &post));
    }
    fn middle(&self) -> &Item {
        &self.items[self.fan.middle()]
    }
    fn turn(&mut self, to: i64) {
        self.fan.turn(to);
        (self.wanted, self.trouble) = (false, false);
        self.turned = Instant::now();
    }
    /// From one search to the other.
    fn switch(&mut self) {
        self.live ^= true;
        self.ask_at = Some(Instant::now());
    }
    fn choose(&mut self) {
        let m = self.middle();
        match &m.from {
            From::Now => self.fan.fold(),
            From::Later => {}
            _ if m.full.is_some() => self.fan.choose(),
            _ => {
                (self.wanted, self.trouble) = (true, false);
                self.items[self.fan.middle()].failed = false;
                self.ordered = None;
            }
        }
    }
    /// The angle and the distance of a point from the hub.
    fn polar(&self, x: i32, y: i32) -> (f32, f32) {
        let u = self.m.h as f32 / 720.0;
        self.side.polar((x as f32 / u, y as f32 / u), (self.m.w as f32 / u, 720.0), HUB)
    }
    fn input(&mut self, e: Ev, input: isize, sign: impl Fn(i32, i32) -> Option<Sign>) {
        if !self.fan.free() {
            return;
        }
        match e {
            // Not the pane behind it.
            Ev::Press(_, Button::Left, x, y) if sign(x, y).is_some() => {
                self.pressed = sign(x, y);
                win::capture(Some(input));
            }
            Ev::Release(_, Button::Left, x, y) if self.pressed.is_some() => {
                win::capture(None);
                match self.pressed.take().filter(|s| sign(x, y) == Some(*s)) {
                    Some(Sign::Search) => self.writing = true,
                    Some(Sign::Take) => self.choose(),
                    Some(Sign::Left) => self.turn(self.fan.to - 1),
                    Some(Sign::Right) => self.turn(self.fan.to + 1),
                    Some(Sign::Tab) => self.switch(),
                    _ => {}
                }
            }
            Ev::Press(_, Button::Left, x, y) => {
                self.press = Some((self.polar(x, y).0, x as f32, y as f32, false));
                win::capture(Some(input));
            }
            Ev::Press(_, Button::Right, ..) | Ev::Close(_) => self.fan.fold(),
            Ev::Move(_, x, y) => {
                let a = self.polar(x, y).0;
                if let Some((from, px, py, moved)) = &mut self.press {
                    *moved |= (x as f32 - *px).hypot(y as f32 - *py) > 9.0 * self.m.scale;
                    if *moved {
                        let by = Fan::places(*from, a);
                        *from = a;
                        self.fan.drag(self.fan.pos + by);
                        (self.wanted, self.trouble, self.turned) = (false, false, Instant::now());
                    }
                }
                win::cursor(match sign(x, y).filter(|_| self.press.is_none()) {
                    Some(Sign::Search) => IDC_IBEAM,
                    Some(Sign::Rest) => IDC_ARROW,
                    _ => IDC_HAND,
                });
            }
            Ev::Release(_, Button::Left, x, y) => {
                win::capture(None);
                self.fan.held = false;
                if let Some((.., false)) = self.press.take() {
                    if let Some(at) = self.fan.ray(self.polar(x, y).0) {
                        self.turn(at);
                        self.choose();
                    }
                }
            }
            Ev::Lost => (self.press, self.pressed, self.fan.held) = (None, None, false),
            Ev::Wheel(_, by, ..) => {
                self.wheel -= by;
                let n = self.wheel / WHEEL_DELTA as i32;
                if n != 0 {
                    self.wheel -= n * WHEEL_DELTA as i32;
                    self.turn(self.fan.to + n as i64);
                }
            }
            Ev::Key(k) => match straight(self.side, VIRTUAL_KEY(k)) {
                VK_LEFT => self.turn(self.fan.to - 1),
                VK_RIGHT => self.turn(self.fan.to + 1),
                VK_RETURN => self.choose(),
                VK_ESCAPE => self.fan.fold(),
                VK_UP => {
                    let m = self.middle();
                    if m.from != From::Later {
                        let a = Ask::Like(m.from.clone(), m.tint);
                        self.live = false;
                        self.typed.clear();
                        self.ask(a);
                    }
                }
                VK_TAB if self.engine => self.switch(),
                VK_BACK if self.typed.pop().is_some() => self.ask_at = Some(Instant::now() + Duration::from_millis(450)),
                _ => {}
            },
            Ev::Char(c) if !c.is_control() && self.typed.chars().count() < 40 && !(c == ' ' && self.typed.is_empty()) => {
                self.typed.push(c);
                self.ask_at = Some(Instant::now() + Duration::from_millis(450));
            }
            Ev::Active(h, true) if h == input => self.been_front = true,
            // Somebody went elsewhere.
            Ev::Active(h, false) if h == input && self.been_front => self.fan.fold(),
            _ => {}
        }
    }
    fn hear(&mut self, n: News) {
        let find = |v: &mut Vec<Item>, key: &str| v.iter().position(|i| i.from.key() == key);
        match n {
            News::Found(n, v, stays) if n == self.asked => {
                eprintln!("walls: {} found after {} ms", v.len(), self.born.elapsed().as_millis());
                self.looking = false;
                if v.is_empty() {
                    self.nothing = !matches!(self.middle().from, From::Later) || self.items.len() == MANY;
                    if self.items.iter().any(|i| i.from == From::Later) {
                        self.items.retain(|i| i.from != From::Later);
                        self.fan.refill(self.items.len(), 0);
                    }
                    return;
                }
                if !self.fan.free() {
                    return;
                }
                let tint = self.middle().tint;
                let mut list = vec![];
                // At the start, the one there is now is the first in the row, wherever it was turned to meanwhile.
                let fresh = self.items.iter().any(|i| i.from == From::Later);
                if stays {
                    let at = if fresh { 0 } else { self.fan.middle() };
                    list.push(self.items.swap_remove(at));
                }
                let first = list.first().map(|i| i.from.key());
                list.extend(v.into_iter().filter(|f| Some(f.key()) != first).map(|f| Item::new(f, tint)));
                if !self.live {
                    list.truncate(MANY);
                }
                let same = fresh && list.len() == MANY;
                self.items = around(list);
                if !same {
                    self.fan.refill(self.items.len(), 0);
                }
                (self.wanted, self.ordered) = (false, None);
            }
            News::Small(k, p, c, size) => {
                if let Some(i) = find(&mut self.items, &k) {
                    let i = &mut self.items[i];
                    (i.small, i.tint, i.accent, i.size) = (Some(p), c[0], Some(c[1]), size);
                }
            }
            News::Full(k, p, b) => {
                if let Some(at) = find(&mut self.items, &k) {
                    let i = &mut self.items[at];
                    (i.full, i.file) = (Some(p), b);
                    if self.wanted && at == self.fan.middle() {
                        self.wanted = false;
                        self.fan.choose();
                    }
                }
            }
            News::Tags(k, t) => {
                if let Some(i) = find(&mut self.items, &k) {
                    self.items[i].tags = Some(t);
                }
            }
            News::Failed(k, part) => {
                if let Some(at) = find(&mut self.items, &k) {
                    let i = &mut self.items[at];
                    match part {
                        Part::Tags => i.tags = Some(vec![]),
                        _ => i.failed = true,
                    }
                    if part == Part::Full && self.wanted && at == self.fan.middle() {
                        (self.wanted, self.trouble) = (false, true);
                    }
                }
            }
            _ => {}
        }
        self.ordered = None;
    }
    /// Say what is needed now, the most urgent first. What nobody has begun with is forgotten.
    fn order(&mut self) {
        let rested = self.turned.elapsed() > Duration::from_millis(220) && self.fan.t > 0.8;
        let state = Some((self.fan.to, self.asked, rested));
        if self.ordered == state {
            return;
        }
        self.ordered = state;
        let n = self.items.len();
        let mid = self.fan.middle();
        let far = |i: usize| { let d = i.abs_diff(mid); if n >= vitral_core::fan::ROUND { d.min(n - d) } else { d } };
        let mut near: Vec<usize> = (0..n).collect();
        near.sort_by_key(|i| far(*i));
        let mut o = self.orders.0.lock().unwrap();
        o.wanted.clear();
        let mut want = |i: &Item, part: Part, first: bool| {
            if !o.busy.contains(&(i.from.key(), part.clone())) {
                let j = Job { from: i.from.clone(), part, size: i.size };
                if first {
                    o.wanted.push_front(j);
                } else {
                    o.wanted.push_back(j);
                }
            }
        };
        for i in &near {
            let it = &mut self.items[*i];
            if far(*i) > NEAR + 1 && it.full.is_some() && it.small.is_some() {
                (it.full, it.file, it.sharp) = (None, None, 0.0);
            }
            if far(*i) > FAR {
                (it.small, it.seen) = (None, 0.0);
            } else if it.small.is_none() && !it.failed && it.from != From::Later {
                want(it, Part::Small, false);
            }
        }
        for i in near.iter().filter(|_| rested).take_while(|i| far(**i) <= NEAR) {
            let it = &self.items[*i];
            let heavy = matches!(&it.from, From::Net(w) if w.bytes > AHEAD);
            if it.full.is_none() && !it.failed && it.from != From::Later && (*i == mid || !heavy) {
                want(it, Part::Full, *i == mid);
            }
        }
        let it = &self.items[mid];
        let known = matches!(&it.from, From::Net(_)) || matches!(&it.from, From::File(p) if walls::id_of(p).is_some());
        if rested && it.tags.is_none() && known {
            want(it, Part::Tags, true);
        }
        drop(o);
        self.orders.1.notify_all();
    }
    /// Moves everything on. Says whether anything is moving.
    fn step(&mut self, time: f32) -> bool {
        self.fan.step(time);
        let mut moving = !self.fan.still();
        let on: Vec<usize> = self.fan.panes().iter().filter_map(|p| self.fan.item(p.at)).collect();
        for (n, i) in self.items.iter_mut().enumerate() {
            let shown = on.contains(&n);
            for (v, there, long) in [(&mut i.seen, i.small.is_some() || i.full.is_some(), 0.35), (&mut i.sharp, i.full.is_some(), 0.3)] {
                if there && *v < 1.0 {
                    *v = if shown { (*v + time / long).min(1.0) } else { 1.0 };
                    moving |= shown;
                }
            }
            // Light goes over what is still to come.
            moving |= shown && !i.failed && i.small.is_none() && i.full.is_none();
        }
        let to = vivid(self.middle().tint);
        let far = (to.r - self.accent.r).abs().max((to.g - self.accent.g).abs()).max((to.b - self.accent.b).abs());
        if far > 0.004 {
            self.accent = self.accent.mix(to, 1.0 - (-9.0 * time).exp());
            moving = true;
        }
        if let Some(t) = self.ask_at {
            if t <= Instant::now() {
                self.ask_at = None;
                let a = match self.typed.trim() {
                    w if self.live => Ask::Live(w.into()),
                    "" => Ask::Like(self.middle().from.clone(), self.middle().tint),
                    w => Ask::Words(w.into()),
                };
                self.ask(a);
            }
        }
        if self.fan.phase == Phase::Open {
            self.order();
        }
        moving
    }
    fn draw(&self, stage: &Stage) -> Result<()> {
        let typed = if self.typed.is_empty() { String::new() } else { format!("{}▏", self.typed) };
        let m = self.middle();
        let name = match () {
            _ if self.wanted => tr("Bringing it…").into(),
            _ if self.trouble => tr("It could not be downloaded").into(),
            _ if self.nothing => tr("Nothing found").into(),
            _ if self.looking && self.asked > 1 || self.ask_at.is_some() => tr("Looking…").into(),
            _ => m.name(),
        };
        let key = if self.wanted || self.trouble || matches!(m.from, From::Now | From::Later) { "" } else { "Enter ↵" };
        let panes = self.fan.panes().into_iter().filter_map(|p| {
            let i = &self.items[self.fan.item(p.at)?];
            Some(Pane { from: p.from, to: p.to, light: p.light, front: p.front, tint: i.tint, sight: i.sight() })
        });
        stage.draw(&Scene {
            panes: panes.collect(),
            flood: (self.fan.phase == Phase::Flood).then(|| m.sight()),
            lines: self.fan.lines(),
            melt: self.fan.melt(),
            accent: self.accent,
            age: self.born.elapsed().as_secs_f32(),
            there: self.fan.there(),
            petals: self.fan.petals().into_iter().map(|(i, a, l)| (vivid(self.items[i].tint), a, l)).collect(),
            words: [&typed, &name, key],
            hint: tr(if self.live { "Search in Wallpaper Engine (downloaded)" } else { "Search in Wallhaven" }),
            writing: self.writing,
            signs: [
                tr("Turn"),
                match () {
                    _ if !self.engine => "",
                    _ if self.live => tr("Switch to Wallhaven"),
                    _ => tr("Switch to Wallpaper Engine"),
                },
            ],
        })
    }
    /// The picture in the middle goes to the desktop, while it runs over the panes.
    fn take(&mut self) {
        self.told = true;
        let i = self.fan.middle();
        // Long before the picture is on the desktop, so that the bar comes back in its colour.
        if let Some(c) = self.items[i].accent {
            win::colour(c);
        }
        let (from, file) = (self.items[i].from.clone(), self.items[i].file.take());
        let (post, m) = (self.post.clone(), self.m.clone());
        thread("take wall", move || {
            match wallpaper::icons(m.x, m.y, m.w, m.h) {
                Ok(p) => post.send(News::Icons(p)),
                Err(e) => eprintln!("walls: no icons: {e}"),
            }
            let path = match from {
                From::Live(l) => return post.send(News::Took(wallpaper::play(&wallpaper::calm(&l.project), tell))),
                From::File(p) => Some(p),
                From::Net(w) => file.and_then(|b| save(&w, &b).inspect_err(|e| eprintln!("walls: {e}")).ok()),
                _ => None,
            };
            post.send(News::Took(path.is_some_and(|p| wallpaper::take(&p, tell))));
        });
    }
}
/// Into the user's own folder of wallpapers: all of it or nothing.
fn save(w: &Wall, b: &[u8]) -> std::io::Result<String> {
    let dir = wallpaper::folder();
    std::fs::create_dir_all(&dir)?;
    let (to, part) = (dir.join(w.file_name()), dir.join(format!("{}.part", w.file_name())));
    if !to.exists() {
        std::fs::write(&part, b)?;
        std::fs::rename(&part, &to)?;
        wallpaper::fetched(&to.to_string_lossy());
    }
    Ok(to.to_string_lossy().into_owned())
}

/// The arrow keys as they are with the hub above or below: from a side, up and down turn, and into the screen is up.
fn straight(side: Side, k: VIRTUAL_KEY) -> VIRTUAL_KEY {
    match (side, k) {
        (Side::Left | Side::Right, VK_UP) => VK_LEFT,
        (Side::Left | Side::Right, VK_DOWN) => VK_RIGHT,
        (Side::Left, VK_RIGHT) | (Side::Right, VK_LEFT) => VK_UP,
        (Side::Left, VK_LEFT) | (Side::Right, VK_RIGHT) => VK_DOWN,
        _ => k,
    }
}
/// The point it was opened from; without one, where the pointer is.
pub fn run(args: &[String]) -> Result<()> {
    // One is enough: the same keys that opened it close it.
    let one = unsafe { CreateEventW(None, false, false, w!("VitralWalls"))? };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return unsafe { SetEvent(one) };
    }
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    let given = |n: usize| args.get(n).and_then(|n| n.parse::<i32>().ok());
    let (x, y) = given(0).zip(given(1)).unwrap_or_else(util::cursor);
    let id = util::monitor_at(x, y);
    let all = util::monitors();
    let m = all.iter().find(|m| m.id == id).or(all.first()).cloned().ok_or(E_FAIL)?;
    let side = Side::near(((x - m.x) as f32, (y - m.y) as f32), (m.w as f32, m.h as f32));
    let cfg = Config::load(&crate::app::file("config.toml"));
    match cfg.general.language {
        Lang::Es => vitral_core::i18n::set_spanish(true),
        Lang::En => vitral_core::i18n::set_spanish(false),
        Lang::Fr => vitral_core::i18n::set_french(),
        _ => {}
    }
    let (tx, rx) = channel();
    let post = Post(tx, unsafe { GetCurrentThreadId() });
    let calm = !util::system_look().animations;
    let grey = color::rgb(0x2a2f45);
    let engine = wallpaper::engine_runs();
    let mut c = Chooser {
        engine,
        // Whoever has one of those now most likely wants another.
        live: engine && wallpaper::engine_draws(),
        side,
        items: around(std::iter::once(From::Now).chain(std::iter::repeat_n(From::Later, MANY - 1)).map(|f| Item::new(f, grey)).collect()),
        fan: Fan::new(MANY, calm),
        typed: String::new(),
        asked: 0,
        looking: false,
        ask_at: None,
        nothing: false,
        wanted: false,
        trouble: false,
        turned: Instant::now(),
        ordered: None,
        press: None,
        pressed: None,
        writing: false,
        wheel: 0,
        accent: vivid(grey),
        orders: Default::default(),
        post: post.clone(),
        born: Instant::now(),
        told: false,
        been_front: false,
        m: m.clone(),
    };
    // The answer takes longer than everything else.
    c.ask(if c.live { Ask::Live(String::new()) } else { Ask::Start });

    win::register()?;
    let gfx = Gfx::new()?;
    gfx.shared.set_family(&cfg.look.font);
    let (show, input) = win::pair(m.x, m.y, m.w, m.h, true)?;
    let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(util::hwnd(show), false)? };
    let stage = Stage::new(&gfx, m.id, (m.w as u32, m.h as u32), m.scale, side, HUB)?;
    target.SetRoot(stage.visual())?;
    for n in 0..4 {
        let (o, p, m, l) = (c.orders.clone(), post.clone(), m.clone(), stage.loader());
        thread(&format!("walls {n}"), move || work(o, p, m, l));
    }
    c.draw(&stage)?;
    win::region(input, &[(0, 0, m.w, m.h, 0)]);
    win::visible(show, true);
    win::visible(input, true);
    win::raise(show);
    win::raise(input);
    win::focus(input);
    eprintln!("walls: open after {} ms", c.born.elapsed().as_millis());

    let done = play(&mut c, &stage, &rx, one, show, input).and_then(|(chosen, took)| {
        win::visible(input, false);
        if chosen { settle(&gfx, &stage, &m, &rx, show, took) } else { Ok(()) }
    });
    win::destroy(input);
    win::destroy(show);
    drop(stage);
    // The next one may open while this one still looks.
    let _ = unsafe { CloseHandle(one) };
    ahead(&m);
    done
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
/// Until it is over. Says whether a picture was chosen, and whether the desktop has it by now.
fn play(c: &mut Chooser, stage: &Stage, rx: &Receiver<News>, one: HANDLE, show: isize, input: isize) -> Result<(bool, Option<bool>)> {
    let (mut last, mut raised, mut moving) = (Instant::now(), Instant::now(), true);
    let mut took = None;
    loop {
        pump((!moving).then_some(Duration::from_millis(100)));
        if unsafe { WaitForSingleObject(one, 0) } == WAIT_OBJECT_0 {
            c.fan.fold();
            moving = true;
        }
        while let Some(e) = win::next() {
            if e == Ev::Display {
                return Ok((false, None));
            }
            c.input(e, input, |x, y| stage.sign(x, y));
            moving = true;
        }
        for n in rx.try_iter() {
            match n {
                News::Took(ok) => took = Some(ok),
                News::Icons(p) => stage.icons(p.w, p.h, &p.bgra)?,
                n => c.hear(n),
            }
            moving = true;
        }
        let now = Instant::now();
        // After a rest, time begins anew.
        let time = if moving { (now - last).as_secs_f32().min(0.034) } else { 0.0 };
        last = now;
        let was = moving;
        moving = c.step(time);
        if was || moving {
            c.draw(stage)?;
        }
        if c.fan.phase == Phase::Flood && !c.told {
            c.take();
        }
        if c.fan.over() {
            break;
        }
        // The bar puts itself on top now and then.
        if raised.elapsed() > Duration::from_millis(250) {
            raised = now;
            win::raise(show);
            win::raise(input);
        }
    }
    Ok((c.fan.phase == Phase::Flood, took))
}
/// The picture is all there is to see. It goes under the windows as well, so that the bar and whatever is open come
/// back softly, and stays there until Windows shows the same.
fn settle(gfx: &Rc<Gfx>, stage: &Stage, m: &Monitor, rx: &Receiver<News>, show: isize, mut took: Option<bool>) -> Result<()> {
    let (below, spare) = win::pair(m.x, m.y, m.w, m.h, false)?;
    let twin = stage.twin()?;
    let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(util::hwnd(below), false)? };
    target.SetRoot(&twin)?;
    win::sink(below);
    win::visible(below, true);
    let wait = |t: Duration| {
        let until = Instant::now() + t;
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|l| l.as_millis() > 0) {
            pump(Some(left));
        }
    };
    wait(Duration::from_millis(50));
    let gone = Duration::from_millis(260);
    stage.fade(stage.visual(), gone)?;
    wait(gone);
    win::visible(show, false);
    let until = Instant::now() + Duration::from_secs(10);
    while took.is_none() && Instant::now() < until {
        pump(Some(Duration::from_millis(100)));
        took = rx.try_iter().find_map(|n| if let News::Took(ok) = n { Some(ok) } else { None });
    }
    stage.fade(&twin, gone)?;
    wait(gone);
    win::destroy(below);
    win::destroy(spare);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_arrows_go_the_way_the_panes_go() {
        let all = |s| [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN].map(|k| straight(s, k));
        assert_eq!(all(Side::Top), [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN]);
        assert_eq!(all(Side::Left), [VK_LEFT, VK_RIGHT, VK_DOWN, VK_UP, VK_RETURN]);
        assert_eq!(all(Side::Right), [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_RETURN]);
    }
    #[test]
    fn the_nearest_stand_beside_the_middle() {
        assert_eq!(around((0..7).collect()), [0, 1, 3, 5, 6, 4, 2]);
        assert_eq!(around(Vec::<i32>::new()), Vec::<i32>::new());
    }
    #[test]
    fn pictures_are_as_large_as_the_screen_needs() {
        assert_eq!(long((7680, 4320), (2560, 1440)), 2560);
        assert_eq!(long((4000, 4000), (2560, 1440)), 2560);
        assert_eq!(long((3000, 6000), (2560, 1440)), 5120, "its width has to fill the screen");
        assert_eq!(long((1920, 1080), (2560, 1440)), 0);
    }
}

//! What a scene of Wallpaper Engine looks like, put together from the pictures in its package: the small one that comes
//! with it is often only 200 pixels wide. Nothing moves and no effect is drawn, so the result is held against that small
//! one, and thrown away if it shows something else. Strangers made the files: nothing in them is taken on trust.
//! The layout of the files is the one RePKG reads (https://github.com/notscuffed/repkg, MIT); no code of it is here.
use crate::apps;
use crate::image::{self, Pixels};
use serde_json::Value;
use vitral_core::walls::Live;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::{Duration, Instant};
use windows::core::Result;

/// No file in a package may be longer than this, and no side of a picture.
const LONG: usize = 256 << 20;
const SIDE: usize = 16384;
/// Whoever waits for the picture does not wait longer than this for one more layer.
const PATIENCE: Duration = Duration::from_secs(4);
/// From here on, two pictures show the same (1: exactly). Measured on 57 scenes.
const ALIKE: f32 = 0.7;

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn int(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn size(&mut self) -> Option<usize> {
        usize::try_from(self.int()?).ok().filter(|n| *n <= LONG)
    }
}

struct Pack {
    file: File,
    all: HashMap<String, (u64, usize)>,
}
impl Pack {
    fn open(path: &std::path::Path) -> Option<Pack> {
        let mut file = File::open(path).ok()?;
        let mut head = vec![];
        // The list of names is at the start, and far shorter than this.
        file.by_ref().take(4 << 20).read_to_end(&mut head).ok()?;
        let mut b = Bytes(&head);
        let n = b.size()?;
        if !b.take(n)?.starts_with(b"PKGV") {
            return None;
        }
        let mut list = vec![];
        for _ in 0..b.size()? {
            let n = b.size()?;
            list.push((String::from_utf8_lossy(b.take(n)?).into_owned(), b.size()?, b.size()?));
        }
        let start = head.len() - b.0.len();
        Some(Pack { file, all: list.into_iter().map(|(name, at, n)| (name, ((start + at) as u64, n))).collect() })
    }
    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let (at, n) = *self.all.get(name)?;
        self.file.seek(SeekFrom::Start(at)).ok()?;
        let mut out = vec![];
        self.file.by_ref().take(n as u64).read_to_end(&mut out).ok()?;
        (out.len() == n).then_some(out)
    }
    fn json(&mut self, name: &str) -> Option<Value> {
        let b = self.read(name)?;
        serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()
    }
}

/// A block of LZ4 that is `n` long when it is unpacked.
fn unpack(b: &[u8], n: usize) -> Option<Vec<u8>> {
    let (mut b, mut out) = (Bytes(b), Vec::with_capacity(n));
    let more = |b: &mut Bytes, short: u8| {
        let mut n = short as usize;
        while short == 15 {
            let x = b.take(1)?[0];
            n += x as usize;
            if x != 255 {
                break;
            }
        }
        Some(n)
    };
    while !b.0.is_empty() {
        let both = b.take(1)?[0];
        let plain = more(&mut b, both >> 4)?;
        out.extend_from_slice(b.take(plain)?);
        if b.0.is_empty() {
            break;
        }
        let back = u16::from_le_bytes(b.take(2)?.try_into().ok()?) as usize;
        let mut again = more(&mut b, both & 15)? + 4;
        if back == 0 || back > out.len() || out.len() + again > n {
            return None;
        }
        while again > 0 {
            let (from, k) = (out.len() - back, again.min(back));
            out.extend_from_within(from..from + k);
            again -= k;
        }
    }
    (out.len() == n).then_some(out)
}
/// The head of a .dds file, so that Windows reads the kinds of compression graphics cards know.
fn dds(w: usize, h: usize, kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = b"DDS ".to_vec();
    let mut put = |n: &[u32]| n.iter().for_each(|n| v.extend(n.to_le_bytes()));
    put(&[124, 0x81007, h as u32, w as u32, data.len() as u32]);
    put(&[0; 13]);
    put(&[32, 4, u32::from_le_bytes(*kind), 0, 0, 0, 0, 0, 0x1000, 0, 0, 0, 0]);
    v.extend_from_slice(data);
    v
}
/// The picture in a .tex file, if it is one and at least this large.
fn texture(b: &[u8], least: (usize, usize)) -> Option<Pixels> {
    let mut b = Bytes(b);
    if !b.take(18)?.starts_with(b"TEXV") {
        return None;
    }
    let (kind, flags) = (b.int()?, b.int()?);
    b.take(8)?;
    let (w, h) = (b.size()?, b.size()?);
    b.take(4)?;
    let version = b.take(9)?[7].wrapping_sub(b'0');
    b.int()?;
    let coded = version >= 3 && b.int()? != -1;
    let film = version >= 4 && b.int()? == 1;
    b.int()?;
    let (full_w, full_h) = (b.size()?, b.size()?);
    let (packed, long) = if version > 1 { (b.int()? == 1, b.size()?) } else { (false, 0) };
    let n = b.size()?;
    let data = b.take(n)?;
    // 4: many small pictures of something that moves.
    if film || flags & 4 != 0 || w < least.0.max(1) || h < least.1.max(1) || full_w.max(full_h) > SIDE {
        return None;
    }
    let data = if packed { &unpack(data, long)?[..] } else { data };
    let p = match kind {
        _ if coded => image::decode(data, 0).ok()?,
        0 => {
            let mut p = Pixels { w: full_w as u32, h: full_h as u32, bgra: data.get(..full_w * full_h * 4)?.to_vec() };
            p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|c| c.swap(0, 2));
            image::premultiply(&mut p);
            p
        }
        4 | 6 | 7 => image::decode(&dds(full_w, full_h, [b"DXT5", b"DXT5", b"DXT3", b"DXT1"][kind as usize - 4], data), 0).ok()?,
        _ => return None,
    };
    // Its sides were made longer, to a power of two.
    let (w, h) = ((w as u32).min(p.w), (h as u32).min(p.h));
    if (w, h) == (p.w, p.h) {
        return Some(p);
    }
    let bgra = p.bgra.chunks_exact(p.w as usize * 4).take(h as usize).flat_map(|r| &r[..w as usize * 4]).copied().collect();
    Some(Pixels { w, h, bgra })
}

/// A setting that the user can change is written with more about it.
fn plain(v: &Value) -> &Value {
    v.get("value").unwrap_or(v)
}
fn shows(v: &Value) -> bool {
    plain(&v["visible"]).as_bool().unwrap_or(true)
}
/// Two of the numbers in "1.0 2.0 3.0".
fn two(v: &Value, or: (f32, f32)) -> (f32, f32) {
    let read = || {
        let mut n = plain(v).as_str()?.split_whitespace().map(|n| n.parse::<f32>().ok().filter(|n| n.is_finite()));
        Some((n.next()??, n.next()??))
    };
    read().unwrap_or(or)
}
/// One over the other, with its left upper corner here.
fn lay(on: &mut Pixels, p: &Pixels, (x, y): (i32, i32), alpha: f32, (across, down): (bool, bool)) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
    let (w, h) = (p.w as i32, p.h as i32);
    for sy in (-y).max(0)..h.min(on.h as i32 - y) {
        for sx in (-x).max(0)..w.min(on.w as i32 - x) {
            let (px, py) = (if across { w - 1 - sx } else { sx }, if down { h - 1 - sy } else { sy });
            let from = &p.bgra[((py * w + px) * 4) as usize..][..4];
            let to = &mut on.bgra[(((y + sy) * on.w as i32 + x + sx) * 4) as usize..][..4];
            let left = 255 - from[3] as u32 * a / 255;
            for (t, f) in to.iter_mut().zip(from) {
                *t = (*f as u32 * a / 255 + *t as u32 * left / 255).min(255) as u8;
            }
        }
    }
}
/// All its layers, one over the other; its longer side is at most `long`.
fn whole(pack: &mut Pack, long: u32) -> Option<Pixels> {
    let since = Instant::now();
    let scene = pack.json("scene.json")?;
    let view = &scene["general"]["orthogonalprojection"];
    let side = |k: &str| view[k].as_f64().map(|n| n as f32).filter(|n| (16.0..=SIDE as f32).contains(n));
    let (w, h) = (side("width")?, side("height")?);
    let k = long as f32 / w.max(h);
    let (pw, ph) = ((w * k).round() as u32, (h * k).round() as u32);
    let mut out = Pixels { w: pw.max(1), h: ph.max(1), bgra: vec![] };
    out.bgra = [0, 0, 0, 255].repeat((out.w * out.h) as usize);
    let all = scene["objects"].as_array()?;
    let mut any = false;
    for o in all.iter().filter(|o| shows(o)) {
        if since.elapsed() > PATIENCE {
            break;
        }
        let mut one = || -> Option<()> {
            let model = pack.json(o["image"].as_str()?)?;
            let look = pack.json(model["material"].as_str()?)?;
            let name = format!("materials/{}.tex", look["passes"][0]["textures"][0].as_str()?);
            // Where it is, seen from what it hangs on.
            let ((mut sx, mut sy), (mut x, mut y)) = (two(&o["scale"], (1.0, 1.0)), two(&o["origin"], (w / 2.0, h / 2.0)));
            let mut up = &o["parent"];
            for _ in 0..8 {
                let Some(p) = up.as_i64().and_then(|id| all.iter().find(|p| p["id"].as_i64() == Some(id))) else { break };
                if !shows(p) {
                    return None;
                }
                let ((a, b), (c, d)) = (two(&p["scale"], (1.0, 1.0)), two(&p["origin"], (0.0, 0.0)));
                (x, y, sx, sy) = (c + x * a, d + y * b, sx * a, sy * b);
                up = &p["parent"];
            }
            let p = texture(&pack.read(&name)?, (1, 1))?;
            let own = two(&o["size"], (p.w as f32, p.h as f32));
            let (lw, lh) = ((own.0 * sx).abs(), (own.1 * sy).abs());
            let side = o["alignment"].as_str().unwrap_or("");
            let to = |less: &str, more: &str, by: f32| if side.contains(less) { by / 2.0 } else if side.contains(more) { -by / 2.0 } else { 0.0 };
            (x, y) = (x + to("left", "right", lw), y + to("bottom", "top", lh));
            // Not what nobody would see, nor what no memory would hold.
            if !(2.0..=3.0 * long as f32).contains(&(lw * k)) || !(2.0..=3.0 * long as f32).contains(&(lh * k)) {
                return None;
            }
            let p = image::scaled(&p, (lw * k).round() as u32, (lh * k).round() as u32).ok()?;
            // Up is more there.
            let at = (((x - lw / 2.0) * k).round() as i32, ((h - y - lh / 2.0) * k).round() as i32);
            lay(&mut out, &p, at, plain(&o["alpha"]).as_f64().unwrap_or(1.0) as f32, (sx < 0.0, sy < 0.0));
            Some(())
        };
        any |= one().is_some();
    }
    any.then_some(out)
}

/// The brightness of every point, around its mean, and how much there is of it in all.
fn grey(c: impl Iterator<Item = f32> + Clone) -> (Vec<f32>, f32) {
    let mean = c.clone().sum::<f32>() / c.clone().count().max(1) as f32;
    let v: Vec<f32> = c.map(|x| x - mean).collect();
    let all = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    (v, all)
}
/// How much the small picture looks like some square part of the large one, up to 1.
fn alike(large: &Pixels, small: &Pixels) -> f32 {
    const N: usize = 20;
    let bright = |p: &Pixels| -> Vec<f32> { p.bgra.as_chunks::<4>().0.iter().map(|c| c[0] as f32 * 0.114 + c[1] as f32 * 0.587 + c[2] as f32 * 0.299).collect() };
    let fitted = |p: &Pixels, side: f32| {
        let k = side / p.w.min(p.h) as f32;
        let p = p.shrink(((p.w as f32 * k).round() as u32).max(N as u32), ((p.h as f32 * k).round() as u32).max(N as u32));
        (bright(&p), p.w as usize, p.h as usize)
    };
    let part = |v: &[f32], w: usize, x: usize, y: usize| grey((0..N * N).map(|i| v[(y + i / N) * w + x + i % N]));
    if small.w.min(small.h) < N as u32 || large.w.min(large.h) < 64 {
        return 0.0;
    }
    let (v, w, h) = fitted(small, N as f32);
    let (want, much) = part(&v, w, (w - N) / 2, (h - N) / 2);
    // One plain colour says nothing.
    if much < 20.0 {
        return 0.0;
    }
    let mut best = 0f32;
    for size in [1.0, 0.85, 0.7, 0.55, 0.42] {
        let (v, w, h) = fitted(large, N as f32 / size);
        for (x, y) in (0..=h - N).step_by(2).flat_map(|y| (0..=w - N).step_by(2).map(move |x| (x, y))) {
            let (got, n) = part(&v, w, x, y);
            if n > 1.0 {
                best = best.max(got.iter().zip(&want).map(|(a, b)| a * b).sum::<f32>() / n / much);
            }
        }
    }
    best
}

/// One of its wallpapers as large as can be had: a picture of the film, the scene, or else the small picture.
pub fn live(l: &Live, long: u32) -> Result<Pixels> {
    // A square one is only the icon of such files.
    if let Some(p) = l.film.as_deref().and_then(|f| apps::preview(f, long as i32)).filter(|p| p.w != p.h) {
        return Ok(p);
    }
    let small = image::load(&l.picture, 0)?;
    Ok(if l.film.is_none() { look(&l.project, &small, long) } else { None }.unwrap_or(small))
}
/// What is in the scene of this project.json, packed or not.
pub(crate) fn inside(project: &std::path::Path) -> Option<Value> {
    let loose = || serde_json::from_str(std::fs::read_to_string(project.with_file_name("scene.json")).ok()?.trim_start_matches('\u{feff}')).ok();
    Pack::open(&project.with_file_name("scene.pkg")).and_then(|mut p| p.json("scene.json")).or_else(loose)
}
/// The scene beside this project.json, if what can be put together shows the same as its small picture. The longer side
/// is at most `long`.
fn look(project: &str, small: &Pixels, long: u32) -> Option<Pixels> {
    let mut pack = Pack::open(&std::path::Path::new(project).with_file_name("scene.pkg"))?;
    let mut best = whole(&mut pack, long).map(|p| (alike(&p, small), p));
    if best.as_ref().is_some_and(|b| b.0 > 0.8) {
        return best.map(|b| b.1);
    }
    // Something that only an effect would hide may lie over it. Then its largest pictures, one by one.
    let mut names: Vec<_> = pack.all.iter().filter(|(n, at)| n.ends_with(".tex") && at.1 > 30_000).map(|(n, at)| (at.1, n.clone())).collect();
    names.sort_by(|a, b| b.cmp(a));
    let since = Instant::now();
    for (_, n) in names.into_iter().take(12) {
        if since.elapsed() > PATIENCE {
            break;
        }
        let Some(p) = pack.read(&n).and_then(|b| texture(&b, (1000, 560))) else { continue };
        let s = alike(&p, small);
        if best.as_ref().is_none_or(|b| s > b.0 + 0.05) {
            let k = (long as f32 / p.w.max(p.h) as f32).min(1.0);
            best = image::scaled(&p, (p.w as f32 * k) as u32, (p.h as f32 * k) as u32).ok().map(|p| (s, p)).or(best);
        }
    }
    best.filter(|b| b.0 >= ALIKE).map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unpacks_and_refuses_nonsense() {
        // "abc", then nine more from three back, then "xyz".
        let b = [0x35, b'a', b'b', b'c', 3, 0, 0x30, b'x', b'y', b'z'];
        assert_eq!(unpack(&b, 15).as_deref(), Some(&b"abcabcabcabcxyz"[..]));
        assert!(unpack(&b, 14).is_none() && unpack(&b, 16).is_none(), "another length than it says");
        assert!(unpack(&[0x15, b'a', 9, 0], 10).is_none(), "from before the start");
        assert!(unpack(&[0xf0, 255], 10).is_none() && texture(b"TEXV0005", (1, 1)).is_none());
    }
    fn tex(w: i32, h: i32, data: &[u8]) -> Vec<u8> {
        let ints = |v: &[i32]| v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        [&b"TEXV0005\0TEXI0001\0"[..], &ints(&[0, 0, 4, 2, w, h, 0]), b"TEXB0003\0", &ints(&[1, -1, 1, 4, 2, 0, 0, data.len() as i32]), data].concat()
    }
    #[test]
    fn reads_a_picture_without_its_margins() {
        let data: Vec<u8> = (0..8).flat_map(|n| [n, 0, 100, 255]).collect();
        let p = texture(&tex(3, 1, &data), (1, 1)).unwrap();
        assert_eq!((p.w, p.h, p.bgra), (3, 1, vec![100, 0, 0, 255, 100, 0, 1, 255, 100, 0, 2, 255]));
        assert!(texture(&tex(3, 1, &data[..20]), (1, 1)).is_none(), "too short");
        assert!(texture(&tex(3, 1, &data), (4, 1)).is_none(), "too small");
    }
    #[test]
    fn layers_lie_over_each_other() {
        let mut on = Pixels { w: 2, h: 1, bgra: vec![200, 200, 200, 255, 200, 200, 200, 255] };
        let p = Pixels { w: 2, h: 1, bgra: vec![0, 0, 0, 255, 0, 0, 0, 0] };
        lay(&mut on, &p, (1, 0), 0.5, (false, false));
        assert!(on.bgra[0] == 200 && on.bgra[4].abs_diff(100) <= 2);
        lay(&mut on, &p, (-1, 0), 1.0, (true, false));
        assert_eq!(on.bgra[0], 0, "mirrored");
        lay(&mut on, &p, (-9, 5), 1.0, (false, false));
    }
    #[test]
    fn a_part_of_a_picture_is_recognised() {
        let draw = |w: u32, h: u32, at: &dyn Fn(u32, u32) -> bool| Pixels { w, h, bgra: (0..w * h).flat_map(|i| if at(i % w, i / w) { [220, 220, 220, 255] } else { [30, 30, 30, 255] }).collect() };
        let large = draw(320, 180, &|x, y| x > 200 && y > 60 && x + y < 330);
        let small = draw(180, 180, &|x, y| x + 70 > 200 && y > 60 && x + 70 + y < 330);
        let other = draw(180, 180, &|x, y| (x / 30 + y / 30) % 2 == 0);
        assert!(alike(&large, &small) > 0.95 && alike(&large, &other) < ALIKE);
        assert_eq!(alike(&large, &draw(180, 180, &|_, _| true)), 0.0);
    }
    /// Every scene and film on this computer, into the folder `SCENES_OUT`.
    #[test]
    #[ignore]
    fn all_there_are() {
        use windows::Win32::System::Com::*;
        let out = std::env::var("SCENES_OUT").unwrap();
        let all = crate::wallpaper::engine_has();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                    while let Some(l) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let t = Instant::now();
                        let p = live(l, 2560);
                        let id = std::path::Path::new(&l.project).parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
                        println!("{id} film {} {p:?} {} ms", l.film.is_some(), t.elapsed().as_millis());
                        if let Ok(p) = p {
                            let k = 320.0 / p.w.max(p.h) as f32;
                            let p = image::scaled(&p, (p.w as f32 * k) as u32, (p.h as f32 * k) as u32).unwrap();
                            image::save_png(&std::path::Path::new(&out).join(format!("{id}.png")), &p).unwrap();
                        }
                    }
                });
            }
        });
    }
}

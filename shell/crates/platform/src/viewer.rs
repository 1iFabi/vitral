//! What it takes to show a page or play a film stays in Windows' memory long after it is needed. So a process of its own
//! does that, for as long as the file is looked at, and everything it took goes with it. It also keeps to itself what a
//! broken file does. It gets its orders as lines, and answers in blocks: a letter, four numbers and maybe a picture.
use crate::image::{self, Pixels};
use std::io::{BufRead, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows::core::*;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Graphics::Imaging::BitmapEncoder;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::DCompositionCreateSurfaceHandle;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::UI::Composition::{Compositor, ICompositionSurface};

/// The option this program is started with to be that process.
pub const VIEW: &str = "--view";
/// Another program than this one, for tests.
pub static PROGRAM: OnceLock<std::path::PathBuf> = OnceLock::new();
const PAGE: u8 = b'P';
const SCREEN: u8 = b'F';
const STATE: u8 = b'S';
const FAILED: u8 = b'X';
/// Nobody waits longer than this for a page.
const PATIENCE: Duration = Duration::from_secs(10);

type Block = (u8, [f64; 4], Vec<u8>);
fn write(to: &mut impl Write, tag: u8, n: [f64; 4], data: &[u8]) -> std::io::Result<()> {
    let mut head = vec![tag];
    n.iter().for_each(|v| head.extend(v.to_le_bytes()));
    head.extend((data.len() as u32).to_le_bytes());
    to.write_all(&head)?;
    to.write_all(data)?;
    to.flush()
}
fn read(from: &mut impl Read) -> std::io::Result<Block> {
    let mut head = [0u8; 37];
    from.read_exact(&mut head)?;
    let n = std::array::from_fn(|i| f64::from_le_bytes(head[1 + i * 8..9 + i * 8].try_into().unwrap()));
    let mut data = vec![0; u32::from_le_bytes(head[33..].try_into().unwrap()) as usize];
    from.read_exact(&mut data)?;
    Ok((head[0], n, data))
}

#[derive(Default)]
struct Play {
    at: f64,
    length: f64,
    playing: bool,
    failed: bool,
    size: Option<(u32, u32)>,
    /// Where the film is painted, as the other process calls it.
    screen: Option<isize>,
}
/// A page and how many there are.
type Page = (Pixels, u32);

/// A file in the hands of that process, which ends with this.
pub struct Viewer {
    child: Child,
    play: Arc<Mutex<Play>>,
    pages: Receiver<Page>,
}
impl Viewer {
    /// `kind`: `pdf`, `film` or `sound`. `room`: how large it can get, in pixels.
    pub fn open(kind: &str, path: &str, room: (u32, u32)) -> Result<Viewer> {
        let mut c = Command::new(PROGRAM.get().cloned().map_or_else(std::env::current_exe, Ok)?);
        c.args([VIEW, kind, &room.0.to_string(), &room.1.to_string(), path]);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let mut from = child.stdout.take().unwrap();
        let (tx, pages) = channel();
        let play = Arc::new(Mutex::new(Play::default()));
        let p = play.clone();
        std::thread::spawn(move || {
            while let Ok((tag, n, data)) = read(&mut from) {
                let mut p = p.lock().unwrap();
                match tag {
                    PAGE if data.len() == n[0] as usize * n[1] as usize * 4 => drop(tx.send((Pixels { w: n[0] as u32, h: n[1] as u32, bgra: data }, n[2] as u32))),
                    SCREEN => (p.screen, p.size) = (Some(n[0] as isize), Some((n[1] as u32, n[2] as u32))),
                    STATE => (p.at, p.length, p.playing) = (n[0], n[1], n[2] > 0.0),
                    _ => break,
                }
            }
            let mut p = p.lock().unwrap();
            (p.failed, p.playing) = (true, false);
        });
        Ok(Viewer { child, play, pages })
    }
    fn tell(&self, what: &str, n: impl std::fmt::Display) {
        if let Some(mut to) = self.child.stdin.as_ref() {
            let _ = writeln!(to, "{what} {n}");
        }
    }
    /// The first page comes by itself, any other after `turn`.
    pub fn page(&self) -> Option<Page> {
        self.pages.recv_timeout(PATIENCE).ok()
    }
    pub fn turn(&self, to: u32) -> Option<Page> {
        self.tell("page", to);
        self.page()
    }
    /// The first page of another document, quicker than a new process would have it.
    pub fn next(&self, path: &str) -> Option<Page> {
        self.tell("open", path);
        self.page()
    }
    /// Let go of the document, but be ready for another.
    pub fn rest(&self) {
        self.tell("rest", 0);
    }
    /// Where its pictures go, once there is one.
    pub fn surface(&self, c: &Compositor) -> Option<Result<ICompositionSurface>> {
        let there = self.play.lock().unwrap().screen?;
        Some(unsafe {
            let mut here = HANDLE::default();
            DuplicateHandle(HANDLE(self.child.as_raw_handle()), HANDLE(there as _), GetCurrentProcess(), &mut here, 0, false, DUPLICATE_SAME_ACCESS).and_then(|_| {
                let s = c.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForHandle(here);
                let _ = CloseHandle(here);
                s
            })
        })
    }
    pub fn play(&self, on: bool) {
        // At its end it starts over.
        if on && self.length() > 0.0 && self.at() > self.length() - 0.15 {
            self.seek(0.0);
        }
        self.play.lock().unwrap().playing = on;
        self.tell("play", on as u8);
    }
    pub fn mute(&self, on: bool) {
        self.tell("mute", on as u8);
    }
    pub fn seek(&self, to: f64) {
        self.play.lock().unwrap().at = to;
        self.tell("seek", to);
    }
    pub fn at(&self) -> f64 {
        self.play.lock().unwrap().at
    }
    /// In seconds; 0 as long as nobody knows.
    pub fn length(&self) -> f64 {
        self.play.lock().unwrap().length
    }
    pub fn playing(&self) -> bool {
        self.play.lock().unwrap().playing
    }
    /// The size of its pictures, once there is one.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.play.lock().unwrap().size
    }
    /// Windows cannot play it.
    pub fn failed(&self) -> bool {
        self.play.lock().unwrap().failed
    }
}
impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Be that process, until nobody gives orders any more.
pub fn run(args: &[String]) {
    let [kind, w, h, path] = args else { return };
    let room = (w.parse().unwrap_or(1920), h.parse().unwrap_or(1080));
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Err(e) = if kind == "pdf" { pages(path, room) } else { plays(path, (kind == "film").then_some(room)) } {
        eprintln!("{path}: {e}");
        say(FAILED, [0.0; 4], &[]);
    }
}
fn say(tag: u8, n: [f64; 4], data: &[u8]) {
    // Whoever asked is gone.
    if write(&mut std::io::stdout().lock(), tag, n, data).is_err() {
        std::process::exit(0);
    }
}
fn orders() -> impl Iterator<Item = (String, String)> {
    std::io::stdin().lock().lines().map_while(|l| l.ok()).filter_map(|l| l.split_once(' ').map(|(a, b)| (a.into(), b.into())))
}
fn stored(path: &str) -> Result<StorageFile> {
    StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()
}
/// The largest size of that shape in `room`.
fn fit((w, h): (f32, f32), room: (u32, u32)) -> (u32, u32) {
    let k = (room.0 as f32 / w).min(room.1 as f32 / h);
    ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32)
}

fn pages(path: &str, room: (u32, u32)) -> Result<()> {
    let open = |path: &str| PdfDocument::LoadFromFileAsync(&stored(path)?)?.join();
    let send = |d: &PdfDocument, n| {
        let p = page(d, n, room)?;
        say(PAGE, [p.w as f64, p.h as f64, d.PageCount()? as f64, 0.0], &p.bgra);
        Ok::<_, Error>(())
    };
    let mut d = Some(open(path)?);
    send(d.as_ref().unwrap(), 0)?;
    for (what, to) in orders() {
        match (what.as_str(), &d) {
            ("open", _) => send(d.insert(open(&to)?), 0)?,
            ("page", Some(d)) => send(d, to.parse().unwrap_or(0))?,
            _ => d = None,
        }
    }
    Ok(())
}
pub(crate) fn page(d: &PdfDocument, n: u32, room: (u32, u32)) -> Result<Pixels> {
    let p = d.GetPage(n)?;
    let s = p.Size()?;
    let (w, h) = fit((s.Width, s.Height), room);
    let o = PdfPageRenderOptions::new()?;
    o.SetDestinationWidth(w)?;
    o.SetDestinationHeight(h)?;
    // Quicker to write and to read again than the usual PNG.
    o.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
    let to = InMemoryRandomAccessStream::new()?;
    p.RenderWithOptionsToStreamAsync(&to, &o)?.join()?;
    let len = to.Size()? as u32;
    let r = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
    r.LoadAsync(len)?.join()?;
    let mut b = vec![0u8; len as usize];
    r.ReadBytes(&mut b)?;
    let _ = p.Close();
    let mut p = image::decode(&b, 0)?;
    // Paper is not transparent, whatever the file says.
    p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
    Ok(p)
}

/// Plays unknown to the media keys and to what shows the music.
fn plays(path: &str, film: Option<(u32, u32)>) -> Result<()> {
    // Both take their time, so they do it side by side.
    let device = film.map(|room| (std::thread::spawn(device), room));
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    player.SetAutoPlay(false)?;
    player.MediaFailed(&TypedEventHandler::new(|_, _| {
        say(FAILED, [0.0; 4], &[]);
        Ok(())
    }))?;
    let screen = Mutex::new((None, device));
    player.VideoFrameAvailable(&TypedEventHandler::new(move |p: Ref<MediaPlayer>, _| {
        let (p, mut there) = (p.ok()?, screen.lock().unwrap());
        let device = there.1.take();
        let first = device.is_some();
        if let Some((d, room)) = device {
            let s = p.PlaybackSession()?;
            there.0 = Some(Screen::new(&d.join().map_err(|_| E_FAIL)??, (s.NaturalVideoWidth()?, s.NaturalVideoHeight()?), room)?);
        }
        let Some(s) = &there.0 else { return Ok(()) };
        s.show(p)?;
        if first {
            say(SCREEN, [s.handle as f64, s.size.0 as f64, s.size.1 as f64, 0.0], &[]);
        }
        Ok(())
    }))?;
    player.SetIsVideoFrameServerEnabled(film.is_some())?;
    player.SetSource(&MediaSource::CreateFromStorageFile(&stored(path)?)?)?;
    let s = player.PlaybackSession()?;
    let now = s.clone();
    std::thread::spawn(move || {
        let mut last = [0.0; 4];
        let seconds = |t: Result<TimeSpan>| t.map_or(0.0, |t| t.Duration as f64 / 1e7);
        loop {
            let on = now.PlaybackState().is_ok_and(|s| matches!(s, MediaPlaybackState::Playing | MediaPlaybackState::Buffering | MediaPlaybackState::Opening));
            let state = [seconds(now.Position()), seconds(now.NaturalDuration()), on as u8 as f64, 0.0];
            if state != last {
                say(STATE, state, &[]);
                last = state;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    });
    for (what, n) in orders() {
        let n: f64 = n.parse().unwrap_or(0.0);
        let _ = match what.as_str() {
            "play" if n > 0.0 => player.Play(),
            "play" => player.Pause(),
            "mute" => player.SetIsMuted(n > 0.0),
            "seek" => s.SetPosition(TimeSpan { Duration: (n * 1e7) as i64 }),
            _ => Ok(()),
        };
    }
    Ok(())
}

fn device() -> Result<ID3D11Device> {
    let mut dev = None;
    for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        if unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None) }.is_ok() {
            break;
        }
    }
    let dev = dev.ok_or(E_FAIL)?;
    let _ = unsafe { dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true) };
    Ok(dev)
}

/// Pictures that another process can show without ever having them.
struct Screen {
    /// Of the film itself.
    size: (u32, u32),
    handle: isize,
    swap: IDXGISwapChain1,
}
impl Screen {
    fn new(dev: &ID3D11Device, size: (u32, u32), room: (u32, u32)) -> Result<Screen> {
        unsafe {
            let (w, h) = fit((size.0.max(1) as f32, size.1.max(1) as f32), (room.0.min(size.0).max(1), room.1.min(size.1).max(1)));
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            // COMPOSITIONOBJECT_ALL_ACCESS
            let handle = DCompositionCreateSurfaceHandle(3, None)?;
            let factory: IDXGIFactory2 = dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let swap = factory.cast::<IDXGIFactoryMedia>()?.CreateSwapChainForCompositionSurfaceHandle(dev, Some(handle), &desc, None)?;
            Ok(Screen { size, handle: handle.0 as isize, swap })
        }
    }
    fn show(&self, p: &MediaPlayer) -> Result<()> {
        unsafe {
            let to: IDirect3DSurface = CreateDirect3D11SurfaceFromDXGISurface(&self.swap.GetBuffer::<IDXGISurface>(0)?)?.cast()?;
            p.CopyFrameToVideoSurface(&to)?;
            self.swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_arrive_as_sent() {
        let mut b = vec![];
        write(&mut b, PAGE, [2.0, 1.0, 0.5, -3.0], &[1, 2, 3]).unwrap();
        write(&mut b, FAILED, [0.0; 4], &[]).unwrap();
        let mut r = &b[..];
        assert_eq!(read(&mut r).unwrap(), (PAGE, [2.0, 1.0, 0.5, -3.0], vec![1, 2, 3]));
        assert_eq!(read(&mut r).unwrap().0, FAILED);
        assert!(read(&mut r).is_err());
    }
    #[test]
    fn fits() {
        assert_eq!(fit((4000.0, 1000.0), (1000, 1000)), (1000, 250));
        assert_eq!(fit((100.0, 200.0), (1000, 1000)), (500, 1000));
    }
}

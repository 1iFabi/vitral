//! Processor, memory, disks, network traffic. Read only while something shows them.
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub letter: char,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    /// The dedicated graphics card, or the integrated one where there is no other, as Task Manager counts 3D work.
    pub gpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub exe: String,
    pub cpu: f32,
    pub memory: u64,
    pub gpu: f32,
}
/// What the hungriest programs are hungry for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Cpu,
    Memory,
    Gpu,
}

#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    net: Option<(u64, u64, Instant)>,
    /// Idle time and clock of each drive, by its number.
    drives: std::collections::HashMap<u32, (i64, i64)>,
    per_process: std::collections::HashMap<u32, u64>,
    process_total: u64,
    cards: Option<Cards>,
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (ft(i), ft(k) + ft(u))
}

impl Sampler {
    pub fn sample(&mut self) -> Stats {
        let (idle, total) = cpu_times();
        let (di, dt) = (idle.saturating_sub(self.cpu.0), total.saturating_sub(self.cpu.1));
        let first = self.cpu.1 == 0;
        self.cpu = (idle, total);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (rx, tx) = traffic();
        let now = Instant::now();
        let (mut down, mut up) = (0.0, 0.0);
        if let Some((r0, t0, at)) = self.net {
            let s = (now - at).as_secs_f64().max(0.001);
            (down, up) = (rx.saturating_sub(r0) as f64 / s, tx.saturating_sub(t0) as f64 / s);
        }
        self.net = Some((rx, tx, now));
        let mut disks = disks();
        self.activity(&mut disks);
        let gpu = self.cards.get_or_insert_with(Cards::new).busy();
        Stats { gpu, cpu: if first || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 }, mem_used: m.ullTotalPhys - m.ullAvailPhys, mem_total: m.ullTotalPhys, disks, down, up }
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = std::collections::HashMap::new();
        for d in disks {
            let Some(n) = drive(d.letter) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    /// The hungriest programs, processes of one program added together.
    pub fn top(&mut self, n: usize, by: By) -> Vec<Process> {
        let mut out: Vec<Process> = vec![];
        let none = Default::default();
        let cards = self.cards.as_ref().map_or(&none, |c| &c.programs);
        let mut seen = std::collections::HashMap::new();
        let (_, total) = cpu_times();
        let dt = total.saturating_sub(self.process_total).max(1);
        unsafe {
            let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(s, &mut e).is_ok();
            while more {
                let pid = e.th32ProcessID;
                if let Some(p) = (pid > 4).then(|| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()).flatten() {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let _ = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let (mut buf, mut len) = ([0u16; 1024], 1024u32);
                    let exe = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).map(|_| String::from_utf16_lossy(&buf[..len as usize])).unwrap_or_default();
                    let _ = CloseHandle(p);
                    let used = ft(k) + ft(u);
                    let cpu = self.per_process.get(&pid).map_or(0.0, |old| used.saturating_sub(*old) as f32 / dt as f32);
                    seen.insert(pid, used);
                    let gpu = cards.get(&pid).copied().unwrap_or(0.0);
                    if !exe.is_empty() {
                        match out.iter_mut().find(|o| o.exe == exe) {
                            Some(o) => {
                                o.cpu += cpu;
                                o.gpu += gpu;
                                o.memory += c.PrivateUsage as u64;
                            }
                            None => out.push(Process { exe, cpu, memory: c.PrivateUsage as u64, gpu }),
                        }
                    }
                }
                more = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
        self.per_process = seen;
        self.process_total = total;
        match by {
            By::Memory => out.sort_by_key(|p| std::cmp::Reverse(p.memory)),
            By::Cpu => out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory))),
            By::Gpu => {
                // Most programs do not draw anything at any one moment.
                out.retain(|p| p.gpu >= 0.001);
                out.sort_by(|a, b| b.gpu.total_cmp(&a.gpu));
            }
        }
        out.truncate(n);
        out
    }
}

/// What Windows counts about the graphics cards: a number for every program and engine.
struct Cards {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W>,
    /// The share of each program at the last look, by process.
    programs: std::collections::HashMap<u32, f32>,
    /// The card that counts, and who knows whether the cards are still the same.
    main: Option<(IDXGIFactory6, String)>,
}
impl Cards {
    fn new() -> Cards {
        let mut c = Cards { query: Default::default(), counter: Default::default(), buf: vec![], programs: Default::default(), main: None };
        unsafe {
            if PdhOpenQueryW(None, 0, &mut c.query) == 0 {
                PdhAddEnglishCounterW(c.query, w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"), 0, &mut c.counter);
            }
        }
        c
    }
    /// 0–1 since the last time; 0 the first time, and where Windows does not count.
    fn busy(&mut self) -> f32 {
        unsafe {
            if self.counter.is_invalid() || PdhCollectQueryData(self.query) != 0 {
                return 0.0;
            }
            let (mut bytes, mut n) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, None);
            // The names lie behind the items, in the same piece of memory.
            self.buf.resize(bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1, Default::default());
            if bytes == 0 || PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, Some(self.buf.as_mut_ptr())) != 0 {
                return 0.0;
            }
            let good = self.buf[..n as usize].iter().filter(|i| i.FmtValue.CStatus <= PDH_CSTATUS_NEW_DATA);
            let mut all: Vec<_> = good.map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect();
            if !self.main.as_ref().is_some_and(|m| m.0.IsCurrent().as_bool()) {
                self.main = strongest().ok();
            }
            if let Some((_, card)) = &self.main {
                all.retain(|(name, _)| on(name, card));
            }
            self.programs = programs(&all);
            busiest(all.into_iter())
        }
    }
}
impl Drop for Cards {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
/// The card Windows gives to games: a dedicated one goes before the integrated one.
fn strongest() -> Result<(IDXGIFactory6, String)> {
    unsafe {
        let f: IDXGIFactory6 = CreateDXGIFactory1()?;
        let id = f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?.GetDesc1()?.AdapterLuid;
        Ok((f, format!("0x{:08x}_0x{:08x}", id.HighPart, id.LowPart)))
    }
}
/// Whether the engine with this name is on that card.
fn on(name: &str, card: &str) -> bool {
    name.split_once("_luid_").and_then(|n| n.1.get(..card.len())).is_some_and(|c| c.eq_ignore_ascii_case(card))
}
/// `pid_4_luid_0x0_0x1234_phys_0_eng_0_engtype_3D`: all programs of a card together, then the busiest card.
fn busiest(all: impl Iterator<Item = (String, f64)>) -> f32 {
    let mut cards = std::collections::HashMap::<String, f64>::new();
    for (name, v) in all {
        let card = name.split_once("_luid_").map_or(name.as_str(), |n| n.1);
        *cards.entry(card.into()).or_default() += v;
    }
    (cards.into_values().fold(0.0, f64::max) / 100.0).clamp(0.0, 1.0) as f32
}

fn programs(all: &[(String, f64)]) -> std::collections::HashMap<u32, f32> {
    let mut out = std::collections::HashMap::new();
    for (name, v) in all {
        if let Some(pid) = name.strip_prefix("pid_").and_then(|n| n.split('_').next()?.parse().ok()) {
            *out.entry(pid).or_default() += (*v / 100.0) as f32;
        }
    }
    out
}

fn traffic() -> (u64, u64) {
    unsafe {
        // Only the interface that leads to the internet; virtual ones would count twice.
        let mut i = 0u32;
        if GetBestInterface(u32::from_le_bytes([1, 1, 1, 1]), &mut i) != 0 {
            return (0, 0);
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return (0, 0);
        }
        (row.InOctets, row.OutOctets)
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, time) = (now.0 - was.0, now.1 - was.1);
    if time <= 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive a letter is on. A volume over several drives has none.
fn drive(letter: char) -> Option<u32> {
    ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

/// The letters of the disks that are built in, or behave like it.
pub(crate) fn fixed() -> Vec<char> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let letters = (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char);
    letters.filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) == FIXED }).collect()
}
/// Whether it can be pulled out. Whoever keeps a file or folder open there stands in the way of that.
pub(crate) fn usb(letter: char) -> bool {
    let ask = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let (mut out, mut n) = (STORAGE_DEVICE_DESCRIPTOR::default(), 0);
    unsafe {
        let Ok(h) = CreateFileW(&HSTRING::from(format!(r"\\.\{letter}:")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) else { return false };
        let done = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, Some(&ask as *const _ as _), size_of_val(&ask) as u32, Some(&mut out as *mut _ as _), size_of_val(&out) as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.is_ok() && out.BusType == BusTypeUsb
    }
}
pub fn disks() -> Vec<Disk> {
    fixed()
        .into_iter()
        .filter_map(|letter| unsafe {
            let root = HSTRING::from(format!("{letter}:\\"));
            let (mut free, mut total) = (0u64, 0u64);
            GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).ok()?;
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
            (total > 0).then(|| Disk { letter, label: crate::util::text(&b), free, total, busy: 0.0 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_busiest_card_counts() {
        let e = |pid: u32, luid: &str, v: f64| (format!("pid_{pid}_luid_0x0_{luid}_phys_0_eng_0_engtype_3D"), v);
        let v = busiest([e(1, "0xA", 10.0), e(2, "0xA", 15.0), e(1, "0xB", 20.0)].into_iter());
        assert!((v - 0.25).abs() < 1e-6);
        assert_eq!(busiest([e(1, "0xA", 80.0), e(2, "0xA", 70.0)].into_iter()), 1.0);
        assert_eq!(busiest(std::iter::empty()), 0.0);
        let p = programs(&[e(1, "0xA", 10.0), e(12, "0xA", 15.0), e(1, "0xB", 20.0)]);
        assert!((p[&1] - 0.3).abs() < 1e-6 && (p[&12] - 0.15).abs() < 1e-6);
    }
    #[test]
    fn an_engine_is_on_its_card() {
        let name = "pid_4_luid_0x00000000_0x00014F55_phys_0_eng_0_engtype_3D";
        assert!(on(name, "0x00000000_0x00014f55"));
        assert!(!on(name, "0x00000000_0x00014b44") && !on("pid_4", "0x00000000_0x00014f55"));
    }
    /// `cargo test -- --ignored --nocapture cards`: what it says here, and what it costs.
    #[test]
    #[ignore]
    fn cards_of_this_computer() {
        let mut c = Cards::new();
        for _ in 0..4 {
            let t = Instant::now();
            println!("{:.3} in {:?} on {:?}", c.busy(), t.elapsed(), c.main.as_ref().map(|m| &m.1));
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
}

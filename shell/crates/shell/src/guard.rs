//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back, and so do the banners of its notifications.
use vitral_platform::{notify, taskbar, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;

fn spawn(how: &str, pid: u32) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let _ = Command::new(exe).args([how, &pid.to_string()]).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}
pub fn start() {
    spawn("--guard", std::process::id());
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it.
pub fn detach(pid: u32) {
    spawn("--watch", pid);
}

/// How many times in a row it has ended right after its start. What it starts, this guard too, gets it from it.
const AGAIN: &str = "VITRAL_AGAIN";
/// Which try the next one is, if there is to be one.
fn again(code: u32, lived: i64, tries: u32) -> Option<u32> {
    let crashed = code == PANIC || code >= 0xC000_0000;
    let n = if lived > 60 { 0 } else { tries + 1 };
    (crashed && n <= 3).then_some(n)
}

/// The guard itself.
pub fn watch(pid: u32) {
    let code = unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            notify::hide_banners(|_| false);
            notify::silence(&[]);
            return taskbar::restore();
        };
        // Holds almost nothing in memory while it waits.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let started = util::now();
        WaitForSingleObject(p, INFINITE);
        let mut code = 0;
        let _ = GetExitCodeProcess(p, &mut code);
        let _ = CloseHandle(p);
        (code, util::now() - started)
    };
    // The next copy may be there already. It looks after the taskbar itself.
    if !running() {
        notify::hide_banners(|_| false);
        notify::silence(&[]);
        taskbar::restore();
    }
    let second = Duration::from_secs(1);
    std::thread::sleep(second * 2);
    taskbar::settle();
    // Come back after a crash, but not in circles, and not when somebody ended it on purpose. Right after the computer was
    // turned on not everything it needs may be there yet, so that it gets a few more chances.
    let (code, lived) = code;
    if let Some(n) = again(code, lived, std::env::var(AGAIN).ok().and_then(|n| n.parse().ok()).unwrap_or(0)) {
        std::thread::sleep(second * 4 * n);
        if let (false, Ok(exe)) = (running(), std::env::current_exe()) {
            let _ = Command::new(exe).env(AGAIN, n.to_string()).spawn();
        }
        return;
    }
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back,
    // unless another copy has taken over.
    for _ in 0..600 {
        if !taskbar::hidden() || running() {
            break;
        }
        std::thread::sleep(second);
        taskbar::restore();
        if !taskbar::hidden() {
            std::thread::sleep(second * 2);
            taskbar::settle();
        }
    }
}

/// Each data folder has its own instance.
fn name() -> HSTRING {
    let id = util::data_dir().to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    HSTRING::from(format!("Local\\VitralShell-{id:016x}"))
}
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()).map(|m| CloseHandle(m)).is_ok() }
}
/// `true` when this is the only instance using this data folder.
pub fn alone() -> bool {
    unsafe {
        let Ok(m) = CreateMutexW(None, false, &name()) else { return false };
        // Kept open until the process ends, but not if it belongs to somebody else: it would outlive them.
        let ours = GetLastError() != ERROR_ALREADY_EXISTS;
        if !ours {
            let _ = CloseHandle(m);
        }
        ours
    }
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comes_back_but_not_for_ever() {
        let broken = 0xC000_0005;
        assert_eq!((again(PANIC, 3600, 2), again(broken, 5, 0), again(broken, 5, 2), again(broken, 5, 3)), (Some(0), Some(1), Some(3), None));
        // Ended well, or from the Task Manager.
        assert_eq!((again(0, 5, 0), again(1, 3600, 0)), (None, None));
    }
}

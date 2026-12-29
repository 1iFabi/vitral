//! For whoever wants no more than the fan of wallpapers and the Task Manager: this listens for their two shortcuts.
//! Both run in processes of their own, so there is nothing to draw here and almost nothing to keep in memory.
use crate::win::{self, Call, Ev};
use smooth_core::config::General;
use smooth_platform::keys::{self, Key};
use smooth_platform::util;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::channel;
use std::sync::Arc;
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn run(g: &General) -> Result<()> {
    win::register()?;
    win::host()?;
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    keys::FAN.store(g.fan, Relaxed);
    keys::TASKS.store(g.tasks, Relaxed);
    let (tx, rx) = channel();
    let me = unsafe { GetCurrentThreadId() };
    keys::start(Arc::new(move |k: Key| {
        let _ = tx.send(k);
        let _ = unsafe { PostThreadMessageW(me, WM_NULL, WPARAM(0), LPARAM(0)) };
    }));
    if g.fan {
        // Or Wallpaper Engine draws over the chosen picture again after a restart.
        util::thread("wallpaper keeper", || smooth_platform::wallpaper::keep(|| ()));
    }
    util::rest();
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&m) };
        while let Some(e) = win::next() {
            match e {
                Ev::Call(Call::Quit) => {
                    crate::install::step_aside();
                    keys::stop();
                    return Ok(());
                }
                // Opened again: the only thing to change is what is installed. That asks this one to leave.
                Ev::Call(Call::Show) => drop(util::run(&exe, "--setup", false)),
                _ => {}
            }
        }
        for k in rx.try_iter() {
            match k {
                Key::Walls => {
                    let (x, y) = util::cursor();
                    crate::fan::launch(true, util::monitor_at(x, y));
                }
                Key::Tasks => drop(util::run(&exe, winrust_tasks::FLAG, false)),
                _ => {}
            }
        }
    }
    keys::stop();
    Ok(())
}

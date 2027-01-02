#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod app;
mod clips;
mod drop;
mod fan;
mod guard;
mod icons;
mod input;
mod install;
mod jobs;
mod layout;
mod overlay;
mod peek;
mod pick;
mod draw;
mod read;
mod render;
mod search;
mod stained;
mod state;
mod surface;
mod take;
mod tiles;
mod tiny;
mod ui;
mod uia;
mod update;
mod views;
mod wheel;
mod win;

use vitral_platform::{taskbar, util, viewer};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "vitral-shell [option]
  (nothing)     start, or open the settings of the running copy; a downloaded file asks what to install
  --setup       choose the pieces and install
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --guide       start, and show what can be done with it
  --home DIR    keep settings and lists there; goes before the others
  --tasks       the Task Manager
  --peek        show the file picked in the window in front (for the external preview of Arke)
  --quit        end the running copy
  --restore     bring the Windows taskbar back
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // What Windows starts by itself gets no variables.
    if args.len() > 1 && args[0] == "--home" {
        std::env::set_var("VITRAL_HOME", &args[1]);
        args.drain(..2);
    }
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    vitral_core::i18n::set_spanish(util::system_look().spanish);
    if util::french_windows() {
        vitral_core::i18n::set_french();
    }
    match first {
        "" if install::is_setup() => run(true, true, false),
        "" | "--try" | "--guide" => run(first == "--try", false, first == "--guide"),
        "--setup" => run(true, true, false),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        vitral_tasks::FLAG => {
            // It measures the screen once, so Windows does the scaling on the others.
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE) };
            vitral_tasks::run(app::file("tasks"), &args[1..])
        }
        viewer::VIEW => viewer::run(&args[1..]),
        fan::FLAG => {
            if let Err(e) = fan::run(&args[1..]) {
                eprintln!("walls: {e}");
                std::process::exit(1);
            }
        }
        stained::FLAG => {
            if let Err(e) = stained::run(&args[1..]) {
                eprintln!("stained: {e}");
                std::process::exit(1);
            }
        }
        read::FLAG => std::process::exit(read::run(&args[1..])),
        wheel::WORDS => std::process::exit(wheel::words_of(&args[1..])),
        taskbar::PLACE => taskbar::place(&args[1..]),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => taskbar::restore(),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        // For the external preview of Arke, which adds the file; the running copy asks for it itself.
        "--peek" => drop(win::call(win::Call::Peek)),
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", vitral_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn run(trial: bool, setup: bool, guide: bool) {
    let g = vitral_core::config::Config::load(&app::file("config.toml")).general;
    // The bar that is there makes room for the one being put together, and comes back if nothing is installed.
    let had = setup && win::call(win::Call::Quit).is_some_and(|pid| guard::ended(pid, Duration::from_secs(10)));
    let since = Instant::now();
    while !guard::alone() {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("VITRAL_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, setup, guide, hands_off: var("VITRAL_TEST").is_some(), screens };
    if !(trial || guide) && g.tiny() {
        if let Err(e) = tiny::run(&g) {
            install::failed(&e);
            std::process::exit(1);
        }
        return;
    }
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        if !g.only {
            guard::start();
        }
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", vitral_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        Ok(Ok(())) if install::wished() => {
            if let Err(e) = install::install() {
                install::failed(&e);
                std::process::exit(1);
            }
        }
        Ok(Ok(())) if had && !install::stepped_aside() => install::start_installed(),
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            taskbar::give_back(PATIENCE);
            std::process::exit(guard::PANIC as i32);
        }
    }
}

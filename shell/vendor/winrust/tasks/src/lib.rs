//! The Task Manager of WinRust, adapted to be a part of Vitral. What was changed is listed in ../README.md.
#[macro_use]
extern crate winrust_common;
mod app;
mod data;
mod draw;
mod events;
mod gpu;
mod hw;
mod model;
mod net;
mod perf;
mod res;
mod restart;
mod single;
mod startup;
mod store;
mod suspect;
mod sys;
mod tray_icon;
mod typeahead;
mod ui;

use app::*;
use data::*;
use model::*;
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};
use ui::*;

/// What the program that carries this is started with to be the Task Manager.
pub const FLAG: &str = "--tasks";

/// Whether one is open. It may run as administrator, so nothing is asked of its process.
pub fn is_open() -> bool {
    single::appeared(Duration::ZERO)
}

/// Leaves what Vitral looks like where the window (open or not yet) finds it, and tells an open one.
pub fn wear(dir: &std::path::Path, dark: bool, seed: smooth_shapes::color::Color, font: &str) {
    let look = ui::Look { dark, seed, font: font.to_string() };
    if ui::write_look(dir, &look).is_ok() {
        single::look_again();
    }
}

/// What the box to run something shows while it is empty.
fn run_cue() -> &'static str {
    t!("например, notepad.exe", "e.g. notepad.exe", ar: "مثال: notepad.exe", ja: "例: notepad.exe", pt: "por exemplo, notepad.exe", zh: "例如 notepad.exe", es: "p. ej., notepad.exe", tw: "例如 notepad.exe", uk: "наприклад, notepad.exe", fr: "p. ex. notepad.exe", de: "z. B. notepad.exe", tr: "ör. notepad.exe", pl: "np. notepad.exe")
}

/// Be the Task Manager until its window is closed. `args`: what follows `FLAG`; `dir`: where it keeps its files.
pub fn run(dir: std::path::PathBuf, args: &[String]) {
    store::keep_in(dir);
    winrust_common::launch::trust_env();
    // the elevated copy the Startup page asks for: one entry on or off, no window
    if args.first().is_some_and(|a| a == startup::SWITCH_FLAG) {
        std::process::exit(startup::run_cli(&args[1..]) as i32);
    }
    // Started again as administrator by one that is about to end: its place has to be free first.
    if args.first().is_some_and(|a| a == "--again") {
        let since = Instant::now();
        while is_open() && since.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    // Только один экземпляр: второй запуск (Ctrl+Shift+Esc, ярлык, «Параметры» → автозагрузка) поднимает уже
    // открытое окно. Из автозагрузки — молча выходим, чтобы вход в систему не открывал окно сам.
    // Мьютекс берём после перезапуска с правами администратора: иначе его держал бы промежуточный процесс.
    let title = t!("Диспетчер задач", "Task Manager", ar: "إدارة المهام", ja: "タスク マネージャー", pt: "Gerenciador de Tarefas", zh: "任务管理器", es: "Administrador de tareas", de: "Task-Manager", fr: "Gestionnaire des tâches", tr: "Görev Yöneticisi", tw: "工作管理員", uk: "Диспетчер завдань", pl: "Menedżer zadań");
    if !single::claim() {
        single::activate_existing(title);
        return;
    }
    // Мы подменяем системный диспетчер: если упадём, Ctrl+Shift+Esc не должен остаться без ответа.
    // (panic = "abort" всё равно сначала вызывает этот хук.)
    std::panic::set_hook(Box::new(move |info| {
        winrust_common::crash::record(&store::dir().join("crash.log"), info);
        sys::start_real_taskmgr();
    }));
    nwg::enable_visual_styles();
    nwg::init().expect("не удалось инициализировать Win32");
    let scale = nwg::scale_factor();
    let mut font = nwg::Font::default();
    nwg::Font::builder().family("Segoe UI").size(17).build(&mut font).unwrap();
    nwg::Font::set_global_default(Some(font));

    store::trim_history(10_080);
    let cfg = store::load();
    let page = NAV.get(cfg.view).map_or(Page::Processes, |n| n.0);

    // иконки из ресурса exe (id 1); если ресурса нет — системная
    let embed = nwg::EmbedResource::load(None).ok();
    let load_icon = |out: &mut nwg::Icon, size: (u32, u32)| {
        let ok = embed.as_ref().is_some_and(|e| nwg::Icon::builder().source_embed(Some(e)).source_embed_id(1).size(Some(size)).build(out).is_ok());
        if !ok {
            nwg::Icon::builder().source_system(Some(nwg::OemIcon::Information)).build(out).unwrap();
        }
    };
    let (mut icon_big, mut tray_icon) = (nwg::Icon::default(), nwg::Icon::default());
    load_icon(&mut icon_big, (32, 32));
    load_icon(&mut tray_icon, (16, 16));

    let mut win = nwg::Window::default();
    nwg::Window::builder()
        .flags(nwg::WindowFlags::MAIN_WINDOW)
        .icon(Some(&icon_big))
        .size((cfg.size.0 as i32, cfg.size.1 as i32))
        .position(single::usable_position(cfg.pos, cfg.size.0 as i32, scale))
        .title(title)
        .build(&mut win)
        .unwrap();
    // метка окна: по ней второй запуск находит это окно, не открывая доступ к процессу (UAC-граница)
    if let Some(h) = win.handle.hwnd() {
        single::mark_window(h);
    }
    let fonts = Fonts::new(scale);
    let cue = search_placeholder();
    let search = new_search_edit(win.handle.hwnd().unwrap(), cue, Some(fonts.get(Font::Ui)));
    // поле ввода окна «Запустить новую задачу»: контрол создаётся сразу, показывается по требованию
    let mut run_input = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(&win)
        .placeholder_text(Some(run_cue()))
        .flags(nwg::TextInputFlags::TAB_STOP)
        .position((0, 0))
        .size((200, 22))
        .build(&mut run_input)
        .unwrap();
    if let Some(h) = run_input.handle.hwnd() {
        unsafe { winapi::um::winuser::SendMessageW(h, winapi::um::winuser::WM_SETFONT, fonts.get(Font::Ui) as usize, 1) };
    }
    #[allow(deprecated)] // the plain WM_TIMER is all a 1-second refresh needs; AnimationTimer runs its own thread
    let mut timer = nwg::Timer::default();
    #[allow(deprecated)]
    nwg::Timer::builder().parent(&win).interval(1000).stopped(false).build(&mut timer).unwrap();
    let mut tray = nwg::TrayNotification::default();
    nwg::TrayNotification::builder().parent(&win).icon(Some(&tray_icon)).tip(Some(t!("Диспетчер задач (Rust)", "Task Manager (Rust)", ar: "إدارة المهام (Rust)", ja: "タスク マネージャー (Rust)", pt: "Gerenciador de Tarefas (Rust)", zh: "任务管理器（Rust）", es: "Administrador de tareas (Rust)", de: "Task-Manager (Rust)", fr: "Gestionnaire des tâches (Rust)", tr: "Görev Yöneticisi (Rust)", tw: "工作管理員（Rust）", uk: "Диспетчер завдань (Rust)", pl: "Menedżer zadań (Rust)"))).build(&mut tray).unwrap();

    let ui = Ui {
        page,
        th: ui::current_theme(),
        caption_down: None,
        rows: vec![],
        sel: None,
        hold: None,
        hover_list: false,
        expanded: HashSet::new(),
        sorts: HashMap::from([(Page::Processes, (cfg.sort.min(7), cfg.desc))]),
        search: String::new(),
        hit: Hit::None,
        mouse: (0, 0),
        scroll: 0.0,
        drag: None,
        perf_sel: draw::PerfKind::Cpu,
        toast: None,
        tip: None,
        lay: None,
        last_click: None,
        col_drag: None,
        head_drag: None,
        run: false,
    };
    let app = Rc::new(App {
        win,
        search,
        run_input,
        timer,
        tray,
        tray_icon,
        tray_meter: RefCell::new(tray_icon::TrayCpuMeter::new()),
        icon_big,
        data: RefCell::new(Data::new(cfg.clone())),
        ui: RefCell::new(ui),
        fonts,
        scale,
        edit_brush: Cell::new(0),
        search_rect: Cell::new(R::new(0, 0, 0, 0)),
        search_cue: Cell::new(cue),
        run_rect: Cell::new(R::new(0, 0, 0, 0)),
        last_tick: Cell::new(Instant::now()),
        painted: RefCell::default(),
        dress: Cell::default(),
        gathering: Cell::new(false),
        gathered: std::sync::mpsc::channel(),
        startup_asked: Cell::new(0),
        startup_got: Cell::new(0),
        startup_read: std::sync::mpsc::channel(),
    });
    app.apply_theme();
    app.update_tray_meter();
    match page {
        Page::Startup => app.load_startup(),
        Page::History => app.data.borrow_mut().load_history(),
        _ => {}
    }
    app.rebuild();
    events::run_loop(app, true);
}

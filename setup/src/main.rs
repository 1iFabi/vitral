//! VitralSetup.exe: installs or removes Vitral for Seelen UI. `--install` and `--uninstall` skip the first question.
#![windows_subsystem = "windows"]
mod files;
use std::{env, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, thread::sleep, time::Duration};
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{Globalization::GetUserDefaultUILanguage, System::Registry::*, UI::{Controls::*, WindowsAndMessaging::*}}};

fn es() -> bool { unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x0a } }
fn t(a: &'static str, b: &'static str) -> &'static str { if es() { a } else { b } }

fn reg(root: HKEY, path: PCWSTR, name: PCWSTR) -> Option<String> {
    let (mut buf, mut n) = ([0u16; 1024], 2048u32);
    let r = unsafe { RegGetValueW(root, path, name, RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY, None, Some(buf.as_mut_ptr() as _), Some(&mut n)) };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]).trim_matches('"').to_string())
}
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const SEELEN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Seelen UI");

fn quiet(exe: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> String {
    Command::new(exe).args(args).creation_flags(0x0800_0000).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}
fn running(name: &str) -> bool { quiet("tasklist", &["/FI", &format!("IMAGENAME eq {name}"), "/NH"]).contains(name) }
fn gone(name: &str) -> bool { (0..60).any(|_| { let r = running(name); if r { sleep(Duration::from_millis(250)) } !r }) }

/// Closes Seelen and Vitral Glass, does the work and opens Seelen again, whatever happened.
fn work(put: bool) -> Result<(), String> {
    let app = PathBuf::from(reg(HKEY_LOCAL_MACHINE, SEELEN, w!("InstallLocation")).or_else(|| reg(HKEY_CURRENT_USER, SEELEN, w!("InstallLocation"))).filter(|p| Path::new(p).join("seelen-ui.exe").exists()).ok_or(t(
        "No encontré Seelen UI. Instálalo desde seelen.io (no desde Microsoft Store), ábrelo una vez y vuelve a intentarlo.",
        "Seelen UI was not found. Install it from seelen.io (not the Microsoft Store), open it once and try again."))?);
    let version = reg(HKEY_LOCAL_MACHINE, SEELEN, w!("DisplayVersion")).or_else(|| reg(HKEY_CURRENT_USER, SEELEN, w!("DisplayVersion"))).unwrap_or_default();
    let n: Vec<u32> = version.split(['.', '-', '+']).map_while(|v| v.parse().ok()).collect();
    if put && n.as_slice() < [2, 9].as_slice() { return Err(format!("{} ({version})", t("Vitral necesita Seelen UI 2.9 o más nuevo", "Vitral needs Seelen UI 2.9 or newer"))) }
    let (roaming, local) = (PathBuf::from(env::var_os("APPDATA").ok_or("APPDATA")?), PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?));
    let (dir, cache, home) = (roaming.join("com.seelen.seelen-ui"), local.join("com.seelen.seelen-ui"), local.join("Vitral"));
    if !dir.join("settings.json").exists() { return Err(t("Abre Seelen UI una vez antes de instalar Vitral.", "Open Seelen UI once before installing Vitral.").into()) }

    if running("seelen-ui.exe") {
        quiet(app.join("slu.exe"), &["quit"]);
        if !gone("seelen-ui.exe") { return Err(t("Seelen UI no se cerró. No se cambió nada; ciérralo e inténtalo de nuevo.", "Seelen UI did not close. Nothing was changed; close it and try again.").into()) }
    }
    quiet("taskkill", &["/F", "/IM", "vitral-glass.exe"]);
    gone("vitral-glass.exe");
    // it reads the screen without Windows' yellow border only from Windows 11 on
    let glass = reg(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber")).and_then(|b| b.parse::<u32>().ok()).unwrap_or(0) >= 22000;
    let exe = home.join("vitral-glass.exe");
    let done = (|| {
        if put {
            files::install(&dir, &cache, &home.join("backup"), glass)?;
            files::write(&home.join("THIRD-PARTY.md"), files::NOTICES)?;
            if glass {
                files::write(&exe, files::GLASS)?;
                let v = HSTRING::from(format!("\"{}\"", exe.display()));
                unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("VitralGlass"), REG_SZ.0, Some(v.as_ptr() as _), (v.len() as u32 + 1) * 2) }.ok().map_err(|e| e.to_string())?;
            }
        } else {
            files::uninstall(&dir, &home.join("backup"))?;
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("VitralGlass")) };
            if let Some(d) = env::var_os("PROGRAMDATA").map(|d| PathBuf::from(d).join("Vitral")) { // what Vitral Glass tells about Spotify
                for f in ["song.svg", "song.new"] { let _ = std::fs::remove_file(d.join(f)); }
                let _ = std::fs::remove_dir(d); // only when empty
            }
            if home.exists() { std::fs::remove_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))? }
        }
        Ok(())
    })();
    let _ = Command::new("explorer.exe").arg(app.join("seelen-ui.exe")).spawn(); // through explorer: without this program's rights
    if put && exe.exists() { let _ = Command::new("explorer.exe").arg(&exe).spawn(); }
    done
}

/// The button pressed, by its place in `buttons`; None when it was closed.
fn ask(title: &str, text: &str, buttons: &[&str], icon: PCWSTR) -> Option<usize> {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let names: Vec<_> = buttons.iter().map(|b| HSTRING::from(*b)).collect();
    let list: Vec<_> = names.iter().enumerate().map(|(i, n)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: PCWSTR(n.as_ptr()) }).collect();
    let mut c = TASKDIALOGCONFIG { cbSize: size_of::<TASKDIALOGCONFIG>() as u32, dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT, pszWindowTitle: w!("Vitral"), pszMainInstruction: PCWSTR(title.as_ptr()), pszContent: PCWSTR(text.as_ptr()), cButtons: list.len() as u32, pButtons: list.as_ptr(), ..Default::default() };
    c.dwCommonButtons = if buttons.is_empty() { TDCBF_OK_BUTTON } else { TDCBF_CANCEL_BUTTON };
    c.Anonymous1.pszMainIcon = icon;
    let mut got = 0;
    let r = unsafe { TaskDialogIndirect(&c, Some(&mut got), None, None) };
    if r.is_err() { unsafe { MessageBoxW(None, &text, &title, MB_OK) }; }
    Some(got).filter(|g| *g >= 100).map(|g| g as usize - 100)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let put = if args.iter().any(|a| a == "--install") { true } else if args.iter().any(|a| a == "--uninstall") { false } else {
        match ask(t("Vitral para Seelen UI", "Vitral for Seelen UI"), t(
            "Instala el tema, los widgets, el buscador y el vidrio en vivo.\n\nSeelen UI se cerrará y se abrirá de nuevo. Se guarda una copia de tu configuración: al desinstalar, vuelve a como estaba.\n\nEl vidrio necesita Windows 11 y se abre con Windows. La letra de las canciones se busca en lrclib.net y el clima, si lo activas, en open-meteo.com.",
            "Installs the theme, the widgets, the app search and the live glass.\n\nSeelen UI will close and open again. Your settings are backed up: uninstalling puts them back.\n\nThe glass needs Windows 11 and opens with Windows. Song lyrics come from lrclib.net and the weather, if you turn it on, from open-meteo.com."),
            &[t("Instalar", "Install"), t("Desinstalar", "Uninstall")], TD_INFORMATION_ICON) { Some(0) => true, Some(1) => false, _ => return }
    };
    match work(put) {
        Ok(()) if put => ask(t("Vitral quedó instalado", "Vitral is installed"), t(
            "Seelen UI se está abriendo. Te pedirá permiso la primera vez que uses algunas cosas, como abrir una app desde el buscador.\n\nTecla Windows: buscador. Clic derecho en un widget: quitarlo o agregar otros.",
            "Seelen UI is opening. It will ask for permission the first time you use some things, such as opening an app from the search.\n\nWindows key: search. Right click a widget: remove it or add others."), &[], TD_INFORMATION_ICON),
        Ok(()) => ask(t("Vitral se desinstaló", "Vitral was removed"), t("Tu configuración de Seelen UI volvió a como estaba.", "Your Seelen UI settings are back as they were."), &[], TD_INFORMATION_ICON),
        Err(e) => ask(t("No se pudo completar", "It could not be completed"), &e, &[], TD_ERROR_ICON),
    };
}

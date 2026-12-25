//! What changes in Seelen's folder. Seelen must be closed: it writes its settings again when it closes.
use serde_json::{json, Map, Value};
use std::{fs, io, path::Path};
include!(concat!(env!("OUT_DIR"), "/files.rs"));

type Done = Result<(), String>;
const THEME: &str = "@ifabi/vitral";
const BAR: &str = "data/seelen-fancy-toolbar/state.yml";
const DOCK: &str = "data/seelen-weg/state.yml";
const START: (&str, &str) = ("'@default/weg-start-menu'", "'@ifabi/vitral-launcher'");
const OPTIONS: [&str; 3] = ["dateFormat", "unstableOptimizations", "suspendOnGameMode"];
const TOUCHED: [&str; 4] = ["@seelen/fancy-toolbar", "@seelen/weg", "@seelen/apps-menu", "@seelen/weg-preview"];
const OFF_AT_FIRST: [&str; 2] = ["vitral-weather", "vitral-visualiser"]; // one needs the user's city, the other covers the bottom of the screen
const USER: &str = "- '@ifabi/vitral-user'";
const SYSTEM: &str = "@ifabi/vitral-system";
const LAYOUT: &str = "isReorderDisabled: true\nleft:\n- '@ifabi/vitral-user'\n- '@ifabi/vitral-system'\n- '@ifabi/vitral-media'\ncenter:\n- '@ifabi/vitral-clock'\nright:\n- '@seelen/tb-system-tray'\n- '@seelen/tb-notifications'\n- '@seelen/tb-network-popup'\n- '@seelen/tb-bluetooth-popup'\n- '@ifabi/vitral-volume'\n- '@ifabi/vitral-battery'\n- '@seelen/tb-quick-settings'\n";

fn at<T>(p: &Path, r: io::Result<T>) -> Result<T, String> { r.map_err(|e| format!("{}: {e}", p.display())) }
pub fn write(p: &Path, data: &[u8]) -> Done { // never leaves half a file
    let new = p.with_extension("vitral-new");
    at(p, fs::create_dir_all(p.parent().unwrap()))?;
    at(&new, fs::write(&new, data))?;
    at(p, fs::rename(&new, p))
}
fn settings(dir: &Path) -> Result<Map<String, Value>, String> {
    let p = dir.join("settings.json");
    match serde_json::from_str(at(&p, fs::read_to_string(&p))?.trim_start_matches('\u{feff}')) { Ok(Value::Object(m)) => Ok(m), Ok(_) => Err(format!("{}: not an object", p.display())), Err(e) => Err(format!("{}: {e}", p.display())) }
}
fn save(dir: &Path, s: Map<String, Value>) -> Done { write(&dir.join("settings.json"), serde_json::to_string_pretty(&s).unwrap().as_bytes()) }
/// The object under `key`, made when it is missing.
fn sub<'a>(m: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let v = m.entry(key).or_insert_with(|| json!({}));
    if !v.is_object() { *v = json!({}) }
    v.as_object_mut().unwrap()
}
fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? { let e = e?; let t = to.join(e.file_name()); if e.file_type()?.is_dir() { copy_dir(&e.path(), &t)? } else { fs::copy(e.path(), t)?; } }
    Ok(())
}
/// Our folders: "widgets/vitral-clock"...
fn folders() -> Vec<&'static str> {
    let mut v: Vec<_> = FILES.iter().map(|(f, _)| &f[..f.rfind('/').unwrap()]).collect();
    v.dedup();
    v
}

/// `dir` and `cache`: Seelen's folders in Roaming and Local. `backup` keeps what was there before the first install.
pub fn install(dir: &Path, cache: &Path, backup: &Path, glass: bool) -> Done {
    let mut s = settings(dir)?;
    let themes = s.get("activeThemes").and_then(Value::as_array).cloned().unwrap_or_default();
    let first = !themes.contains(&json!(THEME));
    if first {
        for f in ["settings.json", BAR, DOCK] { let (from, to) = (dir.join(f), backup.join(f)); if from.exists() { write(&to, &at(&from, fs::read(&from))?)? } }
    }
    let had_system = dir.join("plugins/vitral-system").exists();
    for f in folders() { let p = dir.join(f); if p.exists() { at(&p, fs::remove_dir_all(&p))? } }
    for (f, data) in FILES { write(&dir.join(f), data)? }

    s.insert("activeThemes".into(), json!(["@default/theme", THEME]));
    if first { s.insert("dateFormat".into(), json!("h:mm A | ddd D")); }
    // one process for every widget: far less memory. It uses another data folder; bring what other widgets had saved
    if s.insert("unstableOptimizations".into(), json!(true)) != Some(json!(true)) {
        let web = |n: &str| cache.join(n).join("EBWebView/Default/Local Storage");
        if web("gpu").exists() && !web("gpu-unstable").exists() { let _ = copy_dir(&web("gpu"), &web("gpu-unstable")); }
    }
    s.insert("suspendOnGameMode".into(), json!(false)); // it unloads the whole UI, and loads it again, around every full screen app
    let w = sub(&mut s, "byWidget");
    // the bar floats over maximised windows and waits 24 days before hiding; "Never" reserves a strip of the screen for the dock
    let set = |m: &mut Map<String, Value>, v: Value| m.extend(v.as_object().unwrap().clone());
    if first {
        set(sub(w, TOUCHED[0]), json!({ "enabled": true, "position": "Top", "itemSize": 20, "padding": 8, "margin": 10, "hideMode": "OnOverlap", "delayToHide": 2147483647 }));
        set(sub(w, TOUCHED[1]), json!({ "enabled": true, "position": "Bottom", "margin": 0, "showEndTask": true, "pinnedItemsVisibility": "Always", "temporalItemsVisibility": "All", "hideMode": "Never" }));
    }
    sub(w, TOUCHED[2]).insert("enabled".into(), json!(false)); // vitral-search takes its place; it indexes the whole Desktop at every start
    w.entry(TOUCHED[3]).or_insert_with(|| json!({ "enabled": false })); // the dock shows only the zoom and the name; turned on again, it stays on
    for f in folders() { if let Some(n) = f.strip_prefix("widgets/") { w.entry(format!("@ifabi/{n}")).or_insert_with(|| json!({ "enabled": !OFF_AT_FIRST.contains(&n) })); } }
    sub(sub(&mut s, "byTheme"), THEME).insert("--vitral-live-glass".into(), json!(if glass { "1" } else { "0" }));

    if first {
        write(&dir.join(BAR), LAYOUT.as_bytes())?;
        let p = dir.join(DOCK);
        if p.exists() { write(&p, at(&p, fs::read_to_string(&p))?.replace(START.0, START.1).as_bytes())? }
    }
    let p = dir.join(BAR);
    if !first && !had_system && p.exists() { // an older Vitral: add it once; if the user takes it off, it stays off
        let bar = at(&p, fs::read_to_string(&p))?;
        if !bar.contains(SYSTEM) { write(&p, bar.replacen(USER, &format!("{USER}\n- '{SYSTEM}'"), 1).as_bytes())? }
    }
    save(dir, s)
}

/// Undoes only what `install` changed: anything else the user set since then stays.
pub fn uninstall(dir: &Path, backup: &Path) -> Done {
    let (mut s, old) = (settings(dir)?, settings(backup).unwrap_or_default());
    fn back(now: &mut Map<String, Value>, old: Option<&Map<String, Value>>, key: &str) {
        match old.and_then(|o| o.get(key)) { Some(v) => { now.insert(key.into(), v.clone()); } None => { now.remove(key); } }
    }
    for k in OPTIONS { back(&mut s, Some(&old), k) }
    if let Some(v) = s.get_mut("activeThemes").and_then(Value::as_array_mut) { v.retain(|t| t != THEME) }
    // the themes the user had before, plus any added since
    if let Some(Value::Array(was)) = old.get("activeThemes") {
        let mut v = was.clone();
        for t in s.get("activeThemes").and_then(Value::as_array).into_iter().flatten() { if !v.contains(t) { v.push(t.clone()) } }
        s.insert("activeThemes".into(), json!(v));
    }
    for k in ["byWidget", "byTheme"] { sub(&mut s, k).retain(|id, _| !id.starts_with("@ifabi/vitral")) }
    let was = old.get("byWidget").and_then(Value::as_object);
    for k in TOUCHED { back(sub(&mut s, "byWidget"), was, k) }
    for (id, m) in sub(&mut s, "monitorsV3").iter_mut() { // the bar was switched off on the secondary screens
        let was = old.get("monitorsV3").and_then(|o| o.get(id)).and_then(|o| o.get("byWidget")).and_then(Value::as_object);
        if let Some(w) = m.get_mut("byWidget").and_then(Value::as_object_mut) { back(w, was, TOUCHED[0]); w.retain(|id, _| !id.starts_with("@ifabi/vitral")) }
    }
    let bar = dir.join(BAR);
    if backup.join(BAR).exists() { write(&bar, &at(&bar, fs::read(backup.join(BAR)))?)? } else if bar.exists() { at(&bar, fs::remove_file(&bar))? } // Seelen makes its own
    let p = dir.join(DOCK);
    if p.exists() { write(&p, at(&p, fs::read_to_string(&p))?.replace(START.1, START.0).as_bytes())? }
    save(dir, s)?;
    for f in folders() { let p = dir.join(f); if p.exists() { at(&p, fs::remove_dir_all(&p))? } }
    if backup.exists() { at(backup, fs::remove_dir_all(backup))? }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place(name: &str) -> std::path::PathBuf { let p = std::env::temp_dir().join(format!("vitral-setup-{name}-{}", std::process::id())); let _ = fs::remove_dir_all(&p); fs::create_dir_all(&p).unwrap(); p }
    fn text(p: &Path) -> String { fs::read_to_string(p).unwrap() }

    #[test]
    fn goes_in_and_comes_out() {
        let t = place("all"); let (d, c, b) = (t.join("s"), t.join("c"), t.join("b"));
        let before = json!({ "activeThemes": ["@default/theme", "@other/x"], "dateFormat": "HH:mm", "byWidget": { "@seelen/weg": { "enabled": true, "margin": 7 }, "@other/w": { "enabled": true } }, "byTheme": {}, "monitorsV3": { "A": { "byWidget": {} } }, "language": "es" });
        write(&d.join("settings.json"), before.to_string().as_bytes()).unwrap();
        write(&d.join(BAR), b"left: []\n").unwrap();
        write(&d.join(DOCK), b"left:\n- plugin: '@default/weg-start-menu'\n").unwrap();
        write(&c.join("gpu/EBWebView/Default/Local Storage/x"), b"1").unwrap();
        install(&d, &c, &b, true).unwrap();
        let s = Value::Object(settings(&d).unwrap());
        assert_eq!(s["byWidget"]["@seelen/apps-menu"]["enabled"], false);
        assert_eq!(s["byWidget"]["@seelen/weg-preview"]["enabled"], false);
        assert_eq!(s["byWidget"]["@ifabi/vitral-search"]["enabled"], true);
        assert_eq!(s["byWidget"]["@ifabi/vitral-weather"]["enabled"], false);
        assert_eq!(s["byTheme"][THEME]["--vitral-live-glass"], "1");
        assert!(d.join("widgets/vitral-search/index.js").exists() && c.join("gpu-unstable/EBWebView/Default/Local Storage/x").exists());
        assert!(text(&d.join(DOCK)).contains("vitral-launcher"));

        // the user changes things, then installs a newer version: nothing of theirs is lost, and the backup stays the first one
        let mut m = settings(&d).unwrap();
        sub(sub(&mut m, "byWidget"), "@ifabi/vitral-clock").insert("enabled".into(), json!(false));
        sub(sub(&mut m, "byWidget"), "@seelen/weg").insert("margin".into(), json!(3));
        sub(sub(sub(&mut m, "monitorsV3"), "A"), "byWidget").insert(TOUCHED[0].into(), json!({ "enabled": false }));
        m.insert("language".into(), json!("en"));
        save(&d, m).unwrap();
        write(&d.join(BAR), b"mine").unwrap();
        install(&d, &c, &b, true).unwrap();
        let s = Value::Object(settings(&d).unwrap());
        assert_eq!((&s["byWidget"]["@ifabi/vitral-clock"]["enabled"], &s["byWidget"]["@seelen/weg"]["margin"], text(&d.join(BAR)).as_str()), (&json!(false), &json!(3), "mine"));

        // from a version without the CPU and GPU module: it goes in beside the user's picture, once
        fs::remove_dir_all(d.join("plugins/vitral-system")).unwrap();
        write(&d.join(BAR), b"left:\n- '@ifabi/vitral-user'\n- 'x'\n").unwrap();
        install(&d, &c, &b, true).unwrap();
        assert_eq!(text(&d.join(BAR)), "left:\n- '@ifabi/vitral-user'\n- '@ifabi/vitral-system'\n- 'x'\n");
        write(&d.join(BAR), b"left:\n- '@ifabi/vitral-user'\n").unwrap();
        install(&d, &c, &b, true).unwrap();
        assert_eq!(text(&d.join(BAR)), "left:\n- '@ifabi/vitral-user'\n");

        uninstall(&d, &b).unwrap();
        let mut want = before.clone(); want["language"] = json!("en"); // changed since: stays
        assert_eq!(Value::Object(settings(&d).unwrap()), want);
        assert_eq!((text(&d.join(BAR)).as_str(), text(&d.join(DOCK)).contains("weg-start-menu")), ("left: []\n", true));
        assert!(!d.join("widgets/vitral-search").exists() && !d.join("themes/vitral").exists() && !b.exists());
        fs::remove_dir_all(t).unwrap();
    }
    #[test]
    fn a_new_seelen_without_layouts() {
        let t = place("new"); let (d, b) = (t.join("s"), t.join("b"));
        assert!(install(&d, &t, &b, false).is_err()); // never opened
        assert!(!d.join("themes").exists());
        write(&d.join("settings.json"), b"{}").unwrap();
        install(&d, &t, &b, false).unwrap();
        uninstall(&d, &b).unwrap();
        assert!(!d.join(BAR).exists());
        write(&d.join("settings.json"), b"{ broken").unwrap();
        assert!(install(&d, &t, &b, false).is_err() && text(&d.join("settings.json")) == "{ broken");
        fs::remove_dir_all(t).unwrap();
    }
}

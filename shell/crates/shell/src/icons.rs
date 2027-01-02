//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use vitral_platform::image::Pixels;
use vitral_platform::{apps, image};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// What Windows shows for a kind of file, by its ending; for folders, nothing follows.
pub const KIND: &str = "kind:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Pictures that came inside the program, for the first pages.
pub const SHOW: &str = "show:";

/// The wallpaper as it is now, for the settings. What follows only tells one from the next.
pub const NOW: &str = "now:";
/// What is on the desktop of one screen: `x,y,w,h`.
pub const SCREEN: &str = "screen:";
/// The same, as it looks through glass.
pub const SOFT: &str = "now:soft:";

/// Pictures of what the installer offers, by name.
const SHOWN: &[(&str, &[u8])] = &[
    ("ai", include_bytes!("../res/show/ai.jpg")),
    ("alttab", include_bytes!("../res/show/alttab.jpg")),
    ("alttab-glass", include_bytes!("../res/show/alttab-glass.jpg")),
    ("alttab-groups-en", include_bytes!("../res/show/alttab-groups-en.jpg")),
    ("alttab-groups-es", include_bytes!("../res/show/alttab-groups-es.jpg")),
    ("alttab-live", include_bytes!("../res/show/alttab-live.jpg")),
    ("app-claude", include_bytes!("../res/show/app-claude.png")),
    ("app-codex", include_bytes!("../res/show/app-codex.png")),
    ("app-discord", include_bytes!("../res/show/app-discord.png")),
    ("app-en", include_bytes!("../res/show/app-en.jpg")),
    ("app-es", include_bytes!("../res/show/app-es.jpg")),
    ("app-gemini", include_bytes!("../res/show/app-gemini.png")),
    ("app-orca", include_bytes!("../res/show/app-orca.png")),
    ("app-spotify", include_bytes!("../res/show/app-spotify.png")),
    ("auto", include_bytes!("../res/show/auto.jpg")),
    ("clips-en", include_bytes!("../res/show/clips-en.jpg")),
    ("clips-es", include_bytes!("../res/show/clips-es.jpg")),
    ("clock", include_bytes!("../res/show/clock.jpg")),
    ("cover", include_bytes!("../res/show/cover.jpg")),
    ("cpu", include_bytes!("../res/show/cpu.jpg")),
    ("dark", include_bytes!("../res/show/dark.jpg")),
    ("disk", include_bytes!("../res/show/disk.jpg")),
    ("fan", include_bytes!("../res/show/fan.jpg")),
    ("files-en", include_bytes!("../res/show/files-en.jpg")),
    ("files-es", include_bytes!("../res/show/files-es.jpg")),
    ("files-none-en", include_bytes!("../res/show/files-none-en.jpg")),
    ("files-none-es", include_bytes!("../res/show/files-none-es.jpg")),
    ("github", include_bytes!("../res/show/github.jpg")),
    ("glass-frosted", include_bytes!("../res/show/glass-frosted.jpg")),
    ("glass-liquid", include_bytes!("../res/show/glass-liquid.jpg")),
    ("glass-live", include_bytes!("../res/show/glass-live.jpg")),
    ("glass-solid", include_bytes!("../res/show/glass-solid.jpg")),
    ("glass-wallpaper", include_bytes!("../res/show/glass-wallpaper.jpg")),
    ("home-en", include_bytes!("../res/show/home-en.jpg")),
    ("home-es", include_bytes!("../res/show/home-es.jpg")),
    ("logo", include_bytes!("../res/show/logo.jpg")),
    ("light", include_bytes!("../res/show/light.jpg")),
    ("memory", include_bytes!("../res/show/memory.jpg")),
    ("menu-en", include_bytes!("../res/show/menu-en.jpg")),
    ("menu-es", include_bytes!("../res/show/menu-es.jpg")),
    ("messages", include_bytes!("../res/show/messages.jpg")),
    ("network", include_bytes!("../res/show/network.jpg")),
    ("news-discord-en", include_bytes!("../res/show/news-discord-en.jpg")),
    ("news-discord-es", include_bytes!("../res/show/news-discord-es.jpg")),
    ("news-share-en", include_bytes!("../res/show/news-share-en.jpg")),
    ("news-share-es", include_bytes!("../res/show/news-share-es.jpg")),
    ("news-tools-en", include_bytes!("../res/show/news-tools-en.jpg")),
    ("news-tools-es", include_bytes!("../res/show/news-tools-es.jpg")),
    ("news-keys", include_bytes!("../res/show/news-keys.jpg")),
    ("peek-en", include_bytes!("../res/show/peek-en.jpg")),
    ("peek-es", include_bytes!("../res/show/peek-es.jpg")),
    ("peek-none", include_bytes!("../res/show/peek-none.jpg")),
    ("pin", include_bytes!("../res/show/pin.jpg")),
    ("preview", include_bytes!("../res/show/preview.jpg")),
    ("quick-en", include_bytes!("../res/show/quick-en.jpg")),
    ("quick-es", include_bytes!("../res/show/quick-es.jpg")),
    ("screentime", include_bytes!("../res/show/screentime.jpg")),
    ("snap", include_bytes!("../res/show/snap.jpg")),
    ("song-classic", include_bytes!("../res/show/song-classic.jpg")),
    ("song-none", include_bytes!("../res/show/song-none.jpg")),
    ("song", include_bytes!("../res/show/song.jpg")),
    ("start-en", include_bytes!("../res/show/start-en.jpg")),
    ("start-es", include_bytes!("../res/show/start-es.jpg")),
    ("taskbar", include_bytes!("../res/show/taskbar.jpg")),
    ("tasks-en", include_bytes!("../res/show/tasks-en.jpg")),
    ("tasks-es", include_bytes!("../res/show/tasks-es.jpg")),
    ("tiles", include_bytes!("../res/show/tiles.jpg")),
    ("tiles-tall", include_bytes!("../res/show/tiles-tall.jpg")),
    ("volume", include_bytes!("../res/show/volume.jpg")),
    ("wheel", include_bytes!("../res/show/wheel.jpg")),
    ("wheel-actions-en", include_bytes!("../res/show/wheel-actions-en.jpg")),
    ("wheel-actions-es", include_bytes!("../res/show/wheel-actions-es.jpg")),
    ("wheel-convert", include_bytes!("../res/show/wheel-convert.jpg")),
    ("wheel-tools-en", include_bytes!("../res/show/wheel-tools-en.jpg")),
    ("wheel-tools-es", include_bytes!("../res/show/wheel-tools-es.jpg")),
    ("where-below", include_bytes!("../res/show/where-below.jpg")),
    ("win-alttab-en", include_bytes!("../res/show/win-alttab-en.jpg")),
    ("win-alttab-es", include_bytes!("../res/show/win-alttab-es.jpg")),
    ("win-clips-en", include_bytes!("../res/show/win-clips-en.jpg")),
    ("win-clips-es", include_bytes!("../res/show/win-clips-es.jpg")),
    ("win-menu-en", include_bytes!("../res/show/win-menu-en.jpg")),
    ("win-menu-es", include_bytes!("../res/show/win-menu-es.jpg")),
    ("win-messages-en", include_bytes!("../res/show/win-messages-en.jpg")),
    ("win-messages-es", include_bytes!("../res/show/win-messages-es.jpg")),
    ("win-start-en", include_bytes!("../res/show/win-start-en.jpg")),
    ("win-start-es", include_bytes!("../res/show/win-start-es.jpg")),
    ("win-taskbar-en", include_bytes!("../res/show/win-taskbar-en.jpg")),
    ("win-taskbar-es", include_bytes!("../res/show/win-taskbar-es.jpg")),
    ("win-tasks-en", include_bytes!("../res/show/win-tasks-en.jpg")),
    ("win-tasks-es", include_bytes!("../res/show/win-tasks-es.jpg")),
    ("win-volume-en", include_bytes!("../res/show/win-volume-en.jpg")),
    ("win-volume-es", include_bytes!("../res/show/win-volume-es.jpg")),
];

/// Whether there is such a picture in the program.
pub fn comes_with(pic: &str) -> bool {
    SHOWN.iter().any(|s| s.0 == pic)
}
/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix(SHOW) {
        return image::decode(SHOWN.iter().find(|s| s.0 == p)?.1, 1400).ok();
    }
    if key.starts_with(NOW) {
        let p = vitral_platform::wallpaper::main_view(1120, 630).ok()?;
        if !key.starts_with(SOFT) {
            return Some(p);
        }
        let mut p = p.shrink(160, 90);
        p.blur(4);
        return Some(p);
    }
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    // Covers of the songs to come, and who is in the call; nowhere else is anything asked for a picture.
    if ["https://i.scdn.co/", "https://cdn.discordapp.com/avatars/"].iter().any(|a| key.starts_with(a)) {
        return image::decode(&vitral_platform::web::fetch(key, 1 << 20, |_| {}).ok()?, 96).ok();
    }
    if let Some(p) = key.strip_prefix(SCREEN) {
        let v: Vec<i32> = p.split(',').filter_map(|n| n.parse().ok()).collect();
        let &[x, y, w, h] = &v[..] else { return None };
        return vitral_platform::wallpaper::small((x, y, w, h), 320, 180).ok();
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(ext) = key.strip_prefix(KIND) {
        return apps::kind_icon(ext);
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    apps::icon(key, SIZE.load(Relaxed)).or_else(|| apps::sender_icon(key))
}

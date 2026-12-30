//! The windows of the switcher by what they are for: what sort of program each one is, and what several programs have open together.
use crate::config::Kind;

/// A window: the id, name and file of its program, and its title. `put`: the group the user has put it in.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub id: &'a str,
    pub app: &'a str,
    pub exe: &'a str,
    pub title: &'a str,
    pub put: Option<&'a str>,
}

/// How a group is known in the settings. One that is about something has its name after a colon,
/// and one the user has made is a number after a plus.
pub fn key(k: Kind) -> &'static str {
    match k {
        Kind::Work => "work",
        Kind::Talk => "talk",
        Kind::Media => "media",
        Kind::System => "system",
        Kind::Other => "other",
    }
}
pub fn kind_of(group: &str) -> Option<Kind> {
    Kind::ALL.iter().copied().find(|k| key(*k) == group)
}

const TALK: &[&str] = &["whatsapp", "zapfast", "telegram", "discord", "slack", "teams", "signal", "messenger", "skype", "zoom", "outlook", "olk", "thunderbird", "mail", "correo", "element", "chat"];
const MEDIA: &[&str] = &["spotify", "spotifast", "music", "musica", "vlc", "mpv", "media", "multimedia", "itunes", "foobar2000", "tidal", "deezer", "video", "videos", "movies", "peliculas", "netflix", "youtube", "photos", "fotos"];
const SYSTEM: &[&str] = &["explorer", "explorador", "arke", "files", "archivos", "settings", "configuracion", "taskmgr", "vitral", "regedit", "control", "mmc", "totalcmd64"];
const WORK: &[&str] = &[
    "code", "cursor", "windsurf", "zed", "devenv", "idea64", "pycharm64", "webstorm64", "rustrover64", "clion64", "studio64", "sublime", "terminal", "windowsterminal", "powershell", "pwsh", "cmd", "wezterm", "alacritty", "word",
    "winword", "excel", "powerpoint", "powerpnt", "onenote", "acrobat", "sumatrapdf", "libreoffice", "soffice", "notepad", "notes", "obsidian", "notion", "figma", "blender", "photoshop", "illustrator", "gimp", "inkscape", "orca", "t3",
    "claude", "codex", "chatgpt", "github", "postman", "docker", "brave", "chrome", "msedge", "edge", "firefox", "opera", "vivaldi", "zen", "arc",
];

/// Two keys mean the same group if they are the same folded.
pub fn folded(s: &str) -> String {
    s.chars().map(crate::search::fold).collect()
}
/// By the words in the name and the file of a program. One that is not known is not guessed at.
pub fn kind(app: &str, exe: &str) -> Kind {
    let stem = exe.rsplit(['\\', '/']).next().unwrap_or("");
    let stem = folded(stem);
    let name = folded(app);
    let has = |list: &[&str]| [&name, stem.strip_suffix(".exe").unwrap_or(&stem)].iter().any(|s| s.split(|c: char| !c.is_alphanumeric()).any(|w| list.contains(&w)));
    [(TALK, Kind::Talk), (MEDIA, Kind::Media), (SYSTEM, Kind::System), (WORK, Kind::Work)].into_iter().find(|(l, _)| has(l)).map_or(Kind::Other, |f| f.1)
}

/// What a title is about, without the name of the program at its end: `fan.rs - vitral - Code` is about `fan.rs` and `vitral`.
fn about(title: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = [" - ", " – ", " — ", " · ", " | "].iter().fold(vec![title], |v, by| v.iter().flat_map(|s| s.split(by)).collect());
    if parts.len() > 1 {
        parts.pop();
    }
    let last = |s: &str| s.trim().rsplit(['/', '\\']).next().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).len()).unwrap_or(0);
    parts.into_iter().filter(|s| last(s) > 2).map(|s| s.trim().rsplit(['/', '\\']).next().unwrap_or(s).trim_matches(|c: char| !c.is_alphanumeric())).filter(|s| s.chars().any(char::is_alphabetic)).collect()
}

/// In groups, each with the places of its windows in `all`. Both keep the order of `all`.
pub fn arrange(all: &[Seen]) -> Vec<(String, Vec<usize>)> {
    let put = |w: &Seen| w.put.filter(|p| p.len() > 1 && p.starts_with([':', '+']) || kind_of(p).is_some()).map(str::to_string);
    let mut of: Vec<String> = all.iter().map(|w| put(w).unwrap_or_else(|| key(kind(w.app, w.exe)).into())).collect();
    // Talking and music go on beside any work. What the user has put somewhere stays there.
    let free = |i: usize, of: &[String]| put(&all[i]).is_none() && matches!(kind_of(&of[i]), Some(Kind::Work | Kind::System | Kind::Other));
    loop {
        let mut best: Option<(&str, Vec<usize>)> = None;
        for (i, w) in all.iter().enumerate().filter(|(i, _)| free(*i, &of)) {
            for word in about(w.title) {
                let same = |j: &usize| *j == i || about(all[*j].title).iter().any(|x| folded(x) == folded(word));
                let v: Vec<usize> = (0..all.len()).filter(|j| free(*j, &of)).filter(same).collect();
                // Two windows of one program called alike, as two new tabs are, say nothing.
                if v.iter().any(|j| all[*j].id != w.id) && best.as_ref().is_none_or(|b| v.len() > b.1.len()) {
                    best = Some((word, v));
                }
            }
        }
        let Some((word, v)) = best else { break };
        v.into_iter().for_each(|i| of[i] = format!(":{word}"));
    }
    let mut out: Vec<(String, Vec<usize>)> = vec![];
    for (i, l) in of.into_iter().enumerate() {
        match out.iter_mut().find(|g| folded(&g.0) == folded(&l)) {
            Some(g) => g.1.push(i),
            None => out.push((l, vec![i])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seen<'a>(app: &'a str, title: &'a str) -> Seen<'a> {
        Seen { id: app, app, exe: "", title, put: None }
    }
    #[test]
    fn programs_that_have_nothing_in_common() {
        let mut all = [
            seen("Orca", "Orca"),
            seen("Brave", "Feature request · Issue #1 · someone/vitral - Brave"),
            seen("ZapFast", "ZapFast"),
            Seen { id: "tasks", app: "", exe: r"C:\x\vitral-shell.exe", title: "Administrador de tareas", put: None },
            seen("Configuración", "Configuración"),
            seen("Discord", "Friends - Discord"),
            seen("Arke", "Inicio - Arke"),
            seen("Spotifast", "Spotifast"),
        ];
        assert_eq!(arrange(&all), [("work".into(), vec![0, 1]), ("talk".into(), vec![2, 5]), ("system".into(), vec![3, 4, 6]), ("media".into(), vec![7])]);
        // Put somewhere by hand; what is no group does not count.
        (all[0].put, all[1].put) = (Some("talk"), Some("nonsense"));
        assert_eq!(arrange(&all)[..2], [("talk".into(), vec![0, 2, 5]), ("work".into(), vec![1])]);
        all[1].put = Some("+1");
        assert_eq!(arrange(&all)[1], ("+1".into(), vec![1]));
    }
    #[test]
    fn a_project_brings_different_programs_together() {
        let mut all = [
            seen("Code", "● fan.rs - vitral - Visual Studio Code"),
            seen("Brave", "Issues · someone/Vitral - Brave"),
            seen("Word", "Thesis.docx - Word"),
            seen("Arke", r"C:\Users\me\Desktop\vitral - Arke"),
            seen("Discord", "vitral - Discord"),
            seen("Brave", "New tab - Brave"),
            seen("Brave", "New tab - Brave"),
        ];
        assert_eq!(arrange(&all), [(":vitral".into(), vec![0, 1, 3]), ("work".into(), vec![2, 5, 6]), ("talk".into(), vec![4])]);
        // One put there by hand joins them, and one taken out does not come back.
        (all[2].put, all[3].put) = (Some(":Vitral"), Some("system"));
        assert_eq!(arrange(&all), [(":vitral".into(), vec![0, 1, 2]), ("system".into(), vec![3]), ("talk".into(), vec![4]), ("work".into(), vec![5, 6])]);
    }
    #[test]
    fn nobody_is_lost_and_nobody_is_guessed_at() {
        assert_eq!(kind("Something Else", r"C:\game\wordle.exe"), Kind::Other);
        assert_eq!((kind("", r"C:\x\WINWORD.EXE"), kind("Música", ""), kind("Microsoft Teams", "")), (Kind::Work, Kind::Media, Kind::Talk));
        let all = [seen("", ""), seen("A", " - "), seen("B", "a/"), seen("C", "a/ - x - y"), seen("D", "x - y")];
        let mut v: Vec<usize> = arrange(&all).into_iter().flat_map(|g| g.1).collect();
        v.sort_unstable();
        assert_eq!(v, [0, 1, 2, 3, 4]);
        assert!(arrange(&[]).is_empty());
    }
}

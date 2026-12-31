//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where releases come from.
pub const REPO: &str = "1iFabi/vitral";
/// The file of a release that is the program: `vitral-shell-2.2.0.exe`. Up to 2.1.2 it had no number, and those
/// versions look for exactly that name.
fn is_program(name: &str, v: Version) -> bool {
    name == format!("vitral-shell-{v}.exe") || name == "vitral-shell.exe"
}
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    /// `0.2.0`, also with a `v` in front. A beta has more after that and is not for everybody, so it is none.
    pub fn parse(s: &str) -> Option<Version> {
        let mut n = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(v)
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<Note>,
    /// Where the program can be fetched, and the same for somebody who has signed in.
    pub url: String,
    pub api: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    pub page: String,
}
impl Release {
    /// What changed in it, in the language of the user if the notes have it, and nothing on how to install it.
    pub fn changes(&self) -> &[Note] {
        self.changes_in(crate::i18n::spanish())
    }
    fn changes_in(&self, spanish: bool) -> &[Note] {
        let all = &self.notes[..];
        let head = |from: usize, is: &dyn Fn(&str) -> bool| all[from..].iter().position(|n| matches!(n, Note::Head(t) if is(t))).map(|i| from + i);
        let part = match head(0, &|t| t == SPANISH).filter(|_| spanish) {
            Some(i) => &all[i + 1..head(i + 1, &|_| true).unwrap_or(all.len())],
            None => &all[..head(0, &|t| t == SPANISH || t.starts_with("Install")).unwrap_or(all.len())],
        };
        // The words after the list are about the file.
        let end = part.iter().rposition(|n| matches!(n, Note::Item(_))).map_or(part.len(), |i| i + 1);
        &part[..end]
    }
}
/// The part of the notes that says it all again in Spanish.
const SPANISH: &str = "En español";

/// The answer of `/repos/…/releases/latest`. A release that lacks anything needed to check the file is none.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if ["draft", "prerelease"].iter().any(|k| v.get(k).and_then(Value::as_bool).unwrap_or(false)) {
        return None;
    }
    let version = Version::parse(&text(&v, "tag_name"))?;
    let file = v.get("assets")?.as_array()?.iter().find(|a| is_program(&text(a, "name"), version))?;
    let digest = text(file, "digest").to_lowercase();
    let r = Release {
        version,
        notes: notes(&text(&v, "body")),
        url: text(file, "browser_download_url"),
        api: text(file, "url"),
        size: file.get("size")?.as_u64()?,
        sum: digest.strip_prefix("sha256:")?.into(),
        page: text(&v, "html_url"),
    };
    let ours = r.url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
        && r.api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/"))
        && r.page.starts_with(&format!("https://github.com/{REPO}/releases/"));
    let whole = r.sum.len() == 64 && r.sum.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=LARGEST).contains(&r.size);
    (ours && whole).then_some(r)
}

/// The Markdown of a release as plain lines.
fn notes(md: &str) -> Vec<Note> {
    let mut v: Vec<Note> = vec![];
    // Whether the next line still belongs to the last one.
    let mut on = false;
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l.starts_with("<!--") {
            on = false;
        } else if l.starts_with('#') {
            v.push(Note::Head(plain(l.trim_start_matches('#'))));
            on = false;
        } else if let Some(t) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
            v.push(Note::Item(plain(t)));
            on = true;
        } else if let (true, Some(Note::Item(t) | Note::Text(t))) = (on, v.last_mut()) {
            *t = format!("{t} {}", plain(l));
        } else {
            v.push(Note::Text(plain(l)));
            on = true;
        }
    }
    v.retain(|n| !matches!(n, Note::Head(t) | Note::Item(t) | Note::Text(t) if t.is_empty()));
    v.truncate(60);
    v
}
/// Without the signs that make words stand out, and with links reduced to their words.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    out.replace(['*', '`'], "").trim().chars().take(400).collect()
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back.
    pub failed: String,
    /// What is new has not been looked at yet, nor skipped.
    pub owed: bool,
}
/// The version the pages about what is new tell of. Whoever comes from an older one sees them once.
const TOLD_OF: Version = Version(2, 4, 1);
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
impl Memory {
    /// Called once at every start: is there something to say about the version now running?
    pub fn begin(&mut self, own: Version) -> Option<News> {
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string()));
        self.owed = own >= TOLD_OF && (self.owed || was.is_some_and(|w| w < TOLD_OF));
        match std::mem::take(&mut self.failed) {
            f if !f.is_empty() => Some(News::Failed(f)),
            _ => was.filter(|w| *w < own).map(|_| News::Updated),
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.3.0", "draft": false, "prerelease": false, "html_url": "https://github.com/1iFabi/vitral/releases/tag/v0.3.0",
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with *some* `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": "vitral-shell.exe", "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": "https://api.github.com/repos/1iFabi/vitral/releases/assets/1",
                "browser_download_url": "https://github.com/1iFabi/vitral/releases/download/v0.3.0/vitral-shell.exe",
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert_eq!(v("v0.2.10"), Some(Version(0, 2, 10)));
        assert!(v("0.2.10") > v("0.2.9") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "0.3.0-beta", "1.+2.3", "1.2.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.size), (Version(0, 3, 0), 3_000_000));
        assert!(r.sum.starts_with("ba7816bf"));
        assert_eq!(r.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with some notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    #[test]
    fn only_what_changed_in_one_language() {
        let body = "Fixes.\n\n## Fixed\n- One\n\n## Install or update\nDownload it.\n\n## En español\nArreglos.\n- Uno\n- Dos\n\nPara instalar, ábrelo.\n\n## If Defender blocks it\n1. Check";
        let r = answer(|v| v["body"] = body.into()).unwrap();
        assert_eq!(r.changes_in(false), [Note::Text("Fixes.".into()), Note::Head("Fixed".into()), Note::Item("One".into())]);
        assert_eq!(r.changes_in(true), [Note::Text("Arreglos.".into()), Note::Item("Uno".into()), Note::Item("Dos".into())]);
        // Notes without that part are shown as they are.
        assert_eq!(answer(|_| {}).unwrap().changes_in(true).len(), 3);
    }
    #[test]
    fn the_file_has_the_number_of_the_release() {
        let named = |n: &str| answer(|v| v["assets"][0]["name"] = n.into()).is_some();
        assert!(named("vitral-shell-0.3.0.exe") && named("vitral-shell.exe"));
        assert!(!named("vitral-shell-0.2.0.exe") && !named("vitral-shell-0.3.0.zip"));
    }
    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = "smooth-arm64.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/1iFabi/vitral-shell/releases/download/v0.3.0/vitral-shell.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "http://github.com/1iFabi/vitral/releases/download/v0.3.0/vitral-shell.exe".into()), None);
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 2, 9)) && m.tell(Version(0, 3, 1)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        assert_eq!(m.begin(Version(0, 3, 0)), Some(News::Updated));
        assert_eq!(m.begin(Version(0, 3, 0)), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(Version(0, 2, 0)), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(Version(0, 2, 0)), None);
    }
}

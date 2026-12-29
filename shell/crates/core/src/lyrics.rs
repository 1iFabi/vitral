//! The words of a song, line by line, as lrclib.net gives them.
use crate::search::encode;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the start.
    pub at: f64,
    pub words: String,
}

/// Reads `[mm:ss.xx] words`; a line that is sung more than once may have several times.
pub fn parse(text: &str) -> Vec<Line> {
    let mut out = vec![];
    for row in text.lines() {
        let (mut rest, mut times) = (row.trim(), vec![]);
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some((Ok(m), Ok(s))) = tag.split_once(':').map(|(m, s)| (m.trim().parse::<u32>(), s.trim().parse::<f64>())) {
                if s.is_finite() {
                    times.push(m as f64 * 60.0 + s);
                }
            }
            rest = after.trim_start();
        }
        out.extend(times.into_iter().map(|at| Line { at, words: rest.to_string() }));
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}
/// The line that is being sung; `None` before the first.
pub fn at(lines: &[Line], t: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= t).checked_sub(1)
}
/// How long until the next one, if it still comes: a song stands still at its end (`end`; 0 = not known).
pub fn next(lines: &[Line], t: f64, end: f64) -> Option<f64> {
    lines.get(at(lines, t).map_or(0, |i| i + 1)).filter(|l| end <= 0.0 || l.at < end).map(|l| (l.at - t).max(0.0))
}

/// How much of line `i` is sung, 0–1, and how many seconds the rest takes. Only the start of each line is known, so
/// it goes evenly until the next one, or until its words have surely been sung when a long pause follows.
pub fn sung(lines: &[Line], i: usize, t: f64) -> (f32, f32) {
    let l = &lines[i];
    let gap = lines.get(i + 1).map_or(f64::MAX, |n| n.at - l.at);
    let long = gap.min(1.5 + l.words.chars().count() as f64 * 0.12).max(0.2);
    let done = ((t - l.at) / long).clamp(0.0, 1.0);
    (done as f32, ((1.0 - done) * long) as f32)
}

/// A browser's title can be that of any video.
pub fn sings(app: &str) -> bool {
    let app = app.to_lowercase();
    !["brave", "chrome", "edge", "firefox", "opera", "vivaldi", "browser"].iter().any(|b| app.contains(b))
}

const API: &str = "https://lrclib.net/api/";
/// Where this very recording would be.
pub fn exact(artist: &str, title: &str, seconds: f64) -> String {
    format!("{API}get?artist_name={}&track_name={}&duration={}", encode(artist), encode(title), seconds.round() as i64)
}
/// Where others of the same name are: without "(feat. X)" or "- Remastered", and with the first artist only.
pub fn similar(artist: &str, title: &str) -> String {
    let end = [title.find(['(', '[']), title.find(" -")].into_iter().flatten().min();
    let plain = end.map_or(title, |i| &title[..i]).trim();
    let first = artist.split([',', '&']).next().unwrap_or(artist).trim();
    format!("{API}search?artist_name={}&track_name={}", encode(first), encode(if plain.is_empty() { title } else { plain }))
}
/// The lines in an answer to either: one song, or a list of which the one closest in length counts.
pub fn read(json: &str, seconds: f64) -> Vec<Line> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let words = |v: &serde_json::Value| v["syncedLyrics"].as_str().map(parse).unwrap_or_default();
    let Some(all) = v.as_array() else { return words(&v) };
    let off = |v: &serde_json::Value| (v["duration"].as_f64().unwrap_or(f64::MAX) - seconds).abs();
    all.iter().filter(|v| off(v) < 4.0 && v["syncedLyrics"].is_string()).min_by(|a, b| off(a).total_cmp(&off(b))).map(words).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_lines_in_time() {
        let l = parse("[ar: Somebody]\n[00:10.50] one\n[00:05.00][01:02.5] two\n[00:20.00]\nno time");
        assert_eq!(l.iter().map(|l| (l.at, l.words.as_str())).collect::<Vec<_>>(), [(5.0, "two"), (10.5, "one"), (20.0, ""), (62.5, "two")]);
        assert_eq!((at(&l, 4.9), at(&l, 5.0), at(&l, 11.0), at(&l, 999.0)), (None, Some(0), Some(1), Some(3)));
        assert_eq!(at(&[], 3.0), None);
        // A line after the end never comes, and must not be waited for over and over.
        assert_eq!((next(&l, 60.0, 0.0), next(&l, 60.0, 62.0), next(&l, 6.5, 62.0), next(&l, 63.0, 0.0)), (Some(2.5), None, Some(4.0), None));
    }
    #[test]
    fn a_line_fills_until_the_next_or_its_own_end() {
        let l = parse("[00:10.00] four\n[00:11.00] a line before a long pause\n[00:59.00] end");
        assert_eq!(sung(&l, 0, 10.5), (0.5, 0.5));
        assert_eq!((sung(&l, 0, 9.0).0, sung(&l, 0, 99.0)), (0.0, (1.0, 0.0)));
        assert!(sung(&l, 1, 20.0) == (1.0, 0.0) && sung(&l, 2, 59.0).1 < 3.0);
    }
    #[test]
    fn takes_the_recording_of_the_same_length() {
        let list = r#"[{"duration":200,"syncedLyrics":"[00:01.00] far"},{"duration":181.5,"syncedLyrics":"[00:01.00] near"},{"duration":180,"syncedLyrics":null}]"#;
        assert_eq!(read(list, 180.0)[0].words, "near");
        assert!(read(list, 100.0).is_empty() && read("oops", 1.0).is_empty());
        assert_eq!(read(r#"{"duration":9,"syncedLyrics":"[00:01.00] this"}"#, 180.0)[0].words, "this");
    }
    #[test]
    fn asks_for_the_plain_name() {
        assert!(similar("A & B", "Song (feat. C) - Live").ends_with("search?artist_name=A&track_name=Song"));
        assert!(similar("A", "Anti-Hero").ends_with("track_name=Anti-Hero"));
        assert!(similar("A", "(Intro)").ends_with("track_name=%28Intro%29"));
        assert!(exact("A", "x", 180.4).ends_with("duration=180"));
        assert!(sings("Spotify.exe") && !sings("MSEdge") && !sings("Brave"));
    }
}

//! The songs that were heard on this computer, the last one first.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// Whatever played it, as Windows calls it.
    pub app: String,
    /// When, in seconds of UTC.
    pub at: i64,
}

/// So long it has to play to count.
pub const SECONDS: u64 = 30;
const KEPT: usize = 100;

/// A song heard again moves to the top.
pub fn add(all: &mut Vec<Song>, song: Song) {
    all.retain(|s| (&s.title, &s.artist) != (&song.title, &song.artist));
    all.insert(0, song);
    all.truncate(KEPT);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_song_once_the_last_first() {
        let song = |t: &str, at| Song { title: t.into(), artist: "A".into(), app: "Spotify.exe".into(), at };
        let mut v = vec![];
        for i in 0..150 {
            add(&mut v, song(&i.to_string(), i));
        }
        add(&mut v, song("120", 999));
        assert_eq!((v.len(), v[0].at, v[1].title.as_str()), (KEPT, 999, "149"));
        assert_eq!(v.iter().filter(|s| s.title == "120").count(), 1);
    }
}

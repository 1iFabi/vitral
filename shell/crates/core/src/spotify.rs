//! What Spotify's own service says about the songs to come.
use serde_json::Value;

/// A song that is still to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    pub uri: String,
    pub title: String,
    pub artist: String,
    /// The address of a small picture; may be empty.
    pub cover: String,
    pub seconds: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub access: String,
    /// Only when there is a new one.
    pub refresh: Option<String>,
    pub seconds: u64,
}

/// Does this player, as Windows calls it, play what is on Spotify? Its own program does, and Spotifast.
pub fn plays_it(app: &str) -> bool {
    let app = app.to_lowercase();
    app.contains("spotify") || app.contains("spotifast")
}
fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}
fn item(v: &Value) -> Option<Next> {
    let uri = v["uri"].as_str()?.to_string();
    let artists: Vec<&str> = v["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect();
    let artist = if artists.is_empty() { text(&v["show"], "name") } else { artists.join(", ") };
    let album = [&v["album"]["images"], &v["images"]].into_iter().find_map(|i| i.as_array()).into_iter().flatten();
    // The smallest that is still sharp; the oldest answers do not say how large they are.
    let cover = album.min_by_key(|i| match i["width"].as_i64().unwrap_or(999) {
        w if w < 60 => 1000 - w,
        w => w,
    });
    Some(Next { uri, title: text(v, "name"), artist, cover: cover.map(|c| text(c, "url")).unwrap_or_default(), seconds: v["duration_ms"].as_i64().unwrap_or(0) / 1000 })
}

/// The songs to come, or `None` if that is not an answer to it.
pub fn queue(json: &str) -> Option<Vec<Next>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let all: Vec<Next> = v["queue"].as_array()?.iter().filter_map(item).collect();
    // With nothing to come, it repeats the song that plays.
    let now = v["currently_playing"]["uri"].as_str().unwrap_or_default();
    Some(if all.iter().all(|n| n.uri == now) { vec![] } else { all })
}
pub fn tokens(json: &str) -> Option<Tokens> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some(Tokens { access: v["access_token"].as_str()?.into(), refresh: v["refresh_token"].as_str().map(Into::into), seconds: v["expires_in"].as_u64().unwrap_or(3600) })
}
/// How often to go on to reach that song: it may have moved up since the list was read.
pub fn steps(queue: &[Next], uri: &str, at: usize) -> Option<usize> {
    let there: Vec<usize> = queue.iter().enumerate().filter(|n| n.1.uri == uri).map(|n| n.0).collect();
    there.into_iter().min_by_key(|n| n.abs_diff(at)).map(|n| n + 1)
}
/// What to ask for so that this song plays at once, best first: from where it already plays, so that everything after
/// it stays, or else the rest of the list as it is known. `player`: what Spotify says about itself.
pub fn jump(player: &str, queue: &[Next], uri: &str, at: usize) -> Vec<String> {
    let from: Value = serde_json::from_str(player).unwrap_or_default();
    let mut out = vec![];
    let place = from["context"]["uri"].as_str().unwrap_or_default();
    // Only in these can a song be named.
    if matches!(from["context"]["type"].as_str(), Some("album" | "playlist")) && !place.is_empty() {
        out.push(serde_json::json!({ "context_uri": place, "offset": { "uri": uri } }).to_string());
    }
    if let Some(n) = steps(queue, uri, at) {
        let rest: Vec<&str> = queue[n - 1..].iter().map(|s| s.uri.as_str()).collect();
        out.push(serde_json::json!({ "uris": rest }).to_string());
    }
    out
}
/// This song now, and then what was to come anyway.
pub fn before(uri: &str, queue: &[Next]) -> String {
    let all: Vec<&str> = std::iter::once(uri).chain(queue.iter().map(|s| s.uri.as_str()).filter(|u| *u != uri)).collect();
    serde_json::json!({ "uris": all }).to_string()
}
/// The song of that name among what a search has found, and no other one.
pub fn found(json: &str, title: &str, artist: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    let (title, artist) = (title.to_lowercase(), artist.to_lowercase());
    let same = |n: &Next| {
        let by = n.artist.to_lowercase();
        n.title.to_lowercase() == title && !by.is_empty() && (by.contains(&artist) || artist.contains(&by))
    };
    v["tracks"]["items"].as_array()?.iter().filter_map(item).find(same).map(|n| n.uri)
}
/// Where it can play when nothing plays anywhere: in Spotifast, else on a computer rather than anything else.
pub fn device(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    let all = v["devices"].as_array()?;
    let named = all.iter().find(|d| text(d, "name").to_lowercase().contains("spotifast"));
    named.or(all.iter().find(|d| d["type"] == "Computer")).or(all.first())?["id"].as_str().map(Into::into)
}
/// The song that plays now.
pub fn plays(json: &str) -> Option<String> {
    serde_json::from_str::<Value>(json).ok()?["item"]["uri"].as_str().map(Into::into)
}
/// The code in what the browser asks for after the user has said yes; `Err` if they said no.
/// `None`: not that request, or not one we have asked for.
pub fn answer(request: &str, state: &str) -> Option<Result<String, ()>> {
    let path = request.lines().next()?.strip_prefix("GET /callback?")?.split(' ').next()?;
    let get = |k: &str| path.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
    if state.is_empty() || get("state") != Some(state) {
        return None;
    }
    Some(get("code").map(Into::into).ok_or(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_comes_next() {
        let song = |id: &str| format!(r#"{{"uri":"spotify:track:{id}","name":"{id}","duration_ms":187000,"artists":[{{"name":"A"}},{{"name":"B"}}],"album":{{"images":[{{"url":"big","width":640}},{{"url":"small","width":64}}]}}}}"#);
        let q = |now: &str, v: &[&str]| queue(&format!(r#"{{"currently_playing":{},"queue":[{}]}}"#, song(now), v.iter().map(|s| song(s)).collect::<Vec<_>>().join(","))).unwrap();
        let v = q("x", &["y", "z", "y"]);
        assert_eq!(v[0], Next { uri: "spotify:track:y".into(), title: "y".into(), artist: "A, B".into(), cover: "small".into(), seconds: 187 });
        assert_eq!((steps(&v, "spotify:track:y", 0), steps(&v, "spotify:track:y", 2), steps(&v, "spotify:track:z", 2), steps(&v, "gone", 0)), (Some(1), Some(3), Some(2), None));
        assert!(q("x", &["x", "x"]).is_empty() && q("x", &[]).is_empty());
        assert!(queue(r#"{"error":{"status":401}}"#).is_none() && queue("<html>").is_none());
        // Straight to a song: in its playlist, or with what follows it.
        let list = r#"{"context":{"type":"playlist","uri":"spotify:playlist:p"}}"#;
        let v2 = jump(list, &v, "spotify:track:z", 1);
        assert_eq!(v2, [r#"{"context_uri":"spotify:playlist:p","offset":{"uri":"spotify:track:z"}}"#, r#"{"uris":["spotify:track:z","spotify:track:y"]}"#]);
        assert_eq!(jump(r#"{"context":{"type":"artist","uri":"a"}}"#, &v, "spotify:track:y", 0).len(), 1);
        assert!(jump("", &v, "gone", 0).is_empty());
        assert_eq!(plays(r#"{"item":{"uri":"u"}}"#).as_deref(), Some("u"));
        // One that was heard: in front of the others, and only if it is really that one.
        assert_eq!(before("spotify:track:z", &v), r#"{"uris":["spotify:track:z","spotify:track:y","spotify:track:y"]}"#);
        let hits = format!(r#"{{"tracks":{{"items":[{},{}]}}}}"#, song("Clarity (Live)"), song("Clarity"));
        assert_eq!(found(&hits, "clarity", "A").as_deref(), Some("spotify:track:Clarity"));
        assert_eq!(found(&hits, "Clarity", "A, B, C").as_deref(), Some("spotify:track:Clarity"));
        assert!(found(&hits, "Clarity", "Somebody").is_none() && found("{}", "Clarity", "A").is_none());
        assert_eq!(device(r#"{"devices":[{"id":"p","type":"Smartphone"},{"id":"c","type":"Computer"}]}"#).as_deref(), Some("c"));
        assert_eq!(device(r#"{"devices":[{"id":"c","type":"Computer","name":"PC"},{"id":"f","type":"Computer","name":"Spotifast"}]}"#).as_deref(), Some("f"));
        assert!(device(r#"{"devices":[]}"#).is_none());
        assert!(["Spotify.exe", "spotifast.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"].into_iter().all(plays_it) && !plays_it("MSEdge"));
        // A podcast has a show instead of artists.
        assert_eq!(queue(r#"{"queue":[{"uri":"e","name":"n","show":{"name":"s"},"images":[]}],"currently_playing":null}"#).unwrap()[0].artist, "s");
    }
    #[test]
    fn only_our_own_question_is_answered() {
        let ask = |s: &str| answer(s, "abc");
        assert_eq!(ask("GET /callback?code=XY&state=abc HTTP/1.1\r\nHost: x"), Some(Ok("XY".into())));
        assert_eq!(ask("GET /callback?error=access_denied&state=abc HTTP/1.1"), Some(Err(())));
        assert_eq!(ask("GET /callback?code=XY&state=other HTTP/1.1"), None);
        assert_eq!(ask("GET /callback?code=XY HTTP/1.1"), None);
        assert_eq!(ask("GET /favicon.ico HTTP/1.1"), None);
        assert_eq!(answer("GET /callback?code=XY&state= HTTP/1.1", ""), None);
        let t = tokens(r#"{"access_token":"a","expires_in":10}"#).unwrap();
        assert_eq!((t.access.as_str(), t.refresh, t.seconds), ("a", None, 10));
        assert!(tokens(r#"{"error":"invalid_grant"}"#).is_none());
    }
}

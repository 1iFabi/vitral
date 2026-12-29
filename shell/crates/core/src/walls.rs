//! Wallpapers of Wallhaven (https://wallhaven.cc/help/api): how to ask for them, and what it answers.
use crate::color::Color;
use serde_json::Value;

/// The only colours it can be asked for, apart from the greys.
const COLOURS: [&str; 24] = [
    "660000", "990000", "cc0000", "cc3333", "ea4c88", "993399", "663399", "333399", "0066cc", "0099cc", "66cccc", "77cc33", "669900", "336600", "666600", "999900", "cccc33", "ffff00", "ffcc33", "ff9900",
    "ff6600", "cc6633", "996633", "663300",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub id: String,
    /// The whole picture, and a small one.
    pub full: String,
    pub small: String,
    pub size: (u32, u32),
    pub bytes: usize,
    pub colour: Color,
}
impl Wall {
    pub fn file_name(&self) -> String {
        self.full.rsplit('/').next().unwrap_or_default().into()
    }
}

/// The one of its colours that is the nearest.
pub fn nearest(c: Color) -> &'static str {
    let (h, s, l) = c.hsl();
    if s < 0.12 {
        return if l < 0.3 { "424153" } else { "999999" };
    }
    let far = |k: &&&str| {
        let (kh, _, kl) = hex(k).hsl();
        let turn = (h - kh).abs();
        turn.min(360.0 - turn) / 60.0 + (l - kl).abs()
    };
    COLOURS.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
}
fn hex(s: &str) -> Color {
    Color::parse(&format!("#{}", s.trim_start_matches('#'))).unwrap_or(Color::BLACK)
}

/// The request for some of this colour, or of what these words say, or both. Only what anybody may see.
pub fn search(colour: Option<Color>, words: &str, page: u32, (w, h): (u32, u32)) -> String {
    let mut u = format!("https://wallhaven.cc/api/v1/search?categories=110&purity=100&ai_art_filter=1&atleast={w}x{h}&ratios={}", if h > w { "portrait" } else { "landscape" });
    let words = english(words);
    // By words, what suits them best comes first; by colour alone, what most people like.
    u += if words.is_empty() { "&sorting=favorites" } else { "&sorting=relevance" };
    if !words.is_empty() {
        u += &format!("&q={}", crate::search::encode(&words));
    }
    if let Some(c) = colour {
        u += &format!("&colors={}", nearest(c));
    }
    if page > 1 {
        u += &format!("&page={page}");
    }
    u
}
pub fn details(id: &str) -> String {
    format!("https://wallhaven.cc/api/v1/w/{id}")
}
fn plain(id: &str) -> bool {
    (1..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}
/// Which one a file on this computer is.
pub fn id_of(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?.strip_prefix("wallhaven-")?;
    let id = name.split_once('.').map_or(name, |n| n.0);
    plain(id).then(|| id.into())
}

fn wall(v: &Value) -> Option<Wall> {
    let id = v["id"].as_str().filter(|i| plain(i))?;
    let (full, small) = (v["path"].as_str()?, v["thumbs"]["large"].as_str()?);
    // It ends up as a file of the user: nothing but a picture from where they keep them.
    let name = full.strip_prefix("https://w.wallhaven.cc/")?.rsplit('/').next()?;
    let known = ["jpg", "jpeg", "png"].iter().any(|e| name == format!("wallhaven-{id}.{e}"));
    if !known || !small.starts_with("https://th.wallhaven.cc/") || v["purity"] != "sfw" {
        return None;
    }
    let colours: Vec<Color> = v["colors"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).map(hex).collect();
    // The first that reads as a colour.
    let colour = colours.iter().find(|c| c.hsl().1 > 0.15 && c.hsl().2 > 0.12).or(colours.first()).copied().unwrap_or(hex("424153"));
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as u32;
    Some(Wall { id: id.into(), full: full.into(), small: small.into(), size: (n("dimension_x"), n("dimension_y")), bytes: v["file_size"].as_u64().unwrap_or(0) as usize, colour })
}
/// What it found and on how many pages, or `None` if that is not an answer to it.
pub fn found(json: &str) -> Option<(Vec<Wall>, u32)> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some((v["data"].as_array()?.iter().filter_map(wall).collect(), v["meta"]["last_page"].as_u64().unwrap_or(1) as u32))
}
/// These, written so that `found` can read them again.
pub fn write(v: &[Wall]) -> String {
    let one = |w: &Wall| {
        let c = [w.colour.r, w.colour.g, w.colour.b].map(|x| (x * 255.0).round() as u8);
        serde_json::json!({"id": w.id, "purity": "sfw", "dimension_x": w.size.0, "dimension_y": w.size.1, "file_size": w.bytes,
            "colors": [format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])], "path": w.full, "thumbs": {"large": w.small}})
    };
    serde_json::json!({"data": v.iter().map(one).collect::<Vec<_>>()}).to_string()
}
/// What there is on it, the plainest words first; who drew it and where it is from say little about how it looks.
pub fn tags(json: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let mut all: Vec<(bool, String)> = v["data"]["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["purity"] == "sfw")
        .filter_map(|t| Some((t["category"].as_str().unwrap_or(""), t["name"].as_str()?)))
        .filter(|(kind, name)| *kind != "Artists" && !name.contains(['(', ':']) && name.len() < 24)
        .map(|(kind, name)| (!["Nature", "Plants", "Animals", "Landscapes", "Architecture", "Space", "Vehicles", "Cars & Motorcycles"].contains(&kind), name.to_lowercase()))
        .collect();
    all.sort_by_key(|t| t.0);
    all.into_iter().map(|t| t.1).collect()
}

/// Wallhaven only knows English words. shortcut: a list of what people look for in a wallpaper; other words go as they are.
const WORDS: &str = "luna moon|noche night|cielo sky|estrella star|ciudad city|lluvia rain|bosque forest|arbol tree|mar sea|oceano ocean|playa beach|agua water|lago lake|rio river|montaña mountain|nieve snow|invierno winter|otoño autumn|primavera spring|verano summer|flor flower|gato cat|perro dog|lobo wolf|zorro fox|dragon dragon|pajaro bird|auto car|carro car|coche car|moto motorcycle|tren train|avion airplane|barco boat|nave spaceship|espacio space|planeta planet|galaxia galaxy|sol sun|atardecer sunset|amanecer sunrise|nube cloud|niebla fog|tormenta storm|fuego fire|hielo ice|rojo red|azul blue|verde green|morado purple|violeta purple|rosado pink|rosa pink|naranjo orange|naranja orange|amarillo yellow|negro black|blanco white|oscuro dark|minimalista minimalism|minimo minimalism|paisaje landscape|naturaleza nature|chica girl|mujer woman|niña girl|chico boy|hombre man|guerrero warrior|espada sword|casa house|castillo castle|ruina ruins|puente bridge|calle street|camino road|desierto desert|isla island|cascada waterfall|juego video games|videojuego video games|musica music|guitarra guitar|libro book|cafe coffee|japon japan|arte digital art|abstracto abstract|neon neon|futuro futuristic|robot robot|samurai samurai|soledad alone|solo alone|tranquilo calm";
fn english(words: &str) -> String {
    let bare = |s: &str| s.to_lowercase().chars().map(|c| match c { 'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' | 'ü' => 'u', c => c }).collect::<String>();
    let one = |w: &str| {
        let b = bare(w);
        let known = |b: &str| WORDS.split('|').filter_map(|p| p.split_once(' ')).find(|p| p.0 == b).map(|p| p.1);
        known(&b).or_else(|| known(b.strip_suffix("es")?)).or_else(|| known(b.strip_suffix('s')?)).map_or(w.to_string(), Into::into)
    };
    words.split_whitespace().filter(|w| !["de", "del", "la", "el", "en", "con", "y", "los", "las"].contains(w)).map(one).collect::<Vec<_>>().join(" ")
}

/// One of Wallpaper Engine's that is on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    /// Its project.json, which is what Wallpaper Engine wants to be told.
    pub project: String,
    pub title: String,
    /// A small picture of it, mostly square.
    pub picture: String,
    /// The film, if it is one.
    pub film: Option<String>,
    tags: String,
}
impl Live {
    /// `dir`: where its project.json is, which says `json`. Strangers wrote it. Only what anybody may see, and nothing
    /// that is a program.
    pub fn read(dir: &str, json: &str) -> Option<Live> {
        let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
        let file = |k: &str| {
            let n = v[k].as_str().filter(|n| !n.is_empty() && !n.contains(['/', '\\', ':']) && !n.contains(".."))?;
            Some(format!("{dir}\\{n}"))
        };
        let kind = v["type"].as_str()?.to_lowercase();
        if !["scene", "video", "web"].contains(&kind.as_str()) || v["contentrating"].as_str().is_some_and(|r| r != "Everyone") {
            return None;
        }
        let title: String = v["title"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(60).collect();
        let tags = v["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        Some(Live { project: format!("{dir}\\project.json"), title, picture: file("preview")?, film: file("file").filter(|_| kind == "video"), tags })
    }
    /// Is every one of these words in its name or its kind?
    pub fn is(&self, words: &str) -> bool {
        let all = format!("{} {}", self.title.to_lowercase(), self.tags);
        let english = english(words).to_lowercase();
        [words.to_lowercase(), english].iter().any(|w| w.split_whitespace().all(|w| all.contains(w)))
    }
}

/// What Wallpaper Engine is set to, from its config.json: the names of the places it draws on, which are screens or
/// groups of them, and the file of the first. `user`: who uses the computer.
pub fn selected(config: &str, user: &str) -> (Vec<String>, Option<String>) {
    let v: Value = serde_json::from_str(config.trim_start_matches('\u{feff}')).unwrap_or_default();
    let set = |u: &Value| u["general"]["wallpaperconfig"].as_object().map(|_| u["general"]["wallpaperconfig"].clone());
    let Some(c) = set(&v[user]).or_else(|| v.as_object()?.values().find_map(set)) else { return (vec![], None) };
    let groups = c["profile"]["groups"].as_object();
    let grouped = |name: &str| groups.into_iter().flat_map(|g| g.values()).any(|g| g["monitors"].as_array().is_some_and(|m| m.iter().any(|m| m == name)));
    // What a group was set to stays there when there is no such group any more.
    let single = c["selectedwallpapers"].as_object().into_iter().flat_map(|s| s.keys()).filter(|k| !k.starts_with("group_") && !grouped(k));
    // They end up in a command.
    let names: Vec<String> = groups.into_iter().flat_map(|g| g.keys()).chain(single).filter(|k| k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).cloned().collect();
    let file = names.iter().find_map(|n| c["selectedwallpapers"][n]["file"].as_str()).map(|f| f.replace('/', "\\"));
    (names, file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_animated_ones() {
        let j = r#"{"type":"Video","title":"Campfire\n PC","file":"a b.mp4","preview":"preview.gif","contentrating":"Everyone","tags":["Nature"]}"#;
        let l = Live::read(r"C:\w\1", &format!("\u{feff}{j}")).unwrap();
        assert_eq!((l.project.as_str(), l.title.as_str(), l.picture.as_str(), l.film.as_deref()), (r"C:\w\1\project.json", "Campfire PC", r"C:\w\1\preview.gif", Some(r"C:\w\1\a b.mp4")));
        assert!(l.is("camp") && l.is("NATURE fire") && l.is("naturaleza") && l.is("") && !l.is("camp cat"));
        assert_eq!(Live::read("d", &j.replace("Video", "scene")).unwrap().film, None);
        for (a, b) in [("Everyone", "Mature"), ("Video", "application"), ("preview.gif", "../x.gif"), ("preview.gif", "C:x.gif"), ("\"type\"", "\"kind\"")] {
            assert_eq!(Live::read("d", &j.replace(a, b)), None, "{b}");
        }
    }
    const ONE: &str = r##"{"data":[{"id":"1ky673","purity":"sfw","dimension_x":3840,"dimension_y":2160,"file_size":17005956,"colors":["#424153","#333399","#000000"],"path":"https://w.wallhaven.cc/full/1k/wallhaven-1ky673.png","thumbs":{"large":"https://th.wallhaven.cc/lg/1k/1ky673.jpg"}}],"meta":{"last_page":7}}"##;
    #[test]
    fn reads_what_it_found() {
        let (v, pages) = found(ONE).unwrap();
        assert_eq!((v.len(), pages, v[0].size, v[0].file_name().as_str()), (1, 7, (3840, 2160), "wallhaven-1ky673.png"));
        assert_eq!(v[0].colour, hex("333399"));
        assert_eq!(id_of(r"C:\Users\x\Pictures\Wallpapers\wallhaven-1ky673.png").as_deref(), Some("1ky673"));
        assert_eq!(id_of("wallhaven-..\\x.png"), None);
        assert_eq!(found("<html>"), None);
        assert_eq!(found(&write(&v)).unwrap().0, v);
    }
    #[test]
    fn takes_only_pictures_from_there_that_anybody_may_see() {
        for (a, b) in [("\"sfw\"", "\"sketchy\""), ("https://w.wallhaven.cc", "https://example.com"), (".png\"", ".exe\""), ("wallhaven-1ky673", "..%5Cx"), ("https://th.", "http://th.")] {
            assert!(found(&ONE.replacen(a, b, 1)).unwrap().0.is_empty(), "{b}");
        }
    }
    #[test]
    fn what_wallpaper_engine_is_set_to() {
        let j = |groups: &str, s: &str| format!(r#"{{"?installdirectory":"C:/w","me":{{"general":{{"wallpaperconfig":{{"profile":{{"groups":{groups}}},"selectedwallpapers":{s}}}}}}}}}"#);
        let chosen = r#"{"Monitor0":{"file":"C:/a.mp4"},"Monitor2":{"file":"C:/c.mp4"},"group_1":{"file":"C:/w/scene.pkg"}}"#;
        let of = |s: &[&str], f: &str| (s.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(f.to_string()));
        assert_eq!(selected(&j(r#"{"group_1":{"monitors":["Monitor0","Monitor1"]}}"#, chosen), "me"), of(&["group_1", "Monitor2"], r"C:\w\scene.pkg"));
        assert_eq!(selected(&j("{}", chosen), "somebody"), of(&["Monitor0", "Monitor2"], r"C:\a.mp4"));
        assert_eq!(selected(&j("{}", r#"{"a\" -x":{"file":"C:/a"}}"#), "me"), (vec![], None));
        assert_eq!((selected("[]", ""), selected("", "me")), ((vec![], None), (vec![], None)));
    }
    #[test]
    fn asks_in_its_own_words() {
        let u = search(Some(hex("0a1c40")), "", 1, (2560, 1440));
        assert!(u.contains("purity=100") && u.contains("colors=333399") || u.contains("colors=0066cc"), "{u}");
        assert!(u.contains("sorting=favorites") && !u.contains("&q="));
        assert_eq!(english("Lunas de la montaña azul y Totoro"), "moon mountain blue Totoro");
        assert!(search(None, "noche estrellas", 2, (1080, 1920)).ends_with("ratios=portrait&sorting=relevance&q=night%20star&page=2"));
        assert_eq!(nearest(hex("101010")), "424153");
        assert_eq!(nearest(hex("d01020")), "cc0000");
    }
    #[test]
    fn says_what_is_on_it() {
        let j = r#"{"data":{"tags":[{"name":"Moon (artist)","category":"Artists","purity":"sfw"},{"name":"digital art","category":"Other","purity":"sfw"},{"name":"Starry Night","category":"Nature","purity":"sfw"},{"name":"x","category":"Nature","purity":"nsfw"}]}}"#;
        assert_eq!(tags(j), ["starry night", "digital art"]);
        assert!(tags("no").is_empty());
    }
}

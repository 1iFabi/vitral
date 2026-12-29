//! The clocks, players and sound bars that come with a wallpaper of Wallpaper Engine, and how to begin without them.
//! It only notes what differs from how a wallpaper begins, so a clock that was turned off for somebody and that they
//! turn on again would leave no trace. A preset of its own kind begins with it off instead: then it notes the rest itself.
use serde_json::{json, Value};

/// Whole words that name one, and parts of words where words are not written apart.
const WORDS: &str = "clock time date hour hours calendar weather media music song spotify visualizer visualiser spectrum equalizer frequency launcher widget widgets reloj hora fecha calendario clima musica música visualizador horloge heure musique uhr uhrzeit datum musik relógio relogio data часы время дата музыка погода плеер";
const PARTS: [&str; 24] = [
    "audio bar", "audiobar", "app dock", "时钟", "時鐘", "时间", "時間", "日期", "星期", "天气", "天氣", "音频条", "音頻條", "音乐", "音樂", "媒体", "频谱", "可视化", "帧率", "组件", "時計", "日付", "시계", "날짜",
];
/// These say how one looks or behaves, or are about the scenery.
const NOT: [&str; 14] = ["12", "24", "format", "формат", "格式", "drag", "colo", "of day", "daytime", "reactive", "opacity", "size", "position", "cycle"];

/// Without the marks of a web page, which strangers put in for their looks.
fn bare(s: &str) -> String {
    let mut inside = false;
    s.chars().filter(|c| { inside = *c == '<' || inside && *c != '>'; !inside && *c != '>' }).collect::<String>().to_lowercase()
}
fn names_one(s: &str) -> bool {
    let s = bare(s);
    PARTS.iter().any(|p| s.contains(p)) || s.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && WORDS.split(' ').any(|k| k == w))
}
/// What the choice is called that shows none of them.
const NONE: &str = "off none hide hidden no disabled disable nothing invisible apagado desactivado ninguno ocultar oculto aus kein keine non aucun désactivé masquer nenhum desligado нет выкл выключено скрыть 关闭 關閉 关 無 无 隐藏 オフ なし 없음 끄기";

/// The setting that shows or hides this object, and at which of its choices it can be seen.
fn shown_by(o: &Value) -> Option<(&str, Option<&str>)> {
    let u = &o["visible"]["user"];
    u.as_str().map(|n| (n, None)).or_else(|| Some((u["name"].as_str()?, u["condition"].as_str())))
}
fn any_text(v: &Value, is: &dyn Fn(&str) -> bool) -> bool {
    match v {
        Value::String(s) => is(s),
        Value::Array(a) => a.iter().any(|v| any_text(v, is)),
        Value::Object(o) => o.values().any(|v| any_text(v, is)),
        _ => false,
    }
}
/// Is this object one, whatever its author calls it and in whichever language? Letters are; and nobody can show the
/// song or draw bars of sound without these of Wallpaper Engine's own names.
fn is_one(o: &Value) -> bool {
    let media = |s: &str| s.contains("$media") || ["Properties", "Thumbnail", "Playback", "Timeline", "Status"].iter().any(|k| s.contains(&format!("media{k}Changed")));
    let bars = |s: &str| {
        let s = s.to_lowercase();
        ["audio_bar", "audiobar", "audio bar", "visuali", "spectrum", "equaliz"].iter().any(|k| s.contains(k))
    };
    o.get("text").is_some() || any_text(o, &media) || o["effects"].as_array().into_iter().flatten().any(|e| e["file"].as_str().is_some_and(bars))
}
/// The settings of a wallpaper that show one now, and what to set each to so that it does not. `project`: its
/// project.json; `scene`: its scene.json, or nothing if it is a page of the web.
pub fn off(project: &Value, scene: &Value) -> Vec<(String, Value)> {
    let all: Vec<&Value> = scene["objects"].as_array().into_iter().flatten().collect();
    let ones: Vec<bool> = all.iter().map(|o| is_one(o)).collect();
    // It, or at least half of what hangs from it. Strangers may have hung things in a circle.
    let holds = |at: usize| {
        let mut within = vec![at];
        let mut i = 0;
        while i < within.len() {
            let id = &all[within[i]]["id"];
            if id.is_number() {
                let more: Vec<usize> = (0..all.len()).filter(|n| all[*n]["parent"] == *id && !within.contains(n)).collect();
                within.extend(more);
            }
            i += 1;
        }
        ones[at] || within.len() > 1 && within[1..].iter().filter(|n| ones[**n]).count() * 2 >= within.len() - 1
    };
    let one = |key: &str, p: &Value| -> Option<Value> {
        let label = p["text"].as_str().unwrap_or_default();
        let plain = bare(label);
        let to = match p["type"].as_str()? {
            "bool" if p["value"] == true || p["value"] == "true" => Value::Bool(false),
            "combo" => {
                let none = |c: &&Value| c["label"].as_str().is_some_and(|l| NONE.split(' ').any(|n| bare(l).trim() == n));
                p["options"].as_array()?.iter().find(none)?["value"].clone()
            }
            _ => return None,
        };
        if to == p["value"] || NOT.iter().any(|n| plain.contains(n)) {
            return None;
        }
        let its = |o: &Value| shown_by(o).is_some_and(|(k, at)| k == key && (at.is_none() || at == p["value"].as_str()));
        let mut its = (0..all.len()).filter(|n| its(all[*n]));
        let is = its.any(|n| holds(n) || all[n].get("particle").is_none() && names_one(all[n]["name"].as_str().unwrap_or_default()));
        (is || names_one(label) || names_one(key)).then_some(to)
    };
    project["general"]["properties"].as_object().into_iter().flatten().filter_map(|(k, p)| Some((k.clone(), one(k, p)?))).collect()
}
/// A preset of the wallpaper in the folder `id` that begins with these off. It is to lie in a folder of
/// `wallpaper_engine\projects\myprojects`, the only place of ours that its window lists.
pub fn preset(project: &Value, id: &str, off: &[(String, Value)]) -> String {
    let from = format!("../../../../workshop/content/431960/{id}");
    let mut p = json!({"title": format!("{} · Vitral", project["title"].as_str().unwrap_or(id)), "dependency": from,
        "preset": off.iter().cloned().collect::<serde_json::Map<_, _>>()});
    if let Some(small) = project["preview"].as_str().filter(|n| !n.contains(['/', '\\', ':'])) {
        p["preview"] = format!("../{from}/{small}").into();
    }
    p.to_string()
}
/// Has the user changed something of the wallpaper in this folder? `config`: Wallpaper Engine's config.json.
pub fn changed(config: &str, user: &str, folder: &str) -> bool {
    let v: Value = serde_json::from_str(config.trim_start_matches('\u{feff}')).unwrap_or_default();
    let within = format!("/{folder}/");
    let any = |u: &Value| u["wproperties"].as_object().into_iter().flatten().any(|(file, at)| file.replace('\\', "/").contains(&within) && at.as_object().is_some_and(|a| a.values().any(|p| p.as_object().is_some_and(|p| !p.is_empty()))));
    match v.get(user) {
        Some(u) => any(u),
        None => v.as_object().is_some_and(|all| all.values().any(any)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tells_them_from_the_scenery() {
        let b = |text: &str| json!({"type": "bool", "value": true, "text": text});
        let project = json!({"title": "A", "preview": "p.gif", "general": {"properties": {
            "enableday": b("Enable Day"), "clock": b("<b>Clock</b>"), "h": b("<a href='x/time'>24 Hour Format</a>"), "moon": b("Moon"), "cycle": b("Cycle Times"),
            "hide2b": b("Show/Hide 2B"), "np": b("音频响应-左"), "np1": b("音频条"), "stars": b("Audio Reactive"), "week1": b("x"), "u": b("<img src='http://a/time.png'>"),
            "rays": b("God Rays (off for more FPS)"), "music": {"type": "bool", "value": false, "text": "Music"}, "b1": {"type": "combo", "value": "1", "text": "字", "options": [{"label": "A", "value": "1"}, {"label": "关闭", "value": "0"}]},
            "sky": {"type": "combo", "value": "1", "text": "Sky", "options": [{"label": "A", "value": "1"}, {"label": "None", "value": "0"}]}, "q1": b("вид"), "q2": b("絵"), "q3": b("バー"),
            "timex": {"type": "slider", "value": true, "text": "Time"}}}});
        let scene = json!({"objects": [
            {"id": 1, "name": "D a y", "text": {"value": "x"}, "visible": {"user": "enableday", "value": true}},
            {"id": 2, "name": "2b", "image": "a", "visible": {"user": {"name": "hide2b"}, "value": true}},
            {"id": 3, "name": "Frequency 0", "image": "a", "visible": {"user": "np", "value": true}},
            {"id": 4, "name": "music stars", "particle": "a", "visible": {"user": "stars", "value": true}},
            {"id": 5, "name": "g", "visible": {"user": "week1", "value": true}}, {"id": 6, "parent": 5, "text": "Mon"}, {"id": 7, "parent": 7, "visible": true},
            {"id": 8, "text": "a", "visible": {"user": {"name": "b1", "condition": "1"}, "value": true}}, {"id": 9, "image": "a", "visible": {"user": {"name": "sky", "condition": "1"}, "value": true}},
            {"id": 10, "image": "a", "visible": {"user": "q1", "value": true}, "alpha": {"script": "export function mediaPlaybackChanged(e) {}"}},
            {"id": 11, "image": "a", "visible": {"user": "q2", "value": true}}, {"id": 12, "parent": 11, "image": "a"}, {"id": 13, "parent": 11, "image": "a"}, {"id": 14, "parent": 11, "text": "a"},
            {"id": 15, "image": "a", "visible": {"user": "q3", "value": true}, "effects": [{"file": "effects/workshop/1/Simple_Audio_Bars/effect.json"}]}]});
        let mut found = off(&project, &scene);
        found.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["b1", "clock", "enableday", "np", "np1", "q1", "q3", "week1"]);
        assert_eq!((&found[0].1, &found[1].1), (&json!("0"), &json!(false)));
        let p: Value = serde_json::from_str(&preset(&project, "77", &found)).unwrap();
        assert_eq!((p["preset"]["clock"].as_bool(), p["dependency"].as_str()), (Some(false), Some("../../../../workshop/content/431960/77")));
        assert_eq!(p["preview"], "../../../../../workshop/content/431960/77/p.gif");
        assert!(off(&Value::Null, &Value::Null).is_empty());
    }
    #[test]
    fn what_the_user_changed_is_theirs() {
        let c = r#"{"me":{"wproperties":{"C:/w/77/scene.pkg":{"group_1":{"clock":false}},"C:/w/78/scene.pkg":{"Monitor0":{}}}}}"#;
        assert!(changed(c, "me", "77") && changed(c, "somebody", "77"));
        assert!(!changed(c, "me", "78") && !changed(c, "me", "7") && !changed("no", "me", "77"));
    }
}

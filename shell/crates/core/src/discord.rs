//! What Discord's own program says about the call one is in, and what to ask it.
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// The address of a small picture; may be empty.
    pub face: String,
    pub muted: bool,
    /// Hears nobody; then nobody hears them either.
    pub deaf: bool,
    pub speaks: bool,
    /// Who began to speak later has the higher number; 0: not yet.
    pub turn: u32,
    /// How loud they are here: 1 is as they come, 2 the most.
    pub volume: f32,
    /// The user.
    pub me: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Call {
    /// Empty in a call that is not in a server.
    pub channel: String,
    pub server: String,
    pub people: Vec<Person>,
    /// The ids of those with a face on the bar, see `arrange`.
    pub front: Vec<String>,
    pub muted: bool,
    pub deaf: bool,
}
impl Call {
    /// This many have a face on the bar.
    pub const FACES: usize = 5;
    pub fn faces(&self) -> impl Iterator<Item = &Person> {
        self.front.iter().filter_map(|id| self.people.iter().find(|p| p.id == *id))
    }
    /// Whoever speaks has a face: that of the one who has been silent the longest. The rest stay where they are.
    pub fn arrange(&mut self) {
        let mut front = std::mem::take(&mut self.front);
        let others = self.others();
        front.retain(|id| others.iter().any(|p| p.id == *id));
        for p in &others {
            if front.contains(&p.id) {
                continue;
            }
            if front.len() < Self::FACES {
                front.push(p.id.clone());
            } else if p.speaks {
                let quiet = others.iter().filter(|o| !o.speaks && front.contains(&o.id)).min_by_key(|o| o.turn);
                if let Some(i) = quiet.and_then(|q| front.iter().position(|id| *id == q.id)) {
                    front[i] = p.id.clone();
                }
            }
        }
        self.front = front;
    }
    /// Who else is there.
    pub fn others(&self) -> Vec<&Person> {
        self.people.iter().filter(|p| !p.me).collect()
    }
    /// The user.
    pub fn own(&self) -> Option<&Person> {
        self.people.iter().find(|p| p.me)
    }
    /// Discord hears nobody who hears nothing.
    pub fn silent(&self) -> bool {
        self.muted || self.deaf
    }
}

/// Follows the conversation with Discord.
#[derive(Default)]
pub struct Talk {
    me: String,
    channel: String,
    guild: String,
    muted: bool,
    deaf: bool,
    pub call: Option<Call>,
}

const PEOPLE: [&str; 5] = ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE", "SPEAKING_START", "SPEAKING_STOP"];

pub fn ask(cmd: &str, args: Value) -> Value {
    json!({ "nonce": cmd, "cmd": cmd, "args": args })
}
fn follow(cmd: &str, what: &str, args: Value) -> Value {
    json!({ "nonce": cmd, "cmd": cmd, "evt": what, "args": args })
}
pub fn mute(on: bool) -> Value {
    // Who wants to be heard wants to hear as well.
    ask("SET_VOICE_SETTINGS", if on { json!({ "mute": true }) } else { json!({ "mute": false, "deaf": false }) })
}
pub fn deafen(on: bool) -> Value {
    ask("SET_VOICE_SETTINGS", json!({ "deaf": on }))
}
pub fn leave() -> Value {
    ask("SELECT_VOICE_CHANNEL", json!({ "channel_id": null }))
}
pub fn volume(id: &str, v: f32) -> Value {
    ask("SET_USER_VOICE_SETTINGS", json!({ "user_id": id, "volume": (v.clamp(0.0, 2.0) * 100.0).round() as u32 }))
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}
fn person(v: &Value, me: &str) -> Option<Person> {
    let (u, s) = (&v["user"], &v["voice_state"]);
    let id = text(u, "id");
    // Both become part of an address.
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let face = text(u, "avatar");
    let face = if plain(&id) && plain(&face) { format!("https://cdn.discordapp.com/avatars/{id}/{face}.png?size=64") } else { String::new() };
    let name = [text(v, "nick"), text(u, "global_name"), text(u, "username")].into_iter().find(|n| !n.is_empty())?;
    let yes = |k: &str| s[k] == true;
    Some(Person {
        me: id == me,
        id,
        name,
        face,
        muted: ["mute", "self_mute", "deaf", "self_deaf", "suppress"].into_iter().any(yes),
        deaf: yes("deaf") || yes("self_deaf"),
        speaks: false,
        turn: 0,
        volume: v["volume"].as_f64().unwrap_or(100.0) as f32 / 100.0,
    })
}

impl Talk {
    /// After Discord has let us in; `me`: whose Discord it is.
    pub fn begin(me: &str) -> (Talk, Vec<Value>) {
        let first = vec![
            follow("SUBSCRIBE", "VOICE_SETTINGS_UPDATE", json!({})),
            follow("SUBSCRIBE", "VOICE_CHANNEL_SELECT", json!({})),
            ask("GET_VOICE_SETTINGS", json!({})),
            ask("GET_SELECTED_VOICE_CHANNEL", json!({})),
        ];
        (Talk { me: me.into(), ..Default::default() }, first)
    }
    /// One message from Discord. What to ask next.
    pub fn hear(&mut self, v: &Value) -> Vec<Value> {
        let next = self.take(v);
        if let Some(c) = &mut self.call {
            c.arrange();
        }
        next
    }
    fn take(&mut self, v: &Value) -> Vec<Value> {
        let (d, evt) = (&v["data"], v["evt"].as_str().unwrap_or_default());
        if evt == "ERROR" {
            return vec![];
        }
        match (v["cmd"].as_str().unwrap_or_default(), evt) {
            ("DISPATCH", "VOICE_SETTINGS_UPDATE") | ("GET_VOICE_SETTINGS" | "SET_VOICE_SETTINGS", _) => {
                self.muted = d["mute"].as_bool().unwrap_or(self.muted);
                self.deaf = d["deaf"].as_bool().unwrap_or(self.deaf);
                if let Some(c) = &mut self.call {
                    (c.muted, c.deaf) = (self.muted, self.deaf);
                }
            }
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => {
                if d["channel_id"].is_string() {
                    return vec![ask("GET_SELECTED_VOICE_CHANNEL", json!({}))];
                }
                return self.enter(&Value::Null);
            }
            ("GET_SELECTED_VOICE_CHANNEL", _) => return self.enter(d),
            ("GET_GUILD", _) => {
                if let Some(c) = self.call.as_mut().filter(|_| d["id"] == *self.guild) {
                    c.server = text(d, "name");
                }
            }
            ("DISPATCH", "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE") => {
                if let (Some(c), Some(mut p)) = (&mut self.call, person(d, &self.me)) {
                    match c.people.iter_mut().find(|o| o.id == p.id) {
                        Some(o) => {
                            (p.speaks, p.turn) = (o.speaks && !p.muted, o.turn);
                            *o = p;
                        }
                        None => c.people.push(p),
                    }
                }
            }
            ("DISPATCH", "VOICE_STATE_DELETE") => {
                if let Some(c) = &mut self.call {
                    c.people.retain(|p| d["user"]["id"] != *p.id);
                }
            }
            ("DISPATCH", "SPEAKING_START" | "SPEAKING_STOP") => {
                // Somebody may still be speaking in the channel one has left.
                let here = d["channel_id"].as_str().is_none_or(|c| c == self.channel);
                let Some(c) = self.call.as_mut().filter(|_| here) else { return vec![] };
                let turn = c.people.iter().map(|p| p.turn).max().unwrap_or(0) + 1;
                if let Some(p) = c.people.iter_mut().find(|p| d["user_id"] == *p.id) {
                    p.speaks = evt == "SPEAKING_START";
                    if p.speaks {
                        p.turn = turn;
                    }
                }
            }
            _ => {}
        }
        vec![]
    }
    fn enter(&mut self, d: &Value) -> Vec<Value> {
        let id = text(d, "id");
        let mut out = vec![];
        if id != self.channel {
            for (cmd, id) in [("UNSUBSCRIBE", &self.channel), ("SUBSCRIBE", &id)] {
                if !id.is_empty() {
                    out.extend(PEOPLE.map(|e| follow(cmd, e, json!({ "channel_id": id }))));
                }
            }
            self.call = None;
        }
        self.channel = id;
        self.guild = text(d, "guild_id");
        if self.channel.is_empty() {
            return out;
        }
        let was = self.call.take().unwrap_or_default();
        let mut people: Vec<Person> = d["voice_states"].as_array().into_iter().flatten().filter_map(|v| person(v, &self.me)).collect();
        for p in &mut people {
            if let Some(o) = was.people.iter().find(|o| o.id == p.id) {
                (p.speaks, p.turn) = (o.speaks, o.turn);
            }
        }
        self.call = Some(Call { channel: text(d, "name"), server: was.server, people, front: was.front, muted: self.muted, deaf: self.deaf });
        if !self.guild.is_empty() {
            out.push(ask("GET_GUILD", json!({ "guild_id": self.guild })));
        }
        out
    }
}

/// How the program and Discord wrap what they say: what it is, how long, and the text.
pub fn wrap(kind: u32, v: &Value) -> Vec<u8> {
    let t = v.to_string();
    [&kind.to_le_bytes()[..], &(t.len() as u32).to_le_bytes(), t.as_bytes()].concat()
}
/// The first whole message of what has arrived so far, which it takes away. `Err`: that is not Discord.
pub fn unwrap(b: &mut Vec<u8>) -> Result<Option<(u32, Value)>, ()> {
    const MOST: usize = 8 << 20;
    let word = |i: usize| b.get(i..i + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    let (Some(kind), Some(n)) = (word(0), word(4)) else { return Ok(None) };
    let end = 8 + n as usize;
    if end > MOST {
        return Err(());
    }
    if b.len() < end {
        return Ok(None);
    }
    let v = serde_json::from_slice(&b[8..end]).map_err(|_| ())?;
    b.drain(..end);
    Ok(Some((kind, v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(id: &str, nick: &str, muted: bool) -> Value {
        json!({ "nick": nick, "volume": 150, "voice_state": { "mute": false, "self_mute": muted }, "user": { "id": id, "username": "u", "avatar": if id == "2" { json!("a_1f") } else { Value::Null } } })
    }
    fn event(evt: &str, data: Value) -> Value {
        json!({ "cmd": "DISPATCH", "evt": evt, "data": data })
    }
    fn channel(id: &str) -> Value {
        json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "evt": null, "data": { "id": id, "guild_id": "9", "name": "Sala", "voice_states": [state("1", "Ada", false), state("2", "Olek", true)] } })
    }
    #[test]
    fn a_call_from_beginning_to_end() {
        let (mut t, first) = Talk::begin("1");
        assert_eq!(first.len(), 4);
        assert!(t.hear(&json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "evt": null, "data": null })).is_empty() && t.call.is_none());
        t.hear(&json!({ "cmd": "GET_VOICE_SETTINGS", "evt": null, "data": { "mute": true, "deaf": false } }));
        assert_eq!(t.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": "5" })))[0]["cmd"], "GET_SELECTED_VOICE_CHANNEL");
        let next = t.hear(&channel("5"));
        assert_eq!((next.len(), &next[0]["cmd"], &next[5]["cmd"]), (6, &json!("SUBSCRIBE"), &json!("GET_GUILD")));
        t.hear(&json!({ "cmd": "GET_GUILD", "evt": null, "data": { "id": "9", "name": "Amigos" } }));
        let c = t.call.clone().unwrap();
        assert_eq!((c.channel.as_str(), c.server.as_str(), c.muted, c.silent()), ("Sala", "Amigos", true, true));
        assert_eq!(c.others().iter().map(|p| (p.name.as_str(), p.muted, p.volume)).collect::<Vec<_>>(), [("Olek", true, 1.5)]);
        assert!(c.others()[0].face.ends_with("/2/a_1f.png?size=64") && c.people[0].face.is_empty() && c.people[0].me);

        t.hear(&event("SPEAKING_START", json!({ "channel_id": "4", "user_id": "1" })));
        assert!(!t.call.as_ref().unwrap().people[0].speaks, "in another channel");
        t.hear(&event("SPEAKING_START", json!({ "channel_id": "5", "user_id": "1" })));
        t.hear(&event("VOICE_STATE_UPDATE", state("1", "Ada L", false)));
        t.hear(&event("VOICE_STATE_CREATE", state("3", "", false)));
        let c = t.call.clone().unwrap();
        assert_eq!((c.people[0].name.as_str(), c.people[0].speaks, c.people[2].name.as_str()), ("Ada L", true, "u"));
        t.hear(&event("VOICE_STATE_UPDATE", state("1", "Ada L", true)));
        assert!(!t.call.as_ref().unwrap().people[0].speaks, "muted in the middle of a word");
        let mut deaf = state("2", "Olek", false);
        deaf["voice_state"]["self_deaf"] = json!(true);
        t.hear(&event("VOICE_STATE_UPDATE", deaf));
        let c = t.call.as_ref().unwrap();
        assert_eq!(c.people.iter().map(|p| (p.muted, p.deaf)).collect::<Vec<_>>(), [(true, false), (true, true), (false, false)]);
        for id in ["2", "3"] {
            t.hear(&event("VOICE_STATE_DELETE", state(id, "", false)));
        }
        let c = t.call.as_ref().unwrap();
        assert!(c.others().is_empty() && c.front.is_empty() && c.own().is_some_and(|p| p.name == "Ada L"), "alone");

        // To another channel, and out.
        assert_eq!(t.hear(&channel("6")).iter().filter(|v| v["cmd"] == "UNSUBSCRIBE").count(), 5);
        let out = t.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": null })));
        assert!(out.len() == 5 && out.iter().all(|v| v["cmd"] == "UNSUBSCRIBE" && v["args"]["channel_id"] == "6") && t.call.is_none());
        t.hear(&event("VOICE_STATE_CREATE", state("3", "", false)));
        t.hear(&json!({ "cmd": "GET_GUILD", "evt": "ERROR", "data": { "code": 4000 } }));
        assert!(t.call.is_none());
    }
    #[test]
    fn a_full_channel() {
        let (mut t, _) = Talk::begin("1");
        let all: Vec<_> = (1..=25).map(|n| state(&n.to_string(), "x", false)).collect();
        t.hear(&json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "evt": null, "data": { "id": "5", "name": "Sala", "voice_states": all } }));
        let front = |t: &Talk| t.call.as_ref().unwrap().front.join(" ");
        assert_eq!((front(&t).as_str(), t.call.as_ref().unwrap().others().len()), ("2 3 4 5 6", 24));
        let mut say = |evt: &str, id: &str| {
            t.hear(&event(evt, json!({ "channel_id": "5", "user_id": id })));
            front(&t)
        };
        say("SPEAKING_START", "2");
        say("SPEAKING_STOP", "2");
        assert_eq!(say("SPEAKING_START", "20"), "2 20 4 5 6", "in the place of somebody who has said nothing");
        assert_eq!(say("SPEAKING_STOP", "20"), "2 20 4 5 6", "and stays there");
        assert_eq!(say("SPEAKING_START", "1"), "2 20 4 5 6", "the user has a place of their own");
        for id in ["21", "22", "23"] {
            say("SPEAKING_START", id);
        }
        assert_eq!(say("SPEAKING_START", "24"), "24 20 21 22 23", "2 spoke before 20");
        say("SPEAKING_START", "20");
        assert_eq!(say("SPEAKING_START", "25"), "24 20 21 22 23", "all of them speak");
        t.hear(&event("VOICE_STATE_DELETE", state("21", "", false)));
        assert_eq!(front(&t), "24 20 22 23 25", "25 still speaks, so the free place is theirs");
    }
    #[test]
    fn a_name_cannot_lead_elsewhere() {
        let mut v = state("2", "x", false);
        v["user"]["avatar"] = json!("../../evil?");
        assert_eq!(person(&v, "1").unwrap().face, "");
    }
    #[test]
    fn messages_come_in_pieces() {
        let whole = [wrap(1, &json!({ "a": "ñ" })), wrap(3, &json!(7))].concat();
        let mut b = whole[..10].to_vec();
        assert_eq!(unwrap(&mut b), Ok(None));
        b.extend(&whole[10..]);
        assert_eq!(unwrap(&mut b), Ok(Some((1, json!({ "a": "ñ" })))));
        assert_eq!(unwrap(&mut b), Ok(Some((3, json!(7)))));
        assert_eq!((unwrap(&mut b), b.len()), (Ok(None), 0));
        assert_eq!(unwrap(&mut b"GET / HTTP/1.1".to_vec()), Err(()));
    }
    #[test]
    fn what_is_asked() {
        assert_eq!(mute(false)["args"], json!({ "mute": false, "deaf": false }));
        assert_eq!(volume("2", 9.0)["args"], json!({ "user_id": "2", "volume": 200 }));
        assert!(leave()["args"]["channel_id"].is_null());
    }
}

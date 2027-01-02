//! What each fighter can do, from the named tables beside their models on the disc: the strikes of their three styles
//! (timing, damage, how to block them), their special moves, and the move list with its button strings. Written as
//! `fights.json`. Of the compiled scripts only numbers are read: the clips a move plays, how fast and until when, and
//! what its hit does.
//!
//! Inputs are written `2,2,b+1`: buttons 1 to 4, `T` the throw, `S` the change of style; f, b, u, d the directions.

use crate::effects::{cues, victory};
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::archive::{Pak, entries};
use ok_pak_common::builder::Vfs;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub fn word(b: &[u8], at: usize) -> Result<u32> {
    let bytes = b.get(at..at + 4).context("a fight table ends early")?;
    Ok(u32::from_le_bytes(bytes.try_into()?))
}

pub fn text(b: &[u8], at: usize) -> String {
    b.get(at..).unwrap_or_default().iter().take_while(|c| **c != 0).map(|c| char::from(*c)).collect()
}

pub struct Table {
    pub name: String,
    rows: usize,
    pub words: Vec<u32>,
}

/// A script's named tables, its strings, and its functions' names and words.
pub struct Script {
    pub tables: Vec<Table>,
    pub strings: Vec<u8>,
    pub functions: Vec<(String, Vec<u32>)>,
}

pub fn script(b: &[u8]) -> Result<Script> {
    let head = (0..8).map(|i| Ok(word(b, i * 4)? as usize)).collect::<Result<Vec<_>>>()?;
    let [functions, code, names, strings, types, _, tables, data] = head[..] else { unreachable!() };
    ensure!([functions, code, names, strings, types, tables, data].iter().all(|n| *n <= b.len()), "not a script");
    let symbols = 32 + functions * 12;
    let names_at = symbols + tables * 16;
    let strings_at = names_at + names;
    let data_at = strings_at + strings + types;
    let code_at = data_at + data;
    ensure!(code_at + code == b.len(), "not a script");
    let words = |from: usize, to: usize| (from..to).map(|i| word(b, i * 4)).collect::<Result<Vec<_>>>();
    ensure!(data_at.is_multiple_of(4) && code_at.is_multiple_of(4), "a script is not aligned");
    let mut rows = vec![];
    for i in 0..tables {
        let at = |n: usize| Ok::<_, anyhow::Error>(word(b, symbols + i * 16 + n * 4)? as usize);
        // Names and places count from one.
        rows.push((text(b, (names_at + at(0)?).saturating_sub(1)), at(2)?.saturating_sub(1), at(3)?));
    }
    let mut starts: Vec<usize> = rows.iter().map(|r| r.1).chain([data / 4]).collect();
    starts.sort();
    let mut out = Script { tables: vec![], strings: b[strings_at..strings_at + strings].to_vec(), functions: vec![] };
    for (name, from, rows) in rows {
        let to = starts.iter().copied().find(|s| *s > from).unwrap_or(from);
        out.tables.push(Table { name, rows, words: words(data_at / 4 + from, data_at / 4 + to)? });
    }
    let start = |i: usize| if i < functions { word(b, 32 + i * 12 + 4).map(|n| n as usize) } else { Ok(code / 4) };
    for i in 0..functions {
        let name = text(b, (names_at + word(b, 32 + i * 12)? as usize).saturating_sub(1));
        out.functions.push((name, words(code_at / 4 + start(i)?, code_at / 4 + start(i + 1)?)?));
    }
    Ok(out)
}

/// `hapkido_3to4up` as `3,u+4`. The strike that comes with a change of style, `moifah_entry_attack3`, is `S`.
fn keys(name: &str) -> Option<String> {
    fn steps(mut s: &str) -> Option<String> {
        let mut out = vec![];
        let entry = s.trim_start_matches('_').strip_prefix("entry");
        if let Some(rest) = entry {
            s = rest;
            if !s.contains("to") || s.contains("towards") && !s.replace("towards", "").contains("to") {
                return Some("S".into());
            }
        }
        loop {
            s = s.trim_start_matches('_');
            let button = s.chars().next().filter(|c| ('1'..='4').contains(c))?;
            s = s[1..].trim_start_matches('_');
            let mut step = button.to_string();
            for (word, key) in [("towards", 'f'), ("away", 'b'), ("up", 'u'), ("down", 'd')] {
                if let Some(rest) = s.strip_prefix(word) {
                    step = format!("{key}+{button}");
                    s = rest.trim_start_matches('_');
                    break;
                }
            }
            out.push(step);
            if s.is_empty() {
                break;
            }
            s = s.strip_prefix("to")?;
        }
        if entry.is_some() {
            out[0] = "S".into();
        }
        Some(out.join(","))
    }
    (0..name.len()).filter(|i| name[..*i].is_empty() || name[..*i].ends_with('_')).find_map(|i| steps(&name[i..]))
}

/// The move list's own letters for the buttons.
fn input(list: &str) -> String {
    list.chars()
        .map(|c| match c {
            'Y' => '1',
            'A' => '2',
            'X' => '3',
            'B' => '4',
            'l' => 'S',
            'r' => 'T',
            '/' => 'f',
            ':' => 'b',
            '{' => 'd',
            '(' => 'u',
            c => c,
        })
        .collect()
}

/// The strikes the tables for the computer players say knock down or pop up: single ones and whole strings.
fn listed(s: &Script, kind: &str) -> Vec<String> {
    let mut out = vec![];
    for t in s.tables.iter().filter(|t| t.name.ends_with(kind)) {
        // Each row has the word before it, and ends with -1.
        for row in t.words.get(1..).unwrap_or_default().chunks(16).take(t.rows) {
            let codes: Vec<u32> = row.iter().copied().take_while(|w| *w != u32::MAX).collect();
            if !codes.is_empty() && codes.iter().all(|c| *c < 20) {
                let step = |c: &u32| format!("{}{}", ["", "u+", "d+", "f+", "b+"][*c as usize % 5], c / 5 + 1);
                out.push(codes.iter().map(step).collect::<Vec<_>>().join(","));
            }
        }
    }
    out
}

/// The calls of a function: which, and with what.
pub fn calls(body: &[u32]) -> Vec<(u32, &[u32])> {
    let (mut out, mut at) = (vec![], 0);
    while let Some([call, size, rest @ ..]) = body.get(at..) {
        // A return is one word alone.
        if *call == 0 {
            at += 1;
            continue;
        }
        let n = (size & 0xffff) as usize;
        let Some(given) = rest.get(..n) else { break };
        out.push((call & 0xff_ffff, given));
        at += 2 + n;
    }
    out
}

const PLAY: [u32; 6] = [0x0e, 0x1e, 0x47, 0x1b, 0x1d, 0x22];
/// Plays on until a frame.
const UNTIL: u32 = 0x81;
/// Until so many frames before the clip's end.
const TAIL: u32 = 0x82;
const RATE: u32 = 0x8a;

/// How a strike's clip goes on after its hit: `[rate, until which frame]`, or a negative one from its end.
/// A rate of 0 is the strike's own.
fn recovery(calls: &[(u32, &[u32])]) -> Vec<[f32; 2]> {
    let (mut out, mut rate) = (vec![], 0.);
    for (call, given) in calls {
        let last = given.last().map_or(0., |w| f32::from_bits(*w));
        match *call {
            RATE if last > 0. => rate = last,
            UNTIL | 0x83 | 0x84 => out.push([rate, last]),
            TAIL => out.push([rate, -last]),
            // A second strike of the same clip is not a recovery.
            0x47 => out.clear(),
            _ => {}
        }
    }
    out
}

/// The special moves: the clips each function plays, and what it does to the other. A projectile is thrown by a second
/// function, `start_..`: of the same name, or the one that is left.
fn skills(s: &Script) -> Vec<Value> {
    let plain = |f: &&(String, Vec<u32>)| !f.0.contains("_pz_") && !f.0.contains("fatality");
    let f = |w: &u32| f64::from(f32::from_bits(*w));
    let shot = |given: &(String, Vec<u32>)| {
        let calls = calls(&given.1);
        let speed = calls.iter().find(|c| c.0 == 0x4ce && c.1.len() == 6).map(|c| f(&c.1[3]))?;
        let hit = calls.iter().find(|c| c.0 == 0x4cf && c.1.len() == 3)?.1;
        Some((given.0.trim_start_matches("start_").to_owned(), speed, f(&hit[1]), hit[2]))
    };
    let shots: Vec<_> = s.functions.iter().filter(plain).filter_map(shot).collect();
    let mut out = vec![];
    for (name, body) in s.functions.iter().filter(plain) {
        let calls = calls(body);
        let mut clips: Vec<u32> = vec![];
        // Its hits, by the clip they are in: the frame, the damage.
        let mut hits: Vec<(usize, u32, f64)> = vec![];
        let (mut first, mut rate, mut height, mut rest, mut heal) = (0., 1., None, 0, 0.);
        for (call, given) in &calls {
            if PLAY.contains(call)
                && let Some(n @ 1..=20) = given.first().and_then(|n| n.checked_sub(399))
            {
                clips.push(n);
            }
            let hit = match (*call, *given) {
                (0x1e, [_, at, _, speed, ..]) if first == 0. => {
                    (first, rate) = (f(at), f(speed));
                    None
                }
                (0x29 | RATE, [speed]) if first == 0. => {
                    rate = f(speed);
                    None
                }
                (UNTIL, [at]) if first == 0. && !clips.is_empty() => {
                    first = f(at);
                    None
                }
                (0xc5, [_, ticks]) => {
                    rest = *ticks;
                    None
                }
                (0x2c9, [part, _]) => {
                    heal += f(part);
                    None
                }
                (0xef | 0x2f, [at, _, _, _, _, damage, how]) => Some((*at, f(damage), *how)),
                (0x454 | 0x484, [_, _, _, _, how, damage, ..]) => Some((0, f(damage), *how)),
                (0x485, [_, _, _, damage, how]) => Some((0, f(damage), *how)),
                (0x453, [_, _, _, damage, how, _]) => Some((0, f(damage), *how)),
                (0x4cc, [_, damage, how]) => Some((0, f(damage), *how)),
                (0x47, [_, row, _]) => s
                    .tables
                    .iter()
                    .filter(|t| t.name.ends_with("_attributes"))
                    .find(|t| t.words.first() == Some(row))
                    .and_then(|t| match t.words[..] {
                        [_, at, _, _, speed, .., damage, how, _, _, _] => {
                            (first, rate) = (f(&at), f(&speed));
                            Some((at, f(&damage), how))
                        }
                        _ => None,
                    }),
                _ => None,
            };
            if let Some((at, damage, how)) = hit {
                height.get_or_insert(how);
                // The same hit is there twice, for who stands and who flies.
                if !hits.iter().any(|h| (h.0, h.1) == (clips.len(), at)) {
                    hits.push((clips.len(), at, damage));
                }
            }
        }
        clips.dedup();
        clips.truncate(3);
        if clips.is_empty() {
            continue;
        }
        // Of a flurry all blows count. Otherwise the later ones are other ways for the first to land.
        let flurry = hits.iter().all(|h| h.2 <= 0.07);
        let blows = hits.iter().map(|h| h.2);
        let mut damage = if flurry { blows.sum::<f64>().min(0.2) } else { blows.fold(0., f64::max) };
        let own = shots.iter().find(|(shot, ..)| name.starts_with(shot.as_str()));
        let thrown = own.or_else(|| {
            let free = |shot: &str| !s.functions.iter().any(|f| f.0.starts_with(shot));
            let throws = ["projectile", "laser", "zap"].iter().any(|w| name.ends_with(w));
            shots.iter().find(|(shot, ..)| throws && free(shot))
        });
        let mut speed = 0.;
        if let Some((_, fast, hurts, how)) = thrown {
            (speed, damage, height) = (*fast, *hurts, Some(*how));
        }
        out.push(json!({
            "clips": clips, "first": first, "rate": rate, "damage": (damage * 100.).round() as u8,
            "height": height, "rest": rest, "heal": (heal * 100.).round() as u8, "speed": speed,
        }));
    }
    out
}

/// One reaction is of one kind, though the disc's lists name only some of the strikes with it.
fn falls(all: &mut Map<String, Value>) {
    let mut seen = BTreeMap::<u64, [u32; 3]>::new();
    let mut each = |visit: &mut dyn FnMut(&mut Value)| {
        for f in all.values_mut() {
            f["styles"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .filter_map(Value::as_array_mut)
                .flatten()
                .for_each(&mut *visit)
        }
    };
    let key = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    each(&mut |b| seen.entry(key(b, "reaction")).or_default()[key(b, "fall") as usize % 3] += 1);
    each(&mut |b| {
        let [none, down, up] = seen[&key(b, "reaction")];
        let some = |n: u32| n > 1 && n * 4 >= none + down + up;
        b["fall"] = json!(if some(up) && up >= down { 2 } else { u8::from(some(down)) });
    });
}

fn style(s: &Script) -> Vec<Value> {
    let (pops, downs) = (listed(s, "_popup"), listed(s, "_knockdown"));
    let mut out = vec![];
    for t in &s.tables {
        let Some(name) = t.name.strip_suffix("_attributes") else { continue };
        let (Some(keys), [_, first, last, _, speed, .., damage, height, _, _, _]) = (keys(name), &t.words[..]) else {
            continue;
        };
        let body = s.functions.iter().find(|f| f.0 == name).map_or(&[][..], |f| &f.1);
        // The call that starts an animation: its number and the strike's own table.
        let calls = calls(body);
        let Some((start, [clip, _, reaction])) = calls.iter().enumerate().find(|c| c.1.0 == 0x47).map(|c| (c.0, c.1.1))
        else {
            continue;
        };
        let Some(clip @ 1..=24) = clip.checked_sub(0x1f) else { continue };
        let [first, last, speed, damage] = [first, last, speed, damage].map(|w| f32::from_bits(*w));
        let fall = if pops.contains(&keys) { 2 } else { u8::from(downs.contains(&keys)) };
        out.push(json!({
            "keys": keys, "clip": clip, "first": first, "last": last, "speed": speed,
            "damage": (damage * 100.).round() as u8, "height": height, "fall": fall,
            "reaction": reaction, "after": recovery(&calls[start + 1..]),
        }));
    }
    out
}

/// The arenas where a weapon lies, with its strikes and clips.
pub const ARMS: [&str; 5] = ["beetlelair", "skytemple", "slaughterhouse", "kangtomb", "reddragon"];

pub fn convert(disc: &dyn DiscFile, out: &dyn Vfs) -> Result<()> {
    let all = read(disc)?;
    // A disc without fighters gets no file, and the game its general rules.
    if all.is_empty() { Ok(()) } else { out.write("fights.json", &serde_json::to_vec(&all)?) }
}

fn read(disc: &dyn DiscFile) -> Result<Map<String, Value>> {
    let mut pak = Pak::open(disc)?;
    let mut all = Map::new();
    for e in pak.entries.clone().into_iter().filter(|e| !e.name.ends_with("_alt")) {
        let bytes = pak.read(&e)?;
        let (mut styles, mut list, mut specials, mut finish) = (vec![], vec![], vec![], vec![]);
        let mut won = None;
        for entry in entries(&bytes, 0)? {
            let Some(s) = (!entry.data.starts_with(b" CES")).then(|| script(entry.data).ok()).flatten() else {
                continue;
            };
            if let Some(t) = s.tables.iter().find(|t| t.name.ends_with("_movelist"))
                && list.is_empty()
            {
                specials = skills(&s);
                finish = cues(&s, &e.name).unwrap_or_default();
                won = victory(&s);
                for row in t.words.get(1..).unwrap_or_default().as_chunks::<6>().0.iter().take(t.rows) {
                    let say = |at: u32| text(&s.strings, (at as usize).saturating_sub(1));
                    list.push(json!([row[0], say(row[1]), input(&say(row[3]))]));
                }
            } else if s.tables.iter().any(|t| t.name.ends_with("_1_attributes")) && styles.len() < 3 {
                styles.push(style(&s));
            }
        }
        if ARMS.contains(&e.name.as_str()) {
            all.insert(e.name, json!({ "styles": styles, "list": [], "skills": [] }));
        } else if !list.is_empty() && styles.len() > 1 {
            let fight = json!({
                "styles": styles, "list": list, "skills": specials, "finish": finish, "victory": won,
            });
            all.insert(e.name, fight);
        }
    }
    falls(&mut all);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disc_has_every_fighters_strikes_and_move_list() -> Result<()> {
        let Some(path) = std::env::var_os("MKD_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let all = read(disc.data()?)?;
        if let Some(to) = std::env::var_os("OK_FIGHTS_JSON") {
            std::fs::write(to, serde_json::to_vec(&all)?)?;
        }
        assert!(all.len() >= 24, "{} fighters", all.len());
        let strike = &all["scorpion"]["styles"][0][0];
        assert_eq!((&strike["keys"], &strike["clip"], &strike["damage"]), (&json!("1"), &json!(1), &json!(11)));
        assert!(all["scorpion"]["list"].as_array().is_some_and(|l| l.contains(&json!([3, "BLOODY SPEAR", "b,f+1"]))));
        // Liu Kang's fireball: 12 for each of most, his is 14.
        let skill =
            |id: &str, clip: u32| all[id]["skills"].as_array().into_iter().flatten().find(|s| s["clips"][0] == clip);
        assert!(skill("liukang", 1).is_some_and(|s| s["damage"] == 14 && s["rest"] == 40 && s["height"] == 0));
        assert!(skill("subzero", 6).is_some_and(|s| s["damage"] == 0 && s["speed"].as_f64() > Some(0.1)));
        assert!(skill("skab", 3).is_some_and(|s| s["heal"] == 15));
        // Raiden's lightning reaches the other at frame 155, and his victim comes apart at 263.
        let finish = all["raiden"]["finish"].as_array().unwrap();
        assert!(finish.contains(&json!([0, 155.0, "fx", "ele_bolt", true, 6])));
        assert!(finish.contains(&json!([0, 263.0, "fx", "flesh_explode", true, 9])));
        // Scorpion has the head in his right hand.
        let held = |c: &Value| c[1] == 93.0 && c[5] == 16 && c[3].as_str().is_some_and(|n| n.starts_with("held 37 "));
        assert!(all["scorpion"]["finish"].as_array().unwrap().iter().any(held));
        // Scorpion wins slowly, and is seen from seven shots; Havik breaks his neck in between.
        let won = |id: &str| &all[id]["victory"];
        assert!(won("scorpion")["rate"].as_f64().is_some_and(|r| (r - 0.9).abs() < 0.01));
        assert_eq!(won("scorpion")["shots"].as_array().map(Vec::len), Some(7));
        let cues = |id: &str| won(id)["cues"].as_array().cloned().unwrap_or_default();
        let count = |id: &str, what: &str| cues(id).iter().filter(|c| c[2] == what).count();
        assert_eq!([count("scorpion", "spear"), count("scorpion", "unspear"), count("kabal", "kick")], [1; 3]);
        assert!(cues("kabal").contains(&json!([0, 230., "voice", "1", false, 0])));
        assert_eq!([count("scorpion", "voice"), count("scorpion", "sound")], [3, 2]);
        assert!(cues("boraicho").contains(&json!([0, 37., "drink", "", false, 25])));
        assert!(cues("boraicho").contains(&json!([0, 76., "fx", "bo_pour_wine", false, 38])));
        assert_eq!((count("raiden", "bolt"), count("raiden", "hide"), count("raiden", "show")), (2, 3, 4));
        assert!(cues("raiden").contains(&json!([0, 0., "fx", "raiden_sparks_head0", false, 16])));
        assert!(cues("ermac").contains(&json!([0, 85., "fx", "hover_shin", false, 5])));
        assert_eq!((&won("skab")["clips"], &won("skab")["shots"][0][6]), (&json!([401]), &json!(20)));
        assert!(all.iter().filter(|(_, f)| f["victory"]["shots"][0].is_array()).count() >= 24);
        assert!(!strike["after"].as_array().unwrap().is_empty());
        for (id, f) in &all {
            assert!(!ARMS.contains(&id.as_str()) || f["styles"].as_array().is_some_and(|s| s.len() == 1), "{id}");
            for style in f["styles"].as_array().into_iter().flatten().filter_map(Value::as_array) {
                assert!(style.len() >= 10, "{id} has {} strikes in a style", style.len());
            }
        }
        Ok(())
    }

    #[test]
    fn names_of_strikes_are_button_strings() {
        for (name, want) in [
            ("hapkido_3to4up", Some("3,u+4")),
            ("moifah_3towardsto3", Some("f+3,3")),
            ("kriss_1towards_to1to1", Some("f+1,1,1")),
            ("hapkido_4_away", Some("b+4")),
            ("sumo_4_awayto2", Some("b+4,2")),
            ("moifah_entry_attack3", Some("S")),
            ("ninjasword_entry_2_towards", Some("S")),
            ("escrima_entry4to4", Some("S,4")),
            ("dao_1_towards_second_hit", None),
            ("belly_bump", None),
        ] {
            assert_eq!(keys(name).as_deref(), want, "{name}");
        }
        assert_eq!(input(":,/+Y"), "b,f+1");
        assert!(script(&[7; 64]).is_err() && script(&[0; 8]).is_err());
    }
}

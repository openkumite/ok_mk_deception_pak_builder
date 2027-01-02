//! What the disc's scripts say of effects: the particles of rain, sparks, fire and blood (where they start, how they
//! move, how long they last), what happens at which frame of a finishing move, and the second fighter's half of the
//! clips both share. Written as `effects.json`; the cues go with each fighter in `fights.json`.

use crate::fights::{Script, calls, script, text, word};
use anyhow::{Context, Result};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::archive::{ANIMATION, Archive, Pak, entries};
use ok_pak_common::builder::Vfs;
use serde_json::{Map, Value, json};

fn float(w: u32) -> f32 {
    f32::from_bits(w)
}

/// The string a word points at, if it is a name.
fn name(s: &Script, at: u32) -> Option<String> {
    let at = (at as usize).checked_sub(1)?;
    let whole = at == 0 || s.strings.get(at - 1) == Some(&0);
    let name = text(&s.strings, at);
    (whole && name.len() > 2 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(name)
}

/// The numbers an effect's code sets are kept in places of these numbers.
const PLACE: u32 = 0x100;
const COLOR: u32 = 0x101;
const SIZE: u32 = 0x102;
const SPEED: u32 = 0x300;
const START: u32 = 0x400;

/// Every particle effect of a script, by its name.
fn particles(s: &Script, archive: &str) -> Map<String, Value> {
    let row = |id: u32, kind: &str| {
        s.tables.iter().find(|t| t.words.first() == Some(&id) && t.name.contains(kind)).map(|t| &t.words[1..])
    };
    let code = |n: u32| s.functions.get((n as usize).wrapping_sub(1)).map_or(vec![], |f| calls(&f.1));
    let mut out = Map::new();
    for t in s.tables.iter().filter(|t| t.name.contains("_effect") || t.name.contains("_info")) {
        let (short, [_, called, wide, picture, emitter, third, .., rate, life, most, add, _]) =
            (t.words.len() == 11, &t.words[..])
        else {
            continue;
        };
        if !short && t.words.len() != 19 {
            continue;
        }
        let Some(called) = name(s, *called) else { continue };
        // The short form has a row for the picture, the long one its name.
        let sheet = if short { row(*picture, "_texture") } else { None };
        let Some(file) = name(s, sheet.map_or(*picture, |r| r[0])) else { continue };
        let (mut cells, mut part, mut stay) = (1, 1., 1.);
        // The long form has the life first: its pictures last that long.
        let (rate, life) = if short { (rate, life) } else { (life, rate) };
        if let Some([_, n, share, ticks, ..]) = sheet {
            (cells, part, stay) = (*n, float(*share), float(*ticks));
        }
        let mut v = json!({
            "file": format!("{archive}/{}", file.to_lowercase()),
            "rate": float(*rate), "life": float(*life), "most": float(*most), "add": *add == 1, "around": *wide == 1,
        });
        let list = |w: &[u32]| json!(w.iter().map(|w| float(*w)).collect::<Vec<_>>());
        if !short {
            // How it drifts, and the pull on it.
            for (key, words) in [("speed", &t.words[8..11]), ("fall", &t.words[11..14])] {
                if words.iter().any(|w| float(*w).abs() > 1e-9) {
                    v[key] = list(words);
                }
            }
        }
        let from = row(*emitter, "_emitter");
        if let Some(from @ [_, _, _, _, ..]) = from {
            v["offset"] = list(&from[..3]);
            for (call, given) in code(from[3]) {
                match (call, given) {
                    (0x659, [n]) => v["time"] = json!(float(*n)),
                    (0x654, [PLACE | START, room @ ..]) => v["box"] = list(room),
                    (0x657, [PLACE | START, at @ .., x, y, z]) => {
                        v["box"] = list(&[*x, *y, *z]);
                        v["middle"] = list(at);
                    }
                    // Around an axis: from and to which distance from it, then along it.
                    (0x655 | 0x656 | 0x658, [to @ (PLACE | START | SPEED), x, y, z, wide @ ..]) => {
                        let n = |i: usize| wide.get(i).map_or(0., |w| float(*w));
                        let (near, far) = match call {
                            0x655 => (0., n(0)),
                            0x656 => (n(0), n(1)),
                            _ => (n(0) - n(1), n(0) + n(1)),
                        };
                        v[if *to == SPEED { "ring" } else { "disc" }] =
                            json!([float(*x), float(*y), float(*z), near, far, n(2) - n(3), n(2) + n(3)]);
                    }
                    (0x65c | 0x65d, [PLACE | START, r]) => v["box"] = list(&[*r, *r, *r]),
                    (0x657, [SPEED, x, y, z, a, b, c]) => {
                        v["speed"] = list(&[*x, *y, *z]);
                        v["spread"] = list(&[*a, *b, *c]);
                    }
                    (0x65f, [SPEED, PLACE, .., slow, fast]) => v["burst"] = list(&[*slow, *fast]),
                    // Straight away from a point.
                    (0x660, [SPEED, PLACE | START, x, y, z, fast, ..]) => {
                        v["away"] = list(&[*x, *y, *z, *fast]);
                    }
                    (0x665, [turn, more]) => v["spin"] = list(&[*turn, *more]),
                    (0x667, [n]) => v["grow"] = json!(float(*n)),
                    (0x668, [id]) => {
                        if let Some(sizes) = row(*id, "size") {
                            v["sizes"] = list(sizes);
                        }
                    }
                    // So old is it when it is first seen.
                    (0x672, [ticks, ..]) => v["head"] = json!(float(*ticks)),
                    (0x651, [COLOR, rgba @ ..]) => v["color"] = json!(rgba),
                    (0x661, [SIZE, n]) => v["size"] = list(&[*n, *n]),
                    (0x650, [SIZE, a, b]) => v["size"] = list(&[*a, *b]),
                    (0x65a, [share, n, ticks]) => (cells, part, stay) = (*n, float(*share), float(*ticks)),
                    _ => {}
                }
            }
        }
        if short {
            let mut lasts = 0.;
            for (call, given) in row(*third, "_behavior").and_then(|r| r.first()).map_or(vec![], |n| code(*n)) {
                match (call, given) {
                    (0x67b, [SPEED, fall @ ..]) => v["fall"] = list(fall),
                    (0x67c, [SIZE, n]) => v["grow"] = json!(float(*n)),
                    (0x685, [PLACE, _, n]) => v["pull"] = json!(float(*n)),
                    (0x680, [COLOR, _, a, b, from, to]) => {
                        v["fade"] = json!([float(*a), float(*b), *from as f32, *to as f32])
                    }
                    (0x67f, [COLOR, _, a, b]) => v["fade"] = json!([float(*a), float(*a) + float(*b), 255., 0.]),
                    (0x688 | 0x68b, [_, n]) if lasts == 0. => lasts = float(*n),
                    _ => {}
                }
            }
            // What stays on the floor grows for so long.
            if *life == 0 {
                v["grows"] = json!(lasts);
            } else if lasts > 0. {
                v["life"] = json!(lasts);
            }
        } else if let Some([n, more @ ..]) = row(*third, "_size") {
            v["size"] = list(&[*n, *n]);
            // From this size to that in the time it lasts.
            if let (Some(last), 1.0..) = (more.first(), float(*life)) {
                v["grow"] = json!((float(*last) - float(*n)) / float(*life));
            }
        }
        // The long form has the colors it goes through in its time, as far apart as each other.
        if let Some(colors) = (!short).then(|| row(t.words[7], "_color")).flatten() {
            v["colors"] = json!(colors.as_chunks::<4>().0);
        }
        let columns = if part > 0. { (1. / part).round().clamp(1., 8.) } else { 1. };
        v["cells"] = json!([if cells > 1 { columns as u32 } else { 1 }, cells.max(1)]);
        v["stay"] = json!(stay.max(1.));
        out.entry(called).or_insert(v);
    }
    out
}

/// Which finishing move is which function, where the name of its clips does not say it.
pub const FINISH: [(&str, &str); 24] = [
    ("ashrah", "ashrah2"),
    ("baraka", "baraka2"),
    ("boraicho", "boraicho2"),
    ("cassius", "puzzle"),
    ("dairou", "ribrip"),
    ("ermac", "kenshi2"),
    ("hotaru", "necktwist"),
    ("jade", "spear2head"),
    ("kabal", "cutintwo"),
    ("kenshi", "neckjab"),
    ("kira", "kira_2"),
    ("kobra", "heartrip"),
    ("limei", "headkick"),
    ("liukang", "shujinko_1"),
    ("mileena", "weaponkicks"),
    ("nightwolf", "nightwolf"),
    ("noobsmoke", "chinesestar"),
    ("raiden", "raiden_2"),
    ("scorpion", "spinerip"),
    ("shujinko", "shujinko_2"),
    ("sindel", "sindel"),
    ("skab", "armchew"),
    ("subzero", "subzero2"),
    ("tanya", "ninja"),
];

/// A limb the disc cuts off, by its number there: the joint it hangs on.
const LIMBS: [u32; 15] = [16, 25, 21, 17, 24, 20, 15, 8, 5, 2, 7, 4, 1, 0, 3];
/// Darrius takes three limbs off, holds each and puts it back where it does not belong: a leg on the neck, an arm for the
/// leg and the head behind the hips. `held` is by his hand, `put` by a joint of the other.
// shortcut: the script picks limbs and places by numbers only the program knows, so these are set by eye after a
// recording of the game; change here if they are ever known
const PUZZLE: [(f32, &str, u32); 6] = [
    (86., "held 24 0.1 0 0 1.5708 0 1.5708", 1),
    (90., "held 25 -0.1 0 0 1.5708 0 0", 15),
    (102., "put 13 0 0.3 -0.38 -1.05 0 0", 1),
    (108., "held 24 0.05 -0.1 0 1.5708 0 0", 16),
    (121., "put 0 0.12 -0.08 0 0 0 -1.5708", 15),
    (129., "put 0 0 0 -0.14 -1.3 0 0", 16),
];

/// How a fighter wins: how fast, which clips between the first and the loop, how many frames the loop comes in over,
/// how long it stays, the shots of the camera:
/// `[tick, out, angle, away, height, looks at, ticks to get there, goes along]`, and what else happens, as `cues` has it.
pub fn victory(s: &Script) -> Option<Value> {
    let (whose, body) = s.functions.iter().find(|f| f.0.ends_with("_victory"))?;
    let calls = calls(body);
    // The same call also compares two numbers: a fighter's own clips are 400 to 434.
    let plays: Vec<usize> = (0..calls.len()).filter(|i| matches!(calls[*i], (0xe, [400..=434, _, _]))).collect();
    let (&first, &last) = (plays.first()?, plays.last()?);
    let number = |i: &usize| calls[*i].1.first().copied();
    let near = |list: &[(u32, &[u32])], call: u32| list.iter().find(|c| c.0 == call).and_then(|c| c.1.first().copied());
    let rate = near(&calls[..last], 0x8a).map_or(1., float);
    let cut = calls[first..last].iter().rfind(|c| c.0 == 0x82).map_or(10., |c| c.1.first().map_or(10., |n| float(*n)));
    let wait = near(&calls[last..], 0x314).map_or(20., float);
    let (mut at, mut shots, mut cues) = (0., vec![], vec![]);
    for (call, given) in &calls[..last] {
        let mut add = |what: &str, name: &str, joint: u32| cues.push(json!([0, at, what, name, false, joint]));
        match (call, *given) {
            (0x81, [frame]) => at = float(*frame) / rate,
            (0x01, [ticks @ 1..100]) => at += *ticks as f32,
            (0x13, [n, ..]) => {
                if let Some((called, body)) = (*n as usize).checked_sub(1).and_then(|n| s.functions.get(n)) {
                    started(s, called, body, &mut add);
                }
            }
            // shortcut: the script waits for the gourd to tip, and that is measured in a recording of the game; change
            // here if it is known
            (0x309, [_, n])
                if (*n as usize)
                    .checked_sub(1)
                    .and_then(|n| s.functions.get(n))
                    .is_some_and(|f| f.0.ends_with("_wine_track")) =>
            {
                cues.push(json!([0, at + 10., "fx", "bo_pour_wine", false, 38]));
            }
            (0xa0, [ticks, by]) => add("shake", &float(*by).to_string(), *ticks),
            (0xa2, [n]) => add("sound", &n.to_string(), 0),
            // One of their own bank, counted from one, or any of a kind.
            (0xb0, [n @ 1..=91]) => add("voice", &(n - 1).to_string(), 0),
            // shortcut: which shouts are of a kind is told by where the scripts call them; change here if it is known
            (0xaf, [kind @ (1 | 7 | 8 | 18)]) => {
                add("voice", ["0", "3", "6"][usize::from(*kind > 1) + usize::from(*kind > 7)], 0);
            }
            (0x2a5, []) => add("kick", "", 0),
            (0x2a6, [..]) => add("spear", "", 24),
            (0x2a7, [..]) => add("unspear", "", 24),
            (0x2d5, []) => add("hide", "", 0),
            // Straight at the fighter, up or down by an angle.
            (0x12a, [angle, away, height, _, pitch, ticks, ..]) => {
                let [angle, away, height, pitch] = [angle, away, height, pitch].map(|n| float(*n));
                shots.push(json!([at, 0., angle, away, height, height - away * pitch.sin(), ticks, true]));
            }
            // shortcut: the seven numbers are worked out, not read. The first two are the way to where the fighter ends
            // up, as the clips show. How far from there the camera is was measured in a recording of the game, with 1.0
            // to 1.45 for the fighters; the fourth and the last number are left out. Change here if they are ever known.
            (0x2d7, [id]) => {
                let t = s.tables.iter().find(|t| t.words.first() == Some(id) && t.name.contains("_cam"))?;
                let [_, out, angle, height, _, looks, ticks, ..] = &t.words[..] else { return None };
                let [out, angle, height, looks] = [out, angle, height, looks].map(|n| float(*n));
                // It waits for the other of the two, as measured there too.
                let at = if whose.starts_with("noobsmoke") { 85. } else { at };
                shots.push(json!([at, out, angle, 1.15, height, 1. + looks, ticks, false]));
            }
            _ => {}
        }
    }
    let between: Vec<_> = plays[1..plays.len() - 1].iter().filter_map(number).collect();
    Some(json!({ "rate": rate, "clips": between, "cut": cut, "wait": wait, "shots": shots, "cues": cues }))
}

/// What another function of the script starts or ends: effects at joints, or where the hands are, and bolts to those.
fn started(s: &Script, called: &str, body: &[u32], add: &mut dyn FnMut(&str, &str, u32)) {
    if called.ends_with("_grab_drink") {
        return add("drink", "", 25);
    }
    if called.starts_with("kill_") || called.ends_with("_now_visible") {
        return add(if called.starts_with("kill_") { "stop" } else { "show" }, "", 0);
    }
    let (mut names, mut hands, mut placed) = (vec![], vec![], false);
    for (call, given) in calls(body) {
        match (call, given) {
            (0x64d | 0x64f, [at, ..]) => names.extend(name(s, *at)),
            (0x61d, [_, hand @ 0..38, _]) => hands.push(*hand),
            (0x5bf | 0x5c2, [_, _, joint @ 0..38]) => {
                if let Some(last) = names.last() {
                    add("fx", last, *joint);
                }
            }
            (0x5bf, [..]) => placed = true,
            (0x511, [..]) => hands.last().iter().for_each(|h| add("bolt", "", **h)),
            _ => {}
        }
    }
    for hand in hands.iter().filter(|_| placed) {
        names.iter().for_each(|name| add("fx", name, *hand));
    }
}

/// Noob's stars after the first: the frame each lands at, and the joint.
// shortcut: the script throws them in a loop whose length the clip gives it. The frames are measured in a recording of
// the game, the joints are by eye; change here if the loop is ever read
const STARS: [(f32, u32); 6] = [(131., 9), (149., 6), (167., 17), (185., 15), (209., 9), (297., 16)];
/// The same for Sindel, whose victim has a script of their own: when blood leaves them in the air, and when they burst.
const SCREAM: [f32; 3] = [155., 199., 247.];

/// Blood whose joint the script works out comes from the last limb that was cut off.
fn wound(joint: u32, cut: &[u32]) -> u32 {
    if joint < 38 { joint } else { cut.last().map_or(joint, |n| LIMBS[*n as usize]) }
}

/// What happens in a finishing move: `[clip, frame, what, name, to the other, joint]`. The joint 255 is not known.
pub fn cues(s: &Script, id: &str) -> Option<Vec<Value>> {
    let own = FINISH.iter().find(|f| f.0 == id)?.1;
    let body = &s.functions.iter().find(|f| f.0.strip_suffix("_fatality") == Some(own))?.1;
    let (mut out, mut part, mut at, mut other, mut cut): (Vec<Value>, _, _, _, Vec<u32>) =
        (vec![], 0, 0., None, vec![]);
    let mut vectors = std::collections::HashMap::<u32, [f32; 3]>::new();
    let (mut vector, mut value, mut factor, mut held, mut mirror) = (0, 0., 0., 0., false);
    // The clip that comes after this tick, whether the script waits for the end of this one, whose body the next effect
    // is on, the joint of the next object, and which effect a variable has.
    let (mut next, mut over, mut onto, mut seat, mut kept, mut skip) = (None, false, None, 9, 0, 0u32);
    let mut numbers = std::collections::HashMap::<u32, f32>::new();
    let mut running = std::collections::HashMap::<u32, (String, u32)>::new();
    let mut open: Option<usize> = None;
    for (call, given) in calls(body) {
        // What is done only when the two stand the other way about: the clips here never do.
        // The jump over it counts words, two of them before every call's own.
        if skip > 0 {
            skip = skip.saturating_sub(given.len() as u32 + 2);
            continue;
        }
        // Which of the blades comes out is by the side, but one does.
        if call == 0x5c5 {
            mirror = false;
        }
        if mirror {
            if let (0x10, [n]) = (call, given) {
                (mirror, skip) = (false, *n);
            }
            continue;
        }
        // Its clips are the calls' numbers 436 to 438.
        if call > 0x10
            && call < 0x100
            && let Some(n) = given.iter().find(|n| (436..=438).contains(*n))
        {
            next = Some(n - 436);
        }
        let frame = at;
        let joint = |w: Option<&u32>| w.copied().filter(|n| *n < 38).unwrap_or(255);
        let mut add = |what: &str, name: &str, other: bool, joint: u32| {
            out.push(json!([part, at, what, name, other, joint]));
        };
        match (call, given) {
            (0x81, [.., frame]) => {
                part = next.take().unwrap_or(part);
                (at, over, open) = (float(*frame), false, None);
            }
            (0x9c, []) => over = true,
            // What the last effect is kept in, and which the next call is about.
            (5, [n, 0]) => {
                numbers.insert(*n, value);
                if let Some(last) = open.and_then(|i| out.get(i)) {
                    let (name, joint) = (last[3].as_str().unwrap_or_default().to_owned(), last[5].as_u64());
                    running.insert(*n, (name, joint.unwrap_or(255) as u32));
                }
                continue;
            }
            (4, [0, n]) => {
                kept = *n;
                value = numbers.get(n).copied().unwrap_or_default();
                continue;
            }
            // Whom the next call is about: 4 the winner, 28 the other.
            (7, [_, _, 10, n @ (4 | 28 | 40), 212, ..]) => {
                other = Some(*n != 4);
                continue;
            }
            (7, [_, _, 10, 48, 212, ..]) => {
                mirror = true;
                continue;
            }
            // Numbers put into a vector: as they are, or what was there times another.
            (2, [0, v]) => {
                value = float(*v);
                continue;
            }
            (2, [3 | 4, v]) => {
                factor = float(*v);
                continue;
            }
            (7, [_, _, 10, n @ (0 | 4 | 8), 12, ..]) => {
                held = vectors.get(&vector).map_or(0., |v| v[*n as usize / 4]);
                continue;
            }
            (0xc, [3, 4, 2]) => {
                value = held * factor;
                continue;
            }
            (8, [_, _, 10, n @ (0 | 4 | 8), 12, ..]) => {
                vectors.entry(vector).or_default()[*n as usize / 4] = value;
                continue;
            }
            // Vectors that the next spray or hold takes.
            (0x12, [_, n]) => {
                vector = *n;
                continue;
            }
            (0x14, [_, 3, x, y, z]) => {
                vectors.insert(vector, [x, y, z].map(|w| float(*w)));
                continue;
            }
            // How fast all of it goes from here on, or the other alone.
            (0x114, [rate]) => add("rate", &float(*rate).to_string(), false, 255),
            (0x585, [_, rate]) if other == Some(true) => add("rate", &float(*rate).to_string(), true, 255),
            (0x71, [_, _, at, _, way]) => {
                let way = vectors.get(way).copied().unwrap_or([0., 0.1, 0.4]);
                add("spray", &way.map(|n| n.to_string()).join(" "), true, wound(joint(Some(at)), &cut));
            }
            // An effect whose place is worked out says it after, or whose body it is on before.
            (0x56c, [..]) if other.is_some() => onto = other,
            (0x592, [_, _, at @ 0..38, ..]) | (0x61d, [_, at @ 0..38, _]) => {
                if let Some(last) = open.and_then(|i| out.get_mut(i)).filter(|c| c[5] == 255) {
                    last[5] = json!(at);
                    if let Some(to) = other {
                        last[4] = json!(to);
                    }
                }
            }
            (0x671 | 0x516 | 0x5de, [_]) if running.contains_key(&kept) => {
                let (name, joint) = &running[&kept];
                add("quench", name, false, *joint);
            }
            (0x516, [_]) if own == "subzero2" => add("thaw", "", true, 255),
            // Kept where it cannot be told which: all of before, but the sparks over Raiden go on to the end.
            (0x671 | 0x516 | 0x5de, [_]) => {
                let before = |c: &&Value| c[2] == "fx" && c[0] == part && c[1].as_f64() < Some(at.into());
                let named = |c: &&Value| call != 0x671 || !c[3].as_str().is_some_and(|n| n.starts_with("ltnsprk"));
                let stops = out.iter().filter(before).filter(named);
                let stops: Vec<_> = stops.map(|c| json!([part, at, "quench", c[3], false, c[5]])).collect();
                for stop in stops {
                    if !out.contains(&stop) {
                        out.push(stop);
                    }
                }
            }
            // What only the program knows: the ice about the legs, the scream, the torch and what it lights.
            (0x5d1, []) => add("ice", "", true, 255),
            (0x5ce, [_]) => {
                add("scream", "", true, 9);
                for frame in SCREAM {
                    out.push(json!([part, frame, "fan", "", true, 9]));
                }
                out.push(json!([part, 295., "burst", "", true, 9]));
                // What lifts her when it is over: her arms and shins glow.
                for (name, joint) in [("hover_lt", 20), ("hover_rt", 21), ("hover_shin", 4), ("hover_shin", 5)] {
                    out.push(json!([part, 325., "fx", name, false, joint]));
                }
            }
            (0x5c6, [turn, place]) => {
                let [t, p] = [turn, place].map(|v| vectors.get(v).copied().unwrap_or_default());
                let all = [p, t].concat().iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
                add("hold", &format!("torch {all}"), false, 24);
            }
            (0x579, [_, 0]) => out.push(json!([2, 0., "quench", "bo_fart", false, 0])),
            (0x5c7, [_]) => add("fx", "bo_fart", false, 0),
            (0x64f, [called, _]) => {
                let called = name(s, *called)?;
                add("fx", &called, false, if called.ends_with("_l") { 24 } else { 25 });
            }
            (0x670, [_]) => {
                for (name, joint) in [("sz_freeze_ray_wrist_l", 24), ("sz_freeze_ray_wrist_r", 25)] {
                    add("quench", name, false, joint);
                }
            }
            // An object in a hand or in the body, where in it and how it is turned; and gone from there.
            (0x5b5, [_, _, object @ 0x20010, ..]) if at == 0. || at > 200. => {
                for (frame, joint) in STARS.iter().filter(|s| (s.0 < 250.) == (at == 0.)) {
                    out.push(json!([part, frame, "dart", (object - 0x20000).to_string(), true, joint]));
                    out.push(json!([part, frame, "blood", "24", true, joint]));
                    out.push(json!([part, frame, "spray", "0 0.1 -0.4", true, joint]));
                }
            }
            (0x5b5, [_, at, object @ 0x20000..0x20020, place, turn]) => {
                let [p, t] = [place, turn].map(|v| vectors.get(v).copied().unwrap_or_default());
                let all = [p, t].concat().iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
                add("hold", &format!("{} {all}", object - 0x20000), other == Some(true), joint(Some(at)));
            }
            (0x5b6, [object @ 0x20000..0x20020, ..]) => add("let", &(object - 0x20000).to_string(), false, 255),
            // The middle of the body comes apart.
            (0x70, [..]) => add("fan", "", true, 0),
            (0x5c0 | 0x5be, [called, rest @ ..]) => {
                if let Some(called) = name(s, *called) {
                    let to = onto.take().or(other) == Some(true) || called == "ele_bolt2";
                    let place = joint(rest.get(1));
                    // The sparks are about the hand that calls the lightning, the bolts are on what is left of the other.
                    let place = match called.as_str() {
                        "ltnsprk" | "ltnsprk2" => 25,
                        "ele_bolt2" => 0,
                        "bo_torch_stick" | "bo_smokey_torch" => 39,
                        _ if to => wound(place, &cut),
                        _ => place,
                    };
                    add("fx", &called, to, place);
                    open = Some(out.len() - 1);
                }
            }
            (0x5cc, [..]) => add("bolt", "", false, 25),
            (0x511, [..]) => add("fx", "beam", false, 24),
            (0x5b1, [..]) => add("fx", "blpuddle", true, 0),
            (0x5a9, [_, _, at]) | (0x5aa, [_, at, _]) | (0x5ab, [_, _, at, _]) => {
                add("fx", "blpuddle", true, joint(Some(at)))
            }
            // He is sick of what he ate.
            (0x5ac, [2, 16, ..]) if own == "armchew" => add("spray", "0 -0.4 0.6 60", false, 16),
            (0x5ac, [kind, at, ..]) => {
                let (to, mut at) = (other != Some(false), joint(Some(at)));
                if own == "armchew" && at == 255 {
                    at = if frame < 100. { 21 } else { 20 };
                }
                add("blood", &kind.to_string(), to, if to { wound(at, &cut) } else { at });
            }
            // Which of the two weapons, or both.
            (0x5a1, [_, which]) => add("draw", &which.to_string(), false, 255),
            // He lets the right blade out of his arm.
            (0x5c5, [..]) => add("draw", "0", false, 255),
            (0x59e, [_]) if own != "shujinko_2" => add("draw", "", false, 255),
            // He has a sword in each hand all the time.
            (0x59f, [8, _]) => {
                add("draw", "0", false, 255);
                add("draw", "1", false, 255);
            }
            // After the last clip it is of no matter.
            (0x5a4, [which, 1]) if !over || next.is_some() => add("drop", &which.to_string(), false, 255),
            (0x5a4, [which, 0]) => add("redraw", &which.to_string(), false, 255),
            (0x61a, [_, n @ 0..38, ..]) => seat = *n,
            (0x5a5, [.., 0]) => {}
            (0x5a5, [_, _, 0, turn, place, _]) if own == "spinerip" => {
                let [p, t] = [place, turn].map(|v| vectors.get(v).copied().unwrap_or_default());
                let all = [p, t].concat().iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
                add("hold", &format!("spine {all}"), false, 37);
            }
            // How far along it the other is: the next clip has it by there.
            (0x5a5, [_, _, 0, ..]) => {
                add("stick", if own == "spear2head" { "0.42" } else { "0" }, true, seat);
            }
            // The head stays on the spear.
            (0x5a5, [_, _, 16, ..]) => {
                add("cut", "spear 0.2", true, 16);
                add("drip", "", true, 16);
            }
            // A limb that flies off, by how much on every axis; or that goes anywhere.
            (0x58b, [_, x, y, z, fall]) => {
                let limb = if own == "shujinko_2" { 3 } else { 16 };
                let [x, y, z, fall] = [x, y, z, fall].map(|n| float(*n));
                // Without its own it falls as slowly as brings it back when the clips have it down again.
                let fall = if fall == 0. { -0.0017 } else { fall };
                add("cut", &format!("toss {x} {y} {z} {fall}"), true, limb);
            }
            (0x588, [_, limb @ 0..15, ..]) => {
                cut.push(*limb);
                add("cut", "fling", true, LIMBS[*limb as usize]);
            }
            (0x589, [_, u32::MAX, _]) => add("burst", "", true, 0),
            // shortcut: where on the blade the head sits is by eye, for the program finds the place
            (0x58c, [_, _, _, _, _, 0, 0, 1]) if own == "baraka2" => add("cut", "spear 0.49", true, 16),
            // What he stuffs into the face bursts there.
            (0x5b4, [_, 16, ..]) => {
                add("blood", "24", true, 16);
                add("spray", "0 0.2 0.5", true, 16);
                add("spray", "0.4 0.3 0.2", true, 16);
            }
            (0x58c, [_, _, place, turn, _, 0, 0, 1]) if own != "puzzle" => {
                let [p, t] = [place, turn].map(|v| vectors.get(v).copied().unwrap_or_default());
                let hand = if own == "spinerip" { 37 } else { 36 };
                let ([x, y, z], mut t) = (p, t);
                if own == "spinerip" {
                    // As a recording of the game has it: turned as the spine is.
                    t = [std::f32::consts::FRAC_PI_2, 0., 0.];
                }
                let [a, b, c] = t;
                add("cut", &format!("held {hand} {x} {y} {z} {a} {b} {c}"), true, 16);
                add("drip", "", false, hand);
            }
            (0x5bb, [_, 14, _]) if own == "cutintwo" || own == "neckjab" => add("cut", "led", true, 3),
            (0x589 | 0x58a | 0x58c | 0x5bb, _) if own == "puzzle" => {
                if out.iter().all(|c| c[2] != "cut") {
                    out.extend(PUZZLE.iter().map(|(at, how, limb)| json!([part, at, "cut", how, true, limb])));
                }
            }
            (0x589 | 0x58a | 0x58c | 0x5bb, [_, limb, ..]) => {
                let known = LIMBS.get(*limb as usize).map(|_| *limb).filter(|n| *n != 13 && (*n < 13 || call != 0x5bb));
                if let Some(limb) = known.filter(|n| !cut.contains(n)) {
                    cut.push(limb);
                    add("cut", "", true, LIMBS[limb as usize]);
                }
            }
            _ => {}
        }
        if call > 0x14 && !matches!(call, 0x618..=0x61a) {
            other = None;
        }
    }
    Some(out)
}

pub fn half(k: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([k[i * 2], k[i * 2 + 1]])
}

/// The keys of a track, until their frames stop counting up.
pub fn keys(b: &[u8], from: usize, frames: u32, size: usize) -> Result<Vec<(u16, &[u8])>> {
    let mut found: Vec<(u16, &[u8])> = vec![];
    for k in b.get(from..).context("a track is outside the clip")?.chunks_exact(size) {
        let frame = half(k, 0) as u16;
        if u32::from(frame) > frames || found.last().is_some_and(|l| frame <= l.0) {
            break;
        }
        found.push((frame, k));
    }
    Ok(found)
}

/// Four signed 12-bit numbers.
pub fn turned(frame: u16, k: &[u8]) -> Value {
    let bits = k[2..8].iter().rev().fold(0u64, |v, b| v << 8 | u64::from(*b));
    let [x, y, z, w] = [0, 12, 24, 36].map(|s| ((bits >> s) as i32) << 20 >> 20);
    json!([frame, x, y, z, w])
}

/// The camera of a finishing move: where it is (in 512ths of a metre from the winner) and how it is turned.
fn camera(b: &[u8]) -> Result<Value> {
    let frames = word(b, 24)?;
    let (mut place, mut turns) = (vec![], vec![]);
    for t in 0..(word(b, 28)? as usize).min(b.len() / 12) {
        let from = word(b, 0x44 + t * 12)? as usize;
        for (frame, k) in keys(b, from, frames, 8)? {
            match word(b, 0x3c + t * 12)? {
                10 => place.push(json!([frame, half(k, 1), half(k, 2), half(k, 3)])),
                4 => turns.push(turned(frame, k)),
                _ => {}
            }
        }
    }
    Ok(json!({ "place": place, "turns": turns }))
}

/// The second fighter of a clip for two: their joints' turns, and a point of theirs (in mm) at a joint of the first.
fn second(b: &[u8]) -> Result<Option<Value>> {
    if !b.starts_with(b"MKA\x03") || word(b, 44)? & 1 != 0 {
        return Ok(None);
    }
    let (frames, tracks) = (word(b, 24)?, word(b, 28)? as usize);
    let (mut turns, mut place) = (Map::new(), vec![]);
    for t in 0..tracks.min(b.len() / 12) {
        let entry = 0x3c + t * 12;
        let (kind, joint, from) = (word(b, entry)?, word(b, entry + 4)?, word(b, entry + 8)? as usize);
        // Above are what they hold, in the same way.
        if joint >> 16 != 3 || !matches!(kind, 4 | 7) {
            continue;
        }
        let mut found = vec![];
        for (frame, k) in keys(b, from, frames, if kind == 7 { 20 } else { 8 })? {
            found.push(if kind == 7 {
                json!([frame, half(k, 1), half(k, 2), half(k, 3), half(k, 4), half(k, 6)])
            } else {
                turned(frame, k)
            });
        }
        if kind == 7 {
            place = found;
        } else {
            turns.insert((joint & 0xffff).to_string(), json!(found));
        }
    }
    Ok((!place.is_empty()).then(|| json!({ "turns": turns, "place": place })))
}

/// The clip of half a body, which the models' own clips lack: all turns, and the way (in mm) of the joint it hangs on.
fn alone(b: &[u8]) -> Result<Value> {
    let frames = word(b, 24)?;
    let (mut turns, mut place) = (Map::new(), vec![]);
    for t in 0..(word(b, 28)? as usize).min(b.len() / 12) {
        let entry = 0x3c + t * 12;
        let (kind, joint, from) = (word(b, entry)?, word(b, entry + 4)?, word(b, entry + 8)? as usize);
        let found = keys(b, from, frames, 8)?;
        match kind {
            1 => place.extend(found.iter().map(|(at, k)| json!([at, half(k, 1), half(k, 2), half(k, 3), 0, joint]))),
            4 => drop(turns.insert(joint.to_string(), found.iter().map(|(at, k)| turned(*at, k)).collect())),
            _ => {}
        }
    }
    Ok(json!({ "turns": turns, "place": place }))
}

/// The arenas that have the clips of falls, and those clips.
/// The arenas whose dust, smoke and weather the game shows.
const STAGES: [&str; 23] = [
    "beetlelair",
    "courtyard",
    "darkprison",
    "deadpool",
    "dka",
    "dragonmountain",
    "fallingcliff",
    "fortress",
    "hellsfoundry",
    "kangtomb",
    "katakombs",
    "kuatanpalace",
    "livingforest",
    "lostwarriors",
    "lower_mines",
    "netherbelly",
    "nexus_arena",
    "portal",
    "reddragon",
    "skytemple",
    "slaughterhouse",
    "thepit",
    "yinyang",
];
const PLACES: [&str; 5] = ["skytemple", "thepit", "dka", "hellsfoundry", "slaughterhouse"];
const FALLS: [&str; 6] = [
    "GN_AERIAL_2B_LOOP",
    "GN_SPIKE_LAND_1",
    "R_AIR_ROTATE_LOOP_2",
    "BF_DRAGON_SPIKE_LAND_1",
    "GN_SMASHER_1",
    "R_KIPUPB_6",
];

pub fn convert(disc: &dyn DiscFile, out: &dyn Vfs) -> Result<()> {
    let [effects, pairs, shots, falls] = read(disc)?;
    if effects.is_empty() {
        return Ok(());
    }
    let all = json!({ "effects": effects, "pairs": pairs, "shots": shots, "falls": falls });
    out.write("effects.json", &serde_json::to_vec(&all)?)
}

fn read(disc: &dyn DiscFile) -> Result<[Map<String, Value>; 4]> {
    let mut pak = Pak::open(disc)?;
    let [mut all, mut pairs, mut shots, mut falls] = std::array::from_fn(|_| Map::new());
    for e in pak.entries.clone() {
        let fighter = FINISH.iter().any(|f| f.0 == e.name);
        let stage = STAGES.contains(&e.name.as_str());
        let deaths = e.name == "fatalityanims";
        let falling = PLACES.contains(&e.name.as_str());
        if !fighter && !stage && !deaths && !falling {
            continue;
        }
        let bytes = pak.read(&e)?;
        for item in Archive::parse(&e.name, &bytes)?.items.iter().filter(|i| falling && i.kind == ANIMATION) {
            let name = item.name.to_uppercase();
            if let Some((_, name)) = name.split_once("__").filter(|n| FALLS.contains(&n.1)) {
                falls.insert(name.to_owned(), alone(item.data)?);
            }
        }
        if !fighter && !stage && !deaths {
            continue;
        }
        let mut own = Map::new();
        for entry in entries(&bytes, 0)? {
            if !entry.data.starts_with(b" CES") {
                own.extend(script(entry.data).map(|s| particles(&s, &e.name)).unwrap_or_default());
            } else if deaths {
                // A move's clips and its camera are together.
                let clips: Vec<_> = entries(entry.data, 1)?.into_iter().filter(|c| c.kind == ANIMATION).collect();
                for clip in &clips {
                    if clip.name.to_uppercase().starts_with("FAT_CAMERA") {
                        shots.insert(clips[0].name.to_uppercase(), camera(clip.data)?);
                    }
                    if ["_UPPER", "_LOWER", "_CHESTFALL"].iter().any(|end| clip.name.to_uppercase().ends_with(end)) {
                        pairs.insert(clip.name.to_uppercase(), alone(clip.data)?);
                    } else if let Some(two) = second(clip.data)? {
                        pairs.insert(clip.name.to_uppercase(), two);
                    }
                }
            }
        }
        if !own.is_empty() {
            all.insert(e.name, Value::Object(own));
        }
    }
    Ok([all, pairs, shots, falls])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disc_says_how_rain_falls_and_who_is_held() -> Result<()> {
        assert!(second(b"MKA").is_ok_and(|v| v.is_none()) && second(&[b'M', b'K', b'A', 3, 0]).is_err());
        let Some(path) = std::env::var_os("MKD_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let [all, pairs, shots, falls] = read(disc.data()?)?;
        assert_eq!(falls.len(), FALLS.len());
        assert!(falls.values().all(|f| f["turns"].as_object().is_some_and(|t| t.len() > 20) && f["place"][0][5] == 0));
        if let Some(to) = std::env::var_os("OK_EFFECTS_JSON") {
            std::fs::write(
                to,
                serde_json::to_vec(&json!({ "effects": all, "pairs": pairs, "shots": shots, "falls": falls }))?,
            )?;
        }
        // Steam rises and glass falls.
        assert!(all["hellsfoundry"]["hf_bowl_steam_1_pfx"]["speed"][1].as_f64().is_some_and(|y| y > 0.016));
        let colors = &all["hellsfoundry"]["hf_bowl_steam_1_pfx"]["colors"];
        assert_eq!(
            (&colors[0], &colors[1], &colors[4]),
            (&json!([255, 90, 0, 0]), &json!([255, 90, 0, 255]), &json!([128, 128, 128, 0]))
        );
        assert!(all["reddragon"]["glassbreak"]["fall"][1].as_f64().is_some_and(|y| y < -0.001));
        assert_eq!(all["slaughterhouse"]["sh_bird_1_pfx"]["middle"], json!([-45., 8., 40.]));
        for stage in ["skytemple", "yinyang"] {
            let rain = &all[stage]["rain"];
            assert_eq!((&rain["file"], &rain["most"]), (&json!(format!("{stage}/rain")), &json!(800.)));
            assert!(rain["speed"][1].as_f64().is_some_and(|y| (-0.31..-0.29).contains(&y)));
            assert_eq!(all[stage]["rain_splash_anim4x4_z"]["cells"], json!([4, 16]));
        }
        let bolt = &all["raiden"]["ele_bolt"];
        assert_eq!(all["raiden"]["bdexfs"]["rate"], 75.);
        let ring = &all["liukang"]["ringexp"];
        assert_eq!((&ring["fade"], &ring["life"]), (&json!([40., 60., 255., 0.]), &json!(59.)));
        assert_eq!((&ring["disc"][2], &ring["ring"][2]), (&json!(1.), &json!(1.)));
        assert_eq!(all["kenshi"]["kenshi_hit_flash"]["life"], 12.);
        assert_eq!((&bolt["file"], &bolt["cells"]), (&json!("raiden/ele_bolt"), &json!([4, 16])));
        let held = &pairs["FAT_ANI_3__FT_SPINERIP_1_BOTH"];
        assert_eq!(held["place"][0], json!([0, 12, 115, -128, 21, 24]));
        assert_eq!(held["turns"].as_object().map(Map::len), Some(25));
        let shot = &shots["FAT_ANI_1__FT_SPINERIP_1_2PLYR_START"];
        assert_eq!((shots.len(), &shot["place"][0]), (48, &json!([0, -683, 1251, 914])));
        assert_eq!(shot["turns"].as_array().map(Vec::len), Some(111));
        Ok(())
    }

    #[test]
    fn the_script_says_what_a_finishing_move_does() {
        let zero = 0f32.to_bits();
        let ops: [(u32, &[u32]); 9] = [
            (0x81, &[0, 209f32.to_bits()]),
            // What is done only the other way about: the jump over it says it has three words.
            (7, &[0, 0, 10, 48, 212]),
            (0x10, &[3]),
            (0x5cc, &[0]),
            (0x5bb, &[0, 14, 0]),
            (0x81, &[0, 230f32.to_bits()]),
            (0x12, &[0, 30]),
            (0x14, &[0, 3, zero, 0.5f32.to_bits(), zero]),
            (0x58c, &[0, 0, 30, 31, 0, 0, 0, 1]),
        ];
        let words = ops.iter().flat_map(|(call, given)| [&[*call, given.len() as u32], *given].concat()).collect();
        let script = Script { tables: vec![], strings: vec![], functions: vec![("cutintwo_fatality".into(), words)] };
        let found = cues(&script, "kabal").unwrap_or_default();
        let has = |cue: Value| assert!(found.contains(&cue), "{cue} is not in {found:?}");
        has(json!([0, 209., "cut", "led", true, 3]));
        has(json!([0, 230., "cut", "held 36 0 0.5 0 0 0 0", true, 16]));
        assert!(!found.iter().any(|c| c[2] == "bolt"));
    }
}

//! Preserve the style group order from the GLB. The general purpose glTF loader
//! indexes clips by name, which loses the distinction between martial arts.
use crate::arms::{self, ARMED};
use crate::book::Book;
use crate::fx::{Cue, Pair};
use crate::spar::trap::{End, TRAPS};
use crate::spar::{
    AIR_PUNCH, AIR_TIME, CAST, Finisher, GRAB, LOW_KICK, LUNGE, Motion, Player, ROUNDHOUSE, SPIN, STEPS, STRIKES,
    Special, TAKES,
};
use glam::{Mat4, Quat, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self as gltf, Channel, Clip, ModelData, Track};
use serde::Deserialize;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Deserialize)]
struct Index {
    animations: Vec<Animation>,
}
#[derive(Deserialize)]
struct Animation {
    name: String,
}

fn groups(bytes: &[u8]) -> Option<[Vec<String>; 4]> {
    let len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let list: Index = serde_json::from_slice(bytes.get(20..20 + len)?).ok()?;
    let mut styles = [const { vec![] }; 4];
    let mut count = 0;
    for a in list.animations {
        if a.name.starts_with("STANCE__") {
            count += 1;
        }
        if count > 3 {
            break;
        }
        if count > 0 {
            styles[count - 1].push(a.name);
        }
    }
    Some(styles)
}

const COMMON: &[&str] = &[
    "FLIP_FORWARD",
    "FLIP_BACKWARD",
    "REACT1",
    "DASH_FORWARD_1",
    "DASH_BACK",
    "BIGREACT7",
    "FACE1A",
    "GUT1A",
    "FACE1B",
    "GUT2A",
    "HEAD1A",
    "FOOTHIT1A",
    "FOOTHIT2B",
    "FOOT3A",
    "FACE3B",
    "GUT3A",
    "BIGREACT17",
    "BIGREACT24",
    "BIGREACT25",
    "BLOCK_A_LOOP",
    "DUCK_BLOCK_LOOP",
    "COMBO_BREAKER",
    "FT_DAZE_2",
    "AIR_KICK_1",
    "AIR_PUNCH_1",
    "GENERIC_THROW_REACH",
    "THROWER",
    "THROWEE",
];

/// The clips that take a weapon off the ground.
const PICK: &str = "SHARED_WEAPON_GRAB_";
const PICKS: [&str; arms::CLIPS] = [
    "SHARED_WEAPON_GRAB_1",
    "SHARED_WEAPON_GRAB_2",
    "SHARED_WEAPON_GRAB_3",
    "SHARED_WEAPON_GRAB_4",
    "SHARED_WEAPON_GRAB_5",
    "SHARED_WEAPON_GRAB_6",
    "SHARED_WEAPON_GRAB_7",
    "SHARED_WEAPON_GRAB_8",
    "SHARED_WEAPON_GRAB_9",
];

/// The clip of a fall, by where the blow landed.
fn fall(motion: Motion, reaction: usize) -> &'static str {
    match (motion, reaction) {
        (Motion::Thrown, _) => "SHARED_THROWEE",
        (Motion::Plunge, n) => TRAPS.get(n).map_or("", |t| t.falls),
        (Motion::Crash, n) => TRAPS.get(n).map_or("", |t| t.lands.unwrap_or(t.falls)),
        (Motion::Launch, 1) => "SHARED_BIGREACT25",
        (Motion::Launch, _) => "SHARED_BIGREACT7",
        (_, 1) => "SHARED_FOOT3A",
        (_, 2) => "SHARED_FACE3B",
        (_, 3) => "SHARED_GUT3A",
        _ => "SHARED_REACT1",
    }
}

/// The finishing move of each fighter: its name on the disc, and after how many ticks its winner is called.
// shortcut: the program calls the winner, not the scripts. The ticks are measured in a recording of the game, to about
// a tenth of a second; change here if its rule is ever known
pub fn finishing_move(id: &str) -> Option<(&'static str, u32)> {
    Some(match id.trim_end_matches("_alt") {
        "ashrah" => ("ASHRA_2", 378),
        "baraka" => ("BARAKA_2", 358),
        "boraicho" => ("BORAICHO_2", 1019),
        "cassius" => ("PUZZLE_4", 493),
        "dairou" => ("RIBRIP_2", 590),
        "ermac" => ("KENSHI_2", 692),
        "hotaru" => ("NECKTWIST", 548),
        "jade" => ("SPEAR2HEAD", 493),
        "kabal" => ("CUTINTWO", 490),
        "kenshi" => ("NECKJAB", 641),
        "kira" => ("KIRA_2", 388),
        "kobra" => ("HEARTRIP", 402),
        "limei" => ("HEADKICK", 420),
        "liukang" => ("SHUJINKO_1", 475),
        "mileena" => ("WEAPONKICKS", 562),
        "nightwolf" => ("NIGHTWOLF_1", 487),
        "noobsmoke" => ("CHINESESTAR", 539),
        "raiden" => ("RAIDEN_2", 382),
        "scorpion" => ("SPINERIP", 359),
        "shujinko" => ("SHUJINKO_2", 313),
        "sindel" => ("SINDEL", 406),
        "skab" => ("ARMCHEW", 683),
        "subzero" => ("SUBZERO_4", 849),
        "tanya" => ("NINJA_1", 550),
        _ => return None,
    })
}

pub const FATAL: &str = "FATAL";
pub const DOOMED: &str = "DOOMED";
/// The fall at the end of a finishing move, on the skeleton of those.
const COLLAPSE: &str = "COLLAPSE";
/// How the other stands until it begins.
const DAZED: &str = "DAZED";

/// Clips one after another, from these times on. The hips go on from where the last clip left them.
fn join(clips: &[(f32, &Clip)]) -> Clip {
    let mut out = Clip { duration: 0., channels: vec![] };
    for (at, clip) in clips {
        // Only the body goes on from where it is.
        let root = clip.channels.iter().find(|ch| matches!(ch.track, Track::T(_))).map(|ch| ch.node);
        for ch in &clip.channels {
            let same = |c: &&mut Channel| {
                c.node == ch.node && std::mem::discriminant(&c.track) == std::mem::discriminant(&ch.track)
            };
            let times = ch.times.iter().map(|t| t + at);
            let Some(whole) = out.channels.iter_mut().find(same) else {
                out.channels.push(Channel { times: times.collect(), ..ch.clone() });
                continue;
            };
            // The next may begin before the last is over.
            let keep = whole.times.partition_point(|t| t <= at);
            whole.times.truncate(keep);
            match &mut whole.track {
                Track::T(v) | Track::S(v) => v.truncate(keep),
                Track::R(v) => v.truncate(keep),
            }
            whole.times.extend(times);
            match (&mut whole.track, &ch.track) {
                (Track::T(a), Track::T(b)) => {
                    let goes = a.last().zip(b.first()).filter(|_| Some(ch.node) == root);
                    let step = goes.map_or(Vec3::ZERO, |(a, b)| (*a - *b).with_y(0.));
                    a.extend(b.iter().map(|v| *v + step));
                }
                (Track::R(a), Track::R(b)) => a.extend(b),
                (Track::S(a), Track::S(b)) => a.extend(b),
                _ => {}
            }
        }
        out.duration = out.duration.max(at + clip.duration);
    }
    out
}

/// The joints of a model in the world of a clip, by the disc's numbers.
pub fn stand(model: &ModelData, clip: &Clip, t: f32) -> impl Fn(u32) -> Mat4 {
    let pose = gltf::pose_globals(model, Some(clip), t, false);
    let nodes: HashMap<u32, usize> = model.joints.iter().filter_map(|&n| Some((number(model, n)?, n))).collect();
    move |joint| nodes.get(&joint).map_or(Mat4::IDENTITY, |&n| pose[n])
}

/// The disc's number of a joint: 9 for `bone_1009`.
pub fn number(model: &ModelData, node: usize) -> Option<u32> {
    u32::from_str_radix(model.nodes[node].name.strip_prefix("bone_10")?, 16).ok()
}

/// The clip of the one who is held in a clip for two. The disc has a point of theirs at a joint of the first.
fn held(model: &ModelData, first: &Clip, pair: &Pair) -> Clip {
    let node = |joint: u32| model.joints.iter().copied().find(|&n| number(model, n) == Some(joint));
    let mut out = Clip { duration: first.duration, channels: vec![] };
    for (joint, keys) in &pair.turns {
        let Some(node) = node(*joint) else { continue };
        // The last key is the first again.
        let keys = &keys[..keys.len().saturating_sub(1).max(1)];
        out.channels.push(Channel {
            node,
            times: keys.iter().map(|k| k.0 / 60.).collect(),
            track: Track::R(keys.iter().map(|k| Quat::from_xyzw(k.1, k.2, k.3, k.4).normalize()).collect()),
        });
    }
    let Some(root) = node(0) else { return out };
    // Each has their clips in their own space, and faces the other.
    let face = Quat::from_rotation_y(std::f32::consts::PI);
    let place = |k: &(f32, f32, f32, f32, u32, u32)| {
        let t = k.0 / 60.;
        let to = stand(model, first, t)(k.5).w_axis.truncate();
        let hips = stand(model, &out, t);
        let at = hips(k.4).transform_point3(Vec3::new(k.1, k.2, k.3) / 1000.) - hips(0).w_axis.truncate();
        face * to - at
    };
    let keys = &pair.place[..pair.place.len().saturating_sub(1).max(1)];
    let track = Track::T(keys.iter().map(place).collect());
    out.channels.push(Channel { node: root, times: keys.iter().map(|k| k.0 / 60.).collect(), track });
    out
}

/// The clips a fighter wins with: their own, by the number the scripts play, or their style's.
fn victory(list: &[String], round: bool) -> Option<&String> {
    let own = if round { "CHAR_VICTORY_LOOP__" } else { "CHAR_VICTORY_INTO__" };
    list.iter().find(|n| n.starts_with(own)).or_else(|| {
        list.iter().find(|n| {
            n.starts_with("CHAR_ANI_")
                && (n.contains("__V_") || n.contains("__DK_VICTORY"))
                && n.contains("LOOP") == round
        })
    })
}

/// A finishing move: what the winner does, what is done to the other, and when each of the winner's clips begins.
pub type Finish = (Clip, Clip, Vec<f32>);

/// Where the hips are first in a clip.
pub fn stands(clip: &Clip) -> Vec3 {
    let first = clip.channels.iter().find_map(|ch| match &ch.track {
        Track::T(v) => v.first().copied(),
        _ => None,
    });
    first.unwrap_or_default().with_y(0.)
}

/// The tick a frame comes at, where the script changes how fast it plays: from which frame on, and the rate.
pub fn pace(rates: &[(f32, f32)], frame: f32) -> f32 {
    let (mut tick, mut from, mut rate) = (0., 0., 1.);
    for &(at, next) in rates.iter().take_while(|r| r.0 < frame) {
        tick += (at - from) / rate;
        (from, rate) = (at, next);
    }
    tick + (frame - from) / rate
}

/// How the names end of the clips that stages have for falls.
const FALLING: &str = "__FALLING";

/// Puts the clips of falls beside those that all fighters share.
pub fn falling(common: &mut ModelData, falls: &HashMap<String, Pair>) {
    for (name, whole) in falls.iter().filter(|f| !f.1.place.is_empty()) {
        let mut clip = alone(common, whole);
        // (`settle` takes the converter's times, which are twice as long)
        clip.duration *= 2.;
        clip.channels.iter_mut().flat_map(|ch| &mut ch.times).for_each(|t| *t *= 2.);
        common.clips.insert(format!("{name}{FALLING}"), clip);
    }
}

/// A clip as the disc has it, on the bones of a model.
fn alone(model: &ModelData, half: &Pair) -> Clip {
    let node = |joint: u32| model.joints.iter().copied().find(|&n| number(model, n) == Some(joint));
    // The last key is the first again.
    let end = |n: usize| n.saturating_sub(1).max(1);
    let mut out = Clip { duration: 0., channels: vec![] };
    for (joint, keys) in &half.turns {
        let (Some(node), keys) = (node(*joint), &keys[..end(keys.len())]) else { continue };
        let track = Track::R(keys.iter().map(|k| Quat::from_xyzw(k.1, k.2, k.3, k.4).normalize()).collect());
        out.channels.push(Channel { node, times: keys.iter().map(|k| k.0 / 60.).collect(), track });
    }
    let keys = &half.place[..end(half.place.len())];
    if let Some(node) = node(keys[0].5) {
        let track = Track::T(keys.iter().map(|k| Vec3::new(k.1, k.2, k.3) / 1000.).collect());
        out.channels.push(Channel { node, times: keys.iter().map(|k| k.0 / 60.).collect(), track });
    }
    out.duration = out.channels.iter().filter_map(|ch| ch.times.last().copied()).fold(0., f32::max);
    out
}

/// The other cut in two: the hips go on with one clip and the back with another, whose way is put into the back's joint.
fn split(model: &ModelData, upper: &Clip, lower: Option<&Clip>, last: &Clip, from: f32) -> Option<Clip> {
    let back = model.joints.iter().copied().find(|&n| number(model, n) == Some(3))?;
    let above = |n: usize| std::iter::successors(Some(n), |n| model.nodes[*n].parent).any(|n| n == back);
    let mut out = Clip { duration: upper.duration, channels: vec![] };
    out.channels.extend(upper.channels.iter().filter(|ch| above(ch.node) && ch.node != back).cloned());
    if let Some(lower) = lower {
        out.duration = out.duration.max(lower.duration);
        out.channels.extend(lower.channels.iter().filter(|ch| !above(ch.node)).cloned());
    }
    // Until then the back is where it always is.
    let (mut times, mut moves, mut turns) = (vec![-0.001], vec![model.nodes[back].t], vec![]);
    let parent = model.nodes[back].parent?;
    let start = |clip: &Clip, t: f32| gltf::pose_globals(model, Some(clip), t, false);
    let (then, first) = (start(last, from), start(upper, 0.));
    let hips = model.joints.iter().copied().find(|&n| number(model, n) == Some(0))?;
    // Both go on from where the whole body was.
    let shift =
        |a: &[Mat4], b: &[Mat4]| Mat4::from_translation((a[hips].w_axis - b[hips].w_axis).truncate().with_y(0.));
    // The upper one has its way in the back's joint, as if that hung on nothing.
    let own = |pose: &[Mat4]| pose[parent].inverse() * pose[back];
    let up = Mat4::from_translation((then[back].w_axis - own(&first).w_axis).truncate().with_y(0.));
    let down = lower.map_or(Mat4::IDENTITY, |l| shift(&then, &start(l, 0.)));
    for i in 0..=(out.duration * 60.) as u32 {
        let t = i as f32 / 60.;
        let base = match lower {
            Some(l) => down * start(l, t)[parent],
            None => start(last, from + t)[parent],
        };
        let (_, turn, place) = (base.inverse() * up * own(&start(upper, t))).to_scale_rotation_translation();
        times.push(t);
        moves.push(place);
        turns.push(turn);
    }
    out.channels.push(Channel { node: back, times: times[1..].to_vec(), track: Track::R(turns) });
    out.channels.push(Channel { node: back, times, track: Track::T(moves) });
    Some(out)
}

/// `apart`: the frame the other is cut in two at, whose halves go on with their own clips.
pub fn finish(model: &ModelData, id: &str, pairs: &HashMap<String, Pair>, apart: Option<f32>) -> Option<Finish> {
    let (key, _) = finishing_move(id)?;
    let named = |kind: &str| {
        let mut names: Vec<&String> = model.clips.keys().filter(|n| n.starts_with(kind) && n.contains(key)).collect();
        names.retain(|n| !["_START", "_2PLYR_BOTH"].iter().any(|end| n.ends_with(end)));
        names.sort();
        names
    };
    // The script ends the clip early, and goes round in the next one until the camera has nothing left but the third.
    let early = if key == "BORAICHO_2" { [280. / 60., 190. / 60.] } else { [0.; 2] };
    let mut from = 0.;
    let (mut parts, mut starts, mut both, mut last) = (vec![], vec![], None, 0.);
    for name in named("FAT_ANI_") {
        let clip = &model.clips[name];
        parts.push((from, clip));
        if name.ends_with("_BOTH") {
            both = Some((from, clip, pairs.get(name)));
        }
        last = from;
        let lasts = early.get(starts.len()).copied().filter(|t| *t > 0.);
        starts.push(from);
        from += lasts.unwrap_or(clip.duration);
        let mut again = last + clip.duration;
        while again < from - 0.05 {
            parts.push((again, clip));
            again += clip.duration;
        }
    }
    let victims = named("FAT_REACT_");
    let mut first = model.clips[*victims.first()?].clone();
    // Some are made about the other's own place. The clip that both start from has it.
    if stands(&first).length() < 0.3 {
        let start = pairs.iter().find(|(name, _)| starts_pair(name, key));
        if let Some((clip, pair)) = start.and_then(|(name, pair)| Some((model.clips.get(name)?, pair))) {
            let place = stands(&held(model, clip, pair)) - stands(&first);
            for ch in &mut first.channels {
                if let Track::T(v) = &mut ch.track {
                    v.iter_mut().for_each(|v| *v += place);
                }
            }
        }
    }
    let waits;
    let mut other = vec![];
    if early[0] > 0. {
        let mut dazed = model.clips.get(DAZED)?.clone();
        let place = stands(&first) - stands(&dazed);
        for ch in &mut dazed.channels {
            if let Track::T(v) = &mut ch.track {
                v.iter_mut().for_each(|v| *v += place);
            }
        }
        waits = dazed;
        let dazed = &waits;
        let n = (0..).map(|n| n as f32 * dazed.duration).take_while(|t| *t < early[0]);
        other.extend(n.map(|t| (t, dazed)));
        other.push((275. / 60., &first));
    } else {
        other.push((0., &first));
    }
    let together = both.and_then(|(at, clip, pair)| Some((at, held(model, clip, pair?))));
    if let Some((at, clip)) = &together {
        other.push((*at, clip));
    }
    // The second reaction follows what they did together. Otherwise it is of a part cut off.
    if let Some(name) = victims.get(1).filter(|_| both.is_some()) {
        other.push((last, &model.clips[*name]));
    }
    let halves = apart.map(|t| t / 60.).and_then(|t| {
        let half = |ends: &[&str]| {
            let found = pairs.iter().find(|(n, _)| n.contains(key) && ends.iter().any(|end| n.ends_with(end)));
            found.filter(|(_, half)| !half.place.is_empty()).map(|(_, half)| alone(model, half))
        };
        let lower = half(&["_LOWER"]);
        Some((t, split(model, &half(&["_UPPER", "_CHESTFALL"])?, lower.as_ref(), &first, t)?))
    });
    if let Some((at, clip)) = &halves {
        other.push((*at, clip));
    }
    // Whoever is left standing or in the air, where the disc goes on with parts of the body, falls down.
    if halves.is_none()
        && let (Some(&(at, clip)), Some(drop)) = (other.last(), model.clips.get(COLLAPSE))
    {
        let hips = clip.channels.iter().find_map(|ch| match &ch.track {
            Track::T(v) => v.last().map(|v| v.y),
            _ => None,
        });
        if hips.is_some_and(|y| y > 0.5) {
            other.push((at + clip.duration + 0.2, drop));
        }
    }
    (!parts.is_empty()).then(|| (join(&parts), join(&other), starts))
}

/// Whether a clip is the one that both start a finishing move from.
pub fn starts_pair(name: &str, key: &str) -> bool {
    name.contains("_2PL") && name.contains(key) && !name.contains(&format!("{key}PL"))
}

/// The disc ends every clip on its first pose, for those that go round. The others stay in their last one.
pub fn settle(model: &mut ModelData) {
    // The converter took a clip's frames for thirtieths of a second. The fall of a body in them says sixtieths.
    for clip in model.clips.values_mut() {
        clip.duration *= 0.5;
        clip.channels.iter_mut().flat_map(|ch| &mut ch.times).for_each(|t| *t *= 0.5);
    }
    let round = |name: &str| ["STANCE", "WALK", "LOOP", "DAZE"].iter().any(|w| name.contains(w));
    for (_, clip) in model.clips.iter_mut().filter(|(name, _)| !round(name)) {
        for ch in &mut clip.channels {
            if let Track::R(v) = &mut ch.track
                && let [.., held, last] = v.as_mut_slice()
            {
                *last = *held;
            }
        }
    }
}

/// Readies the clips of the finishing moves.
pub fn finishers(deaths: &mut ModelData, common: &ModelData) {
    if let Some((_, clip)) = common.clips.iter().find(|(name, _)| name.starts_with("FACE3B__")) {
        adopt(deaths, COLLAPSE, clip, &common.nodes);
    }
    if let Some((_, clip)) = common.clips.iter().find(|(name, _)| name.starts_with("FT_DAZE_2__")) {
        adopt(deaths, DAZED, clip, &common.nodes);
    }
    settle(deaths);
}

/// Another model's clip on this one's bones of the same names.
pub fn adopt(model: &mut ModelData, name: &str, clip: &Clip, from: &[gltf::Node]) {
    let names: HashMap<_, _> = model.nodes.iter().enumerate().map(|(i, n)| (n.name.as_str(), i)).collect();
    let mut clip = clip.clone();
    clip.channels.retain_mut(|ch| {
        let node = names.get(from[ch.node].name.as_str());
        ch.node = node.copied().unwrap_or(ch.node);
        node.is_some()
    });
    model.clips.insert(name.to_owned(), clip);
}

// Shared clips were exported with a reference skeleton. Remap each channel
// by bone name, as the skin indices differ even between alternate costumes.
pub fn prepare(bytes: &[u8], model: &mut ModelData, common: &ModelData, book: Book) -> Moves {
    let mut moves = Moves { groups: groups(bytes).unwrap_or_default(), book, ..Moves::default() };
    for (name, clip) in &common.clips {
        if let Some((tag, _)) = name.split_once("__")
            && (COMMON.contains(&tag)
                || name.ends_with(FALLING)
                || tag.starts_with("WEAPON_GRAB_")
                || tag.starts_with("GETUP_BACK_")
                || tag.starts_with("GETUP_FRONT_"))
        {
            adopt(model, &format!("SHARED_{tag}"), clip, &common.nodes);
        }
    }
    settle(model);
    moves.joint = vec![None; model.nodes.len()];
    for (i, &n) in model.joints.iter().enumerate() {
        moves.joint[n] = Some(i);
    }
    moves.measure(model, &[], 0..2);
    let mut list: Vec<String> = model.clips.keys().cloned().collect();
    list.sort();
    if let Some(name) = victory(&list, false) {
        let won = &moves.book.victory;
        let between = won.clips.iter().filter_map(|n| {
            let own = format!("CHAR_ANI_{}__", n.checked_sub(399)?);
            list.iter().find(|name| name.starts_with(&own))
        });
        let mut parts = vec![(0., &model.clips[name])];
        for next in between {
            let (at, clip) = parts[parts.len() - 1];
            parts.push((at + clip.duration, &model.clips[next]));
        }
        let whole = join(&parts);
        moves.book.win = ((whole.duration * 60. - won.cut) / won.rate) as u32;
        model.clips.insert(name.clone(), whole);
    }
    // They get up from how they came to lie.
    let mut rises: Vec<&String> = model.clips.keys().filter(|n| n.starts_with("SHARED_GETUP_")).collect();
    rises.sort();
    let shape = |clip: &Clip, t: f32| {
        let pose = gltf::pose_globals(model, Some(clip), t, false);
        let root = pose[model.joints[0]].w_axis.truncate();
        model.joints.iter().map(|&j| pose[j].w_axis.truncate() - root).collect::<Vec<_>>()
    };
    let starts: Vec<_> = rises.iter().map(|n| (*n, shape(&model.clips[*n], 0.))).collect();
    for (motion, reaction) in [
        (Motion::Fall, 0),
        (Motion::Fall, 1),
        (Motion::Fall, 2),
        (Motion::Fall, 3),
        (Motion::Launch, 0),
        (Motion::Launch, 1),
        (Motion::Thrown, 0),
        (Motion::Crash, TRAPS.iter().position(|t| t.end != End::Death).unwrap_or(0)),
    ] {
        let name = fall(motion, reaction);
        let Some(clip) = model.clips.get(name) else { continue };
        let mut end = shape(clip, (Player::seconds(motion)).min(clip.duration));
        if motion == Motion::Crash {
            end = shape(clip, clip.duration);
        }
        if motion == Motion::Thrown {
            // Shown in the thrower's space, which faces the other way.
            end = shape(clip, clip.duration);
            end.iter_mut().for_each(|p| p.z = -p.z);
        }
        let away = |s: &Vec<Vec3>| s.iter().zip(&end).map(|(a, b)| a.distance_squared(*b)).sum::<f32>();
        if let Some((rise, _)) = starts.iter().min_by(|a, b| away(&a.1).total_cmp(&away(&b.1))) {
            moves.rises.insert(name, (*rise).clone());
        }
    }
    let joint = |name: &str| model.joints.iter().position(|&n| model.nodes[n].name == name);
    if let (Some(chest), Some(neck), Some(head)) = (joint("bone_1006"), joint("bone_100d"), joint("bone_1010")) {
        let under = |top: usize| {
            let above = |&n: &usize| std::iter::successors(Some(n), |n| model.nodes[*n].parent);
            model.joints.iter().map(|n| above(n).any(|a| a == model.joints[top])).collect()
        };
        let pivot = |j: usize| model.inverse_bind[j].inverse().w_axis.truncate();
        moves.neck = Some(Neck { chest, parts: [(neck, pivot(neck), under(neck)), (head, pivot(head), under(head))] });
    }
    moves
}

/// The chest, then the neck and the head: their joints, where those are in the bind pose, and all they carry.
struct Neck {
    chest: usize,
    parts: [(usize, Vec3, Vec<bool>); 2],
}

/// As far as a head turns from the chest.
const TURN: f32 = 1.2;

pub struct Moves {
    pub book: Book,
    peak: [[f32; 16]; 4],
    groups: [Vec<String>; 4],
    joint: Vec<Option<usize>>,
    rises: HashMap<&'static str, String>,
    neck: Option<Neck>,
    pub finish: Option<Finisher>,
    pub shot: Option<crate::fx::Shot>,

    pub cues: Vec<Cue>,
}

impl Default for Moves {
    fn default() -> Self {
        Self {
            book: Book::default(),
            peak: [[0.; 16]; 4],
            groups: Default::default(),
            joint: vec![],
            rises: HashMap::new(),
            neck: None,
            finish: None,
            shot: None,
            cues: vec![],
        }
    }
}

type Locals = Vec<(Option<Quat>, Option<Vec3>)>;

impl Moves {
    // The GLBs contain poses, but no contact markers. Measure the first
    // extension of the fists or toes relative to the animated pelvis. This
    // keeps a style's attack timing, reach and hit pose tied to the same clip.
    pub fn measure(&mut self, model: &ModelData, grips: &[crate::grip::Grip], styles: Range<usize>) {
        let mut list: Vec<_> = model.clips.keys().cloned().collect();
        list.sort();
        if list.is_empty() {
            return;
        }
        let node = |name: &str| model.nodes.iter().position(|n| n.name == name);
        let Some(root) = node("bone_1000") else { return };
        let hands = [node("bone_101c"), node("bone_101d")];
        let feet = [node("bone_100a"), node("bone_100b")];
        for style in styles {
            for (i, base) in STRIKES.into_iter().enumerate() {
                if matches!(i, 6 | 7 | CAST | GRAB | AIR_PUNCH) {
                    continue;
                }
                let name = self.clip(&list, Motion::Strike(i), style);
                if !name.starts_with("ATTACK") && !name.starts_with("DUCK_ATTACK") {
                    continue;
                }
                let clip = &model.clips[name];
                let armed = style >= 2 && !name.contains("KICK");
                let kick = !armed && matches!(i, 2 | 5 | ROUNDHOUSE | LOW_KICK | SPIN);
                let limbs = if kick { feet } else { hands };
                let mut best = (0., 0.);
                for step in 3..=17 {
                    let fraction = step as f32 / 26.;
                    let pose = gltf::pose_globals(model, Some(clip), clip.duration * fraction, false);
                    if armed {
                        for grip in grips {
                            let tip =
                                (pose[model.joints[grip.joint + grip.part]] * grip.mount).transform_point3(grip.tip);
                            let extension = tip.z - pose[root].w_axis.z;
                            if extension > best.0 {
                                best = (extension, fraction);
                            }
                        }
                    }
                    for limb in limbs.into_iter().flatten() {
                        let extension = pose[limb].w_axis.z - pose[root].w_axis.z;
                        if extension > best.0 {
                            best = (extension, fraction);
                        }
                    }
                }
                if best.0 < 0.20 {
                    continue;
                }
                let duration = (clip.duration * 60.).round() as u32;
                let mut stats = base;
                stats.duration = duration.clamp(base.duration.saturating_sub(6), base.duration + 6);
                stats.contact = (stats.duration as f32 * best.1).round() as u32;
                stats.contact = stats.contact.clamp(base.contact - 3, base.contact + 4);
                // Include the target's body radius and the glove/boot.
                stats.reach = ((best.0 * 1000.) as i32 + 335).clamp(base.reach - 165, base.reach + 95);
                if armed {
                    stats.reach = ((best.0 * 1000.) as i32 + 295).clamp(base.reach + 110, 2220);
                    stats.duration = duration.clamp(base.duration, base.duration + 16);
                    stats.contact = (stats.duration as f32 * best.1).round() as u32;
                    stats.contact = stats.contact.clamp(base.contact, base.contact + 10);
                }
                self.book.base[style][i] = stats;
                self.peak[style][i] = best.1;
            }
            for i in 0..self.book.steps.len() {
                let step = &self.book.steps[i];
                if step.style != style {
                    continue;
                }
                let name = self.clip(&list, Motion::Strike(STEPS + i), style);
                if !name.contains("ATTACK") {
                    continue;
                }
                let clip = &model.clips[name];
                // The farthest it gets while it hits.
                let far = (step.strike.contact..=step.strike.chain).step_by(3).fold(0_f32, |far, tick| {
                    let at = step.frame(tick as f32) / 60.;
                    let pose = gltf::pose_globals(model, Some(clip), at.min(clip.duration), false);
                    let limbs = hands.iter().chain(&feet).flatten().map(|l| pose[*l].w_axis.z);
                    let tips = grips.iter().map(|grip| {
                        (pose[model.joints[grip.joint + grip.part]] * grip.mount).transform_point3(grip.tip).z
                    });
                    limbs.chain(tips).fold(far, |far, z| far.max(z - pose[root].w_axis.z))
                });
                self.book.steps[i].recover(clip.duration * 60.);
                let strike = &mut self.book.steps[i].strike;
                // Not less than two bodies that touch.
                strike.reach = ((far * 1000.) as i32 + 335).clamp(1380, 2220);
            }
        }
    }

    /// The clips of a weapon from the ground, and how their strikes reach with it.
    pub fn arm(&mut self, model: &mut ModelData, clips: &ModelData, grip: &crate::grip::Grip) {
        for (name, clip) in &clips.clips {
            adopt(model, name, clip, &clips.nodes);
        }
        self.groups[ARMED] = clips.clips.keys().cloned().collect();
        self.groups[ARMED].sort();
        self.measure(model, &[*grip], ARMED..ARMED + 1);
        let hand = model.joints.iter().copied().find(|&n| number(model, n) == Some(25));
        self.book.picks = (1..=arms::CLIPS)
            .filter_map(|n| {
                let clip = model.clips.get(&format!("{PICK}{n}"))?;
                let hips = model.joints[0];
                let from = gltf::pose_globals(model, Some(clip), 0., false)[hips].w_axis;
                let pose = gltf::pose_globals(model, Some(clip), TAKES as f32 / 60., false);
                let at = pose[hand?].w_axis;
                Some([from, pose[hips].w_axis].map(|p| Vec2::new(at.z - p.z, at.x - p.x)))
            })
            .collect();
    }

    pub fn weapon_ready(&self) -> bool {
        self.groups[2].iter().any(|name| name.starts_with("ATTACK"))
    }

    fn clip<'a>(&'a self, list: &'a [String], motion: Motion, style: usize) -> &'a str {
        let order = &self.groups[style];
        if let Motion::Strike(n) = motion
            && let Some(step) = n.checked_sub(STEPS).and_then(|n| self.book.steps.get(n))
        {
            let at = step.clip;
            let name = if at > 20 { format!("DUCK_ATTACK{}__", at - 20) } else { format!("ATTACK{at}__") };
            if let Some(own) = self.groups[step.style].iter().find(|s| s.starts_with(&name)) {
                return own;
            }
        }
        let find = |prefix: &str| order.iter().chain(list).find(|s| s.starts_with(prefix)).map(String::as_str);
        let attack = |kind: &str, index: usize| {
            order.iter().filter(|s| s.starts_with("ATTACK") && s.contains(kind)).nth(index).map(String::as_str)
        };
        let fixed = match motion {
            Motion::Idle => "STANCE__",
            Motion::Forward => "WALK_FORWARD__",
            Motion::Back => "WALK_BACKWARD__",
            Motion::Circle(-1) => "WALK_LEFT__",
            Motion::Circle(_) => "WALK_RIGHT__",
            Motion::Throw => "SHARED_THROWER",
            Motion::Thrown => "SHARED_THROWEE",
            Motion::Dash(-1) => "SHARED_DASH_BACK",
            Motion::Dash(_) => "SHARED_DASH_FORWARD_1",
            Motion::Guard if style >= 2 => "WEAPON_BLOCK_LOOP__",
            Motion::LowGuard if style >= 2 => "WEAPON_DUCK_BLOCK_LOOP__",
            Motion::Guard => "SHARED_BLOCK_A_LOOP",
            Motion::LowGuard => "SHARED_DUCK_BLOCK_LOOP",
            Motion::Crouch => "DUCK_STANCE__",
            Motion::Pick => "SHARED_WEAPON_GRAB_9",
            Motion::Jump => "JUMP_UP__",
            Motion::Hit => "SHARED_FACE1A",
            Motion::BodyHit => "SHARED_GUT1A",
            Motion::Fall | Motion::Launch | Motion::Plunge | Motion::Crash => fall(motion, 0),
            Motion::Rise => "SHARED_GETUP_BACK_6",
            Motion::Fatal => FATAL,
            Motion::Doomed => DOOMED,
            Motion::Stagger | Motion::Frozen => "SHARED_FT_DAZE_2",
            Motion::Breaker => "SHARED_COMBO_BREAKER",
            Motion::Win => "VICTORY_INTO__",
            Motion::Victory => "VICTORY_LOOP__",
            Motion::Strike(0) if style >= 2 => "ATTACK1__",
            Motion::Strike(1) if style >= 2 => "ATTACK2__",
            Motion::Strike(9) if style >= 2 => "ATTACK3__",
            Motion::Strike(LUNGE) if style >= 2 => "ATTACK4__",
            Motion::Strike(SPIN) if style >= 2 => "ATTACK5__",
            Motion::Strike(i) => match i {
                0 => attack("PUNCH", 0).unwrap_or("ATTACK1__"),
                1 => attack("PUNCH", 1).unwrap_or("ATTACK2__"),
                2 => attack("KICK", 0).unwrap_or("ATTACK3__"),
                3 => "DUCK_ATTACK1__",
                4 => "DUCK_ATTACK2__",
                5 => attack("SWEEP", 0).unwrap_or("DUCK_ATTACK4__"),
                6 => "SHARED_AIR_KICK_1",
                7 => attack("KICK", 1).unwrap_or("ATTACK4__"),
                ROUNDHOUSE => attack("KICK", 1).unwrap_or("ATTACK4__"),
                LOW_KICK => "DUCK_ATTACK3__",
                GRAB => "SHARED_GENERIC_THROW_REACH",
                LUNGE => attack("PUNCH", 2).or_else(|| attack("AXE", 0)).unwrap_or("ATTACK2__"),
                SPIN => attack("KICK", 3).or_else(|| attack("KICK", 2)).unwrap_or("ATTACK4__"),
                AIR_PUNCH => "SHARED_AIR_PUNCH_1",
                CAST => "CHAR_ANI_1__",
                _ => attack("PUNCH", 2).unwrap_or("ATTACK2__"),
            },
        };
        // An exact match handles clip names returned by attack(), including
        // names which repeat in multiple groups.
        find(fixed).or_else(|| find("STANCE__")).unwrap_or(&list[0])
    }

    fn sample(
        &self,
        model: &ModelData,
        list: &[String],
        p: Player,
        (motion, frame, style): (Motion, u32, usize),
    ) -> Locals {
        // Which clips it goes through. Without a list, those that follow the first.
        let part = |i: u8| {
            let clips = &self.book.fact(p.special).filter(|f| f.clips.len() > 1)?.clips;
            clips.get(usize::from(i)).or(clips.last()).copied()
        };
        let custom = match (motion, p.special) {
            (Motion::Strike(CAST), Special::Spear(n)) => Some(if frame >= 31 { n + 2 } else { n }),
            (Motion::Strike(CAST), Special::Ice(n) | Special::Bolt(n) | Special::Ground(n)) => Some(n),
            (Motion::Strike(CAST), Special::Slam(n) | Special::Quake(n) | Special::Stun(n)) => Some(n),
            (Motion::Strike(7), Special::Charge(n) | Special::Blink(n) | Special::Parry(n) | Special::Clone(n)) => {
                Some(n)
            }
            (Motion::Strike(7), Special::Heal(n) | Special::Hide(n)) => Some(n),
            (Motion::Strike(7), Special::Fly(n) | Special::Trip(n)) => {
                let i = u8::from(frame >= 9) + u8::from(frame >= 27);
                part(i).or(Some(n + i))
            }
            _ => None,
        };
        let signature = custom
            .and_then(|n| {
                let prefix = format!("CHAR_ANI_{n}__");
                list.iter().find(|name| name.starts_with(&prefix))
            })
            .or_else(|| match motion {
                Motion::Win | Motion::Victory => victory(list, motion == Motion::Victory),
                _ => None,
            });
        let shared = match (motion, p.reaction) {
            (Motion::Hit, 1) => "SHARED_FACE1B",
            (Motion::BodyHit, 1) => "SHARED_FOOTHIT1A",
            (Motion::BodyHit, 2) => "SHARED_GUT2A",
            (Motion::BodyHit, 3) => "SHARED_HEAD1A",
            (Motion::Fall | Motion::Launch | Motion::Plunge | Motion::Crash, n) => fall(motion, n),
            (Motion::Pick, n) => PICKS[n % arms::CLIPS],
            (Motion::Jump, 1) => "SHARED_FLIP_FORWARD",
            (Motion::Jump, 2) => "SHARED_FLIP_BACKWARD",
            (Motion::Rise, n) => self.rises.get(fall(p.previous.0, n)).map_or("", String::as_str),
            _ => "",
        };
        let shared = model.clips.contains_key(shared).then_some(shared);
        let name = signature.map(String::as_str).or(shared);
        let clip = &model.clips[name.unwrap_or_else(|| self.clip(list, motion, style))];
        let dur = clip.duration.max(0.001);
        let mut t = Player::fraction(motion, frame).map_or((frame as f32 / 60.) % dur, |x| x * dur);
        if matches!(motion, Motion::Hit | Motion::BodyHit | Motion::Fall | Motion::Launch) {
            t = (frame as f32 / 60.).min(dur);
        }
        if matches!(motion, Motion::Fatal | Motion::Doomed | Motion::Crash) {
            let since = TRAPS.get(p.reaction).filter(|_| motion == Motion::Crash).map_or(0., |t| t.since);
            t = ((frame as f32 + since) / 60.).min(dur);
        }
        if motion == Motion::Plunge && TRAPS.get(p.reaction).is_some_and(|t| t.jaws.is_some()) {
            t = (frame as f32 / 60.).min(dur);
        }
        if motion == Motion::Win {
            t = (frame as f32 / 60. * self.book.victory.rate).min(dur);
        }
        if let Motion::Strike(i) = motion
            && let Some(step) = i.checked_sub(STEPS).and_then(|i| self.book.steps.get(i))
        {
            t = (step.frame(frame as f32) / 60.).min(dur);
        } else if let Motion::Strike(i @ 0..STEPS) = motion {
            let stats = self.book.base[style][i];
            let peak = self.peak[style][i];
            let phase = if peak == 0. {
                frame as f32 / stats.duration as f32
            } else if frame <= stats.contact {
                peak * frame as f32 / stats.contact as f32
            } else {
                peak + (1. - peak) * (frame - stats.contact) as f32 / (stats.duration - stats.contact) as f32
            };
            t = dur * phase.min(1.);
        }
        // Use the stride length from the root track. The simulation owns
        // world translation, so scaling the cycle keeps planted feet still.
        if matches!(motion, Motion::Forward | Motion::Back | Motion::Circle(_))
            && let Some((a, b)) = clip.channels.iter().find_map(|ch| match &ch.track {
                Track::T(v) => Some((*v.first()?, *v.last()?)),
                _ => None,
            })
        {
            let stride = (b - a).length().clamp(0.65, 3.5);
            t = (frame as f32 * p.step_speed * 0.001 / stride).fract() * dur;
        }
        if motion == Motion::Strike(7) && matches!(p.special, Special::Fly(_) | Special::Trip(_)) {
            t = dur
                * if frame < 9 {
                    frame as f32 / 9.
                } else if frame < 27 {
                    (frame - 9) as f32 / 18.
                } else {
                    (frame - 27) as f32 / 19.
                };
        }
        // The disc says when a special lands: the clip is there by then, and ends with the move.
        if matches!(motion, Motion::Strike(7 | CAST))
            && p.special.lands()
            && let Some(f) = self.book.fact(p.special)
        {
            t = (frame as f32 / 60. * f.rate).min(dur);
        }
        if motion == Motion::Frozen {
            t = 0.;
        }
        if motion == Motion::Jump {
            // When each leaves the ground and is back on it, in ticks; the landing goes on as it is.
            let (from, to) = [(0., 38.), (10., 62.), (8., 51.)][p.reaction.min(2)];
            let ground = AIR_TIME as f32;
            let frame = frame as f32;
            t = (if frame < ground { from + (to - from) * frame / ground } else { to + frame - ground } / 60.).min(dur);
        }
        if motion == Motion::Strike(CAST) && matches!(p.special, Special::Spear(_)) {
            t = if frame < 31 {
                (frame as f32 / 20.).min(0.83) * dur
            } else {
                ((frame - 31) as f32 / 17.).min(1.) * dur
            };
        }
        let first = model.nodes.iter().position(|n| n.name.starts_with(crate::grip::WEAPON)).unwrap_or(usize::MAX);
        let mut result = vec![(None, None); model.joints.len()];
        for ch in &clip.channels {
            let Some(index) = self.joint[ch.node] else { continue };
            let (a, b, u) = gltf::sample_index(&ch.times, t);
            match &ch.track {
                // A weapon in the hand.
                Track::T(v) if ch.node >= first => result[index].1 = Some(v[a].lerp(v[b], u)),
                Track::T(v) => {
                    let mut root = v[a].lerp(v[b], u);
                    let offset = root - v[0];
                    let drift = offset - (*v.last().unwrap_or(&v[0]) - v[0]) * (t / dur);
                    let shift = match motion {
                        Motion::Idle | Motion::Crouch => offset * 0.54,
                        Motion::Forward | Motion::Back | Motion::Circle(_) => drift,
                        Motion::Throw | Motion::Fatal | Motion::Doomed => offset,
                        // From where they stood. The loop is where the first clip has taken them.
                        Motion::Win | Motion::Victory => {
                            let first = victory(list, false).and_then(|n| model.clips.get(n));
                            let stood = first.and_then(|c| {
                                c.channels.iter().find_map(|ch| match &ch.track {
                                    Track::T(v) => v.first().copied(),
                                    _ => None,
                                })
                            });
                            root - stood.unwrap_or_default()
                        }
                        // The simulation moves them along with the clip, a steady way.
                        Motion::Thrown => offset - Vec3::Z * (frame as f32 - 15.).clamp(0., 32.) * 0.095,
                        Motion::Strike(i) if !matches!(i, 6 | 7 | CAST | AIR_PUNCH) => drift * 0.33,
                        _ => Vec3::ZERO,
                    };
                    let free = motion.paired() || matches!(motion, Motion::Win | Motion::Victory);
                    let far = if free { f32::MAX } else { 0.53 };
                    root.x = shift.x.clamp(-far, far);
                    root.z = shift.z.clamp(-far, far);
                    if motion == Motion::Jump {
                        // (the clip has the height as well)
                        root.y -= p.height();
                    } else if matches!(motion, Motion::Strike(6 | AIR_PUNCH)) {
                        root.y = 1.;
                    }
                    result[index].1 = Some(root);
                }
                Track::R(v) => result[index].0 = Some(v[a].slerp(v[b], u)),
                Track::S(_) => {}
            }
        }
        result
    }

    /// Turns the neck and the head to look at a point, both in the model's own space.
    pub fn look(&self, bones: &mut [Mat4], at: Vec3, share: f32) {
        let Some(neck) = &self.neck else { return };
        // The bind pose faces +Z.
        let ahead = |bones: &[Mat4], j: usize| bones[j].transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
        let body = ahead(bones, neck.chest);
        let [_, (head, pivot, _)] = &neck.parts;
        // The chin stays a little down.
        let from = bones[*head].transform_point3(*pivot);
        let aim = ((at - from).normalize_or(body) - Vec3::Y * 0.06).normalize_or(body);
        let far = body.angle_between(aim);
        let aim =
            if far > TURN { Quat::IDENTITY.slerp(Quat::from_rotation_arc(body, aim), TURN / far) * body } else { aim };
        // In a spin the head follows the body round.
        let share = share * ((2.9 - far) / 0.8).clamp(0., 1.);
        let turn = Quat::IDENTITY.slerp(Quat::from_rotation_arc(ahead(bones, *head), aim), share);
        let goal = turn * ahead(bones, *head);
        for (i, (joint, pivot, carried)) in neck.parts.iter().enumerate() {
            let q = if i == 0 {
                Quat::IDENTITY.slerp(turn, 0.4)
            } else {
                Quat::from_rotation_arc(ahead(bones, *head), goal)
            };
            let at = bones[*joint].transform_point3(*pivot);
            let m = Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_translation(-at);
            for (bone, _) in bones.iter_mut().zip(carried).filter(|(_, c)| **c) {
                *bone = m * *bone;
            }
        }
    }

    pub fn bones(&self, model: &ModelData, list: &[String], p: Player) -> Vec<Mat4> {
        let mut now = self.sample(model, list, p, (p.motion, p.frame, p.style));
        let blend =
            if matches!(p.motion, Motion::Hit | Motion::BodyHit | Motion::Fall | Motion::Launch | Motion::Strike(_)) {
                3
            } else {
                match p.motion {
                    Motion::Win => 10,
                    Motion::Victory => self.book.victory.cut as u32,
                    _ => 6,
                }
            };
        if p.frame < blend {
            let prev = self.sample(model, list, p, p.previous);
            let u = (p.frame + 1) as f32 / (blend + 1) as f32;
            for (i, ((r, t), (old_r, old_t))) in now.iter_mut().zip(prev).enumerate() {
                let rest = &model.nodes[model.joints[i]];
                if old_r.is_some() || r.is_some() {
                    *r = Some(old_r.unwrap_or(rest.r).slerp(r.unwrap_or(rest.r), u));
                }
                if let (Some(a), Some(b)) = (old_t, *t) {
                    *t = Some(a.lerp(b, u));
                }
            }
        }
        gltf::pose_locals_scaled(model, &now, &gltf::Shape::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loops_end_on_their_first_pose() {
        let (a, b) = (Quat::IDENTITY, Quat::from_rotation_y(1.));
        let clip = Clip {
            duration: 1.,
            channels: vec![Channel { node: 0, times: vec![0., 0.9, 1.], track: Track::R(vec![a, b, a]) }],
        };
        let mut model = ModelData::empty();
        model.clips = ["GETUP1", "GUARD_LOOP"].map(|n| (n.to_owned(), clip.clone())).into();
        settle(&mut model);
        let last = |n: &str| match &model.clips[n].channels[0].track {
            Track::R(v) => v[2],
            _ => unreachable!(),
        };
        assert_eq!((last("GETUP1"), last("GUARD_LOOP")), (b, a));
    }
}

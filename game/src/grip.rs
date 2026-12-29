//! What is in a clip besides the body: how the hands are closed, and where the weapons are in them. Both become
//! channels of the clips, so they go with everything that is done to those.
use crate::moves::{number, stand};
use glam::{Mat4, Quat, Vec3};
use kumite_assets::console::formats::gltf_model::{Channel, Clip, ModelData, Node, Track, Vertex, sample_index};
use serde::Deserialize;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

/// The nodes of the weapons are named by this and their number.
pub const WEAPON: &str = "weapon_";
/// From each part of the nunchaku to the next, along it. No other weapon has parts.
const LINKS: [f32; 3] = [0.373, 0.079, 0.369];
/// The palm of the right hand from its joint, for the clips that do not say.
const PALM: Vec3 = Vec3::new(-0.085, -0.022, 0.);
fn palm(joint: u32) -> Vec3 {
    match joint {
        25 => PALM,
        24 => PALM * Vec3::new(-1., 1., 1.),
        _ => Vec3::ZERO,
    }
}

/// The shape of a hand no clip says anything of.
const RELAXED: usize = 36;

/// How the left hand's joints are turned in each shape.
pub type Shapes = Vec<Vec<[f32; 4]>>;

type Turn = (f32, f32, f32, f32, f32);
/// A frame, which point (in mm) of which part is held, at which joint, and where at that.
type Place = (f32, f32, f32, f32, usize, u32, f32, f32, f32);

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Tool {
    turns: Vec<Turn>,
    /// How each further part is turned on the one before.
    bends: [Vec<Turn>; 3],
    place: Vec<Place>,
}

/// The last key is the first again.
fn own<T>(keys: &[T]) -> &[T] {
    &keys[..keys.len().saturating_sub(1)]
}

fn turn(k: &Turn) -> Quat {
    Quat::from_xyzw(k.1, k.2, k.3, k.4).normalize()
}

fn turned(keys: &[Turn], t: f32) -> Quat {
    let times: Vec<_> = keys.iter().map(|k| seconds(k.0)).collect();
    let (a, b, u) = sample_index(&times, t);
    turn(&keys[a]).slerp(turn(&keys[b]), u)
}

/// Of a clip: from which frame on the left and the right hand have which shape, and the weapons.
#[derive(Default, Deserialize)]
pub struct Grips {
    hands: [Vec<(f32, usize)>; 2],
    weapons: [Tool; 2],
}

/// The seconds of a frame, as the converter has them.
fn seconds(frame: f32) -> f32 {
    frame / 30.
}

/// The joints of a hand in the order of the shapes: the first and the second of every finger, the thumb last.
fn fingers(right: usize) -> [u32; 11] {
    [26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 54].map(|n| n + right as u32)
}

/// The right hand is the left one in a mirror.
fn bent(q: [f32; 4], right: usize) -> Quat {
    let side = if right == 1 { -1. } else { 1. };
    Quat::from_xyzw(q[0], q[1] * side, q[2] * side, q[3]).normalize()
}

/// A weapon is a joint of the hand it is of, and the nunchaku's chain and second stick are the two joints after that.
pub fn fit(model: &mut ModelData, shapes: &Shapes, grips: &HashMap<String, Grips>) {
    let nodes: HashMap<u32, usize> = model.joints.iter().filter_map(|&n| Some((number(model, n)?, n))).collect();
    let shape = |n: usize| shapes.get(n).filter(|s| s.len() == 11).or_else(|| shapes.get(RELAXED));
    for right in 0..2 {
        for (i, joint) in fingers(right).iter().enumerate() {
            if let (Some(shape), Some(node)) = (shape(RELAXED), nodes.get(joint)) {
                model.nodes[*node].r = bent(shape[i], right);
            }
        }
    }
    let mut add = |name: String, parent, t| {
        let node = model.nodes.len();
        model.nodes.push(Node { name, parent, t, r: Quat::IDENTITY, s: Vec3::ONE });
        model.joints.push(node);
        model.inverse_bind.push(Mat4::IDENTITY);
        node
    };
    let first = add(format!("{WEAPON}0"), nodes.get(&25).copied(), palm(25));
    let chain = add("chain".into(), Some(first), Vec3::Z * LINKS[0]);
    let links = [chain, add("stick".into(), Some(chain), Vec3::Z * LINKS[1])];
    let weapons = [first, add(format!("{WEAPON}1"), nodes.get(&24).copied(), palm(24))];
    let mut clips = std::mem::take(&mut model.clips);
    for (name, clip) in &mut clips {
        let Some(grips) = grips.get(name) else { continue };
        for (right, keys) in grips.hands.iter().enumerate().filter(|(_, keys)| !keys.is_empty()) {
            for (i, joint) in fingers(right).iter().enumerate() {
                let Some(&node) = nodes.get(joint) else { continue };
                let turns = keys.iter().filter_map(|k| Some(bent(shape(k.1)?[i], right))).collect::<Vec<_>>();
                if turns.len() == keys.len() {
                    let times = keys.iter().map(|k| seconds(k.0)).collect();
                    clip.channels.push(Channel { node, times, track: Track::R(turns) });
                }
            }
        }
        for (weapon, tool) in grips.weapons.iter().enumerate() {
            let found = held(model, clip, tool, 25 - weapon as u32);
            let node = weapons[weapon];
            clip.channels.extend(found.into_iter().map(|(times, track)| Channel { node, times, track }));
            for (node, keys) in links.into_iter().zip(&tool.bends).filter(|(_, keys)| keys.len() > 1) {
                let times = own(keys).iter().map(|k| seconds(k.0)).collect();
                clip.channels.push(Channel { node, times, track: Track::R(own(keys).iter().map(turn).collect()) });
            }
        }
    }
    model.clips = clips;
}

/// The turns and the way of a weapon in the hand it is of, also while the other has it. The disc has it turned in the
/// space of the one who holds it.
fn held(model: &ModelData, clip: &Clip, tool: &Tool, hand: u32) -> Vec<(Vec<f32>, Track)> {
    let (turns, place) = (own(&tool.turns), own(&tool.place));
    if turns.is_empty() {
        return vec![];
    }
    let when: Vec<_> = place.iter().map(|k| seconds(k.0)).collect();
    // The nunchaku is too fast for every second frame.
    let step = if tool.bends[0].is_empty() { 2. } else { 1. };
    let times: Vec<_> = (0..).map(|n| seconds(n as f32 * step)).take_while(|t| *t <= clip.duration).collect();
    let (mut at, mut to) = (vec![], vec![]);
    for &t in &times {
        let joint = stand(model, clip, t);
        let turn = turned(turns, t);
        let (point, by, from) = if place.is_empty() {
            (Vec3::ZERO, hand, palm(hand))
        } else {
            let (a, b, u) = sample_index(&when, t);
            let (a, b) = (&place[a], &place[b]);
            let point = |k: &Place| Vec3::new(k.1, k.2, k.3) / 1000.;
            // It does not glide from one hand to the other.
            let u = if (a.4, a.5) == (b.4, b.5) { u } else { 0. };
            let mut part = Mat4::IDENTITY;
            for (keys, link) in tool.bends.iter().zip(LINKS).take(a.4).filter(|(keys, _)| keys.len() > 1) {
                part *= Mat4::from_rotation_translation(turned(own(keys), t), Vec3::Z * link);
            }
            (part.transform_point3(point(a).lerp(point(b), u)), a.5, Vec3::new(a.6, a.7, a.8) / 1000.)
        };
        let grip = joint(by).transform_point3(from);
        let there = joint(hand).inverse() * Mat4::from_rotation_translation(turn, grip - turn * point);
        let (_, turn, way) = there.to_scale_rotation_translation();
        at.push(way);
        to.push(turn);
    }
    vec![(times.clone(), Track::R(to)), (times, Track::T(at))]
}

#[derive(Clone, Copy)]
pub enum Mount {
    /// Where the clips have the first or the second.
    Clip(usize),
    /// The same, with its parts.
    Nunchaku,
    /// The clips have none: along the right or the left forearm.
    Forearm(bool),
    /// Out of the right or the left forearm, from the elbow.
    Blade(bool),
}

impl Mount {
    pub fn for_fighter(id: &str) -> Vec<Self> {
        match id {
            "baraka" => vec![Self::Blade(false), Self::Blade(true)],
            "liukang" => vec![Self::Nunchaku],
            "cassius" => vec![Self::Forearm(false), Self::Forearm(true)],
            "kabal" | "kira" | "kobra" | "mileena" | "nightwolf" | "shujinko" | "tanya" => {
                vec![Self::Clip(0), Self::Clip(1)]
            }
            _ => vec![Self::Clip(0)],
        }
    }
}

#[derive(Clone, Copy)]
pub struct Grip {
    pub joint: usize,
    /// Where it is in that joint.
    pub mount: Mat4,
    /// Its far end, and in how manieth joint after that.
    pub tip: Vec3,
    pub part: usize,
    /// It comes out of the arm.
    pub slides: bool,
    pub bends: bool,
}

impl Grip {
    pub fn new(model: &ModelData, weapon: &ModelData, mount: Mount) -> Option<Self> {
        let joint = |name: &str| model.joints.iter().position(|&n| model.nodes[n].name == name);
        let (slides, bends) = (matches!(mount, Mount::Blade(_)), matches!(mount, Mount::Nunchaku));
        let (joint, mount) = match mount {
            Mount::Clip(n) => (joint(&format!("{WEAPON}{n}"))?, Mat4::IDENTITY),
            Mount::Nunchaku => (joint("weapon_0")?, Mat4::IDENTITY),
            Mount::Blade(false) => (joint("bone_1015")?, Mat4::IDENTITY),
            // The other arm goes the other way.
            Mount::Blade(true) => (joint("bone_1014")?, Mat4::from_scale(Vec3::new(-1., 1., 1.))),
            Mount::Forearm(false) => {
                (joint("bone_1019")?, Mat4::from_translation(PALM) * Mat4::from_rotation_y(-FRAC_PI_2))
            }
            Mount::Forearm(true) => {
                (joint("bone_1018")?, Mat4::from_translation(palm(24)) * Mat4::from_rotation_y(FRAC_PI_2))
            }
        };
        let far = |v: &&Vertex| Vec3::from(v.pos).length_squared();
        let end = weapon.vertices.iter().max_by(|a, b| far(a).total_cmp(&far(b)))?;
        let part = if bends { end.joints[0] as usize } else { 0 };
        let tip = weapon.inverse_bind.get(part).map_or(end.pos.into(), |m| m.transform_point3(end.pos.into()));
        Some(Self { joint, mount, tip, part, slides, bends })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weapon_stays_where_it_is_when_the_other_hand_has_it() {
        let mut model = ModelData::empty();
        for (i, (name, x)) in [("bone_1018", 1.), ("bone_1019", -1.)].into_iter().enumerate() {
            let t = Vec3::new(x, 1., 0.);
            model.nodes.push(Node { name: name.into(), parent: None, t, r: Quat::IDENTITY, s: Vec3::ONE });
            model.joints.push(i);
            model.inverse_bind.push(Mat4::IDENTITY);
        }
        let turns = vec![(0., 0., 0., 0., 1.), (6., 0., 0., 0., 1.)];
        // Half a metre from its middle by the right hand, then by the left, then by its chain, and the first key again.
        let place = [(0., 0, 25), (2., 0, 24), (4., 1, 25), (6., 0, 25)];
        let place = place.map(|(frame, part, joint)| (frame, 500., 0., 0., part, joint, 0., 0., 0.)).to_vec();
        // Its chain is turned about.
        let bends = [vec![(0., 0., 1., 0., 0.), (6., 0., 1., 0., 0.)], vec![], vec![]];
        let grips = Grips { weapons: [Tool { turns, bends, place }, Tool::default()], ..Grips::default() };
        model.clips.insert("A".into(), Clip { duration: seconds(5.), channels: vec![] });
        fit(&mut model, &vec![], &[("A".to_owned(), grips)].into());
        let Track::T(way) = &model.clips["A"].channels[1].track else { unreachable!() };
        let want = [Vec3::X * -0.5, Vec3::X * 1.5, Vec3::new(0.5, 0., -LINKS[0])];
        assert!([0, 2, 4].iter().zip(want).all(|(&i, b)| way[i].distance(b) < 1e-5), "{way:?}");
    }
}

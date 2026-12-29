//! Upload one selection at a time. Static scenery stays on the GPU. Animated meshes update only their vertices.
use crate::body::{self, Body};
use crate::grip::{self, Grip, Mount};
use crate::ring::{self, world};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self, ModelData};
use kumite_sdk::scene::{self, Filter, Light, Scene, Surface, Vertex};
use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::Range;

use crate::book::{Book, Fight};
use crate::catalog::{Archive, Asset, Item, cycle};
use crate::fx::{self, Fx, Hold, Piece};
use crate::moves::{self, Moves};
use crate::spar::{DUSK, Finisher, INTRO, Motion, Player, Spar, Special};

struct Part {
    id: u32,
    vertices: Range<usize>,
    material: u32,
    surface: Surface,
    indices: Vec<u32>,
    /// It closes a cut: of which joint, and whether it is the body's half.
    cap: Option<(u32, bool)>,
    /// The style whose body it is, of the two that Noob and Smoke have in one model.
    twin: Option<usize>,
}

struct Held {
    grip: Grip,
    mesh: Rigid,
}

struct Rigid {
    model: ModelData,
    parts: Vec<Part>,
    points: Vec<Vertex>,
}

impl Rigid {
    fn place(&mut self, m: Mat4) {
        self.bend(m, &[]);
    }

    /// The same for one of several parts: the first, and those after it.
    fn bend(&mut self, first: Mat4, rest: &[Mat4]) {
        for (v, point) in self.model.vertices.iter().zip(&mut self.points) {
            let m = (v.joints[0] as usize).checked_sub(1).and_then(|n| rest.get(n)).unwrap_or(&first);
            point.pos = m.transform_point3(v.pos.into()).into();
            point.normal = m.transform_vector3(v.normal.into()).normalize_or_zero().extend(0.).into();
        }
        for p in &self.parts {
            scene::mesh_move(p.id, &self.points[p.vertices.clone()]);
        }
    }

    /// The same, but it gives way to its weight, the more the farther down its own axis.
    // shortcut: on the console its four bones swing, here it only sags; give it bones if that is missed
    fn hang(&mut self, m: Mat4) {
        self.place(m);
        for (v, point) in self.model.vertices.iter().zip(&mut self.points) {
            point.pos[1] -= v.pos[1] * v.pos[1] * 0.8;
        }
        for p in &self.parts {
            scene::mesh_move(p.id, &self.points[p.vertices.clone()]);
        }
    }
}

struct Animated {
    model: ModelData,
    parts: Vec<Part>,
    points: Vec<Vertex>,
    clips: Vec<String>,
    current: usize,
    moves: Moves,
    weapons: Vec<Held>,
    /// How many of them they fight with.
    used: usize,
    projectile: Option<Rigid>,
    freeze: Option<Rigid>,
    /// What Bo' Rai Cho drinks from.
    drink: Option<Rigid>,
    canteen: bool,
    /// What a finishing move puts into a hand or the body: which cue does, and the object.
    props: Vec<(usize, Rigid)>,
    armed: bool,
    /// The body that is seen of a model with two, and whether the other is there too.
    style: usize,
    both: bool,
    body: Option<Body>,
    /// The disc's numbers of the skin's joints.
    numbers: Vec<Option<u32>>,
    /// The joint that moves each vertex most.
    main: Vec<usize>,
    /// The joints in the world.
    world: Vec<Mat4>,
    pieces: Vec<Piece>,
    /// Which piece each joint goes with.
    owner: Vec<Option<usize>>,
    /// Where each weapon was when it left the hand.
    thrown: Vec<Option<(Mat4, u32)>>,
    /// Where it is in the joint it went into.
    stuck: Vec<Option<Mat4>>,
    /// The body is in pieces too small to show.
    gone: bool,
}

/// A fighter as the match has them, for their pose.
#[derive(Clone, Copy)]
struct Actor {
    player: Player,
    /// Where the front of their clips points along the axis, and whether they are shown mirrored.
    front: f32,
    mirror: bool,
    /// What they look at.
    eyes: Vec3,
    /// How far aside a finishing move has them.
    aside: f32,
}

impl Actor {
    fn new(game: &Spar, i: usize) -> Self {
        let player = game.round.players[i];
        let foe = game.round.players[player.foe];
        let other = game.round.players[player.hitter];
        // Paired clips are made in the attacker's own space, which the victim borrows.
        let (front, mirror) = match player.motion {
            Motion::Thrown => (-player.side, other.mirror),
            Motion::Doomed => (player.side, other.mirror),
            _ => (player.side, player.mirror),
        };
        let height = match foe.motion {
            _ if foe.down() => 0.4,
            Motion::Crouch | Motion::LowGuard => 1.15,
            _ => 1.62,
        };
        let done = game.fatal[player.foe].filter(|_| player.motion == Motion::Doomed);
        let aside = done.map_or(0., |f| f.aside);
        Self { player, front: front as f32, mirror, eyes: world(foe.pos, foe.height() + height), aside }
    }

    fn place(&self) -> Mat4 {
        let p = &self.player;
        let turned = Mat4::from_rotation_y(ring::yaw(p.axis) + self.front * FRAC_PI_2)
            * Mat4::from_scale(Vec3::new(if self.mirror { -1. } else { 1. }, 1., 1.));
        Mat4::from_translation(world(p.pos, p.height()) + turned.transform_vector3(Vec3::X * self.aside)) * turned
    }

    /// How much of the way the head turns to the foe.
    fn attention(&self) -> f32 {
        let p = &self.player;
        let time = (p.frame as f32 / 10.).min(1.);
        match (p.motion.ready(), p.previous.0.ready()) {
            (true, true) => 1.,
            (true, false) => time,
            (false, true) => 1. - time,
            _ => 0.,
        }
    }
}

impl Animated {
    /// The skin's matrices in the model's own space, with the head turned to the foe.
    fn bones(&self, actor: &Actor) -> Vec<Mat4> {
        let mut bones = self.moves.bones(&self.model, &self.clips, actor.player);
        let share = actor.attention();
        if share > 0. {
            let eyes = actor.place().inverse().transform_point3(actor.eyes);
            self.moves.look(&mut bones, eyes, share);
        }
        bones
    }

    /// The other of Noob and Smoke, who joins the winner: Noob drops from above, Smoke rises through the floor.
    // shortcut: the program does this, not the scripts. The clips are the disc's, the times and the place are measured
    // in a recording of the game; change here if they are ever known
    fn partner(&self, tick: u32) -> Option<Vec<Mat4>> {
        let tick = tick as f32;
        let play = |end: &str, from: f32, again: bool| {
            let clip = self.model.clips.iter().find(|(n, _)| n.ends_with(end))?.1;
            let time = ((tick - from) / 30.).max(0.);
            let time = if again { time % clip.duration } else { time.min(clip.duration) };
            Some(gltf_model::pose(&self.model, Some(clip), time, false))
        };
        let (from, lands, enters, stands, up) = if self.style == 1 {
            (18., 56., play("__SGU_NOOB_1B", 18., false)?, play("__BI_MALE_2", 56., false)?, 0.)
        } else {
            let up = -2.65 * (1. - (tick - 29.) / 35.).clamp(0., 1.);
            (29., 72., play("__V_ERMAC_LOOP", 29., true)?, play("__BI_MALE_1_LOOP", 72., true)?, up)
        };
        let share = ((tick - lands) / 12.).clamp(0., 1.);
        let place = Mat4::from_translation(Vec3::new(1.1, up, 0.45));
        let both = enters.iter().zip(&stands).map(|(a, b)| place * (*a * (1. - share) + *b * share));
        (tick >= from).then(|| both.collect())
    }

    /// Whether a weapon is in the hand in a finishing move.
    fn drawn(&self, weapon: usize, frame: u32) -> bool {
        // Without a number it is all of them.
        let count = |what: &str| {
            let mine =
                |c: &&fx::Cue| c.what == what && c.at as u32 <= frame && c.name.parse().unwrap_or(weapon) == weapon;
            self.moves.cues.iter().filter(mine).count()
        };
        count("draw") + count("redraw") > count("drop")
    }

    /// Whether a weapon ends in the other.
    fn throws(&self) -> bool {
        self.cues("stick", u32::MAX) > 0
    }

    fn cues(&self, what: &str, frame: u32) -> usize {
        self.moves.cues.iter().filter(|c| c.what == what && c.at as u32 <= frame).count()
    }

    fn joint(&self, number: u32) -> usize {
        self.numbers.iter().position(|n| *n == Some(number)).unwrap_or(0)
    }

    /// Where a joint is in the world, and how it is turned.
    fn frame(&self, number: u32) -> Mat4 {
        let j = self.joint(number);
        self.world.get(j).map_or(Mat4::ZERO, |m| *m * self.model.inverse_bind[j].inverse())
    }

    fn at(&self, number: u32) -> Vec3 {
        self.frame(number).w_axis.truncate()
    }

    fn parent(&self, joint: usize) -> usize {
        let up = self.model.nodes[self.model.joints[joint]].parent;
        up.and_then(|n| self.model.joints.iter().position(|j| *j == n)).unwrap_or(joint)
    }

    /// Gives every joint to the nearest piece it hangs on, and leaves out the triangles across the cuts.
    fn divide(&mut self) {
        self.owner = (0..self.numbers.len())
            .map(|j| {
                let mut at = j;
                loop {
                    if let Some(i) = self.pieces.iter().position(|p| p.joint == at) {
                        return Some(i);
                    }
                    let up = self.parent(at);
                    if up == at {
                        return None;
                    }
                    at = up;
                }
            })
            .collect();
        for p in &self.parts {
            let base = p.vertices.start;
            let owner = |i: u32| self.owner[self.main[base + i as usize]];
            let whole = |t: &&[u32; 3]| owner(t[0]) == owner(t[1]) && owner(t[1]) == owner(t[2]);
            let kept: Vec<u32> = p.indices.as_chunks::<3>().0.iter().filter(whole).flatten().copied().collect();
            // A mesh has at least one triangle, if only of one point.
            let kept = if kept.is_empty() { vec![0; 3] } else { kept };
            scene::mesh(p.id, p.material, p.surface, true, &self.points[p.vertices.clone()], &kept);
        }
    }

    fn pose(&mut self, tick: u32, actor: Option<Actor>, center: Vec3) {
        let (mut bones, world) = if let Some(actor) = &actor {
            (self.bones(actor), actor.place())
        } else {
            let clip = &self.model.clips[&self.clips[self.current]];
            let time = (tick as f32 / 60.) % clip.duration.max(1. / 30.);
            let root = clip
                .channels
                .iter()
                .find_map(|channel| {
                    let gltf_model::Track::T(keys) = &channel.track else { return None };
                    let (a, b, t) = gltf_model::sample_index(&channel.times, time);
                    Some(keys.get(a)?.lerp(*keys.get(b)?, t))
                })
                .unwrap_or_default();
            (
                gltf_model::pose(&self.model, Some(clip), time, false),
                Mat4::from_translation(Vec3::new(center.x - root.x, 0., center.z - root.z)),
            )
        };
        // What they end it with they keep.
        let won = actor.filter(|a| a.player.won);
        let fatal = won.map(|a| if a.player.motion == Motion::Fatal { a.player.frame } else { u32::MAX });
        self.armed = actor.is_some_and(|a| {
            a.player.style == 2
                && !a.player.motion.paired()
                && !matches!(a.player.motion, Motion::Strike(7 | 8 | 12) | Motion::Win | Motion::Victory)
        });
        for i in 0..self.weapons.len() {
            let drawn = fatal.is_some_and(|f| self.drawn(i, f));
            // Baraka's blades are a part of him, in his arms until he needs them.
            if self.weapons[i].grip.slides {
                let out = actor.map_or(0., |a| match a.player.motion {
                    Motion::Fatal if drawn => {
                        let from = self.moves.cues.iter().find(|c| c.what == "draw").map_or(0., |c| c.at);
                        ((a.player.frame as f32 - from) / 18.).min(1.)
                    }
                    Motion::Win | Motion::Victory => ((a.player.frame as f32 - 10.) / 18.).clamp(0., 1.),
                    Motion::Strike(7 | crate::spar::CAST) => 1.,
                    motion => f32::from(drawn || a.player.style == 2 && !motion.paired()),
                });
                let name = ["bone_000c", "bone_000d"][i];
                if let Some(j) = self.model.joints.iter().position(|&n| self.model.nodes[n].name == name) {
                    let (bind, size) = (self.model.inverse_bind[j], Vec3::new(out, 1., 1.) * out.min(0.05) * 20.);
                    bones[j] = bones[j] * bind.inverse() * Mat4::from_scale(size) * bind;
                }
                continue;
            }
            if !(self.armed && i < self.used) && !drawn {
                if fatal.is_none() || !self.throws() {
                    self.thrown[i] = None;
                }
                continue;
            }
            let held = &mut self.weapons[i];
            let j = held.grip.joint;
            let at = world * bones[j] * self.model.inverse_bind[j].inverse() * held.grip.mount;
            let own = &held.mesh.model;
            let parts = own.inverse_bind.iter().enumerate().skip(1).filter(|_| held.grip.bends);
            let rest: Vec<_> = parts.filter_map(|(n, bind)| Some(world * *bones.get(j + n)? * *bind)).collect();
            held.mesh.bend(at, &rest);
            self.thrown[i] = Some((at, fatal.unwrap_or_default()));
        }
        for bone in &mut bones {
            *bone = world * *bone;
        }
        if self.pieces.is_empty() {
            pose(&self.model, &bones, &mut self.points, |_, _| true);
        } else {
            let mut moved = bones.clone();
            for (j, owner) in self.owner.iter().enumerate() {
                if let Some(piece) = owner.and_then(|i| self.pieces.get(i))
                    && let Some(way) = piece.way()
                {
                    moved[j] = way * piece.bones[j];
                    // What is held still bleeds; the rest leaves its blood to the body.
                    if piece.held.is_some() {
                        bones[j] = moved[j];
                    }
                }
            }
            let owner = &self.owner;
            let main = &self.main;
            pose(&self.model, &moved, &mut self.points, |v, j| owner[j] == owner[main[v]]);
            // The body's half of a cut stays with what the limb hung on.
            for part in &self.parts {
                if let Some((number, true)) = part.cap {
                    let limb = self.joint(number);
                    let parent = self.parent(limb);
                    for v in part.vertices.clone() {
                        let at = moved[parent].transform_point3(self.model.vertices[v].pos.into());
                        self.points[v].pos = at.into();
                    }
                }
            }
        }
        self.world = bones;
        self.style = actor.map_or(0, |a| a.player.style);
        self.both = false;
        let won = actor.and_then(|a| self.moves.book.since(&a.player));
        if self.parts.iter().any(|p| p.twin.is_some())
            && let Some(bones) = won.and_then(|tick| self.partner(tick))
        {
            self.both = true;
            let bones: Vec<_> = bones.iter().map(|b| world * *b).collect();
            let mut points = self.points.clone();
            pose(&self.model, &bones, &mut points, |_, _| true);
            for p in self.parts.iter().filter(|p| p.twin != Some(self.style)) {
                self.points[p.vertices.clone()].copy_from_slice(&points[p.vertices.clone()]);
            }
        }
        for p in &self.parts {
            scene::mesh_move(p.id, &self.points[p.vertices.clone()]);
        }
    }
}

/// The joint a cap of the disc's `_stumps` belongs to: the nearest of those that come off.
fn cut(model: &ModelData, p: &gltf_model::Prim) -> Option<u32> {
    let indices = &model.indices[p.first_index as usize..][..p.count as usize];
    let middle = indices.iter().map(|i| Vec3::from(model.vertices[*i as usize].pos)).sum::<Vec3>() / p.count as f32;
    let near = |j: &usize| (model.inverse_bind[*j].inverse().w_axis.truncate() - middle).length();
    let limb = |j: &usize| {
        let n = moves::number(model, model.joints[*j]);
        n.filter(|n| [1, 2, 3, 4, 5, 7, 8, 15, 16, 17, 20, 21, 24, 25].contains(n))
    };
    (0..model.joints.len())
        .filter(|j| limb(j).is_some())
        .min_by(|a, b| near(a).total_cmp(&near(b)))
        .and_then(|j| limb(&j))
}

/// The ends of the limbs first.
const BODY: [u32; 14] = [25, 24, 21, 20, 17, 15, 8, 7, 5, 4, 2, 1, 16, 3];

/// Where something is in the joint that has it: three numbers of its place, then three of its turn.
fn within<'a>(given: impl Iterator<Item = &'a str>) -> Mat4 {
    let mut given = given.map(|n| n.parse().unwrap_or_default());
    let [x, y, z, a, b, c] = [(); 6].map(|()| given.next().unwrap_or_default());
    Mat4::from_rotation_translation(Quat::from_euler(glam::EulerRot::XYZ, a, b, c), Vec3::new(x, y, z))
}

/// `with`: whether a vertex goes with a joint.
fn pose(model: &ModelData, bones: &[Mat4], points: &mut [Vertex], with: impl Fn(usize, usize) -> bool) {
    for (i, (v, point)) in model.vertices.iter().zip(points).enumerate() {
        let mut pos = Vec3::ZERO;
        let mut normal = Vec3::ZERO;
        let mut all = 0.;
        for (j, weight) in v.joints.into_iter().zip(v.weights) {
            if weight > 0.
                && let Some(m) = bones.get(j as usize)
                && with(i, j as usize)
            {
                pos += m.transform_point3(v.pos.into()) * weight;
                normal += m.transform_vector3(v.normal.into()) * weight;
                all += weight;
            }
        }
        point.pos = (pos / if all > 0. { all } else { 1. }).to_array();
        point.normal = normal.normalize_or_zero().extend(0.).to_array();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Object,
    Map,
    Arena,
    Ring,
}

// Loose props and traps are stored in the stage mesh at the origin until the game places them.
// Clear unplaced objects from the playable disc for every camera bearing.
fn obscures_ring(triangle: [Vec3; 3]) -> bool {
    let [a, b, c] = triangle;
    let min = a.min(b).min(c);
    let max = a.max(b).max(c);
    let nearest = Vec2::new(min.x.max(0.) + max.x.min(0.), min.z.max(0.) + max.z.min(0.));
    min.y < 3.1 && max.y > 0.075 && nearest.length_squared() < 5.15_f32.powi(2)
}

/// The console doubles the light baked into its scenery, where the converted colours stop at one. The dark stages
/// get it back here, by how dark they are about the ring.
fn expose(models: &mut [ModelData]) {
    let still = models.iter().filter(|m| m.joints.is_empty());
    let near = still.flat_map(|m| &m.vertices).filter(|v| Vec3::from(v.pos).length_squared() < 15f32.powi(2));
    let (sum, count) = near.fold((0., 0.), |(sum, n), v| (sum + light(v.color), n + 1.));
    // Twice the light is four times the squared value kept here.
    let gain = (0.62 / (sum / f32::max(count, 1.)).max(0.01)).clamp(1., 1.9).powi(2);
    for v in models.iter_mut().filter(|m| m.joints.is_empty()).flat_map(|m| &mut m.vertices) {
        // Pure white is no baked light at all: skies, fires and glass.
        if v.color[..3] != [1.; 3] {
            for c in &mut v.color[..3] {
                *c = (*c * gain).min(1.7);
            }
        }
    }
}

fn light([r, g, b, _]: [f32; 4]) -> f32 {
    (r.max(0.).sqrt() + g.max(0.).sqrt() + b.max(0.).sqrt()) / 3.
}

pub struct View {
    meshes: Vec<u32>,
    materials: u32,
    animated: Vec<Animated>,
    center: Vec3,
    distance: f32,
    pitch: f32,
    pub angle: f32,
    pub zoom: f32,
    pub tick: u32,
    pub paused: bool,
    /// Ticks of the match since the last picture.
    pub steps: u32,
    fx: Fx,
    storm: Option<Storm>,
}

/// The Sky Temple's weather: it is dark there, until lightning.
#[derive(Default)]
struct Storm {
    /// What gets the light.
    dark: Vec<(u32, Vec<Vertex>)>,
    flames: Vec<(u32, Vec<Vertex>)>,
    bolts: Vec<(u32, Vec<Vertex>)>,
    light: f32,
    /// Where the bolt is.
    way: Vec3,
}

impl Storm {
    /// `next` is how many ticks lightning is away, below zero while it lasts.
    // shortcut: the light, the bolt's place and the flames are made by eye after a recording of the game, for the
    // program makes them there; change here if its numbers are ever known
    fn show(&mut self, next: i32, tick: u32, eye: Vec3, target: Vec3, meshes: &mut Vec<u32>) {
        let light = if next < 0 { LIT } else { DARK };
        if light != self.light {
            self.light = light;
            for (id, points) in &self.dark {
                let mut points = points.clone();
                for p in &mut points {
                    p.color[..3].iter_mut().for_each(|c| *c *= light);
                }
                scene::mesh_move(*id, &points);
            }
            if next < 0 {
                // Somewhere ahead of the camera, behind all else.
                let ahead = (target - eye).with_y(0.).normalize_or(Vec3::NEG_Z);
                self.way = Quat::from_rotation_y((tick % 7) as f32 * 0.14 - 0.42) * ahead;
                crate::sound::thunder(tick);
            }
        }
        let bolt = next < 0 && next.rem_euclid(7) < 4;
        for (id, points) in &self.bolts {
            if !bolt {
                meshes.retain(|m| m != id);
                continue;
            }
            let turn = Quat::from_rotation_arc(Vec3::NEG_Z, self.way);
            let at = eye.with_y(60.) + self.way * 220.;
            let mut points = points.clone();
            points.iter_mut().for_each(|p| p.pos = (at + turn * Vec3::from(p.pos)).into());
            scene::mesh_move(*id, &points);
        }
        for (n, (id, points)) in self.flames.iter().enumerate() {
            let low = points.iter().map(|p| p.pos[1]).fold(f32::MAX, f32::min);
            let mut points = points.clone();
            for p in &mut points {
                let t = tick as f32 * 0.21 + n as f32 * 1.9 + p.pos[0].signum() * 0.8;
                let up = p.pos[1] - low;
                p.pos[1] = low + up * (0.95 + 0.2 * t.sin() + 0.1 * (t * 2.7).sin());
                p.pos[0] += up * 0.06 * (t * 1.3).sin();
                p.pos[2] += up * 0.06 * (t * 1.7).cos();
            }
            scene::mesh_move(*id, &points);
        }
    }
}

/// How many metres of a stage a finishing move leaves to see.
// shortcut: measured in a recording of the game; change here if the program's own number is ever known
const SIGHT: f32 = 9.;
/// The objects of finishing moves, by their numbers in the scripts.
const PROPS: [(&str, &str); 8] = [
    ("7", "gameart/drumstick"),
    ("8", "gameart/heart"),
    ("13", "gameart/meat_medium"),
    ("16", "noobsmoke/noobstar"),
    ("ice", "subzero/iceblock"),
    ("scream", "sindel/sn_curl"),
    ("spine", "scorpion/spine"),
    ("torch", "boraicho/torch"),
];
/// Half rings of a scream at once.
const CURLS: usize = 6;
/// How wide the camera of a finishing move sees, up and down: measured the same way.
const LENS: f32 = 0.927;

/// The stage's light, and that in lightning, of what the disc's colors give.
const DARK: f32 = 0.54;
const LIT: f32 = 0.88;

impl Drop for View {
    fn drop(&mut self) {
        for &id in &self.meshes {
            scene::mesh(id, 0, Surface::Scenery, false, &[], &[]);
        }
        for id in 0..self.materials {
            scene::material(id, [0, 0], Filter::Smooth, &[]);
        }
    }
}

impl View {
    pub fn load(files: &[&Asset], framing: Framing) -> Result<Self> {
        let mut view = Self {
            meshes: Vec::new(),
            materials: 0,
            animated: Vec::new(),
            center: Vec3::ZERO,
            distance: 1.,
            pitch: 0.08,
            angle: 0.25,
            zoom: 1.,
            tick: 0,
            paused: false,
            steps: 0,
            fx: Fx::default(),
            storm: files.iter().any(|f| f.file.starts_with("skytemple/")).then(Storm::default),
        };
        let (mut low, mut high) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let mut models = files.iter().map(|file| Self::decode(file)).collect::<Result<Vec<_>>>()?;
        if framing == Framing::Ring {
            expose(&mut models);
        }
        for (file, mut model) in files.iter().zip(models) {
            // The sand platform in Lost Warriors sits above the lower level.
            if framing == Framing::Ring && file.file.starts_with("lostwarriors/") {
                for v in &mut model.vertices {
                    v.pos[1] -= 21.69;
                }
            }
            // In Beetle Lair the glass case marks the centre of the room.
            // The starting positions sit on the near side of the case.
            if framing == Framing::Ring && file.file.starts_with("beetlelair/") {
                for v in &mut model.vertices {
                    v.pos[0] += 1.;
                    v.pos[2] -= 8.2;
                }
            }
            view.add(model, &mut low, &mut high, framing == Framing::Ring, false)?;
        }
        ensure!(!view.meshes.is_empty() && low.is_finite() && high.is_finite(), "No visible geometry");
        if matches!(framing, Framing::Arena | Framing::Ring) {
            // The fighting surface is at the origin. Bounding the entire sky would hide the ring.
            view.center = Vec3::new(0., 1.35, 0.);
            view.distance = 5.2;
            view.pitch = 0.16;
        } else {
            let span = high - low;
            view.center = (low + high) * 0.5;
            view.distance = span.max_element().max(0.01) * 2.14;
            if framing == Framing::Map {
                view.pitch = 0.85;
            }
        }
        Ok(view)
    }

    pub fn sparring(arena: &Archive, fighters: &[&Archive]) -> Result<Self> {
        let Item::Scene(parts) = arena.item(0) else {
            return Err(anyhow!("Missing arena geometry"));
        };
        let mut view = Self::load(&parts, Framing::Ring)?;
        view.animated.clear();
        // The clips of the finishing moves are with one more model, on the same bones.
        let mut deaths = ModelData::from_glb_with(&crate::read("fatalityanims/costume.glb")?, None, &|_| false)
            .map_err(|e| anyhow!(e))?;
        let mut common = ModelData::from_glb_with(&crate::read("misc_anims_list/costume.glb")?, None, &|_| false)
            .map_err(|e| anyhow!(e))?;
        let hands: grip::Shapes =
            crate::read("hands.json").ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // A pak without them has open hands.
        let fit = |model: &mut ModelData, from: &str| {
            let grips = crate::read(&format!("{from}/grips.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
            grip::fit(model, &hands, &grips.unwrap_or_default());
        };
        fit(&mut deaths, "fatalityanims");
        fit(&mut common, "misc_anims_list");
        moves::finishers(&mut deaths, &common);
        // A pak without them has no effects.
        let files: fx::Files =
            crate::read("effects.json").ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // A pak without them plays by the general rules.
        let books: std::collections::HashMap<String, Fight> =
            crate::read("fights.json").ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for fighter in fighters {
            let main = fighter.models.iter().find(|m| m.name == "COSTUME").context("Missing fighter")?;
            let bytes = crate::read(&main.file)?;
            let mut model = ModelData::from_glb_with(&bytes, None, &|_| true).map_err(|e| anyhow!(e))?;
            let id = fighter.name.trim_end_matches("_alt");
            fit(&mut model, id);
            let book = books.get(id).map(Book::new).unwrap_or_default();
            let mut moves = moves::prepare(&bytes, &mut model, &common, book);
            ensure!(!model.clips.is_empty() && !model.joints.is_empty(), "Missing fighter animations");
            let mut weapons = Vec::new();
            if moves.weapon_ready()
                && let Some(f) = crate::roster::fighter(&fighter.name)
                && f.weapon_style().is_some()
            {
                let key = match f.id {
                    "mileena" => "SAI",
                    "kenshi" => "NINJASWORD",
                    _ => "WEAPON",
                };
                if let Some(asset) = fighter.models.iter().find(|a| a.name == key) {
                    for mount in Mount::for_fighter(f.id) {
                        let weapon = Self::decode(asset)?;
                        if let Some(grip) = Grip::new(&model, &weapon, mount)
                            && let Some(mesh) =
                                view.add(weapon, &mut Vec3::default(), &mut Vec3::default(), false, true)?
                        {
                            weapons.push(Held { grip, mesh });
                        }
                    }
                }
            }
            // Only Shujinko's finishing move has two.
            let used = if id == "shujinko" { 1 } else { weapons.len() };
            if !weapons.is_empty() {
                moves.measure(&model, &weapons.iter().take(used).map(|w| w.grip).collect::<Vec<_>>());
            }
            // shortcut: a duel's finishing moves only, as the match has them.
            let id = fighter.name.trim_end_matches("_alt");
            for (i, who) in fighters.iter().enumerate().filter(|_| fighters.len() == 2) {
                // The script of whoever does it says how fast it goes, for both.
                let id = who.name.trim_end_matches("_alt");
                let mut cues = books.get(id).map(|b| Book::new(b).finish).unwrap_or_default();
                let apart = cues.iter().find(|c| c.name == "led").map(|c| c.at);
                let Some((mut act, mut react, starts)) = moves::finish(&deaths, id, &files.pairs, apart) else {
                    continue;
                };
                let mine = i == view.animated.len();
                for cue in &mut cues {
                    cue.at += starts.get(cue.part).copied().unwrap_or(0.) * 60.;
                }
                let rates = |other: bool| -> Vec<(f32, f32)> {
                    let all = cues.iter().filter(|c| c.what == "rate" && (other || !c.other));
                    all.map(|c| (c.at, c.name.parse().unwrap_or(1.))).collect()
                };
                for (clip, rates) in [(&mut act, rates(false)), (&mut react, rates(true))] {
                    let slow = |t: &mut f32| *t = moves::pace(&rates, *t * 60.) / 60.;
                    slow(&mut clip.duration);
                    clip.channels.iter_mut().flat_map(|ch| &mut ch.times).for_each(slow);
                }
                if mine {
                    let (key, ticks) = moves::finishing_move(id).unwrap_or_default();
                    let way = |clip: &gltf_model::Clip| {
                        let hips = clip.channels.iter().find_map(|ch| match &ch.track {
                            gltf_model::Track::T(v) => Some(*v.last()? - *v.first()?),
                            _ => None,
                        });
                        hips.unwrap_or_default().with_y(0.)
                    };
                    // Each clip has its fighter facing the other, about the one place.
                    let apart = moves::stands(&act) + moves::stands(&react);
                    let (far, fly) = (-apart.z * 1000., -way(&react).z * 1000.);
                    moves.finish = Some(Finisher { ticks, far, fly, aside: apart.x });
                    let rates = rates(false);
                    let own = files
                        .shots
                        .iter()
                        .find(|(name, s)| moves::starts_pair(name, key) && !s.place.is_empty() && !s.turns.is_empty());
                    moves.shot = own.map(|(_, shot)| {
                        let (mut shot, from) = (shot.clone(), moves::stands(&act) * 512.);
                        for k in &mut shot.place {
                            *k = (moves::pace(&rates, k.0), k.1 - from.x, k.2, k.3 - from.z);
                        }
                        shot.turns.iter_mut().for_each(|k| k.0 = moves::pace(&rates, k.0));
                        shot
                    });
                    cues.iter_mut().for_each(|c| c.at = moves::pace(&rates, c.at));
                    moves.cues = cues;
                }
                let (name, clip) = if mine { (moves::FATAL, &act) } else { (moves::DOOMED, &react) };
                moves::adopt(&mut model, name, clip, &deaths.nodes);
            }
            let body = Body::new(&model);
            view.add(model, &mut Vec3::default(), &mut Vec3::default(), false, false)?;
            // These objects have their own meshes and materials on the DVD.
            // Keep them out of the scene until the corresponding move is active.
            let projectile = match id {
                "subzero" => Some("ICEBALL"),
                "scorpion" => Some("SPEAR"),
                "nightwolf" => Some("ARROW"),
                "noobsmoke" => Some("NOOBSTAR"),
                "dairou" | "ermac" => Some("PROJECTILE"),
                "skab" => Some("SKULL"),
                "sindel" => Some("PROJTILE"),
                "tanya" => Some("BLADE"),
                _ => None,
            };
            let mut object = |key: &str| -> Result<Option<Rigid>> {
                let Some(asset) = fighter.models.iter().find(|a| a.name == key) else { return Ok(None) };
                view.add(Self::decode(asset)?, &mut Vec3::default(), &mut Vec3::default(), false, true)
            };
            let projectile = if let Some(key) = projectile { object(key)? } else { None };
            let freeze = if id == "subzero" { object("ICEBLOCK")? } else { None };
            let (gourd, canteen) = if id == "boraicho" { (object("GOURD")?, object("CANTEEN")?) } else { (None, None) };
            let mut props = vec![];
            for (n, cue) in moves.cues.iter().enumerate() {
                let object = match cue.what.as_str() {
                    "hold" | "dart" => cue.name.split(' ').next().unwrap_or_default(),
                    "ice" | "scream" => cue.what.as_str(),
                    _ => continue,
                };
                let Some((_, file)) = PROPS.iter().find(|p| p.0 == object) else { continue };
                for _ in 0..if object == "scream" { CURLS } else { 1 } {
                    let model = ModelData::from_glb_with(&crate::read(&format!("{file}.glb"))?, None, &|_| true)
                        .map_err(|e| anyhow!(e))?;
                    let mesh = view.add(model, &mut Vec3::default(), &mut Vec3::default(), false, true)?;
                    props.extend(mesh.map(|m| (n, m)));
                }
            }
            let actor = view.animated.last_mut().context("Fighter unavailable")?;
            actor.props = props;
            actor.canteen = canteen.is_some();
            actor.drink = gourd.or(canteen);
            actor.projectile = projectile;
            actor.freeze = freeze;
            actor.moves = moves;
            actor.thrown = vec![None; weapons.len()];
            actor.stuck = vec![None; weapons.len()];
            actor.weapons = weapons;
            actor.used = used;
            actor.body = body;
        }
        let mut owners: Vec<_> =
            fighters.iter().enumerate().map(|(i, f)| (i, f.name.trim_end_matches("_alt"))).collect();
        owners.push((fx::STAGE, arena.name.as_str()));
        let floor = std::mem::take(&mut view.fx.floor);
        view.fx = Fx::load(&files, &owners, &mut view.meshes, &mut view.materials)?;
        view.fx.floor = floor;
        Ok(view)
    }

    fn decode(file: &Asset) -> Result<ModelData> {
        ModelData::from_glb_with(&crate::read(&file.file)?, None, &|name| !name.ends_with("_stumps"))
            .map_err(|s| anyhow!(s))
            .with_context(|| file.file.clone())
    }

    fn material(&mut self, size: [u32; 2], rgba: &[u8]) -> Result<u32> {
        let id = self.materials;
        ensure!(scene::material(id, size, Filter::Smooth, rgba), "Texture rejected");
        self.materials += 1;
        Ok(id)
    }

    fn add(
        &mut self,
        model: ModelData,
        low: &mut Vec3,
        high: &mut Vec3,
        ring: bool,
        rigid: bool,
    ) -> Result<Option<Rigid>> {
        let white = self.material([1, 1], &[255; 4])?;
        let mut materials = Vec::new();
        for image in &model.images {
            let soft_alpha = image.rgba.as_chunks::<4>().0.iter().filter(|p| (17..240).contains(&p[3])).count()
                > image.rgba.len() / 40;
            materials.push((self.material([image.width, image.height], &image.rgba)?, soft_alpha));
        }
        let mut points: Vec<_> = model
            .vertices
            .iter()
            .map(|v| {
                let [r, g, b, a] = v.color;
                Vertex {
                    pos: v.pos,
                    uv: v.uv,
                    // A stage takes the fog of a finishing move.
                    normal: Vec3::from(v.normal).extend(if ring { 16. } else { 0. }).to_array(),
                    color: [r.sqrt(), g.sqrt(), b.sqrt(), a],
                    material: if model.joints.is_empty() { [0., 1., 0., 0.] } else { [0.08, 24., 0., 1.] },
                }
            })
            .collect();
        let mut clips: Vec<_> = model.clips.keys().cloned().collect();
        clips.sort();
        let current = clips
            .iter()
            .position(|c| c.starts_with("STANCE__") && !c.starts_with("STANCE__1W"))
            .or_else(|| clips.iter().position(|c| c.starts_with("STANCE__")))
            .unwrap_or_default();
        let moving = rigid || !clips.is_empty() && !model.joints.is_empty();
        if !model.joints.is_empty() {
            let clip = clips.get(current).and_then(|name| model.clips.get(name));
            pose(&model, &gltf_model::pose(&model, clip, 0., false), &mut points, |_, _| true);
        }
        let two = model.images.iter().any(|t| t.name == "stump_noob");
        let mut parts = Vec::new();
        let mut caps = Vec::new();
        for p in &model.prims {
            let cap = model.prim_node(p).ends_with("_stumps").then(|| cut(&model, p)).flatten();
            let cap = cap.map(|joint| (joint, !caps.contains(&joint)));
            caps.extend(cap.map(|c| c.0));
            // Chess floors, weapon indicators, unplaced scenery and alternate
            // trap states occupy the same space as the playable arena.
            if ring && let Some(tex) = p.texture.and_then(|i| model.images.get(i)) {
                let name = tex.name.as_str();
                if name.starts_with("kon_z_")
                    || name.starts_with("dka_artifact")
                    || name.starts_with("yy_b_")
                    || name.starts_with("dka_claw")
                    || name.contains("_mrbl_")
                    || name.starts_with("zone_")
                    || matches!(
                        name,
                        "bl_beetle"
                            | "bl_hole2"
                            | "bl_thoraxe"
                            | "good_warning"
                            | "bad_warning"
                            | "dka_gem"
                            | "cy_shadow"
                            | "cp_bladed"
                            | "yy_g_boat"
                            | "st_bolt"
                            | "st_electric"
                            | "warhammer"
                    )
                    || (name == "lm_rock1" && p.count < 150)
                {
                    continue;
                }
            }
            let first = p.first_index as usize;
            let indices = model.indices.get(first..first + p.count as usize).context("Bad primitive")?;
            let Some(&base) = indices.iter().min() else { continue };
            let end = *indices.iter().max().context("Empty primitive")? as usize + 1;
            let range = base as usize..end;
            let vertices = points.get_mut(range.clone()).context("Bad vertex index")?;
            for v in vertices.iter() {
                *low = low.min(v.pos.into());
                *high = high.max(v.pos.into());
            }
            let tex = p.texture.and_then(|i| model.images.get(i)).map_or("", |t| t.name.as_str());
            // Noob is all black: only what shines shows him.
            if two && tex.starts_with("nb_") {
                vertices.iter_mut().for_each(|v| v.material[..2].copy_from_slice(&[0.6, 10.]));
            }
            // A prop the disc leaves at the origin goes as a whole, with what of it lies on the floor.
            let wide = vertices.iter().map(|v| v.pos[0].hypot(v.pos[2])).fold(0., f32::max);
            let tall = vertices.iter().map(|v| v.pos[1]).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
            let solid = tall.1 > 0.02 || wide < 1. && tall.0 < -0.1 && tall.1 > -0.01;
            let bolt = tex == "st_lightning01";
            if ring && wide < 3.8 && tall.0 < 3. && solid {
                continue;
            }
            // The outer walls of the Dragon King's hall carry no light: they get what the rest of it has.
            let wall = |t: &str| ["dka_marble", "dka_pillar", "dka_window"].iter().any(|w| t.starts_with(w));
            if ring
                && p.texture.is_some_and(|t| wall(&model.images[t].name))
                && vertices.iter().all(|v| v.color[..3] == [1.; 3])
            {
                for v in vertices.iter_mut() {
                    v.color[..3].fill(0.12);
                }
            }
            // A strip restart between far pieces, such as opposite trees in the Courtyard, draws a sliver across
            // the stage: one of a few triangles many times longer than the rest.
            let length = |t: [Vec3; 3]| t[0].distance(t[1]).max(t[1].distance(t[2])).max(t[2].distance(t[0]));
            let corners = |t: &[u32; 3]| t.map(|i| Vec3::from(vertices[(i - base) as usize].pos));
            let mut lengths: Vec<_> = indices.as_chunks::<3>().0.iter().map(|t| length(corners(t))).collect();
            lengths.sort_by(f32::total_cmp);
            let nth = |n: usize| lengths.get(n).copied().unwrap_or_default();
            let join = (nth(lengths.len() / 2) * 8.).max(nth(lengths.len().saturating_sub(5)) * 1.6).max(14.);
            let mut local = Vec::with_capacity(indices.len());
            for triangle in indices.as_chunks::<3>().0 {
                let ix = triangle.map(|i| i - base);
                let tri = ix.map(|i| Vec3::from(vertices[i as usize].pos));
                if !ring || bolt || !obscures_ring(tri) && length(tri) <= join {
                    if ring && tri.iter().all(|p| (-0.1..0.3).contains(&p.y)) && tri[0].distance(tri[1]) > 0. {
                        self.fx.floor.push(tri);
                    }
                    local.extend(ix);
                }
            }
            if local.is_empty() {
                continue;
            }
            let (material, soft_alpha) = p.texture.and_then(|i| materials.get(i)).copied().unwrap_or((white, false));
            let surface = if !model.joints.is_empty() {
                Surface::Actor
            } else if soft_alpha || vertices.iter().any(|v| v.color[3] < 0.98) {
                for v in vertices.iter_mut() {
                    v.material = [1.; 4];
                }
                Surface::Translucent
            } else {
                Surface::Scenery
            };
            let id = self.meshes.len() as u32;
            let storm = self.storm.as_mut().filter(|_| ring && !matches!(tex, "st_sky02" | "st_cloud"));
            let moves = moving || storm.is_some();
            ensure!(scene::mesh(id, material, surface, moves, vertices, &local), "Mesh rejected");
            self.meshes.push(id);
            if let Some(storm) = storm {
                let list = match tex {
                    "st_lightning01" => &mut storm.bolts,
                    "st_fire" => &mut storm.flames,
                    _ => &mut storm.dark,
                };
                list.push((id, vertices.to_vec()));
            }
            let twin = match tex {
                _ if !two => None,
                "body_remix" | "head" | "robo_stump" => Some(1),
                t if t.starts_with("sm_") => Some(1),
                _ => Some(0),
            };
            parts.push(Part { id, vertices: range, material, surface, indices: local, cap, twin });
        }
        if rigid {
            return Ok(Some(Rigid { model, points, parts }));
        }
        if moving {
            let numbers: Vec<_> = model.joints.iter().map(|&n| moves::number(&model, n)).collect();
            let main = model.vertices.iter().map(|v| {
                (0..4).max_by(|a, b| v.weights[*a].total_cmp(&v.weights[*b])).map_or(0, |i| v.joints[i] as usize)
            });
            self.animated.push(Animated {
                main: main.collect(),
                owner: vec![None; numbers.len()],
                numbers,
                world: vec![],
                pieces: vec![],
                thrown: vec![],
                stuck: vec![],
                gone: false,
                model,
                parts,
                points,
                clips,
                current,
                moves: Moves::default(),
                weapons: vec![],
                used: 0,
                projectile: None,
                freeze: None,
                drink: None,
                props: vec![],
                canteen: false,
                armed: false,
                style: 0,
                both: false,
                body: None,
            });
        }
        Ok(None)
    }

    pub fn clip(&self) -> Option<(&str, usize, usize)> {
        let a = self.animated.first()?;
        Some((&a.clips[a.current], a.current, a.clips.len()))
    }

    pub fn change_clip(&mut self, by: isize) {
        if let Some(a) = self.animated.first_mut() {
            a.current = cycle(a.current, by, a.clips.len());
            self.tick = 0;
        }
    }

    pub fn configure(&self, game: &mut Spar) {
        for (i, actor) in self.animated.iter().enumerate() {
            game.round.books[i] = actor.moves.book.clone();
            game.fatal[i] = actor.moves.finish;
            game.round.players[i].style_count = if actor.weapons.is_empty() { 2 } else { 3 };
            game.round.players[i].style %= game.round.players[i].style_count;
        }
    }

    /// Bodies do not go through each other. After every tick of the fight.
    pub fn apart(&self, game: &mut Spar) {
        for i in 0..game.round.players.len() {
            for j in i + 1..game.round.players.len() {
                let pair = [i, j].map(|i| game.round.players[i]);
                if pair.iter().any(|p| p.motion.paired() || p.down()) || pair[0].pos.distance(pair[1].pos) > 1700. {
                    continue;
                }
                let [Some(a), Some(b)] = [i, j].map(|i| {
                    let actor = Actor::new(game, i);
                    let fighter = self.animated.get(i)?;
                    let body = fighter.body.as_ref()?;
                    let pose =
                        body.pose(&fighter.moves.bones(&fighter.model, &fighter.clips, actor.player), actor.place());
                    let striking = matches!(actor.player.motion, Motion::Strike(_));
                    Some((pose, body.size, if striking { body::STRIKING } else { body::STANDING }))
                }) else {
                    continue;
                };
                let way = (pair[1].pos - pair[0].pos).normalize_or(pair[0].axis);
                let slide = body::overlap((&a.0, &a.1, a.2), (&b.0, &b.1, b.2), way, 0.);
                // A step at a time, for a pose may change at once.
                game.round.shove(i, j, way * (slide * 1000.).min(60.));
            }
        }
    }

    /// How many particles there are of an effect, and how many parts were cut off.
    #[cfg(test)]
    pub fn count(&self, owner: usize, name: &str) -> (usize, usize) {
        (self.fx.count(owner, name), self.animated.iter().map(|a| a.pieces.len()).sum())
    }

    #[cfg(test)]
    pub fn flashing(&self) -> bool {
        self.storm.as_ref().is_some_and(|s| s.light == LIT)
    }

    /// Whether the winner's other half is there.
    #[cfg(test)]
    pub fn both(&self) -> bool {
        self.animated.iter().any(|a| a.both)
    }

    /// Cuts off what the finishing move says, and lets it fall.
    fn maim(&mut self, game: &Spar, steps: u32) {
        let players = &game.round.players;
        let Some(i) = players.iter().position(|p| p.won) else {
            for a in &mut self.animated {
                a.stuck.fill(None);
                a.gone = false;
                if !a.pieces.is_empty() {
                    a.pieces.clear();
                    a.divide();
                }
            }
            return;
        };
        let foe = players[i].foe;
        let frame = if players[i].motion == Motion::Fatal { players[i].frame } else { u32::MAX };
        let (Some(hand), Some(from)) = (self.animated.get(i), self.animated.get(foe)) else { return };
        let cues: Vec<_> = hand.moves.cues.iter().filter(|c| c.at as u32 <= frame).collect();
        let cut = |c: &&&fx::Cue| c.what == "cut";
        let burst = cues.iter().find(|c| c.what == "burst").map(|c| c.at);
        let mut limbs: Vec<(u32, f32)> = vec![];
        for (joint, at) in cues.iter().filter(cut).map(|c| (c.joint, c.at)) {
            if !limbs.iter().any(|l| l.0 == joint) {
                limbs.push((joint, at));
            }
        }
        // The whole body comes apart.
        for joint in BODY.into_iter().filter(|_| burst.is_some()) {
            if !limbs.iter().any(|l| l.0 == joint) {
                limbs.push((joint, burst.unwrap_or_default()));
            }
        }
        let gone = cues.iter().any(|c| c.name == "flesh_explode");
        let front = Quat::from_rotation_y(ring::yaw(players[i].axis) + players[i].side as f32 * FRAC_PI_2);
        // What a limb is held by.
        let base = |joint: u32, bones: &[Mat4]| {
            let how = cues.iter().rfind(|c| c.what == "cut" && c.joint == joint && c.name.contains(['h', 'd', 'p']))?;
            let j = from.joint(joint);
            let then = *bones.get(j)? * from.model.inverse_bind[j].inverse();
            let mut given = how.name.split(' ');
            match given.next()? {
                "led" => Some(Hold::Led),
                "held" => {
                    let by = given.next()?.parse().ok()?;
                    Some(Hold::At(hand.frame(by) * within(given) * then.inverse()))
                }
                "put" => {
                    let by = given.next()?.parse().ok()?;
                    Some(Hold::At(from.frame(by) * within(given) * then.inverse()))
                }
                "spear" => {
                    let held = hand.weapons.first()?;
                    let j = held.grip.joint;
                    let weapon = hand.world[j] * hand.model.inverse_bind[j].inverse() * held.grip.mount;
                    // It stays on a weapon as that went in. On a blade that caught it, its neck is to the hand.
                    let at = if let Some(stuck) = hand.stuck[0] {
                        weapon * (Mat4::from_translation(Vec3::Y * 0.1) * stuck).inverse()
                    } else {
                        let share: f32 = given.next()?.parse().ok()?;
                        let way = weapon.transform_vector3(held.grip.tip);
                        let turn = Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)) * front;
                        Mat4::from_rotation_translation(turn, weapon.transform_point3(held.grip.tip * share))
                    };
                    Some(Hold::At(at * then.inverse()))
                }
                _ => None,
            }
        };
        let middle = from.at(9).with_y(0.);
        let mut new = vec![];
        for (number, at) in limbs {
            let joint = from.joint(number);
            if from.pieces.iter().any(|p| p.joint == joint) {
                continue;
            }
            let place = from.at(number);
            let away = (place.with_y(0.) - middle).normalize_or(Vec3::X);
            let how = cues.iter().filter(cut).find(|c| c.joint == number && c.at == at && c.name.contains([' ', 'g']));
            let mut given = how.map_or("", |c| c.name.as_str()).split(' ');
            let mut fall = 0.003;
            let speed = match given.next() {
                Some("toss") => {
                    let mut n = given.map(|n| n.parse::<f32>().unwrap_or_default());
                    let mut next = || n.next().unwrap_or_default();
                    let speed = Vec3::new(next(), next(), next());
                    fall = -next();
                    front * speed
                }
                Some("fling") => away * 0.035 + Vec3::Y * 0.05,
                _ if burst == Some(at) => away * 0.03 + Vec3::Y * 0.045,
                _ => away * if number == 0 { 0.004 } else { 0.018 } + Vec3::Y * if number == 0 { 0. } else { 0.035 },
            };
            new.push(Piece::new(joint, from.world.clone(), place, speed, fall));
        }
        let bases: Vec<_> =
            from.pieces.iter().chain(&new).map(|p| base(from.numbers[p.joint].unwrap_or(255), &p.bones)).collect();
        let sticks = hand.moves.cues.iter().filter(|c| c.what == "stick");
        let sticks: Vec<_> =
            sticks.map(|c| (c.at as u32, c.joint, c.name.parse::<f32>().unwrap_or_default())).collect();
        let victim = &mut self.animated[foe];
        victim.gone = gone;
        for _ in 0..steps {
            victim.pieces.iter_mut().for_each(Piece::step);
        }
        if !new.is_empty() {
            victim.pieces.extend(new);
            victim.divide();
        }
        for (piece, base) in victim.pieces.iter_mut().zip(bases) {
            piece.held = base;
        }
        // A weapon that was thrown goes into the other, and stays there: straight, or up first and down again to a kick.
        let middle = |joint: u32| Mat4::from_translation(Vec3::Y * if joint == 16 { 0.1 } else { 0. });
        let into: Vec<_> = sticks.iter().map(|s| victim.frame(s.1) * middle(s.1)).collect();
        let winner = &mut self.animated[i];
        for k in 0..winner.thrown.len() {
            let Some((at, last)) = winner.thrown[k].filter(|t| frame > t.1 && !winner.drawn(k, frame)) else {
                continue;
            };
            let Some((&(lands, _, along), joint)) = sticks.iter().zip(&into).nth(k) else { continue };
            let leaves = lands.saturating_sub(9).max(last);
            let from = at.w_axis.truncate();
            let place = if let Some(stuck) = winner.stuck[k] {
                *joint * stuck
            } else if frame < leaves {
                let (t, whole) = ((frame - last) as f32, (leaves - last) as f32);
                let turn = Mat4::from_axis_angle(front * Vec3::X, t * 0.25);
                let up = Vec3::Y * 0.001 * t * (whole - t);
                Mat4 { w_axis: (from + up).extend(1.), ..turn * at }
            } else {
                let share = ((frame - leaves) as f32 / 9.).min(1.);
                let deep = at.transform_vector3(winner.weapons[k].grip.tip * along);
                let place = from.lerp(joint.w_axis.truncate() - deep, share);
                let place = Mat4 { w_axis: place.extend(1.), ..at };
                if share == 1. {
                    winner.stuck[k] = Some(joint.inverse() * place);
                }
                place
            };
            winner.weapons[k].mesh.place(place);
        }
    }

    /// From the hand that throws a spear to where that is: in the air, in the other, or, in a victory, at the camera.
    fn spear(&self, game: &Spar, i: usize, eye: Vec3) -> Option<(Vec3, Vec3)> {
        let round = &game.round;
        let p = round.players.get(i)?;
        let hand = self.animated[i].at(24);
        let thrown = matches!(p.special, Special::Spear(_));
        let to = if let Some(shot) = round.shots[i].filter(|s| matches!(s.kind, Special::Spear(_))) {
            world(shot.pos, 1.43)
        } else if let foe = &round.players[p.foe]
            && thrown
            && (foe.hitter, foe.motion) == (i, Motion::Stagger)
            && foe.speed != 0
        {
            // It pulls them in, its shaft out of the chest.
            let chest = self.animated[p.foe].at(9);
            chest + (hand - chest).normalize_or_zero() * 0.25
        } else if p.motion == Motion::Win {
            // A little below the lens.
            let lens = eye + (self.center - eye).normalize_or(Vec3::NEG_Z) * 0.8 - Vec3::Y * 0.1;
            hand.lerp(lens, round.books[i].victory.spear(p.frame)?)
        } else {
            return None;
        };
        Some((hand, to))
    }

    /// Where each object of the finishing move is, if it is there.
    fn held(&self, spar: Option<&Spar>, i: usize) -> Vec<Option<Mat4>> {
        let actor = &self.animated[i];
        let player = spar.and_then(|game| game.round.players.get(i)).filter(|p| p.motion == Motion::Fatal);
        let place = |k: usize, n: usize| {
            let (p, cue) = (player?, &actor.moves.cues[n]);
            let now = |c: &fx::Cue| c.at <= p.frame as f32;
            let mut given = cue.name.split(' ');
            let object = given.next()?;
            let ends = if cue.what == "scream" {
                "burst"
            } else if cue.what == "ice" {
                "thaw"
            } else {
                "let"
            };
            let over = |c: &fx::Cue| c.what == ends && (ends != "let" || c.name == object) && now(c);
            let since = p.frame as f32 - cue.at;
            // A star is on its way before it lands.
            let early = if cue.what == "dart" { 8. } else { 0. };
            if since < -early || actor.moves.cues[n..].iter().any(over) {
                return None;
            }
            let foe = self.animated.get(p.foe)?;
            let from = |a: &Animated| a.frame(0).w_axis.truncate();
            let ahead = (from(foe) - from(actor)).with_y(0.);
            let front = Quat::from_rotation_y(ahead.x.atan2(ahead.z));
            match cue.what.as_str() {
                "dart" => {
                    let to = foe.frame(cue.joint);
                    let turn = Quat::from_rotation_y(cue.joint as f32) * Quat::from_rotation_x(cue.joint as f32 * 0.9);
                    let deep = if matches!(cue.joint, 6 | 9) { 0.17 } else { 0.1 };
                    let stuck = Mat4::from_rotation_translation(turn, Vec3::Z * deep);
                    let share = (since / early + 1.).min(1.);
                    let place = actor.at(25).lerp(to.transform_point3(stuck.w_axis.truncate()), share);
                    return Some(Mat4 { w_axis: place.extend(1.), ..to * stuck });
                }
                "ice" => {
                    // It grows about the legs.
                    let share = (since / 70.).min(1.);
                    let size = Vec3::new(0.55 + 0.35 * share, 0.12 + 0.33 * share, 0.55 + 0.35 * share);
                    let at = Mat4::from_translation(from(foe).with_y(0.));
                    return Some(at * Mat4::from_quat(front) * Mat4::from_scale(size));
                }
                "scream" => {
                    // Rings of two halves each, from the mouth to the other.
                    let share = (since / 24. + (k / 2) as f32 * 2. / CURLS as f32).fract();
                    let mouth = actor.at(16) + front * Vec3::new(0., -0.03, 0.12);
                    let to = foe.at(9);
                    let way = Quat::from_rotation_arc(Vec3::Z, (to - mouth).normalize_or(Vec3::Z));
                    let spin = Quat::from_rotation_z(since * 0.11 + (k / 2) as f32 + (k % 2) as f32 * PI);
                    let at = mouth + (to - mouth) * share * 1.15;
                    return Some(Mat4::from_scale_rotation_translation(
                        Vec3::splat(0.35 + 1.1 * share),
                        way * spin,
                        at,
                    ));
                }
                _ => {}
            }
            let who = if cue.other { p.foe } else { i };
            let joint = if cue.joint < 38 { cue.joint } else { 25 };
            let by = self.animated.get(who)?.frame(joint);
            Some(by * within(given))
        };
        actor.props.iter().enumerate().map(|(k, p)| place(k, p.0)).collect()
    }

    /// Perspective divide using the same orbit, pitch and lens as Scene.
    pub fn project(&self, pos: Vec2, y: f32, aspect: f32) -> [f32; 2] {
        let offset = world(pos, y) - self.center;
        let (sin, cos) = self.angle.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        let dx = offset.x * cos - offset.z * sin;
        let dz = offset.x * sin + offset.z * cos;
        let dy = offset.y * flat - dz * up;
        let depth = self.distance / aspect.clamp(0.3, 1.) - offset.y * up - dz * flat;
        let scale = 0.5 / (0.4_f32.tan() * depth.max(0.25));
        [0.5 + dx * scale / aspect, 0.5 - dy * scale]
    }

    pub fn show(&mut self, aspect: f32, spar: Option<&Spar>) {
        let mut lens = 0.8;
        if let Some(game) = spar {
            let players = &game.round.players;
            let intro = (game.intro as f32 / INTRO as f32).powi(2);
            let (center, distance, yaw, pitch) = game.round.camera.frame(aspect, game.round.width());
            // The victory carries them off their place: the camera goes with their hips.
            let hips = |i: usize| {
                let fighter = self.animated.get(i)?;
                let place = Actor::new(game, i);
                let bones = fighter.moves.bones(&fighter.model, &fighter.clips, place.player);
                Some((fighter.body.as_ref()?.pose(&bones, place.place())[0], place.place()))
            };
            self.center = center;
            let big = if game.skill == 4 && game.mode == crate::spar::Mode::Arcade { 0.68 } else { 0. };
            self.distance = distance + big + intro * 0.84;
            self.angle = yaw + 0.26 * intro;
            self.pitch = pitch + 0.09 * intro;
            // The shots of the victory, each from where the last has brought the camera.
            if let Some(i) = game.round.winner()
                && let Some(book) = game.round.books.get(i)
                && let Some(tick) = book.since(&players[i])
                && let Some((hips, place)) = hips(i)
            {
                let (sin, cos) = self.angle.sin_cos();
                let (up, flat) = self.pitch.sin_cos();
                let mut eye = self.center + Vec3::new(sin * flat, up, cos * flat) * self.distance;
                for shot in &book.victory.shots {
                    let Some((at, point, share)) = shot.view(tick as f32) else { continue };
                    let along = if shot.walks { (hips - place.w_axis.truncate()).with_y(0.) } else { Vec3::ZERO };
                    eye = eye.lerp(place.transform_point3(at) + along, share);
                    self.center = self.center.lerp(place.transform_point3(point) + along, share);
                }
                let ahead = (self.center - eye).normalize_or(Vec3::NEG_Z);
                let jolt = book.victory.jolt(tick);
                eye += ahead * jolt.x + ahead.cross(Vec3::Y) * jolt.y * 0.3;
                self.center += ahead.cross(Vec3::Y) * jolt.y;
                let way = eye - self.center;
                self.distance = way.length();
                self.angle = way.x.atan2(way.z);
                self.pitch = (way.y / self.distance.max(0.01)).asin();
            }
            // A finishing move has its own camera on the disc.
            if let Some(i) = players.iter().position(|p| p.motion == Motion::Fatal)
                && let Some(shot) = &self.animated[i].moves.shot
            {
                let place = Actor::new(game, i).place();
                // Its height is from the floor.
                let place = Mat4 { w_axis: place.w_axis.with_y(0.), ..place };
                let (at, way) = shot.view(players[i].frame as f32);
                let way = place.transform_vector3(way);
                self.distance = 3.;
                self.center = place.transform_point3(at) + way * self.distance;
                self.angle = (-way.x).atan2(-way.z);
                self.pitch = (-way.y).asin();
                lens = LENS;
            }
            self.tick = game.round.ticks;
        }
        for (i, a) in self.animated.iter_mut().enumerate() {
            let actor = spar.filter(|game| i < game.round.players.len()).map(|game| Actor::new(game, i));
            a.pose(self.tick, actor, self.center);
        }
        let steps = std::mem::take(&mut self.steps).min(8);
        let (sin, cos) = self.angle.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        let distance = self.distance / self.zoom / aspect.clamp(0.3, 1.);
        let eye = self.center + Vec3::new(sin * flat, up, cos * flat) * distance;
        if let Some(game) = spar {
            self.maim(game, steps);
            let ahead = (self.center - eye).normalize_or(Vec3::NEG_Z);
            let cues: Vec<_> = self.animated.iter().map(|a| a.moves.cues.as_slice()).collect();
            let joints = |who: usize, joint: u32| {
                let Some(a) = self.animated.get(who) else { return Mat4::ZERO };
                match &a.drink {
                    // Held upside down, it pours from its lowest point.
                    Some(drink) if joint == fx::MOUTH => {
                        let points = drink.points.iter().map(|p| Vec3::from(p.pos));
                        Mat4::from_translation(points.min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(Vec3::ZERO))
                    }
                    _ if joint == fx::TORCH => {
                        let Some((n, _)) = a.props.first() else { return Mat4::ZERO };
                        let cue = &a.moves.cues[*n];
                        let held = within(cue.name.split(' ').skip(1));
                        a.frame(cue.joint) * held
                    }
                    _ => a.frame(joint),
                }
            };
            for _ in 0..steps {
                self.fx.step(game, &cues, &joints, eye, ahead);
            }
        }
        let mut scene = Scene::new(eye.into(), self.center.into(), lens);
        scene.clip = [distance * 0.003, (distance * 30.).max(1200.)];
        scene.background = Some([19, 24, 32]);
        scene.ambient = [0.64, 0.66, 0.71];
        scene.fill = [0.14, 0.13, 0.12];
        scene.lights[0] = Light { color: [0.68, 0.62, 0.51], toward: [0.48, 0.64, 0.6] };
        scene.lights[1] = Light { color: [0.37, 0.47, 0.58], toward: [-0.6, 0.48, -0.64] };
        if let Some(game) = spar {
            // The view's bottom ray must hit the arena floor beyond the
            // near plane, even at the furthest zoom and steepest pitch.
            let floor = eye.y / (up + flat * 0.4_f32.tan()).max(0.001);
            scene.clip[0] = (distance - 1.95).min(floor * 0.97).max(0.05);
            if game.dark > 0 {
                // All that is far goes at once, the walls about them a little later.
                let sight = SIGHT + 20. * (1. - game.dark as f32 / DUSK as f32).max(0.);
                scene.fog = Some(([0.; 3], [255., -0.255 / sight, 0.]));
                scene.background = Some([0; 3]);
                scene.clip[0] = 0.05;
            }
            let orbit = Mat4::from_rotation_y(self.angle);
            for light in &mut scene.lights[..2] {
                light.toward = orbit.transform_vector3(light.toward.into()).into();
            }
            scene.shadow = Some(scene::Shadow {
                toward: scene.lights[0].toward,
                floor: 0.,
                alpha: 0.65,
                around: game.round.edges().map(|p| world(p, 0.).into()),
            });
            scene.ambient = [0.49, 0.49, 0.55];
            scene.lights[2] = Light { color: [0.30, 0.20, 0.12], toward: [0., 0.6, -0.8] };
        }
        scene.tick = self.tick;
        scene.meshes.clone_from(&self.meshes);
        let spears: Vec<_> = (0..self.animated.len()).map(|i| spar.and_then(|game| self.spear(game, i, eye))).collect();
        for (i, line) in spears.iter().enumerate() {
            self.fx.rope(i, *line);
            if line.is_some() {
                scene.clip[0] = scene.clip[0].min(0.05);
            }
        }
        if let Some(storm) = &mut self.storm {
            storm.show(self.fx.storm, self.tick, eye, self.center, &mut scene.meshes);
        }
        self.fx.draw(eye, self.center, &mut scene.meshes);
        let held: Vec<_> = (0..self.animated.len()).map(|i| self.held(spar, i)).collect();
        for (i, actor) in self.animated.iter_mut().enumerate() {
            if actor.gone
                || spar.and_then(|game| game.round.players.get(i)).is_some_and(|p| p.hidden())
                || spar.is_some_and(|game| {
                    let round = &game.round;
                    let won = |p: &Player| p.motion == Motion::Win && round.books[i].victory.hidden(p.frame);
                    round.players.get(i).is_some_and(won)
                })
            {
                scene.meshes.retain(|id| !actor.parts.iter().any(|p| p.id == *id));
            }
            for p in &actor.parts {
                if p.twin.is_some_and(|t| t != actor.style) && !actor.both {
                    scene.meshes.retain(|id| *id != p.id);
                }
                if p.cap.is_some_and(|(n, _)| !actor.pieces.iter().any(|c| actor.numbers[c.joint] == Some(n))) {
                    scene.meshes.retain(|id| *id != p.id);
                }
            }
            let mut hide = |m: &Rigid| scene.meshes.retain(|id| !m.parts.iter().any(|p| p.id == *id));
            for (w, thrown) in actor.weapons.iter().zip(&actor.thrown) {
                if thrown.is_none() {
                    hide(&w.mesh)
                }
            }
            if let Some(mesh) = &mut actor.projectile {
                if let Some((from, to)) = spears[i] {
                    let way = (to - from).normalize_or(Vec3::Z);
                    mesh.place(Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, way), to));
                } else if let Some(shot) = spar.and_then(|game| game.round.shots[i]) {
                    let height = if matches!(shot.kind, Special::Ground(_)) { 0.3 } else { 1.23 };
                    let rot = Mat4::from_rotation_y(ring::yaw(shot.velocity) + FRAC_PI_2);
                    mesh.place(Mat4::from_translation(world(shot.pos, height)) * rot);
                } else {
                    hide(mesh)
                }
            }
            for ((n, mesh), place) in actor.props.iter_mut().zip(&held[i]) {
                match place {
                    Some(place) if actor.moves.cues[*n].name.starts_with("spine") => mesh.hang(*place),
                    Some(place) => mesh.place(*place),
                    None => hide(mesh),
                }
            }
            if let Some(mesh) = &mut actor.drink {
                let tick = spar.and_then(|game| Some((game.round.players.get(i)?, game.round.books.get(i)?)));
                let tick = tick.and_then(|(p, book)| book.since(p));
                let cue = actor.moves.book.victory.cues.iter().find(|c| c.what == "drink");
                if let Some(cue) = cue.filter(|c| tick.is_some_and(|t| t as f32 >= c.at)) {
                    let hand = actor.numbers.iter().position(|n| *n == Some(cue.joint)).unwrap_or(0);
                    let hand = actor.world[hand] * actor.model.inverse_bind[hand].inverse();
                    let held = if actor.canteen {
                        // Its neck is where the hand is. How it is turned is made after a recording of the game.
                        Mat4::from_rotation_z(3.95)
                    } else {
                        // `gourd_ang` and `gourd_pos` of the disc.
                        Mat4::from_translation(Vec3::new(-0.2, -0.15, -0.1)) * Mat4::from_rotation_x(1.1)
                    };
                    mesh.place(hand * held);
                } else {
                    hide(mesh)
                }
            }
            if let Some(mesh) = &mut actor.freeze {
                let ice =
                    |(n, p): &(usize, &Player)| p.motion == Motion::Frozen && p.hitter == i || *n == i && p.cloned();
                if let Some((_, p)) = spar.and_then(|game| game.round.players.iter().enumerate().find(ice)) {
                    mesh.place(Mat4::from_translation(world(p.pos, 0.)) * Mat4::from_rotation_y(ring::yaw(p.axis)));
                } else {
                    hide(mesh)
                }
            }
        }
        scene::show(Some(scene));
    }
}

//! Upload one selection at a time. Static scenery stays on the GPU. Animated meshes update only their vertices.
use crate::actor::{self, Actor};
use crate::arms::{self, Rack};
use crate::body::{self, Body};
use crate::grip::Grip;
use crate::ground::{self, Ground, Lights, Told};
use crate::ring::{self, world};
use crate::scenery::{self, Moves as Moving};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use kumite_assets::console::formats::gltf_model::{self, ModelData};
use kumite_sdk::scene::{self, Filter, Light, Scene, Surface, Vertex};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::Range;
use std::sync::Arc;

use crate::book::Book;
use crate::catalog::{Archive, Asset, Item, cycle};
use crate::extras::{self, Stands};
use crate::fx::{self, Fx, Hold, Piece};
use crate::moves::{self, Moves};
use crate::shelf::{Kit, Shelf, twin};
use crate::spar::{DUSK, Finisher, INTRO, Motion, Player, Spar};
use crate::stage::{self, Storm};
use crate::swarm::{self, Giant, Swarm};
use crate::walls;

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
    /// How they hold the arena's weapon.
    found: Option<Grip>,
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

impl Animated {
    /// The skin's matrices in the model's own space, with the head turned to the foe.
    fn bones(&self, actor: &Actor) -> Vec<Mat4> {
        actor.bones(&self.moves, &self.model, &self.clips)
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
        self.armed = actor.is_some_and(|a| a.armed());
        for i in 0..self.weapons.len() {
            let drawn = fatal.is_some_and(|f| self.drawn(i, f));
            // Baraka's blades are a part of him, in his arms until he needs them.
            if self.weapons[i].grip.slides {
                let out = actor.map_or(0., |a| match a.player.motion {
                    Motion::Fatal if drawn => {
                        let from = self.moves.cues.iter().find(|c| c.what == "draw").map_or(0., |c| c.at);
                        ((a.player.frame as f32 - from) / 18.).min(1.)
                    }
                    _ if drawn => 1.,
                    _ => a.blades(),
                });
                if let Some(j) = actor::blade(&self.model, i) {
                    let bind = self.model.inverse_bind[j];
                    bones[j] = bones[j] * bind.inverse() * actor::drawn(out) * bind;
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
            && let Some(bones) = won.and_then(|tick| actor::partner(&self.model, self.style, tick))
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
pub fn pose(model: &ModelData, bones: &[Mat4], points: &mut [Vertex], with: impl Fn(usize, usize) -> bool) {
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

/// How much there is at a tick of what comes and goes: this many ticks away, this many there, and so many of 128 parts
/// a tick in between.
// shortcut: which of the script's two numbers is which is a guess; swap them if a recording shows it
fn pulse(tick: u32, dark: u32, lit: u32, step: f32) -> f32 {
    let fade = (128. / step).ceil();
    let (dark, lit) = (dark as f32, lit as f32);
    let t = tick as f32 % (dark + lit + 2. * fade);
    ((t - dark) / fade).min((dark + lit + 2. * fade - t) / fade).clamp(0., 1.)
}

/// A mesh of the stage that something happens to.
struct Thing {
    id: u32,
    points: Vec<Vertex>,
    moves: Vec<Moving>,
    /// On which levels it is there.
    levels: Vec<bool>,
    /// Only by night, or only by day.
    night: Option<bool>,
    /// It is gone once it is broken.
    glass: bool,
    /// The number of what flies about then.
    flies: Option<u32>,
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
    ground: Arc<Ground>,
    /// The level in front of the camera, and the triangles of the floor of each.
    level: usize,
    floors: Vec<Vec<[Vec3; 3]>>,
    arena: String,
    /// Of each level, if the pak has them.
    lights: Vec<Lights>,
    scenery: Vec<Thing>,
    /// The meshes that are not seen from behind, and the planes they are in, where the first level has them.
    sides: Vec<(u32, Vec<Vec4>, [Vec3; 2])>,
    /// The meshes of what is no wider than a pillar, and the room it takes.
    slim: Vec<(std::ops::Range<u32>, Vec3, Vec3)>,
    /// The meshes that are to be seen or not by the way the camera looks, and their objects.
    walls: Vec<(u32, u32)>,
    /// What stands in the arena beside its scenery.
    extras: Vec<Stands>,
    /// The floor that broke last.
    broken: Option<extras::Broken>,
    /// The beetles, their mesh, and the corners of all of them, each about its own middle.
    swarm: Option<(Swarm, u32, Vec<Vertex>)>,
    /// How far the wheels of the grinder have turned.
    wheels: f32,
    /// The weapon in somebody's hand, and the meshes of what lies there without them.
    arm: Option<Rigid>,
    lying: Vec<u32>,
    /// Something of glass that broke.
    smashed: Option<extras::Broken>,
    /// The pictures of what burns, by the file of its frames.
    frames: HashMap<&'static str, u32>,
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
            frames: HashMap::new(),
            storm: files.iter().any(|f| f.file.starts_with("skytemple/")).then(Storm::default),
            ground: Arc::default(),
            level: 0,
            floors: vec![],
            scenery: vec![],
            sides: vec![],
            slim: vec![],
            walls: vec![],
            extras: vec![],
            broken: None,
            swarm: None,
            wheels: 0.,
            arm: None,
            lying: vec![],
            smashed: None,
            arena: String::new(),
            lights: vec![],
        };
        let (mut low, mut high) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let mut models = files.iter().map(|file| Self::decode(file)).collect::<Result<Vec<_>>>()?;
        if framing == Framing::Ring {
            let id = files.first().and_then(|f| f.file.split('/').next()).unwrap_or_default();
            let all = crate::read("arenas.json").ok().and_then(|b| serde_json::from_slice(&b).ok());
            let told: Option<Told> = all.and_then(|mut a: HashMap<String, Told>| a.remove(id));
            // A pak without the file has the old ring.
            view.floors = if let Some(told) = told {
                let mut ground = Ground::new(id, &told);
                arms::lay(id, &mut ground);
                view.ground = Arc::new(ground);
                view.arena = id.into();
                let places: Vec<_> = view.ground.levels.iter().map(|l| l.origin).collect();
                view.lights = told.lights;
                let ambient = view.lights.first().map_or([0.; 3], |l| l.scenery);
                stage::place(id, &mut models, &places, ambient)
            } else {
                vec![stage::tidy(id, &mut models)]
            };
            view.fx.floor = view.floors[0].clone();
        }
        for model in models {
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
        for extra in extras::of(&arena.name) {
            let Some(asset) = arena.models.iter().find(|m| m.name == extra.model) else { continue };
            let model = Self::decode(asset)?;
            if let Some(mesh) = view.add(model, &mut Vec3::default(), &mut Vec3::default(), true, true)? {
                let parts = mesh.parts.into_iter().map(|p| (p.id, p.vertices)).collect();
                view.extras.push(Stands::new(extra, mesh.model, mesh.points, parts));
            }
        }
        let shelf = Shelf::open(&crate::read)?;
        // The clips of the finishing moves are with one more model, on the same bones.
        let mut deaths = shelf.clips("fatalityanims")?;
        moves::finishers(&mut deaths, &shelf.common);
        let rack = Rack::open(&shelf, &arena.name)?;
        let Shelf { files, books, .. } = &shelf;
        for fighter in fighters {
            let Kit { mut model, mut moves, weapons: own, used, projectile, freeze, drink } =
                shelf.fighter(&fighter.name)?;
            let found = rack.as_ref().and_then(|r| r.teach(&mut model, &mut moves));
            let mut weapons = Vec::new();
            for (grip, weapon) in own {
                if let Some(mesh) = view.add(weapon, &mut Vec3::default(), &mut Vec3::default(), false, true)? {
                    weapons.push(Held { grip, mesh });
                }
            }
            // shortcut: a duel's finishing moves only, as the match has them.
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
            let canteen = drink.as_ref().is_some_and(|d| d.1);
            let mut object = |model: Option<ModelData>| -> Result<Option<Rigid>> {
                let Some(model) = model else { return Ok(None) };
                view.add(model, &mut Vec3::default(), &mut Vec3::default(), false, true)
            };
            let (projectile, freeze) = (object(projectile)?, object(freeze)?);
            let drink = object(drink.map(|d| d.0))?;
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
            actor.canteen = canteen;
            actor.drink = drink;
            actor.projectile = projectile;
            actor.freeze = freeze;
            actor.moves = moves;
            actor.thrown = vec![None; weapons.len()];
            actor.stuck = vec![None; weapons.len()];
            actor.weapons = weapons;
            actor.used = used;
            actor.found = found;
            actor.body = body;
        }
        if let Some(rack) = rack {
            view.arm = view.add(rack.model, &mut Vec3::default(), &mut Vec3::default(), false, true)?;
        }
        let mut owners: Vec<_> =
            fighters.iter().enumerate().map(|(i, f)| (i, f.name.trim_end_matches("_alt"))).collect();
        owners.push((fx::STAGE, arena.name.as_str()));
        let floor = std::mem::take(&mut view.fx.floor);
        view.fx = Fx::load(files, &owners, &crate::read, &mut |image, add| {
            let material = view.materials;
            let size = [image.width(), image.height()];
            ensure!(scene::material(material, size, Filter::Smooth, image), "Texture rejected");
            view.materials += 1;
            let mesh = view.meshes.len() as u32;
            let points = vec![Vertex { material: [1.; 4], ..Vertex::default() }; fx::ROOM * 4];
            let indices: Vec<u32> = (0..fx::ROOM as u32).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|n| i * 4 + n)).collect();
            let surface = if add { Surface::Additive } else { Surface::Translucent };
            ensure!(scene::mesh(mesh, material, surface, true, &points, &indices), "Mesh rejected");
            view.meshes.push(mesh);
            Ok(mesh)
        })?;
        view.fx.floor = floor;
        view.fx.air(0, view.ground.levels.first().map_or(Vec3::ZERO, |l| l.origin));
        Ok(view)
    }

    fn decode(file: &Asset) -> Result<ModelData> {
        ModelData::from_glb_with(&crate::read(&file.file)?, None, &|name| !name.ends_with("_stumps"))
            .map_err(|s| anyhow!(s))
            .with_context(|| file.file.clone())
    }

    /// Sixteen frames in one picture, four in a row: again from the first if there are fewer.
    fn frames(&mut self, file: &'static str, count: u32) -> Result<u32> {
        if let Some(id) = self.frames.get(file) {
            return Ok(*id);
        }
        let mut all = image::RgbaImage::new(0, 0);
        for n in 0..16 {
            let one = image::load_from_memory(&crate::read(&format!("{file}_{:03}.png", n % count))?)?;
            let (wide, high) = (one.width(), one.height());
            if n == 0 {
                all = image::RgbaImage::new(wide * 4, high * 4);
            }
            image::imageops::replace(&mut all, &one, (n % 4 * wide).into(), (n / 4 * high).into());
        }
        let id = self.material([all.width(), all.height()], &all)?;
        self.frames.insert(file, id);
        Ok(id)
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
                    material: if model.joints.is_empty() { [0., 1., 0., 0.] } else { [0.04, 24., 0., 1.] },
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
                vertices.iter_mut().for_each(|v| v.material[..2].copy_from_slice(&[0.3, 10.]));
            }
            let local: Vec<_> = indices.iter().map(|i| i - base).collect();
            let (mut material, soft_alpha) =
                p.texture.and_then(|i| materials.get(i)).copied().unwrap_or((white, false));
            // (the pieces of what stands beside the scenery have numbers of their own)
            let object = stage::object(&model, p).filter(|_| ring && !rigid);
            let does: Vec<_> = object.iter().flat_map(|n| scenery::moves(&self.arena, *n)).collect();
            let fades = does.iter().any(|d| matches!(d, Moving::Pulses(..) | Moving::Burns(_)));
            if does.iter().any(|d| matches!(d, Moving::Burns(_))) {
                let (file, count) = scenery::frames(&self.arena, object);
                material = self.frames(file, count)?;
            }
            // What stands in an arena has its light worked out with its pose.
            let stands = ring && rigid;
            let surface = if stands {
                vertices.iter_mut().for_each(|v| v.material = [0., 1., 0., 0.]);
                Surface::Scenery
            } else if !model.joints.is_empty() {
                Surface::Actor
            } else if soft_alpha || fades || vertices.iter().any(|v| v.color[3] < 0.98) {
                for v in vertices.iter_mut() {
                    v.material = [1.; 4];
                }
                Surface::Translucent
            } else {
                Surface::Scenery
            };
            // (what stands in for a wall comes and goes with the camera alone)
            let instead = |n| walls::instead(&self.arena, n);
            let there = |level| object.is_none_or(|n| instead(n) || !scenery::hidden(&self.arena, level, n));
            let levels: Vec<_> = (0..self.floors.len()).map(there).collect();
            let wall = object.filter(|n| ring && walls::changes(&self.arena, *n));
            let changes = object
                .is_some_and(|n| scenery::night(&self.arena, n).is_some() || scenery::dark(&self.arena, n).is_some());
            let beetles = ring && !rigid && swarm::is(&self.arena, object);
            let slim = stage::slim(vertices).filter(|_| ring && !rigid && !moving && object.is_some() && !beetles);
            let glass = object.is_some_and(|n| extras::glass(&self.arena, n));
            let flies = object.filter(|n| extras::flies(&self.arena, *n));
            let start = self.meshes.len() as u32;
            let lies = object.is_some_and(|n| arms::lies(&self.arena, n));
            let clear = p.texture.and_then(|i| model.images.get(i)).is_some_and(|t| stage::clear(&t.rgba));
            if ring
                && !rigid
                && !moving
                && surface == Surface::Scenery
                && does.is_empty()
                && !(changes || clear || beetles || lies)
                && stage::solid(tex)
                && stage::stands(vertices, &self.ground.levels)
            {
                let travels = levels.len() > 1;
                let moves = travels || self.storm.is_some();
                for (points, indices, planes) in stage::sides(vertices, &local) {
                    let id = self.meshes.len() as u32;
                    ensure!(scene::mesh(id, material, surface, moves, &points, &indices), "Mesh rejected");
                    self.meshes.push(id);
                    self.walls.extend(wall.map(|n| (id, n)));
                    if !planes.is_empty() {
                        self.sides.push((id, planes, stage::room(&points)));
                    }
                    if let Some(storm) = self.storm.as_mut().and_then(|s| s.of(tex)) {
                        storm.push((id, points.clone()));
                    }
                    if travels {
                        self.scenery.push(Thing {
                            id,
                            points,
                            moves: vec![],
                            levels: levels.clone(),
                            night: None,
                            glass,
                            flies,
                        });
                    }
                }
                self.slim.extend(slim.map(|(low, high)| (start..self.meshes.len() as u32, low, high)));
                continue;
            }
            self.slim.extend(slim.map(|(low, high)| (start..start + 1, low, high)));
            let id = self.meshes.len() as u32;
            let storm = self.storm.as_mut().filter(|_| ring && !rigid).and_then(|s| s.of(tex));
            let travels = ring && !rigid && self.floors.len() > 1;
            let moves = moving || storm.is_some() || !does.is_empty() || travels;
            ensure!(scene::mesh(id, material, surface, moves, vertices, &local), "Mesh rejected");
            self.meshes.push(id);
            self.walls.extend(wall.map(|n| (id, n)));
            self.lying.extend(lies.then_some(id));
            if let Some(storm) = storm {
                storm.push((id, vertices.to_vec()));
            }
            let night = object.and_then(|n| scenery::night(&self.arena, n));
            let dark = object.and_then(|n| scenery::dark(&self.arena, n));
            if let Some(dark) = dark {
                // The same once more, in the picture it has by night.
                let bytes = crate::read(&format!("{}/{dark}.png", self.arena))?;
                let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_rgba8();
                let material = self.material([image.width(), image.height()], &image)?;
                let id = self.meshes.len() as u32;
                ensure!(scene::mesh(id, material, surface, moves, vertices, &local), "Mesh rejected");
                self.meshes.push(id);
                let (points, moves) = (vertices.to_vec(), does.clone());
                self.scenery.push(Thing {
                    id,
                    points,
                    moves,
                    levels: levels.clone(),
                    night: Some(true),
                    glass: false,
                    flies,
                });
            }
            if beetles {
                let mut corners = vertices.to_vec();
                let first = self.ground.levels[0].origin;
                corners.iter_mut().for_each(|v| v.pos = (Vec3::from(v.pos) + first).into());
                self.swarm = Some((Swarm::new(0), id, corners));
            } else if ring && (!does.is_empty() || glass || travels || night.is_some() || dark.is_some()) {
                let night = night.or(dark.map(|_| false));
                self.scenery.push(Thing { id, points: vertices.to_vec(), moves: does, levels, night, glass, flies });
            }
            let twin = twin(&model, tex);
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
                found: None,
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

    /// Shows the level of the arena the round is on, and its moving pictures as they are at this tick.
    fn scenery(&mut self, level: usize, eye: Vec3) {
        let new = level != self.level && level < self.floors.len();
        if new {
            let by = self.ground.levels[level].origin - self.ground.levels[self.level].origin;
            self.level = level;
            self.fx.floor = self.floors[level].clone();
            for v in self.scenery.iter_mut().flat_map(|m| &mut m.points) {
                v.pos = (Vec3::from(v.pos) - by).into();
            }
            if let Some(storm) = &mut self.storm {
                storm.travel(by);
            }
            self.fx.air(level, self.ground.levels[level].origin);
        }
        for thing in &self.scenery {
            let flies = thing.flies.filter(|_| self.smashed.is_some());
            if thing.moves.is_empty() && flies.is_none() {
                if new {
                    scene::mesh_move(thing.id, &thing.points);
                }
                continue;
            }
            let mut points = thing.points.clone();
            let (low, high) = points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), v| {
                let p = Vec3::from(v.pos);
                (a.min(p), b.max(p))
            });
            let middle = (low + high) * 0.5;
            for does in &thing.moves {
                let turn = match *does {
                    Moving::Scrolls(u, v) => {
                        let by = (Vec2::new(u, v) * self.tick as f32).fract();
                        points.iter_mut().for_each(|p| p.uv = (Vec2::from(p.uv) + by).into());
                        continue;
                    }
                    Moving::Burns(rate) => {
                        // Not all in step: the disc leaves where they begin to chance.
                        let n = (self.tick as f32 * rate) as u32 + thing.id * 7;
                        let cell = Vec2::new((n % 4) as f32, (n / 4 % 4) as f32);
                        for p in &mut points {
                            p.uv = ((cell + Vec2::from(p.uv).clamp(Vec2::splat(0.01), Vec2::splat(0.99))) / 4.).into();
                        }
                        continue;
                    }
                    Moving::Pulses(dark, lit, step) => {
                        let share = pulse(self.tick, dark, lit, step);
                        points.iter_mut().for_each(|p| p.color[3] *= share);
                        continue;
                    }
                    Moving::Drives(u) => {
                        let by = (extras::trays(self.tick).0 * 200. * u).fract();
                        points.iter_mut().for_each(|p| p.uv[0] += by);
                        continue;
                    }
                    Moving::Pours => {
                        if !extras::trays(self.tick).1 {
                            points.iter_mut().for_each(|p| p.pos = middle.into());
                        }
                        continue;
                    }
                    Moving::Waves => {
                        // shortcut: the program works out the cloth; this is made by eye
                        let thin = if high.x - low.x < high.z - low.z { Vec3::X } else { Vec3::Z };
                        for p in &mut points {
                            let at = Vec3::from(p.pos);
                            let along = at.dot(Vec3::ONE - thin - Vec3::Y);
                            let wave = (self.tick as f32 * 0.045 + along * 0.8 - at.y * 0.9).sin();
                            p.pos = (at + thin * wave * 0.05 * (high.y - at.y).min(2.)).into();
                        }
                        continue;
                    }
                    Moving::Turns(x, y, z) => {
                        let by = Vec3::new(x, y, z) * self.tick as f32;
                        Quat::from_euler(glam::EulerRot::XYZ, by.x, by.y, by.z)
                    }
                    Moving::Grinds(way) => Quat::from_rotation_y(self.wheels * way),
                    Moving::Faces => {
                        // The picture lies in the plane it was made in: from across that to the camera.
                        let size = high - low;
                        let across = if size.x > size.z { Vec3::Z } else { Vec3::X };
                        let to = (eye - middle).with_y(0.).normalize_or(across);
                        Quat::from_rotation_y(to.x.atan2(to.z) - across.x.atan2(across.z))
                    }
                };
                for p in &mut points {
                    p.pos = (middle + turn * (Vec3::from(p.pos) - middle)).into();
                }
            }
            let origin = self.ground.levels[self.level].origin;
            let flight = flies.and_then(|n| extras::flight(n, middle + origin, self.smashed.as_ref()));
            if let Some((at, turn)) = flight {
                for p in &mut points {
                    p.pos = (at - origin + turn * (Vec3::from(p.pos) - middle)).into();
                }
            }
            scene::mesh_move(thing.id, &points);
        }
    }

    /// The beetles go on.
    fn crawl(&mut self, game: &Spar, steps: u32, origin: Vec3) {
        let Some((swarm, mesh, corners)) = &mut self.swarm else { return };
        if swarm.level() != self.level || game.round.ticks == 0 && swarm.hurt() {
            *swarm = Swarm::new(self.level);
        }
        let smashed = self.smashed.is_some();
        if swarm.smashed && !smashed && self.level == 0 {
            *swarm = Swarm::new(0);
        }
        let giants: Vec<_> = (self.animated.iter().enumerate())
            .take(game.round.players.len())
            .map(|(i, a)| {
                let joint = |n| a.frame(n).w_axis.truncate() + origin;
                let at = Actor::of(game, i).place().w_axis.truncate() + origin;
                Giant { at, feet: [10, 11].map(joint), body: [3, 9].map(joint) }
            })
            .collect();
        for _ in 0..steps {
            for (at, heard) in swarm.step(&giants, smashed, self.ground.levels[self.level].origin) {
                self.fx.splat(at - origin);
                if heard {
                    crate::sound::squashed().play();
                }
            }
        }
        let each = (corners.len() / swarm::ALL).max(1);
        let mut points = corners.clone();
        for (i, p) in points.iter_mut().enumerate() {
            p.pos = (swarm.put(i / each, p.pos.into()) - origin).into();
        }
        scene::mesh_move(*mesh, &points);
    }

    pub fn configure(&self, game: &mut Spar) {
        if game.round.ticks == 0 {
            game.round.settle(self.ground.clone());
        }
        for (i, actor) in self.animated.iter().enumerate() {
            game.round.books[i] = Arc::new(actor.moves.book.clone());
            game.fatal[i] = actor.moves.finish;
            game.round.players[i].style_count = if actor.weapons.is_empty() { 2 } else { 3 };
            if game.round.players[i].style != arms::ARMED {
                game.round.players[i].style %= game.round.players[i].style_count;
            }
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
                    let actor = Actor::of(game, i);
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
        self.storm.as_ref().is_some_and(Storm::lit)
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

    /// The rope of a spear.
    fn spear(&self, game: &Spar, i: usize, eye: Vec3) -> Option<(Vec3, Vec3)> {
        let chest = self.animated[game.round.players.get(i)?.foe].at(9);
        actor::spear(&game.round, i, self.animated[i].at(24), chest, (eye, self.center))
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
                let place = Actor::of(game, i);
                let bones = fighter.moves.bones(&fighter.model, &fighter.clips, place.player);
                Some((fighter.body.as_ref()?.pose(&bones, place.place())[0], place.place()))
            };
            self.center = center;
            let big = if game.skill == 4 && game.mode == crate::spar::Mode::Arcade { 0.68 } else { 0. };
            self.distance = distance + big + intro * 0.84;
            self.angle = yaw + 0.26 * intro;
            self.pitch = pitch + 0.09 * intro;
            if let Some(fall) = &game.round.plunge {
                let (sin, cos) = self.angle.sin_cos();
                let (up, flat) = self.pitch.sin_cos();
                let from = self.center + Vec3::new(sin * flat, up, cos * flat) * self.distance;
                let (eye, center) = fall.view(&players[fall.who], (from, self.center));
                let way = eye - center;
                (self.center, self.distance) = (center, way.length().max(0.1));
                self.angle = way.x.atan2(way.z);
                self.pitch = (way.y / self.distance).asin();
            }
            // The shots of the victory, each from where the last has brought the camera.
            if let Some(i) = game.round.winner()
                && let Some(book) = game.round.books.get(i)
                && let Some(tick) = book.since(&players[i])
                && let Some((hips, place)) = hips(i)
            {
                let (sin, cos) = self.angle.sin_cos();
                let (up, flat) = self.pitch.sin_cos();
                let from = self.center + Vec3::new(sin * flat, up, cos * flat) * self.distance;
                let (eye, center) = book.victory.camera(tick, place, hips, (from, self.center));
                self.center = center;
                let way = eye - self.center;
                self.distance = way.length();
                self.angle = way.x.atan2(way.z);
                self.pitch = (way.y / self.distance.max(0.01)).asin();
            }
            // A finishing move has its own camera on the disc.
            if let Some(i) = players.iter().position(|p| p.motion == Motion::Fatal)
                && let Some(shot) = &self.animated[i].moves.shot
            {
                let place = Actor::of(game, i).place();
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
            let actor = spar.filter(|game| i < game.round.players.len()).map(|game| Actor::of(game, i));
            a.pose(self.tick, actor, self.center);
        }
        let steps = std::mem::take(&mut self.steps).min(8);
        let (sin, cos) = self.angle.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        let distance = self.distance / self.zoom / aspect.clamp(0.3, 1.);
        let eye = self.center + Vec3::new(sin * flat, up, cos * flat) * distance;
        if let Some(game) = spar {
            self.fx.dry = self.arena == "yinyang" && !extras::night(self.tick);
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
                self.fx.step(Some(&game.round), &cues, &joints, eye, ahead);
            }
        }
        let night = extras::night(self.tick);
        if let Some(game) = spar {
            self.scenery(game.round.level, eye);
            let falls = |t: u32| extras::night(t) && !extras::night(t.saturating_sub(1));
            if self.arena == "yinyang" && (0..steps).any(|n| falls(self.tick.saturating_sub(n))) {
                crate::sound::nightfall().play();
            }
            let origin = self.ground.levels[self.level].origin;
            let fighters: Vec<_> =
                (0..game.round.players.len()).map(|i| Actor::of(game, i).place().w_axis.truncate()).collect();
            let crush = game.round.plunge.as_ref().and_then(|f| f.crush());
            let stamp = crush.map_or_else(|| extras::stamp(self.tick), |c| c + extras::STAMP as f32);
            if self.arena == "hellsfoundry"
                && self.level == 1
                && (0..steps).any(|n| stamp as i32 == (extras::STAMP + n) as i32)
            {
                crate::sound::stamp().play();
                self.fx.stamp(origin);
            }
            let grinds = game.round.plunge.as_ref().and_then(|f| f.grinds());
            self.wheels = (self.wheels + grinds.unwrap_or(0.05) * steps as f32) % std::f32::consts::TAU;
            let shattered = game.round.ground.levels[self.level].shattered();
            if shattered && self.smashed.is_none() {
                let falls = |p: &&crate::spar::Player| matches!(p.motion, Motion::Fall | Motion::Launch);
                let who = game.round.players.iter().filter(falls).map(|p| origin + world(p.pos, 0.));
                let gap = |p: &Vec3| p.distance_squared(extras::smash(&self.arena, *p, 0).at);
                let who = who.min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or_default();
                self.smashed = Some(extras::smash(&self.arena, who, self.tick));
                self.fx.glass(origin);
                crate::sound::smashed(&self.arena).play();
            } else if let Some(b) = &mut self.smashed {
                b.since += steps as f32;
            }
            self.crawl(game, steps, origin);
            // It is whole again when the next round begins.
            self.smashed = self.smashed.take().filter(|_| shattered || self.level > 0 && game.round.ticks > 0);
            self.broken = match (&game.round.plunge, self.broken.take()) {
                (Some(f), None) if f.through(&game.round.players[f.who]) => {
                    let at = origin + crate::ring::world(game.round.players[f.who].pos, 0.);
                    Some(extras::Broken::floor(at, false))
                }
                (_, Some(b)) if !b.below && self.level > 0 => {
                    // They come down where a fight would begin there, not under the hole.
                    let at = game.round.plunge.as_ref().map(|f| game.round.players[f.who].pos);
                    let at = at.map_or(b.at, |p| origin + crate::ring::world(p, 0.));
                    Some(extras::Broken::floor(at, true))
                }
                (None, Some(_)) if self.level == 0 => None,
                (_, b) => b.map(|b| extras::Broken { since: b.since + steps as f32, ..b }),
            };
            for stands in &mut self.extras {
                for _ in 0..steps {
                    stands.swing(&fighters, origin);
                }
                let light = (self.level, self.lights.get(self.level));
                let glass = matches!(stands.extra.does, extras::Does::Shards(_) | extras::Does::Pebbles(_));
                let broken = if glass { &self.smashed } else { &self.broken };
                if stands.show(self.tick, stamp, broken.as_ref(), origin, light) {
                    for (id, points) in &stands.parts {
                        scene::mesh_move(*id, &stands.points[points.clone()]);
                    }
                }
            }
        }
        let mut scene = Scene::new(eye.into(), self.center.into(), lens);
        scene.clip = [distance * 0.003, (distance * 30.).max(1200.)];
        // Beyond the walls of an arena it is dark.
        scene.background = Some(if spar.is_some() { [0; 3] } else { [19, 24, 32] });
        scene.ambient = [0.64, 0.66, 0.71];
        scene.fill = [0.14, 0.13, 0.12];
        scene.lights[0] = Light { color: [0.68, 0.62, 0.51], toward: [0.48, 0.64, 0.6] };
        scene.lights[1] = Light { color: [0.37, 0.47, 0.58], toward: [-0.6, 0.48, -0.64] };
        if let Some(game) = spar {
            // The view's bottom ray must hit the arena floor beyond the
            // near plane, even at the furthest zoom and steepest pitch.
            let floor = eye.y / (up + flat * 0.4_f32.tan()).max(0.001);
            scene.clip[0] = (distance - 1.95).min(floor * 0.97).max(0.05);
            if self.arena == "yinyang" {
                scene.background = Some(if night { [15; 3] } else { [8, 116, 113] });
            }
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
            // They stand still in the arena, whatever the camera does.
            if let Some(told) = self.lights.get(self.level) {
                // (doubled as on the console, where half of a colour's range is all of its texture)
                scene.ambient = told.fighters.map(|c| c * 2.);
                scene.fill = [0.; 3];
                let none = Light { color: [0.; 3], toward: [0., 1., 0.] };
                scene.lights = std::array::from_fn(|i| {
                    told.directed.get(i).map_or(none, |l| Light {
                        color: [l[0], l[1], l[2]].map(|c| c * 2.),
                        toward: ground::toward(l[3], l[4]).into(),
                    })
                });
                if let Some(shadow) = &mut scene.shadow {
                    shadow.alpha = told.shadow[0];
                    shadow.toward = ground::toward(told.shadow[1], told.shadow[2]).into();
                }
            }
            // In a fall there is no floor under them, until they come to the next.
            if let Some(fall) = &game.round.plunge {
                let ground = fall.ground();
                scene.shadow = scene.shadow.filter(|_| ground.is_some());
                scene.shadow.iter_mut().for_each(|s| s.floor = ground.unwrap_or(0.));
                scene.clip[0] = scene.clip[0].min(0.3);
            }
        }
        scene.tick = self.tick;
        scene.meshes.clone_from(&self.meshes);
        let other = |of: Option<bool>| of.is_some_and(|n| n != night);
        let mut gone: Vec<_> = self
            .scenery
            .iter()
            .filter(|t| {
                let flies = t.flies.filter(|_| self.level == 0 && self.smashed.is_some());
                let there = flies
                    .map_or(t.levels[self.level], |n| extras::flight(n, Vec3::ZERO, self.smashed.as_ref()).is_some());
                !there || other(t.night) || t.glass && self.smashed.is_some()
            })
            .map(|t| t.id)
            .collect();
        for stands in self.extras.iter().filter(|s| other(s.extra.night)) {
            gone.extend(stands.parts.iter().map(|p| p.0));
        }
        let origin = self.ground.levels[self.level].origin;
        let first = origin - self.ground.levels[0].origin;
        let from = (eye + first).extend(1.);
        // From within a pillar only slivers of it would be seen.
        let within = |(_, low, high): &&(_, Vec3, Vec3)| stage::within(eye + first, *low, *high);
        gone.extend(self.slim.iter().filter(within).flat_map(|s| s.0.clone()));
        let to = self.center - eye;
        let between = |room: &[Vec3; 2]| stage::before(eye + first, to, *room);
        let behind = |planes: &[Vec4]| planes.iter().all(|p| p.dot(from) <= 0.);
        gone.extend(self.sides.iter().filter(|s| behind(&s.1) && between(&s.2)).map(|s| s.0));
        let look = walls::Look::new(&self.arena, self.level, eye + origin, self.center - eye);
        gone.extend(self.walls.iter().filter(|w| !look.shows(&self.arena, w.1)).map(|w| w.0));
        // Who hangs right before the camera would be cut open by it.
        let ahead = (self.center - eye).normalize_or(Vec3::NEG_Z);
        for stands in self.extras.iter().filter(|s| s.reach(origin, eye, ahead).is_some_and(|d| d < scene.clip[0])) {
            gone.extend(stands.parts.iter().map(|p| p.0));
        }
        let holder = spar.and_then(|game| game.round.armed());
        if holder.is_some() {
            gone.extend(&self.lying);
        }
        if let Some(mesh) = &mut self.arm {
            let hand = holder.zip(spar).filter(|(i, game)| Actor::of(game, *i).found()).and_then(|(i, _)| {
                let actor = self.animated.get(i)?;
                let grip = actor.found?;
                Some(actor.world.get(grip.joint)? * actor.model.inverse_bind[grip.joint].inverse() * grip.mount)
            });
            match hand {
                Some(place) => mesh.place(place),
                None => gone.extend(mesh.parts.iter().map(|p| p.id)),
            }
        }
        let gone: HashSet<u32> = gone.into_iter().collect();
        scene.meshes.retain(|id| !gone.contains(id));
        let spears: Vec<_> = (0..self.animated.len()).map(|i| spar.and_then(|game| self.spear(game, i, eye))).collect();
        for (i, line) in spears.iter().enumerate() {
            self.fx.rope(i, *line);
            if line.is_some() {
                scene.clip[0] = scene.clip[0].min(0.05);
            }
        }
        if let Some(storm) = &mut self.storm {
            let seen = storm.show(self.fx.storm, self.tick, eye, self.center, &mut |id, points| {
                scene::mesh_move(id, points);
            });
            if seen.strikes {
                crate::sound::thunder(self.tick).play();
            }
            if !seen.bolt {
                scene.meshes.retain(|m| storm.bolts.iter().chain(&storm.sparks).all(|b| b.0 != *m));
            }
        }
        self.fx.draw(eye, self.center, &mut scene.meshes);
        let held: Vec<_> = (0..self.animated.len()).map(|i| self.held(spar, i)).collect();
        for (i, actor) in self.animated.iter_mut().enumerate() {
            if actor.gone
                || spar.and_then(|game| game.round.players.get(i)).is_some_and(|p| p.hidden())
                // (who lies far below, once nobody looks there)
                || spar.is_some_and(|game| {
                    game.round.plunge.is_none() && game.round.players.get(i).is_some_and(|p| p.drop < -0.5)
                })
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
                match actor::projectile(spears[i], spar.and_then(|game| game.round.shots[i])) {
                    Some(place) => mesh.place(place),
                    None => hide(mesh),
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
                if let Some((joint, held)) = tick.and_then(|t| actor::drink(&actor.moves.book, t, actor.canteen)) {
                    let hand = actor.numbers.iter().position(|n| *n == Some(joint)).unwrap_or(0);
                    let hand = actor.world[hand] * actor.model.inverse_bind[hand].inverse();
                    mesh.place(hand * held);
                } else {
                    hide(mesh)
                }
            }
            if let Some(mesh) = &mut actor.freeze {
                match spar.and_then(|game| actor::ice(&game.round, i)) {
                    Some(place) => mesh.place(place),
                    None => hide(mesh),
                }
            }
        }
        scene::show(Some(scene));
    }
}

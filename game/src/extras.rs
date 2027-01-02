//! What an arena's script puts up beside its scenery, as models of their own: trees that bend, flags in the wind, guards
//! who walk their rounds and the hanged.
use glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec3Swizzles};
use kumite_assets::console::formats::gltf_model::{self, Channel, Clip, ModelData, Track};
use kumite_sdk::scene::Vertex;
use std::f32::consts::PI;

use crate::ground::{self, Lights};

/// What one of them does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// The clip with this in its name, at this speed.
    Plays(&'static str, f32),
    /// Its cloth is in the wind.
    Waves,
    /// He goes to and fro between -10 and 10, along x or along z.
    Patrols,
    /// He hangs on a rope of this length from his place.
    Hangs(f32),
    /// The rope itself.
    Ropes(f32),
    /// In the foundry: a tray of metal of its row, the way the row goes, and how far that row is from the other.
    Carries(usize, f32, f32),
    /// A slab on its way to the stamp, or from it.
    Rides(usize, bool),
    /// The stamp.
    Stamps,
    /// The hole in a floor that broke, seen from above or, a level deeper, in the ceiling.
    Holes(bool),
    /// A board out of that hole.
    Splinters(u32),
    /// A piece of the beetles' glass case.
    Shards(usize),
    /// A pebble out of the Red Dragon's gem.
    Pebbles(usize),
}

/// The glass case in the Beetle Lair.
pub const CASE: Vec3 = Vec3::new(-1., 0., 1.85);
/// The objects that are its glass, and the gem of the Red Dragon.
pub fn glass(arena: &str, object: u32) -> bool {
    arena == "beetlelair" && matches!(object, 9..=11) || arena == "reddragon" && object == 15
}

/// What of the gem flies apart: the object, how high it begins, how far out, how fast it goes up and out, how far off
/// the way of whoever broke it, and what pulls it down.
const GEM: [(u32, [f32; 6]); 12] = [
    (150, [2.55, 1.08, 0.02, 0.32, 0.314, 0.008]),
    (151, [2.25, 1.26, 0., 0.32, -0.286, 0.008]),
    (152, [1.25, 0.6, 0., 0.11, 0.524, 0.006]),
    (149, [1.45, 0.6, 0., 0.1, -0.698, 0.006]),
    (154, [3.65, 1.2, 0.02, 0.08, 0.314, 0.006]),
    (157, [3.25, 1.2, 0.02, 0.13, -0.314, 0.006]),
    (146, [0.45, 0.06, 0., 0.06, 0.314, 0.005]),
    (148, [0.25, 0.06, 0., 0.03, -0.314, 0.006]),
    (160, [1.15, 1., 0., 0.03, 0., 0.006]),
    (153, [0.65, 0.6, 0.02, 0.25, 0., 0.006]),
    (156, [0., 1., 0., 0.13, 0., 0.003]),
    (155, [0., 1.2, 0., 0.18, 0., 0.003]),
];
const SWORD: u32 = 16;
const AURA: u32 = 14;
/// How fast the gem turned.
const TURNS: f32 = 0.02;
const PEBBLES: usize = 36;

/// A piece of the gem: its place a while after it broke, and when it comes down.
fn chunk(n: usize, way: f32, t: f32) -> (Vec3, f32) {
    let [high, from, up, out, off, pull] = GEM[n].1;
    let lands = (up + (up * up + 2. * pull * high).sqrt()) / pull;
    let t = t.min(lands);
    let side = Quat::from_rotation_y(way + off) * Vec3::X;
    (side * (from + out * t) + Vec3::Y * (high + up * t - pull * 0.5 * t * t).max(0.), lands)
}

/// Whether the gem's break moves an object.
pub fn flies(arena: &str, object: u32) -> bool {
    arena == "reddragon" && (matches!(object, SWORD | AURA) || GEM.iter().any(|g| g.0 == object))
}

/// Where such an object has its middle, and its turn on top of its own, or none if it isn't there.
// shortcut: how the pieces tumble is made by eye
pub fn flight(object: u32, middle: Vec3, broken: Option<&Broken>) -> Option<(Vec3, Quat)> {
    let Some(b) = broken.filter(|b| !b.below) else { return (object == SWORD).then_some((middle, Quat::IDENTITY)) };
    if matches!(object, SWORD | AURA) {
        // It rises, slower and slower, then sinks back into the hands.
        let went = |speed: f32, slows: f32, t: f32| speed * slows * (1. - slows.powf(t)) / (1. - slows);
        let high = went(0.2, 0.9, b.since.min(60.)) - went(0.2, 0.93, (b.since - 60.).clamp(0., 75.));
        return (object == SWORD || b.since > 60.).then_some((middle.with_y(middle.y + high), Quat::IDENTITY));
    }
    let n = GEM.iter().position(|g| g.0 == object)?;
    let (at, lands) = chunk(n, b.way, b.since);
    let spin = b.since * 0.07;
    (b.since < lands).then(|| (b.at + at, Quat::from_euler(EulerRot::YXZ, b.turn, spin, spin * 0.6)))
}

/// A pebble: it jumps up where a piece of the gem bursts.
fn pebble(n: usize, broken: &Broken) -> Option<Mat4> {
    let any = |k: usize| ((n * 7 + k) as f32 * 12.9898).sin().mul_add(43758.547, 0.).rem_euclid(1.);
    let (at, lands) = chunk(n % GEM.len(), broken.way, f32::INFINITY);
    let t = broken.since - lands;
    if !(0. ..80.).contains(&t) {
        return None;
    }
    let (up, side) = (0.05 + 0.04 * any(1), Quat::from_rotation_y(any(0) * PI * 2.) * Vec3::X);
    let flown = t.min(up / 0.002);
    let pos = broken.at + at.with_y(0.04) + side * (0.02 + 0.03 * any(2)) * flown;
    let pos = pos + Vec3::Y * (up * flown - 0.002 * flown * flown);
    let size = (0.3 + 0.7 * any(3)) * (1. - (t - 60.) / 20.).clamp(0., 1.);
    let turn = Quat::from_euler(EulerRot::YXZ, any(4) * 6., flown * 0.15, flown * 0.1);
    Some(Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, pos))
}

/// Something of glass that breaks now, by whoever comes from there.
pub fn smash(arena: &str, from: Vec3, tick: u32) -> Broken {
    let at = if arena == "beetlelair" { CASE } else { Vec3::ZERO };
    let way = (at - from).with_y(0.).normalize_or(Vec3::X);
    Broken { at, below: false, since: 0., way: (-way.z).atan2(way.x), turn: tick as f32 * TURNS }
}

/// Its pieces: how high each begins, how far out, how fast it goes up and out, and which way.
const SHARDS: [[f32; 5]; 6] = [
    [1.35, 0.05, 0.05, 0.035, PI / 3.],
    [1.05, 0.1, 0., 0.04, -PI / 3.],
    [1.15, 0.25, 0., 0.04, 0.],
    [1.45, 0.15, 0.05, 0.03, -PI / 6.],
    [1.45, 0.15, 0., 0.02, PI / 5.],
    [0.25, 0.25, 0., 0.08, 0.],
];
/// The ticks until they have faded.
const FADED: f32 = 128.;

/// Leaves these corners of a model, round their middle.
fn single(model: &mut ModelData, piece: std::ops::Range<usize>) {
    let (low, high) = model.vertices[piece.clone()]
        .iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), v| (a.min(v.pos.into()), b.max(v.pos.into())));
    for (i, v) in model.vertices.iter_mut().enumerate() {
        let pos = if piece.contains(&i) { Vec3::from(v.pos) - (low + high) * 0.5 } else { Vec3::ZERO };
        v.pos = pos.into();
    }
}

// shortcut: how they tumble is made by eye: the script leaves it to the program
fn shard(n: usize, broken: &Broken) -> Mat4 {
    let [high, from, up, out, way] = SHARDS[n];
    let t = broken.since;
    let side = Quat::from_rotation_y(way) * Vec3::X;
    let y = high + up * t - 0.001 * t * t;
    // It lies where it comes down.
    let lands = (up + (up * up + 0.004 * high).sqrt()) / 0.002;
    let t = t.min(lands);
    let turn =
        if y > 0.03 { Quat::from_euler(EulerRot::YXZ, way, t * 0.08, t * 0.05) } else { Quat::from_rotation_y(way) };
    let size = (1. - (broken.since - 70.) / (FADED - 70.)).clamp(0., 1.);
    Mat4::from_scale_rotation_translation(
        Vec3::splat(size),
        turn,
        broken.at + side * (from + out * t) + Vec3::Y * y.max(0.03),
    )
}

/// Where a floor broke, in metres from the arena's middle, whether that is seen from below now, and for how long.
#[derive(Clone, Copy, Debug)]
pub struct Broken {
    pub at: Vec3,
    pub below: bool,
    pub since: f32,
    /// The way of whoever broke it, and how far it had turned.
    pub way: f32,
    pub turn: f32,
}

impl Broken {
    pub fn floor(at: Vec3, below: bool) -> Self {
        Self { at, below, since: 0., way: 0., turn: 0. }
    }
}

/// The ceiling over the cellar of the slaughterhouse.
const CEILING: f32 = -3.05;
const BOARDS: u32 = 21;

/// Where a board is: they jump up where the floor breaks, and come down with whoever falls.
fn splinter(n: u32, broken: &Broken) -> Mat4 {
    // (always the same ones: numbers that look like chance)
    let any = |k: u32| ((n * 7 + k) as f32 * 12.9898).sin().mul_add(43758.547, 0.).rem_euclid(1.);
    let (t, side) = (broken.since, Quat::from_rotation_y(any(0) * PI * 2.) * Vec3::X);
    let up = if broken.below { -0.05 - 0.2 * any(1) } else { 0.1 + 0.05 * any(1) };
    let high = if broken.below { CEILING } else { 0. };
    let pull = 0.003 * t * t;
    let pos = broken.at.with_y(high) + side * (0.2 + (0.03 + 0.04 * any(2)) * t) + Vec3::Y * (up * t - pull);
    let turn = Quat::from_euler(EulerRot::YXZ, any(3) * 6., any(4) * 6. + t * 0.09, t * (0.09 + 0.17 * any(5)));
    Mat4::from_scale_rotation_translation(Vec3::splat(0.1 + 0.65 * any(6)), turn, pos)
}

#[derive(Clone, Copy, Debug)]
pub struct Extra {
    pub arena: &'static str,
    pub model: &'static str,
    /// From the middle of the arena.
    pub at: Vec3,
    /// His pitch and his turn.
    pub turn: Vec2,
    pub does: Does,
    /// Only by night, or only by day.
    pub night: Option<bool>,
}

const fn extra(
    arena: &'static str,
    model: &'static str,
    at: [f32; 3],
    turn: [f32; 2],
    does: Does,
    night: Option<bool>,
) -> Extra {
    Extra { arena, model, at: Vec3::from_array(at), turn: Vec2::from_array(turn), does, night }
}

const DAY: Option<bool> = Some(false);
const NIGHT: Option<bool> = Some(true);
const NOOSE: Does = Does::Hangs(8.5);
const ROPE: Does = Does::Ropes(8.5);

/// From the scripts, with the numbers they have there.
pub const EXTRAS: &[Extra] = &[
    extra("yinyang", "YY_PALM_1", [-8.721, 0., -5.82], [6.183, 5.86], Does::Plays("TREE_SWAY_BIG", 0.45), DAY),
    extra("yinyang", "YY_PALM_1", [9.893, 0., 0.857], [0., 4.968], Does::Plays("TREE_SWAY_BIG", 0.3), DAY),
    extra("yinyang", "YY_PALM_2", [5.82, -0.027, -7.235], [0., 0.], Does::Plays("TREE_SWAY_SMALL", 0.35), DAY),
    extra("yinyang", "YY_PALM_2", [-5.275, -0.048, 5.869], [0.014, 0.737], Does::Plays("TREE_SWAY_SMALL", 0.4), DAY),
    extra("yinyang", "YY_SNAKE_1", [9.893, 0., 0.857], [6.196, 4.968], Does::Plays("SNAKE_SWAY_BIG", 0.6), NIGHT),
    extra("yinyang", "YY_SNAKE_1", [-8.721, 0., -5.82], [6.183, 5.86], Does::Plays("SNAKE_SWAY_BIG", 0.5), NIGHT),
    extra("yinyang", "YY_SNAKE_2", [5.82, -0.027, -7.235], [0., 0.], Does::Plays("SNAKE_SWAY_SMALL", 0.5), NIGHT),
    extra(
        "yinyang",
        "YY_SNAKE_2",
        [-5.275, -0.048, 5.869],
        [0.014, 0.737],
        Does::Plays("SNAKE_SWAY_SMALL", 0.6),
        NIGHT,
    ),
    extra("fallingcliff", "FLAG_A", [8.758, -0.016, 5.258], [0., -0.38], Does::Waves, None),
    extra("fallingcliff", "FLAG_A", [-9.58, -0.016, -2.558], [0., -0.251], Does::Waves, None),
    extra("fallingcliff", "FLAG_B", [2.28, -0.016, 9.96], [0., 1.4], Does::Waves, None),
    extra("fallingcliff", "FLAG_B", [-8.456, -0.016, 5.65], [0., 0.36], Does::Waves, None),
    extra("fallingcliff", "FLAG_C", [7.319, -0.016, -6.927], [0., -0.905], Does::Waves, None),
    extra("fallingcliff", "FLAG_C", [-3.263, -0.016, -7.806], [0., -0.066], Does::Waves, None),
    extra("courtyard", "CY_MGUARD", [11.25, 0.75, -11.25], [0., 0.], Does::Patrols, None),
    extra("courtyard", "CY_MGUARD", [-11.25, 0.75, 8.], [0., PI], Does::Patrols, None),
    extra("courtyard", "CY_MGUARD", [-11.25, 0.75, -12.5], [0., PI / 2.], Does::Patrols, None),
    extra("courtyard", "CY_MGUARD", [4., 0.75, 12.5], [0., -PI / 2.], Does::Patrols, None),
    extra("netherbelly", "NB_SLAVE_WITH", [0., 10., 0.], [0., -1.047], NOOSE, None),
    extra("netherbelly", "NB_SLAVE_WITH", [0., 10., -6.], [0., -PI], NOOSE, None),
    extra("netherbelly", "NB_SLAVE_WITH", [0., 10., 6.], [0., PI], NOOSE, None),
    extra("netherbelly", "ROPE", [0., 10., 0.], [0., 0.], ROPE, None),
    extra("netherbelly", "ROPE", [0., 10., -6.], [0., 0.], ROPE, None),
    extra("netherbelly", "ROPE", [0., 10., 6.], [0., 0.], ROPE, None),
];

/// Those of an arena.
pub fn of(arena: &str) -> Vec<Extra> {
    let mut all: Vec<_> = EXTRAS.iter().filter(|e| e.arena == arena).copied().collect();
    if arena == "beetlelair" {
        let add = |n| extra("beetlelair", "BUGGLASS", [0.; 3], [0., 0.], Does::Shards(n), None);
        all.extend((0..SHARDS.len()).map(add));
    }
    if arena == "reddragon" {
        all.extend((0..PEBBLES).map(|n| extra("reddragon", "GEMPEBBLE", [0.; 3], [0., 0.], Does::Pebbles(n), None)));
    }
    if arena == "slaughterhouse" {
        let mut add = |model, does| all.push(extra("slaughterhouse", model, [0.; 3], [0., 0.], does, None));
        add("SH_WOODHOLE", Does::Holes(false));
        add("SH_WOODHOLE2", Does::Holes(true));
        for n in 0..BOARDS {
            add(if n % 3 == 0 { "SH_BOARD01" } else { "SH_BOARD02" }, Does::Splinters(n));
        }
    }
    if arena == "hellsfoundry" {
        let mut add = |model, turn, does| all.push(extra("hellsfoundry", model, [0.; 3], [0., turn], does, None));
        for n in 0..5 {
            add("HF_TRAYFRAME", 0., Does::Carries(n, -1., 0.));
            add("HF_TRAYFRAME", 0., Does::Carries(n, 1., 18.5));
        }
        for turn in [0., PI] {
            add("HF_SMASHER", turn, Does::Stamps);
            for n in 0..2 {
                add("HF_SLAB", turn, Does::Rides(n, false));
                add("HF_STAMPED", turn, Does::Rides(n, true));
            }
        }
    }
    all
}

/// The ticks of the foundry's trays: how long they stand to be filled, and how long they go on to the next place.
const FILLED: u32 = 350;
const GOES: u32 = 200;
/// How far apart they are.
const TRAYS: f32 = 9.202;

/// How many places the trays have gone on, and whether metal pours now.
pub fn trays(tick: u32) -> (f32, bool) {
    let (n, t) = (tick / (FILLED + GOES), tick % (FILLED + GOES));
    (n as f32 + t.saturating_sub(FILLED) as f32 / GOES as f32, (30..210).contains(&t))
}

/// The ticks between two stamps, and of one, from when it begins to fall.
const STAMPED: u32 = 600;
pub const STAMP: u32 = 15;
/// It rises again, and the slabs go on, until they are in their place.
const RISES: f32 = 135.;
const LEAVES: f32 = 150.;
const THERE: f32 = 270.;
const HIGH: f32 = 21.;

/// The tick of a stamp, or before it, below zero.
pub fn stamp(tick: u32) -> f32 {
    (tick % STAMPED) as f32 - 330.
}

/// How high the stamp is, and how many places the slabs have still to go.
fn stamping(t: f32) -> (f32, f32) {
    let fall = STAMP as f32;
    let high = if t < fall { 1. - t.max(0.) / fall } else { ((t - RISES) / 112.).clamp(0., 1.) };
    let left = if t < fall { 0. } else { 1. - ((t - LEAVES) / (THERE - LEAVES)).clamp(0., 1.) };
    (high * HIGH, left)
}

/// How fast a guard walks and turns, in a tick.
const PACE: f32 = 0.017;
const SPIN: f32 = 0.04;
const BEAT: f32 = 10.;
/// The guards are larger than life.
const LARGE: f32 = 1.25;

/// How long it is day, or night, at the least and at the most.
const PHASE: [u32; 2] = [300, 600];

/// Whether it is night on the island: the script leaves to chance when it falls. The same for all who play.
pub fn night(tick: u32) -> bool {
    let (mut from, mut n) = (60, 1_u32);
    loop {
        let any = n.wrapping_mul(2_654_435_761) >> 16;
        from += (any % PHASE[1]).max(PHASE[0]);
        if tick < from {
            return n.is_multiple_of(2);
        }
        n += 1;
    }
}

/// Where a guard is at a tick, and which way he goes.
fn patrol(e: &Extra, tick: u32) -> (Vec3, f32) {
    let way = Quat::from_rotation_y(e.turn.y) * Vec3::Z;
    let (walk, spin) = (2. * BEAT / PACE, PI / SPIN);
    // How far along his first way he has come, from its beginning.
    let begun = (e.at.dot(way) + BEAT) / PACE;
    let t = (begun + tick as f32).rem_euclid(2. * (walk + spin));
    let (back, t) = (t >= walk + spin, t % (walk + spin));
    let (gone, turned) = (t.min(walk) * PACE, (t - walk).max(0.) * SPIN);
    let along = if back { BEAT - gone } else { gone - BEAT };
    (e.at - way * e.at.dot(way) + way * along, e.turn.y + turned + if back { PI } else { 0. })
}

/// The wind in a flag: every piece of its cloth turns a little later than the one above it.
// shortcut: the program works out the cloth; this is made by eye
fn wind(model: &ModelData) -> Clip {
    const STEPS: usize = 16;
    let cloth = |n: &usize| model.nodes[*n].name.starts_with("bone_20");
    let channels = model.joints.iter().filter(|n| cloth(n)).enumerate().map(|(i, &node)| {
        let turns = (0..=STEPS).map(|k| {
            let at = k as f32 / STEPS as f32 * 2. * PI - i as f32 * 0.9;
            let by = Quat::from_euler(EulerRot::XYZ, at.sin() * 0.07, (at * 2.).sin() * 0.05, at.cos() * 0.09);
            model.nodes[node].r * by
        });
        let times = (0..=STEPS).map(|k| k as f32 / STEPS as f32 * 2.4);
        Channel { node, times: times.collect(), track: Track::R(turns.collect()) }
    });
    Clip { duration: 2.4, channels: channels.collect() }
}

/// One that is in the ring.
pub struct Stands {
    pub extra: Extra,
    pub model: ModelData,
    pub points: Vec<Vertex>,
    /// Its meshes, each with its corners.
    pub parts: Vec<(u32, std::ops::Range<usize>)>,
    clip: Option<Clip>,
    /// How far the lower end of what hangs is off its place, and how fast that goes.
    off: Vec2,
    speed: Vec2,
    /// Where it was put last, and in the light of which level, if it has no bones.
    put: Option<(Mat4, usize)>,
}

impl Stands {
    pub fn new(
        extra: Extra,
        mut model: ModelData,
        points: Vec<Vertex>,
        parts: Vec<(u32, std::ops::Range<usize>)>,
    ) -> Self {
        if let Does::Shards(n) = extra.does {
            // The model is all of the pieces: one of them, round its own middle. The script takes the last first.
            let piece = parts.get(SHARDS.len() - 1 - n).map_or(0..0, |p| p.1.clone());
            single(&mut model, piece);
        }
        let name = match extra.does {
            Does::Plays(name, _) => name,
            Does::Patrols => "GUARDWALK",
            Does::Hangs(_) => "HANGMAN",
            _ => "-",
        };
        let clip = model.clips.iter().find(|c| c.0.contains(name)).map(|c| c.1.clone());
        let clip = if extra.does == Does::Waves { Some(wind(&model)) } else { clip };
        Self { extra, model, points, parts, clip, off: Vec2::ZERO, speed: Vec2::ZERO, put: None }
    }

    /// A tick of what hangs: those who fight push it out of their way.
    // shortcut: the script's push (0.008) and pull (0.0035) in a pendulum of our own
    pub fn swing(&mut self, fighters: &[Vec3], origin: Vec3) {
        if !matches!(self.extra.does, Does::Hangs(_) | Does::Ropes(_)) {
            return;
        }
        let at = (self.extra.at - origin).xz();
        for who in fighters {
            let from = at + self.off - who.xz();
            if who.y.abs() < 2. && from.length() < 0.5 {
                self.speed += from.normalize_or(Vec2::X) * 0.008;
            }
        }
        self.speed = (self.speed - self.off * 0.0035) * 0.992;
        self.off = (self.off + self.speed).clamp_length_max(2.);
    }

    /// How far before the camera the nearest of it is, of what is not to be cut open.
    pub fn reach(&self, origin: Vec3, eye: Vec3, ahead: Vec3) -> Option<f32> {
        if matches!(self.extra.does, Does::Carries(..) | Does::Stamps) {
            return self.points.iter().map(|p| (Vec3::from(p.pos) - eye).dot(ahead)).min_by(f32::total_cmp);
        }
        let (Does::Hangs(long) | Does::Ropes(long)) = self.extra.does else { return None };
        let low = self.extra.at - origin + Vec3::new(self.off.x, -long - 0.6, self.off.y);
        Some((low - eye).dot(ahead) - 0.45)
    }

    /// Puts its corners where they are at this tick, in the light of the level.
    /// `stamp` is the tick of the foundry's stamp. False if all of it is where it was.
    pub fn show(
        &mut self,
        tick: u32,
        stamp: f32,
        broken: Option<&Broken>,
        origin: Vec3,
        (level, light): (usize, Option<&Lights>),
    ) -> bool {
        let Extra { at, turn, does, .. } = self.extra;
        let speed = if let Does::Plays(_, speed) = does { speed } else { 1. };
        let long = self.clip.as_ref().map_or(1., |c| c.duration.max(0.01));
        let time = (tick as f32 / 60. * speed) % long;
        let bones = gltf_model::pose(&self.model, self.clip.as_ref(), time, false);
        let upright =
            |at: Vec3, turn: Vec2| Mat4::from_translation(at) * Mat4::from_euler(EulerRot::YXZ, turn.y, turn.x, 0.);
        let swung = |long: f32| {
            let way = Vec3::new(self.off.x, -long, self.off.y).normalize();
            Mat4::from_translation(at) * Mat4::from_quat(Quat::from_rotation_arc(Vec3::NEG_Y, way))
        };
        let place = match does {
            Does::Plays(..) | Does::Waves => upright(at, turn),
            Does::Patrols => {
                let (at, turn) = patrol(&self.extra, tick);
                upright(at, Vec2::new(0., turn)) * Mat4::from_scale(Vec3::splat(LARGE))
            }
            Does::Ropes(long) => {
                let low = self.model.vertices.iter().map(|v| v.pos[1]).fold(0., f32::min);
                swung(long) * Mat4::from_scale(Vec3::new(1., long / low.abs().max(0.1), 1.))
            }
            Does::Carries(n, way, off) => {
                let gone = trays(tick).0 * way;
                upright(Vec3::new(((n as f32 + gone).rem_euclid(5.) - 2.) * TRAYS, 0., off), turn)
            }
            // (what is not there is a point)
            Does::Holes(below) => match broken.filter(|b| b.below == below) {
                Some(b) if below => upright(b.at.with_y(CEILING), Vec2::new(PI, 0.)),
                Some(b) => upright(b.at.with_y(0.05), Vec2::ZERO),
                None => Mat4::from_scale(Vec3::ZERO),
            },
            Does::Splinters(n) => match broken.filter(|b| b.since < 100.) {
                Some(b) => splinter(n, b),
                None => Mat4::from_scale(Vec3::ZERO),
            },
            Does::Shards(n) => match broken.filter(|b| b.since < FADED) {
                Some(b) => shard(n, b),
                None => Mat4::from_scale(Vec3::ZERO),
            },
            Does::Pebbles(n) => broken.and_then(|b| pebble(n, b)).unwrap_or(Mat4::from_scale(Vec3::ZERO)),
            Does::Stamps => upright(Vec3::Y * stamping(stamp).0, turn),
            Does::Rides(n, stamped) => {
                let places = n as f32 + stamping(stamp).1 - if stamped { 2. } else { 0. };
                upright(Vec3::ZERO, turn) * Mat4::from_translation(Vec3::X * 15. * places)
            }
            Does::Hangs(long) => {
                // The rope ends at his neck.
                let neck = self.model.joints.iter().position(|&n| self.model.nodes[n].name == "bone_0008");
                let neck =
                    neck.map_or(Vec3::ZERO, |n| (bones[n] * self.model.inverse_bind[n].inverse()).w_axis.truncate());
                swung(long)
                    * Mat4::from_translation(Vec3::NEG_Y * long)
                    * upright(Vec3::ZERO, turn)
                    * Mat4::from_translation(-neck)
            }
        };
        let place = Mat4::from_translation(-origin) * place;
        // What has no bones only has to be worked out where it goes or turns, and its light only where it turns.
        let rigid = self.model.joints.is_empty();
        let last = self.put.replace((place, level)).filter(|_| rigid);
        if last == Some((place, level)) {
            return false;
        }
        if last.is_some_and(|(p, l)| l == level && Mat3::from_mat4(p) == Mat3::from_mat4(place)) {
            for (p, v) in self.points.iter_mut().zip(&self.model.vertices) {
                p.pos = place.transform_point3(v.pos.into()).into();
            }
            return true;
        }
        if rigid {
            for (p, v) in self.points.iter_mut().zip(&self.model.vertices) {
                (p.pos, p.normal) = (v.pos, Vec3::from(v.normal).extend(0.).into());
            }
        } else {
            crate::model::pose(&self.model, &bones, &mut self.points, |_, _| true);
        }
        for (p, v) in self.points.iter_mut().zip(&self.model.vertices) {
            p.pos = place.transform_point3(p.pos.into()).into();
            let up = place.transform_vector3(Vec3::from_slice(&p.normal)).normalize_or_zero();
            // (16: it takes the fog of a finishing move, as all of the stage)
            p.normal = up.extend(16.).into();
            let Some(light) = light else { continue };
            // What is painted on the machines has its light, as the scenery.
            if rigid && v.color[..3] != [1.; 3] {
                for ((c, v), a) in p.color.iter_mut().zip(v.color).zip(light.scenery) {
                    *c = (2. * (v.max(0.).powf(1. / 2.2) + a)).min(1.);
                }
                continue;
            }
            let mut all = Vec3::from(light.fighters);
            for l in &light.directed {
                all += Vec3::new(l[0], l[1], l[2]) * up.dot(ground::toward(l[3], l[4])).max(0.);
            }
            p.color[..3].copy_from_slice(&(all * 2.).min(Vec3::ONE).to_array());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_walks_to_and_fro() {
        for e in EXTRAS.iter().filter(|e| e.does == Does::Patrols) {
            let mut last = patrol(e, 0).0;
            assert!(last.distance(e.at) < 1.3, "{last}");
            for tick in 1..3000 {
                let (at, turn) = patrol(e, tick);
                assert!(at.distance(last) < PACE * 1.1);
                let went = at - last;
                if went.length() > PACE * 0.9 {
                    assert!((Quat::from_rotation_y(turn) * Vec3::Z).dot(went) > 0.);
                }
                assert!(at.with_y(0.).abs().max_element() < 12.6);
                last = at;
            }
        }
    }

    #[test]
    fn a_slab_is_stamped_and_goes_on() {
        // (the slab under the stamp is the first of those to come, then the last of those that go)
        assert_eq!((stamping(-1.), stamping(15.)), ((HIGH, 0.), (0., 1.)));
        assert_eq!((stamping(100.).0, stamping(THERE)), (0., (HIGH, 0.)));
        assert!((trays(FILLED + GOES).0 - 1.).abs() < 1e-3 && trays(100).1 && !trays(FILLED).1);
        assert_eq!(of("hellsfoundry").len(), 20);
    }

    #[test]
    fn the_glass_flies_off_and_comes_to_lie() {
        for (n, piece) in SHARDS.iter().enumerate() {
            let at = |since| shard(n, &Broken { since, ..Broken::floor(CASE, false) }).w_axis.truncate();
            assert!((at(0.).y - piece[0]).abs() < 1e-4 && at(0.).distance(CASE) < 1.6);
            assert_eq!((at(90.).y, at(90.)), (0.03, at(120.)));
        }
        assert!(glass("beetlelair", 10) && !glass("beetlelair", 12) && !glass("portal", 10));
    }

    #[test]
    fn the_gem_flies_apart_and_its_sword_sinks_back() {
        // Who comes from the left breaks it to the right.
        let broken = |since| Broken { since, ..smash("reddragon", Vec3::new(-2., 0., 0.), 0) };
        let middle = Vec3::Y * 2.16;
        for (object, piece) in GEM {
            assert!(flies("reddragon", object) && flight(object, middle, None).is_none());
            // (two of them begin on the floor, and burst at once)
            assert!(
                piece[0] == 0. || flight(object, middle, Some(&broken(1.))).is_some_and(|f| f.0.x > 0. && f.0.y < 3.8)
            );
            assert!(flight(object, middle, Some(&broken(90.))).is_none());
        }
        let sword = |since| flight(SWORD, middle, Some(&broken(since))).map_or(0., |f| f.0.y);
        assert!(sword(60.) > 3.8 && (1.2..1.5).contains(&sword(500.)));
        assert!(flight(AURA, middle, Some(&broken(30.))).is_none() && flight(AURA, middle, None).is_none());
        assert!((0..PEBBLES).all(|n| (0..200).any(|t| pebble(n, &broken(t as f32)).is_some())));
    }

    #[test]
    fn boards_jump_out_of_a_broken_floor_and_down_from_its_ceiling() {
        let at = Vec3::new(2., 0., 1.);
        for n in 0..BOARDS {
            let high = |below, since| splinter(n, &Broken { since, ..Broken::floor(at, below) }).w_axis.y;
            assert!(high(false, 10.) > 0.5 && high(false, 90.) < -5.);
            assert!(high(true, 0.) == CEILING && high(true, 10.) < CEILING);
        }
        assert_eq!(of("slaughterhouse").len(), 2 + BOARDS as usize);
    }

    #[test]
    fn night_follows_day() {
        assert!(!night(0) && !night(359));
        let changes: Vec<u32> = (1..6000).filter(|t| night(*t) != night(t - 1)).collect();
        assert!(changes.windows(2).all(|w| (300..=600).contains(&(w[1] - w[0]))), "{changes:?}");
        assert!(changes.len() > 9);
    }
}

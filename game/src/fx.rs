//! Particles as the disc defines them: rain and snow about the camera, sparks, fire, ice and blood where the scripts put
//! them. For the eye only: nothing of the match depends on them, so every computer of an online match has its own.
use crate::air;
use crate::spar::{Motion, Round};
use anyhow::Result;
use glam::{Mat4, Quat, Vec3, Vec4};
use image::RgbaImage;
use kumite_sdk::scene::{self, Vertex};
use serde::Deserialize;
use std::collections::HashMap;
use std::f32::consts::TAU;

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Effect {
    file: String,
    /// New ones a tick, for so many ticks (0: until it is stopped), and how many at once.
    rate: f32,
    time: f32,
    most: f32,
    life: f32,
    add: bool,
    /// Falls everywhere around the camera.
    around: bool,
    offset: Vec3,
    #[serde(rename = "box")]
    room: Vec3,
    /// Where the middle of that box is.
    middle: Vec3,
    speed: Vec3,
    spread: Vec3,
    /// Around an axis, where they start and how they fly: the axis, the distances from it, those along it.
    disc: [f32; 7],
    ring: [f32; 7],
    /// Away from the middle, slowest and fastest.
    burst: [f32; 2],
    /// Straight away from a point: the point, and how fast.
    away: [f32; 4],
    /// How fast it turns, and by how much that differs.
    spin: [f32; 2],
    fall: Vec3,
    pull: f32,
    size: [f32; 2],
    /// One of these sizes, if there are any.
    sizes: Vec<f32>,
    /// How many ticks old the whole is when it starts.
    head: f32,
    grow: f32,
    grows: f32,
    color: [f32; 4],
    /// The colors it goes through in its time instead, if there are any.
    colors: Vec<Vec4>,
    /// The alpha: from which tick to which, from how much to how much.
    fade: [f32; 4],
    /// The pictures of the texture: in a row, in all, and how many ticks each stays.
    cells: [u32; 2],
    stay: f32,
    /// How many times higher than wide.
    tall: f32,
}

impl Effect {
    /// Its color at this age, of 255 each.
    fn shade(&self, age: f32) -> [f32; 4] {
        let Some(last) = self.colors.len().checked_sub(1) else { return self.color };
        let at = if self.life > 0. { (age / self.life).clamp(0., 1.) * last as f32 } else { 0. };
        let i = (at as usize).min(last);
        self.colors[i].lerp(self.colors[(i + 1).min(last)], at - i as f32).into()
    }

    /// Whether it lies on the floor.
    fn flat(&self) -> bool {
        self.life == 0. && self.fall == Vec3::ZERO && !self.around
    }
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            file: String::new(),
            rate: 1.,
            time: 0.,
            most: 100.,
            life: 30.,
            add: false,
            around: false,
            offset: Vec3::ZERO,
            room: Vec3::ZERO,
            middle: Vec3::ZERO,
            speed: Vec3::ZERO,
            spread: Vec3::ZERO,
            disc: [0.; 7],
            ring: [0.; 7],
            burst: [0.; 2],
            away: [0.; 4],
            spin: [0.; 2],
            fall: Vec3::ZERO,
            pull: 0.,
            size: [1.; 2],
            sizes: vec![],
            head: 0.,
            grow: 0.,
            grows: 0.,
            color: [255.; 4],
            colors: vec![],
            fade: [0.; 4],
            cells: [1; 2],
            stay: 1.,
            tall: 1.,
        }
    }
}

/// A frame and four numbers of a turn.
type Turn = (f32, f32, f32, f32, f32);

/// The second fighter of a clip for two, as on the disc.
#[derive(Deserialize)]
pub struct Pair {
    pub turns: HashMap<u32, Vec<Turn>>,
    pub place: Vec<(f32, f32, f32, f32, u32, u32)>,
}

#[derive(Default, Deserialize)]
pub struct Files {
    pub effects: HashMap<String, HashMap<String, Effect>>,
    pub pairs: HashMap<String, Pair>,
    #[serde(default)]
    pub shots: HashMap<String, Shot>,
    /// The clips of falls from one level to the next, and to death.
    #[serde(default)]
    pub falls: HashMap<String, Pair>,
}

/// The camera of a finishing move, in the space of the winner's clips, by its frames.
#[derive(Clone, Deserialize)]
pub struct Shot {
    pub place: Vec<(f32, f32, f32, f32)>,
    pub turns: Vec<Turn>,
}

impl Shot {
    /// Where it is, and which way it looks.
    pub fn view(&self, frame: f32) -> (Vec3, Vec3) {
        let last = |n: usize, to: usize| n.saturating_sub(1).min(to.saturating_sub(1));
        let i = last(self.place.partition_point(|k| k.0 <= frame), self.place.len());
        let (a, b) = (self.place[i], self.place[(i + 1).min(self.place.len() - 1)]);
        let (from, to) = (Vec3::new(a.1, a.2, a.3), Vec3::new(b.1, b.2, b.3));
        // A cut is one long step.
        let u = if from.distance(to) > 60. { 0. } else { ((frame - a.0) / (b.0 - a.0).max(1.)).clamp(0., 1.) };
        let i = last(self.turns.partition_point(|k| k.0 <= frame), self.turns.len());
        let (c, d) = (self.turns[i], self.turns[(i + 1).min(self.turns.len() - 1)]);
        let [p, q] = [c, d].map(|k| Quat::from_xyzw(k.1, k.2, k.3, k.4).normalize());
        let v = if d.0 - c.0 < 2. { 0. } else { ((frame - c.0) / (d.0 - c.0)).clamp(0., 1.) };
        (from.lerp(to, u) / 512., p.slerp(q, v) * Vec3::NEG_Z)
    }
}

/// One thing that happens in a finishing move or a victory, as `fights.json` has it.
#[derive(Clone, Deserialize)]
pub struct Cue {
    pub part: usize,
    /// The frame of that clip, then the tick of the whole move.
    pub at: f32,
    pub what: String,
    pub name: String,
    pub other: bool,
    pub joint: u32,
}

/// All with one texture.
struct Sheet {
    mesh: u32,
    file: String,
    add: bool,
    points: Vec<Vertex>,
    shown: usize,
}

struct Speck {
    kind: usize,
    home: Vec3,
    pos: Vec3,
    speed: Vec3,
    age: f32,
    size: f32,
    turn: f32,
    spin: f32,
    /// The stream it is of.
    of: u32,
    /// Of the arena's own air.
    air: bool,
}

/// Where new ones come from: a joint of a fighter, or a place.
/// Where Bo' Rai Cho's wine comes from, after the joints, and the head that it goes to.
pub const MOUTH: u32 = 38;
const HEAD: u32 = 16;
/// His torch, along its own axis.
pub const TORCH: u32 = 39;

#[derive(Clone, Copy)]
pub enum At {
    Joint(usize, u32),
    Place(Vec3),
    /// Always there, in the air of an arena.
    Air(Vec3),
}

struct Source {
    kind: usize,
    at: At,
    /// How fast it throws them, and where to, as the joint is turned.
    way: Vec3,
    /// Its own number, and where its chance starts: every tick of a stream has the same drops, side by side.
    of: u32,
    age: f32,
    ends: f32,
}

/// Reads a file of the pak.
pub type Read<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>>;
/// Takes a picture, and whether its light is added to what is behind it. Gives the number it has from then on.
pub type Paint<'a> = &'a mut dyn FnMut(&RgbaImage, bool) -> Result<u32>;

#[derive(Default)]
pub struct Fx {
    kinds: Vec<(Effect, usize)>,
    /// By the fighter (or the stage) and the disc's name.
    names: HashMap<(usize, String), usize>,
    sheets: Vec<Sheet>,
    specks: Vec<Speck>,
    sources: Vec<Source>,
    seed: u32,
    /// How many drops of blood came to the floor.
    drops: u32,
    /// The frame of the finishing move, or of the victory after it, that was last seen.
    seen: u32,
    won: bool,
    /// The stage's triangles that one can stand on.
    pub floor: Vec<[Vec3; 3]>,
    /// Ticks to the next lightning over the stage, below zero while it lasts.
    pub storm: i32,
    /// The blood of whoever is crushed has been seen.
    crushed: bool,
    /// No rain now: it is for the dark hours here.
    pub dry: bool,
    /// Whose arena it is, whether the last fall has ended or gone through a floor, and when a laser burns next.
    arena: String,
    fell: (bool, bool),
}

/// Quads a texture has room for: the rain needs 800, the blood of a body cut in two more.
pub const ROOM: usize = 3000;
/// An effect the script stops itself goes on for so long.
// shortcut: the calls that stop one are not read, read them if one is seen to end too late
const LASTS: f32 = 100.;
/// How long lightning lasts.
const FLASH: i32 = 26;
const WEATHER: [&str; 4] = ["rain", "snow", "rain_splash_anim4x4_z", "snow_splash"];
/// The number of the stage among the fighters.
pub const STAGE: usize = usize::MAX;

/// The disc's kinds of blood, one for each bit of the number.
// shortcut: which effect a bit stands for, and how fast blood leaves a wound, is in the program, not in the scripts:
// both are measured in a recording of the game, change them here if they are ever known
const BLOOD: [&str; 5] = ["bdsp_4x4", "bltrsh", "bltrlg", "bdexfs", "bdexsw"];
/// Metres a tick of a stream out of a joint, and of a spray whose vector is one long; how many ticks that lasts.
const STREAM: f32 = 0.08;
const SPRAY: f32 = 0.05;
const SPRAYS: f32 = 25.;

impl Fx {
    /// Readies the effects of these owners.
    pub fn load(files: &Files, owners: &[(usize, &str)], read: Read, paint: Paint) -> Result<Self> {
        let mut fx = Self { seed: 0x9e37_79b9, ..Self::default() };
        for &(owner, id) in owners {
            if owner == STAGE {
                fx.arena = id.to_owned();
            }
            for (name, e) in files.effects.get(id).into_iter().flatten() {
                if owner == STAGE && !WEATHER.contains(&name.as_str()) && !air::uses(id, name) {
                    continue;
                }
                let mut e = e.clone();
                if name == "snow" {
                    // The disc gives it no size. A metre is right for a streak of rain, not for a flake.
                    e.size = [0.04, 0.08];
                }
                if name.starts_with("sz_freeze_ray") {
                    // The hand is turned that way on the disc: from it to the other's feet.
                    (e.speed, e.spread) = (Vec3::new(0., -0.1, 0.2), Vec3::splat(0.05));
                }
                if name == "bdgpdn" {
                    // It only drips out of what a winner holds up: many small drops in a recording of the game.
                    (e.rate, e.size, e.spread) = (e.rate * 3., e.size.map(|s| s * 0.6), e.spread * 2.5);
                }
                if name == "icecube" {
                    // The disc gives it no size either.
                    e.size = [0.05, 0.1];
                }
                if e.file.ends_with("/meatchunk") {
                    e.size = e.size.map(|s| s * 1.2);
                }
                fx.define(owner, name, e, read, paint)?;
            }
            // Four pictures of one bolt, from the sky to the floor.
            for i in (0..4).filter(|_| id == "raiden") {
                let bolt = Effect {
                    file: format!("raiden/rd_pf_lightning_00{i}"),
                    rate: 0.34,
                    time: 24.,
                    life: 3.,
                    add: true,
                    size: [1.8; 2],
                    tall: 4.,
                    offset: Vec3::new(0., 3.2, 0.),
                    room: Vec3::new(0.5, 0., 0.5),
                    ..Effect::default()
                };
                // The one he calls down to his own hand is thin.
                let call = Effect {
                    size: [0.45; 2],
                    tall: 12.,
                    offset: Vec3::Y * 2.5,
                    room: Vec3::ZERO,
                    // It stays until the other bursts.
                    time: 148.,
                    ..bolt.clone()
                };
                fx.define(owner, &format!("bolt{i}"), bolt, read, paint)?;
                fx.define(owner, &format!("call{i}"), call, read, paint)?;
            }
            // shortcut: the program makes these two, not the scripts. They are made after a recording of the game from
            // the like of them; change here if their numbers are ever known
            let own = files.effects.get(id);
            if let Some(like) = own.and_then(|e| e.get("bo_flame_throw")) {
                let e = Effect {
                    file: "boraicho/fartflame".to_owned(),
                    offset: Vec3::new(0., -0.05, 0.3),
                    speed: Vec3::Z * 0.16,
                    spread: Vec3::splat(0.03),
                    ..like.clone()
                };
                fx.define(owner, "bo_fart", e, read, paint)?;
            }
            if let Some(like) = own.and_then(|e| e.get("ele_bolt")) {
                let e = Effect {
                    rate: 1.5,
                    life: 12.,
                    offset: Vec3::Z * 0.3,
                    room: Vec3::new(0.35, 0.35, 0.3),
                    speed: Vec3::Z * 0.13,
                    ..like.clone()
                };
                fx.define(owner, "beam", e, read, paint)?;
            }
            let rope =
                Effect { file: format!("{id}/rope"), life: 1., most: 400., size: [0.08; 2], ..Effect::default() };
            fx.define(owner, "rope", rope, read, paint)?;
        }
        for name in WEATHER {
            fx.start(STAGE, name, At::Place(Vec3::ZERO), f32::INFINITY);
        }
        Ok(fx)
    }

    /// Fills the air of a level, whose own middle is at `origin`, as if it had always been there.
    pub fn air(&mut self, level: usize, origin: Vec3) {
        self.sources.retain(|s| !matches!(s.at, At::Air(_)));
        self.specks.retain(|s| !s.air);
        let mut head = 0f32;
        let arena = self.arena.clone();
        for (n, (name, at)) in air::of(&arena, level).enumerate() {
            let Some(&kind) = self.names.get(&(STAGE, name.to_owned())) else { continue };
            head = head.max(self.kinds[kind].0.head).max(self.kinds[kind].0.life);
            let (at, of) = (At::Air(at - origin), n as u32 + 1);
            self.sources.push(Source { kind, at, way: Vec3::ZERO, of, age: 0., ends: f32::INFINITY });
        }
        for _ in 0..head.min(600.) as u32 {
            self.step(None, &[], &|_, _| Mat4::IDENTITY, Vec3::ZERO, Vec3::Z);
        }
    }

    /// The stamp of the foundry has come down.
    pub fn stamp(&mut self, origin: Vec3) {
        let arena = self.arena.clone();
        for (name, at) in air::stamps(&arena) {
            self.start(STAGE, name, At::Place(at - origin), 1.);
        }
    }

    /// A beetle was trodden on.
    pub fn splat(&mut self, at: Vec3) {
        self.start(STAGE, air::SPLAT, At::Place(at), 1.);
    }

    /// The glass case of the beetles, or the gem, has broken.
    pub fn glass(&mut self, origin: Vec3) {
        let arena = self.arena.clone();
        for (name, at) in air::glass(&arena) {
            self.start(STAGE, name, At::Place(*at - origin), 1.);
        }
    }

    fn define(&mut self, owner: usize, name: &str, e: Effect, read: Read, paint: Paint) -> Result<()> {
        let sheet = if let Some(i) = self.sheets.iter().position(|s| s.file == e.file && s.add == e.add) {
            i
        } else {
            // A definition may name a texture its archive lacks.
            let Ok(bytes) = read(&format!("{}.png", e.file)) else { return Ok(()) };
            let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_rgba8();
            let mesh = paint(&image, e.add)?;
            let points = vec![Vertex { material: [1.; 4], ..Vertex::default() }; ROOM * 4];
            self.sheets.push(Sheet { mesh, file: e.file.clone(), add: e.add, points, shown: 0 });
            self.sheets.len() - 1
        };
        self.names.insert((owner, name.to_owned()), self.kinds.len());
        self.kinds.push((e, sheet));
        Ok(())
    }

    /// The effect of that name, or of the name without its number or last words: `dryice_leg_lt` is `dryice`.
    fn find(&self, owner: usize, name: &str) -> Option<usize> {
        let mut name = name.to_owned();
        loop {
            if let Some(i) = self.names.get(&(owner, name.clone())) {
                return Some(*i);
            }
            let bare = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            // One is called by the plural of its name.
            if let Some(one) = name.strip_suffix('s').and_then(|n| self.names.get(&(owner, n.to_owned()))) {
                return Some(*one);
            }
            name.truncate(if bare < name.len() { bare } else { name.rfind('_')? });
        }
    }

    pub fn start(&mut self, owner: usize, name: &str, at: At, lasts: f32) {
        let Some(kind) = self.find(owner, name) else { return };
        let time = self.kinds[kind].0.time;
        self.sources.push(Source {
            kind,
            at,
            way: Vec3::ZERO,
            of: 0,
            age: 0.,
            ends: if time > 0. { time } else { lasts },
        });
    }

    /// A stream of blood that goes somewhere.
    fn stream(&mut self, owner: usize, name: &str, at: At, way: Vec3, lasts: f32) {
        let Some(kind) = self.find(owner, name) else { return };
        self.random();
        self.sources.push(Source { kind, at, way, of: self.seed, age: 0., ends: lasts });
    }

    /// Streams all around, of a body that is torn apart.
    fn fan(&mut self, owner: usize, at: Vec3) {
        for n in 0..16 {
            let side = Quat::from_rotation_y(n as f32 * TAU / 16. + self.random()) * Vec3::Z;
            let way = side * (0.02 + 0.035 * self.random()) + Vec3::Y * (0.01 + 0.05 * self.random());
            self.stream(owner, "bltrsh", At::Place(at), way, 10.);
        }
    }

    /// Lays a rope between two places, in place of the last.
    pub fn rope(&mut self, owner: usize, line: Option<(Vec3, Vec3)>) {
        let Some(&kind) = self.names.get(&(owner, "rope".to_owned())) else { return };
        self.specks.retain(|s| s.kind != kind);
        let Some((from, to)) = line else { return };
        for i in 0..(from.distance(to) / 0.02) as usize {
            self.spawn(kind, from + (to - from).normalize_or_zero() * 0.02 * i as f32, Quat::IDENTITY, Vec3::ZERO, 0);
        }
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    /// How high the stage's floor is there.
    fn ground(&self, at: Vec3) -> f32 {
        let over = |[a, b, c]: &[Vec3; 3]| {
            let side = |p: Vec3, q: Vec3| (q.x - p.x) * (at.z - p.z) - (q.z - p.z) * (at.x - p.x);
            let (u, v, w) = (side(*b, *c), side(*c, *a), side(*a, *b));
            let all = u + v + w;
            let inside = all.abs() > 1e-6 && [u, v, w].iter().all(|s| s / all >= 0.);
            inside.then_some((a.y * u + b.y * v + c.y * w) / all)
        };
        self.floor.iter().filter_map(over).reduce(f32::max).unwrap_or_default()
    }

    fn within(&mut self, room: Vec3) -> Vec3 {
        Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * room
    }

    /// Somewhere around an axis.
    fn about(&mut self, [x, y, z, near, far, low, high]: [f32; 7], turn: f32) -> Vec3 {
        let axis = Vec3::new(x, y, z);
        let Some(side) = axis.cross(if y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).try_normalize() else {
            return Vec3::ZERO;
        };
        let out = side * turn.cos() + axis.cross(side) * turn.sin();
        out * (near + (far - near) * self.random()) + axis * (low + (high - low) * self.random())
    }

    fn spawn(&mut self, kind: usize, at: Vec3, front: Quat, way: Vec3, of: u32) {
        if self.specks.iter().filter(|s| s.kind == kind && s.of == of).count() >= self.kinds[kind].0.most as usize {
            return;
        }
        let e = self.kinds[kind].0.clone();
        let turn = self.random() * TAU;
        let inside = e.middle + self.within(e.room) + self.about(e.disc, turn);
        let mut speed = e.speed + self.within(e.spread) + self.about(e.ring, turn);
        if e.burst[1] > 0. {
            let any = self.within(Vec3::ONE).normalize_or(Vec3::Y);
            speed += any.with_y(any.y.abs()) * (e.burst[0] + (e.burst[1] - e.burst[0]) * self.random());
        }
        let [x, y, z, fast] = e.away;
        if fast != 0. {
            speed += (inside - Vec3::new(x, y, z)).normalize_or_zero() * fast;
        }
        let size = if e.sizes.is_empty() {
            e.size[0] + (e.size[1] - e.size[0]) * self.random()
        } else {
            e.sizes[(self.random() * e.sizes.len() as f32) as usize]
        };
        let flat = e.flat();
        let spins = e.spin != [0.; 2];
        let turn = if flat || spins || e.file.contains("meat") { self.random() * TAU } else { 0. };
        let spin = if spins { e.spin[0] + e.spin[1] * (self.random() * 2. - 1.) } else { 0. };
        let mut pos = at + front * (e.offset + inside);
        if e.file.ends_with("splash") {
            // They stand on the floor.
            pos.y += size * 0.5;
        }
        if flat {
            pos.y = self.ground(pos) + 0.012 + self.random() * 0.01;
        }
        self.specks.push(Speck {
            kind,
            home: at,
            pos,
            speed: front * speed + way,
            age: 0.,
            size,
            turn,
            spin,
            of,
            air: false,
        });
    }

    /// What happened in the match since the last tick.
    fn follow(&mut self, round: &Round, cues: &[&[Cue]], joints: &dyn Fn(usize, u32) -> Mat4) {
        let players = &round.players;
        let won = round.winner().and_then(|i| {
            let (p, book) = (&players[i], round.books.get(i)?);
            Some((i, book.since(p)? + 1, book))
        });
        if self.won != won.is_some() {
            (self.won, self.seen) = (won.is_some(), 0);
        }
        if let Some((i, to, book)) = won {
            let from = std::mem::replace(&mut self.seen, to);
            for cue in book.victory.cues.iter().filter(|c| (from..to).contains(&(c.at as u32))) {
                let at = At::Joint(i, cue.joint);
                match cue.what.as_str() {
                    "fx" => self.start(i, &cue.name, at, if cue.joint == MOUTH { 34. } else { 1e6 }),
                    "bolt" => (0..4).for_each(|n| self.start(i, &format!("bolt{n}"), at, 24.)),
                    "stop" => self.sources.retain(|s| !matches!(s.at, At::Joint(who, _) if who == i)),
                    _ => {}
                }
            }
        } else if let Some(i) = players.iter().position(|p| p.motion == Motion::Fatal) {
            let (from, to) = (self.seen, players[i].frame + 1);
            for cue in cues[i].iter().filter(|c| (from..to).contains(&(c.at as u32))) {
                let who = if cue.other { players[i].foe } else { i };
                // The chest for a joint the script works out, for the winner's own magic a hand.
                let joint = if cue.joint < 38 {
                    cue.joint
                } else if cue.joint == TORCH {
                    TORCH
                } else if cue.other {
                    9
                } else if cue.what == "fx" {
                    24
                } else {
                    25
                };
                let quenched = |c: &&Cue| c.what == "quench" && c.name == cue.name && c.at >= cue.at;
                match cue.what.as_str() {
                    "fx" => {
                        let burns = cue.name == "bo_flame_victim" || cue.name.starts_with("hover");
                        let lasts = if burns || cues[i].iter().any(|c| quenched(&c)) { 1e6 } else { LASTS };
                        let owner = if cue.name.contains("meat") || cue.name.starts_with("bl") { who } else { i };
                        self.start(owner, &cue.name, At::Joint(who, joint), lasts);
                    }
                    "quench" => {
                        let kind = self.find(i, &cue.name);
                        self.sources.retain(|s| {
                            let here = matches!(s.at, At::Joint(_, at) if at == joint || cue.joint == 255);
                            Some(s.kind) != kind || !here
                        });
                    }
                    "burst" => {
                        self.start(who, "meatchunk", At::Joint(who, 9), LASTS);
                        self.start(who, "bdexsw", At::Joint(who, 9), 1.);
                        self.fan(who, joints(who, 9).w_axis.truncate());
                    }
                    // The ice breaks into snow.
                    "thaw" => self.start(i, "snow", At::Joint(who, 0), 1.),
                    "drip" => self.start(players[i].foe, "bdgpdn", At::Joint(who, joint), 1e6),
                    "blood" => {
                        let bits: usize = cue.name.parse().unwrap_or_default();
                        for (bit, name) in BLOOD.iter().enumerate().filter(|(bit, _)| bits >> bit & 1 == 1) {
                            let at = At::Joint(who, joint);
                            match bit {
                                1 => self.stream(who, name, at, Vec3::Y * STREAM, 10.),
                                2 => self.stream(who, name, at, Vec3::Y * STREAM, 70.),
                                _ => self.start(who, name, at, 1.),
                            }
                        }
                    }
                    "spray" => {
                        let mut way = cue.name.split(' ').map(|n| n.parse().unwrap_or_default());
                        let to = Vec3::from_array([(); 3].map(|()| way.next().unwrap_or_default())) * SPRAY;
                        self.stream(who, "bltrsh", At::Joint(who, joint), to, way.next().unwrap_or(SPRAYS));
                    }
                    "fan" => {
                        self.fan(who, joints(who, joint).w_axis.truncate());
                    }
                    // A limb that flies off bleeds all the way.
                    "cut" if cue.name == "fling" => {
                        for way in [Vec3::new(0.4, 0.5, 0.6), Vec3::new(-0.5, 0.7, 0.3), Vec3::new(0.2, 0.6, -0.7)] {
                            self.stream(who, "bltrsh", At::Joint(who, joint), way * SPRAY * 1.4, 12.);
                        }
                    }
                    "bolt" => {
                        for n in 0..4 {
                            self.start(i, &format!("call{n}"), At::Joint(who, joint), 24.);
                        }
                    }
                    _ => {}
                }
            }
            self.seen = to;
        } else if !players.iter().any(|p| p.won) {
            self.seen = 0;
        }
        for (i, impact) in round.impacts.iter().enumerate() {
            if let Some(h) = impact.filter(|h| h.age == 0 && !h.blocked && h.kind.is_none()) {
                self.start(i, "bdexfs", At::Place(crate::ring::world(h.pos, h.y)), 1.);
            }
        }
        let crushed = round.plunge.as_ref().filter(|f| f.crush().is_some_and(|c| c >= 0.)).map(|f| f.who);
        if let Some(who) = crushed.filter(|_| !self.crushed) {
            let jaws = round.plunge.as_ref().filter(|f| f.grinds().is_some()).map(|f| f.jaws());
            let at = jaws.unwrap_or(crate::ring::world(players[who].pos, 0.7));
            self.start(who, "meatchunk", At::Place(at), LASTS);
            (0..3).for_each(|n| self.fan(who, at + Vec3::Y * 0.3 * n as f32));
        }
        self.crushed = crushed.is_some();
        self.fallen(round);
        for (i, shot) in round.shots.iter().enumerate() {
            let Some(shot) = shot else { continue };
            let trail =
                |(owner, name): &&(usize, String)| *owner == i && name.contains("trail") && name.contains("pro");
            if let Some((_, name)) = self.names.keys().filter(trail).min_by_key(|n| n.1.clone()) {
                let name = name.clone();
                self.start(i, &name, At::Place(crate::ring::world(shot.pos, 1.23)), 1.);
                // (the disc's time is for one that flies along: these stay where they are)
                if let Some(source) = self.sources.last_mut() {
                    source.ends = 1.;
                }
            }
        }
    }

    /// What breaks, burns or splashes where somebody falls.
    fn fallen(&mut self, round: &Round) {
        let Some(f) = &round.plunge else {
            self.fell = (false, false);
            return;
        };
        let arena = self.arena.clone();
        if f.bites() {
            self.start(STAGE, air::CHUNKS, At::Place(f.jaws()), 1.);
            (0..3).for_each(|n| self.fan(f.who, f.jaws() + Vec3::Y * 0.3 * n as f32));
        }
        let p = &round.players[f.who];
        let at = At::Place(crate::ring::world(p.pos, p.drop.max(0.)));
        if f.through(p) && !self.fell.1 {
            self.fell.1 = true;
            air::breaks(&arena).iter().for_each(|n| self.start(STAGE, n, at, 1.));
        }
        if f.landed() && !self.fell.0 {
            self.fell.0 = true;
            let at = At::Place(crate::ring::world(p.pos, p.drop + 0.1));
            air::lands(&arena).iter().for_each(|n| self.start(STAGE, n, at, 6.));
        }
        let burns = air::burns(&arena);
        if !burns.is_empty() && f.burns() {
            let joint = air::BURNT[(self.random() * air::BURNT.len() as f32) as usize];
            burns.iter().for_each(|n| self.start(STAGE, n, At::Joint(f.who, joint), 1.));
        }
    }

    /// One tick on. `joints` finds a joint of a fighter in the world. Without a round only the weather goes on.
    pub fn step(
        &mut self,
        round: Option<&Round>,
        cues: &[&[Cue]],
        joints: &dyn Fn(usize, u32) -> Mat4,
        eye: Vec3,
        ahead: Vec3,
    ) {
        if round.is_none_or(|r| r.ticks == 0) {
            self.specks.retain(|s| s.air || self.kinds[s.kind].0.around);
            self.sources.retain(|s| s.ends == f32::INFINITY);
        }
        self.storm -= 1;
        if self.storm < -FLASH {
            // Measured in a recording of the game: every 3.3 to 4.6 seconds.
            self.storm = 172 + (self.random() * 80.) as i32;
        }
        if let Some(round) = round {
            self.follow(round, cues, joints);
        }
        let place = |who, joint| joints(who, joint).w_axis.truncate();
        let mut sources = std::mem::take(&mut self.sources);
        for s in &mut sources {
            let air = matches!(s.at, At::Air(_));
            if self.dry && s.ends == f32::INFINITY && !air {
                continue;
            }
            let (rate, around, most) = {
                let e = &self.kinds[s.kind].0;
                (e.rate, e.around, e.most)
            };
            let (at, front) = match s.at {
                At::Joint(who, MOUTH) => {
                    let from = place(who, MOUTH);
                    (from, Quat::from_rotation_arc(Vec3::Z, (place(who, HEAD) - from).normalize_or(Vec3::NEG_Y)))
                }
                At::Joint(who, TORCH) => {
                    let (_, turn, at) = joints(who, TORCH).to_scale_rotation_translation();
                    (at, turn)
                }
                At::Joint(who, joint) => {
                    let foe = round.map_or(who, |r| r.players[who].foe);
                    let front = place(foe, 0) - place(who, 0);
                    (place(who, joint), Quat::from_rotation_y(front.x.atan2(front.z)))
                }
                // The splashes are all over the floor the camera sees.
                At::Place(_) if s.ends == f32::INFINITY => ((eye + ahead * 7.).with_y(0.03), Quat::IDENTITY),
                At::Place(at) | At::Air(at) => (at, Quat::IDENTITY),
            };
            let new = if around {
                most as usize - self.specks.iter().filter(|p| p.kind == s.kind).count().min(most as usize)
            } else {
                ((s.age + 1.) * rate).ceil() as usize - (s.age * rate).ceil() as usize
            };
            let way = match s.at {
                At::Joint(who, joint) => {
                    joints(who, joint).transform_vector3(s.way).normalize_or_zero() * s.way.length()
                }
                At::Place(_) | At::Air(_) => s.way,
            };
            let chance = self.seed;
            if s.of != 0 && !air {
                self.seed = s.of;
            }
            let from = self.specks.len();
            for _ in 0..new {
                self.spawn(s.kind, at, front, way, s.of);
            }
            self.specks[from..].iter_mut().for_each(|s| s.air = air);
            if s.of != 0 && !air {
                self.seed = chance;
            }
            s.age += 1.;
        }
        sources.retain(|s| s.age < s.ends);
        self.sources = sources;
        let mut stains = vec![];
        for s in &mut self.specks {
            let e = &self.kinds[s.kind].0;
            s.age += 1.;
            s.speed += e.fall;
            s.pos += s.speed;
            s.turn += s.spin;
            if e.pull != 0. {
                s.pos += (s.home - s.pos) * e.pull;
            }
            if e.life > 0. || s.age < e.grows {
                s.size += e.grow;
            }
            if e.file.contains("meat") || e.life == 0. && !e.flat() {
                // Lumps of flesh jump once or twice and stay.
                if s.pos.y < 0.05 && s.speed.y < 0. {
                    s.pos.y = 0.05;
                    s.speed = Vec3::new(s.speed.x * 0.4, -s.speed.y * 0.3, s.speed.z * 0.4);
                }
            } else if e.file.contains("/blood") && e.life > 8. && s.pos.y < 0.01 {
                s.age = f32::INFINITY;
                stains.push((s.pos, s.kind));
            }
        }
        let kinds = &self.kinds;
        self.specks.retain(|s| {
            let e = &kinds[s.kind].0;
            s.size > 0. && (e.around || e.life == 0. && s.age < 1e6 || s.age < e.life)
        });
        // Lumps have no end on the disc: in a recording of the game they lie as long as the camera sees any of them.
        let seen = |s: &Speck| {
            let way = s.pos - eye;
            let far = way.dot(ahead);
            let side = way.dot(ahead.cross(Vec3::Y).normalize_or(Vec3::X));
            far > 0.
                && side.abs() < far * 0.8
                && (way.length_squared() - far * far - side * side).max(0.).sqrt() < far * 0.45
        };
        let lump = |s: &Speck| kinds[s.kind].0.file.contains("meat") && kinds[s.kind].0.life == 0.;
        if !self.specks.iter().any(|s| lump(s) && (s.age < 10. || seen(s))) {
            self.specks.retain(|s| !lump(s));
        }
        // One drop of twelve leaves a stain, for all of them.
        // shortcut: how many do is by eye, after a recording of the game; change here if it is ever known
        for (at, kind) in stains {
            self.drops += 1;
            let owner = self.names.iter().find(|n| *n.1 == kind).map(|n| n.0.0);
            let stain = owner.and_then(|o| self.names.get(&(o, "blsplat2".to_owned())).copied());
            if let Some(kind) = stain.filter(|_| self.drops.is_multiple_of(12)) {
                self.spawn(kind, at, Quat::IDENTITY, Vec3::ZERO, 0);
            }
        }
    }

    /// Turns all of them to the camera, and says which meshes have some.
    pub fn draw(&mut self, eye: Vec3, target: Vec3, meshes: &mut Vec<u32>) {
        let shown: Vec<_> = self.sheets.iter().map(|s| s.shown).collect();
        self.lay(eye, target);
        for (sheet, shown) in self.sheets.iter().zip(shown) {
            if sheet.shown > 0 || shown > 0 {
                scene::mesh_move(sheet.mesh, &sheet.points);
            }
            if sheet.shown == 0 {
                meshes.retain(|m| *m != sheet.mesh);
            }
        }
    }

    /// The pictures with something to show: their numbers, and four corners of each.
    pub fn sheets(&self) -> impl Iterator<Item = (u32, bool, &[Vertex])> {
        self.sheets.iter().filter(|s| s.shown > 0).map(|s| (s.mesh, s.add, &s.points[..s.shown * 4]))
    }

    /// Turns all of them to the camera.
    pub fn lay(&mut self, eye: Vec3, target: Vec3) {
        let ahead = (target - eye).normalize_or(Vec3::NEG_Z);
        let right = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(ahead);
        let mut used = vec![0; self.sheets.len()];
        // The farthest first, for they cover each other.
        let depth = |s: &Speck| (s.pos - eye).dot(ahead);
        self.specks.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
        for s in &self.specks {
            let (e, sheet) = &self.kinds[s.kind];
            let mut pos = s.pos;
            if e.around {
                // A box that goes with the camera: what leaves it below comes back above.
                let (middle, half) = if e.speed.y < -0.1 { (8., 10.) } else { (5., 3.) };
                let corner = eye + ahead * middle - Vec3::splat(half);
                pos = corner + (pos - corner).rem_euclid(Vec3::splat(half * 2.));
                if pos.y < 0. {
                    continue;
                }
            }
            if used[*sheet] == ROOM {
                continue;
            }
            let [from, to, a, b] = e.fade;
            let color = e.shade(s.age);
            let alpha = if to > from { a + (b - a) * ((s.age - from) / (to - from)).clamp(0., 1.) } else { color[3] };
            // A half is full light on the console.
            let light = if e.file.contains("/blood") && !e.flat() {
                160.
            } else if e.file.contains("meat") {
                190.
            } else {
                255.
            };
            let [r, g, b, _] = color.map(|c| c / light);
            let half = s.size * 0.5;
            let (x, y) = if e.flat() {
                let (sin, cos) = s.turn.sin_cos();
                (Vec3::new(cos, 0., sin) * half, Vec3::new(sin, 0., -cos) * half)
            } else if e.around || e.tall > 1. {
                (right * half, Vec3::Y * half * e.tall)
            } else {
                let turn = Quat::from_axis_angle(ahead, s.turn);
                (turn * right * half, turn * up * half)
            };
            let [row, all] = e.cells;
            let cell = (s.age.min(1e6) / e.stay) as u32;
            let cell = if e.file.contains("meat") { cell % all } else { cell.min(all - 1) };
            let rows = all.div_ceil(row);
            let (u, v) = ((cell % row) as f32 / row as f32, (cell / row) as f32 / rows as f32);
            let (w, h) = (1. / row as f32, 1. / rows as f32);
            let sheet_at = &mut self.sheets[*sheet];
            let quad = &mut sheet_at.points[used[*sheet] * 4..][..4];
            for (point, (dx, dy)) in quad.iter_mut().zip([(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)]) {
                point.pos = (pos + x * dx + y * dy).into();
                point.uv = [u + w * (dx + 1.) * 0.5, v + h * (1. - dy) * 0.5];
                point.color = [r, g, b, alpha / 255.];
            }
            used[*sheet] += 1;
        }
        for (sheet, used) in self.sheets.iter_mut().zip(used) {
            // A quad that is a point is not seen.
            for p in &mut sheet.points[used * 4..sheet.shown.max(used) * 4] {
                p.pos = [0.; 3];
            }
            sheet.shown = used;
        }
    }

    #[cfg(test)]
    pub fn count(&self, owner: usize, name: &str) -> usize {
        let kind = self.names[&(owner, name.to_owned())];
        self.specks.iter().filter(|s| s.kind == kind).count()
    }
}

/// A part cut off, on its way to the floor, or in the winner's hand.
pub struct Piece {
    pub joint: usize,
    /// All joints in the world when it came off.
    pub bones: Vec<Mat4>,
    middle: Vec3,
    pos: Vec3,
    speed: Vec3,
    turn: f32,
    spin: f32,
    fall: f32,
    pub held: Option<Hold>,
}

/// What has a part that was cut off.
#[derive(Clone, Copy)]
pub enum Hold {
    /// A clip of its own.
    Led,
    /// A hand or a blade: how it went from where it came off.
    At(Mat4),
}

impl Piece {
    pub fn new(joint: usize, bones: Vec<Mat4>, middle: Vec3, away: Vec3, fall: f32) -> Self {
        let spin = if joint.is_multiple_of(2) { 0.13 } else { -0.11 };
        Self { joint, bones, middle, pos: middle, speed: away, turn: 0., spin, fall, held: None }
    }

    pub fn step(&mut self) {
        self.speed.y -= self.fall;
        self.pos += self.speed;
        self.turn += self.spin;
        if self.pos.y < 0.09 {
            self.pos.y = 0.09;
            self.speed = Vec3::new(self.speed.x * 0.5, -self.speed.y * 0.25, self.speed.z * 0.5);
            self.spin *= 0.4;
        }
    }

    /// How it went since it came off, if a clip does not have it.
    pub fn way(&self) -> Option<Mat4> {
        Some(match self.held {
            Some(Hold::Led) => return None,
            Some(Hold::At(way)) => way,
            None => {
                let axis = Vec3::new(self.speed.z, 0., -self.speed.x).normalize_or(Vec3::X);
                Mat4::from_translation(self.pos)
                    * Mat4::from_quat(Quat::from_axis_angle(axis, self.turn))
                    * Mat4::from_translation(-self.middle)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blood_lies_on_the_highest_floor_below_it() {
        let slab = |y: f32, half: f32| {
            [Vec3::new(-half, y, -half), Vec3::new(3. * half, y, -half), Vec3::new(-half, y, 3. * half)]
        };
        let fx = Fx { floor: vec![slab(0., 5.), slab(0.2, 1.)], ..Fx::default() };
        assert_eq!(fx.ground(Vec3::ZERO), 0.2);
        assert_eq!(fx.ground(Vec3::new(3., 0., 0.)), 0.);
        assert_eq!(fx.ground(Vec3::new(90., 0., 0.)), 0.);
    }

    #[test]
    fn steam_goes_through_its_colors() {
        let colors = vec![Vec4::new(255., 90., 0., 0.), Vec4::new(255., 90., 0., 200.), Vec4::splat(0.)];
        let steam = Effect { colors, life: 100., ..Effect::default() };
        assert_eq!(steam.shade(0.)[3], 0.);
        assert_eq!(steam.shade(25.), [255., 90., 0., 100.]);
        assert_eq!(steam.shade(50.)[3], 200.);
        assert_eq!(steam.shade(500.), [0.; 4]);
        assert_eq!(Effect::default().shade(9.), [255.; 4]);
    }

    #[test]
    fn a_trail_ends_with_the_shot() {
        let mut fx = Fx::default();
        let trail =
            Effect { file: "spark".to_owned(), rate: 1., life: 30., most: 30., time: 300000., ..Effect::default() };
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::new(1, 1).write_to(&mut png, image::ImageFormat::Png).unwrap();
        fx.define(0, "raiden_proj_trail", trail, &|_| Ok(png.get_ref().clone()), &mut |_, _| Ok(0)).unwrap();
        let mut round = Round::new(&[crate::spar::Special::Bolt(0); 2], &[0, 1]);
        round.ticks = 1;
        let step =
            |fx: &mut Fx, round: &Round| fx.step(Some(round), &[&[], &[]], &|_, _| Mat4::IDENTITY, Vec3::ZERO, Vec3::Z);
        round.shots[0] = Some(crate::spar::Shot {
            pos: glam::Vec2::ZERO,
            velocity: glam::Vec2::X,
            kind: crate::spar::Special::Bolt(0),
        });
        (0..9).for_each(|_| step(&mut fx, &round));
        assert!(!fx.specks.is_empty());
        round.shots[0] = None;
        (0..31).for_each(|_| step(&mut fx, &round));
        assert!(fx.specks.is_empty() && fx.sources.is_empty());
    }
}

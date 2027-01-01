//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which a second player of the round, a shadow, stands for.
use super::*;
use crate::actor::{self, Actor};
use crate::fx::{self, Fx};
use crate::grip::Grip;
use crate::moves::{Moves, number};
use crate::shelf::Kit;
use crate::sound::{self, Call};
use anyhow::{Result, ensure};
use glam::{Mat4, Vec3};
use kumite_assets::console::formats::gltf_model::ModelData;
use ok_pak_common::input::{self as pad, Pad};
use ok_pak_common::rig::{Joint, Rig};
use ok_pak_common::versus::{Attack, Contact, Grab, Impulse, Level, Phase, Sweep, View};

/// Joints that can be hit, by the disc's numbers, and how thick they are.
const BODY: [(u32, f32); 10] = [
    (0x10, 0.16),
    (0x09, 0.21),
    (0x06, 0.21),
    (0x00, 0.21),
    (0x04, 0.14),
    (0x05, 0.14),
    (0x07, 0.12),
    (0x08, 0.12),
    (0x14, 0.11),
    (0x15, 0.11),
];
/// Hands and toes, each with the joint before.
const LIMBS: [([u32; 2], u32); 4] =
    [([0x1c, 0x18], 0x14), ([0x1d, 0x19], 0x15), ([0x0a, 0x07], 0x04), ([0x0b, 0x08], 0x05)];
/// From the middle of who is struck to their skin, as `reach` counts it.
const SKIN: f32 = 0.335;
/// How many ticks a strike stays out.
const OUT: u32 = 3;
/// Ice and what dazes hold a foe of any game as long as one of this.
const FREEZE: u32 = 80;
const DAZE: u32 = 61;

struct Data {
    name: String,
    model: ModelData,
    clips: Vec<String>,
    moves: Moves,
    bind: Vec<Mat4>,
    grips: Vec<Grip>,
    body: Vec<(usize, f32)>,
    limbs: Vec<[usize; 2]>,
    /// By the disc's number.
    joints: Vec<Option<usize>>,
    /// How far the hips rise in a launch and in a fall, as a share of their height.
    rise: [f32; 2],
    /// How high the hips are who stands, and how far the soles are off the ground then: all share one stance, and
    /// not all have legs as long.
    stands: f32,
    hovers: f32,
    twins: bool,
}

/// What a blow does to a foe of another game that this one's rules decide: they do nothing for so long, and come so
/// many metres nearer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub ticks: u32,
    pub pull: f32,
    /// In the ice they do not move at all.
    pub still: bool,
}

/// What the disc's number of a joint is on anybody.
pub fn joint(number: u32) -> Option<Joint> {
    use Joint::*;
    // (the L of the rigs is the right hand's side)
    Some(match number {
        0x00 => Hips,
        0x06 => Waist,
        0x09 => Chest,
        0x10 => Head,
        0x0c => CollarR,
        0x0f => ArmR,
        0x14 => ElbowR,
        0x18 => HandR,
        0x0e => CollarL,
        0x11 => ArmL,
        0x15 => ElbowL,
        0x19 => HandL,
        0x01 => ThighR,
        0x04 => KneeR,
        0x07 => FootR,
        0x0a => ToeR,
        0x02 => ThighL,
        0x05 => KneeL,
        0x08 => FootL,
        0x0b => ToeL,
        _ => return None,
    })
}

fn joints_of_feet(model: &ModelData) -> Vec<usize> {
    let foot = |&j: &usize| {
        number(model, j)
            .and_then(joint)
            .is_some_and(|j| matches!(j, Joint::FootL | Joint::FootR | Joint::ToeL | Joint::ToeR))
    };
    (0..model.joints.len()).filter(|&i| foot(&model.joints[i])).collect()
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    /// The guest, and the shadow of whom they face.
    round: Round,
    health: i32,
    /// Of the one in a throw.
    victim: i32,
    floor: f32,
    previous: Vec<Vec3>,
    connected: bool,
    /// The head of whom they face.
    seen: Option<Vec3>,
    /// Under their ward from what the other threw.
    safe: bool,
    /// Ticks behind a guard that a blow leaves no choice of.
    locked: u32,
    hold: Option<Hold>,
    calls: Vec<Call>,
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z) * 1000.
}

/// The buttons of the four, and what two of them mean together.
fn read(p: Pad) -> u16 {
    let b = p.buttons;
    let mut out = [(p.up, UP), (p.down, DOWN), (p.left, LEFT), (p.right, RIGHT)]
        .iter()
        .fold(0, |out, (on, bit)| if *on { out | bit } else { out });
    for (chord, bit) in [(3, BLOCK), (12, TAG), (10, SHOULDERS[1]), (5, SHOULDERS[2])] {
        if b & chord == chord {
            return out | bit;
        }
    }
    if b & pad::TAG != 0 {
        out |= TAG;
    }
    ATTACKS.iter().enumerate().fold(out, |out, (i, bit)| if b >> i & 1 == 1 { out | bit } else { out })
}

fn write(bits: u16) -> Pad {
    let on = |bit: u16| bits & bit != 0;
    let chord = |all: u16| bits & all == all;
    let buttons = if on(BLOCK) {
        3
    } else if on(TAG) {
        12
    } else if chord(SPECIAL) {
        10
    } else if chord(THROW) {
        5
    } else {
        ATTACKS.iter().enumerate().fold(0, |out, (i, bit)| if on(*bit) { out | 1 << i } else { out })
    };
    Pad { up: on(UP), down: on(DOWN), left: on(LEFT), right: on(RIGHT), buttons, ..Pad::default() }
}

fn number_of(model: &ModelData) -> Vec<Option<usize>> {
    let mut joints = vec![None; 256];
    for (i, &n) in model.joints.iter().enumerate() {
        if let Some(slot) = number(model, n).and_then(|n| joints.get_mut(n as usize)) {
            *slot = Some(i);
        }
    }
    joints
}

impl Guest {
    /// Takes the moves out of the kit. The rest of it is to draw.
    pub fn new(name: &str, kit: &mut Kit) -> Result<Self> {
        let joints = number_of(&kit.model);
        let at = |n: u32| joints[n as usize];
        let body: Vec<_> = BODY.iter().filter_map(|&(n, r)| Some((at(n)?, r))).collect();
        // One has palms, but no fingers of their own.
        let limbs: Vec<_> =
            LIMBS.iter().filter_map(|(tips, from)| Some([tips.iter().find_map(|n| at(*n))?, at(*from)?])).collect();
        ensure!(body.len() == BODY.len() && limbs.len() == LIMBS.len(), "{name} lacks joints");
        let moves = std::mem::take(&mut kit.moves);
        let mut model = kit.model.clone();
        (model.vertices, model.images, model.indices, model.prims) = (vec![], vec![], vec![], vec![]);
        let mut clips: Vec<String> = model.clips.keys().cloned().collect();
        clips.sort();
        let bind: Vec<Mat4> = model.inverse_bind.iter().map(|m| m.inverse()).collect();
        let first = Special::for_fighter(name);
        let mut round = Round::new(&[first; 2], &[0, 1]);
        round.settle(Arc::new(Ground::endless()));
        round.books[0] = Arc::new(moves.book.clone());
        round.players[0].style_count = if kit.weapons.is_empty() { 2 } else { 3 };
        let hips = |motion, frame| {
            let p = Player { motion, frame, previous: (motion, 0, 0), ..round.players[0] };
            (moves.bones(&model, &clips, p)[body[3].0] * bind[body[3].0]).w_axis.y
        };
        let stands = hips(Motion::Idle, 0);
        let rise = [Motion::Launch, Motion::Fall]
            .map(|m| (0..FALL_TIME).step_by(2).map(|t| hips(m, t) / stands - 1.).fold(0., f32::max));
        let feet: Vec<_> = joints_of_feet(&model);
        let mut soles = f32::INFINITY;
        for style in 0..round.players[0].style_count {
            let p = Player {
                motion: Motion::Idle,
                frame: 0,
                previous: (Motion::Idle, 0, style),
                style,
                ..round.players[0]
            };
            let bones = moves.bones(&model, &clips, p);
            for v in &kit.model.vertices {
                let Some(k) = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b])) else { continue };
                if feet.contains(&(v.joints[k] as usize)) {
                    let y = |k: usize| bones[v.joints[k] as usize].transform_point3(v.pos.into()).y * v.weights[k];
                    soles = soles.min((0..4).filter(|&k| v.weights[k] > 0.).map(y).sum());
                }
            }
        }
        let hovers = if soles.is_finite() { soles.clamp(-0.1, 0.1) } else { 0. };
        let grips = kit.weapons.iter().take(kit.used).map(|w| w.0).collect();
        let twins = kit.model.images.iter().any(|t| t.name == "stump_noob");
        let data = Data {
            name: name.to_owned(),
            model,
            clips,
            moves,
            bind,
            grips,
            body,
            limbs,
            joints,
            rise,
            stands,
            hovers,
            twins,
        };
        let mut guest = Self {
            data: Arc::new(data),
            round,
            health: 10000,
            victim: 10000,
            floor: 0.,
            previous: vec![],
            connected: false,
            seen: None,
            safe: false,
            locked: 0,
            hold: None,
            calls: vec![],
        };
        guest.pose(Vec3::ZERO, Vec3::X, false);
        Ok(guest)
    }

    pub fn rig(&self) -> Rig {
        let model = &self.data.model;
        let slot = |n: usize| model.joints.iter().position(|&j| j == n);
        let parent = model.joints.iter().map(|&j| model.nodes[j].parent.and_then(slot)).collect();
        let kind = model.joints.iter().map(|&j| joint(number(model, j)?));
        Rig::new(self.data.bind.clone(), parent, kind.collect(), 1., None)
    }

    pub fn name(&self) -> &str {
        &self.data.name
    }
    fn me(&self) -> &Player {
        &self.round.players[0]
    }
    pub fn position(&self) -> Vec3 {
        ring::world(self.me().pos, self.floor)
    }
    fn forward(&self) -> Vec3 {
        let p = self.me();
        ring::world(p.axis * p.side as f32, 0.) * 1000.
    }
    pub fn motion(&self) -> String {
        format!("mkd_{:?}_{}", self.me().motion, self.me().style)
    }
    pub fn checksum(&self) -> u64 {
        self.round.players.iter().chain(self.round.shots[0].map(|_| self.me())).fold(self.health as u64, |h, p| {
            [p.pos.x.to_bits(), p.pos.y.to_bits(), p.frame, p.hp.into(), p.style as u32, p.cooldown]
                .iter()
                .fold(h, |h, v| h.wrapping_mul(0x100_0000_01b3) ^ u64::from(*v))
        })
    }
    pub fn free(&self) -> bool {
        self.health > 0 && self.locked == 0 && self.me().free()
    }
    pub fn shift(&mut self, d: Vec3) {
        self.round.players[0].pos += flat(d);
        self.floor += d.y;
    }
    pub fn set_floor(&mut self, y: f32) {
        self.floor = y;
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3, won: bool) {
        self.calls.clear();
        let p = &mut self.round.players[0];
        let first = Player::new(flat(at), p.first);
        // What they wear out goes on: how long to the next special, and the style.
        *p = Player {
            hp: p.hp,
            style: p.style,
            style_count: p.style_count,
            cooldown: p.cooldown,
            rest: p.rest,
            ..first
        };
        p.axis = flat(forward).normalize_or(Vec2::X);
        let ahead = p.axis;
        (p.foe, p.hitter) = (1, 1);
        if won {
            p.hp = p.hp.max(1);
            p.set(Motion::Win);
            self.calls = sound::won(&self.round, 0, &self.data.name);
        }
        let to = self.me().pos + ahead * ring::OPENING;
        let s = &mut self.round.players[1];
        *s = Player {
            pos: to,
            axis: ahead,
            side: -1,
            hp: if won { 0 } else { s.hp },
            team: 1,
            ..Player::new(to, s.first)
        };
        self.round.shots.fill(None);
        self.round.impacts.fill(None);
        self.floor = at.y;
        (self.previous, self.locked, self.hold, self.connected) = (vec![], 0, None, false);
    }

    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        let p = &mut self.round.players[0];
        (p.hp, p.style, p.cooldown) = (100, 0, 0);
        self.round.ticks = 0;
        self.pose(at, other - at, false);
    }

    /// Joint frames in the world: of the guest, or of the shadow while they throw it.
    fn stand(&self, i: usize) -> Vec<Mat4> {
        let d = &self.data;
        let mut actor = Actor::new(&self.round, i);
        if let Some(head) = self.seen.filter(|_| i == 0) {
            actor.eyes = head - Vec3::Y * self.floor;
        }
        let place = Mat4::from_translation(Vec3::Y * self.floor) * actor.place();
        let bones = actor.bones(&d.moves, &d.model, &d.clips);
        // (who lies is on the ground as they are)
        let hips = (bones[d.body[3].0] * d.bind[d.body[3].0]).w_axis.y;
        let low = if i == 0 { d.hovers * (hips / d.stands).clamp(0., 1.) } else { 0. };
        let place = Mat4::from_translation(Vec3::NEG_Y * low) * place;
        bones.iter().zip(&d.bind).map(|(m, b)| place * *m * *b).collect()
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.stand(0)
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.stand(1)
    }
    pub fn inverse_bind(&self) -> &[Mat4] {
        &self.data.model.inverse_bind
    }

    /// What a player of this game's own computer would press.
    pub fn computer(&self, skill: usize) -> Pad {
        write(self.round.computer(0, skill))
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    fn cry(&mut self, cue: Cue) {
        self.calls.extend(cue.calls());
    }
    fn hear(&mut self) {
        if let Some(cue) = self.round.players[0].cue.take() {
            self.cry(cue);
        }
    }

    /// The shadow does as the other does, but for what this game did to them.
    fn watch(&mut self, other: &View) {
        let me = self.round.players[0];
        self.safe = me.ward > 0 && thrown(other);
        self.seen = other.head;
        let s = &mut self.round.players[1];
        let hp = (other.health.max(0) as u32).div_ceil(100).min(100) as u8;
        s.frame += 1;
        s.speed = s.speed * 82 / 100;
        (s.pos, s.axis, s.side) = (flat(other.position), me.axis, -me.side);
        let held = (s.hurt() || s.motion == Motion::Launch) && s.frame < s.stun;
        // Somebody else broke the ice.
        let struck = s.motion == Motion::Frozen && hp < s.hp;
        s.hp = hp;
        if held && !struck {
            return;
        }
        s.speed = 0;
        s.set(if other.down {
            Motion::Fall
        } else if other.air {
            Motion::Jump
        } else if other.guard {
            if other.crouch { Motion::LowGuard } else { Motion::Guard }
        } else if other.crouch {
            Motion::Crouch
        } else {
            Motion::Idle
        });
    }

    /// The clone of ice stands where they are struck.
    fn trap(&mut self, other: &View) {
        let Some(attack) = other.attack.as_ref().filter(|_| self.me().cloned() && self.hold.is_none()) else { return };
        let hurt = self.hurt();
        let touches = |v: &Sweep| hurt.iter().any(|h| h.to.distance(v.to) < h.radius + v.radius + 0.1);
        if !thrown(other) && attack.volumes.iter().any(touches) {
            self.seize(Motion::Frozen, FREEZE, 0.);
            self.cry(Cue::Freeze);
        }
    }
    fn seize(&mut self, motion: Motion, ticks: u32, pull: f32) {
        let s = &mut self.round.players[1];
        s.set(motion);
        (s.frame, s.stun, s.hitter) = (0, ticks, 0);
        self.hold = Some(Hold { ticks, pull, still: motion == Motion::Frozen });
    }
    pub fn take_hold(&mut self) -> Option<Hold> {
        self.hold.take()
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Phase) {
        self.previous = self.points();
        self.calls.clear();
        self.hold = None;
        self.round.effects();
        self.watch(other);
        let right = flat(axis).normalize_or(Vec2::X);
        if phase != Phase::Fight || self.health == 0 {
            self.rest(phase, right);
            return;
        }
        self.round.ticks += 1;
        let mut bits = read(pad);
        if self.locked > 0 {
            self.locked -= 1;
            bits = BLOCK | bits & DOWN;
        }
        let book = self.round.books[0].clone();
        let p = &mut self.round.players[0];
        // Two keys of a guard or a change of style, pressed a frame or two apart.
        if bits & (BLOCK | TAG) & !p.held != 0
            && matches!(p.motion, Motion::Strike(JAB | HEAVY | KICK | ROUNDHOUSE | STEPS..))
            && p.frame < p.strike.contact.min(4)
        {
            p.set(Motion::Idle);
            p.buffer = None;
        }
        p.input(bits, p.side, &book);
        self.hear();
        let gap = self.round.gap(0).max(1);
        let before = self.me().motion;
        let p = &mut self.round.players[0];
        let attack = p.advance(p.side, gap, &book);
        if p.motion != before || p.frame == 0 {
            self.connected = false;
        }
        self.hear();
        let health = self.me().hp;
        let attack = self.round.go_on(0, attack);
        self.health = (self.health + i32::from(self.me().hp - health) * 100).min(10000);
        self.round.face(0, Some(right));
        if attack == Some(CAST) {
            if self.me().special.reaches() {
                self.cry(Cue::Bolt);
            } else {
                let cue = self.round.shoot(0);
                self.cry(cue);
            }
        }
        self.fly();
        self.trap(other);
        self.calls.extend(sound::moves(&self.round, 0, &self.data.name, ""));
    }

    /// Outside the fight, or out of it.
    fn rest(&mut self, phase: Phase, right: Vec2) {
        let win = self.round.books[0].win;
        self.round.shots[0] = None;
        let p = &mut self.round.players[0];
        p.frame += 1;
        p.air = p.air.saturating_sub(1);
        p.slide();
        if p.motion == Motion::Win && p.frame >= win {
            p.set(Motion::Victory);
        }
        if matches!(p.motion, Motion::Win | Motion::Victory) {
            self.calls.extend(sound::won(&self.round, 0, &self.data.name));
        } else if self.health > 0 {
            let over = |m| p.frame as f32 > Player::seconds(m) * 60.;
            if !matches!(p.motion, Motion::Idle | Motion::Fall | Motion::Launch) && p.frame > 45
                || p.down() && over(p.motion)
            {
                p.set(Motion::Idle);
            }
            if matches!(phase, Phase::Intro | Phase::Ready) {
                self.round.face(0, Some(right));
            }
        }
    }

    /// What they threw goes on, until it is past the other.
    fn fly(&mut self) {
        let (me, foe) = (self.me().pos, self.round.players[1].pos);
        if let Some(shot) = &mut self.round.shots[0] {
            let past = (foe - shot.pos).dot(shot.velocity) < -500. * shot.velocity.length();
            shot.pos += shot.velocity;
            if past || shot.pos.distance(me) > 9000. {
                self.round.shots[0] = None;
            }
        }
    }

    /// Hands, toes and the ends of weapons, each with where it hangs, then all that can be hit.
    fn points(&self) -> Vec<Vec3> {
        let pose = self.matrices();
        let at = |j: usize| pose[j].w_axis.truncate();
        let armed = Actor::new(&self.round, 0).armed();
        let tips = self.data.grips.iter().flat_map(|g| {
            let held = pose[g.joint + g.part] * g.mount;
            // Out of sight it is a hand like the other.
            [if armed { held.transform_point3(g.tip) } else { at(g.joint) }, at(g.joint)]
        });
        let limbs = self.data.limbs.iter().flat_map(|l| l.map(at));
        limbs.chain(tips).chain(self.data.body.iter().map(|b| at(b.0))).collect()
    }
    fn hurt(&self) -> Vec<Sweep> {
        let now = self.points();
        let from = now.len() - self.data.body.len();
        let old = |i: usize| self.previous.get(i).copied().unwrap_or(now[i]);
        let all = self.data.body.iter().enumerate().map(|(i, b)| (from + i, b.1));
        all.map(|(i, radius)| Sweep { from: old(i), to: now[i], radius }).collect()
    }
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.position() + Vec3::Y * (0.82 + self.me().height());
        vec![Sweep { from: p, to: p, radius: 0.31 }]
    }

    /// The limb that is farthest out, and the line before them as far as the strike reaches.
    fn volumes(&self, s: &Strike) -> (Vec<Sweep>, bool) {
        let (now, ahead) = (self.points(), self.forward());
        let ends = (now.len() - self.data.body.len()) / 2;
        let far = |i: &usize| (now[i * 2] - self.position()).dot(ahead);
        let limb = (0..ends).max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0);
        let old = |i: usize| self.previous.get(i).copied().unwrap_or(now[i]);
        let (tip, hinge) = ([old(limb * 2), now[limb * 2]], [old(limb * 2 + 1), now[limb * 2 + 1]]);
        let mut out: Vec<_> = [0., 0.3, 0.6, 0.9]
            .map(|t| Sweep { from: tip[0].lerp(hinge[0], t), to: tip[1].lerp(hinge[1], t), radius: 0.155 - 0.035 * t })
            .into();
        // The game asks only how far away and how high the other is, not whether the clip touches them.
        let high = tip[1].y - self.floor;
        let high = match s.height {
            Height::High => high.clamp(1.25, 1.6),
            Height::Mid | Height::Any => high.clamp(0.8, 1.3),
            Height::Low => high.clamp(0.1, 0.4),
        };
        let (from, long) = (self.position() + Vec3::Y * high, s.reach as f32 / 1000. - SKIN);
        let steps = (long / 0.15).ceil() as usize;
        out.extend((2..=steps).map(|n| {
            let to = from + ahead * (long * n as f32 / steps as f32);
            Sweep { from: to, to, radius: 0.12 }
        }));
        (out, matches!(limb, 2 | 3))
    }

    fn attack(&self, s: &Strike, kind: Special, volumes: Vec<Sweep>, kick: bool) -> Attack {
        let (p, foe) = (self.me(), &self.round.players[1]);
        let own = p.motion.step().is_some() && s.class != CAST;
        let combo = if foe.hurt() { p.combo } else { 0 };
        let points = self.round.damage(0, foe.style, s, own, kind, combo);
        let cast = s.class == CAST;
        let stuns = matches!(s.class, CAST | RUSH) && self.round.books[0].fact(kind).is_some_and(book::Fact::stuns);
        let finisher = !own && (combo >= 3 || combo >= 2 && matches!(s.class, KICK | HEAVY | ROUNDHOUSE | SPIN));
        let seized = cast && matches!(kind, Special::Slam(_));
        let falls = !(stuns && !seized)
            && (finisher || s.fall != Fall::No || seized || cast && matches!(kind, Special::Quake(_)));
        let up = s.fall == Fall::Up || seized;
        let next = p.motion.step().is_some_and(|n| !self.round.books[0].steps[n].next.is_empty());
        let (push, stun) = match kind {
            _ if falls && up => (if own { 90 } else { 322 }, 0),
            _ if falls => (222, 0),
            _ if stuns => (0, DAZE),
            Special::Ice(_) if cast => (0, FREEZE),
            Special::Spear(_) if cast => (0, DAZE),
            _ if cast => (69, 26),
            _ if s.class == HEAVY => (38, 20),
            _ if matches!(s.class, LOW | LOW_KICK | KICK | LUNGE | ROUNDHOUSE) => (20, 20),
            _ => (14, 16),
        };
        let stun = if next { stun.max(s.chain - s.contact + 3) } else { stun };
        let stun = if own { stun.max((s.duration - s.contact + 3).min(45)) } else { stun };
        // A push loses a part of itself in every tick.
        let way = |v: i32| Impulse { speed: v as f32 / 1000., travel: v as f32 * 0.0046 };
        let low = cast && matches!(kind, Special::Ground(_) | Special::Quake(_));
        let level = match s.height {
            _ if low => Level::Low,
            _ if cast && kind.reaches() => Level::SpecialLow,
            Height::Any if cast => Level::High,
            Height::High => Level::High,
            Height::Low => Level::Low,
            Height::Any if foe.motion == Motion::LowGuard => Level::SpecialLow,
            Height::Mid | Height::Any => Level::Mid,
        };
        let damage = i32::from(points) * 100;
        Attack {
            name: if cast { format!("mkd_{kind:?}") } else { self.motion() },
            level,
            damage,
            native_damage: points.into(),
            impulses: Some([way(push), way(push), way(29)]),
            turn: None,
            limb: s.class as u32,
            kick: Some(kick),
            stun,
            knockdown: falls,
            counter_knockdown: falls,
            rise: falls.then_some(self.data.rise[usize::from(!up)]),
            counter_stun: stun,
            guard_stun: 6,
            counter_damage: damage,
            unblockable: false,
            volumes,
        }
    }

    /// The blow that lands now, and the one that is on its way with the ticks until then.
    fn blow(&self) -> (Option<Attack>, Option<(Attack, u32)>) {
        let (p, foe) = (self.me(), &self.round.players[1]);
        let near = |s: &Shot| s.pos.distance(foe.pos) < 900.;
        let bolt = self.round.shots[0].map(|shot| {
            let to = ring::world(shot.pos, self.floor + shot.height());
            let from = to - ring::world(shot.velocity, 0.);
            let s = self.round.books[0].special(p.style, shot.kind);
            (self.attack(&s, shot.kind, vec![Sweep { from, to, radius: 0.235 }], false), near(&shot))
        });
        let s = p.strike;
        let lands = matches!(p.motion, Motion::Strike(_))
            && s.class != GRAB
            && !(s.class == RUSH && p.special.quiet())
            && (s.class != CAST || p.special.reaches());
        if !lands || self.connected || p.frame > s.contact + OUT {
            return (bolt.map(|b| b.0), None);
        }
        if p.frame < s.contact {
            let kick = matches!(s.class, KICK | SWEEP | ROUNDHOUSE | LOW_KICK | SPIN | AIR);
            return (bolt.map(|b| b.0), Some((self.attack(&s, p.special, vec![], kick), s.contact - p.frame)));
        }
        let (volumes, kick) = if s.class == CAST {
            let at = ring::world(foe.pos, self.floor + 0.9);
            (vec![Sweep { from: at, to: at, radius: 0.4 }], false)
        } else {
            self.volumes(&s)
        };
        let own = self.attack(&s, p.special, volumes, kick);
        (Some(bolt.filter(|b| b.1).map_or(own, |b| b.0)), None)
    }

    pub fn view(&self) -> View {
        let p = self.me();
        let (attack, windup) = self.blow();
        let back = if p.side > 0 { LEFT } else { RIGHT };
        let shielded = p.motion == Motion::Strike(RUSH)
            && matches!(p.special, Special::Parry(_) | Special::Clone(_))
            && (4..38).contains(&p.frame);
        let hurt = self.hurt();
        View {
            position: self.position(),
            forward: self.forward(),
            health: self.health,
            // Whoever walks back is on their guard, as in the other games.
            guard: matches!(p.motion, Motion::Guard | Motion::LowGuard | Motion::Back)
                || p.motion == Motion::Crouch && p.held & back != 0,
            crouch: matches!(p.motion, Motion::Crouch | Motion::LowGuard)
                || matches!(p.motion, Motion::Strike(_)) && p.strike.height == Height::Low,
            down: self.health == 0 || matches!(p.motion, Motion::Fall | Motion::Launch | Motion::Rise),
            air: p.height() > 0.2,
            attacking: matches!(p.motion, Motion::Strike(_)),
            invulnerable: shielded || self.safe || p.hidden() && p.veil == 0 || p.motion.paired(),
            head: hurt.first().map(|h| h.to + Vec3::Y * 0.15),
            hurt,
            attack,
            windup,
        }
    }

    /// Where a blow landed on one of the two, for what is seen of it.
    fn impact(&mut self, on: usize, h: &Contact, kind: Option<Special>) {
        let (pos, y) = (flat(h.point), h.point.y - self.floor);
        self.round.impacts[on] = Some(Impact { pos, y, age: 0, blocked: h.blocked, kind });
    }

    pub fn connected(&mut self, h: &Contact) {
        let class = h.attack.limb as usize;
        let cast = class == CAST;
        let shot = self.round.shots[0].take_if(|_| cast);
        let kind = shot.map_or(self.me().special, |s| s.kind);
        // One that flies has nothing to do with what they do meanwhile.
        self.connected |= shot.is_none();
        self.impact(1, h, cast.then_some(kind));
        if h.blocked {
            return self.cry(Cue::Block(class));
        }
        let fresh = !self.round.players[1].hurt();
        let p = &mut self.round.players[0];
        (p.cancel, p.veil) = (true, 0);
        if fresh {
            (p.combo, p.damage) = (0, 0);
        }
        p.combo = p.combo.saturating_add(1);
        p.damage = p.damage.saturating_add(h.attack.native_damage as u8);
        p.combo_time = 84;
        let gap = self.round.gap(0);
        let dazes = matches!(class, CAST | RUSH) && self.round.books[0].fact(kind).is_some_and(book::Fact::stuns);
        match kind {
            Special::Ice(_) if cast => {
                self.seize(Motion::Frozen, FREEZE, 0.);
                self.cry(Cue::Freeze);
            }
            Special::Spear(_) if cast => {
                let pull = (gap - 890).max(0);
                self.seize(Motion::Stagger, DAZE, pull as f32 / 1000.);
                self.round.push(1, 0, -(pull * 18 / 100));
                self.cry(Cue::SpearHit);
            }
            _ if dazes && !h.attack.knockdown => {
                self.seize(Motion::Stagger, DAZE, 0.);
                self.cry(Cue::Impact(class));
            }
            _ => {
                let s = &mut self.round.players[1];
                let launched = h.attack.knockdown;
                s.set(if launched { Motion::Launch } else { Motion::Hit });
                (s.frame, s.hitter, s.stun) = (0, 0, if launched { 36 } else { h.attack.stun });
                self.cry(if launched { Cue::Slam } else { Cue::Impact(class) });
            }
        }
    }

    pub fn hit(&mut self, h: &Contact, source: &View) {
        self.impact(0, h, None);
        let speed =
            |v: i32| h.attack.impulses.map_or(v, |i| (i[if h.blocked { 2 } else { 0 }].speed * 1000.).min(400.) as i32);
        self.round.players[1].pos = flat(source.position);
        if h.blocked {
            let low = matches!(self.me().motion, Motion::Crouch | Motion::LowGuard);
            self.round.players[0].set(if low { Motion::LowGuard } else { Motion::Guard });
            self.locked = h.attack.guard_stun.clamp(3, 24);
            self.round.push(0, 1, speed(29));
            return;
        }
        self.health = (self.health - h.attack.damage).max(0);
        let falls = self.health == 0 || h.attack.knockdown;
        let up = h.attack.rise.is_some_and(|r| r > 0.3);
        // (one of this game's own blows is answered as in this game)
        let class = h.attack.name.starts_with("mkd_").then_some(h.attack.limb as usize);
        let p = &mut self.round.players[0];
        p.hp = (self.health as u32).div_ceil(100) as u8;
        p.set(match (h.attack.level, class) {
            _ if falls && up => Motion::Launch,
            _ if falls => Motion::Fall,
            (_, Some(class)) if to_body(class) || class == CAST => Motion::BodyHit,
            (_, Some(_)) | (Level::High, _) => Motion::Hit,
            _ => Motion::BodyHit,
        });
        (p.frame, p.stun, p.last_hit) = (0, h.attack.stun.clamp(7, 75), 0);
        (p.air, p.veil, p.jump_buffer, p.buffer, p.queue) = (0, 0, 0, None, [None; 6]);
        p.reaction = match class {
            Some(class) => landed(p.motion, class, self.health == 0),
            None => usize::from(!falls && h.attack.level == Level::Low),
        };
        self.round.push(0, 1, speed(if falls { 222 } else { 20 }));
        self.calls.extend(sound::moves(&self.round, 0, &self.data.name, ""));
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.round.players[0].hp = (v.health.max(0) as u32).div_ceil(100) as u8;
        self.pose(v.position, v.forward, false);
        let p = &mut self.round.players[0];
        if v.health == 0 {
            p.set(Motion::Fall);
            p.frame = FALL_TIME;
        } else if v.down {
            p.set(Motion::Rise);
        }
        p.previous = (p.motion, p.frame, p.style);
    }

    pub fn grab(&self, _: &View) -> Option<Grab> {
        let p = self.me();
        let reaches = (p.strike.contact..=p.strike.contact + OUT).contains(&p.frame);
        if p.motion != Motion::Strike(GRAB) || !reaches {
            return None;
        }
        Some(Grab { name: "mkd_throw".to_owned(), low: false, volumes: self.volumes(&p.strike).0 })
    }
    pub fn begin_grab(&mut self, other: &View) {
        let (strike, kind) = (self.me().strike, self.me().special);
        self.watch(other);
        self.victim = other.health;
        let damage = self.round.damage(0, 0, &strike, false, kind, 0);
        let p = &mut self.round.players[0];
        p.set(Motion::Throw);
        (p.speed, p.buffer, p.queue) = (0, None, [None; 6]);
        self.round.hold(0, 1);
        let s = &mut self.round.players[1];
        s.set(Motion::Thrown);
        (s.frame, s.speed, s.hitter, s.slam_damage) = (0, 0, 0, damage);
        self.cry(Cue::Impact(GRAB));
    }
    /// True when it is over: the other lies.
    pub fn step_grab(&mut self) -> bool {
        self.calls.clear();
        self.round.effects();
        let book = self.round.books[0].clone();
        let p = &mut self.round.players[0];
        p.held = 0;
        let over = p.frame + 1 >= THROW_TIME;
        let (side, gap) = (p.side, 1000);
        p.advance(side, gap, &book);
        if over {
            return true;
        }
        let s = &mut self.round.players[1];
        s.advance(-side, gap, &book);
        if s.frame == 49 {
            self.victim = (self.victim - i32::from(std::mem::take(&mut s.slam_damage)) * 100).max(0);
            self.cry(Cue::Slam);
        }
        false
    }
    pub fn victim(&self) -> View {
        let s = &self.round.players[1];
        let pose = self.partner_pose();
        let at = |n: usize| self.data.joints[n].map(|j| pose[j].w_axis.truncate());
        let down = s.frame >= 40;
        // Who lies has their feet ahead of them, whichever way the clip lays them.
        let ahead = at(0).zip(at(0x10)).map(|(hips, head)| (hips - head).with_y(0.).normalize_or(-self.forward()));
        View {
            health: self.victim,
            // Where the clip has their hips, for they are carried over.
            position: at(0).map_or(Vec3::ZERO, |h| h.with_y(self.floor)),
            forward: ahead.filter(|_| down).unwrap_or(-self.forward()),
            down,
            head: at(0x10),
            ..View::default()
        }
    }
}

/// Its blow is far from who made it.
fn thrown(v: &View) -> bool {
    let far = |s: &Sweep| (s.to - v.position).with_y(0.).length() > 1.6;
    v.attack.as_ref().is_some_and(|a| !a.volumes.is_empty() && a.volumes.iter().all(far))
}

/// What is drawn with a guest, all in the world.
#[derive(Default)]
pub struct Things {
    /// Each weapon in a hand, and its further parts.
    pub weapons: Vec<Option<(Mat4, Vec<Mat4>)>>,
    pub projectile: Option<Mat4>,
    pub freeze: Option<Mat4>,
    pub drink: Option<Mat4>,
    /// Out of sight.
    pub hidden: bool,
    /// Of the two in one model: which one fights, and how the other stands if they are there.
    pub twin: Option<(usize, Option<Vec<Mat4>>)>,
    rope: Option<(Vec3, Vec3)>,
    /// Of the drink, which runs out of it.
    mouth: Option<Vec3>,
}

impl Guest {
    /// The things about a guest who is drawn in this pose, which gets their blades. `foe` is the middle
    /// of whom they face, the last where the camera is and looks.
    pub fn things(&self, pose: &mut [Mat4], kit: &Kit, foe: Vec3, camera: (Vec3, Vec3)) -> Things {
        let (d, p) = (&self.data, self.me());
        let actor = Actor::new(&self.round, 0);
        let up = Mat4::from_translation(Vec3::Y * self.floor);
        let mut out = Things::default();
        for (i, (grip, own)) in kit.weapons.iter().enumerate() {
            if grip.slides {
                if let Some(j) = actor::blade(&d.model, i) {
                    pose[j] *= actor::drawn(actor.blades());
                }
                out.weapons.push(None);
                continue;
            }
            out.weapons.push((actor.armed() && i < kit.used).then(|| {
                let rest = own.inverse_bind.iter().enumerate().skip(1).filter(|_| grip.bends);
                let rest = rest.filter_map(|(n, bind)| Some(*pose.get(grip.joint + n)? * *bind));
                (pose[grip.joint] * grip.mount, rest.collect())
            }));
        }
        let since = self.round.books[0].since(p);
        let hand = |n: usize| d.joints[n].map_or(self.position(), |j| pose[j].w_axis.truncate());
        let low = Vec3::Y * self.floor;
        out.rope = actor::spear(&self.round, 0, hand(24) - low, foe - low, (camera.0 - low, camera.1 - low));
        out.projectile = actor::projectile(out.rope, self.round.shots[0]).map(|m| up * m);
        out.freeze = actor::ice(&self.round, 0).map(|m| up * m);
        let canteen = kit.drink.as_ref().is_some_and(|d| d.1);
        out.drink = since
            .and_then(|t| actor::drink(&self.round.books[0], t, canteen))
            .map(|(joint, held)| d.joints[joint as usize].map_or(Mat4::IDENTITY, |j| pose[j]) * held);
        out.mouth = out.drink.zip(kit.drink.as_ref()).and_then(|(place, (own, _))| {
            let points = own.vertices.iter().map(|v| place.transform_point3(v.pos.into()));
            points.min_by(|a, b| a.y.total_cmp(&b.y))
        });
        out.hidden = p.hidden() || since.is_some_and(|t| self.round.books[0].victory.hidden(t));
        out.twin = d.twins.then(|| {
            let other = since.and_then(|t| actor::partner(&d.model, p.style, t));
            let place = up * actor.place();
            (p.style.min(1), other.map(|b| b.iter().zip(&d.bind).map(|(m, b)| place * *m * *b).collect()))
        });
        out
    }

    /// One tick of what is seen of them, in `fx` with the guest's own effects for both. `joints` are of the two in the
    /// world, by the disc's numbers.
    pub fn follow(&self, effects: &mut Fx, things: &Things, joints: &dyn Fn(usize, u32) -> Mat4, camera: (Vec3, Vec3)) {
        let ahead = (camera.1 - camera.0).normalize_or(Vec3::NEG_Z);
        let low = Vec3::Y * self.floor;
        let near = |i, n| match things.mouth {
            Some(at) if n == fx::MOUTH => Mat4::from_translation(at - low),
            _ => Mat4::from_translation(-low) * joints(i, n),
        };
        effects.step(Some(&self.round), &[&[], &[]], &near, camera.0 - low, ahead);
        effects.rope(0, things.rope);
    }

    /// The camera of their victory, from where it is.
    pub fn victory(&self, camera: (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
        let book = &self.round.books[0];
        let tick = book.since(self.me())?;
        let place = Mat4::from_translation(Vec3::Y * self.floor) * Actor::new(&self.round, 0).place();
        let hips = self.data.joints[0].map(|j| self.matrices()[j].w_axis.truncate())?;
        Some(book.victory.camera(tick, place, hips, camera))
    }
    /// How long their victory is, in ticks.
    pub fn celebrates(&self) -> u32 {
        let book = &self.round.books[0];
        book.win + book.victory.wait.max(60.) as u32
    }
    /// The joint of the disc's number in a pose.
    pub fn joint(&self, pose: &[Mat4], n: u32) -> Mat4 {
        self.data.joints.get(n as usize).copied().flatten().and_then(|j| pose.get(j)).copied().unwrap_or(Mat4::IDENTITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::FIGHTERS;
    use crate::shelf::Shelf;
    use kumite_sdk::{self as sdk, Call as Host};
    use ok_pak_common::versus::contacts;
    use std::{fs::File, io::BufReader};

    fn play(p: &mut Guest, o: &mut Guest, pads: [Pad; 2]) -> Vec<Contact> {
        let (a, b) = (p.view(), o.view());
        p.step(pads[0], &b, Vec3::X, Phase::Fight);
        o.step(pads[1], &a, Vec3::X, Phase::Fight);
        let (a, b) = (p.view(), o.view());
        let hits = contacts([&a, &b]);
        for h in &hits {
            let (from, to, seen) = if h.attacker == 0 { (&mut *p, &mut *o, &a) } else { (&mut *o, &mut *p, &b) };
            from.connected(h);
            to.hit(h, seen);
        }
        hits
    }

    #[test]
    fn two_buttons_mean_what_they_do_together() {
        for (buttons, bits) in [(3, BLOCK), (12, TAG), (10, SHOULDERS[1]), (5, SHOULDERS[2]), (1, 1), (8, 8)] {
            let pad = Pad { buttons, down: true, ..Pad::default() };
            assert_eq!(read(pad), bits | DOWN);
        }
        for bits in [TARGET, TAG | LEFT, SPECIAL | RIGHT, THROW, 4 | DOWN, UP] {
            let meant = if bits & SPECIAL == SPECIAL { SHOULDERS[1] | RIGHT } else { read(write(bits)) };
            assert_eq!(read(write(bits)), meant);
        }
        assert_eq!(read(write(TARGET)), BLOCK);
    }

    #[test]
    fn everybody_is_a_guest() -> Result<()> {
        let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
        let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
        sdk::set_handler(move |call| match call {
            Host::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
            Host::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
            _ => Some(vec![]),
        });
        let shelf = Shelf::open(&crate::read)?;
        let make = |name: &str| Guest::new(name, &mut shelf.fighter(name)?);
        let base = make("subzero")?;
        let mut lacks = vec![];
        for name in FIGHTERS.iter().flat_map(|f| [f.id.to_owned(), format!("{}_alt", f.id)]) {
            let mine = make(&name)?;
            let start = |far: f32| {
                let (mut p, mut o) = (mine.clone(), base.clone());
                p.reset(Vec3::X * -far * 0.5, Vec3::X * far * 0.5);
                o.reset(Vec3::X * far * 0.5, Vec3::X * -far * 0.5);
                (p, o)
            };
            let still = Pad::default();
            // Each button in each style hits, and only for as long as it is out.
            for style in 0..mine.me().style_count {
                for button in 0..4 {
                    let (mut p, mut o) = start(0.95);
                    p.round.players[0].style = style;
                    let mut hits = 0;
                    for t in 0..70 {
                        let pad = Pad { buttons: if t == 0 { 1 << button } else { 0 }, ..still };
                        let now = play(&mut p, &mut o, [pad, still]);
                        assert!(p.view().attack.is_none_or(|a| a.volumes.iter().all(|v| v.to.is_finite())));
                        hits += now.len();
                        if let Some(h) = now.first() {
                            // (as the original has the struck one: by the kind of the blow)
                            let (class, s) = (h.attack.limb as usize, &o.round.players[0]);
                            assert!(
                                matches!(s.motion, Motion::Fall | Motion::Launch)
                                    || (s.motion == Motion::BodyHit) == to_body(class),
                                "{name} {class}"
                            );
                            assert_eq!(s.reaction, landed(s.motion, class, false), "{name} {class}");
                        }
                    }
                    if hits != 1 || o.health == 10000 {
                        lacks.push(format!("{name} style {style} button {button}: {hits}"));
                    }
                }
            }
            // The special of both keys, from where it is made for.
            let (mut p, mut o) = start(2.);
            let quiet = p.me().first.quiet();
            let mut held = None;
            let mut hits = 0;
            for t in 0..120 {
                let pad = Pad { buttons: if t == 0 { 10 } else { 0 }, ..still };
                hits += play(&mut p, &mut o, [pad, still]).len();
                held = held.or(p.take_hold());
            }
            if hits == 0 && !quiet {
                lacks.push(format!("{name} special {:?}", p.me().first));
            }
            let holds = matches!(p.me().first, Special::Ice(_) | Special::Spear(_));
            assert_eq!(held.is_some(), holds, "{name}");
            // A throw takes the other over, and lets them go on the floor.
            let (mut p, o) = start(0.95);
            let mut thrown = false;
            for t in 0..40 {
                p.step(Pad { buttons: if t == 0 { 5 } else { 0 }, ..still }, &o.view(), Vec3::X, Phase::Fight);
                let grab = p.grab(&o.view());
                if grab.is_some_and(|g| g.touches(&o.view())) {
                    p.begin_grab(&o.view());
                    assert_eq!(p.victim().health, 10000);
                    let steps = (0..200).take_while(|_| !p.step_grab()).count();
                    assert!((60..80).contains(&steps), "{steps}");
                    assert!(p.victim().health < 9000 && p.victim().down);
                    assert!(p.victim().position.is_finite() && p.partner_pose().iter().all(|m| m.is_finite()));
                    thrown = true;
                    break;
                }
            }
            if !thrown {
                lacks.push(format!("{name} throw"));
            }
            // They win.
            let (mut p, o) = start(2.);
            p.pose(Vec3::ZERO, Vec3::Z, true);
            for _ in 0..p.celebrates() {
                p.step(still, &o.view(), Vec3::X, Phase::Result);
            }
            assert_eq!(p.me().motion, Motion::Victory, "{name}");
            assert!(p.victory((Vec3::Z * 5., Vec3::Y)).is_some_and(|(a, b)| a.is_finite() && b.is_finite()));
        }
        assert!(lacks.is_empty(), "{lacks:#?}");
        Ok(())
    }
}

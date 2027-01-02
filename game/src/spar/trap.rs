//! What is beyond the walls and edges of the arenas: a deadly fall, or the next level. Whoever is knocked hard enough
//! against such a wall goes over it. The speeds and heights are those of the arenas' scripts; the way it goes is this
//! game's own.
use super::{AIR_TIME, Motion, Player, Round};
use crate::ground::MARGIN;
use crate::ring::world;
use crate::sound::Cue;
use glam::{Vec2, Vec3};

/// Where it leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Death,
    Level(usize),
}

#[derive(Debug)]
pub struct Trap {
    arena: &'static str,
    level: usize,
    /// The first and the last of the walls. An edge without walls is 0.
    walls: (u32, u32),
    /// Or as far from the arena's middle as this, in metres.
    radius: f32,
    /// Or a floor that breaks: from this far to that from the arena's middle. Only who is knocked into the air by it
    /// goes through.
    floor: Option<(f32, f32)>,
    pub end: End,
    /// How high it ends, in the arena's metres.
    bottom: f32,
    /// How fast they go up at first, and the pull down, in metres and ticks.
    up: f32,
    pull: f32,
    /// How fast they go out.
    out: f32,
    /// How much of the push has to be straight out.
    least: f32,
    pub falls: &'static str,
    /// Nothing is seen of whoever comes down in a liquid.
    pub lands: Option<&'static str>,
    /// Where in that clip they touch the ground, in its frames.
    pub since: f32,
    /// Only where the edge looks this way. Everywhere, if it is zero.
    facing: Vec2,
    /// Where the fall goes on, seen by another camera.
    next: Option<Next>,
    /// So many ticks after they came down, something crushes them.
    crush: Option<u32>,
    /// Or wheels draw in whoever is knocked toward them from before them.
    pub jaws: Option<Jaws>,
}

/// Two wheels that turn against each other, in the arena's metres.
#[derive(Debug)]
pub struct Jaws {
    /// The middle of the place before them, and half its size.
    middle: Vec2,
    half: Vec2,
    /// The way to them, and the gap between them.
    way: Vec2,
    gap: Vec2,
}

/// How fast they fly there, and how far up in all.
const DRAWN: f32 = 0.16;
const LIFTED: f32 = 1.25;
/// The wheels jam, tug and jam again, then it is over.
const JAMS: u32 = 80;
const TUGS: u32 = 5;
const SPAT: u32 = 240;

/// The second half of a fall, always at the same place, in the arena's metres and ticks.
#[derive(Debug)]
struct Next {
    /// How long the first half takes.
    cut: u32,
    from: Vec3,
    to: Vec3,
    up: f32,
    pull: f32,
    eye: Vec3,
}

impl Next {
    fn time(&self) -> f32 {
        (self.up + (self.up * self.up + 2. * self.pull * (self.from.y - self.to.y)).sqrt()) / self.pull
    }
}

impl Trap {
    fn faces(&self, out: Vec2) -> bool {
        self.facing == Vec2::ZERO || out.abs().dot(self.facing) > 0.7
    }
}

const ROLL: &str = "SHARED_R_AIR_ROTATE_LOOP_2";
const FLAIL: &str = "SHARED_GN_AERIAL_2B_LOOP";
const BLOWN: &str = "SHARED_BIGREACT17";
const LAND: Option<&str> = Some("SHARED_BIGREACT24");
const SPIKED: Option<&str> = Some("SHARED_GN_SPIKE_LAND_1");
const IMPALED: Option<&str> = Some("SHARED_BF_DRAGON_SPIKE_LAND_1");
/// A landing between levels hurts.
// shortcut: how much is not in the scripts as far as they are understood; change here if it is ever known
const HURT: u8 = 10;

const DEATH: Trap = Trap {
    arena: "",
    level: 0,
    walls: (31, 60),
    radius: 0.,
    floor: None,
    end: End::Death,
    bottom: -26.,
    up: 0.14,
    pull: 0.004,
    out: 0.07,
    least: 0.3,
    falls: ROLL,
    lands: None,
    since: 0.,
    facing: Vec2::ZERO,
    next: None,
    crush: None,
    jaws: None,
};
const DOWN: Trap =
    Trap { end: End::Level(1), up: 0.12, pull: 0.0045, out: 0.11, falls: FLAIL, lands: LAND, since: 45., ..DEATH };

pub const TRAPS: &[Trap] = &[
    // Off the ends of the bridge they fly as far as the pillars, off its sides they fall on the blades below.
    Trap {
        arena: "thepit",
        walls: (41, 41),
        bottom: -27.1,
        up: 0.13,
        pull: 0.0048,
        out: 0.2,
        falls: BLOWN,
        lands: Some(BLOWN),
        facing: Vec2::X,
        next: Some(Next {
            cut: 80,
            from: Vec3::new(-16.2, 1.5, 0.),
            to: Vec3::new(-47.76, -13.2, 0.02),
            up: 0.125,
            pull: 0.004576,
            eye: Vec3::new(-26., 1., -2.71),
        }),
        ..DEATH
    },
    Trap {
        arena: "thepit",
        walls: (41, 41),
        bottom: -27.1,
        up: 0.17,
        lands: SPIKED,
        facing: Vec2::Y,
        next: Some(Next {
            cut: 90,
            from: Vec3::new(-18.02, -2., 0.96),
            to: Vec3::new(-18.77, -26., 0.97),
            up: -0.15,
            pull: 0.006,
            eye: Vec3::new(-19.5, -17., -3.),
        }),
        ..DEATH
    },
    Trap { arena: "deadpool", bottom: -3.2, up: 0.17, ..DEATH },
    Trap { arena: "fortress", bottom: -40., pull: 0.003, out: 0.11, least: 0.4, ..DEATH },
    Trap { arena: "kuatanpalace", bottom: -1.6, up: 0.16, out: 0.06, least: 0.4, ..DEATH },
    Trap { arena: "fallingcliff", walls: (0, 0), bottom: -77., up: 0.1, out: 0.05, ..DEATH },
    Trap { arena: "dka", bottom: 0.3, up: 0.06, out: 0.09, least: 0.55, lands: IMPALED, ..DEATH },
    Trap { arena: "yinyang", walls: (1, 0), radius: 13.5, bottom: -1.2, up: 0.16, out: 0.055, least: 0.4, ..DEATH },
    Trap { arena: "skytemple", walls: (41, 44), ..DOWN },
    Trap { arena: "skytemple", level: 1, walls: (45, 47), end: End::Level(2), ..DOWN },
    Trap { arena: "skytemple", level: 2, walls: (48, 49), bottom: -508., up: 0.17, falls: FLAIL, ..DEATH },
    Trap { arena: "dragonmountain", walls: (41, 41), ..DOWN },
    Trap { arena: "dragonmountain", level: 1, walls: (42, 42), end: End::Level(2), ..DOWN },
    Trap { arena: "hellsfoundry", walls: (43, 44), ..DOWN },
    // They come to lie under the stamp.
    Trap {
        arena: "hellsfoundry",
        level: 1,
        walls: (41, 42),
        bottom: 0.55,
        up: 0.1,
        pull: 0.006,
        out: 0.105,
        falls: BLOWN,
        lands: Some("SHARED_GN_SMASHER_1"),
        since: 67.,
        crush: Some(100),
        ..DEATH
    },
    Trap { arena: "lostwarriors", walls: (42, 42), ..DOWN },
    Trap { arena: "lower_mines", walls: (41, 46), ..DOWN },
    Trap { arena: "lower_mines", level: 1, walls: (47, 48), bottom: -41., falls: FLAIL, ..DEATH },
    Trap { arena: "netherbelly", walls: (41, 41), ..DOWN },
    Trap { arena: "darkprison", walls: (32, 32), ..DOWN },
    Trap { arena: "beetlelair", walls: (44, 44), ..DOWN },
    // The floors of these two break.
    Trap { arena: "slaughterhouse", floor: Some((0., 7.5)), up: 0.18, pull: 0.005, out: 0.01, ..DOWN },
    Trap {
        arena: "slaughterhouse",
        level: 1,
        falls: "SHARED_R_KIPUPB_6",
        lands: Some("SHARED_R_KIPUPB_6"),
        jaws: Some(Jaws {
            middle: Vec2::new(0., 10.),
            half: Vec2::new(3.24, 3.65),
            way: Vec2::Y,
            gap: Vec2::new(0., 14.24),
        }),
        ..DEATH
    },
    Trap { arena: "reddragon", floor: Some((5., 9.5)), up: 0.18, pull: 0.005, out: 0.01, ..DOWN },
];

/// The traps of an arena.
pub fn of(arena: &str) -> Vec<usize> {
    (0..TRAPS.len()).filter(|i| TRAPS[*i].arena == arena).collect()
}

/// From here on the camera looks from below, if it goes deeper than that.
const CUT: u32 = 70;
/// How high above the ground they are then, at most.
const LAST: f32 = 13.;
/// Who falls out of sight is dead after this.
const GONE: u32 = 170;
/// How long everybody sees who lies there, and where the camera comes closer.
const REST: u32 = 50;
const CLOSER: u32 = 110;
/// How fast the others come after them.
const AFTER: f32 = 0.0035;
/// From where they jump, and after how long.
const HIGH: f32 = 4.;
const WAIT: u32 = 24;

/// A fall that goes on.
#[derive(Clone, Copy, Debug)]
pub struct Plunge {
    /// Who falls, and into which of the `TRAPS`.
    pub who: usize,
    trap: usize,
    tick: u32,
    /// Where they went over, and which way.
    edge: Vec2,
    way: Vec2,
    speed: f32,
    /// How fast they go out.
    out: f32,
    /// The ground it ends on, above the level they fall from or, after the cut, to.
    floor: f32,
    /// Seen from below, and since when.
    below: bool,
    cut: u32,
    /// When they came down.
    down: Option<u32>,
}

impl Plunge {
    /// How many ticks ago they were crushed, or will be.
    pub fn crush(&self) -> Option<f32> {
        if TRAPS[self.trap].jaws.is_some() {
            return Some(self.tick as f32 - self.jammed(2) as f32);
        }
        let at = TRAPS[self.trap].crush?;
        Some(self.down.map_or(f32::NEG_INFINITY, |down| (self.tick - down) as f32 - at as f32))
    }

    /// The tick when the wheels jam for the first or the second time, or let go.
    fn jammed(&self, n: u32) -> u32 {
        (self.out / DRAWN).ceil() as u32 + n * JAMS + n.min(1) * TUGS
    }

    /// How fast the wheels turn that have somebody between them.
    pub fn grinds(&self) -> Option<f32> {
        TRAPS[self.trap].jaws.as_ref()?;
        let t = self.tick;
        Some(match t {
            _ if t < self.jammed(0) => 0.15,
            _ if t < self.jammed(0) + JAMS => -0.002,
            _ if t < self.jammed(1) => 0.2,
            _ if t < self.jammed(2) => -0.002,
            _ => 0.22,
        })
    }

    /// Whether they bite now.
    pub fn bites(&self) -> bool {
        TRAPS[self.trap].jaws.is_some() && (0..3).any(|n| self.tick == self.jammed(n))
    }

    /// Where they have whoever it is.
    pub fn jaws(&self) -> Vec3 {
        world(self.edge + self.way * self.out * 1000., LIFTED)
    }

    /// Whether they have gone through a floor.
    pub fn through(&self, victim: &Player) -> bool {
        TRAPS[self.trap].floor.is_some() && (self.below || self.speed < 0. && victim.drop < 0.)
    }

    /// Whether they have come down.
    pub fn landed(&self) -> bool {
        self.down.is_some()
    }

    /// Whether the lasers of the fortress have them now: a tick for each part of the body.
    pub fn burns(&self) -> bool {
        self.down.is_none() && self.tick > 40 && self.tick.is_multiple_of(4)
    }

    /// How high the floor is that the camera sees.
    pub fn ground(&self) -> Option<f32> {
        let trap = &TRAPS[self.trap];
        self.below.then(|| trap.next.as_ref().map_or(self.floor, |n| self.floor + trap.bottom - n.to.y))
    }

    /// Where the camera is and what it looks at, in the space of the level. `usual` is where it would be.
    pub fn view(&self, victim: &Player, usual: (Vec3, Vec3)) -> (Vec3, Vec3) {
        let trap = &TRAPS[self.trap];
        if let Some(jaws) = &trap.jaws {
            let at = self.jaws() + Vec3::Y * 0.5;
            let (way, side) = (world(jaws.way * 1000., 0.), world(jaws.way.perp() * 1000., 0.));
            let share = ease(self.tick as f32 / self.jammed(0).max(1) as f32);
            return (usual.0.lerp(at - way * 5.5 + side * 2. + Vec3::Y * 0.4, share), usual.1.lerp(at, share));
        }
        let at = world(victim.pos, victim.drop.max(if TRAPS[self.trap].crush.is_some() { 0. } else { -999. }) + 0.9);
        let way = world(self.way * 1000., 0.);
        let side = Vec3::new(-way.z, 0., way.x);
        if self.below {
            if matches!(trap.end, End::Level(_)) {
                // They come down into the picture.
                return (usual.0, usual.1 + Vec3::Y * (victim.drop * 0.45).min(3.));
            }
            if let Some(next) = &trap.next {
                let eye = next.eye + Vec3::Y * (self.floor - next.to.y);
                let share = ease((self.tick - self.cut) as f32 / next.time() * 2. - 1.4);
                return (eye.lerp(at + (eye - at).normalize_or(Vec3::Y) * 3.6, share), at);
            }
        }
        let share = ease((self.tick as f32 - 4.) / 26.);
        let eye = world(self.edge, 3.1) - way * 2.3 + side * 1.7;
        (usual.0.lerp(eye, share), usual.1.lerp(at, share))
    }
}

fn ease(share: f32) -> f32 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}

impl Round {
    /// Somebody is knocked over the edge.
    pub(super) fn trapped(&mut self) {
        if self.plunge.is_some() {
            return;
        }
        let level = self.floor();
        let height = level.origin.y;
        let hit = self.players.iter().enumerate().find_map(|(who, p)| {
            if !matches!(p.motion, Motion::Fall | Motion::Launch) || p.frame > 40 {
                return None;
            }
            let way = p.axis * p.speed.signum() as f32;
            self.ground.traps.iter().copied().find_map(|n| {
                let trap = &TRAPS[n];
                // Who is beaten already does not get to the next level.
                if trap.level != self.level || p.hp == 0 && trap.end != End::Death {
                    return None;
                }
                if let Some((near, far)) = trap.floor {
                    let middle = (p.pos * 0.001 + Vec2::new(level.origin.x, level.origin.z)).length();
                    let breaks = p.motion == Motion::Launch && (near..far).contains(&middle);
                    return breaks.then_some((who, n, way));
                }
                if p.speed.abs() < 40 {
                    return None;
                }
                if let Some(jaws) = &trap.jaws {
                    let at = p.pos * 0.001 + Vec2::new(level.origin.x, level.origin.z);
                    let near = (at - jaws.middle).abs().cmple(jaws.half).all() && way.dot(jaws.way) > 0.4;
                    return near.then(|| (who, n, (jaws.gap - at).normalize_or(jaws.way)));
                }
                let out = if trap.radius > 0. {
                    (p.pos.length() > trap.radius * 1000.).then(|| p.pos.normalize_or(way))
                } else {
                    let (id, out) = level.touched(p.pos, MARGIN + 90.)?;
                    (trap.walls.0..=trap.walls.1).contains(&id).then_some(out)
                }?;
                (out.dot(way) > trap.least && trap.faces(out)).then_some((who, n, out))
            })
        });
        let Some((who, trap, way)) = hit else { return };
        let floor = TRAPS[trap].bottom - height;
        let floor = match TRAPS[trap].end {
            End::Level(n) => self.ground.levels.get(n).map_or(floor, |l| l.origin.y - height),
            End::Death => floor,
        };
        let edge = self.players[who].pos;
        let (speed, mut out) = (TRAPS[trap].up, TRAPS[trap].out);
        if let Some(jaws) = &TRAPS[trap].jaws {
            out = (edge * 0.001 + Vec2::new(level.origin.x, level.origin.z)).distance(jaws.gap);
        }
        self.plunge =
            Some(Plunge { who, trap, tick: 0, edge, way, speed, out, floor, below: false, cut: 0, down: None });
        self.shots.fill(None);
        for (i, p) in self.players.iter_mut().enumerate() {
            (p.speed, p.buffer, p.queue) = (0, None, [None; 6]);
            if i == who {
                (p.air, p.reaction) = (0, trap);
                p.set(Motion::Plunge);
            } else if p.hp > 0 {
                p.air = 0;
                p.set(Motion::Idle);
            }
        }
    }

    /// The next tick of a fall. Says whether there was one: nobody does anything else meanwhile.
    pub(super) fn plunging(&mut self) -> bool {
        let Some(mut f) = self.plunge else { return false };
        let trap = &TRAPS[f.trap];
        f.tick += 1;
        for p in &mut self.players {
            p.frame += 1;
            p.last_hit += 1;
            p.trail = p.trail.saturating_sub(1).max(p.hp);
        }
        if trap.jaws.is_some() {
            self.ground_up(&f);
            self.plunge = (f.tick < f.jammed(2) + SPAT).then_some(f);
            return true;
        }
        if let Some(down) = f.down {
            self.after(&mut f, down);
            return true;
        }
        let origin = self.floor().origin;
        if let Some(next) = trap.next.as_ref().filter(|n| !f.below && f.tick >= n.cut) {
            let victim = &mut self.players[f.who];
            let (from, to) = ((next.from - origin) * 1000., (next.to - origin) * 1000.);
            let way = Vec2::new(to.x - from.x, to.z - from.z);
            victim.pos = Vec2::new(from.x, from.z);
            victim.drop = from.y * 0.001;
            (f.below, f.cut, f.speed, f.floor) = (true, f.tick, next.up, to.y * 0.001);
            (f.way, f.out) = (way.normalize_or_zero(), way.length() * 0.001 / next.time());
        }
        f.speed -= trap.next.as_ref().filter(|_| f.below).map_or(trap.pull, |n| n.pull);
        let victim = &mut self.players[f.who];
        victim.drop += f.speed;
        // (on the next level they come straight down, where a fight would begin)
        if !f.below || trap.end == End::Death {
            victim.pos += f.way * (f.out * 1000.);
        }
        if trap.floor.is_some() && !f.below && f.speed < 0. && (0. ..-f.speed).contains(&-victim.drop) {
            crate::sound::broken(trap.arena, false).into_iter().for_each(|c| c.play());
        }
        let deep = victim.drop - f.floor;
        match trap.end {
            End::Level(n)
                if !f.below
                    && (f.tick > CUT && trap.floor.is_none() || f.speed < 0. && deep < (-f.floor * 0.5).min(LAST)) =>
            {
                f.below = true;
                self.enter(n);
                let victim = &mut self.players[f.who];
                (victim.drop, f.floor) = (deep.clamp(1., LAST), 0.);
            }
            _ => {}
        }
        let victim = &mut self.players[f.who];
        if victim.drop <= f.floor || trap.end == End::Death && trap.next.is_none() && f.tick > GONE {
            victim.drop = f.floor;
            victim.set(Motion::Crash);
            victim.last_hit = 0;
            victim.hp = if trap.end == End::Death { 0 } else { victim.hp.saturating_sub(HURT).max(1) };
            f.down = Some(f.tick);
            kumite_sdk::rumble(f.who as u8, 0.7, 0.2);
            Cue::Slam.play();
            if trap.floor.is_some() {
                crate::sound::broken(trap.arena, true).into_iter().for_each(|c| c.play());
            }
        }
        self.plunge = Some(f);
        true
    }

    /// The next tick between the wheels.
    fn ground_up(&mut self, f: &Plunge) {
        let (victim, t) = (&mut self.players[f.who], f.tick);
        let share = (t as f32 / f.jammed(0).max(1) as f32).min(1.);
        victim.pos = f.edge + f.way * (f.out * 1000. * share);
        victim.drop = LIFTED * share;
        // They hardly move there, until the wheels tug at them.
        let (first, tug) = (f.jammed(0), f.jammed(0) + JAMS);
        let frame = t.min(first) + (t.clamp(first, tug) - first) / 10 + t.saturating_sub(tug) * 5 / 2;
        victim.frame = frame;
        if f.bites() {
            let last = t == f.jammed(2);
            crate::sound::grinds(if last { 2 } else { u32::from(t != first) });
            kumite_sdk::rumble(f.who as u8, 0.8, 0.3);
            victim.last_hit = 0;
            if last {
                victim.hp = 0;
                victim.set(Motion::Crash);
            }
        }
        if t >= f.jammed(2) {
            // Nothing is left of them.
            victim.drop = -9.;
        }
    }

    /// Everybody is on another level now. Only who fell is to be seen, until the others come after them.
    fn enter(&mut self, level: usize) {
        self.level = level;
        self.line_up();
        for p in self.players.iter_mut().filter(|p| p.hp > 0) {
            p.drop = 1000.;
        }
    }

    /// One has come down.
    fn after(&mut self, f: &mut Plunge, down: u32) {
        let since = f.tick - down;
        if TRAPS[f.trap].end == End::Death {
            if let Some(at) = TRAPS[f.trap].crush {
                if since == at {
                    // Nothing is left of them.
                    self.players[f.who].drop = -9.;
                }
                self.plunge = (since < at + CLOSER).then_some(*f);
                return;
            }
            let rest = if TRAPS[f.trap].next.is_some() { CLOSER } else { REST };
            self.plunge = (since < rest).then_some(*f);
            return;
        }
        // The body bounces a little.
        let t = since as f32;
        self.players[f.who].drop = (0.04 * t - 0.00225 * t * t).max(0.);
        let long = (2. * HIGH / AFTER).sqrt() as u32;
        for (_, p) in self.players.iter_mut().enumerate().filter(|(i, p)| *i != f.who && p.hp > 0) {
            if since < WAIT {
                continue;
            }
            let t = since - WAIT;
            p.drop = (HIGH - AFTER * 0.5 * (t * t) as f32).max(0.);
            if t == 0 {
                p.set(Motion::Jump);
                p.reaction = 0;
            }
            // The clip of a jump is over its highest place, and down when they are.
            p.frame = (AIR_TIME + t).saturating_sub(long).max(AIR_TIME / 2);
        }
        self.plunge = Some(*f);
        if since > WAIT + long + 12 {
            self.plunge = None;
            for (i, p) in self.players.iter_mut().enumerate().filter(|(_, p)| p.hp > 0) {
                (p.drop, p.buffer, p.held) = (0., None, 0);
                p.set(if i == f.who { Motion::Rise } else { Motion::Idle });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{start, wait};
    use super::*;
    use crate::ground::{Ground, Told};
    use std::sync::Arc;

    /// A square whose right side leads down, by the name of an arena.
    fn round(arena: &str, id: f32) -> Round {
        let walls: Vec<[f32; 7]> = [0., -10.]
            .iter()
            .flat_map(|low| {
                [[id, 5., -5., 5., 5.], [33., -5., -5., 5., -5.], [33., -5., 5., 5., 5.], [33., -5., -5., -5., 5.]]
                    .map(|w| [w[0], w[1], w[2], w[3], w[4], *low, low + 4.])
            })
            .collect();
        let told =
            serde_json::json!({"walls": walls, "levels": [[0., -1.5, 0., 1.5, 0., 0.], [-10., -1.5, 0., 1.5, 0., 0.]]});
        let told: Told = serde_json::from_value(told).unwrap_or_default();
        let mut round = super::super::tests::duel(900);
        round.settle(Arc::new(Ground::new(arena, &told)));
        (round.players[0].pos.x, round.players[1].pos.x) = (3100., 4000.);
        for p in &mut round.players {
            p.kept = p.pos;
        }
        round
    }

    #[test]
    fn the_stamp_crushes_who_falls_under_it() {
        let mut r = round("hellsfoundry", 41.);
        r.level = 1;
        knock(&mut r);
        let mut seen = false;
        for _ in 0..600 {
            wait(&mut r, 1, [0, 0]);
            if let Some(c) = r.plunge.as_ref().and_then(|f| f.crush()) {
                seen |= c == 0.;
                assert!(c < 0. || r.players[1].drop < -5.);
            }
        }
        assert!(seen && r.players[1].hp == 0 && r.plunge.is_none());
    }

    #[test]
    fn the_wheels_take_whoever_is_knocked_toward_them() {
        for (turn, goes) in [(1., true), (-1., false)] {
            let mut r = round("slaughterhouse", 33.);
            r.level = 1;
            for (p, z) in r.players.iter_mut().zip([8000., 9000.]) {
                (p.pos, p.axis) = (Vec2::new(0., z), Vec2::Y * turn);
                p.kept = p.pos;
            }
            let p = &mut r.players[1];
            p.set(Motion::Fall);
            p.speed = 120;
            r.trapped();
            assert_eq!(r.plunge.is_some(), goes);
            if let Some(f) = &r.plunge {
                // Seen from before the wheels, not from within.
                let f = Plunge { tick: 90, ..*f };
                let (eye, at) = f.view(&r.players[1], (Vec3::ZERO, Vec3::ZERO));
                assert!((5. ..7.).contains(&eye.distance(at)) && eye.length() < at.length());
            }
            let (mut bites, mut ticks) = (0, 0);
            while r.plunge.is_some() && ticks < 900 {
                r.plunging();
                bites += usize::from(r.plunge.as_ref().is_some_and(|f| f.bites()));
                ticks += 1;
                if ticks == 60 {
                    assert!((r.players[1].pos.y - 14_240.).abs() < 1. && r.players[1].drop == LIFTED);
                }
            }
            assert_eq!((bites, r.players[1].hp), if goes { (3, 0) } else { (0, 100) });
        }
    }

    #[test]
    fn a_floor_breaks_under_who_comes_down_on_it_from_the_air() {
        for (arena, motion, goes) in [
            ("slaughterhouse", Motion::Launch, true),
            ("slaughterhouse", Motion::Fall, false),
            ("reddragon", Motion::Launch, false),
            ("courtyard", Motion::Launch, false),
        ] {
            let mut r = round(arena, 33.);
            r.players[1].set(motion);
            r.push(1, 0, 60);
            let mut broke = false;
            for _ in 0..400 {
                wait(&mut r, 1, [0, 0]);
                broke |= r.plunge.as_ref().is_some_and(|f| f.through(&r.players[1]) && r.level == 0);
            }
            assert_eq!((r.level, broke, r.players[1].drop), (usize::from(goes), goes, 0.), "{arena} {motion:?}");
        }
    }

    fn knock(r: &mut Round) {
        r.players[1].set(Motion::Fall);
        r.push(1, 0, 222);
    }

    #[test]
    fn a_fall_ends_the_round_or_goes_on_a_level_deeper() {
        let mut r = round("thepit", 41.);
        knock(&mut r);
        wait(&mut r, 20, [0, 0]);
        assert_eq!((r.players[1].motion, r.players[1].hp, r.players[0].motion), (Motion::Plunge, 100, Motion::Idle));
        for _ in 0..400 {
            r.step(&[0, 0]);
        }
        assert_eq!((r.players[1].motion, r.players[1].hp, r.plunge.is_some()), (Motion::Crash, 0, false));
        assert!((-13.3..-13.1).contains(&r.players[1].drop));

        let mut r = round("beetlelair", 44.);
        knock(&mut r);
        wait(&mut r, 400, [0, 0]);
        assert_eq!((r.level, r.plunge.is_some()), (1, false));
        assert_eq!(r.players.iter().map(|p| (p.hp, p.drop)).collect::<Vec<_>>(), [(100, 0.), (100 - HURT, 0.)]);
        assert_eq!(r.players[1].motion, Motion::Idle);
        assert!((2000..3100).contains(&r.gap(0)));
    }

    #[test]
    fn the_ends_and_the_sides_of_the_pit_kill_in_their_own_way() {
        let of = |out: Vec2| TRAPS.iter().find(|t| t.arena == "thepit" && t.faces(out)).and_then(|t| t.next.as_ref());
        let time = |out| of(out).map(|n| n.time().round());
        assert_eq!((time(Vec2::NEG_X), time(Vec2::Y)), (Some(112.), Some(68.)));
    }

    #[test]
    fn only_a_push_straight_at_the_right_wall_goes_over() {
        // Another wall, another arena, and along the wall.
        for (arena, id, turn) in [("thepit", 33., 0.), ("courtyard", 41., 0.), ("thepit", 41., 1.5)] {
            let mut r = round(arena, id);
            let way = Vec2::from_angle(turn);
            r.players[0].pos = r.players[1].pos - way * 900.;
            r.players[0].kept = r.players[0].pos;
            r.step(&[0, 0]);
            knock(&mut r);
            wait(&mut r, 30, [0, 0]);
            assert!(r.plunge.is_none(), "{arena} {id} {turn}");
        }
    }

    #[test]
    fn who_falls_to_their_death_loses_the_round() {
        use super::super::{Mode, Spar};
        let mut game = Spar::new(&[0, 1], 0, Mode::Versus, &["scorpion", "subzero"], 0);
        game.round = Round { books: game.round.books.clone(), ..round("thepit", 41.) };
        game.intro = 0;
        knock(&mut game.round);
        for _ in 0..500 {
            game.tick(&crate::Input::default());
            if game.end > 0 {
                break;
            }
        }
        assert_eq!((game.end, game.wins.clone()), (1, vec![1, 0]));
        for _ in 0..200 {
            game.tick(&crate::Input::default());
        }
        assert_eq!((game.number, game.round.players[1].hp, game.round.players[1].drop), (2, 100, 0.));
        game.tick(&start());
        assert!(game.paused);
    }
}

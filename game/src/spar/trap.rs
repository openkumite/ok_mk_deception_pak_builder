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
}

const ROLL: &str = "SHARED_R_AIR_ROTATE_LOOP_2";
const FLAIL: &str = "SHARED_GN_AERIAL_2B_LOOP";
const LAND: Option<&str> = Some("SHARED_GN_LAND_1");
const IMPALED: Option<&str> = Some("SHARED_BF_DRAGON_SPIKE_LAND_1");
/// A landing between levels hurts.
// shortcut: how much is not in the scripts as far as they are understood; change here if it is ever known
const HURT: u8 = 10;

const DEATH: Trap = Trap {
    arena: "",
    level: 0,
    walls: (31, 60),
    radius: 0.,
    end: End::Death,
    bottom: -26.,
    up: 0.14,
    pull: 0.004,
    out: 0.07,
    least: 0.3,
    falls: ROLL,
    lands: None,
};
const DOWN: Trap = Trap { end: End::Level(1), up: 0.12, pull: 0.0045, out: 0.11, falls: FLAIL, lands: LAND, ..DEATH };

pub const TRAPS: &[Trap] = &[
    Trap { arena: "thepit", walls: (41, 41), bottom: -27.1, up: 0.13, pull: 0.0048, out: 0.1, lands: LAND, ..DEATH },
    Trap { arena: "deadpool", bottom: -3.2, up: 0.17, ..DEATH },
    Trap { arena: "fortress", bottom: -40., pull: 0.003, out: 0.11, least: 0.4, ..DEATH },
    Trap { arena: "kuatanpalace", bottom: -1.6, up: 0.16, out: 0.06, least: 0.4, falls: FLAIL, ..DEATH },
    Trap { arena: "fallingcliff", walls: (0, 0), bottom: -77., up: 0.1, out: 0.05, ..DEATH },
    Trap { arena: "dka", bottom: 0.3, up: 0.06, out: 0.09, least: 0.55, lands: IMPALED, ..DEATH },
    Trap { arena: "yinyang", walls: (1, 0), radius: 13.5, bottom: -1.2, up: 0.16, out: 0.055, least: 0.4, ..DEATH },
    Trap { arena: "skytemple", walls: (41, 44), ..DOWN },
    Trap { arena: "skytemple", level: 1, walls: (45, 47), end: End::Level(2), ..DOWN },
    Trap { arena: "skytemple", level: 2, walls: (48, 49), bottom: -508., up: 0.17, falls: FLAIL, ..DEATH },
    Trap { arena: "dragonmountain", walls: (41, 41), ..DOWN },
    Trap { arena: "dragonmountain", level: 1, walls: (42, 42), end: End::Level(2), ..DOWN },
    Trap { arena: "hellsfoundry", walls: (43, 44), ..DOWN },
    Trap { arena: "lostwarriors", walls: (42, 42), ..DOWN },
    Trap { arena: "lower_mines", walls: (41, 46), ..DOWN },
    Trap { arena: "lower_mines", level: 1, walls: (47, 48), bottom: -41., falls: FLAIL, ..DEATH },
    Trap { arena: "netherbelly", walls: (41, 41), ..DOWN },
    Trap { arena: "darkprison", walls: (32, 32), ..DOWN },
    Trap { arena: "beetlelair", walls: (44, 44), ..DOWN },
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
/// How long everybody sees who lies there.
const REST: u32 = 50;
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
    /// The ground it ends on, above the level they fall from or, after the cut, to.
    floor: f32,
    /// Seen from below.
    below: bool,
    /// When they came down.
    down: Option<u32>,
}

impl Plunge {
    /// How high the floor is that the camera sees.
    pub fn ground(&self) -> Option<f32> {
        self.below.then_some(self.floor)
    }

    /// Where the camera is and what it looks at, in the space of the level. `usual` is where it would be.
    pub fn view(&self, victim: &Player, usual: (Vec3, Vec3)) -> (Vec3, Vec3) {
        let trap = &TRAPS[self.trap];
        let at = world(victim.pos, victim.drop + 0.9);
        let way = world(self.way * 1000., 0.);
        let side = Vec3::new(-way.z, 0., way.x);
        if self.below {
            if matches!(trap.end, End::Level(_)) {
                // They come down into the picture.
                return (usual.0, usual.1 + Vec3::Y * (victim.drop * 0.45).min(3.));
            }
            let ground = world(victim.pos, self.floor);
            return (ground + way * 3.4 + side * 2.4 + Vec3::Y * 1.9, at);
        }
        let share = ((self.tick as f32 - 4.) / 26.).clamp(0., 1.);
        let share = share * share * (3. - 2. * share);
        let eye = world(self.edge, 3.1) - way * 2.3 + side * 1.7;
        (usual.0.lerp(eye, share), usual.1.lerp(at, share))
    }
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
            if !matches!(p.motion, Motion::Fall | Motion::Launch) || p.speed.abs() < 40 || p.frame > 40 {
                return None;
            }
            let way = p.axis * p.speed.signum() as f32;
            self.ground.traps.iter().copied().find_map(|n| {
                let trap = &TRAPS[n];
                // Who is beaten already does not get to the next level.
                if trap.level != self.level || p.hp == 0 && trap.end != End::Death {
                    return None;
                }
                let out = if trap.radius > 0. {
                    (p.pos.length() > trap.radius * 1000.).then(|| p.pos.normalize_or(way))
                } else {
                    let (id, out) = level.touched(p.pos, MARGIN + 90.)?;
                    (trap.walls.0..=trap.walls.1).contains(&id).then_some(out)
                }?;
                (out.dot(way) > trap.least).then_some((who, n, out))
            })
        });
        let Some((who, trap, way)) = hit else { return };
        let floor = TRAPS[trap].bottom - height;
        let floor = match TRAPS[trap].end {
            End::Level(n) => self.ground.levels.get(n).map_or(floor, |l| l.origin.y - height),
            End::Death => floor,
        };
        let speed = TRAPS[trap].up;
        let edge = self.players[who].pos;
        self.plunge = Some(Plunge { who, trap, tick: 0, edge, way, speed, floor, below: false, down: None });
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
        if let Some(down) = f.down {
            self.after(&mut f, down);
            return true;
        }
        f.speed -= trap.pull;
        let victim = &mut self.players[f.who];
        victim.drop += f.speed;
        // (on the next level they come straight down, where a fight would begin)
        if !f.below || trap.end == End::Death {
            victim.pos += f.way * (trap.out * 1000.);
        }
        let deep = victim.drop - f.floor;
        match trap.end {
            End::Level(n) if !f.below && (f.tick > CUT || f.speed < 0. && deep < (-f.floor * 0.5).min(LAST)) => {
                f.below = true;
                self.enter(n);
                let victim = &mut self.players[f.who];
                (victim.drop, f.floor) = (deep.clamp(1., LAST), 0.);
            }
            End::Death if !f.below && f.tick > CUT && deep > LAST && trap.lands.is_some() => {
                f.below = true;
                victim.drop = f.floor + LAST;
            }
            _ => {}
        }
        let victim = &mut self.players[f.who];
        if victim.drop <= f.floor || trap.end == End::Death && f.tick > GONE {
            victim.drop = f.floor;
            victim.set(Motion::Crash);
            victim.last_hit = 0;
            victim.hp = if trap.end == End::Death { 0 } else { victim.hp.saturating_sub(HURT).max(1) };
            f.down = Some(f.tick);
            kumite_sdk::rumble(f.who as u8, 0.7, 0.2);
            Cue::Slam.play();
        }
        self.plunge = Some(f);
        true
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
            self.plunge = (since < REST).then_some(*f);
            return;
        }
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
        assert!((-27.2..-27.).contains(&r.players[1].drop));

        let mut r = round("beetlelair", 44.);
        knock(&mut r);
        wait(&mut r, 400, [0, 0]);
        assert_eq!((r.level, r.plunge.is_some()), (1, false));
        assert_eq!(r.players.iter().map(|p| (p.hp, p.drop)).collect::<Vec<_>>(), [(100, 0.), (100 - HURT, 0.)]);
        assert_eq!(r.players[1].motion, Motion::Idle);
        assert!((2000..3100).contains(&r.gap(0)));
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

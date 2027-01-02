//! The beetles of the Beetle Lair. They go about their homes, run from feet or after them, pour out of the glass case
//! when it breaks, climb the far wall and come back, and are trodden on. Their numbers are those of the disc's program.
use crate::extras::CASE;
use glam::{Mat3, Vec2, Vec3};

/// The object of the arena that is one of them.
pub const BEETLE: u32 = 240;
pub fn is(arena: &str, object: Option<u32>) -> bool {
    arena == "beetlelair" && object == Some(BEETLE)
}

/// So many are upstairs, and fewer below.
pub const ALL: usize = 31;
/// How high its middle is over its feet.
const HIGH: f32 = 0.022;
/// The far wall.
const WALL: f32 = 15.17;
/// The ticks between two of the sounds of one trodden on.
const APART: u32 = 10;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Runs when a fighter comes near.
    Shy,
    /// Lives in the case and climbs the far wall at times.
    Climber,
    /// Minds nobody.
    Idle,
    /// Goes after the fighters.
    Bold,
    /// Stays in the case.
    Kept,
    /// Comes down with whoever falls to the level below.
    Fallen,
    /// Trodden on.
    Flat,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Strolls,
    /// Runs about in all of the ring.
    Runs,
    /// Goes after this fighter.
    Follows(usize),
    /// On the floor to the wall, on the wall, down it, and home.
    Climbs(u32),
    Wall,
}

#[derive(Clone, Copy, Debug)]
struct Beetle {
    kind: Kind,
    does: Does,
    at: Vec3,
    home: Vec3,
    /// How far from there it goes, squared.
    far: f32,
    size: f32,
    /// In degrees, and how fast that changes.
    way: f32,
    turns: f32,
    speed: f32,
    /// Until it does something else, turns elsewhere, or grows no longer.
    timer: i32,
    turn: i32,
    life: i32,
    climb: i32,
    /// Walks, stands or turns.
    stroll: u32,
    bob: f32,
    rises: bool,
    fast: bool,
    target: Vec3,
}

impl Beetle {
    fn upright(&self) -> bool {
        self.does == Does::Wall || matches!(self.does, Does::Climbs(1 | 2))
    }

    fn forward(&self) -> Vec3 {
        let (sin, cos) = self.way.to_radians().sin_cos();
        if self.upright() { Vec3::new(-sin, cos, 0.) } else { Vec3::new(-sin, 0., -cos) }
    }

    /// How many degrees it has to turn for that place.
    fn off(&self, to: Vec3) -> f32 {
        let d = to - self.at;
        let way = if self.upright() { (-d.x).atan2(d.y) } else { (-d.x).atan2(-d.z) };
        (way.to_degrees() - self.way + 180.).rem_euclid(360.) - 180.
    }

    /// How far that is along what it walks on, squared.
    fn gap(&self, to: Vec3) -> f32 {
        let d = to - self.at;
        if self.upright() { d.truncate().length_squared() } else { Vec2::new(d.x, d.z).length_squared() }
    }

    fn settles(&mut self, far: f32) {
        (self.does, self.home, self.far, self.turn) = (Does::Strolls, self.at, far, 0);
    }
}

#[derive(Default)]
pub struct Swarm {
    all: Vec<Beetle>,
    level: usize,
    seed: u32,
    tick: u32,
    cried: u32,
    /// Whether the case was broken at the last tick.
    pub smashed: bool,
}

/// What the beetles see of a fighter: where they stand, their feet, and what of them comes to the floor only when they
/// lie there.
pub struct Giant {
    pub at: Vec3,
    pub feet: [Vec3; 2],
    pub body: [Vec3; 2],
}

impl Swarm {
    pub fn new(level: usize) -> Self {
        let mut new = Self { all: vec![], level, seed: 0x2545_f491, tick: 0, cried: 0, smashed: false };
        let wall = |n| if n < 2 { Does::Strolls } else { Does::Wall };
        if level == 0 {
            let middle = CASE.with_z(1.99);
            (0..6).for_each(|_| new.add(Kind::Climber, Does::Strolls, middle, Vec3::new(0.8, 0., 0.8), 1., 1.));
            let free = Vec3::new(-4., 0., 5.);
            (0..3).for_each(|_| new.add(Kind::Shy, Does::Strolls, free, Vec3::new(0.15, 0., 0.15), 1., 1.));
            (0..12).for_each(|_| new.add(Kind::Kept, Does::Strolls, middle, Vec3::new(0.25, 0., 0.25), 0.55, 1.));
            let all = Vec3::new(7., 0., 7.);
            (0..2).for_each(|n| new.add(Kind::Idle, wall(n), Vec3::ZERO, all, 9., 1.));
            let high = Vec3::new(0., 2., WALL);
            (0..4).for_each(|n| new.add(Kind::Idle, wall(n + 2), high, Vec3::new(2.5, 1.5, 0.), 9., 1.));
            (0..4).for_each(|_| new.add(Kind::Bold, Does::Strolls, Vec3::ZERO, all, 9., 1.));
        } else {
            let mut add = |count, kind, at, off, far, size| {
                (0..count).for_each(|_| new.add(kind, Does::Strolls, at, off, far, size));
            };
            add(5, Kind::Fallen, Vec3::new(0.2, -10., 37.), Vec3::new(1.4, 0., 1.4), 1., 1.7);
            add(2, Kind::Idle, Vec3::new(0.2, -9.9, 40.), Vec3::new(0.85, 0., 0.25), 0.5, 1.);
            add(3, Kind::Idle, Vec3::new(-0.03, -10., 34.25), Vec3::new(0.05, 0., 0.45), 0.5, 1.35);
        }
        new
    }

    fn add(&mut self, kind: Kind, does: Does, at: Vec3, off: Vec3, far: f32, size: f32) {
        let any = Vec3::new(self.any() * 2. - 1., self.any() * 2. - 1., self.any() * 2. - 1.);
        let at = at + off * any;
        let bold = kind == Kind::Bold;
        let new = Beetle {
            kind,
            does,
            at,
            home: at,
            far,
            size: size + 0.45 * self.any(),
            way: self.any() * 360.,
            turns: 0.,
            speed: 1.,
            timer: self.int(if bold { 60 } else { 180 }) + if bold { 1 } else { 180 },
            turn: 0,
            life: 310,
            climb: 0,
            stroll: 0,
            bob: 0.,
            rises: true,
            fast: false,
            target: at,
        };
        self.all.push(new);
    }

    /// From 0 to 1.
    fn any(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn int(&mut self, below: i32) -> i32 {
        (self.any() * below as f32) as i32
    }

    /// Whether one was trodden on.
    pub fn hurt(&self) -> bool {
        self.all.iter().any(|b| b.kind == Kind::Flat)
    }

    pub fn level(&self) -> usize {
        self.level
    }

    /// The next tick, in the arena's metres. Gives where one is trodden on, and whether that is heard.
    pub fn step(&mut self, giants: &[Giant], smashed: bool, ring: Vec3) -> Vec<(Vec3, bool)> {
        self.tick += 1;
        self.smashed = smashed;
        let mut flat = vec![];
        for n in 0..self.all.len() {
            let mut b = self.all[n];
            if b.kind == Kind::Flat {
                continue;
            }
            self.decides(&mut b, giants, smashed);
            let under = |g: &Giant| {
                let near = |p: &Vec3, far: f32| p.distance_squared(b.at) < far;
                near(&g.at.with_y(b.at.y), 1.)
                    && (g.feet.iter().any(|p| near(p, 0.08)) || g.body.iter().any(|p| near(p, 0.3)))
            };
            if giants.iter().any(under) {
                let heard = self.cried == 0 || self.tick >= self.cried + APART;
                if heard {
                    self.cried = self.tick;
                }
                flat.push((b.at, heard));
                b.kind = Kind::Flat;
            } else {
                self.goes(&mut b, giants, smashed, ring);
            }
            self.all[n] = b;
        }
        flat
    }

    fn decides(&mut self, b: &mut Beetle, giants: &[Giant], smashed: bool) {
        let near = |far: f32| giants.iter().any(|g| g.at.distance_squared(b.at) < far);
        let done = |b: &mut Beetle| {
            b.timer -= 1;
            b.timer == 0
        };
        match b.kind {
            Kind::Shy if near(4.) => {
                (b.does, b.turn, b.fast) = (Does::Runs, 0, true);
                (b.timer, b.speed) = (180 + self.int(30), 1.35 + 0.2 * self.any());
            }
            Kind::Shy if b.timer > 0 => {
                if done(b) {
                    b.settles(2. + 6. * self.any());
                    if self.int(100) < 3 {
                        (b.kind, b.timer) = (Kind::Bold, 30);
                    }
                } else if b.timer < 50 {
                    (b.speed, b.fast) = (b.speed * 0.96, false);
                }
            }
            Kind::Bold if b.does == Does::Strolls => {
                if done(b) {
                    b.does = Does::Follows(usize::from(self.int(100) >= 50));
                    (b.timer, b.turn, b.speed) = (180 + self.int(300), 0, 0.95 + 0.3 * self.any());
                }
            }
            Kind::Bold => {
                if done(b) {
                    b.settles(2. + 6. * self.any());
                    b.timer = 120;
                    match self.int(100) {
                        0..3 => (b.kind, b.timer) = (Kind::Shy, 180 + self.int(300)),
                        3..8 => (b.kind, b.timer) = (Kind::Idle, 180 + self.int(300)),
                        _ => {}
                    }
                } else if b.timer < 50 {
                    b.speed *= 0.97;
                } else if b.timer < 120 {
                    b.speed = 0.85;
                }
            }
            Kind::Kept | Kind::Climber if b.does == Does::Strolls => {
                if smashed {
                    (b.does, b.timer, b.turn, b.speed) = (Does::Runs, 300, 0, 1.5);
                } else if b.kind == Kind::Climber && self.int(600) == 0 {
                    (b.does, b.turn) = (Does::Climbs(0), 0);
                    b.target = Vec3::new(self.any() * 8. - 4., 0., WALL);
                }
            }
            Kind::Kept | Kind::Climber if b.does == Does::Runs => {
                b.fast = b.timer >= 50;
                if done(b) {
                    b.settles(2. + 6. * self.any());
                    b.timer = 180 + self.int(300);
                    let (shy, bold) = if b.kind == Kind::Kept { (30, 65) } else { (40, 75) };
                    b.kind = match self.int(100) {
                        n if n < shy => Kind::Shy,
                        n if n < bold => Kind::Bold,
                        _ => Kind::Idle,
                    };
                } else if b.timer < 50 {
                    b.speed *= 0.97;
                }
            }
            Kind::Fallen => {
                b.life -= 1;
                if b.life == 0 {
                    (b.size, b.fast, b.turn) = (1.1 + 0.45 * self.any(), false, 0);
                    b.timer = 180 + self.int(180);
                    match self.int(100) {
                        0..20 => {
                            b.kind = Kind::Idle;
                            b.settles(3.);
                        }
                        20..30 => {
                            b.kind = Kind::Bold;
                            b.settles(3.);
                            b.timer = 1 + self.int(60);
                        }
                        30..40 => {
                            b.kind = Kind::Shy;
                            b.settles(3.);
                        }
                        _ => (b.kind, b.does, b.speed) = (Kind::Idle, Does::Runs, 0.5 + 0.25 * self.any()),
                    }
                } else if near(7.) {
                    (b.does, b.timer, b.turn, b.fast) = (Does::Runs, b.life + 3, 0, true);
                    b.speed = 1.65 + 0.4 * self.any();
                } else if b.timer > 0 {
                    b.timer -= 1;
                    if b.timer < 30 {
                        (b.speed, b.fast) = (b.speed * 0.96, false);
                    }
                }
            }
            _ => {}
        }
    }

    /// Runs about a place: back to it from too far away, else wherever it likes.
    fn about(&mut self, b: &mut Beetle, home: Vec3, far: f32, ticks: i32, speed: f32) {
        b.turn -= 1;
        if b.turn <= 0 {
            if b.gap(home) > far {
                (b.turns, b.turn) = (b.off(home) / ticks as f32, ticks);
            } else {
                self.strays(b);
            }
        }
        b.way += b.turns;
        b.at += b.forward() * speed * (1. + 0.5 * self.any());
    }

    fn strays(&mut self, b: &mut Beetle) {
        let sharp = if self.any() < 0.5 { 3. } else { 0. };
        let side = if self.any() < 0.5 { -1. } else { 1. };
        (b.turns, b.turn) = ((sharp + 2. * self.any()) * side, 15 + self.int(20));
    }

    /// Straight to a place. Says whether it is there.
    fn heads(&mut self, b: &mut Beetle, speed: f32, near: f32) -> bool {
        b.way += b.off(b.target);
        let step = b.forward() * speed * (1. + 0.5 * self.any());
        b.at += step;
        b.gap(b.target) < near || b.gap(b.target) < step.length_squared()
    }

    fn goes(&mut self, b: &mut Beetle, giants: &[Giant], smashed: bool, ring: Vec3) {
        match b.does {
            Does::Strolls => {
                b.turn -= 1;
                if b.turn <= 0 {
                    b.stroll = self.int(3) as u32;
                    (b.turn, b.turns) = match b.stroll {
                        0 if b.gap(b.home) > b.far - 0.2 => (30, b.off(b.home) / 30.),
                        0 => (15, self.any() * 4. - 2.),
                        1 => (6 + self.int(6), 0.),
                        _ => (8, 0.),
                    };
                }
                match b.stroll {
                    0 => b.way += b.turns,
                    1 => b.at += b.forward() * 0.004,
                    _ => {}
                }
            }
            Does::Runs => self.about(b, ring, 100., 20, 0.05 * b.speed),
            Does::Follows(who) => {
                let Some(to) = giants.get(who.min(giants.len().saturating_sub(1))).map(|g| g.at) else { return };
                b.turn -= 1;
                if b.turn <= 0 {
                    b.fast = b.gap(to) > 4.25;
                    if b.gap(to) > 3. {
                        (b.turns, b.turn) = ((b.off(to) + self.any() * 60. - 30.) / 25., 25);
                    } else {
                        self.strays(b);
                    }
                }
                b.way += b.turns;
                let pace = if b.fast { 1. + 0.5 * self.any() } else { 0.55 + 0.15 * self.any() };
                b.at += b.forward() * 0.045 * b.speed * pace;
            }
            Does::Wall => self.about(b, b.home, b.far, 25, 0.02),
            Does::Climbs(0) => {
                b.fast = true;
                if self.heads(b, 0.06, 0.1) {
                    (b.does, b.way, b.turns, b.turn) = (Does::Climbs(1), 0., 0., 15);
                    b.at = b.target.with_y(0.05);
                    (b.home, b.far, b.climb) = (Vec3::new(0., 4.5, WALL), 10., 300 + self.int(240));
                }
            }
            Does::Climbs(1) => {
                b.climb -= 1;
                if b.climb <= 0 && !smashed {
                    b.does = Does::Climbs(2);
                } else {
                    self.about(b, b.home, b.far, 25, 0.02);
                }
            }
            Does::Climbs(2) => {
                if self.heads(b, 0.03, 0.03) || b.at.y < 0. {
                    b.does = Does::Climbs(3);
                    b.at.y = 0.;
                    b.target = CASE.with_z(1.99) + Vec3::new(self.any() * 1.6 - 0.8, 0., self.any() * 1.6 - 0.8);
                }
            }
            Does::Climbs(_) => {
                if self.heads(b, 0.04, 0.03) {
                    (b.does, b.home, b.far, b.turn) = (Does::Strolls, b.target, 1., 0);
                }
            }
        }
        if b.does == Does::Strolls || b.upright() {
            b.bob = 0.;
        } else if self.tick.is_multiple_of(4) {
            b.rises = !b.rises;
        } else {
            let by = if b.fast { 0.008 } else { 0.005 };
            b.bob = (b.bob + if b.rises { by } else { -by }).clamp(0., 0.03);
        }
    }

    /// Puts the corners of one of them where beetle `n` is, or to a point if it is not there.
    pub fn put(&self, n: usize, corner: Vec3) -> Vec3 {
        let Some(b) = self.all.get(n).filter(|b| b.kind != Kind::Flat) else { return Vec3::NEG_Y * 50. };
        let (ahead, up) = (b.forward(), if b.upright() { Vec3::NEG_Z } else { Vec3::Y });
        let turn = Mat3::from_cols(ahead.cross(up), up, -ahead);
        b.at + up * (HIGH * b.size + b.bob) + turn * corner * b.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn giant(at: Vec3) -> Giant {
        let foot = at + Vec3::Y * 0.1;
        Giant { at, feet: [foot, foot + Vec3::X * 0.3], body: [at + Vec3::Y * 1.2, at + Vec3::Y * 1.5] }
    }

    fn run(swarm: &mut Swarm, ticks: u32, giants: &[Giant], smashed: bool) -> usize {
        (0..ticks).map(|_| swarm.step(giants, smashed, Vec3::ZERO).len()).sum()
    }

    fn kept(swarm: &Swarm) -> usize {
        swarm.all.iter().filter(|b| b.gap(CASE) < 2.5).count()
    }

    #[test]
    fn the_case_keeps_its_beetles_until_it_breaks() {
        let far = [giant(Vec3::new(8., 0., -8.))];
        let mut swarm = Swarm::new(0);
        assert_eq!((swarm.all.len(), swarm.level()), (ALL, 0));
        run(&mut swarm, 1200, &far, false);
        assert!(kept(&swarm) >= 12 && swarm.all.iter().all(|b| b.at.is_finite() && b.at.length() < 20.));
        assert!(swarm.all.iter().filter(|b| b.kind == Kind::Kept).all(|b| b.gap(CASE) < 2.5));
        run(&mut swarm, 200, &far, true);
        assert!(kept(&swarm) < 12);
    }

    #[test]
    fn climbers_go_up_the_wall_and_come_home() {
        let mut swarm = Swarm::new(0);
        let (mut up, mut home) = (false, false);
        for _ in 0..6000 {
            run(&mut swarm, 1, &[], false);
            let climbs = |n| swarm.all.iter().any(|b| b.does == Does::Climbs(n) && (n != 1 || b.at.z == WALL));
            up |= climbs(1);
            home |= climbs(3);
        }
        assert!(up && home);
    }

    #[test]
    fn who_is_under_a_foot_is_flat() {
        let mut swarm = Swarm::new(0);
        let at = swarm.all[6].at;
        assert!(run(&mut swarm, 1, &[giant(at)], false) > 0);
        assert!(swarm.hurt() && swarm.put(6, Vec3::ZERO).y < -10.);
        // The others run.
        let gap = |s: &Swarm| s.all.iter().filter(|b| b.kind == Kind::Shy).map(|b| b.gap(at)).fold(0., f32::max);
        let was = gap(&swarm);
        run(&mut swarm, 100, &[giant(at + Vec3::X)], false);
        assert!(!swarm.all.iter().any(|b| b.kind == Kind::Shy) || gap(&swarm) > was);
    }

    #[test]
    fn they_stand_on_what_they_walk_on() {
        let swarm = Swarm::new(0);
        for (n, b) in swarm.all.iter().enumerate() {
            let (feet, back) = (swarm.put(n, Vec3::NEG_Y * HIGH), swarm.put(n, Vec3::Y * HIGH));
            assert!((feet - b.at).length() < 0.001);
            let off = back - feet;
            assert!(if b.upright() { off.z < -0.04 } else { off.y > 0.04 });
            let ahead = swarm.put(n, Vec3::NEG_Z) - swarm.put(n, Vec3::ZERO);
            assert!(ahead.normalize().distance(b.forward()) < 0.001);
        }
        assert_eq!(Swarm::new(1).all.len(), 10);
    }
}

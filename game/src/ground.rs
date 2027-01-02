//! The floors an arena is fought on and the walls about them, as the builder has read them from the disc
//! (`arenas.json`). The places of a round are in millimetres about the middle of its level's starting places.
use crate::spar::trap;
use glam::{Vec2, Vec3};
use serde::Deserialize;

/// How near a fighter's middle comes to a wall.
pub const MARGIN: f32 = 450.;
/// The numbers of the walls about a level. The others are of single things, or of finishing moves.
const WALLS: std::ops::RangeInclusive<u32> = 31..=60;
/// Two ends of walls nearer than this are one corner.
const CORNER: f32 = 700.;
/// The widest way out that is closed.
const GAP: f32 = 12_500.;

/// An arena as `arenas.json` has it, in metres.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Told {
    /// The floor's height, where the two begin, and the turn of the camera.
    levels: Vec<[f32; 6]>,
    /// The number, both ends, the lowest and the highest.
    walls: Vec<[f32; 7]>,
    /// What stands there by itself: the number, its middle, its radius, its foot and its top.
    posts: Vec<[f32; 6]>,
    /// Of each level.
    pub lights: Vec<Lights>,
}

/// The light of a level, as its script has it. Full is 1, before the console doubles that of the scenery.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Lights {
    /// What all of the scenery gets beside what is painted on it.
    pub scenery: [f32; 3],
    pub fighters: [f32; 3],
    /// The color, pitch and turn of those that shine on the fighters from a side.
    pub directed: Vec<[f32; 5]>,
    /// How dark it is, and the pitch and turn of the light that casts it.
    pub shadow: [f32; 3],
}

/// Towards a light with this pitch and turn.
pub fn toward(pitch: f32, turn: f32) -> Vec3 {
    Vec3::new(-turn.sin() * pitch.cos(), pitch.sin(), -turn.cos() * pitch.cos())
}

#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub id: u32,
    a: Vec2,
    b: Vec2,
}

impl Wall {
    fn nearest(&self, p: Vec2) -> Vec2 {
        let along = self.b - self.a;
        self.a + along * ((p - self.a).dot(along) / along.length_squared().max(1.)).clamp(0., 1.)
    }

    /// How much of the way from a place to another is before the wall, if that is in between.
    fn crossed(&self, from: Vec2, to: Vec2) -> Option<f32> {
        let (way, along) = (to - from, self.b - self.a);
        let turn = way.perp_dot(along);
        if turn.abs() < 1e-3 {
            return None;
        }
        let share = (self.a - from).perp_dot(along) / turn;
        let at = (self.a - from).perp_dot(way) / turn;
        ((0. ..=1.).contains(&share) && (0. ..=1.).contains(&at)).then_some(share)
    }
}

#[derive(Clone, Debug)]
pub struct Level {
    /// Where its middle is in the arena, in metres.
    pub origin: Vec3,
    /// From the first player to the second, and how far that is.
    pub axis: Vec2,
    pub apart: f32,
    walls: Vec<Wall>,
    /// What stands on it: where, and how wide from its middle.
    things: Vec<(Vec2, f32)>,
    /// Those of them that broke. Only glass does.
    gone: Vec<(Vec2, f32)>,
    glass: bool,
    /// Of a level without walls.
    radius: f32,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            origin: Vec3::ZERO,
            axis: Vec2::X,
            apart: crate::ring::OPENING,
            walls: vec![],
            things: vec![],
            gone: vec![],
            glass: false,
            radius: 5090.,
        }
    }
}

impl Level {
    /// Whether something of glass is so near that whoever is knocked down here goes through it.
    pub fn shatters(&self, at: Vec2) -> bool {
        self.glass && self.things.iter().any(|t| t.0.distance(at) < t.1 + MARGIN + 150.)
    }

    /// Whether that has happened.
    pub fn shattered(&self) -> bool {
        !self.gone.is_empty()
    }

    /// Breaks it, or puts it up again.
    pub fn shatter(&mut self, breaks: bool) {
        if breaks {
            self.gone.append(&mut self.things);
        } else {
            self.things.append(&mut self.gone);
        }
    }

    /// Where somebody gets to who goes straight to a place, along the walls in between.
    pub fn keep(&self, from: Vec2, to: Vec2) -> Vec2 {
        self.within(from, to, MARGIN)
    }

    /// The same, so far from any wall.
    pub fn within(&self, from: Vec2, mut to: Vec2, margin: f32) -> Vec2 {
        for (at, size) in &self.things {
            if to.distance(*at) < size + margin {
                to = at + (to - at).normalize_or((from - at).normalize_or(Vec2::Y)) * (size + margin);
            }
        }
        if self.walls.is_empty() {
            return to.clamp_length_max((self.radius - margin).max(0.));
        }
        for _ in 0..6 {
            let mut free = true;
            for wall in &self.walls {
                let out = (wall.b - wall.a).perp().normalize_or_zero();
                let inward = if (from - wall.a).dot(out) < 0. { -out } else { out };
                let near = wall.nearest(to);
                if wall.crossed(from, to).is_some() {
                    to += inward * (margin + 1. - (to - wall.a).dot(inward));
                } else if near.distance(to) < margin {
                    to = near + (to - near).normalize_or(inward) * (margin + 1.);
                } else {
                    continue;
                }
                free = false;
            }
            if free {
                return to;
            }
        }
        // A corner too narrow for both of its walls.
        from
    }

    /// How far it is to what stops somebody who goes that way.
    pub fn reach(&self, from: Vec2, way: Vec2) -> f32 {
        let far = 100_000.;
        let things = self.things.iter().filter_map(|(at, size)| {
            let along = (at - from).dot(way);
            let aside = (at - from - way * along).length();
            (along > 0. && aside < *size).then_some(along - size)
        });
        let things = things.fold(far, f32::min).max(0.);
        if self.walls.is_empty() {
            let along = from.dot(way);
            let inside = self.radius * self.radius - (from - way * along).length_squared();
            return (inside.max(0.).sqrt() - along).max(0.).min(things);
        }
        let shares = self.walls.iter().filter_map(|w| w.crossed(from, from + way * far));
        (shares.fold(1., f32::min) * far).min(things)
    }

    /// The wall somebody stands at, and the way out through it.
    pub fn touched(&self, at: Vec2, reach: f32) -> Option<(u32, Vec2)> {
        if self.walls.is_empty() {
            return (at.length() > self.radius - reach).then(|| (0, at.normalize_or(Vec2::X)));
        }
        let near = self.walls.iter().map(|w| (w, w.nearest(at))).min_by(|a, b| {
            let far = |p: &(&Wall, Vec2)| p.1.distance_squared(at);
            far(a).total_cmp(&far(b))
        })?;
        (near.1.distance(at) < reach).then(|| (near.0.id, (near.1 - at).normalize_or(Vec2::X)))
    }
}

#[derive(Clone, Debug)]
pub struct Ground {
    pub levels: Vec<Level>,
    /// What is beyond its edges, as numbers of the `TRAPS`.
    pub traps: Vec<usize>,
    /// The weapon that lies there.
    pub arm: Option<Lies>,
}

/// Where a weapon lies for whoever takes it.
#[derive(Clone, Copy, Debug)]
pub struct Lies {
    pub level: usize,
    pub at: Vec2,
    /// Inside something of glass, until that breaks.
    pub behind: bool,
}

impl Default for Ground {
    fn default() -> Self {
        Self { levels: vec![Level::default()], traps: vec![], arm: None }
    }
}

impl Ground {
    /// Without an end, for other games.
    pub fn endless() -> Self {
        Self { levels: vec![Level { radius: f32::INFINITY, ..Level::default() }], traps: vec![], arm: None }
    }

    pub fn new(id: &str, told: &Told) -> Self {
        // These have an edge, and no walls that say where it is.
        let radius = match id {
            "fallingcliff" => 10_400.,
            "reddragon" => 14_600.,
            _ => 10_000.,
        };
        let of = |low: f32| {
            let far = |l: &[f32; 6]| (l[0] - low).abs();
            (0..told.levels.len()).min_by(|a, b| far(&told.levels[*a]).total_cmp(&far(&told.levels[*b])))
        };
        let level = |(n, l): (usize, &[f32; 6])| {
            let (a, b) = (Vec2::new(l[1], l[2]), Vec2::new(l[3], l[4]));
            let middle = (a + b) * 0.5;
            let local = |x: f32, z: f32| (Vec2::new(x, z) - middle) * 1000.;
            let walls = told.walls.iter().filter(|w| WALLS.contains(&(w[0] as u32)) && of(w[5]) == Some(n));
            let walls = walls.map(|w| Wall { id: w[0] as u32, a: local(w[1], w[2]), b: local(w[3], w[4]) });
            Level {
                origin: Vec3::new(middle.x, l[0], middle.y),
                axis: (b - a).normalize_or(Vec2::X),
                apart: a.distance(b) * 1000.,
                walls: closed(walls.filter(|w| w.a.distance(w.b) > 1.).collect()),
                // (some go through more than one level; one is before the wall that breaks, which it would close)
                things: (told
                    .posts
                    .iter()
                    .filter(|p| (id, p[0]) != ("beetlelair", 66.) && p[4] < l[0] + 1. && p[5] > l[0] + 1.))
                .map(|p| (local(p[1], p[2]), p[3] * 1000.))
                .collect(),
                gone: vec![],
                glass: matches!(id, "beetlelair" | "reddragon") && n == 0,
                radius,
            }
        };
        let levels: Vec<_> = told.levels.iter().enumerate().map(level).collect();
        if levels.is_empty() { Self::default() } else { Self { levels, traps: trap::of(id), arm: None } }
    }
}

/// Closes what is open between rows of walls, such as the doors and the windows.
fn closed(mut walls: Vec<Wall>) -> Vec<Wall> {
    // Which row each wall is of.
    let mut rows: Vec<usize> = (0..walls.len()).collect();
    let touch = |w: &Wall, v: &Wall| {
        [(w, v), (v, w)].iter().any(|(w, v)| [w.a, w.b].iter().any(|p| v.nearest(*p).distance(*p) < CORNER))
    };
    for i in 0..walls.len() {
        for j in 0..i {
            if touch(&walls[i], &walls[j]) {
                let (from, to) = (rows[i], rows[j]);
                rows.iter_mut().filter(|r| **r == from).for_each(|r| *r = to);
            }
        }
    }
    let alone = |n: usize, p: Vec2| walls.iter().enumerate().all(|(m, w)| m == n || w.nearest(p).distance(p) >= CORNER);
    let ends = walls.iter().enumerate().flat_map(|(n, w)| [(n, w.a), (n, w.b)]);
    let mut ends: Vec<(usize, Vec2)> = ends.filter(|(n, p)| alone(*n, *p)).map(|(n, p)| (rows[n], p)).collect();
    loop {
        let pairs = (0..ends.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
        let far = |(i, j): &(usize, usize)| ends[*i].1.distance(ends[*j].1);
        let other = pairs.clone().filter(|(i, j)| ends[*i].0 != ends[*j].0);
        // The last way out is that between the two ends of one row.
        let last = pairs.filter(|_| ends.len() == 2);
        let Some((i, j)) = other.chain(last).min_by(|a, b| far(a).total_cmp(&far(b))) else { return walls };
        if far(&(i, j)) > GAP {
            return walls;
        }
        walls.push(Wall { id: 0, a: ends[i].1, b: ends[j].1 });
        let (from, to) = (ends[i].0, ends[j].0);
        ends.remove(i);
        ends.remove(j);
        ends.iter_mut().filter(|e| e.0 == from).for_each(|e| e.0 = to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room of 10 by 6 metres, whose right side has a door and another number.
    fn room() -> Ground {
        let walls = vec![
            [31., -5., -3., 5., -3., 0., 4.],
            [31., -5., 3., 5., 3., 0., 4.],
            [31., -5., -3., -5., 3., 0., 4.],
            [41., 5., -3., 5., -1., 0., 4.],
            [41., 5., 1., 5., 3., 0., 4.],
            [161., 0., -3., 0., 3., 0., 4.],
            [32., -9., 0., 9., 0., -20., -16.],
        ];
        let levels = vec![[0., -1.5, 0., 1.5, 0., 1.6], [-20., 1.5, 8., -1.5, 8., 1.6]];
        Ground::new("room", &Told { levels, walls, ..Told::default() })
    }

    #[test]
    fn walls_hold_whoever_goes_through_them_and_along_them() {
        let ground = room();
        let level = &ground.levels[0];
        assert_eq!((level.walls.len(), ground.levels[1].walls.len()), (6, 1));
        assert_eq!((ground.levels[1].axis, ground.levels[1].apart), (-Vec2::X, 3000.));
        // Through the wall, through the closed door, and into a corner.
        for to in [Vec2::new(0., 9000.), Vec2::new(9000., 0.), Vec2::new(9000., 9000.), Vec2::new(-5100., -2900.)] {
            let at = level.keep(Vec2::ZERO, to);
            assert!(at.x.abs() < 4551. && at.y.abs() < 2551., "{to} {at}");
        }
        // It takes nothing of the way along.
        let at = level.keep(Vec2::new(0., 2500.), Vec2::new(900., 2900.));
        assert!((at.x - 900.).abs() < 0.1 && (at.y - 2549.).abs() < 0.1, "{at}");
        assert_eq!(level.reach(Vec2::ZERO, Vec2::X), 5000.);
        assert_eq!(level.touched(Vec2::new(4500., 2000.), 600.), Some((41, Vec2::X)));
        assert_eq!(level.touched(Vec2::ZERO, 600.), None);
        assert_eq!(Level::default().reach(Vec2::new(90., 0.), Vec2::X), 5000.);
    }

    #[test]
    fn glass_is_in_the_way_until_it_breaks() {
        let mut level = Level { things: vec![(Vec2::ZERO, 1350.)], glass: true, ..Level::default() };
        let near = level.keep(Vec2::X * 3000., Vec2::X * 500.);
        assert!(near.x > 1700. && level.shatters(near) && !level.shattered());
        level.shatter(true);
        assert!(level.shattered() && !level.shatters(near));
        assert_eq!(level.keep(Vec2::X * 3000., Vec2::X * 500.), Vec2::X * 500.);
        level.shatter(false);
        assert!(level.shatters(near) && !level.shattered());
    }

    #[test]
    fn what_stands_on_a_level_is_in_the_way() {
        let posts = vec![[161., 2., 0., 1., -7., -1.], [162., 0., 3., 0.5, -7., 9.]];
        let levels = vec![[0., -1., 0., 1., 0., 0.], [-7., -1., 0., 1., 0., 0.]];
        let ground = Ground::new("room", &Told { levels, posts, ..Told::default() });
        assert_eq!([0, 1].map(|n: usize| ground.levels[n].things.len()), [1, 2]);
        let at = ground.levels[1].keep(Vec2::ZERO, Vec2::X * 900.);
        assert!((at.x - 550.).abs() < 1., "{at}");
        assert_eq!(ground.levels[1].reach(Vec2::ZERO, Vec2::X), 1000.);
        assert_eq!(ground.levels[0].keep(Vec2::ZERO, Vec2::X * 900.), Vec2::X * 900.);
    }

    #[test]
    fn nobody_leaves_an_arena_of_the_disc() {
        let Some(path) = std::env::var_os("OK_MKD_PAK") else { return };
        let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let bytes = kumite_pak::Pak::open(file).unwrap().read("assets/arenas.json").unwrap();
        let all: std::collections::HashMap<String, Told> = serde_json::from_slice(&bytes).unwrap();
        assert!(all.len() > 20);
        for (id, _, _) in crate::roster::STAGES {
            let ground = Ground::new(id, &all[id]);
            for (n, level) in ground.levels.iter().enumerate() {
                let (mut at, mut way, mut seed) = (Vec2::ZERO, Vec2::X, 7u32);
                let mut far = 0f32;
                for _ in 0..40_000 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    if seed >> 27 == 0 {
                        way = Vec2::from_angle((seed >> 8 & 0xffff) as f32 * 0.0001);
                    }
                    at = level.keep(at, at + way * 120.);
                    far = far.max(at.length());
                }
                assert!((3500. ..46_000.).contains(&far), "{id} {n}: {far}");
            }
        }
    }
}

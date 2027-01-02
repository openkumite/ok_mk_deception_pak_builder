//! How a fighter of a round stands in the world, and where the things are that they throw and hold.
use crate::arms::ARMED;
use crate::book::Book;
use crate::moves::Moves;
use crate::ring::{self, world};
use crate::spar::{CAST, GRAB, Motion, Player, RUSH, Round, Shot, Spar, Special};
use glam::{Mat4, Quat, Vec3};
use kumite_assets::console::formats::gltf_model::{self, ModelData};
use std::f32::consts::FRAC_PI_2;

/// A fighter as the match has them, for their pose.
#[derive(Clone, Copy)]
pub struct Actor {
    pub player: Player,
    /// Where the front of their clips points along the axis, and whether they are shown mirrored.
    front: f32,
    mirror: bool,
    /// What they look at.
    pub eyes: Vec3,
    /// How far aside a finishing move has them.
    aside: f32,
}

impl Actor {
    /// With the place a finishing move has them in.
    pub fn of(game: &Spar, i: usize) -> Self {
        let player = game.round.players[i];
        let done = game.fatal[player.foe].filter(|_| player.motion == Motion::Doomed);
        Self { aside: done.map_or(0., |f| f.aside), ..Self::new(&game.round, i) }
    }

    pub fn new(round: &Round, i: usize) -> Self {
        let player = round.players[i];
        let foe = round.players[player.foe];
        let other = round.players[player.hitter];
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
        Self { player, front: front as f32, mirror, eyes: world(foe.pos, foe.height() + foe.drop + height), aside: 0. }
    }

    pub fn place(&self) -> Mat4 {
        let p = &self.player;
        let turned = Mat4::from_rotation_y(ring::yaw(p.axis) + self.front * FRAC_PI_2)
            * Mat4::from_scale(Vec3::new(if self.mirror { -1. } else { 1. }, 1., 1.));
        Mat4::from_translation(world(p.pos, p.height() + p.drop) + turned.transform_vector3(Vec3::X * self.aside))
            * turned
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

    /// The skin's matrices in the model's own space, with the head turned to the foe.
    pub fn bones(&self, moves: &Moves, model: &ModelData, clips: &[String]) -> Vec<Mat4> {
        let mut bones = moves.bones(model, clips, self.player);
        let share = self.attention();
        if share > 0. {
            let eyes = self.place().inverse().transform_point3(self.eyes);
            moves.look(&mut bones, eyes, share);
        }
        bones
    }

    /// Whether the weapons of their third style are in the hands.
    pub fn armed(&self) -> bool {
        self.player.style == 2 && self.holds()
    }

    /// Whether one from the ground is.
    pub fn found(&self) -> bool {
        self.player.style == ARMED && self.holds()
    }

    fn holds(&self) -> bool {
        !self.player.motion.paired()
            && !matches!(self.player.motion, Motion::Strike(RUSH | CAST | GRAB) | Motion::Win | Motion::Victory)
    }

    /// How far Baraka's blades are out of his arms.
    pub fn blades(&self) -> f32 {
        match self.player.motion {
            Motion::Win | Motion::Victory => ((self.player.frame as f32 - 10.) / 18.).clamp(0., 1.),
            Motion::Strike(RUSH | CAST) => 1.,
            motion => f32::from(self.player.style == 2 && !motion.paired()),
        }
    }
}

/// The joint of a blade.
pub fn blade(model: &ModelData, i: usize) -> Option<usize> {
    let name = ["bone_000c", "bone_000d"].get(i)?;
    model.joints.iter().position(|&n| model.nodes[n].name == *name)
}

/// What a blade's joint does when it is so far out.
pub fn drawn(out: f32) -> Mat4 {
    Mat4::from_scale(Vec3::new(out, 1., 1.) * out.min(0.05) * 20.)
}

/// The other of Noob and Smoke, who joins the winner: Noob drops from above, Smoke rises through the floor.
// shortcut: the program does this, not the scripts. The clips are the disc's, the times and the place are measured
// in a recording of the game; change here if they are ever known
pub fn partner(model: &ModelData, style: usize, tick: u32) -> Option<Vec<Mat4>> {
    let tick = tick as f32;
    let play = |end: &str, from: f32, again: bool| {
        let clip = model.clips.iter().find(|(n, _)| n.ends_with(end))?.1;
        let time = ((tick - from) / 30.).max(0.);
        let time = if again { time % clip.duration } else { time.min(clip.duration) };
        Some(gltf_model::pose(model, Some(clip), time, false))
    };
    let (from, lands, enters, stands, up) = if style == 1 {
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

/// From the hand that throws a spear to where that is: in the air, in the other's chest, or, in a victory, at the
/// camera, whose eye and middle these are.
pub fn spear(round: &Round, i: usize, hand: Vec3, chest: Vec3, (eye, center): (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    let (p, foe) = (round.players[i], round.players[round.players[i].foe]);
    let to = if let Some(shot) = round.shots[i].filter(|s| matches!(s.kind, Special::Spear(_))) {
        world(shot.pos, 1.43)
    } else if matches!(p.special, Special::Spear(_))
        && (foe.hitter, foe.motion) == (i, Motion::Stagger)
        && foe.speed != 0
    {
        // It pulls them in, its shaft out of the chest.
        chest + (hand - chest).normalize_or_zero() * 0.25
    } else if p.motion == Motion::Win {
        // A little below the lens.
        let lens = eye + (center - eye).normalize_or(Vec3::NEG_Z) * 0.8 - Vec3::Y * 0.1;
        hand.lerp(lens, round.books[i].victory.spear(p.frame)?)
    } else {
        return None;
    };
    Some((hand, to))
}

/// Where what they throw is, by the spear's rope if it has one.
pub fn projectile(rope: Option<(Vec3, Vec3)>, shot: Option<Shot>) -> Option<Mat4> {
    if let Some((from, to)) = rope {
        let way = (to - from).normalize_or(Vec3::Z);
        return Some(Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, way), to));
    }
    let shot = shot?;
    let turn = Mat4::from_rotation_y(ring::yaw(shot.velocity) + FRAC_PI_2);
    Some(Mat4::from_translation(world(shot.pos, shot.height())) * turn)
}

/// The ice about whom they froze, or before themselves.
pub fn ice(round: &Round, i: usize) -> Option<Mat4> {
    let ice = |(n, p): &(usize, &Player)| p.motion == Motion::Frozen && p.hitter == i || *n == i && p.cloned();
    let (_, p) = round.players.iter().enumerate().find(ice)?;
    Some(Mat4::from_translation(world(p.pos, 0.)) * Mat4::from_rotation_y(ring::yaw(p.axis)))
}

/// The hand with the drink, by its number, and how it holds that, so many ticks into the victory.
pub fn drink(book: &Book, tick: u32, canteen: bool) -> Option<(u32, Mat4)> {
    let cue = book.victory.cues.iter().find(|c| c.what == "drink" && tick as f32 >= c.at)?;
    let held = if canteen {
        // Its neck is where the hand is. How it is turned is made after a recording of the game.
        Mat4::from_rotation_z(3.95)
    } else {
        // `gourd_ang` and `gourd_pos` of the disc.
        Mat4::from_translation(Vec3::new(-0.2, -0.15, -0.1)) * Mat4::from_rotation_x(1.1)
    };
    Some((cue.joint, held))
}

//! The weapons that lie in five of the arenas, as their scripts put them up (call 0x336), for whoever takes them.
use crate::book::Fight;
use crate::grip::{Grip, Mount};
use crate::ground::{Ground, Lies};
use crate::moves::Moves;
use crate::shelf::Shelf;
use anyhow::{Result, anyhow};
use glam::{Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::ModelData;
use std::f32::consts::FRAC_PI_2;

/// The place of its strikes among the styles of a fighter.
pub const ARMED: usize = 3;
/// How near one has to be to take it, in millimetres: the square of it is 2.9 in metres.
pub const NEAR: f32 = 1703.;
/// The clips that take it, by where it is on a clock. The disc never uses the second one for six.
pub const CLIPS: usize = 9;
pub const UNUSED: usize = 4;

pub struct Arm {
    pub arena: &'static str,
    /// The model for the hand, in the arena's archive.
    file: &'static str,
    /// Its picture with the name of the style.
    pub style: &'static str,
    /// What lies there of the scenery: the weapon, its place and its turn, and the glow on the floor below it.
    object: u32,
    at: [f32; 3],
    turn: f32,
    mark: u32,
    below: [f32; 3],
}

const ALL: [Arm; 5] = [
    Arm {
        arena: "beetlelair",
        file: "thoraxe",
        style: "thoraxe",
        object: 65,
        at: [0.2, -9., 40.],
        turn: 0.,
        mark: 60,
        below: [0., -10., 40.],
    },
    Arm {
        arena: "kangtomb",
        file: "weapon",
        style: "kang_sword",
        object: 161,
        at: [0., 0.6, 0.],
        turn: FRAC_PI_2,
        mark: 103,
        below: [0.; 3],
    },
    // (in the gem until that breaks; what it does then is with the gem's pieces)
    Arm {
        arena: "reddragon",
        file: "weapon",
        style: "reddragonsword",
        object: 16,
        at: [0., 2., 0.],
        turn: 0.,
        mark: 14,
        below: [0.; 3],
    },
    Arm {
        arena: "skytemple",
        file: "weapon",
        style: "war_hammer",
        object: 55,
        at: [0., 0.8, 0.],
        turn: 0.,
        mark: 18,
        below: [0.; 3],
    },
    Arm {
        arena: "slaughterhouse",
        file: "weapon",
        style: "cleaver",
        object: 150,
        at: [0., -14.2, 8.],
        turn: 0.,
        mark: 21,
        below: [0., -15., 8.],
    },
];

pub fn of(arena: &str) -> Option<&'static Arm> {
    ALL.iter().find(|a| a.arena == arena)
}

/// Where the script puts an object of it, and its turn.
pub fn put(arena: &str, object: u32) -> Option<(Vec3, f32)> {
    let arm = of(arena).filter(|_| arena != "reddragon")?;
    match object {
        n if n == arm.object => Some((arm.at.into(), arm.turn)),
        // (a little over the floor, as it is on the disc)
        n if n == arm.mark => Some((Vec3::from(arm.below) + Vec3::Y * 0.02, 0.)),
        _ => None,
    }
}

/// Whether an object is there only while nobody has the weapon.
pub fn lies(arena: &str, object: u32) -> bool {
    of(arena).is_some_and(|a| object == a.object || object == a.mark)
}

/// Lays it on the ground of its arena.
pub fn lay(arena: &str, ground: &mut Ground) {
    let Some(arm) = of(arena) else { return };
    let below = Vec3::from(arm.below);
    let near = |n: &usize| (ground.levels[*n].origin.y - below.y).abs();
    let Some(level) = (0..ground.levels.len()).min_by(|a, b| near(a).total_cmp(&near(b))) else { return };
    let way = below - ground.levels[level].origin;
    ground.arm = Some(Lies { level, at: Vec2::new(way.x, way.z) * 1000., behind: arena == "reddragon" });
}

/// What fighters need of it: its clips, its strikes and its model.
pub struct Rack {
    clips: ModelData,
    fight: Fight,
    pub model: ModelData,
}

impl Rack {
    /// None, if the arena has no weapon or the pak is older.
    pub fn open(shelf: &Shelf, arena: &str) -> Result<Option<Self>> {
        let Some(arm) = of(arena) else { return Ok(None) };
        let (Ok(mut clips), Some(fight)) = (shelf.clips(arena), shelf.books.get(arena).cloned()) else {
            return Ok(None);
        };
        // (they win as they always do)
        clips.clips.retain(|name, _| !name.starts_with("VICTORY_") && !name.starts_with("BGND_"));
        crate::moves::settle(&mut clips);
        let bytes = crate::read(&format!("{arena}/{}.glb", arm.file))?;
        let model = ModelData::from_glb_with(&bytes, None, &|_| true).map_err(|e| anyhow!(e))?;
        Ok(Some(Self { clips, fight, model }))
    }

    /// Teaches a fighter to use it. Gives how they hold it.
    pub fn teach(&self, model: &mut ModelData, moves: &mut Moves) -> Option<Grip> {
        let grip = Grip::new(model, &self.model, Mount::Clip(0))?;
        moves.book.arm(&self.fight);
        moves.arm(model, &self.clips, &grip);
        Some(grip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weapon_lies_on_the_level_its_script_says() {
        let told = crate::ground::Told::default();
        for arm in &ALL {
            let mut ground = Ground::new(arm.arena, &told);
            lay(arm.arena, &mut ground);
            assert!(ground.arm.is_some() && lies(arm.arena, arm.object) && lies(arm.arena, arm.mark));
        }
        assert!(of("portal").is_none() && !lies("portal", 60) && put("reddragon", 16).is_none());
    }
}

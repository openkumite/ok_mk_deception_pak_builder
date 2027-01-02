//! What hangs in the air of the arenas: smoke and embers over their fires, steam, bubbles, showers, birds. Which
//! effects the arenas' scripts start when a fight begins, and where, in metres from the arena's middle.
use glam::Vec3;

pub struct Air {
    pub effect: &'static str,
    /// The only level it is on, if it is not on all.
    level: Option<usize>,
    places: &'static [[f32; 3]],
}

const fn air(effect: &'static str, places: &'static [[f32; 3]]) -> Air {
    Air { effect, level: None, places }
}

const fn on(level: usize, effect: &'static str, places: &'static [[f32; 3]]) -> Air {
    Air { effect, level: Some(level), places }
}

const MIDDLE: &[[f32; 3]] = &[[0., 0., 0.]];
const TORCHES: &[[f32; 3]] = &[[-14.47, 1.79, 0.], [14.47, 1.79, 0.]];
const LAMPS: &[[f32; 3]] = &[[-16., 3.2, 0.], [16., 3.2, 0.]];
const SHOWERS: [&[[f32; 3]]; 2] = [
    &[[0., 8.25, 13.], [0., 8.25, 16.75], [-3.8, 8.25, 13.], [3.8, 8.25, 13.], [-3.8, 8.25, 16.75], [3.8, 8.25, 16.75]],
    &[[0., 5.2, 13.], [0., 5.2, 16.75], [-3.8, 5.2, 13.], [3.8, 5.2, 13.], [-3.8, 5.2, 16.75], [3.8, 5.2, 16.75]],
];
const POOL: &[[f32; 3]] = &[[0., 0.1, 0.]];
const PALACE: &[[f32; 3]] = &[
    [9.99, 5.18, -14.27],
    [0., 5.18, -17.42],
    [-9.99, 5.18, -14.27],
    [-9.99, 5.18, 14.27],
    [0., 5.18, 17.42],
    [9.99, 5.18, 14.27],
];
const DRAGONS: &[[f32; 3]] = &[
    [0., -3.43, -16.99],
    [14.71, -3.43, -8.49],
    [14.71, -3.43, 8.49],
    [0., -3.43, 16.99],
    [-14.71, -3.43, 8.49],
    [-14.71, -3.43, -8.49],
];
const TEMPLE: [&[[f32; 3]]; 2] = [
    &[[-9.08, 2.88, -9.04], [9.21, 2.8, -9.04], [9.21, 2.83, 9.01], [-9.12, 2.83, 9.05]],
    &[[-9.06, -49.11, 20.26], [9.18, -49.16, 20.26], [8.99, -49.15, 38.27], [-9.03, -49.21, 38.27]],
];

const ALL: &[(&str, &[Air])] = &[
    ("courtyard", &[air("smoke_for_fire", TORCHES), air("ember_for_fire", TORCHES)]),
    ("darkprison", &[air("dkp_shower_falls", SHOWERS[0]), air("dkp_shower_splash", SHOWERS[1])]),
    (
        "deadpool",
        &[
            air("dp_bubble1", POOL),
            air("dp_bubble1_2", POOL),
            air("dp_bubble2", POOL),
            air("dp_bubble2_2", POOL),
            air("dp_bubble3", POOL),
            air("dp_bubble3_2", POOL),
            air("dp_bubble4", POOL),
            air("dp_bubble4_2", POOL),
            air(
                "smoke_for_fire",
                &[[-19.62, 3.08, 3.5], [-19.62, 3.08, -3.5], [19.62, 3.08, 3.5], [19.62, 3.08, -3.5]],
            ),
        ],
    ),
    (
        "hellsfoundry",
        &[
            air("hf_bowl_steam_1_pfx", &[[-9.2, 7., -13.]]),
            air("hf_bowl_steam_2_pfx", &[[9.2, 7., -13.]]),
            air("hf_bowl_steam_3_pfx", &[[9.2, 7., 13.]]),
            air("hf_bowl_steam_4_pfx", &[[-9.2, 7., 13.]]),
            air("hf_tray_steam_1_2_pfx", MIDDLE),
            air("hf_tray_steam_1_3_pfx", MIDDLE),
            air("hf_tray_steam_2_2_pfx", MIDDLE),
            air("hf_tray_steam_2_3_pfx", MIDDLE),
        ],
    ),
    ("kuatanpalace", &[air("smoke_for_fire", PALACE), air("ember_for_fire", PALACE)]),
    (
        "portal",
        &[
            air("pt_piece_chunk1", &[[0., 0., -71.]]),
            air("pt_piece_chunk2", &[[0., 0., -71.]]),
            air("smoke_for_fire", LAMPS),
            air("ember_for_fire", LAMPS),
        ],
    ),
    ("reddragon", &[on(1, "smoke_for_fire", DRAGONS), on(1, "ember_for_fire", DRAGONS)]),
    (
        "skytemple",
        &[
            on(0, "smoke_for_fire", TEMPLE[0]),
            on(0, "ember_for_fire", TEMPLE[0]),
            on(1, "smoke_for_fire", TEMPLE[1]),
            on(1, "ember_for_fire", TEMPLE[1]),
        ],
    ),
    (
        "slaughterhouse",
        &[
            on(0, "sh_bird_1_pfx", MIDDLE),
            on(0, "sh_bird_2_pfx", MIDDLE),
            on(0, "sh_bird_3_pfx", MIDDLE),
            on(0, "sh_bird_4_pfx", MIDDLE),
            on(1, "sh_blood_fall_splash", &[[0., -15.66, -15.5]]),
            on(1, "sh_right_wheel_splash", &[[-5.47, -15.12, -19.76]]),
            on(1, "sh_left_wheel_splash", &[[5.28, -15.12, -19.76]]),
        ],
    ),
];

/// What the program starts at once where somebody comes down on the next level, or in a liquid.
const LANDS: &[(&str, &[&str])] = &[
    ("beetlelair", &["dust_small_gnd_pnd"]),
    ("deadpool", &["splash", "splash_bubbles"]),
    ("dragonmountain", &["gnd_pound_dust"]),
    ("lostwarriors", &["gnd_pound_dust"]),
    ("lower_mines", &["dust_aland_gnd_pnd"]),
    ("netherbelly", &["dust_small_gnd_pnd"]),
    ("reddragon", &["floorblast_light_down"]),
    ("skytemple", &["gnd_pound_dust"]),
    ("slaughterhouse", &["sh_hit_floor_dust_1_pfx"]),
    ("yinyang", &["small_splash"]),
];

/// What is left of a beetle.
pub const SPLAT: &str = "beetlesplat";

/// What flies out of the slaughterhouse's wheels.
pub const CHUNKS: &str = "sh_grinder_crush_chunks";

/// What breaks as they go through a floor.
const BREAKS: &[(&str, &[&str])] = &[("reddragon", &["floorblast", "floor_up_blast"])];

/// What the lasers of the fortress do to whoever falls among them, and to which joints.
const BURNS: &[(&str, &[&str])] = &[("fortress", &["fort_laser_smoke", "fort_laser_ember", "fort_laser_ash"])];
pub const BURNT: [u32; 10] = [16, 25, 24, 17, 15, 8, 7, 5, 1, 3];

/// What the stamp throws up each time it comes down.
const STAMPS: &[(&str, &[&str])] = &[(
    "hellsfoundry",
    &[
        "hf_smasher_spark_1_pfx",
        "hf_smasher_spark_2_pfx",
        "hf_smasher_steam_1_pfx",
        "hf_smasher_steam_2_pfx",
        "hf_smasher_straight_spark_1_pfx",
        "hf_smasher_straight_spark_2_pfx",
    ],
)];

/// What flies when the glass case of the beetles breaks, or the gem, and where.
const GLASS: &[(&str, &[(&str, Vec3)])] = &[
    ("beetlelair", &[("glassbreak", Vec3::new(-0.8, 2., 1.99)), ("dust_small_gnd_pnd", Vec3::new(-1., 0.1, 1.9))]),
    ("reddragon", &[("glassbreak", Vec3::new(0., 2., 0.))]),
];

pub fn glass(arena: &str) -> &'static [(&'static str, Vec3)] {
    GLASS.iter().find(|g| g.0 == arena).map_or(&[], |g| g.1)
}

fn named(table: &'static [(&str, &[&'static str])], arena: &str) -> &'static [&'static str] {
    table.iter().find(|t| t.0 == arena).map_or(&[], |t| t.1)
}

pub fn lands(arena: &str) -> &'static [&'static str] {
    named(LANDS, arena)
}

pub fn breaks(arena: &str) -> &'static [&'static str] {
    named(BREAKS, arena)
}

pub fn burns(arena: &str) -> &'static [&'static str] {
    named(BURNS, arena)
}

/// The stamp's effects, and where each is.
pub fn stamps(arena: &str) -> impl Iterator<Item = (&'static str, Vec3)> {
    let side = |name: &str| if name.contains("_1_") { -13.25 } else { 13.25 };
    named(STAMPS, arena).iter().map(move |n| (*n, Vec3::Z * side(n)))
}

/// What is in the air of a level, and where.
pub fn of(arena: &str, level: usize) -> impl Iterator<Item = (&'static str, Vec3)> {
    let all = ALL.iter().find(|a| a.0 == arena).map_or(&[][..], |a| a.1);
    let here = all.iter().filter(move |a| a.level.is_none_or(|l| l == level));
    here.flat_map(|a| a.places.iter().map(|p| (a.effect, Vec3::from(*p))))
}

/// Whether an arena uses an effect of its script at all: the others are not loaded.
pub fn uses(arena: &str, effect: &str) -> bool {
    [LANDS, BREAKS, BURNS, STAMPS].iter().any(|t| named(t, arena).contains(&effect))
        || arena == "beetlelair" && effect == SPLAT
        || arena == "slaughterhouse" && effect == CHUNKS
        || glass(arena).iter().any(|g| g.0 == effect)
        || ALL.iter().any(|a| a.0 == arena && a.1.iter().any(|a| a.effect == effect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_is_that_of_the_level() {
        assert_eq!((of("skytemple", 0).count(), of("skytemple", 2).count(), of("thepit", 0).count()), (8, 0, 0));
        assert!(of("skytemple", 1).all(|(_, at)| at.y < -40.));
        assert!(uses("hellsfoundry", "hf_smasher_steam_1_pfx") && !uses("courtyard", "gnd_pound_dust"));
        assert!(uses("beetlelair", "glassbreak") && !uses("reddragon", "dust_small_gnd_pnd"));
        assert!(stamps("hellsfoundry").filter(|s| s.1.z < 0.).count() == 3);
    }
}

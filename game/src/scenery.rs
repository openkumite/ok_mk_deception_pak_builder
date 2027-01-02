//! What the arenas' scripts do with the scenery when a fight begins, by the numbers of the objects: which are not there
//! on a level, and which move.
use glam::Vec3;

/// How an object moves, in a tick.
#[derive(Clone, Copy, Debug)]
pub enum Moves {
    /// Its picture, across and down.
    Scrolls(f32, f32),
    /// About its own three axes.
    Turns(f32, f32, f32),
    /// It always faces the camera, standing upright.
    Faces,
    /// It comes and goes: ticks away, ticks there, and the step in between.
    Pulses(u32, u32, f32),
    /// A fire, whose picture goes on by this many frames.
    Burns(f32),
    /// Cloth that hangs, in the wind.
    Waves,
    /// A wheel of the slaughterhouse's grinder, upright, this way round.
    Grinds(f32),
    /// The belts of the foundry's trays, which go as those do.
    Drives(f32),
    /// The metal that fills them.
    Pours,
}

type Objects = &'static [(u32, u32)];

/// From this level on, until the next line of the arena.
const HIDDEN: &[(&str, usize, Objects)] = &[
    (
        "beetlelair",
        0,
        &[
            (112, 112),
            (120, 125),
            (130, 135),
            (150, 158),
            (170, 172),
            (190, 190),
            (211, 211),
            (213, 213),
            (215, 215),
            (217, 217),
            (219, 219),
            (221, 221),
            (223, 223),
            (225, 225),
            (227, 227),
            (229, 229),
            (231, 231),
            (233, 233),
        ],
    ),
    ("skytemple", 0, &[(13, 15), (95, 96), (161, 161), (170, 170), (231, 231), (299, 299)]),
    ("skytemple", 1, &[(13, 15), (60, 60), (96, 96), (161, 161), (170, 170), (231, 231), (299, 299)]),
    ("skytemple", 2, &[(13, 15), (60, 60), (161, 161), (170, 170), (231, 231), (299, 299)]),
    ("courtyard", 0, &[(1, 1)]),
    ("deadpool", 0, &[(1, 1), (61, 63)]),
    ("thepit", 0, &[(1, 1)]),
    ("livingforest", 0, &[(1, 1)]),
    ("dragonmountain", 0, &[(32, 33)]),
    (
        "hellsfoundry",
        0,
        &[(2, 2), (10, 13), (43, 44), (50, 51), (54, 54), (63, 64), (101, 102), (110, 111), (150, 150), (171, 176)],
    ),
    (
        "hellsfoundry",
        1,
        &[
            (1, 1),
            (3, 9),
            (14, 14),
            (20, 21),
            (36, 39),
            (46, 49),
            (54, 55),
            (101, 102),
            (110, 111),
            (117, 122),
            (125, 127),
            (141, 145),
            (150, 150),
            (171, 176),
        ],
    ),
    ("kangtomb", 0, &[(106, 106)]),
    ("lostwarriors", 0, &[(2, 4), (6, 9), (70, 75), (100, 100), (130, 130)]),
    ("lostwarriors", 1, &[(70, 75), (100, 100), (130, 130)]),
    ("lower_mines", 0, &[(71, 73), (81, 83)]),
    ("netherbelly", 0, &[(41, 54)]),
    ("portal", 0, &[(1, 1), (61, 62)]),
    (
        "reddragon",
        0,
        &[(14, 14), (77, 82), (146, 146), (148, 160), (171, 180), (201, 208), (221, 226), (231, 236), (245, 248)],
    ),
    ("reddragon", 1, &[(14, 14), (146, 146), (148, 160), (171, 180), (191, 198), (201, 208), (231, 236), (245, 248)]),
    ("slaughterhouse", 0, &[(30, 32), (180, 182), (185, 187)]),
    ("slaughterhouse", 1, &[(20, 20), (40, 41), (111, 117), (155, 155), (180, 182), (185, 187), (248, 250)]),
    ("dka", 0, &[(30, 37)]),
    // Its boats, which row by at times.
    ("yinyang", 0, &[(181, 183)]),
];

/// What burns in the arenas: their own picture of it stands still, or is none at all.
const FIRES: &[(&str, Objects)] = &[
    ("beetlelair", &[(14, 19)]),
    ("skytemple", &[(20, 31), (40, 43)]),
    ("courtyard", &[(31, 32)]),
    ("deadpool", &[(21, 24)]),
    ("darkprison", &[(35, 38)]),
    ("fortress", &[(10, 17)]),
    ("dragonmountain", &[(20, 29)]),
    ("kangtomb", &[(11, 11)]),
    ("kuatanpalace", &[(1, 6)]),
    ("lostwarriors", &[(10, 17)]),
    ("netherbelly", &[(3, 10)]),
    ("portal", &[(31, 32)]),
    ("reddragon", &[(71, 76)]),
    ("slaughterhouse", &[(50, 73), (75, 88)]),
    ("yinyang", &[(90, 97), (99, 100)]),
];

const MOVING: &[(&str, Objects, Moves)] = &[
    ("beetlelair", &[(1, 8)], Moves::Scrolls(0.01, 0.003)),
    ("beetlelair", &[(25, 38), (70, 81)], Moves::Scrolls(0.0, 0.005)),
    ("beetlelair", &[(14, 19), (25, 38), (80, 81)], Moves::Faces),
    ("beetlelair", &[(95, 95)], Moves::Scrolls(0.0005, 0.0)),
    ("beetlelair", &[(300, 300)], Moves::Pulses(30, 50, 6.0)),
    ("beetlelair", &[(60, 60)], Moves::Pulses(30, 60, 3.0)),
    ("skytemple", &[(1061, 1062)], Moves::Waves),
    ("kuatanpalace", &[(1001, 1001)], Moves::Waves),
    ("netherbelly", &[(1021, 1022)], Moves::Scrolls(0.0015, 0.0)),
    ("skytemple", &[(20, 31)], Moves::Faces),
    ("skytemple", &[(18, 18), (300, 303)], Moves::Pulses(30, 50, 6.0)),
    ("courtyard", &[(31, 32)], Moves::Faces),
    ("darkprison", &[(35, 38)], Moves::Faces),
    ("darkprison", &[(100, 103)], Moves::Pulses(30, 50, 6.0)),
    ("fortress", &[(6, 17)], Moves::Faces),
    ("fortress", &[(3, 4)], Moves::Scrolls(0.0, 0.033)),
    ("fortress", &[(110, 112), (150, 150), (160, 164)], Moves::Scrolls(0.005, 0.005)),
    ("fortress", &[(402, 405)], Moves::Scrolls(0.0005, 0.0005)),
    ("fortress", &[(406, 409)], Moves::Scrolls(-0.003, 0.003)),
    ("dragonmountain", &[(20, 29), (110, 111)], Moves::Faces),
    ("dragonmountain", &[(1, 2)], Moves::Scrolls(0.0, -0.004)),
    ("dragonmountain", &[(31, 31)], Moves::Pulses(30, 50, 6.0)),
    ("hellsfoundry", &[(20, 21)], Moves::Drives(0.017465)),
    ("hellsfoundry", &[(28, 28)], Moves::Pours),
    ("hellsfoundry", &[(28, 28)], Moves::Scrolls(0.005, 0.0)),
    ("hellsfoundry", &[(143, 145)], Moves::Scrolls(0.00175, 0.0)),
    ("hellsfoundry", &[(141, 141)], Moves::Scrolls(0.0025, 0.0)),
    ("hellsfoundry", &[(142, 142)], Moves::Scrolls(0.0015, 0.0)),
    ("kangtomb", &[(11, 11)], Moves::Faces),
    ("kangtomb", &[(12, 12)], Moves::Scrolls(0.0, 0.005)),
    ("kangtomb", &[(103, 103)], Moves::Pulses(30, 50, 6.0)),
    ("kuatanpalace", &[(1, 6), (11, 20)], Moves::Faces),
    ("kuatanpalace", &[(7, 7)], Moves::Turns(0.0, 0.0005, 0.0)),
    ("kuatanpalace", &[(8, 8)], Moves::Turns(0.0, -0.00025, 0.0)),
    ("kuatanpalace", &[(140, 140), (142, 142)], Moves::Scrolls(0.0008, 0.0)),
    ("kuatanpalace", &[(141, 141)], Moves::Scrolls(0.001, 0.0)),
    ("kuatanpalace", &[(143, 143)], Moves::Scrolls(0.0009, 0.0)),
    ("lostwarriors", &[(10, 17)], Moves::Faces),
    ("lostwarriors", &[(76, 76)], Moves::Pulses(30, 50, 6.0)),
    ("lower_mines", &[(20, 22), (24, 25), (81, 83)], Moves::Turns(-0.05, 0.0, 0.0)),
    ("lower_mines", &[(75, 75)], Moves::Pulses(30, 50, 6.0)),
    ("netherbelly", &[(1, 10)], Moves::Faces),
    ("netherbelly", &[(11, 11)], Moves::Scrolls(0.0, 0.001)),
    ("netherbelly", &[(12, 12)], Moves::Scrolls(0.0, 0.003)),
    ("netherbelly", &[(100, 100)], Moves::Pulses(30, 50, 6.0)),
    ("portal", &[(31, 32), (60, 60), (62, 62)], Moves::Faces),
    ("portal", &[(60, 60)], Moves::Burns(0.15)),
    ("portal", &[(40, 40)], Moves::Scrolls(-0.003, -0.002)),
    ("portal", &[(42, 42)], Moves::Scrolls(0.0, 0.0015)),
    ("reddragon", &[(71, 76)], Moves::Faces),
    ("reddragon", &[(77, 82)], Moves::Scrolls(0.0, 0.003)),
    ("reddragon", &[(14, 14)], Moves::Scrolls(0.02, 0.0)),
    ("reddragon", &[(15, 17)], Moves::Turns(0.0, 0.02, 0.0)),
    ("reddragon", &[(1, 1)], Moves::Scrolls(0.00035, 0.0)),
    ("reddragon", &[(125, 127)], Moves::Turns(0.0, -0.019992, 0.0)),
    ("reddragon", &[(128, 130)], Moves::Turns(0.0, 0.01, 0.0)),
    ("slaughterhouse", &[(1, 1)], Moves::Grinds(1.0)),
    ("slaughterhouse", &[(2, 2)], Moves::Grinds(-1.0)),
    ("slaughterhouse", &[(10, 10)], Moves::Turns(0.0, 0.0, -0.03)),
    ("slaughterhouse", &[(11, 11)], Moves::Turns(0.0, 0.0, 0.03)),
    ("slaughterhouse", &[(21, 21)], Moves::Pulses(30, 50, 6.0)),
    ("slaughterhouse", &[(5, 5)], Moves::Scrolls(0.0, 0.001)),
    ("slaughterhouse", &[(6, 6)], Moves::Scrolls(0.0, -0.04)),
    ("slaughterhouse", &[(50, 73), (76, 88)], Moves::Faces),
    ("yinyang", &[(90, 96), (99, 102)], Moves::Faces),
    ("dka", &[(15, 15)], Moves::Turns(0.0, 0.03, 0.0)),
];

/// Where the Pit has its blades, of which the arena's file has one piece, and who lies on them.
const BODIES: [[[f32; 3]; 4]; 3] = [
    [[-4.65, -24.5, 20.287], [23.55, -24.5, -10.713], [-20.79, -25.04, 2.7], [-16.72, -25.5, 6.67]],
    [[-26.7, -25.5, -10.5], [15.5, -25.5, 5.], [-20.757, -25.12, -1.153], [-16.39, -25.46, -1.7]],
    [[-10.8, -24.5, -16.7], [21.5, -24.5, -28.], [-24.9, -25.386, 2.76], [-14.74, -23.94, 1.03]],
];

/// The file of an object's frames, and how many it has: all fires are the same, but the portal has lightning.
pub fn frames(arena: &str, object: Option<u32>) -> (&'static str, u32) {
    if arena == "portal" && object == Some(60) { ("portal/pt_bolt", 4) } else { ("gameart/singlefire", 16) }
}

/// Where the script puts an object that the disc has elsewhere, and its turn: the island's boat, out in the bay.
pub fn put(arena: &str, object: u32) -> Option<(Vec3, f32)> {
    (arena == "yinyang" && object == 180).then_some((Vec3::new(16., -0.5, 53.), 5.6))
}

/// The places of an object that the script puts up more than once, or none.
pub fn copies(arena: &str, object: u32) -> Vec<[f32; 3]> {
    match (arena, object) {
        ("thepit", 30) => {
            (0..24).map(|n| [-33.85 + 14.1 * (n / 4) as f32, -25.015, -23.963 + 15.5 * (n % 4) as f32]).collect()
        }
        ("beetlelair", crate::swarm::BEETLE) => vec![[0.; 3]; crate::swarm::ALL],
        ("thepit", 31..=33) => BODIES[object as usize - 31].to_vec(),
        _ => vec![],
    }
}

/// The island's two faces: what is there only by day, and only by night.
const DAY: Objects = &[(82, 88), (101, 102), (151, 151), (153, 153), (155, 155), (170, 170), (180, 180)];
const NIGHT: Objects = &[(6, 6), (90, 97), (99, 100), (171, 172), (185, 186), (190, 190)];

/// Whether an object is there only by night, or only by day.
pub fn night(arena: &str, object: u32) -> Option<bool> {
    if arena != "yinyang" {
        return None;
    }
    among(NIGHT, object).then_some(true).or(among(DAY, object).then_some(false))
}

/// The picture that the script gives an object by night.
pub fn dark(arena: &str, object: u32) -> Option<&'static str> {
    if arena != "yinyang" {
        return None;
    }
    Some(match object {
        2 | 3 | 215 | 216 => "yy_b_sand",
        1 => "yy_b_water",
        4 => "yy_b_wetsand",
        5 => "yy_b_dock",
        232 => "yy_b_dockpost",
        7 | 8 => "yy_b_statuehead",
        55..=58 => "yy_b_grassoverlay",
        202 | 203 => "yy_b_statue",
        240 | 241 => "yy_b_gold",
        206 => "yy_b_gong",
        207 => "yy_b_torii01",
        208 => "yy_b_torii02",
        209 => "yy_b_torii_pilar",
        210 => "yy_b_sky01",
        211 => "yy_b_sky02",
        212 => "yy_b_sky03",
        213 => "yy_b_sky04",
        225..=231 => "yy_b_rocks",
        _ => return None,
    })
}

fn among(objects: Objects, n: u32) -> bool {
    objects.iter().any(|(a, b)| (*a..=*b).contains(&n))
}

pub fn hidden(arena: &str, level: usize, object: u32) -> bool {
    let line = HIDDEN.iter().rfind(|h| h.0 == arena && h.1 <= level);
    line.is_some_and(|h| among(h.2, object))
}

pub fn moves(arena: &str, object: u32) -> impl Iterator<Item = Moves> {
    let burns = FIRES.iter().any(|f| f.0 == arena && among(f.1, object));
    let moves = MOVING.iter().filter(move |m| m.0 == arena && among(m.1, object)).map(|m| m.2);
    moves.chain(burns.then_some(Moves::Burns(0.3)))
}

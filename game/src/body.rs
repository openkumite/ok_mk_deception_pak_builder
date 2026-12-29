//! What of a fighter is solid: round limbs between the joints, as thick as their own model.
use glam::{Mat4, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::ModelData;

/// The left side's limbs come before the right's.
const JOINTS: [&str; 16] = [
    "bone_1000",
    "bone_1006",
    "bone_100d",
    "bone_1010",
    "bone_1012",
    "bone_1014",
    "bone_1018",
    "bone_1013",
    "bone_1015",
    "bone_1019",
    "bone_1001",
    "bone_1004",
    "bone_1007",
    "bone_1002",
    "bone_1005",
    "bone_1008",
];
/// Three of the trunk and the shoulders, two of each arm, two of each leg.
const LIMBS: [(usize, usize); 12] =
    [(0, 1), (1, 2), (2, 3), (4, 7), (4, 5), (5, 6), (7, 8), (8, 9), (10, 11), (11, 12), (13, 14), (14, 15)];
const TRUNK: u16 = 0xf;
const ARMS: u16 = 0xf0;
/// Guards and fists may cross. Trunks and legs may not.
pub const STANDING: u16 = 0xfff & !ARMS;
/// A blow has to get through: nothing but the trunk stands in its way.
pub const STRIKING: u16 = TRUNK;

pub type Pose = [Vec3; 16];
pub type Size = [f32; 12];

pub struct Body {
    /// The joints among the skin's, and where they are in the bind pose.
    joints: [(usize, Vec3); 16],
    pub size: Size,
}

impl Body {
    pub fn new(m: &ModelData) -> Option<Self> {
        let mut joints = [(0, Vec3::ZERO); 16];
        for (slot, name) in joints.iter_mut().zip(JOINTS) {
            let j = m.joints.iter().position(|&n| m.nodes[n].name == name)?;
            *slot = (j, m.inverse_bind[j].inverse().w_axis.truncate());
        }
        // The head's joint is under the skull.
        joints[3].1 += Vec3::new(0., 0.09, 0.02);
        let rest = joints.map(|j| j.1);
        let mut far = [const { vec![] }; 12];
        for v in &m.vertices {
            let p = Vec3::from(v.pos);
            let away = LIMBS.map(|(a, b)| between([rest[a], rest[b]], [p, p]).length());
            if let Some(near) = (0..12).min_by(|a, b| away[*a].total_cmp(&away[*b])) {
                far[near].push(away[near]);
            }
        }
        let size = far.map(|mut far| {
            far.sort_by(f32::total_cmp);
            far.get(far.len() * 7 / 10).copied().unwrap_or(0.).clamp(0.04, 0.24)
        });
        Some(Self { joints, size })
    }

    /// The joints in the world, of the skin's matrices.
    pub fn pose(&self, bones: &[Mat4], place: Mat4) -> Pose {
        self.joints.map(|(j, rest)| (place * bones[j]).transform_point3(rest))
    }
}

/// From the first line to the second, where they are nearest.
fn between([a, b]: [Vec3; 2], [c, d]: [Vec3; 2]) -> Vec3 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv) = (u.dot(u).max(1e-9), v.dot(v).max(1e-9), u.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
    let turn = uu * vv - uv * uv;
    let s = if turn > 1e-9 { ((uv * vw - uw * vv) / turn).clamp(0., 1.) } else { 0. };
    let t = ((uv * s + vw) / vv).clamp(0., 1.);
    let s = ((uv * t - uw) / uu).clamp(0., 1.);
    c + v * t - a - u * s
}

/// How far the second has to go this way over the floor to touch the first no more, `room` apart. Each: joints,
/// sizes, and which limbs are solid.
pub fn overlap(a: (&Pose, &Size, u16), b: (&Pose, &Size, u16), way: Vec2, room: f32) -> f32 {
    let way = Vec3::new(way.x, 0., way.y);
    let mut slide = 0f32;
    // Other places touch once they have moved: again.
    for _ in 0..3 {
        let mut more = 0f32;
        for (i, (p, q)) in LIMBS.into_iter().enumerate().filter(|(i, _)| a.2 >> i & 1 != 0) {
            for (j, (r, s)) in LIMBS.into_iter().enumerate().filter(|(j, _)| b.2 >> j & 1 != 0) {
                let arm = |k: usize| ARMS >> k & 1 != 0;
                let trunk = |k: usize| TRUNK >> k & 1 != 0;
                if arm(i) && !trunk(j) || arm(j) && !trunk(i) {
                    continue;
                }
                let gap = between([a.0[p], a.0[q]], [b.0[r] + way * slide, b.0[s] + way * slide]);
                let need = a.1[i] + b.1[j] + room;
                let along = gap.dot(way);
                let aside = gap.length_squared() - along * along;
                if gap.length_squared() < need * need {
                    more = more.max((need * need - aside).max(0.).sqrt() - along);
                }
            }
        }
        slide += more;
        if more < 0.002 {
            break;
        }
    }
    slide
}

#[test]
fn bodies_stand_apart_by_their_limbs() {
    let up = |x: f32| [0.9, 1.2, 1.4, 1.6].map(|y| Vec3::new(x, y, 0.));
    let pose = |x: f32| {
        let mut p = [Vec3::new(x, 1., 0.); 16];
        p[..4].copy_from_slice(&up(x));
        p
    };
    let size = [0.15; 12];
    let slide = |x: f32, y: f32| {
        let mut b = pose(x);
        b.iter_mut().for_each(|p| p.y += y);
        overlap((&pose(0.), &size, TRUNK), (&b, &size, TRUNK), Vec2::X, 0.)
    };
    assert!((slide(0.1, 0.) - 0.2).abs() < 0.01, "{}", slide(0.1, 0.));
    assert_eq!((slide(0.31, 0.), slide(0., 2.)), (0., 0.), "beside and over it");
    // A hand held out keeps the other's trunk away, not the other's hand.
    let mut a = pose(0.);
    (a[5], a[6]) = (Vec3::new(0.3, 1.2, 0.), Vec3::new(0.6, 1.2, 0.));
    let far = |solid| overlap((&a, &size, 0xfff), (&pose(0.7), &size, solid), Vec2::X, 0.);
    assert!((far(TRUNK) - 0.2).abs() < 0.01 && far(0x20) == 0.);
}

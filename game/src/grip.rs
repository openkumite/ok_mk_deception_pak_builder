//! Place the separate weapon meshes on the animated hands. Bind-space
//! measurements also drive reach sampling for the third style.
use glam::{Mat4, Quat, Vec3};
use kumite_assets::console::formats::gltf_model::ModelData;
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
pub enum Mount {
    Hand(bool),
    Forearm(bool),
    Staff(f32),
}

impl Mount {
    pub fn for_fighter(id: &str) -> Vec<Self> {
        match id {
            "baraka" | "cassius" => vec![Self::Forearm(false), Self::Forearm(true)],
            "kabal" | "kira" | "kobra" | "mileena" | "nightwolf" | "tanya" => vec![Self::Hand(false), Self::Hand(true)],
            "raiden" | "jade" => vec![Self::Staff(1.05)],
            "boraicho" => vec![Self::Staff(0.73)],
            "hotaru" | "sindel" => vec![Self::Staff(0.12)],
            "kenshi" | "shujinko" => vec![Self::Staff(-0.06)],
            _ => vec![Self::Hand(false)],
        }
    }

    pub fn transform(self, [right, left]: [Mat4; 2]) -> Mat4 {
        let palms = [
            right * Mat4::from_translation(Vec3::new(-0.085, -0.022, 0.)),
            left * Mat4::from_translation(Vec3::new(0.085, -0.022, 0.)),
        ];
        match self {
            Self::Hand(second) => palms[usize::from(second)],
            Self::Forearm(second) => {
                let hand = palms[usize::from(second)];
                hand * Mat4::from_rotation_y(if second { FRAC_PI_2 } else { -FRAC_PI_2 })
            }
            Self::Staff(offset) => {
                let [a, b] = palms.map(|m| m.w_axis.truncate());
                let axis = (b - a).normalize_or(right.z_axis.truncate());
                let twist = Quat::from_rotation_arc(right.z_axis.truncate(), axis);
                let mut pose = Mat4::from_quat(twist) * right;
                pose.w_axis = ((a + b) * 0.5 - axis * offset).extend(1.);
                pose
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Grip {
    pub mount: Mount,
    pub hands: [usize; 2],
    pub tip: Vec3,
}

impl Grip {
    pub fn new(model: &ModelData, weapon: &ModelData, id: &str, mount: Mount) -> Option<Self> {
        let joint = |name: &str| model.joints.iter().position(|&n| model.nodes[n].name == name);
        let hands = [joint("bone_1019")?, joint("bone_1018")?];
        let tip = weapon
            .vertices
            .iter()
            .map(|v| Vec3::from(v.pos))
            .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
        let tip = Self::align(id).transform_point3(tip);
        Some(Self { mount, hands, tip })
    }

    pub fn align(id: &str) -> Mat4 {
        match id {
            "baraka" => Mat4::from_rotation_y(FRAC_PI_2) * Mat4::from_scale(Vec3::splat(0.69)),
            "mileena" | "liukang" => Mat4::from_translation(Vec3::new(0., 0., -0.11)),
            _ => Mat4::IDENTITY,
        }
    }
}

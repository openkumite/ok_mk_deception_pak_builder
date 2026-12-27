//! Preserve the style group order from the GLB. The general purpose glTF loader
//! indexes clips by name, which loses the distinction between martial arts.
use crate::spar::{AIR_PUNCH, CAST, GRAB, LOW_KICK, LUNGE, Motion, Player, ROUNDHOUSE, SPIN, STRIKES, Special, Style};
use glam::{Mat4, Quat, Vec3};
use kumite_assets::console::formats::gltf_model::{self as gltf, ModelData, Track};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Index {
    animations: Vec<Animation>,
}
#[derive(Deserialize)]
struct Animation {
    name: String,
}

fn groups(bytes: &[u8]) -> Option<[Vec<String>; 3]> {
    let len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let list: Index = serde_json::from_slice(bytes.get(20..20 + len)?).ok()?;
    let mut styles = [vec![], vec![], vec![]];
    let mut count = 0;
    for a in list.animations {
        if a.name.starts_with("STANCE__") {
            count += 1;
        }
        if count > 3 {
            break;
        }
        if count > 0 {
            styles[count - 1].push(a.name);
        }
    }
    Some(styles)
}

const COMMON: &[&str] = &[
    "REACT1",
    "DASH_FORWARD_1",
    "DASH_BACK",
    "BIGREACT7",
    "FACE1A",
    "GUT1A",
    "GETUP_BACK_6",
    "BLOCK_A_LOOP",
    "DUCK_BLOCK_LOOP",
    "COMBO_BREAKER",
    "FT_DAZE_2",
    "AIR_KICK_1",
    "AIR_PUNCH_1",
    "GENERIC_THROW_REACH",
    "THROWER",
    "THROWEE",
];

// Shared clips were exported with a reference skeleton. Remap each channel
// by bone name, as the skin indices differ even between alternate costumes.
pub fn prepare(bytes: &[u8], model: &mut ModelData, common: &ModelData) -> Moves {
    let mut moves = Moves { groups: groups(bytes).unwrap_or_default(), ..Moves::default() };
    let names: HashMap<_, _> = model.nodes.iter().enumerate().map(|(i, n)| (n.name.as_str(), i)).collect();
    for (name, clip) in &common.clips {
        if let Some((tag, _)) = name.split_once("__")
            && COMMON.contains(&tag)
        {
            let mut c = clip.clone();
            c.channels.retain_mut(|ch| {
                if let Some(&index) = names.get(common.nodes[ch.node].name.as_str()) {
                    ch.node = index;
                    true
                } else {
                    false
                }
            });
            model.clips.insert(format!("SHARED_{tag}"), c);
        }
    }
    moves.joint = vec![None; model.nodes.len()];
    for (i, &n) in model.joints.iter().enumerate() {
        moves.joint[n] = Some(i);
    }
    moves.measure(model, &[]);
    moves
}

pub struct Moves {
    pub styles: [Style; 3],
    peak: [[f32; 16]; 3],
    groups: [Vec<String>; 3],
    joint: Vec<Option<usize>>,
}

impl Default for Moves {
    fn default() -> Self {
        Self { styles: [STRIKES; 3], peak: [[0.; 16]; 3], groups: Default::default(), joint: vec![] }
    }
}

type Locals = Vec<(Option<Quat>, Option<Vec3>)>;

impl Moves {
    // The GLBs contain poses, but no contact markers. Measure the first
    // extension of the fists or toes relative to the animated pelvis. This
    // keeps a style's attack timing, reach and hit pose tied to the same clip.
    pub fn measure(&mut self, model: &ModelData, grips: &[crate::grip::Grip]) {
        let mut list: Vec<_> = model.clips.keys().cloned().collect();
        list.sort();
        if list.is_empty() {
            return;
        }
        let node = |name: &str| model.nodes.iter().position(|n| n.name == name);
        let Some(root) = node("bone_1000") else { return };
        let hands = [node("bone_101c"), node("bone_101d")];
        let feet = [node("bone_100a"), node("bone_100b")];
        for style in if grips.is_empty() { 0..2 } else { 2..3 } {
            for (i, base) in STRIKES.into_iter().enumerate() {
                if matches!(i, 6 | 7 | CAST | GRAB | AIR_PUNCH) {
                    continue;
                }
                let name = self.clip(&list, Motion::Strike(i), style, Special::Rush);
                if !name.starts_with("ATTACK") && !name.starts_with("DUCK_ATTACK") {
                    continue;
                }
                let clip = &model.clips[name];
                let armed = style == 2 && !name.contains("KICK");
                let kick = !armed && matches!(i, 2 | 5 | ROUNDHOUSE | LOW_KICK | SPIN);
                let limbs = if kick { feet } else { hands };
                let mut best = (0., 0.);
                for step in 3..=17 {
                    let fraction = step as f32 / 26.;
                    let pose = gltf::pose_globals(model, Some(clip), clip.duration * fraction, false);
                    if armed {
                        for grip in grips {
                            let hands = grip.hands.map(|j| pose[model.joints[j]]);
                            let tip = grip.mount.transform(hands).transform_point3(grip.tip);
                            let extension = tip.z - pose[root].w_axis.z;
                            if extension > best.0 {
                                best = (extension, fraction);
                            }
                        }
                    }
                    for limb in limbs.into_iter().flatten() {
                        let extension = pose[limb].w_axis.z - pose[root].w_axis.z;
                        if extension > best.0 {
                            best = (extension, fraction);
                        }
                    }
                }
                if best.0 < 0.20 {
                    continue;
                }
                let duration = (clip.duration * 30.).round() as u32;
                let mut stats = base;
                stats.duration = duration.clamp(base.duration.saturating_sub(6), base.duration + 6);
                stats.contact = (stats.duration as f32 * best.1).round() as u32;
                stats.contact = stats.contact.clamp(base.contact - 3, base.contact + 4);
                // Include the target's body radius and the glove/boot.
                stats.reach = ((best.0 * 1000.) as i32 + 335).clamp(base.reach - 165, base.reach + 95);
                if armed {
                    stats.reach = ((best.0 * 1000.) as i32 + 295).clamp(base.reach + 110, 2220);
                    stats.duration = duration.clamp(base.duration, base.duration + 16);
                    stats.contact = (stats.duration as f32 * best.1).round() as u32;
                    stats.contact = stats.contact.clamp(base.contact, base.contact + 10);
                }
                self.styles[style][i] = stats;
                self.peak[style][i] = best.1;
            }
        }
    }

    pub fn weapon_ready(&self) -> bool {
        self.groups[2].iter().any(|name| name.starts_with("ATTACK"))
    }

    fn clip<'a>(&'a self, list: &'a [String], motion: Motion, style: usize, special: Special) -> &'a str {
        let order = &self.groups[style];
        let find = |prefix: &str| order.iter().chain(list).find(|s| s.starts_with(prefix)).map(String::as_str);
        let attack = |kind: &str, index: usize| {
            order.iter().filter(|s| s.starts_with("ATTACK") && s.contains(kind)).nth(index).map(String::as_str)
        };
        let fixed = match motion {
            Motion::Idle => "STANCE__",
            Motion::Forward => "WALK_FORWARD__",
            Motion::Back => "WALK_BACKWARD__",
            Motion::Circle(-1) => "WALK_LEFT__",
            Motion::Circle(_) => "WALK_RIGHT__",
            Motion::Throw => "SHARED_THROWER",
            Motion::Thrown => "SHARED_THROWEE",
            Motion::Dash(-1) => "SHARED_DASH_BACK",
            Motion::Dash(_) => "SHARED_DASH_FORWARD_1",
            Motion::Guard if style == 2 => "WEAPON_BLOCK_LOOP__",
            Motion::LowGuard if style == 2 => "WEAPON_DUCK_BLOCK_LOOP__",
            Motion::Guard => "SHARED_BLOCK_A_LOOP",
            Motion::LowGuard => "SHARED_DUCK_BLOCK_LOOP",
            Motion::Crouch => "DUCK_STANCE__",
            Motion::Jump => "JUMP_UP__",
            Motion::Hit => "SHARED_FACE1A",
            Motion::BodyHit => "SHARED_GUT1A",
            Motion::Fall => "SHARED_REACT1",
            Motion::Launch => "SHARED_BIGREACT7",
            Motion::Rise => "SHARED_GETUP_BACK_6",
            Motion::Stagger | Motion::Frozen => "SHARED_FT_DAZE_2",
            Motion::Breaker => "SHARED_COMBO_BREAKER",
            Motion::Win => "VICTORY_INTO__",
            Motion::Victory => "VICTORY_LOOP__",
            Motion::Strike(0) if style == 2 => "ATTACK1__",
            Motion::Strike(1) if style == 2 => "ATTACK2__",
            Motion::Strike(9) if style == 2 => "ATTACK3__",
            Motion::Strike(LUNGE) if style == 2 => "ATTACK4__",
            Motion::Strike(SPIN) if style == 2 => "ATTACK5__",
            Motion::Strike(i) => match i {
                0 => attack("PUNCH", 0).unwrap_or("ATTACK1__"),
                1 => attack("PUNCH", 1).unwrap_or("ATTACK2__"),
                2 => attack("KICK", 0).unwrap_or("ATTACK3__"),
                3 => "DUCK_ATTACK1__",
                4 => "DUCK_ATTACK2__",
                5 => attack("SWEEP", 0).unwrap_or("DUCK_ATTACK4__"),
                6 => "SHARED_AIR_KICK_1",
                7 => attack("KICK", 1).unwrap_or("ATTACK4__"),
                ROUNDHOUSE => attack("KICK", 1).unwrap_or("ATTACK4__"),
                LOW_KICK => "DUCK_ATTACK3__",
                GRAB => "SHARED_GENERIC_THROW_REACH",
                LUNGE => attack("PUNCH", 2).or_else(|| attack("AXE", 0)).unwrap_or("ATTACK2__"),
                SPIN => attack("KICK", 3).or_else(|| attack("KICK", 2)).unwrap_or("ATTACK4__"),
                AIR_PUNCH => "SHARED_AIR_PUNCH_1",
                CAST if special == Special::Ice => "CHAR_ANI_8__",
                CAST => "CHAR_ANI_1__",
                _ => attack("PUNCH", 2).unwrap_or("ATTACK2__"),
            },
        };
        // An exact match handles clip names returned by attack(), including
        // names which repeat in multiple groups.
        find(fixed).or_else(|| find("STANCE__")).unwrap_or(&list[0])
    }

    fn sample(
        &self,
        model: &ModelData,
        list: &[String],
        p: Player,
        (motion, frame, style): (Motion, u32, usize),
    ) -> Locals {
        let custom = match (motion, p.special) {
            (Motion::Strike(CAST), Special::Spear) if frame >= 31 => Some(3),
            (Motion::Strike(CAST), Special::Bolt(n)) | (Motion::Strike(7), Special::Charge(n)) => Some(n),
            (Motion::Strike(7), Special::Fly) => Some(if frame < 9 {
                7
            } else if frame < 27 {
                8
            } else {
                9
            }),
            (Motion::Strike(7), Special::Roll) => Some(if frame < 9 {
                1
            } else if frame < 27 {
                2
            } else {
                3
            }),
            _ => None,
        };
        let signature = custom
            .and_then(|n| {
                let prefix = format!("CHAR_ANI_{n}__");
                list.iter().find(|name| name.starts_with(&prefix))
            })
            .or_else(|| {
                if !matches!(motion, Motion::Win | Motion::Victory) {
                    return None;
                }
                list.iter().find(|name| {
                    name.starts_with("CHAR_ANI_")
                        && (name.contains("__V_") || name.contains("__DK_VICTORY"))
                        && name.contains("LOOP") == (motion == Motion::Victory)
                })
            });
        let clip = &model.clips[signature.map_or_else(|| self.clip(list, motion, style, p.special), String::as_str)];
        let dur = clip.duration.max(0.001);
        let mut t = Player::fraction(motion, frame).map_or((frame as f32 / 60.) % dur, |x| x * dur);
        if let Motion::Strike(i) = motion {
            let stats = self.styles[style][i];
            let peak = self.peak[style][i];
            let phase = if peak == 0. {
                frame as f32 / stats.duration as f32
            } else if frame <= stats.contact {
                peak * frame as f32 / stats.contact as f32
            } else {
                peak + (1. - peak) * (frame - stats.contact) as f32 / (stats.duration - stats.contact) as f32
            };
            t = dur * phase.min(1.);
        }
        // Use the stride length from the root track. The simulation owns
        // world translation, so scaling the cycle keeps planted feet still.
        if matches!(motion, Motion::Forward | Motion::Back | Motion::Circle(_))
            && let Some((a, b)) = clip.channels.iter().find_map(|ch| match &ch.track {
                Track::T(v) => Some((*v.first()?, *v.last()?)),
                _ => None,
            })
        {
            let stride = (b - a).length().clamp(0.65, 3.5);
            t = (frame as f32 * p.step_speed * 0.001 / stride).fract() * dur;
        }
        if p.hp == 0 && matches!(motion, Motion::Fall | Motion::Launch) {
            t = t.min(0.78 * dur);
        }
        if motion == Motion::Strike(7) && matches!(p.special, Special::Fly | Special::Roll) {
            t = dur
                * if frame < 9 {
                    frame as f32 / 9.
                } else if frame < 27 {
                    (frame - 9) as f32 / 18.
                } else {
                    (frame - 27) as f32 / 19.
                };
        }
        if motion == Motion::Frozen {
            t = 0.;
        }
        if motion == Motion::Jump {
            t *= 0.62;
        }
        if motion == Motion::Strike(CAST) && p.special == Special::Spear {
            t = if frame < 31 {
                (frame as f32 / 20.).min(0.83) * dur
            } else {
                ((frame - 31) as f32 / 17.).min(1.) * dur
            };
        }
        let mut result = vec![(None, None); model.joints.len()];
        for ch in &clip.channels {
            let Some(index) = self.joint[ch.node] else { continue };
            let (a, b, u) = gltf::sample_index(&ch.times, t);
            match &ch.track {
                Track::T(v) => {
                    let mut root = v[a].lerp(v[b], u);
                    let offset = root - v[0];
                    let drift = offset - (*v.last().unwrap_or(&v[0]) - v[0]) * (t / dur);
                    let shift = match motion {
                        Motion::Idle | Motion::Crouch => offset * 0.54,
                        Motion::Forward | Motion::Back | Motion::Circle(_) => drift,
                        Motion::Throw => offset,
                        Motion::Thrown => Vec3::new(
                            offset.x,
                            0.,
                            (offset.z - (frame as f32 - 15.).clamp(0., 32.) * 0.088).clamp(-0.53, 0.35),
                        ),
                        Motion::Strike(i) if !matches!(i, 6 | 7 | CAST | AIR_PUNCH) => drift * 0.33,
                        _ => Vec3::ZERO,
                    };
                    root.x = shift.x.clamp(-0.36, 0.36);
                    root.z = shift.z.clamp(-0.53, 0.53);
                    if matches!(motion, Motion::Jump | Motion::Strike(6 | AIR_PUNCH)) {
                        root.y = 1.;
                    }
                    result[index].1 = Some(root);
                }
                Track::R(v) => result[index].0 = Some(v[a].slerp(v[b], u)),
                Track::S(_) => {}
            }
        }
        result
    }

    pub fn bones(&self, model: &ModelData, list: &[String], p: Player) -> Vec<Mat4> {
        let mut now = self.sample(model, list, p, (p.motion, p.frame, p.style));
        let blend =
            if matches!(p.motion, Motion::Hit | Motion::BodyHit | Motion::Fall | Motion::Launch | Motion::Strike(_)) {
                3
            } else {
                6
            };
        if p.frame < blend {
            let prev = self.sample(model, list, p, p.previous);
            let u = (p.frame + 1) as f32 / (blend + 1) as f32;
            for (i, ((r, t), (old_r, old_t))) in now.iter_mut().zip(prev).enumerate() {
                let rest = &model.nodes[model.joints[i]];
                if old_r.is_some() || r.is_some() {
                    *r = Some(old_r.unwrap_or(rest.r).slerp(r.unwrap_or(rest.r), u));
                }
                if let (Some(a), Some(b)) = (old_t, *t) {
                    *t = Some(a.lerp(b, u));
                }
            }
        }
        gltf::pose_locals_scaled(model, &now, &gltf::Shape::default())
    }
}

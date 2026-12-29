//! The arenas as the disc has them, made fit to fight in, for this game and for others.
use glam::{Quat, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self, ModelData};
use kumite_sdk::scene::Vertex;

/// What the program places, or shows only at times. It takes the same space as the ring.
fn loose(name: &str, count: u32) -> bool {
    ["kon_z_", "dka_artifact", "yy_b_", "dka_claw", "zone_"].iter().any(|s| name.starts_with(s))
        || name.contains("_mrbl_")
        || matches!(
            name,
            "bl_beetle"
                | "bl_hole2"
                | "bl_thoraxe"
                | "good_warning"
                | "bad_warning"
                | "dka_gem"
                | "cy_shadow"
                | "cp_bladed"
                | "yy_g_boat"
                | "st_bolt"
                | "st_electric"
                | "warhammer"
        )
        || name == "lm_rock1" && count < 150
}

// Loose props and traps are stored in the stage mesh at the origin until the game places them.
// Clear unplaced objects from the playable disc for every camera bearing.
fn obscures_ring(triangle: [Vec3; 3]) -> bool {
    let [a, b, c] = triangle;
    let min = a.min(b).min(c);
    let max = a.max(b).max(c);
    let nearest = Vec2::new(min.x.max(0.) + max.x.min(0.), min.z.max(0.) + max.z.min(0.));
    min.y < 3.1 && max.y > 0.075 && nearest.length_squared() < 5.15_f32.powi(2)
}

/// The console doubles the light baked into its scenery, where the converted colours stop at one. The dark stages
/// get it back here, by how dark they are about the ring.
fn expose(models: &mut [ModelData]) {
    let still = models.iter().filter(|m| m.joints.is_empty());
    let near = still.flat_map(|m| &m.vertices).filter(|v| Vec3::from(v.pos).length_squared() < 15f32.powi(2));
    let (sum, count) = near.fold((0., 0.), |(sum, n), v| (sum + light(v.color), n + 1.));
    // Twice the light is four times the squared value kept here.
    let gain = (0.62 / (sum / f32::max(count, 1.)).max(0.01)).clamp(1., 1.9).powi(2);
    for v in models.iter_mut().filter(|m| m.joints.is_empty()).flat_map(|m| &mut m.vertices) {
        // Pure white is no baked light at all: skies, fires and glass.
        if v.color[..3] != [1.; 3] {
            for c in &mut v.color[..3] {
                *c = (*c * gain).min(1.7);
            }
        }
    }
}

fn light([r, g, b, _]: [f32; 4]) -> f32 {
    (r.max(0.).sqrt() + g.max(0.).sqrt() + b.max(0.).sqrt()) / 3.
}

/// Puts the ring of an arena at the origin, in the light it has on the console, with nothing in the way. Gives the
/// triangles of its floor.
pub fn tidy(id: &str, models: &mut [ModelData]) -> Vec<[Vec3; 3]> {
    expose(models);
    let place = match id {
        // The sand platform in Lost Warriors sits above the lower level.
        "lostwarriors" => Vec3::Y * -21.69,
        // In Beetle Lair the glass case marks the centre of the room.
        // The starting positions sit on the near side of the case.
        "beetlelair" => Vec3::new(1., 0., -8.2),
        _ => Vec3::ZERO,
    };
    let mut floor = vec![];
    for model in models {
        model.vertices.iter_mut().for_each(|v| v.pos = (Vec3::from(v.pos) + place).into());
        // Where their joints have them.
        let mut stands: Vec<Vec3> = model.vertices.iter().map(|v| v.pos.into()).collect();
        if !model.joints.is_empty() {
            let bones = gltf_model::pose(model, None, 0., false);
            for (at, v) in stands.iter_mut().zip(&model.vertices) {
                let parts = v.joints.iter().zip(v.weights).filter(|(_, w)| *w > 0.);
                *at = parts.map(|(j, w)| bones[*j as usize].transform_point3(*at) * w).sum();
            }
        }
        let (all, mut kept) = (std::mem::take(&mut model.indices), vec![]);
        for p in &mut model.prims {
            let name = p.texture.and_then(|i| model.images.get(i)).map_or("", |t| t.name.as_str());
            let first = p.first_index as usize;
            let indices = all.get(first..first + p.count as usize).unwrap_or_default();
            let from = kept.len();
            if let (Some(&low), Some(&high), false) = (indices.iter().min(), indices.iter().max(), loose(name, p.count))
            {
                let range = low as usize..high as usize + 1;
                let points = &stands[range.clone()];
                // A prop the disc leaves at the origin goes as a whole, with what of it lies on the floor.
                let wide = points.iter().map(|v| v.x.hypot(v.z)).fold(0., f32::max);
                let tall = points.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.y), b.max(v.y)));
                let solid = tall.1 > 0.02 || wide < 1. && tall.0 < -0.1 && tall.1 > -0.01;
                if !(wide < 3.8 && tall.0 < 3. && solid) {
                    // The outer walls of the Dragon King's hall carry no light: they get what the rest of it has.
                    let wall = ["dka_marble", "dka_pillar", "dka_window"].iter().any(|w| name.starts_with(w));
                    let vertices = &mut model.vertices[range];
                    if wall && vertices.iter().all(|v| v.color[..3] == [1.; 3]) {
                        vertices.iter_mut().for_each(|v| v.color[..3].fill(0.12 * 0.12));
                    }
                    let corners = |t: &[u32; 3]| t.map(|i| stands[i as usize]);
                    kept.extend(clear(indices, &corners, name == "st_lightning01").flatten());
                }
            }
            for t in kept[from..].as_chunks::<3>().0 {
                let t = t.map(|i| stands[i as usize]);
                if t.iter().all(|p| (-0.1..0.3).contains(&p.y)) && t[0].distance(t[1]) > 0. {
                    floor.push(t);
                }
            }
            (p.first_index, p.count) = (from as u32, (kept.len() - from) as u32);
        }
        model.prims.retain(|p| p.count > 0);
        model.indices = kept;
    }
    floor
}

/// The triangles that are not in the way. A strip restart between far pieces, such as opposite trees in the
/// Courtyard, draws a sliver across the stage: one of a few many times longer than the rest.
fn clear<'a>(
    indices: &'a [u32],
    corners: &'a dyn Fn(&[u32; 3]) -> [Vec3; 3],
    bolt: bool,
) -> impl Iterator<Item = [u32; 3]> + 'a {
    let length = |t: [Vec3; 3]| t[0].distance(t[1]).max(t[1].distance(t[2])).max(t[2].distance(t[0]));
    let all = indices.as_chunks::<3>().0;
    let mut lengths: Vec<_> = all.iter().map(|t| length(corners(t))).collect();
    lengths.sort_by(f32::total_cmp);
    let nth = |n: usize| lengths.get(n).copied().unwrap_or_default();
    let join = (nth(lengths.len() / 2) * 8.).max(nth(lengths.len().saturating_sub(5)) * 1.6).max(14.);
    let seen = move |t: &&[u32; 3]| bolt || !obscures_ring(corners(t)) && length(corners(t)) <= join;
    all.iter().filter(seen).copied()
}

/// The stage's light, and that in lightning, of what the disc's colors give.
const DARK: f32 = 0.54;
const LIT: f32 = 0.88;

/// The Sky Temple's weather: it is dark there, until lightning.
#[derive(Default)]
pub struct Storm {
    /// What gets the light.
    dark: Vec<(u32, Vec<Vertex>)>,
    flames: Vec<(u32, Vec<Vertex>)>,
    pub bolts: Vec<(u32, Vec<Vertex>)>,
    light: f32,
    /// Where the bolt is.
    way: Vec3,
}

/// What a tick of the storm brings: lightning begins, and a bolt is in the sky.
pub struct Seen {
    pub strikes: bool,
    pub bolt: bool,
}

impl Storm {
    /// The list that a mesh with this texture belongs in, unless it stays as it is.
    pub fn of(&mut self, texture: &str) -> Option<&mut Vec<(u32, Vec<Vertex>)>> {
        match texture {
            "st_sky02" | "st_cloud" => None,
            "st_lightning01" => Some(&mut self.bolts),
            "st_fire" => Some(&mut self.flames),
            _ => Some(&mut self.dark),
        }
    }

    pub fn lit(&self) -> bool {
        self.light == LIT
    }

    /// `next` is how many ticks lightning is away, below zero while it lasts.
    // shortcut: the light, the bolt's place and the flames are made by eye after a recording of the game, for the
    // program makes them there; change here if its numbers are ever known
    pub fn show(&mut self, next: i32, tick: u32, eye: Vec3, target: Vec3, lay: &mut dyn FnMut(u32, &[Vertex])) -> Seen {
        let mut strikes = false;
        let light = if next < 0 { LIT } else { DARK };
        if light != self.light {
            self.light = light;
            for (id, points) in &self.dark {
                let mut points = points.clone();
                for p in &mut points {
                    p.color[..3].iter_mut().for_each(|c| *c *= light);
                }
                lay(*id, &points);
            }
            if next < 0 {
                // Somewhere ahead of the camera, behind all else.
                let ahead = (target - eye).with_y(0.).normalize_or(Vec3::NEG_Z);
                self.way = Quat::from_rotation_y((tick % 7) as f32 * 0.14 - 0.42) * ahead;
                strikes = true;
            }
        }
        let bolt = next < 0 && next.rem_euclid(7) < 4;
        for (id, points) in self.bolts.iter().filter(|_| bolt) {
            let turn = Quat::from_rotation_arc(Vec3::NEG_Z, self.way);
            let at = eye.with_y(60.) + self.way * 220.;
            let mut points = points.clone();
            points.iter_mut().for_each(|p| p.pos = (at + turn * Vec3::from(p.pos)).into());
            lay(*id, &points);
        }
        for (n, (id, points)) in self.flames.iter().enumerate() {
            let low = points.iter().map(|p| p.pos[1]).fold(f32::MAX, f32::min);
            let mut points = points.clone();
            for p in &mut points {
                let t = tick as f32 * 0.21 + n as f32 * 1.9 + p.pos[0].signum() * 0.8;
                let up = p.pos[1] - low;
                p.pos[1] = low + up * (0.95 + 0.2 * t.sin() + 0.1 * (t * 2.7).sin());
                p.pos[0] += up * 0.06 * (t * 1.3).sin();
                p.pos[2] += up * 0.06 * (t * 1.7).cos();
            }
            lay(*id, &points);
        }
        Seen { strikes, bolt }
    }
}

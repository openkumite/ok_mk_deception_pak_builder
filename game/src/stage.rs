//! The arenas as the disc has them, made fit to fight in, for this game and for others.
use glam::{Quat, Vec3, Vec4};
use kumite_assets::console::formats::gltf_model::{self, ModelData, Prim};
use kumite_sdk::scene::Vertex;
use std::collections::HashSet;

use crate::ground::Level;
use crate::{arms, extras, scenery, walls};

/// What the program places, or shows only at times, in arenas whose scripts do not say so. It takes the same space as
/// the ring.
fn loose(id: &str, object: Option<u32>, name: &str, count: u32) -> bool {
    if id == "thepit" || object.is_some_and(|n| arms::lies(id, n)) {
        return false;
    }
    // The pieces of a fence, of the cells and of the blood are where the arena's middle is.
    matches!(
        (id, object),
        ("lower_mines", Some(47..=50)) | ("darkprison", Some(152 | 153)) | ("slaughterhouse", Some(9))
    ) || ["kon_z_", "dka_artifact", "yy_b_dock", "dka_claw"].iter().any(|s| name.starts_with(s))
        || matches!(name, "bl_hole2" | "bl_thoraxe" | "good_warning" | "bad_warning" | "dka_gem")
        || matches!(name, "cy_shadow" | "cp_bladed" | "yy_g_boat" | "st_bolt" | "st_electric" | "warhammer")
        || name == "lm_rock1" && count < 150
}

/// The number that the arena's script has for an object.
pub fn object(model: &ModelData, p: &Prim) -> Option<u32> {
    let (name, n) = model.prim_node(p).rsplit_once('#')?;
    // Models that are put up beside the scenery have numbers of their own.
    let beside = ["skytemple_banners", "kp_banners", "nb_lightbeams"].contains(&name);
    Some(n.parse::<u32>().ok()? + if beside { 1000 } else { 0 })
}

/// Where the disc has an object, by the nodes it hangs on.
fn stood(model: &ModelData, p: &Prim) -> Vec3 {
    let mut node = model.nodes.get(p.node as usize);
    let mut at = Vec3::ZERO;
    while let Some(n) = node {
        at = n.t + n.r * (n.s * at);
        node = n.parent.and_then(|i| model.nodes.get(i));
    }
    at
}

/// The lowest and the highest corner of the room it takes.
pub fn room(vertices: &[Vertex]) -> [Vec3; 2] {
    vertices.iter().fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[a, b], v| [a.min(v.pos.into()), b.max(v.pos.into())])
}

/// Whether some of that room is nearer to the camera than what it looks at, `to` from it.
pub fn before(eye: Vec3, to: Vec3, [low, high]: [Vec3; 2]) -> bool {
    let nearest = Vec3::select(to.cmpgt(Vec3::ZERO), low, high);
    (nearest - eye).dot(to) < to.length_squared()
}

/// The room an object takes, if it is no wider than a pillar or a plinth.
pub fn slim(vertices: &[Vertex]) -> Option<(Vec3, Vec3)> {
    let [low, high] = room(vertices);
    ((high - low).with_y(0.).max_element() < 3.).then_some((low, high))
}

/// Whether the camera is in there, or so near that it would cut it open.
pub fn within(eye: Vec3, low: Vec3, high: Vec3) -> bool {
    let near = Vec3::splat(0.4);
    eye.cmpgt(low - near).all() && eye.cmplt(high + near).all()
}

/// Whether it has holes to see through, such as a fence or leaves.
pub fn clear(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().filter(|p| p[3] < 128).count() > rgba.len() / 400
}

/// Whether it is as the disc has it: what a floor mirrors is modelled inside out.
pub fn solid(texture: &str) -> bool {
    !texture.contains("refl") || texture.contains("reflbowl")
}

/// Whether it is high enough, and so near to where they fight, that the camera can get behind it.
pub fn stands(vertices: &[Vertex], levels: &[Level]) -> bool {
    let first = levels.first().map_or(Vec3::ZERO, |l| l.origin);
    levels.iter().any(|l| {
        let near = vertices.iter().map(|v| Vec3::from(v.pos) + first - l.origin);
        let near: Vec<_> = near.filter(|p| p.with_y(0.).length() < 24.).collect();
        // (a level's floor is a little above or below its number)
        near.iter().any(|p| p.y > 0.8) && near.iter().any(|p| p.y < 4.)
    })
}

/// A mesh with its corners and indices, and the planes it is in: none for what lies flat.
pub type Side = (Vec<Vertex>, Vec<u32>, Vec<Vec4>);

/// Parts a mesh by the way it faces. Those between the camera and the fighters
/// are not drawn from behind. The console draws both sides of all, and some of the disc's corners face the wrong way.
pub fn sides(vertices: &[Vertex], indices: &[u32]) -> Vec<Side> {
    let mut all: [Side; 9] = Default::default();
    let mut placed = vec![[u32::MAX; 9]; vertices.len()];
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| Vec3::from(vertices[i as usize].pos));
        let out = (b - a).cross(c - a).normalize_or_zero();
        let flat = out == Vec3::ZERO || out.y.abs() > 0.7;
        let n = if flat { 8 } else { ((out.x.atan2(out.z) / std::f32::consts::FRAC_PI_4).round() as i32 & 7) as usize };
        let side = &mut all[n];
        for i in t {
            let at = &mut placed[*i as usize][n];
            if *at == u32::MAX {
                *at = side.0.len() as u32;
                side.0.push(vertices[*i as usize]);
            }
            side.1.push(*at);
        }
        let plane = out.extend(-out.dot(a));
        if !flat && !side.2.iter().any(|p| p.abs_diff_eq(plane, 1e-3)) {
            side.2.push(plane);
        }
    }
    all.into_iter().filter(|s| !s.1.is_empty()).collect()
}

/// What is painted on the scenery and what the arena gives all of it, doubled as on the console, and at most full.
/// (Not capped there, the sand of the island is all white, which it is not in the disc's own picture of it.)
fn light(models: &mut [ModelData], ambient: [f32; 3]) {
    for v in models.iter_mut().filter(|m| m.joints.is_empty()).flat_map(|m| &mut m.vertices) {
        // Pure white is no painted light at all: skies, fires and glass.
        if v.color[..3] != [1.; 3] {
            for (c, a) in v.color.iter_mut().zip(ambient) {
                // (kept squared, as the view takes it)
                *c = (2. * (c.max(0.).powf(1. / 2.2) + a)).min(1.).powi(2);
            }
        }
    }
}

/// Puts the ring of an arena at the origin, in the light it has on the console, with nothing in the way. Gives the
/// triangles of its floor.
pub fn tidy(id: &str, models: &mut [ModelData]) -> Vec<[Vec3; 3]> {
    let origin = match id {
        // The sand platform in Lost Warriors sits above the lower level.
        "lostwarriors" => Vec3::Y * 21.69,
        // The starting positions sit on the near side of the glass case.
        "beetlelair" => Vec3::new(-1., 0., 6.5),
        _ => Vec3::ZERO,
    };
    place(id, models, &[origin], [0.; 3]).pop().unwrap_or_default()
}

/// Puts the first of these places at the origin. Gives the triangles of the floor at each, about it.
pub fn place(id: &str, models: &mut [ModelData], places: &[Vec3], ambient: [f32; 3]) -> Vec<Vec<[Vec3; 3]>> {
    light(models, ambient);
    let first = places.first().copied().unwrap_or_default();
    let mut floors = vec![vec![]; places.len()];
    for model in models {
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
        // Where the disc has them: the scripts put them elsewhere, not so far from there.
        let own: Vec<_> = model.prims.iter().map(|p| stood(model, p)).collect();
        let mut put = HashSet::new();
        let objects: Vec<_> = model.prims.iter().map(|p| object(model, p)).collect();
        for ((p, object), own) in model.prims.iter_mut().zip(objects).zip(own) {
            let gone = object.is_some_and(|n| {
                !walls::instead(id, n)
                    && !extras::flies(id, n)
                    && (0..places.len()).all(|level| scenery::hidden(id, level, n))
            });
            let name = p.texture.and_then(|i| model.images.get(i)).map_or("", |t| t.name.as_str());
            let first = p.first_index as usize;
            let indices = all.get(first..first + p.count as usize).unwrap_or_default();
            let from = kept.len();
            if let (Some(&low), Some(&high), false) =
                (indices.iter().min(), indices.iter().max(), gone || loose(id, object, name, p.count))
            {
                let range = low as usize..high as usize + 1;
                // The outer walls of the Dragon King's hall carry no light: they get what the rest of it has.
                let wall = ["dka_marble", "dka_pillar", "dka_window"].iter().any(|w| name.starts_with(w));
                let vertices = &mut model.vertices[range];
                if wall && vertices.iter().all(|v| v.color[..3] == [1.; 3]) {
                    vertices.iter_mut().for_each(|v| v.color[..3].fill(0.12 * 0.12));
                }
                kept.extend_from_slice(indices);
            }
            if let Some((to, turn)) = object.and_then(|n| arms::put(id, n)) {
                let turn = Quat::from_rotation_y(turn);
                for &i in &kept[from..] {
                    // (its pieces share corners)
                    if put.insert(i) {
                        let (v, at) = (&mut model.vertices[i as usize], &mut stands[i as usize]);
                        *at = to + turn * (*at - own);
                        v.pos = (*at).into();
                        v.normal = (turn * Vec3::from(v.normal)).into();
                    }
                }
            }
            // Its copies, each with corners of its own.
            let copies = object.map_or(vec![], |n| scenery::copies(id, n));
            if let (Some(&low), Some(&high), false) =
                (kept[from..].iter().min(), kept[from..].iter().max(), copies.is_empty())
            {
                let (one, range) = (kept.split_off(from), low as usize..high as usize + 1);
                for at in copies {
                    let next = model.vertices.len() as u32;
                    kept.extend(one.iter().map(|i| i - low + next));
                    for i in range.clone() {
                        let mut v = model.vertices[i];
                        v.pos = (Vec3::from(v.pos) + Vec3::from(at)).into();
                        stands.push(v.pos.into());
                        model.vertices.push(v);
                    }
                }
            }
            let floor = !crate::swarm::is(id, object);
            for t in kept[from..].as_chunks::<3>().0.iter().filter(|_| floor) {
                let t = t.map(|i| stands[i as usize]);
                if t[0].distance(t[1]) == 0. {
                    continue;
                }
                for (floor, at) in floors.iter_mut().zip(places) {
                    if t.iter().all(|p| (-0.1..0.3).contains(&(p.y - at.y))) {
                        floor.push(t.map(|p| p - at));
                    }
                }
            }
            (p.first_index, p.count) = (from as u32, (kept.len() - from) as u32);
        }
        model.prims.retain(|p| p.count > 0);
        model.indices = kept;
        model.vertices.iter_mut().for_each(|v| v.pos = (Vec3::from(v.pos) - first).into());
    }
    floors
}

/// The stage's light, and that in lightning, of what the disc's colors give.
const DARK: f32 = 0.54;
const LIT: f32 = 0.88;

/// The Sky Temple's weather: it is dark there, until lightning.
#[derive(Default)]
pub struct Storm {
    /// What gets the light.
    dark: Vec<(u32, Vec<Vertex>)>,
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
    /// The ring is at another place of the arena now.
    pub fn travel(&mut self, by: Vec3) {
        for v in self.dark.iter_mut().flat_map(|m| &mut m.1) {
            v.pos = (Vec3::from(v.pos) - by).into();
        }
        // They are laid out anew with the next light.
        self.light = 0.;
    }

    /// The list that a mesh with this texture belongs in, unless it stays as it is.
    pub fn of(&mut self, texture: &str) -> Option<&mut Vec<(u32, Vec<Vertex>)>> {
        match texture {
            "st_sky02" | "st_cloud" | "st_fire" => None,
            "st_lightning01" => Some(&mut self.bolts),
            _ => Some(&mut self.dark),
        }
    }

    pub fn lit(&self) -> bool {
        self.light == LIT
    }

    /// `next` is how many ticks lightning is away, below zero while it lasts.
    // shortcut: the light and the bolt's place are made by eye after a recording of the game, for the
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
        Seen { strikes, bolt }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_before_the_fighters_is_in_the_way() {
        let (eye, to) = (Vec3::new(0., 1.5, 5.), Vec3::new(0., -0.5, -5.));
        let wall = |z: f32| [Vec3::new(-9., 0., z - 0.5), Vec3::new(9., 6., z)];
        assert!(before(eye, to, wall(4.)) && !before(eye, to, wall(-8.)));
        let back = |[a, b]: [Vec3; 2]| [-b, -a];
        assert!(before(-eye, -to, back(wall(4.))) && !before(-eye, -to, back(wall(-8.))));
    }

    #[test]
    fn the_camera_is_in_a_pillar_or_it_is_not() {
        let (low, high) = (Vec3::new(4., 0., 1.), Vec3::new(5., 8., 2.));
        assert!(within(Vec3::new(4.5, 1.5, 1.5), low, high) && within(Vec3::new(3.7, 1.5, 1.5), low, high));
        assert!(!within(Vec3::new(3., 1.5, 1.5), low, high) && !within(Vec3::new(4.5, 9., 1.5), low, high));
    }

    #[test]
    fn a_wall_is_a_mesh_for_each_way_it_faces() {
        // Two walls of a corner that share an edge, and the floor.
        let at = [[0., 0., 0.], [0., 2., 0.], [3., 0., 0.], [3., 2., 0.], [0., 0., 3.], [0., 2., 3.]];
        let points = at.map(|pos| Vertex { pos, ..Vertex::default() });
        let all = sides(&points, &[0, 2, 3, 0, 3, 1, 0, 1, 5, 0, 5, 4, 0, 4, 2]);
        assert_eq!(
            all.iter().map(|s| (s.0.len(), s.1.len(), s.2.len())).collect::<Vec<_>>(),
            [(4, 6, 1), (4, 6, 1), (3, 3, 0)]
        );
        let seen = |eye: Vec3| all.iter().filter(|s| s.2.iter().any(|p| p.dot(eye.extend(1.)) > 0.)).count();
        assert_eq!(
            (seen(Vec3::new(1., 1., 1.)), seen(Vec3::new(1., 1., -1.)), seen(Vec3::new(-1., 1., -1.))),
            (2, 1, 0)
        );
        assert!(clear(&[[9, 9, 9, 0]; 9].concat()) && !clear(&[255; 64]));
        assert!(solid("hf_wall") && solid("rd_reflbowla") && !solid("dp_showerrefl"));
    }
}

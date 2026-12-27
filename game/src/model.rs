//! Upload one selection at a time. Static scenery stays on the GPU. Animated meshes update only their vertices.
use crate::grip::{Grip, Mount};
use crate::ring::{self, world};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat4, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self, ModelData};
use kumite_sdk::scene::{self, Filter, Light, Scene, Surface, Vertex};
use std::f32::consts::FRAC_PI_2;
use std::ops::Range;

use crate::catalog::{Archive, Asset, Item, cycle};
use crate::moves::{self, Moves};
use crate::spar::{INTRO, Motion, Player, Spar, Special};

struct Part {
    id: u32,
    vertices: Range<usize>,
}

struct Held {
    grip: Grip,
    align: Mat4,
    mesh: Rigid,
}

struct Rigid {
    model: ModelData,
    parts: Vec<Part>,
    points: Vec<Vertex>,
}

impl Rigid {
    fn place(&mut self, m: Mat4) {
        for (v, point) in self.model.vertices.iter().zip(&mut self.points) {
            point.pos = m.transform_point3(v.pos.into()).into();
            point.normal = m.transform_vector3(v.normal.into()).normalize_or_zero().extend(0.).into();
        }
        for p in &self.parts {
            scene::mesh_move(p.id, &self.points[p.vertices.clone()]);
        }
    }
}

struct Animated {
    model: ModelData,
    parts: Vec<Part>,
    points: Vec<Vertex>,
    clips: Vec<String>,
    current: usize,
    moves: Moves,
    weapons: Vec<Held>,
    projectile: Option<Rigid>,
    freeze: Option<Rigid>,
    armed: bool,
}

impl Animated {
    fn pose(&mut self, tick: u32, player: Option<(usize, Player)>, center: Vec3) {
        let (mut bones, world) = if let Some((i, p)) = player {
            let turn = match p.motion {
                Motion::Win => (p.frame as f32 / 32.).min(1.),
                Motion::Victory => 1.,
                _ => 0.,
            };
            // Both players open their stance towards the camera. Paired
            // throw clips are authored in the attacker's coordinate system.
            let facing = if (i == 0) != (p.motion == Motion::Thrown) { 1. } else { -1. };
            let placement = Mat4::from_translation(world(p.pos, p.height()))
                * Mat4::from_rotation_y(ring::yaw(p.axis) + facing * (FRAC_PI_2 - turn * 1.15))
                * Mat4::from_scale(Vec3::new(facing, 1., 1.));
            (self.moves.bones(&self.model, &self.clips, p), placement)
        } else {
            let clip = &self.model.clips[&self.clips[self.current]];
            let time = (tick as f32 / 60.) % clip.duration.max(1. / 30.);
            let root = clip
                .channels
                .iter()
                .find_map(|channel| {
                    let gltf_model::Track::T(keys) = &channel.track else { return None };
                    let (a, b, t) = gltf_model::sample_index(&channel.times, time);
                    Some(keys.get(a)?.lerp(*keys.get(b)?, t))
                })
                .unwrap_or_default();
            (
                gltf_model::pose(&self.model, Some(clip), time, false),
                Mat4::from_translation(Vec3::new(center.x - root.x, 0., center.z - root.z)),
            )
        };
        self.armed = player.is_some_and(|(_, p)| {
            p.style == 2
                && !matches!(
                    p.motion,
                    Motion::Throw | Motion::Thrown | Motion::Strike(7 | 8 | 12) | Motion::Win | Motion::Victory
                )
        });
        if self.armed {
            for held in &mut self.weapons {
                let hands = held.grip.hands.map(|j| bones[j] * self.model.inverse_bind[j].inverse());
                held.mesh.place(world * held.grip.mount.transform(hands) * held.align);
            }
        }
        for bone in &mut bones {
            *bone = world * *bone;
        }
        pose(&self.model, &bones, &mut self.points);
        for p in &self.parts {
            scene::mesh_move(p.id, &self.points[p.vertices.clone()]);
        }
    }
}

fn pose(model: &ModelData, bones: &[Mat4], points: &mut [Vertex]) {
    for (v, point) in model.vertices.iter().zip(points) {
        let mut pos = Vec3::ZERO;
        let mut normal = Vec3::ZERO;
        for (j, weight) in v.joints.into_iter().zip(v.weights) {
            if weight > 0.
                && let Some(m) = bones.get(j as usize)
            {
                pos += m.transform_point3(v.pos.into()) * weight;
                normal += m.transform_vector3(v.normal.into()) * weight;
            }
        }
        point.pos = pos.to_array();
        point.normal = normal.normalize_or_zero().extend(0.).to_array();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Object,
    Map,
    Arena,
    Ring,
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

pub struct View {
    meshes: Vec<u32>,
    materials: u32,
    animated: Vec<Animated>,
    center: Vec3,
    distance: f32,
    pitch: f32,
    pub angle: f32,
    pub zoom: f32,
    pub tick: u32,
    pub paused: bool,
}

impl Drop for View {
    fn drop(&mut self) {
        for &id in &self.meshes {
            scene::mesh(id, 0, Surface::Scenery, false, &[], &[]);
        }
        for id in 0..self.materials {
            scene::material(id, [0, 0], Filter::Smooth, &[]);
        }
    }
}

impl View {
    pub fn load(files: &[&Asset], framing: Framing) -> Result<Self> {
        let mut view = Self {
            meshes: Vec::new(),
            materials: 0,
            animated: Vec::new(),
            center: Vec3::ZERO,
            distance: 1.,
            pitch: 0.08,
            angle: 0.25,
            zoom: 1.,
            tick: 0,
            paused: false,
        };
        let (mut low, mut high) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for file in files {
            let mut model = Self::decode(file)?;
            // The sand platform in Lost Warriors sits above the lower level.
            if framing == Framing::Ring && file.file.starts_with("lostwarriors/") {
                for v in &mut model.vertices {
                    v.pos[1] -= 21.69;
                }
            }
            // In Beetle Lair the glass case marks the centre of the room.
            // The starting positions sit on the near side of the case.
            if framing == Framing::Ring && file.file.starts_with("beetlelair/") {
                for v in &mut model.vertices {
                    v.pos[0] += 1.;
                    v.pos[2] -= 8.2;
                }
            }
            view.add(model, &mut low, &mut high, framing == Framing::Ring, false)?;
        }
        ensure!(!view.meshes.is_empty() && low.is_finite() && high.is_finite(), "No visible geometry");
        if matches!(framing, Framing::Arena | Framing::Ring) {
            // The fighting surface is at the origin. Bounding the entire sky would hide the ring.
            view.center = Vec3::new(0., 1.35, 0.);
            view.distance = 5.2;
            view.pitch = 0.16;
        } else {
            let span = high - low;
            view.center = (low + high) * 0.5;
            view.distance = span.max_element().max(0.01) * 2.14;
            if framing == Framing::Map {
                view.pitch = 0.85;
            }
        }
        Ok(view)
    }

    pub fn sparring(arena: &Archive, fighters: [&Archive; 2]) -> Result<Self> {
        let Item::Scene(parts) = arena.item(0) else {
            return Err(anyhow!("Missing arena geometry"));
        };
        let mut view = Self::load(&parts, Framing::Ring)?;
        view.animated.clear();
        let common = ModelData::from_glb_with(&crate::read("misc_anims_list/costume.glb")?, None, &|_| false)
            .map_err(|e| anyhow!(e))?;
        for fighter in fighters {
            let main = fighter.models.iter().find(|m| m.name == "COSTUME").context("Missing fighter")?;
            let bytes = crate::read(&main.file)?;
            let mut model =
                ModelData::from_glb_with(&bytes, None, &|name| !name.ends_with("_stumps")).map_err(|e| anyhow!(e))?;
            let mut moves = moves::prepare(&bytes, &mut model, &common);
            ensure!(!model.clips.is_empty() && !model.joints.is_empty(), "Missing fighter animations");
            let mut weapons = Vec::new();
            if moves.weapon_ready()
                && let Some(f) = crate::roster::fighter(&fighter.name)
                && f.weapon_style().is_some()
            {
                let key = match f.id {
                    "mileena" => "SAI",
                    "kenshi" => "NINJASWORD",
                    _ => "WEAPON",
                };
                if let Some(asset) = fighter.models.iter().find(|a| a.name == key) {
                    for mount in Mount::for_fighter(f.id) {
                        let weapon = Self::decode(asset)?;
                        if let Some(grip) = Grip::new(&model, &weapon, f.id, mount)
                            && let Some(mesh) =
                                view.add(weapon, &mut Vec3::default(), &mut Vec3::default(), false, true)?
                        {
                            weapons.push(Held { grip, align: Grip::align(f.id), mesh });
                        }
                    }
                }
            }
            if !weapons.is_empty() {
                moves.measure(&model, &weapons.iter().map(|w| w.grip).collect::<Vec<_>>());
            }
            view.add(model, &mut Vec3::default(), &mut Vec3::default(), false, false)?;
            // These objects have their own meshes and materials on the DVD.
            // Keep them out of the scene until the corresponding move is active.
            let id = fighter.name.trim_end_matches("_alt");
            let projectile = match id {
                "subzero" => Some("ICEBALL"),
                "scorpion" => Some("SPEAR"),
                "nightwolf" => Some("ARROW"),
                "noobsmoke" => Some("NOOBSTAR"),
                "dairou" | "ermac" => Some("PROJECTILE"),
                "skab" => Some("SKULL"),
                "sindel" => Some("PROJTILE"),
                "tanya" => Some("BLADE"),
                _ => None,
            };
            let mut object = |key: &str| -> Result<Option<Rigid>> {
                let Some(asset) = fighter.models.iter().find(|a| a.name == key) else { return Ok(None) };
                view.add(Self::decode(asset)?, &mut Vec3::default(), &mut Vec3::default(), false, true)
            };
            let projectile = if let Some(key) = projectile { object(key)? } else { None };
            let freeze = if id == "subzero" { object("ICEBLOCK")? } else { None };
            let actor = view.animated.last_mut().context("Fighter unavailable")?;
            actor.projectile = projectile;
            actor.freeze = freeze;
            actor.moves = moves;
            actor.weapons = weapons;
        }
        Ok(view)
    }

    fn decode(file: &Asset) -> Result<ModelData> {
        ModelData::from_glb_with(&crate::read(&file.file)?, None, &|name| !name.ends_with("_stumps"))
            .map_err(|s| anyhow!(s))
            .with_context(|| file.file.clone())
    }

    fn material(&mut self, size: [u32; 2], rgba: &[u8]) -> Result<u32> {
        let id = self.materials;
        ensure!(scene::material(id, size, Filter::Smooth, rgba), "Texture rejected");
        self.materials += 1;
        Ok(id)
    }

    fn add(
        &mut self,
        model: ModelData,
        low: &mut Vec3,
        high: &mut Vec3,
        ring: bool,
        rigid: bool,
    ) -> Result<Option<Rigid>> {
        let white = self.material([1, 1], &[255; 4])?;
        let mut materials = Vec::new();
        for image in &model.images {
            let soft_alpha = image.rgba.as_chunks::<4>().0.iter().filter(|p| (17..240).contains(&p[3])).count()
                > image.rgba.len() / 40;
            materials.push((self.material([image.width, image.height], &image.rgba)?, soft_alpha));
        }
        let mut points: Vec<_> = model
            .vertices
            .iter()
            .map(|v| {
                let [r, g, b, a] = v.color;
                Vertex {
                    pos: v.pos,
                    uv: v.uv,
                    normal: Vec3::from(v.normal).extend(0.).to_array(),
                    color: [r.sqrt(), g.sqrt(), b.sqrt(), a],
                    material: if model.joints.is_empty() { [0., 1., 0., 0.] } else { [0.08, 24., 0., 1.] },
                }
            })
            .collect();
        let mut clips: Vec<_> = model.clips.keys().cloned().collect();
        clips.sort();
        let current = clips
            .iter()
            .position(|c| c.starts_with("STANCE__") && !c.starts_with("STANCE__1W"))
            .or_else(|| clips.iter().position(|c| c.starts_with("STANCE__")))
            .unwrap_or_default();
        let moving = rigid || !clips.is_empty() && !model.joints.is_empty();
        if !model.joints.is_empty() {
            let clip = clips.get(current).and_then(|name| model.clips.get(name));
            pose(&model, &gltf_model::pose(&model, clip, 0., false), &mut points);
        }
        let mut parts = Vec::new();
        for p in &model.prims {
            // Chess floors, weapon indicators, unplaced scenery and alternate
            // trap states occupy the same space as the playable arena.
            if ring && let Some(tex) = p.texture.and_then(|i| model.images.get(i)) {
                let name = tex.name.as_str();
                if name.starts_with("kon_z_")
                    || name.starts_with("dka_artifact")
                    || name.starts_with("yy_b_")
                    || name.starts_with("dka_claw")
                    || name.contains("_mrbl_")
                    || name.starts_with("zone_")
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
                            | "st_lightning01"
                            | "warhammer"
                    )
                    || (name == "lm_rock1" && p.count < 150)
                {
                    continue;
                }
            }
            let first = p.first_index as usize;
            let indices = model.indices.get(first..first + p.count as usize).context("Bad primitive")?;
            let Some(&base) = indices.iter().min() else { continue };
            let end = *indices.iter().max().context("Empty primitive")? as usize + 1;
            let range = base as usize..end;
            let vertices = points.get_mut(range.clone()).context("Bad vertex index")?;
            for v in vertices.iter() {
                *low = low.min(v.pos.into());
                *high = high.max(v.pos.into());
            }
            let mut local = Vec::with_capacity(indices.len());
            for triangle in indices.as_chunks::<3>().0 {
                let ix = triangle.map(|i| i - base);
                let tri = ix.map(|i| Vec3::from(vertices[i as usize].pos));
                // A strip restart between opposite trees in the Courtyard
                // otherwise draws a diagonal across both players.
                if ring
                    && p.texture.is_some_and(|t| model.images[t].name == "cy_bonsai_t01")
                    && tri.iter().any(|v| v.distance(tri[0]) > 15.)
                {
                    continue;
                }
                if !ring || !obscures_ring(tri) {
                    local.extend(ix);
                }
            }
            if local.is_empty() {
                continue;
            }
            let (material, soft_alpha) = p.texture.and_then(|i| materials.get(i)).copied().unwrap_or((white, false));
            let surface = if !model.joints.is_empty() {
                Surface::Actor
            } else if soft_alpha || vertices.iter().any(|v| v.color[3] < 0.98) {
                for v in vertices.iter_mut() {
                    v.material = [1.; 4];
                }
                Surface::Translucent
            } else {
                Surface::Scenery
            };
            let id = self.meshes.len() as u32;
            ensure!(scene::mesh(id, material, surface, moving, vertices, &local), "Mesh rejected");
            self.meshes.push(id);
            parts.push(Part { id, vertices: range });
        }
        if rigid {
            return Ok(Some(Rigid { model, points, parts }));
        }
        if moving {
            self.animated.push(Animated {
                model,
                parts,
                points,
                clips,
                current,
                moves: Moves::default(),
                weapons: vec![],
                projectile: None,
                freeze: None,
                armed: false,
            });
        }
        Ok(None)
    }

    pub fn clip(&self) -> Option<(&str, usize, usize)> {
        let a = self.animated.first()?;
        Some((&a.clips[a.current], a.current, a.clips.len()))
    }

    pub fn change_clip(&mut self, by: isize) {
        if let Some(a) = self.animated.first_mut() {
            a.current = cycle(a.current, by, a.clips.len());
            self.tick = 0;
        }
    }

    pub fn configure(&self, game: &mut Spar) {
        for (i, actor) in self.animated.iter().take(2).enumerate() {
            game.round.styles[i] = actor.moves.styles;
            game.round.players[i].style_count = if actor.weapons.is_empty() { 2 } else { 3 };
            game.round.players[i].style %= game.round.players[i].style_count;
        }
    }

    /// Perspective divide using the same orbit, pitch and lens as Scene.
    pub fn project(&self, pos: Vec2, y: f32, aspect: f32) -> [f32; 2] {
        let offset = world(pos, y) - self.center;
        let (sin, cos) = self.angle.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        let dx = offset.x * cos - offset.z * sin;
        let dz = offset.x * sin + offset.z * cos;
        let dy = offset.y * flat - dz * up;
        let depth = self.distance / aspect.clamp(0.3, 1.) - offset.y * up - dz * flat;
        let scale = 0.5 / (0.4_f32.tan() * depth.max(0.25));
        [0.5 + dx * scale / aspect, 0.5 - dy * scale]
    }

    pub fn show(&mut self, aspect: f32, spar: Option<&Spar>) {
        if let Some(game) = spar {
            let [a, b] = game.round.players;
            let intro = (game.intro as f32 / INTRO as f32).powi(2);
            let finish = ((game.end as f32 - 30.) / 85.).clamp(0., 1.);
            let finish = finish * finish * (3. - 2. * finish);
            let (center, distance, yaw, pitch) = game.round.camera.frame(aspect, a.pos.distance(b.pos));
            let winner = game.round.winner().map_or(center, |i| world(game.round.players[i].pos, 1.14));
            self.center = center.lerp(winner, finish * 0.92);
            let big = if game.skill == 4 && game.mode == crate::spar::Mode::Arcade { 0.68 } else { 0. };
            self.distance = distance + (3.56 - distance) * finish + big + intro * 0.84;
            self.angle = yaw + 0.26 * intro + if a.hp > b.hp { 0.30 } else { -0.30 } * finish;
            self.pitch = pitch + 0.09 * intro + (0.038 - pitch) * finish;
            self.tick = game.round.ticks;
        }
        for (i, a) in self.animated.iter_mut().enumerate() {
            let player = spar.and_then(|game| game.round.players.get(i)).copied();
            a.pose(self.tick, player.map(|p| (i, p)), self.center);
        }
        let (sin, cos) = self.angle.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        let distance = self.distance / self.zoom / aspect.clamp(0.3, 1.);
        let eye = self.center + Vec3::new(sin * flat, up, cos * flat) * distance;
        let mut scene = Scene::new(eye.into(), self.center.into(), 0.8);
        scene.clip = [distance * 0.003, (distance * 30.).max(1200.)];
        scene.background = Some([19, 24, 32]);
        scene.ambient = [0.64, 0.66, 0.71];
        scene.fill = [0.14, 0.13, 0.12];
        scene.lights[0] = Light { color: [0.68, 0.62, 0.51], toward: [0.48, 0.64, 0.6] };
        scene.lights[1] = Light { color: [0.37, 0.47, 0.58], toward: [-0.6, 0.48, -0.64] };
        if let Some(game) = spar {
            // The view's bottom ray must hit the arena floor beyond the
            // near plane, even at the furthest zoom and steepest pitch.
            let floor = eye.y / (up + flat * 0.4_f32.tan()).max(0.001);
            scene.clip[0] = (distance - 1.95).min(floor * 0.97).max(0.05);
            let orbit = Mat4::from_rotation_y(self.angle);
            for light in &mut scene.lights[..2] {
                light.toward = orbit.transform_vector3(light.toward.into()).into();
            }
            scene.shadow = Some(scene::Shadow {
                toward: scene.lights[0].toward,
                floor: 0.,
                alpha: 0.65,
                around: game.round.players.map(|p| world(p.pos, 0.).into()),
            });
            scene.ambient = [0.49, 0.49, 0.55];
            scene.lights[2] = Light { color: [0.30, 0.20, 0.12], toward: [0., 0.6, -0.8] };
        }
        scene.tick = self.tick;
        scene.meshes.clone_from(&self.meshes);
        for (i, actor) in self.animated.iter_mut().enumerate() {
            let mut hide = |m: &Rigid| scene.meshes.retain(|id| !m.parts.iter().any(|p| p.id == *id));
            if !actor.armed {
                for w in &actor.weapons {
                    hide(&w.mesh)
                }
            }
            if let Some(mesh) = &mut actor.projectile {
                if let Some(shot) = spar.and_then(|game| game.round.shots[i]) {
                    let height = if shot.kind == Special::Spear { 1.43 } else { 1.23 };
                    let rot = Mat4::from_rotation_y(ring::yaw(shot.velocity) + FRAC_PI_2);
                    mesh.place(Mat4::from_translation(world(shot.pos, height)) * rot);
                } else {
                    hide(mesh)
                }
            }
            if let Some(mesh) = &mut actor.freeze {
                if let Some(p) = spar.map(|game| game.round.players[1 - i]).filter(|p| p.motion == Motion::Frozen) {
                    mesh.place(Mat4::from_translation(world(p.pos, 0.)) * Mat4::from_rotation_y(ring::yaw(p.axis)));
                } else {
                    hide(mesh)
                }
            }
        }
        scene::show(Some(scene));
    }
}

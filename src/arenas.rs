//! What the arenas are made of beside their pictures: the walls and floors that hold the fighters, the levels with the
//! places they start at, and the zones of the traps. From the collision meshes and the
//! numbers of the arenas' scripts, written as `arenas.json`. The traps themselves are the game's own (`trap.rs`).

use crate::fights::{Script, Table, calls, script, word};
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::archive::{Archive, Pak, entries};
use ok_pak_common::builder::Vfs;
use serde_json::{Map, Value, json};

const COLLISION: u32 = 6;
/// The call that makes the collision of a number solid, or not.
const SOLID: u32 = 0x39b;
/// Words of a level's row in the table `.._levels`.
const LEVEL: usize = 27;
/// Calls that make a trap's zone, and give it its middle, its two halves or its radius, and its turn.
const ZONE: u32 = 0x2df;
const MIDDLE: u32 = 0x2e1;
const ACROSS: u32 = 0x2e2;
const ALONG: u32 = 0x2e3;
const TURN: u32 = 0x2e4;
const RADIUS: u32 = 0x2e6;
/// What a call is given that the script works out while it runs.
const WORKED_OUT: u32 = 0xbaba_baba;

fn float(w: u32) -> f32 {
    f32::from_bits(w)
}

/// A collision mesh: groups of polygons, each group with the number by which a script turns it on.
fn surfaces(b: &[u8]) -> Result<Vec<(u32, Vec<[f32; 3]>)>> {
    let mut at = 0;
    let mut next = || {
        at += 4;
        word(b, at - 4)
    };
    let mut out = vec![];
    for _ in 0..next()? {
        let (count, id) = (next()?, next()?);
        for _ in 0..count {
            let corners = next()?;
            ensure!((3..=64).contains(&corners), "a collision polygon of {corners} corners");
            let mut polygon = vec![];
            for _ in 0..corners {
                polygon.push([float(next()?), float(next()?), float(next()?)]);
            }
            out.push((id, polygon));
        }
    }
    Ok(out)
}

/// Walls as `[number, x, z, x, z, low, high]`, floors as `[number, height, x, z, x, z, ..]`.
fn collision(archive: &Archive) -> Result<(Vec<Value>, Vec<Value>)> {
    let (mut walls, mut floors) = (vec![], vec![]);
    for item in archive.items.iter().filter(|i| i.kind == COLLISION) {
        for (id, polygon) in surfaces(item.data).with_context(|| item.name.clone())? {
            let low = polygon.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            let high = polygon.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
            if high - low < 0.5 {
                let corners = polygon.iter().flat_map(|p| [p[0], p[2]]).map(f64::from);
                floors.push(json!([f64::from(id), f64::from(low)].into_iter().chain(corners).collect::<Vec<_>>()));
                continue;
            }
            // Its two ends are the corners farthest from each other, seen from above.
            let pairs = polygon.iter().enumerate().flat_map(|(i, a)| polygon[i + 1..].iter().map(move |b| (a, b)));
            let apart = |(a, b): &(&[f32; 3], &[f32; 3])| (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2);
            let (a, b) = pairs.max_by(|a, b| apart(a).total_cmp(&apart(b))).context("a wall without corners")?;
            walls.push(json!([id, a[0], a[2], b[0], b[2], low, high]));
        }
    }
    Ok((walls, floors))
}

/// What stands in an arena by itself and holds the fighters, as `[number, x, z, radius, low, high]`. On the disc it is a
/// polygon of three corners: its foot, its top and a place on its rim. What the script never makes solid is left out.
fn posts(archive: &Archive, s: &Script) -> Result<Vec<Value>> {
    let mut out = vec![];
    let calls = s.functions.iter().flat_map(|(_, body)| calls(body)).filter(|c| c.0 == SOLID);
    let told: Vec<&[u32]> = calls.map(|c| c.1).collect();
    let loose = |id: u32| told.iter().any(|g| *g == [id, 0]) && !told.iter().any(|g| *g == [id, 1]);
    for item in archive.items.iter().filter(|i| i.kind == COLLISION) {
        for (id, polygon) in surfaces(item.data).with_context(|| item.name.clone())? {
            let aside = |a: &[f32; 3], b: &[f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
            let pairs = polygon.iter().flat_map(|a| polygon.iter().map(move |b| (a, b)));
            let upright = pairs.into_iter().find(|(a, b)| b[1] - a[1] > 0.5 && aside(a, b) < 0.01);
            if let (3, Some((foot, top)), false) = (polygon.len(), upright, loose(id)) {
                let radius = polygon.iter().map(|p| aside(foot, p)).fold(0., f32::max);
                out.push(json!([id, foot[0], foot[2], radius, foot[1], top[1]]));
            }
        }
    }
    Ok(out)
}

/// `[height, x, z, x, z, turn of the camera]` of every level: where it is, and where its fighters begin.
fn levels(s: &Script) -> Vec<Value> {
    let table = s.tables.iter().find(|t| t.name.ends_with("_levels") && t.words.len() % LEVEL == 1);
    let rows = table.map_or(&[][..], |t| &t.words[1..]).as_chunks::<LEVEL>().0.iter();
    // The last row is empty.
    rows.filter(|row| row[3..18].iter().any(|w| *w != 0))
        .map(|row| {
            let n = |i: usize| f64::from(float(row[i]));
            json!([n(0), n(3), n(5), n(9), n(11), n(23)])
        })
        .collect()
}

/// Of every level: the light that all of its scenery gets, the light of the fighters, `[red, green, blue, pitch, turn]`
/// of the two that shine on them from a side, and the shadow's `[strength, pitch, turn]`.
fn lights(s: &Script) -> Vec<Value> {
    const AMBIENT: u32 = 1;
    const DIRECTED: u32 = 3;
    let table = s.tables.iter().find(|t| t.name.ends_with("_levels") && t.words.len() % LEVEL == 1);
    let rows = table.map_or(&[][..], |t| &t.words[1..]).as_chunks::<LEVEL>().0.iter();
    // A table begins with its number, by which others name it.
    let of = |number: u32| s.tables.iter().filter(move |t| number != 0 && t.words.first() == Some(&number));
    let list = |set: u32, kind: u32| {
        let named = of(set).flat_map(|t| &t.words[1..]).flat_map(|n| of(*n));
        named.filter(move |t| t.words.get(1) == Some(&kind) && t.words.len() >= 8).collect::<Vec<_>>()
    };
    let color = |t: &&Table| [4, 5, 6].map(|i| f64::from(float(t.words[i])));
    let ambient = |set: u32| {
        list(set, AMBIENT).iter().map(color).fold([0.; 3], |sum, c| [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]])
    };
    rows.filter(|row| row[3..18].iter().any(|w| *w != 0))
        .map(|row| {
            let directed = list(row[20], DIRECTED);
            let directed = directed.iter().filter(|t| t.words.len() >= 10).map(|t| {
                let [r, g, b] = color(t);
                [r, g, b, float(t.words[8]).into(), float(t.words[9]).into()]
            });
            let shadow = [21, 22, 23].map(|i| f64::from(float(row[i])));
            json!({
                "scenery": ambient(row[18]),
                "fighters": ambient(row[20]),
                "directed": directed.take(2).collect::<Vec<[f64; 5]>>(),
                "shadow": shadow,
            })
        })
        .collect()
}

/// The zones that scripts give by plain numbers. `check` is the function that says whether a blow there is one into
/// the trap, `least` the weakest blow that is.
fn zones(s: &Script) -> Vec<Value> {
    let mut out = vec![];
    for (_, body) in &s.functions {
        let mut zone: Option<Map<String, Value>> = None;
        for (call, given) in calls(body) {
            let n: Vec<f64> = given.iter().map(|w| f64::from(float(*w))).collect();
            if call == ZONE {
                out.extend(zone.take());
                if let [kind, id, _, least, check] = given[..]
                    && ![kind, id, least].contains(&WORKED_OUT)
                {
                    let name = (check as usize).checked_sub(1).and_then(|i| s.functions.get(i)).map(|f| &f.0);
                    let all = json!({"kind": kind, "id": id, "least": float(least), "check": name});
                    zone = all.as_object().cloned();
                }
            }
            let Some(zone) = &mut zone else { continue };
            let key = match call {
                MIDDLE => "at",
                ACROSS => "across",
                ALONG => "along",
                TURN => "turn",
                RADIUS => "radius",
                _ => continue,
            };
            if !given.contains(&WORKED_OUT) {
                zone.insert(key.into(), if let [one] = n[..] { json!(one) } else { json!(n) });
            }
        }
        out.extend(zone);
    }
    // Without a place it is one the script works out.
    out.into_iter().filter(|z| z.contains_key("at")).map(Value::Object).collect()
}

/// The arena's own script: the one that has its levels.
fn own(b: &[u8]) -> Result<Option<Script>> {
    let scripts = entries(b, 0)?.into_iter().filter(|e| !e.data.starts_with(b" CES"));
    Ok(scripts.filter_map(|e| script(e.data).ok()).find(|s| !levels(s).is_empty()))
}

/// Writes `arenas.json`.
pub fn convert(disc: &dyn DiscFile, files: &dyn Vfs) -> Result<()> {
    let mut pak = Pak::open(disc)?;
    let mut out = Map::new();
    for entry in pak.entries.clone() {
        // (Konquest's maps have levels too, and are not fought in)
        if entry.name.starts_with("kon_") || entry.name.starts_with("kq_") {
            continue;
        }
        let bytes = pak.read(&entry)?;
        let Ok(Some(own)) = own(&bytes) else { continue };
        let archive = Archive::parse(&entry.name, &bytes)?;
        let (walls, floors) = collision(&archive).with_context(|| entry.name.clone())?;
        let posts = posts(&archive, &own).with_context(|| entry.name.clone())?;
        out.insert(
            entry.name.clone(),
            json!({"levels": levels(&own), "lights": lights(&own), "walls": walls, "posts": posts, "floors": floors, "zones": zones(&own)}),
        );
    }
    if out.is_empty() {
        return Ok(());
    }
    files.write("arenas.json", &serde_json::to_vec(&out)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_collision_mesh_is_walls_and_floors() -> Result<()> {
        let mut b = vec![];
        let mut put = |words: &[u32]| words.iter().for_each(|w| b.extend(w.to_le_bytes()));
        put(&[2, 1, 1, 3]);
        put(&[0., 1., 0., 4., 1., 0., 0., 1., 4_f32].map(f32::to_bits));
        put(&[1, 41, 4]);
        put(&[0., 1., 5., 3., 1., 5., 3., 4., 5., 0., 4., 5_f32].map(f32::to_bits));
        let archive = Archive {
            name: String::new(),
            items: vec![ok_mk_deception_converter::archive::Item {
                section: 0,
                kind: COLLISION,
                name: String::new(),
                data: &b,
            }],
        };
        let (walls, floors) = collision(&archive)?;
        assert_eq!(floors, [json!([1., 1., 0., 0., 4., 0., 0., 4.])]);
        assert_eq!(walls.len(), 1);
        assert_eq!(walls[0].as_array().map(|w| (w[0].clone(), w[5].clone())), Some((json!(41), json!(1.))));
        assert!(surfaces(&b[..b.len() - 4]).is_err());
        Ok(())
    }

    #[test]
    fn the_disc_has_the_shape_of_every_arena() -> Result<()> {
        let Some(path) = std::env::var_os("MKD_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let dir = tempfile::tempdir()?;
        convert(disc.data()?, &ok_converter_common::io::StdFs(dir.path().into()))?;
        let bytes = std::fs::read(dir.path().join("arenas.json"))?;
        if let Some(to) = std::env::var_os("OK_ARENAS_JSON") {
            std::fs::write(to, &bytes)?;
        }
        let all: Map<String, Value> = serde_json::from_slice(&bytes)?;
        let list = |id: &str, what: &str| all[id][what].as_array().cloned().unwrap_or_default();
        // The Pit: eight walls, one floor, and a trap along each side.
        assert_eq!([list("thepit", "walls").len(), list("thepit", "floors").len()], [8, 1]);
        assert_eq!(list("thepit", "zones").len(), 4);
        assert_eq!(list("thepit", "zones")[0]["at"], json!([10.75, 0., 0.]));
        // The Foundry has four pillars, and the tower of the Red Dragon is there beside the gem; the ring about that is not.
        assert_eq!(list("hellsfoundry", "posts").len(), 4);
        let numbers: Vec<_> = list("reddragon", "posts").iter().map(|p| p[0].clone()).collect();
        assert_eq!(numbers, [61, 161]);
        assert_eq!(["yinyang", "slaughterhouse", "thepit"].map(|id| list(id, "posts").len()), [6, 2, 0]);
        let light = &list("livingforest", "lights")[0];
        assert_eq!(light["scenery"][0].as_f64().map(|n| n as f32), Some(0.05));
        assert_eq!(light["directed"].as_array().map(Vec::len), Some(2));
        assert_eq!(list("dragonmountain", "lights").len(), 3);
        assert_eq!(["skytemple", "dragonmountain", "courtyard"].map(|id| list(id, "levels").len()), [4, 3, 1]);
        Ok(())
    }
}

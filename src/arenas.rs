//! What the arenas are made of beside their pictures: the walls and floors that hold the fighters, the levels with the
//! places they start at, the zones of the traps, and the scenery that scrolls. From the collision meshes and the
//! numbers of the arenas' scripts, written as `arenas.json`. The traps themselves are the game's own (`trap.rs`).

use crate::fights::{Script, calls, script, word};
use anyhow::{Context, Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::archive::{Archive, Pak, entries};
use ok_pak_common::builder::Vfs;
use serde_json::{Map, Value, json};

const COLLISION: u32 = 6;
/// Words of a level's row in the table `.._levels`.
const LEVEL: usize = 27;
/// Calls that make a trap's zone, and give it its middle, its two halves or its radius, and its turn.
const ZONE: u32 = 0x2df;
const MIDDLE: u32 = 0x2e1;
const ACROSS: u32 = 0x2e2;
const ALONG: u32 = 0x2e3;
const TURN: u32 = 0x2e4;
const RADIUS: u32 = 0x2e6;
/// Makes an object's picture scroll.
const SCROLL: u32 = 0x306;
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

/// `[object, u, v]`: how far its picture goes in a tick.
fn scrolls(s: &Script) -> Vec<Value> {
    let all = s.functions.iter().flat_map(|f| calls(&f.1)).filter(|c| c.0 == SCROLL && c.1.len() == 6);
    all.filter(|c| !c.1[..3].contains(&WORKED_OUT)).map(|c| json!([c.1[0], float(c.1[1]), float(c.1[2])])).collect()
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
        let (walls, floors) = collision(&Archive::parse(&entry.name, &bytes)?).with_context(|| entry.name.clone())?;
        out.insert(
            entry.name.clone(),
            json!({"levels": levels(&own), "walls": walls, "floors": floors, "zones": zones(&own), "scrolls": scrolls(&own)}),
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
        assert_eq!(["skytemple", "dragonmountain", "courtyard"].map(|id| list(id, "levels").len()), [4, 3, 1]);
        assert!(list("fortress", "scrolls").iter().any(|s| s[0] == 110));
        Ok(())
    }
}

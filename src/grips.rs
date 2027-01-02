//! What a clip has besides the body, which the converter leaves out: the shapes of the hands, and where the weapons are
//! in them. Written as `hands.json`, the shapes by their number on the disc, and a `grips.json` beside each fighter.

use crate::effects::{FINISH, half, keys, turned};
use crate::fights::{ARMS, word};
use anyhow::{Context, Result};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::archive::{ANIMATION, Pak, entries};
use ok_pak_common::builder::Vfs;
use serde_json::{Map, Value, json};

const HANDS: &str = "misc_anims_list";
/// How many shapes there are for people, before those of the dragon king.
const SHAPES: usize = 50;

/// A shape: how each of the left hand's eleven joints is turned.
fn shape(b: &[u8]) -> Result<Value> {
    let turn = |t: usize| {
        let at = word(b, 0x44 + t * 12)? as usize + 4;
        let parts = (0..4).map(|i| Ok(word(b, at + i * 4)? as i32 as f64 / f64::from(1_u32 << 31)));
        parts.collect::<Result<Vec<_>>>()
    };
    Ok(json!((0..11).map(turn).collect::<Result<Vec<_>>>()?))
}

/// The hands, left and right: from which frame they have which shape. The weapons: their turns, those of their further
/// parts from one to the next, and their place: which point (in mm) of which part is at which joint, and where at that.
fn grips(b: &[u8]) -> Result<Option<Value>> {
    // None of the dense clips has any.
    if !b.starts_with(b"MKA\x03") || word(b, 44)? & 1 != 0 {
        return Ok(None);
    }
    let frames = word(b, 24)?;
    let mut hands = [json!([]), json!([])];
    let none = json!({ "turns": [], "bends": [[], [], []], "place": [] });
    let mut weapons = [none.clone(), none];
    let mut any = false;
    for t in 0..(word(b, 28)? as usize).min(b.len() / 12) {
        let entry = 0x3c + t * 12;
        let (kind, joint, from) = (word(b, entry)?, word(b, entry + 4)?, word(b, entry + 8)? as usize);
        match (kind, joint) {
            (5, 24 | 25) => {
                let known = keys(b, from, frames, 4)?.into_iter().filter(|(_, k)| half(k, 1) >= 0);
                hands[joint as usize - 24] = known.map(|(frame, k)| json!([frame, half(k, 1) >> 8])).collect();
            }
            (4, 0x10000 | 0x20000) => {
                let turns = keys(b, from, frames, 8)?.into_iter().map(|(frame, k)| turned(frame, k));
                weapons[(joint >> 16) as usize - 1]["turns"] = turns.collect();
            }
            (4, 0x10001..=0x10003) => {
                let turns = keys(b, from, frames, 8)?.into_iter().map(|(frame, k)| turned(frame, k));
                weapons[0]["bends"][joint as usize - 0x10001] = turns.collect();
            }
            (7, 0x10000 | 0x20000) => {
                let place = keys(b, from, frames, 20)?.into_iter();
                let place = place.map(|(at, k)| {
                    let [x, y, z, part, _, joint, a, b, c] = std::array::from_fn(|i| half(k, i + 1));
                    json!([at, x, y, z, part.max(0), joint, a, b, c])
                });
                weapons[(joint >> 16) as usize - 1]["place"] = place.collect();
            }
            _ => continue,
        }
        any = true;
    }
    Ok(any.then(|| json!({ "hands": hands, "weapons": weapons })))
}

fn read(disc: &dyn DiscFile, mut write: impl FnMut(&str, Value) -> Result<()>) -> Result<()> {
    let mut pak = Pak::open(disc)?;
    for name in FINISH.iter().map(|f| f.0).chain(["fatalityanims", HANDS]).chain(ARMS) {
        // A disc without a fighter gets no file for them.
        let Some(entry) = pak.find(name) else { continue };
        let bytes = pak.read(&entry)?;
        let mut all = Map::new();
        for entry in entries(&bytes, 0)?.into_iter().filter(|e| e.data.starts_with(b" CES")) {
            for clip in entries(entry.data, 0)?.into_iter().filter(|c| c.kind == ANIMATION) {
                if let Some(found) = grips(clip.data)? {
                    all.insert(clip.name.to_uppercase(), found);
                }
            }
            // Its number is the place in the list, and some places are empty.
            let count = word(entry.data, 16)? as usize;
            let of = |i: usize, n: usize| Ok::<_, anyhow::Error>(word(entry.data, 28 + i * 16 + n * 4)? as usize);
            if name == HANDS && entries(entry.data, 0)?.first().is_some_and(|c| c.name.starts_with("HAND_")) {
                let mut shapes = vec![];
                for i in 0..count.min(SHAPES) {
                    let (at, size) = (of(i, 1)?, of(i, 2)?);
                    let clip = entry.data.get(at..at + size).context("a shape of a hand is outside its list")?;
                    shapes.push(if size == 0 { json!([]) } else { shape(clip)? });
                }
                write("hands.json", json!(shapes))?;
            }
        }
        write(&format!("{name}/grips.json"), Value::Object(all))?;
    }
    Ok(())
}

pub fn convert(disc: &dyn DiscFile, out: &dyn Vfs) -> Result<()> {
    read(disc, |name, value| out.write(name, &serde_json::to_vec(&value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disc_says_how_hands_close_and_where_weapons_are() -> Result<()> {
        assert!(grips(b"MKA").is_ok_and(|v| v.is_none()) && grips(b"MKA\x03").is_err());
        let Some(path) = std::env::var_os("MKD_DISC") else { return Ok(()) };
        let disc = ok_converter_common::disc::Disc::open_path(std::path::Path::new(&path))?;
        let mut all = Map::new();
        read(disc.data()?, |name, value| {
            if let Some(to) = std::env::var_os("OK_GRIPS_DIR") {
                let to = std::path::Path::new(&to).join(name);
                std::fs::create_dir_all(to.parent().context("no folder")?)?;
                std::fs::write(to, serde_json::to_vec(&value)?)?;
            }
            all.insert(name.to_owned(), value);
            Ok(())
        })?;
        let hands = all["hands.json"].as_array().context("no hands")?;
        // The fingers of a fist are bent; there is no leopard.
        assert!(hands.len() == SHAPES && hands[16][5][2].as_f64().is_some_and(|z| z < -0.5));
        assert_eq!(hands[25], json!([]));
        let deaths = &all["fatalityanims/grips.json"];
        // Baraka makes a fist of his right hand. Jade has her spear by its end, in the same hand.
        assert_eq!(deaths["FAT_ANI_2__FT_BARAKA_2_ATTACKER"]["hands"][1][2], json!([43, 16]));
        let spear = &deaths["FAT_ANI_4__FT_SPEAR2HEAD_1_OUT"]["weapons"][0];
        assert_eq!(spear["place"][0], json!([0, -69, -18, 990, 0, 25, 0, 0, 0]));
        assert!(spear["turns"].as_array().is_some_and(|t| t.len() > 200));
        // Liu Kang has the nunchaku by its far stick.
        let nunchaku = &all["liukang/grips.json"]["STANCE__NK_STANCE"]["weapons"][0];
        assert_eq!(nunchaku["place"][0], json!([0, -18, -45, -75, 3, 25, -89, -15, 0]));
        assert!(nunchaku["bends"][2].as_array().is_some_and(|t| !t.is_empty()));
        Ok(())
    }
}

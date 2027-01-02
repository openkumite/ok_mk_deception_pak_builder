//! A fighter as the disc has them, for this game and for others that they are guests of: the body with its clips, the
//! weapons in the hands, and what they throw.
use crate::book::{Book, Fight};
use crate::fx::{self, Read};
use crate::grip::{self, Grip, Mount};
use crate::moves::{self, Moves};
use anyhow::{Context, Result, anyhow, ensure};
use kumite_assets::console::formats::gltf_model::ModelData;
use std::collections::HashMap;

/// What all fighters share.
pub struct Shelf<'a> {
    read: Read<'a>,
    hands: grip::Shapes,
    pub common: ModelData,
    pub books: HashMap<String, Fight>,
    pub files: fx::Files,
}

pub struct Kit {
    pub model: ModelData,
    pub moves: Moves,
    pub weapons: Vec<(Grip, ModelData)>,
    /// How many of them they fight with.
    pub used: usize,
    pub projectile: Option<ModelData>,
    /// The ice about whom they freeze.
    pub freeze: Option<ModelData>,
    /// What Bo' Rai Cho drinks from, and whether it is the canteen.
    pub drink: Option<(ModelData, bool)>,
}

/// A file a pak may lack: without them hands stay open, nothing sparks, and the general rules hold.
fn optional<T: Default + serde::de::DeserializeOwned>(read: Read, file: &str) -> T {
    read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

const JUMP: &str = "JUMP_UP__";

impl<'a> Shelf<'a> {
    pub fn open(read: Read<'a>) -> Result<Self> {
        let (hands, common) = (optional(read, "hands.json"), ModelData::empty());
        let mut shelf =
            Self { read, hands, common, books: optional(read, "fights.json"), files: optional(read, "effects.json") };
        shelf.common = shelf.clips("misc_anims_list")?;
        moves::falling(&mut shelf.common, &shelf.files.falls);
        Ok(shelf)
    }

    /// The clips that several fighters have.
    pub fn clips(&self, from: &str) -> Result<ModelData> {
        let bytes = (self.read)(&format!("{from}/costume.glb"))?;
        let mut model = ModelData::from_glb_with(&bytes, None, &|_| false).map_err(|e| anyhow!(e))?;
        self.fit(&mut model, from);
        Ok(model)
    }

    fn fit(&self, model: &mut ModelData, from: &str) {
        grip::fit(model, &self.hands, &optional(self.read, &format!("{from}/grips.json")));
    }

    /// `name` is of their archive: `scorpion_alt`.
    pub fn fighter(&self, name: &str) -> Result<Kit> {
        let id = name.trim_end_matches("_alt");
        let bytes = (self.read)(&format!("{name}/costume.glb")).context("Missing fighter")?;
        let mut model = ModelData::from_glb_with(&bytes, None, &|_| true).map_err(|e| anyhow!(e))?;
        self.fit(&mut model, id);
        // Most have no upright jump of their own: the disc has the same one with each of the six who do.
        if !model.clips.keys().any(|n| n.starts_with(JUMP))
            && let Ok(other) = self.clips("scorpion")
        {
            for (name, clip) in other.clips.iter().filter(|c| c.0.starts_with(JUMP)) {
                moves::adopt(&mut model, name, clip, &other.nodes);
            }
        }
        let book = self.books.get(id).map(Book::new).unwrap_or_default();
        let mut moves = moves::prepare(&bytes, &mut model, &self.common, book);
        ensure!(!model.clips.is_empty() && !model.joints.is_empty(), "Missing fighter animations");
        let object = |key: &str| -> Result<Option<ModelData>> {
            let Ok(bytes) = (self.read)(&format!("{name}/{key}.glb")) else { return Ok(None) };
            let model = ModelData::from_glb_with(&bytes, None, &|name| !name.ends_with("_stumps"));
            model.map(Some).map_err(|e| anyhow!(e))
        };
        let mut weapons = Vec::new();
        if moves.weapon_ready() && crate::roster::fighter(name).is_some_and(|f| f.weapon_style().is_some()) {
            let key = match id {
                "mileena" => "sai",
                "kenshi" => "ninjasword",
                _ => "weapon",
            };
            for mount in Mount::for_fighter(id) {
                let Some(weapon) = object(key)? else { break };
                weapons.extend(Grip::new(&model, &weapon, mount).map(|grip| (grip, weapon)));
            }
        }
        // Only Shujinko's finishing move has two.
        let used = if id == "shujinko" { 1 } else { weapons.len() };
        if !weapons.is_empty() {
            moves.measure(&model, &weapons.iter().take(used).map(|w| w.0).collect::<Vec<_>>(), 2..3);
        }
        let projectile = match id {
            "subzero" => object("iceball")?,
            "scorpion" => object("spear")?,
            "nightwolf" => object("arrow")?,
            "noobsmoke" => object("noobstar")?,
            "dairou" | "ermac" => object("projectile")?,
            "skab" => object("skull")?,
            "sindel" => object("projtile")?,
            "tanya" => object("blade")?,
            _ => None,
        };
        let freeze = if id == "subzero" { object("iceblock")? } else { None };
        let mut drink = None;
        if id == "boraicho" {
            drink = object("gourd")?.map(|m| (m, false));
            if drink.is_none() {
                drink = object("canteen")?.map(|m| (m, true));
            }
        }
        Ok(Kit { model, moves, weapons, used, projectile, freeze, drink })
    }
}

/// Of the two bodies that Noob and Smoke have in one model, the style whose part this is, by its texture.
pub fn twin(model: &ModelData, texture: &str) -> Option<usize> {
    let two = model.images.iter().any(|t| t.name == "stump_noob");
    let smoke = matches!(texture, "body_remix" | "head" | "robo_stump") || texture.starts_with("sm_");
    two.then_some(usize::from(smoke))
}

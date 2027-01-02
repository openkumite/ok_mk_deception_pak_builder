//! The converter's index is also the runtime catalogue. No filenames or roster from a particular disc are required.
use anyhow::{Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
struct Manifest {
    pack: String,
    format: u32,
    archives: Vec<Archive>,
}

#[derive(Deserialize)]
pub struct Asset {
    pub name: String,
    pub file: String,
}

#[derive(Deserialize)]
pub struct Archive {
    pub name: String,
    pub category: String,
    pub models: Vec<Asset>,
    pub images: Vec<Asset>,
}

pub struct Section {
    pub name: String,
    pub archives: Vec<Archive>,
}

pub fn sections(bytes: &[u8]) -> Result<Vec<Section>> {
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    ensure!(manifest.pack == "mkd" && manifest.format == 1, "Unsupported conversion");
    let mut sections: Vec<Section> = Vec::new();
    for mut a in manifest.archives {
        if a.models.is_empty() && a.images.is_empty() {
            continue;
        }
        // Show the main model before the loose props in the archive.
        a.models.sort_by_key(|m| !matches!(m.name.as_str(), "COSTUME" | "BACKGROUND" | "TILES"));
        if let Some(s) = sections.iter_mut().find(|s| s.name == a.category) {
            s.archives.push(a);
        } else {
            sections.push(Section { name: a.category.clone(), archives: vec![a] });
        }
    }
    let order = ["Fighters", "Arenas", "Konquest", "Minigames", "Menus", "Krypt"];
    sections.sort_by_key(|s| order.iter().position(|&name| name == s.name).unwrap_or(order.len()));
    ensure!(!sections.is_empty(), "Empty gallery");
    Ok(sections)
}

pub enum Item<'a> {
    Picture(&'a Asset),
    Model(&'a Asset),
    Scene(Vec<&'a Asset>),
}

impl Archive {
    fn scene(&self) -> bool {
        self.models.iter().any(|m| matches!(m.name.as_str(), "BACKGROUND" | "TILES"))
    }

    pub fn map(&self) -> bool {
        self.category == "Konquest" && self.name.starts_with("kon_")
    }

    pub fn pictures_start(&self) -> usize {
        self.models.len() + usize::from(self.scene())
    }

    pub fn len(&self) -> usize {
        self.pictures_start() + self.images.len()
    }

    pub fn item(&self, n: usize) -> Item<'_> {
        if n >= self.pictures_start() {
            Item::Picture(&self.images[n - self.pictures_start()])
        } else if n == 0 && self.scene() {
            // These parts use one coordinate system. A map is viewed from outside the sky dome.
            Item::Scene(
                self.models
                    .iter()
                    .filter(|m| match m.name.as_str() {
                        "BACKGROUND" | "TILES" | "OBJECTS" => true,
                        "SKY" => !self.map(),
                        // What the scripts hang up where it was made.
                        "SKYTEMPLE_BANNERS" | "KP_BANNERS" | "NB_LIGHTBEAMS" => true,
                        _ => false,
                    })
                    .collect(),
            )
        } else {
            Item::Model(&self.models[n - usize::from(self.scene())])
        }
    }
}

pub fn cycle(n: usize, by: isize, len: usize) -> usize {
    (n as isize + by).rem_euclid(len as isize) as usize
}

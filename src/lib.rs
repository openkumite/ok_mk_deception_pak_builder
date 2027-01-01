//! The player's PS2 disc and the game's WebAssembly logic become a standalone OpenKumite pak.

mod arenas;
mod effects;
mod fights;
mod grips;
mod media;
use anyhow::{Result, ensure};
use ok_converter_common::io::DiscFile;
use ok_mk_deception_converter::pack;
use ok_pak_common::builder::{Game, Input, InputKind, Job, Out, Pak, PakBuilder, Renamed, Sources, Vfs};

const LOGIC: &[u8] = include_bytes!("../logic/mk_deception.wasm");
const TITLE: &str = "Mortal Kombat: Deception";

pub const GAME: Game = Game {
    id: pack::KIND,
    name: TITLE,
    version: env!("CARGO_PKG_VERSION"),
    // The converter's format, and what this builder adds to it: 1 the announcer's calls and fights.json,
    // 5 arenas.json and the numbers of the scenery.
    data: pack::FORMAT as u32 * 100 + 5,
    stage: Some("BETA"),
    inputs: &[Input {
        id: pack::KIND,
        name: TITLE,
        about: "PlayStation 2, USA (SLUS-20881). Arcade, solo, versus, practice and gallery.",
        choose: "Choose the disc image (.chd, .iso, .cue with its .bin files, or an archive of it).",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 1_390_000_000,
        optional: &[],
    }],
};

/// All a match needs beside the converter's archives, for this game's pak and for others with its fighters: moves,
/// effects, grips and arenas go to the `archives`, sounds and music to `media`.
pub fn add(disc: &dyn DiscFile, job: &Job, archives: &dyn Vfs, media: &dyn Vfs) -> Result<()> {
    media::sounds(disc, job, media)?;
    fights::convert(disc, archives)?;
    effects::convert(disc, archives)?;
    grips::convert(disc, archives)?;
    arenas::convert(disc, archives)
}

pub struct Deception;

impl PakBuilder for Deception {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }

    fn logic(&self) -> &'static [u8] {
        LOGIC
    }

    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let disc = job.disc(from, GAME.id)?;
        let files = job.folder(GAME.id);
        // Pak::take supplies "assets/". Keep the converter's manifest beside the archives it indexes.
        let dest = Renamed { to: &files, name: &|path| Some(path.strip_prefix("assets/").unwrap_or(path).to_owned()) };
        let index = pack::convert(&job.ctx(&dest), disc.data()?, &[])?;
        let usable = index["archives"].as_array().is_some_and(|archives| {
            archives
                .iter()
                .any(|a| ["models", "images"].iter().any(|k| a[*k].as_array().is_some_and(|v| !v.is_empty())))
        });
        ensure!(usable, "the disc contains no viewable assets");
        (job.log)("[pak] Writing the game and converted assets");
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        // Work folders list files in name order, independent of the conversion threads' completion order.
        pak.take(&files)?;
        add(disc.data()?, job, &pak, &pak)?;
        media::movies(disc.data()?, job, &pak)?;
        pak.finish()
    }
}

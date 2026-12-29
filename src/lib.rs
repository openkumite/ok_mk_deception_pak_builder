//! The player's PS2 disc and the game's WebAssembly logic become a standalone OpenKumite pak.

mod effects;
mod fights;
mod grips;
mod media;
use anyhow::{Result, ensure};
use ok_mk_deception_converter::pack;
use ok_pak_common::builder::{Game, Input, InputKind, Job, Out, Pak, PakBuilder, Renamed, Sources};

const LOGIC: &[u8] = include_bytes!("../logic/mk_deception.wasm");
const TITLE: &str = "Mortal Kombat: Deception";

pub const GAME: Game = Game {
    id: pack::KIND,
    name: TITLE,
    version: env!("CARGO_PKG_VERSION"),
    // The converter's format, and what this builder adds to it: 1 the announcer's calls and fights.json.
    data: pack::FORMAT as u32 * 100 + 4,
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
        media::convert(disc.data()?, job, &pak)?;
        fights::convert(disc.data()?, &pak)?;
        effects::convert(disc.data()?, &pak)?;
        grips::convert(disc.data()?, &pak)?;
        pak.finish()
    }
}

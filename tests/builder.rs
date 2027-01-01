//! Exercise the same builder that ships in the module with an entirely synthetic disc and optionally the player's disc.
use anyhow::Result;
use kumite_pak::Pak;
use ok_mk_deception_pak_builder::{Deception, GAME};
use ok_pak_common::builder::{Files, InputKind, PakBuilder, Source, Sources};
use ok_pak_common::cli::build_file;
use serde_json::Value;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::AtomicU64;

fn build(game: &str, disc: Option<&Path>, out: &Path, stop: bool) -> Result<()> {
    let mut sources = Sources::new();
    if let Some(path) = disc {
        sources.insert("mkd".into(), Source { files: Files::at(path, InputKind::Image)?, skip: vec![] });
    }
    build_file(&Deception, game, &sources, out, &|_| {}, &|| stop, &AtomicU64::default())
}

#[test]
fn errors_and_cancellation_leave_a_previous_pak_intact() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mkd.pak");
    let bad = dir.path().join("bad.iso");
    fs::write(&path, b"old")?;
    fs::write(&bad, [0; 40960])?;
    for (game, disc, stop, reason) in [
        ("other", None, false, "no game"),
        ("mkd", None, false, "disc is missing"),
        ("mkd", Some(bad.as_path()), true, "cancelled"),
        ("mkd", Some(bad.as_path()), false, ""),
    ] {
        let err = build(game, disc, &path, stop).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
        assert_eq!(fs::read(&path)?, b"old");
        assert!(!path.with_extension("work").exists() && !path.with_extension("part").exists());
    }
    Ok(())
}

#[test]
fn the_module_and_cli_describe_one_required_disc() {
    let [game] = Deception.games() else { panic!("one game") };
    let [input] = game.inputs else { panic!("one input") };
    assert_eq!((game.id, input.id, input.kind, input.required), ("mkd", "mkd", InputKind::Image, true));
    assert_eq!(game.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(game.stage, Some("BETA"));
    assert_eq!(game.data, ok_mk_deception_converter::pack::FORMAT as u32 * 100 + 5);
    for export in ["kumite_start", "kumite_tick", "kumite_draw", "kumite_api"] {
        assert!(Deception.logic().windows(export.len()).any(|w| w == export.as_bytes()));
    }
}

fn verify(path: &Path, counts: (usize, usize, usize)) -> Result<()> {
    let mut pak = Pak::open(BufReader::new(File::open(path)?))?;
    pak.verify()?;
    assert_eq!(pak.manifest().id, GAME.id);
    assert_eq!(pak.manifest().data, GAME.data);
    assert_eq!(pak.logic()?, Deception.logic());
    let m: Value = serde_json::from_slice(&pak.read("assets/manifest.json")?)?;
    assert_eq!(m["pack"], GAME.id);
    assert_eq!(m["source"], "SLUS-20881");
    let archives = m["archives"].as_array().unwrap();
    let count = |k: &str| archives.iter().map(|a| a[k].as_array().unwrap().len()).sum::<usize>();
    assert_eq!((archives.len(), count("models"), count("images")), counts);
    let names = pak.names()?;
    let inventory = |dir: &str, ext: &str| names.iter().filter(|p| p.starts_with(dir) && p.ends_with(ext)).count();
    if counts.0 == 1 {
        // A disc without the sound and movie banks must never get replacement media.
        assert_eq!(names.len(), 3 + counts.1 + counts.2);
    } else {
        let sfx = inventory("assets/sfx/", ".wav");
        let tracks = inventory("assets/music/", ".wav");
        let films = inventory("assets/movie/", ".wav");
        let chunks = inventory("assets/movie/", ".m2v");
        assert_eq!((sfx, tracks, films, chunks), (418, 20, 4, 359));
        assert_eq!(names.len(), 34 + counts.1 + counts.2 + sfx + tracks + films + chunks);
        let loops: std::collections::BTreeMap<String, u32> =
            serde_json::from_slice(&pak.read("assets/music/loops.json")?)?;
        assert_eq!(loops.len(), tracks);
        for (key, at) in loops {
            let path = format!("assets/music/{key}.wav");
            let h = pak.read_part(&path, 0, 44)?;
            assert_eq!(&h[..4], b"RIFF");
            assert_eq!(&h[22..28], &[2, 0, 0, 125, 0, 0]);
            assert!(pak.size(&path).unwrap() > 44 + 4 * u64::from(at));
        }
        for name in ["TITLEW", "LOGOW", "OPENINGW", "QUADW"] {
            let path = format!("assets/movie/{name}");
            assert_eq!(pak.read_part(&format!("{path}/0.m2v"), 0, 4)?, [0, 0, 1, 0xb3]);
            assert_eq!(&pak.read_part(&format!("{path}/audio.wav"), 0, 4)?, b"RIFF");
        }
    }
    for (key, magic) in [("models", b"glTF"), ("images", b"\x89PNG")] {
        for asset in archives.iter().flat_map(|a| a[key].as_array().unwrap()) {
            let path = format!("assets/{}", asset["file"].as_str().unwrap());
            assert_eq!(&pak.read_part(&path, 0, 4)?, magic, "{path}");
        }
    }
    Ok(())
}

#[test]
fn one_picture_from_a_synthetic_disc() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let disc = dir.path().join("tiny.iso");
    let out = dir.path().join("tiny.pak");
    fs::write(&disc, tiny())?;
    build("mkd", Some(&disc), &out, false)?;
    verify(&out, (1, 0, 1))?;
    let bytes = fs::read(&out)?;
    build("mkd", Some(&disc), &out, false)?;
    assert_eq!(bytes, fs::read(&out)?);
    Ok(())
}

#[test]
fn whole_disc() -> Result<()> {
    let Some(disc) = std::env::var_os("MKD_DISC") else { return Ok(()) };
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("mkd.pak");
    build("mkd", Some(Path::new(&disc)), &out, false)?;
    verify(&out, (145, 1196, 7886))
}

// Synthetic ISO/SEC fixture adapted from ok_mk_deception_converter/tests/pack.rs (MIT).
fn put(b: &mut Vec<u8>, at: usize, data: &[u8]) {
    b.resize(b.len().max(at + data.len()), 0);
    b[at..at + data.len()].copy_from_slice(data);
}

fn words(b: &mut Vec<u8>, at: usize, v: &[u32]) {
    v.iter().enumerate().for_each(|(i, w)| put(b, at + i * 4, &w.to_le_bytes()));
}

/// An ISO image of these files in its root folder.
fn disc(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut dir, mut sectors, mut lba) = (Vec::new(), vec![Vec::new(); 19], 19);
    for (name, data) in files {
        let mut r = vec![0u8; 33 + name.len()];
        r[0] = r.len() as u8;
        words(&mut r, 2, &[lba]);
        words(&mut r, 10, &[data.len() as u32]);
        r[32] = name.len() as u8;
        put(&mut r, 33, name.as_bytes());
        dir.extend(r);
        sectors.extend(data.chunks(2048).map(<[u8]>::to_vec));
        lba = sectors.len() as u32;
    }
    put(&mut sectors[16], 1, b"CD001");
    words(&mut sectors[16], 158, &[18]);
    words(&mut sectors[16], 166, &[2048]);
    sectors[18] = dir;
    let mut image = vec![0; sectors.len() * 2048];
    sectors.iter().enumerate().for_each(|(i, s)| put(&mut image, i * 2048, s));
    image
}

/// A SEC of one entry.
fn sec(kind: u32, name: &str, data: &[u8]) -> Vec<u8> {
    let mut b = b" CES".to_vec();
    words(&mut b, 16, &[1]);
    words(&mut b, 28, &[kind, 128, data.len() as u32, 0]);
    put(&mut b, 44, name.as_bytes());
    put(&mut b, 128, data);
    b
}

/// The game's disc with one archive, `tiny`, of one 32-bit 2x2 texture.
fn tiny() -> Vec<u8> {
    let mut t = vec![0; 0x180 + 0x50];
    let sizes = 1 + 8 + 12 + 8 + 12 + 12 + 24;
    words(&mut t, sizes, &[2, 2, 32]);
    words(&mut t, sizes + 48, &[0x60]);
    words(&mut t, 0x180 + 0x18, &[0x51]);
    t.extend([[255, 0, 0, 128], [0, 255, 0, 128], [0, 0, 255, 64], [0, 0, 0, 0]].concat());
    let archive = sec(0, "SECTION", &sec(2, "HUD_TINY", &t));
    let mut pak = b" KAP".to_vec();
    words(&mut pak, 8, &[1, 16]);
    words(&mut pak, 16, &[0, 100, archive.len() as u32]);
    put(&mut pak, 28, b"\\ps2dvd\\art\\Tiny.ssf");
    put(&mut pak, 100, &archive);
    disc(&[("SYSTEM.CNF;1", b"BOOT2 = cdrom0:\\SLUS_208.81;1"), ("MKDA.PAK;1", &pak)])
}

#[test]
fn run_the_pak_in_openkumite() -> Result<()> {
    let (Some(engine), Some(pak)) = (std::env::var_os("OPENKUMITE"), std::env::var_os("OK_MKD_PAK")) else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let shot = dir.path().join("shot.png");
    // From the title into a quick CPU match, then the first exchanges. Every input value lasts 60 ticks.
    let render = |frames: &str, pads: &str| -> Result<Vec<u8>> {
        let result = std::process::Command::new(&engine)
            .arg(&pak)
            .args(["--size", "960x640", "--frames", frames, "--pads", pads, "--shot"])
            .arg(&shot)
            .env("OPENKUMITE_SAVE_DIR", dir.path())
            .output()?;
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let bytes = fs::read(&shot)?;
        assert!(bytes.starts_with(b"\x89PNG"));
        fs::remove_file(&shot)?;
        Ok(bytes)
    };
    let setup = render("12", "0")?;
    let playing = render("149", "8,0,1")?;
    let paused = render("205", "8,0,1,256")?;
    assert_ne!(playing.len(), paused.len());
    assert!(setup != playing);
    Ok(())
}

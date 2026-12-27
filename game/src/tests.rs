use super::*;
use sdk::Call;
use std::fs::File;
use std::io::BufReader;

#[test]
fn navigation_uses_only_nonempty_archives() -> Result<()> {
    let m = br#"{"pack":"mkd","format":1,"archives":[
        {"category":"Menus","name":"empty","images":[],"models":[]},
        {"category":"Arenas","name":"place","images":[],"models":[
            {"name":"SKY","file":"s.glb"},{"name":"BACKGROUND","file":"b.glb"},{"name":"PROP","file":"p.glb"}]},
        {"category":"Fighters","name":"a","models":[{"name":"COSTUME","file":"f.glb"}],
         "images":[{"name":"icon","file":"icon.png"}]},
        {"category":"Fighters","name":"b","models":[],"images":[{"name":"only","file":"only.png"}]}
    ]}"#;
    let mut g = Gallery::open(m)?;
    assert_eq!(g.sections.len(), 2);
    assert_eq!(g.archive().name, "a");
    g.select(Key::Button(0));
    assert!(matches!(g.archive().item(g.at.item), Item::Picture(_)));
    g.select(Key::Button(2));
    assert_eq!(g.at.item, 0);
    g.select(Key::Up);
    assert_eq!(g.archive().name, "b");
    g.select(Key::Left);
    assert!(matches!(g.archive().item(0), Item::Scene(files) if files.len() == 2));
    assert_eq!(g.archive().len(), 4);
    g.select(Key::Right);
    assert_eq!(g.archive().name, "a");
    Ok(())
}

#[test]
fn invalid_catalogues_are_rejected() {
    for data in [r"{}", r#"{"pack":"mkd","format":1,"archives":[]}"#, r#"{"pack":"other","format":1,"archives":[]}"#] {
        assert!(Gallery::open(data.as_bytes()).is_err());
    }
}

#[test]
fn browse_the_pak() -> Result<()> {
    let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::Exit(error) | Call::Log(error) => panic!("{error}"),
        Call::Scene(Some(s)) => {
            assert!(s.eye.into_iter().chain(s.target).all(f32::is_finite));
            assert!(!s.meshes.is_empty());
            Some(Vec::new())
        }
        _ => Some(Vec::new()),
    });
    let mut g = Gallery::new();
    let key = |button| Input { keys: vec![(0, button)], ..Input::default() };
    assert!(matches!(g.menu.page, Page::Title));
    g.draw([1280., 720.]);
    g.tick(&key(Key::Up));
    g.tick(&key(Key::Start));
    assert!(matches!(g.menu.page, Page::Gallery));
    // Headless runs may tick many times without drawing. Entering the inspector must still select clips.
    g.tick(&key(Key::Start));
    let clip = |g: &Gallery| match &g.preview {
        Preview::Model(view) => view.clip().unwrap().1,
        _ => panic!("expected an animated model"),
    };
    let first = clip(&g);
    g.tick(&key(Key::Button(1)));
    assert_ne!(clip(&g), first);
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Button(3)));
    assert_eq!((g.section().archives.len(), g.arenas().len()), (72, 24));
    for i in 0..72 {
        let game = g.spar.as_mut().unwrap();
        game.arena = i % 24;
        game.opponent = i;
        g.reload = true;
        g.draw([960., 640.]);
        if let Preview::Error(e) = &g.preview {
            panic!("sparring selection {i}: {e}");
        }
        let name = &g.sections[0].archives[i].name;
        if let Some(f) = roster::fighter(name) {
            let game = g.spar.as_mut().unwrap();
            let n = if f.weapon_style().is_some() { 3 } else { 2 };
            assert_eq!(game.round.players[1].style_count, n, "{name}");
            game.round.players[1].style = n - 1;
            game.round.players[1].motion = spar::Motion::Strike(0);
            game.round.players[1].frame = game.round.styles[1][n - 1][0].contact;
            g.draw([1280., 720.]);
        }
    }
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Back));
    assert!(matches!(g.menu.page, Page::Title));
    g.menu.choice = 2;
    g.tick(&key(Key::Start));
    assert!(matches!(g.menu.page, Page::Roster(0)));
    for i in 0..24 {
        g.menu.fighters = [i, (23 - i)];
        for alt in [true, false] {
            g.menu.alt = [alt, alt];
            g.draw([1280., 720.]);
        }
    }
    g.menu.fighters = [18, 22];
    g.tick(&key(Key::Button(1)));
    g.tick(&key(Key::Start));
    g.tick(&key(Key::Start));
    assert!(matches!(g.menu.page, Page::Arena));
    g.draw([1280., 720.]);
    g.tick(&key(Key::Right));
    g.tick(&key(Key::Start));
    assert_eq!(g.archive().name, "scorpion_alt");
    assert_eq!(g.arenas()[g.spar.as_ref().unwrap().arena].name, "skytemple");
    for _ in 0..spar::INTRO {
        g.tick(&Input::default());
    }
    let player_two = Input { pads: [0, button::LEFT, 0, 0], ..Input::default() };
    g.tick(&player_two);
    let game = g.spar.as_ref().unwrap();
    assert_eq!(game.mode, Mode::Versus);
    assert_eq!(game.round.players[1].motion, spar::Motion::Forward);
    // Exercise a real loaded blade, a moving opponent and the orbiting
    // camera, including frames with no renderer attached.
    let pad = |p| Input { pads: [p, 0, 0, 0], ..Input::default() };
    for mask in [button::TAG, 0, button::TAG, 0] {
        g.tick(&pad(mask));
    }
    assert_eq!(g.spar.as_ref().unwrap().round.players[0].style, 2);
    for _ in 0..93 {
        g.tick(&pad(button::UP));
    }
    g.draw([960., 720.]);
    let round = &g.spar.as_ref().unwrap().round;
    assert!(round.players[0].pos.y.abs() > 1800.);
    assert!(round.styles[0][2][0].reach > round.styles[0][0][0].reach);
    g.tick(&key(Key::Back));
    assert!(g.spar.is_none());

    // Every player and stage selection must resolve to its own model.
    for f in &FIGHTERS {
        for suffix in ["", "_alt"] {
            let name = format!("{}{suffix}", f.id);
            assert!(g.sections[0].archives.iter().any(|a| a.name == name));
        }
        for style in f.styles.into_iter().chain(f.weapon_style()) {
            read(&format!("{}/tga_style_{style}.png", f.id))?;
        }
    }
    for (id, _, _) in STAGES {
        assert!(g.arenas().iter().any(|a| a.name == id));
    }
    g.menu.choice = 1;
    g.menu.bout = 0;
    g.start();
    for (index, (opponent, _)) in LADDER.iter().enumerate() {
        assert_eq!(g.menu.bout, index);
        let game = g.spar.as_mut().unwrap();
        assert_eq!(g.sections[0].archives[game.opponent].name, *opponent);
        game.wins = [2, 0];
        game.round.players[1].hp = 0;
        game.end = 60;
        g.draw([960., 640.]);
        g.tick(&key(Key::Start));
    }
    for page in 0..3 {
        assert!(matches!(g.menu.page,Page::Ending(n) if n==page));
        g.draw([1280., 720.]);
        g.tick(&key(Key::Start));
    }
    assert!(matches!(g.menu.page, Page::Title));
    g.leave(Page::Gallery);
    let mut total = 0;
    for section in 0..g.sections.len() {
        for archive in 0..g.sections[section].archives.len() {
            for item in 0..g.sections[section].archives[archive].len() {
                g.at = Position { section, archive, item };
                g.reload = true;
                g.draw([960., 640.]);
                if let Preview::Error(e) = &g.preview {
                    panic!("{} item {item}: {e}", g.archive().name);
                }
                total += 1;
            }
        }
    }
    assert!(total >= 1196 + 7886);
    Ok(())
}

#[test]
fn disc_cues_follow_screen_transitions() -> Result<()> {
    use std::{cell::RefCell, rc::Rc};
    let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let trace = calls.clone();
    sdk::set_handler(move |call| match call {
        Call::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::MusicFile(track) => {
            assert!(pak.size(track.path).is_some());
            trace.borrow_mut().push(track.path.to_owned());
            Some(vec![])
        }
        Call::SoundFile(clip) => {
            assert!(clip.path.is_empty() || pak.size(clip.path).is_some());
            trace.borrow_mut().push(clip.path.to_owned());
            Some(vec![])
        }
        Call::Sound(_) | Call::Voice { .. } | Call::Stream(_) => panic!("expected only files from the player's disc"),
        Call::Music { samples, .. } => {
            assert!(samples.is_empty());
            Some(vec![])
        }
        Call::Log(msg) | Call::Exit(msg) => panic!("{msg}"),
        _ => Some(vec![]),
    });
    let mut g = Gallery::new();
    let key = |k| Input { keys: vec![(0, k)], ..Input::default() };
    g.tick(&Input::default());
    g.tick(&key(Key::Start));
    assert!(g.movie.is_none());
    g.tick(&key(Key::Button(1)));
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Button(3)));
    for _ in 0..spar::INTRO {
        g.tick(&Input::default())
    }
    let heard = calls.borrow();
    let tunes = heard.iter().filter(|s| !s.starts_with("assets/sfx/")).map(String::as_str).collect::<Vec<_>>();
    assert_eq!(
        tunes,
        [
            "assets/movie/TITLEW/audio.wav",
            "assets/music/shell_music.wav",
            "assets/movie/LOGOW/audio.wav",
            "assets/music/shell_music.wav",
            "assets/music/music_tune_1.wav"
        ]
    );
    assert!(heard.ends_with(&["assets/sfx/72.wav".to_owned(), "assets/sfx/2.wav".to_owned()]));
    Ok(())
}

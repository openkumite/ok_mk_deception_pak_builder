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
    // The first key ends the opening movie.
    g.tick(&key(Key::Up));
    g.menu.choice = GALLERY;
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
        game.cast[1] = i;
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
            game.round.players[1].frame = game.round.books[1].base[n - 1][0].contact;
            g.draw([1280., 720.]);
        }
    }
    g.tick(&key(Key::Back));
    g.tick(&key(Key::Back));
    assert!(matches!(g.menu.page, Page::Title));
    g.menu.choice = VERSUS;
    g.tick(&key(Key::Start));
    assert!(matches!(g.menu.page, Page::Roster));
    for i in 0..24 {
        for alt in [true, false] {
            for (seat, fighter) in g.menu.seats.iter_mut().zip([i, 23 - i]) {
                (seat.fighter, seat.alt) = (fighter, alt);
            }
            g.draw([1280., 720.]);
        }
    }
    let second = |button| Input { keys: vec![(1, button)], ..Input::default() };
    (g.menu.seats[0].fighter, g.menu.seats[1].fighter) = (18, 22);
    g.tick(&key(Key::Button(1)));
    g.tick(&key(Key::Start));
    // Each player chooses their own.
    g.tick(&key(Key::Start));
    assert!(matches!(g.menu.page, Page::Roster));
    g.tick(&second(Key::Start));
    assert!(matches!(g.menu.page, Page::Arena));
    g.draw([1280., 720.]);
    g.tick(&key(Key::Right));
    g.tick(&key(Key::Start));
    let cast =
        |g: &Gallery| -> Vec<String> { g.cast(g.spar.as_ref().unwrap()).iter().map(|a| a.name.clone()).collect() };
    assert_eq!(cast(&g), ["scorpion_alt", "subzero"]);
    assert_eq!(g.arenas()[g.spar.as_ref().unwrap().arena].name, "skytemple");
    for _ in 0..spar::INTRO {
        g.tick(&Input::default());
    }
    // It rains there. Scorpion's finishing move takes the head with it, and the next fight starts whole.
    g.draw([1280., 720.]);
    let count = |g: &Gallery, owner, name| match &g.preview {
        Preview::Model(view) => view.count(owner, name),
        _ => panic!("expected a fight"),
    };
    assert_eq!(count(&g, fx::STAGE, "rain"), (800, 0));
    // Lightning comes every few seconds, and goes.
    let Preview::Model(view) = &mut g.preview else { panic!("expected a fight") };
    let (mut flashes, mut before) = (0, false);
    for _ in 0..1200 {
        view.steps = 1;
        view.show(16. / 9., g.spar.as_ref());
        flashes += u32::from(view.flashing() && !before);
        before = view.flashing();
    }
    assert!((4..=7).contains(&flashes), "{flashes}");
    let game = g.spar.as_mut().unwrap();
    assert!(game.fatal.iter().all(Option::is_some));
    let whole = game.round.players.clone();
    for (p, motion) in game.round.players.iter_mut().zip([spar::Motion::Fatal, spar::Motion::Doomed]) {
        (p.motion, p.frame) = (motion, 0);
    }
    game.round.players[0].won = true;
    game.round.players[0].frame = game.fatal[0].unwrap().ticks;
    game.finish = 40;
    game.round.players[1].hp = 0;
    g.tick(&Input::default());
    g.draw([1280., 720.]);
    assert_eq!(count(&g, 0, "bdexsw").1, 1);
    let game = g.spar.as_mut().unwrap();
    (game.round.players, game.finish, game.end) = (whole, 0, 0);
    g.draw([1280., 720.]);
    assert_eq!(count(&g, 0, "bdexsw").1, 0);
    // Whichever of Noob and Smoke wins, the other joins him.
    for costume in ["noobsmoke", "noobsmoke_alt"] {
        let named = |name: &str| g.sections[0].archives.iter().find(|a| a.name == name).unwrap();
        let arena = g.arenas().iter().find(|a| a.name == "skytemple").unwrap();
        let mut view = crate::model::View::sparring(arena, &[named(costume), named("subzero")])?;
        let game = g.spar.as_mut().unwrap();
        let before = game.round.players.clone();
        for style in [0, 1] {
            for (motion, both) in [(before[0].motion, false), (spar::Motion::Win, true)] {
                let p = &mut game.round.players[0];
                (p.style, p.motion, p.frame, p.won) = (style, motion, 60, both);
                view.show(16. / 9., Some(game));
                assert_eq!(view.both(), both);
            }
        }
        game.round.players = before;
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
    assert!(round.books[0].base[2][0].reach > round.books[0].base[0][0].reach);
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
    // Four at once: a second player joins, the first chooses for the computer's two.
    g.leave(Page::Title);
    g.menu.choice = TEAMS;
    g.tick(&key(Key::Start));
    g.tick(&second(Key::Right));
    g.tick(&second(Key::Start));
    for n in 0..3 {
        assert!(matches!(g.menu.page, Page::Roster), "{n}");
        g.draw([1280., 720.]);
        g.tick(&key(Key::Start));
    }
    g.tick(&key(Key::Start));
    let game = g.spar.as_ref().unwrap();
    assert_eq!((game.mode, &game.humans[..]), (Mode::Teams, &[true, true, false, false][..]));
    for _ in 0..spar::INTRO + 300 {
        g.tick(&Input::default());
    }
    g.draw([1280., 720.]);
    assert!(g.spar.as_ref().unwrap().round.players.iter().any(|p| p.hp < 100));

    g.leave(Page::Title);
    g.menu.choice = ARCADE;
    g.menu.seat(1, 1);
    g.start();
    for (index, (opponent, _)) in LADDER.iter().enumerate() {
        assert_eq!(g.menu.bout, index);
        let game = g.spar.as_mut().unwrap();
        assert_eq!(g.sections[0].archives[game.cast[1]].name, *opponent);
        game.wins = vec![2, 0];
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
    let begun = calls.borrow().len();
    // Two rounds are won, and the victory is heard although the round stands still.
    for _ in 0..900 {
        let game = g.spar.as_mut().unwrap();
        if game.intro == 0 && game.end == 0 {
            game.round.players[1].hp = 0;
        }
        g.tick(&Input::default());
    }
    let won = calls.borrow_mut().split_off(begun);
    let spear = ["scorp/3", "scorp/3", "711", "scorp/0", "719"].map(|n| format!("assets/sfx/{n}.wav"));
    let won = won.into_iter().filter(|n| spear.contains(n)).collect::<Vec<_>>();
    assert_eq!(won, spear);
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

/// Dials the disc's whole move list, every fighter's, against one who stands still.
#[test]
fn the_whole_move_list_works() -> Result<()> {
    let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::Exit(error) | Call::Log(error) => panic!("{error}"),
        _ => Some(Vec::new()),
    });
    let mut g = Gallery::new();
    // Ends the opening movie.
    g.tick(&Input { keys: vec![(0, Key::Up)], ..Input::default() });
    let (mut strings, mut whole, mut missed) = (0, 0, vec![]);
    for (n, f) in FIGHTERS.iter().enumerate() {
        g.leave(Page::Title);
        g.menu.choice = PRACTICE;
        g.menu.seat(2, 1);
        (g.menu.seats[0].fighter, g.menu.seats[1].fighter) = (n, 22);
        g.start();
        let game = g.spar.as_mut().unwrap();
        let (fresh, list) = (game.round.players.clone(), game.round.books[0].list.clone());
        assert!(list.len() > 30, "{} has {} moves", f.id, list.len());
        for (style, name, keys) in &list {
            let round = &mut g.spar.as_mut().unwrap().round;
            round.players.clone_from(&fresh);
            round.shots.fill(None);
            round.camera = Default::default();
            round.players[0].style = *style % 3 % round.players[0].style_count;
            let special = *style == 3;
            let far = if special { 1300. } else { 940. };
            (round.players[0].pos.x, round.players[1].pos.x) = (-far * 0.5, far * 0.5);
            let (mut hits, mut hp, mut used) = (0, 100, false);
            let mut play = |g: &mut Gallery, pad: u16, ticks: usize| {
                for _ in 0..ticks {
                    g.tick(&Input { pads: [pad, 0, 0, 0], ..Input::default() });
                    let players = &g.spar.as_ref().unwrap().round.players;
                    hits += usize::from(players[1].hp < hp);
                    hp = players[1].hp;
                    used |= players[0].cooldown > 0 || matches!(players[0].motion, spar::Motion::Strike(12));
                }
            };
            for key in keys.split(',') {
                let pad = key.chars().fold(0, |pad, c| {
                    pad | match c {
                        'f' => button::RIGHT,
                        'b' => button::LEFT,
                        'u' => button::UP,
                        'd' => button::DOWN,
                        'S' => button::TAG,
                        'T' => button::SHOULDERS[2],
                        c => c.to_digit(10).map_or(0, |d| button::ATTACKS[d as usize - 1]),
                    }
                });
                play(&mut g, pad, 2);
                play(&mut g, 0, 3);
            }
            play(&mut g, 0, 230);
            if special {
                if !used && keys.contains(',') {
                    missed.push(format!("{} {name} {keys}", f.id));
                }
            } else {
                let steps = keys.split(',').count();
                strings += usize::from(steps > 1);
                whole += usize::from(steps > 1 && hits >= steps);
                if hits < steps {
                    missed.push(format!("{} {style} {name} {keys}: {hits}", f.id));
                }
            }
        }
    }
    println!("{whole} of {strings} strings hit with every strike; not whole: {missed:#?}");
    assert!(whole * 50 >= strings * 49, "{whole} of {strings}");
    Ok(())
}

#[test]
fn weapons_are_taken_off_the_ground_all_round() -> Result<()> {
    let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        _ => Some(Vec::new()),
    });
    let shelf = shelf::Shelf::open(&crate::read)?;
    // Each stands on its floor: how high its lowest corner is over the glow below it.
    for (arena, weapon, glow) in [("skytemple", 55, 18), ("kangtomb", 161, 103), ("slaughterhouse", 150, 21)] {
        let Ok(bytes) = crate::read(&format!("{arena}/background.glb")) else { continue };
        let model = kumite_assets::console::formats::gltf_model::ModelData::from_glb_with(&bytes, None, &|_| true)
            .map_err(|e| anyhow::anyhow!(e))?;
        let mut all = [model];
        stage::place(arena, &mut all, &[glam::Vec3::ZERO], [0.; 3]);
        let low = |object| {
            let prims = all[0].prims.iter().filter(|p| stage::object(&all[0], p) == Some(object));
            let corners = prims.flat_map(|p| &all[0].indices[p.first_index as usize..][..p.count as usize]);
            corners.map(|i| all[0].vertices[*i as usize].pos[1]).fold(f32::INFINITY, f32::min)
        };
        let over = low(weapon) - low(glow);
        assert!((-0.3..0.3).contains(&over), "{arena}: {over}");
    }
    for arena in ["beetlelair", "kangtomb", "reddragon", "skytemple", "slaughterhouse"] {
        let Some(rack) = arms::Rack::open(&shelf, arena)? else { continue };
        for id in ["scorpion", "sindel"] {
            let mut kit = shelf.fighter(id)?;
            let own = kit.moves.book.steps.len();
            rack.teach(&mut kit.model, &mut kit.moves).expect("a grip");
            let book = &kit.moves.book;
            let strikes: Vec<_> = book.steps[own..].iter().collect();
            assert!(
                strikes.len() >= 10 && strikes.iter().all(|s| s.style == arms::ARMED),
                "{arena}: {}",
                strikes.len()
            );
            assert!(book.roots[arms::ARMED].len() >= 8, "{arena}");
            let far = strikes.iter().map(|s| s.strike.reach).max();
            assert!(far > Some(1700), "{arena} {id}: {far:?}");
            assert_eq!(book.picks.len(), arms::CLIPS);
            // There is one within an eighth of a turn of any direction.
            for n in 0..16 {
                let to = glam::Vec2::from_angle(n as f32 * std::f32::consts::TAU / 16.);
                let near = book.picks.iter().enumerate().filter(|(n, _)| *n != arms::UNUSED);
                let near = near.map(|(_, p)| p[0].normalize_or_zero().dot(to)).fold(-1., f32::max);
                assert!(near > 0.7, "{arena} {id}: {to} {near}");
            }
        }
    }
    Ok(())
}

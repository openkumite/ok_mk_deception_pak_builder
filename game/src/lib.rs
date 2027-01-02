//! Local OpenKumite fights and a model viewer using the player's converted disc.
mod actor;
mod air;
mod arms;
mod body;
mod book;
mod extras;
mod grip;
mod ground;
mod moves;
mod movie;
mod online;
mod presentation;
mod ring;
pub mod roster;
mod scenery;
pub mod shelf;
pub mod sound;
pub mod stage;
mod swarm;
mod walls;
use online::Online;
use roster::{
    ARCADE, COLUMNS, EXIT, FIGHTERS, FREE, GALLERY, LADDER, MENU, Menu, ONLINE, PRACTICE, Page, STAGES, TEAMS, VERSUS,
};
use sound::Cue;
use spar::{Mode, Spar};
mod catalog;
pub mod fx;
mod model;
mod spar;
/// A fighter of this game in a match with those of others.
pub use spar::guest;
mod ui;

use anyhow::{Context, Result, ensure};
use catalog::{Archive, Item, Section, cycle};
use kumite_sdk::{self as sdk, Game, Input, Key, button};
use model::{Framing, View};

fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("Missing {file}"))
}

enum Preview {
    Model(Box<View>),
    Picture([u32; 2]),
    Error(String),
}

impl Preview {
    fn load(archive: &Archive, item: usize) -> Result<Self> {
        match archive.item(item) {
            Item::Picture(image) => {
                let png =
                    image::load_from_memory_with_format(&read(&image.file)?, image::ImageFormat::Png)?.into_rgba8();
                let size = [png.width(), png.height()];
                ensure!(sdk::texture(1, size, true, &png), "Picture rejected");
                Ok(Self::Picture(size))
            }
            Item::Model(m) => Ok(Self::Model(Box::new(View::load(&[m], Framing::Object)?))),
            Item::Scene(parts) => Ok(Self::Model(Box::new(View::load(
                &parts,
                if archive.map() { Framing::Map } else { Framing::Arena },
            )?))),
        }
    }
}

#[derive(Default)]
struct Position {
    section: usize,
    archive: usize,
    item: usize,
}

pub struct Gallery {
    sections: Vec<Section>,
    at: Position,
    preview: Preview,
    inspect: bool,
    hidden: bool,
    reload: bool,
    spar: Option<Spar>,
    menu: Menu,
    online: Online,
    textures: presentation::Textures,
    music: sound::Music,
    movie: Option<Box<movie::Movie>>,
}

impl Gallery {
    fn open(bytes: &[u8]) -> Result<Self> {
        let sections = catalog::sections(bytes)?;
        let playable = sections[0].name == "Fighters"
            && sections.iter().any(|s| s.name == "Arenas")
            && FIGHTERS.iter().all(|f| sections[0].archives.iter().any(|a| a.name == f.id));
        Ok(Self {
            sections,
            menu: Menu { page: if playable { Page::Title } else { Page::Gallery }, ..Menu::default() },
            online: Online::load(),
            textures: Default::default(),
            music: Default::default(),
            movie: None,
            at: Position::default(),
            preview: Preview::Error(String::new()),
            spar: None,
            inspect: false,
            hidden: false,
            reload: !playable,
        })
    }

    fn arenas(&self) -> &[Archive] {
        self.sections.iter().find(|s| s.name == "Arenas").map_or(&[], |s| &s.archives)
    }

    /// The archives of the match's players.
    fn cast(&self, game: &Spar) -> Vec<&Archive> {
        game.cast.iter().map(|&i| &self.sections[0].archives[i]).collect()
    }

    fn preview(&self) -> Result<Preview> {
        if let Some(game) = &self.spar {
            return Ok(Preview::Model(Box::new(View::sparring(&self.arenas()[game.arena], &self.cast(game))?)));
        }
        Preview::load(self.archive(), self.at.item)
    }

    fn refresh(&mut self) {
        if self.reload {
            // Drop the previous meshes before their IDs are reused.
            self.preview = Preview::Error(String::new());
            self.preview = self.preview().unwrap_or_else(|e| {
                sdk::log(&format!("Cannot load selection: {e:#}"));
                Preview::Error(e.to_string())
            });
            if let (Preview::Model(view), Some(game)) = (&self.preview, &mut self.spar) {
                view.configure(game);
            }
            self.reload = false;
        }
    }

    fn section(&self) -> &Section {
        &self.sections[self.at.section]
    }

    fn archive(&self) -> &Archive {
        &self.section().archives[self.at.archive]
    }

    fn select(&mut self, key: Key) {
        let by = if matches!(key, Key::Left | Key::Up | Key::Button(0)) { -1 } else { 1 };
        match key {
            Key::Left | Key::Right => {
                self.at = Position { section: cycle(self.at.section, by, self.sections.len()), ..Default::default() };
            }
            Key::Up | Key::Down => {
                self.at.archive = cycle(self.at.archive, by, self.section().archives.len());
                self.at.item = 0;
            }
            Key::Button(0 | 1) => self.at.item = cycle(self.at.item, by, self.archive().len()),
            Key::Button(2) => {
                let first = self.archive().pictures_start();
                self.at.item = if self.at.item < first && first < self.archive().len() { first } else { 0 };
            }
            Key::Button(3) if self.section().name == "Fighters" && !self.arenas().is_empty() => {
                self.menu.choice = GALLERY;
                self.start();
                return;
            }
            Key::Start | Key::Button(3) => {
                self.inspect = true;
                return;
            }
            Key::Back => {
                if self.sections[0].archives.iter().any(|a| a.name == "scorpion") {
                    self.leave(Page::Title);
                } else {
                    sdk::exit("");
                }
                return;
            }
            _ => return,
        }
        self.reload = true;
    }

    fn leave(&mut self, page: Page) {
        self.spar = None;
        self.preview = Preview::Error(String::new());
        self.menu.page = page;
        self.reload = page == Page::Gallery;
        if page == Page::Title {
            self.online.leave();
        }
        self.share();
        sdk::release_keys();
    }

    /// Two players may have halves of the keyboard where more than one can play.
    fn share(&self) {
        let many = matches!(self.menu.choice, VERSUS | TEAMS | FREE) && !self.online.open;
        sdk::share_keyboard(many && matches!(self.menu.page, Page::Roster | Page::Battle));
    }

    fn start(&mut self) {
        let mode = match self.menu.choice {
            ARCADE => Mode::Arcade,
            VERSUS => Mode::Versus,
            TEAMS => Mode::Teams,
            FREE => Mode::Free,
            PRACTICE => Mode::Practice,
            _ => Mode::Solo,
        };
        let archives = &self.sections[0].archives;
        let find = |name: &str| archives.iter().position(|a| a.name == name);
        let mut stage = self.menu.stage;
        let mut cast: Vec<usize> = vec![];
        if self.menu.choice == GALLERY {
            cast.extend([self.at.archive, cycle(self.at.archive, 2, archives.len())]);
        } else {
            for seat in &self.menu.seats {
                let id = FIGHTERS[seat.fighter].id;
                let costume = if seat.alt { find(&format!("{id}_alt")) } else { None };
                cast.push(costume.or_else(|| find(id)).unwrap_or(0));
            }
            if mode == Mode::Arcade {
                let (mut id, n) = LADDER[self.menu.bout];
                if archives[cast[0]].name.starts_with(id) {
                    id = "scorpion"
                }
                cast.truncate(1);
                cast.push(find(id).unwrap_or(0));
                stage = n;
            }
        }
        let arena = self.arenas().iter().position(|a| a.name == STAGES[stage].0).unwrap_or(0);
        let ids: Vec<&str> = cast.iter().map(|&i| archives[i].name.as_str()).collect();
        let skill = if mode == Mode::Arcade { self.menu.bout } else { 0 };
        let mut game = Spar::new(&cast, arena, mode, &ids, skill);
        if matches!(mode, Mode::Teams | Mode::Free) {
            game.humans = self.menu.seats.iter().map(|s| s.human).collect();
        }
        game.online = self.online.open;
        self.spar = Some(game);
        self.menu.page = Page::Battle;
        self.reload = true;
        self.refresh();
        self.share();
        sdk::release_keys();
        Cue::Choose.play();
    }

    /// Back to the player select, with everyone who was there.
    fn reselect(&mut self) {
        self.menu.seats.iter_mut().for_each(|s| s.locked = false);
        self.leave(Page::Roster);
    }

    fn choose_mode(&mut self) {
        self.menu.bout = 0;
        match self.menu.choice {
            EXIT => return sdk::exit(""),
            GALLERY => {
                self.at = Position::default();
                return self.leave(Page::Gallery);
            }
            ONLINE => {
                self.online.note.clear();
                return self.leave(Page::Online);
            }
            ARCADE => self.menu.seat(1, 1),
            VERSUS => self.menu.seat(2, 2),
            TEAMS | FREE => self.menu.seat(4, 1),
            _ => self.menu.seat(2, 1),
        }
        self.leave(Page::Roster);
    }

    fn roster_key(&mut self, player: usize, key: Key) {
        let back = matches!(key, Key::Back | Key::Button(3));
        let local = matches!(self.menu.choice, TEAMS | FREE) && !self.online.open;
        if let Some(seat) = self.menu.seats.get_mut(player).filter(|s| player > 0 && local && !s.human) {
            // Another player takes the computer's place.
            (seat.human, seat.locked) = (true, false);
            return Cue::Choose.play();
        }
        let turn = self.menu.turn(player);
        if back {
            // Undo the last choice of this player's, or leave.
            let mine = |i: &usize| *i == player || player == 0 && !self.menu.seats[*i].human;
            let last = (0..self.menu.seats.len()).rev().filter(mine).find(|i| self.menu.seats[*i].locked);
            match last {
                Some(i) => self.menu.seats[i].locked = false,
                None if player > 0 && local => self.menu.seats[player].human = false,
                None if self.online.open => {}
                None => return self.leave(Page::Title),
            }
            return Cue::Move.play();
        }
        let Some(i) = turn else { return };
        let seat = &mut self.menu.seats[i];
        let by = |stride| cycle(seat.fighter, stride, FIGHTERS.len());
        match key {
            Key::Left => seat.fighter = by(-1),
            Key::Right => seat.fighter = by(1),
            Key::Up => seat.fighter = by(-(COLUMNS as isize)),
            Key::Down => seat.fighter = by(COLUMNS as isize),
            Key::Button(1) => seat.alt ^= true,
            Key::Start | Key::Button(0 | 2) => {
                seat.locked = true;
                Cue::Name(seat.fighter).play();
                if self.menu.seats.iter().all(|s| s.locked) {
                    if self.menu.choice == ARCADE {
                        return self.start();
                    }
                    self.menu.page = Page::Arena;
                    self.share();
                }
                return;
            }
            _ => return,
        }
        Cue::Move.play();
    }

    fn menu_key(&mut self, player: usize, key: Key) {
        let accept = matches!(key, Key::Start | Key::Button(0 | 2));
        let back = matches!(key, Key::Back | Key::Button(3));
        let by = match key {
            Key::Left | Key::Up => -1,
            Key::Right | Key::Down => 1,
            _ => 0,
        };
        match self.menu.page {
            Page::Title if key == Key::Button(1) => {
                self.movie = movie::Movie::open(movie::LOGO);
                return;
            }
            Page::Title if key == Key::Button(2) => {
                self.menu = Menu { stage: 1, ..Menu::default() };
                self.start();
                if let Some(game) = self.spar.as_mut() {
                    game.demo = true;
                    game.skill = 2;
                }
                return;
            }
            Page::Title if key == Key::Button(3) => {
                self.menu = Menu::default();
                return self.start();
            }
            Page::Title if key == Key::Back => return sdk::exit(""),
            Page::Title if accept => self.choose_mode(),
            Page::Title => self.menu.choice = cycle(self.menu.choice, by, MENU.len()),
            Page::Roster => return self.roster_key(player, key),
            Page::Online => {
                if self.online.key(key) {
                    self.leave(Page::Title);
                }
            }
            Page::Ending(_) if back => self.leave(Page::Title),
            Page::Ending(i) if accept => {
                if i == 2 {
                    self.leave(Page::Title);
                } else {
                    self.menu.page = Page::Ending(i + 1);
                }
            }
            Page::Arena if back => self.reselect(),
            Page::Arena if accept => return self.start(),
            Page::Arena => {
                let stride = if matches!(key, Key::Up | Key::Down) { 11 } else { 1 };
                self.menu.stage = cycle(self.menu.stage, by * stride, STAGES.len());
            }
            _ => return,
        }
        if accept { Cue::Choose } else { Cue::Move }.play();
    }

    fn inspect(&mut self, key: Key) {
        match key {
            Key::Start | Key::Back => {
                self.inspect = false;
                self.hidden = false;
            }
            Key::Button(3) => self.hidden = !self.hidden,
            Key::Button(0 | 1) => {
                let by = if key == Key::Button(0) { -1 } else { 1 };
                if let Preview::Model(view) = &mut self.preview
                    && view.clip().is_some()
                {
                    view.change_clip(by);
                } else {
                    self.select(key);
                }
            }
            Key::Button(2) => {
                if let Preview::Model(view) = &mut self.preview {
                    view.paused = !view.paused;
                }
            }
            _ => {}
        }
    }
}

impl Gallery {
    /// The name of the match's arena.
    fn stage(&self) -> Option<&str> {
        Some(self.arenas().get(self.spar.as_ref()?.arena)?.name.as_str())
    }

    fn controls(&mut self, input: &Input) {
        if self.sections.is_empty() {
            return;
        }
        if let Some(movie) = &mut self.movie {
            if let Some(&(player, key)) = input.keys.first() {
                let shortcut = matches!(key, Key::Button(1..=3) | Key::Up | Key::Down | Key::Left | Key::Right);
                let title = movie.name == movie::TITLE;
                self.movie = None;
                self.menu.clock = 0;
                if title && shortcut {
                    self.menu_key(player.into(), key)
                }
            } else if !movie.advance() {
                self.movie = movie.next();
                self.menu.clock = 0;
            }
            return;
        }
        if self.menu.page == Page::Title && input.keys.is_empty() {
            self.menu.clock += 1;
            if self.menu.clock == 60 * 45 {
                self.movie = movie::Movie::open(movie::ATTRACT);
                self.menu.clock = 0;
                return;
            }
        } else {
            self.menu.clock = 0;
        }
        if let Some(game) = &mut self.spar {
            let pressed = |key: Key| input.keys.iter().any(|(_, k)| *k == key);
            let over = game.finished() && game.end > 48;
            if pressed(Key::Back) || pressed(Key::Button(3)) && (game.paused || over) {
                if self.menu.choice == GALLERY {
                    self.leave(Page::Gallery);
                } else if game.paused || game.demo || over && pressed(Key::Back) {
                    self.leave(Page::Title);
                } else {
                    self.reselect();
                }
                return;
            }
            let ticks = game.round.ticks;
            if game.tick(input) {
                self.menu.bout += 1;
                if self.menu.bout == LADDER.len() {
                    self.leave(Page::Ending(0));
                } else {
                    self.start();
                }
            } else if let Preview::Model(view) = &self.preview
                && game.round.ticks != ticks
            {
                view.apart(game);
            }
            return;
        }
        if self.menu.page != Page::Gallery {
            for &(player, key) in &input.keys {
                let page = self.menu.page;
                self.menu_key(player.into(), key);
                // What is left was meant for the page before.
                if self.menu.page != page {
                    return;
                }
            }
            return;
        }
        for &(_, key) in &input.keys {
            if self.inspect {
                self.refresh();
                self.inspect(key);
            } else {
                self.select(key);
                if self.menu.page != Page::Gallery {
                    return;
                }
            }
        }
        self.refresh();
        if let Preview::Model(view) = &mut self.preview {
            view.paused |= input.blurred && self.inspect;
            if !view.paused {
                view.tick = view.tick.wrapping_add(1);
            }
            if self.inspect {
                let held = |mask| f32::from(u8::from(input.pads.iter().any(|p| p & mask != 0)));
                view.angle += (held(button::RIGHT) - held(button::LEFT)) * 0.04;
                view.zoom = (view.zoom * (1. + 0.025 * (held(button::UP) - held(button::DOWN)))).clamp(0.12, 6.);
            }
        }
    }
}

impl Game for Gallery {
    fn new() -> Self {
        read("manifest.json")
            .and_then(|bytes| Self::open(&bytes))
            .map(|mut g| {
                if g.menu.page == Page::Title {
                    g.music = sound::Music::load();
                    g.movie = movie::Movie::open(movie::TITLE);
                }
                g
            })
            .unwrap_or_else(|e| {
                sdk::exit(&format!("Cannot open gallery: {e:#}"));
                Self {
                    sections: Vec::new(),
                    menu: Menu::default(),
                    online: Online::load(),
                    textures: Default::default(),
                    music: Default::default(),
                    movie: None,
                    at: Position::default(),
                    preview: Preview::Error(e.to_string()),
                    spar: None,
                    inspect: false,
                    hidden: false,
                    reload: false,
                }
            })
    }

    fn tick(&mut self, input: &Input) {
        let shared;
        let mut input = input;
        if self.online.open {
            let Some(all) = self.sync(input) else {
                let stage = self.stage().map(str::to_owned);
                return self.music.sync(self.menu.page, stage.as_deref(), None, false);
            };
            shared = all;
            input = &shared;
        } else if self.menu.page == Page::Online {
            self.online.text(&input.text);
        }
        let before = self.spar.as_ref().map(|g| (g.round.ticks, g.end));
        self.controls(input);
        if let Some(game) = &self.spar
            && let Some((ticks, end)) = before
        {
            let names: Vec<&str> = self.cast(game).iter().map(|a| a.name.as_str()).collect();
            let winner = game.round.winner().filter(|_| game.end != end);
            if let Some(i) = winner {
                match game.end {
                    33 => sound::winner(names[i]).into_iter().for_each(sound::Call::play),
                    200 if game.fatality() => Cue::Fatality.play(),
                    150 if !game.fatality() && game.round.players[i].hp == 100 => Cue::Flawless.play(),
                    _ => {}
                }
            }
            if game.end > end {
                sound::victory(&game.round, &names);
            }
            if game.round.ticks > ticks {
                sound::movement(&game.round, &names, self.stage().unwrap_or_default());
                if game.finish == 1 {
                    let loser = game.round.players.iter().position(|p| p.hp == 0);
                    Cue::Finish(loser.and_then(|i| roster::fighter(names[i])).is_some_and(|f| f.she())).play();
                }
            }
        }
        if let Preview::Model(view) = &mut self.preview
            && self.spar.as_ref().is_some_and(|g| !g.paused)
        {
            view.steps += 1;
        }
        let stage = self.stage().map(str::to_owned);
        self.music.sync(
            self.menu.page,
            stage.as_deref(),
            self.movie.as_ref().map(|m| m.name),
            self.spar.as_ref().is_some_and(|g| g.paused),
        );
    }

    fn draw(&mut self, size: [f32; 2]) {
        if let Some(movie) = &mut self.movie {
            return movie.draw(size);
        }
        if self.sections.is_empty() {
            return;
        }
        self.refresh();
        if let Preview::Model(view) = &mut self.preview {
            view.show(size[0] / size[1].max(1.), self.spar.as_ref());
        } else {
            sdk::scene::show(None);
        }
        if self.menu.page == Page::Gallery {
            sdk::draw(ui::overlay(self, size));
        } else {
            let mut textures = std::mem::take(&mut self.textures);
            sdk::draw(presentation::draw(self, &mut textures, size));
            self.textures = textures;
        }
    }
}

#[cfg(all(target_os = "wasi", feature = "game"))]
sdk::game!(Gallery);

#[cfg(test)]
mod tests;

//! Local OpenKumite fights and a model viewer using the player's converted disc.
mod grip;
mod moves;
mod movie;
mod presentation;
mod ring;
mod roster;
mod sound;
use roster::{FIGHTERS, LADDER, MENU, Menu, Page, STAGES};
use sound::Cue;
use spar::{Mode, Spar};
mod catalog;
mod model;
mod spar;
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

struct Gallery {
    sections: Vec<Section>,
    at: Position,
    preview: Preview,
    inspect: bool,
    hidden: bool,
    reload: bool,
    spar: Option<Spar>,
    menu: Menu,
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

    fn preview(&self) -> Result<Preview> {
        if let Some(game) = &self.spar {
            let players = [self.archive(), &self.section().archives[game.opponent]];
            return Ok(Preview::Model(Box::new(View::sparring(&self.arenas()[game.arena], players)?)));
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
                self.menu.choice = 4;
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
        sdk::share_keyboard(false);
        sdk::release_keys();
    }

    fn start(&mut self) {
        let mode = match self.menu.choice {
            1 => Mode::Arcade,
            2 => Mode::Versus,
            3 => Mode::Practice,
            _ => Mode::Solo,
        };
        let [one, two] = [0, 1].map(|i| {
            let id = FIGHTERS[self.menu.fighters[i]].id;
            let costume = if self.menu.alt[i] { format!("{id}_alt") } else { id.to_string() };
            self.sections[0]
                .archives
                .iter()
                .position(|a| a.name == costume)
                .or_else(|| self.sections[0].archives.iter().position(|a| a.name == id))
                .unwrap_or(0)
        });
        let mut opponent = two;
        let mut stage = self.menu.stage;
        if self.menu.choice == 4 {
            opponent = cycle(self.at.archive, 2, self.sections[0].archives.len());
        } else {
            self.at = Position { archive: one, ..Position::default() };
            if mode == Mode::Arcade {
                let (mut id, n) = LADDER[self.menu.bout];
                if self.archive().name.starts_with(id) {
                    id = "scorpion"
                }
                opponent = self.sections[0].archives.iter().position(|a| a.name == id).unwrap_or(two);
                stage = n;
            }
        }
        let arena = self.arenas().iter().position(|a| a.name == STAGES[stage].0).unwrap_or(0);
        let ids = [self.archive().name.as_str(), self.sections[0].archives[opponent].name.as_str()];
        let skill = if mode == Mode::Arcade { self.menu.bout } else { 0 };
        self.spar = Some(Spar::new(opponent, arena, mode, ids, skill));
        self.menu.page = Page::Battle;
        self.reload = true;
        self.refresh();
        sdk::share_keyboard(mode == Mode::Versus);
        sdk::release_keys();
        Cue::Choose.play();
    }

    fn menu_key(&mut self, key: Key) {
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
            Page::Title if accept => {
                self.menu.bout = 0;
                if self.menu.choice == 4 {
                    self.at = Position::default();
                    self.leave(Page::Gallery);
                } else {
                    self.menu.page = Page::Roster(0);
                }
            }
            Page::Title => self.menu.choice = cycle(self.menu.choice, by, MENU.len()),
            Page::Roster(i) if back => {
                self.menu.page = if i == 0 { Page::Title } else { Page::Roster(0) };
            }
            Page::Roster(i) if key == Key::Button(1) => self.menu.alt[i] ^= true,
            Page::Roster(i) if accept => {
                Cue::Name(self.menu.fighters[i]).play();
                if self.menu.choice == 1 {
                    self.menu.bout = 0;
                    return self.start();
                }
                self.menu.page = if i == 0 { Page::Roster(1) } else { Page::Arena };
            }
            Page::Roster(i) => {
                let stride = if matches!(key, Key::Up | Key::Down) { 6 } else { 1 };
                self.menu.fighters[i] = cycle(self.menu.fighters[i], by * stride, FIGHTERS.len());
            }
            Page::Ending(_) if back => self.leave(Page::Title),
            Page::Ending(i) if accept => {
                if i == 2 {
                    self.leave(Page::Title);
                } else {
                    self.menu.page = Page::Ending(i + 1);
                }
            }
            Page::Arena if back => self.menu.page = Page::Roster(1),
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
    fn controls(&mut self, input: &Input) {
        if self.sections.is_empty() {
            return;
        }
        if let Some(movie) = &mut self.movie {
            if let Some(&(_, key)) = input.keys.first() {
                let shortcut = matches!(key, Key::Button(1..=3) | Key::Up | Key::Down | Key::Left | Key::Right);
                let title = movie.name == movie::TITLE;
                self.movie = None;
                self.menu.clock = 0;
                if title && shortcut {
                    self.menu_key(key)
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
            if input.keys.iter().any(|(_, k)| *k == Key::Back) {
                let page = if self.menu.choice == 4 {
                    Page::Gallery
                } else if game.paused || game.finished() || game.demo {
                    Page::Title
                } else {
                    Page::Roster(0)
                };
                self.leave(page);
            } else if game.tick(input) {
                self.menu.bout += 1;
                if self.menu.bout == LADDER.len() {
                    self.leave(Page::Ending(0));
                } else {
                    self.start();
                }
            }
            return;
        }
        if self.menu.page != Page::Gallery {
            if let Some(&(_, key)) = input.keys.first() {
                self.menu_key(key);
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
        let before = self.spar.as_ref().map(|g| g.round.ticks);
        self.controls(input);
        if let Some(game) = &self.spar
            && game.end == 33
            && let Some(i) = game.round.winner()
        {
            let a = if i == 0 { self.archive() } else { &self.sections[0].archives[game.opponent] };
            sound::winner(&a.name);
        }
        let stage = self
            .spar
            .as_ref()
            .and_then(|g| self.sections.iter().find(|s| s.name == "Arenas")?.archives.get(g.arena))
            .map(|a| a.name.as_str());
        if let Some(game) = &self.spar
            && let Some(t) = before
            && game.round.ticks > t
        {
            let fighters = [self.archive().name.as_str(), self.sections[0].archives[game.opponent].name.as_str()];
            sound::movement(&game.round, fighters, stage.unwrap_or_default());
        }
        self.music.sync(
            self.menu.page,
            stage,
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

sdk::game!(Gallery);

#[cfg(test)]
mod tests;

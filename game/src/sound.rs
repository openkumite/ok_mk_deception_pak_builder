//! All paths here are decoded recordings from the player's MSL and Sofdec banks.
//! There is no oscillator, generated cue or external media search path.
use crate::roster::{FIGHTERS, Page};
use crate::spar::{Motion, Round};
use kumite_sdk::{self as sdk, MusicFile, SoundFile};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum Cue {
    Move,
    Choose,
    Swing(bool),
    Impact(usize),
    Block(usize),
    Slam,
    Ice,
    Spear,
    Freeze,
    SpearHit,
    Bolt,
    Weapon,
    Fight,
    Round(u8),
    Name(usize),
    Winner(usize),
    /// Him, or her.
    Finish(bool),
    Flawless,
    Fatality,
}

fn call(id: impl std::fmt::Display, volume: f32, voice: Option<u8>) {
    let path = format!("assets/sfx/{id}.wav");
    if sdk::file_size(&path).is_some() {
        sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice, loop_at: None });
    }
}

/// One of the disc's six thunderclaps.
pub fn thunder(any: u32) {
    call(312 + any % 6, 0.5, None);
}

/// The throw of the spear is recorded four times as quiet as the others.
fn level(id: &str) -> f32 {
    if id == "711" { 2.8 } else { 0.8 }
}

impl Cue {
    pub fn play(self) {
        // US announcer names are in roster order, with separate Noob,
        // Smoke and team entries. Wins occupy the following table, with the
        // team in two orders and two takes: a recording of the game has 133.
        const NAMES: [usize; 24] =
            [78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 96, 97, 98, 99, 104, 101, 102];
        match self {
            Self::Name(i) | Self::Winner(i) => {
                if let Some(&n) = NAMES.get(i) {
                    call(
                        if matches!(self, Self::Winner(_)) { if n == 104 { 133 } else { n + 27 } } else { n },
                        0.87,
                        Some(1),
                    )
                }
            }
            Self::Round(n) if (1..=6).contains(&n) => call(71 + usize::from(n), 0.85, Some(1)),
            Self::Round(_) => {}
            Self::Finish(her) => call(22 + usize::from(her), 0.9, Some(1)),
            Self::Flawless => call(24, 0.9, Some(1)),
            Self::Fatality => call(25, 0.95, Some(1)),
            Self::Fight => call(2, 0.9, Some(1)),
            Self::Move => call(6759, 0.52, Some(2)),
            Self::Choose => call(6755, 0.6, Some(2)),
            Self::Swing(kick) => call(if kick { 3320 } else { 3310 }, 0.38, None),
            Self::Block(n) => call(3280 + n % 4, 0.69, None),
            Self::Impact(n) => call(3284 + n % 8, 0.74, None),
            Self::Slam => call(3308, 0.75, None),
            Self::Ice => call(784, 0.65, None),
            Self::Freeze => call(786, 0.74, None),
            Self::Spear => call(711, level("711"), None),
            Self::SpearHit => {
                call(712, 0.8, None);
                call(713, 0.8, Some(3));
            }
            Self::Bolt => call(3350, 0.57, None),
            Self::Weapon => call(3355, 0.52, None),
        }
    }
}
pub fn winner(id: &str) {
    if let Some(n) = FIGHTERS.iter().position(|f| f.id == id.trim_end_matches("_alt")) {
        Cue::Winner(n).play();
    } else if id == "dragonking" {
        call(134, 0.87, Some(1));
    }
}

// Named banks follow the arena names. Numbered tunes are assigned locally
// where the US music table omits the arena name. The Pit shares tune 10.
fn arena(name: &str) -> Option<&'static str> {
    Some(match name {
        "courtyard" => "music_tune_courtyard",
        "deadpool" => "music_tune_deadpool",
        "livingforest" => "music_tune_forest",
        "portal" => "music_tune_portal",
        "yinyang" => "music_tune_yin_yang",
        "dka" => "music_boss_fight",
        "beetlelair" => "music_tune_1",
        "slaughterhouse" => "music_tune_2",
        "reddragon" => "music_tune_3",
        "skytemple" => "music_tune_4",
        "hellsfoundry" => "music_tune_5",
        "netherbelly" => "music_tune_6",
        "fallingcliff" => "music_tune_7",
        "darkprison" => "music_tune_8",
        "lostwarriors" => "music_tune_9",
        "thepit" => "music_tune_10",
        "dragonmountain" | "lower_mines" => "music_tune_11",
        "kuatanpalace" | "fortress" => "music_tune_12",
        "nexus_arena" => "music_tune_2",
        "kangtomb" => "music_tune_3",
        _ => return None,
    })
}

#[derive(Default)]
pub struct Music {
    loops: BTreeMap<String, u32>,
    active: Option<&'static str>,
    paused: bool,
}

impl Music {
    pub fn load() -> Self {
        let loops =
            crate::read("music/loops.json").ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { loops, ..Self::default() }
    }

    pub fn sync(&mut self, page: Page, stage: Option<&str>, movie: Option<&'static str>, paused: bool) {
        if self.paused != paused {
            sdk::duck(paused);
            self.paused = paused;
        }
        let key = movie.or_else(|| match page {
            Page::Title | Page::Online => Some("shell_music"),
            Page::Roster | Page::Arena => Some("select"),
            Page::Battle => stage.and_then(arena),
            Page::Ending(_) | Page::Gallery => None,
        });
        if self.active == key {
            return;
        }
        self.active = key;
        let Some(name) = key else { return sdk::music_file(None) };
        let (path, loop_at, gain) = if movie.is_some() {
            (format!("assets/movie/{name}/audio.wav"), 0., 0.86)
        } else if let Some(&frame) = self.loops.get(name) {
            (format!("assets/music/{name}.wav"), f64::from(frame) / 32000., 0.32)
        } else {
            return sdk::music_file(None);
        };
        if sdk::file_size(&path).is_none() {
            return sdk::music_file(None);
        }
        sdk::music_file(Some(MusicFile { path: &path, gain, looped: movie.is_none(), start: 0., loop_at }));
    }
}

fn voice_bank(fighter: &str) -> Option<&'static str> {
    let id = fighter.trim_end_matches("_alt");
    Some(match id {
        "boraicho" => "brc",
        "cassius" => "jkelly",
        "dairou" => "dairu",
        "dragonking" => "dking",
        "liukang" => "lk",
        "mileena" => "mlna",
        "nightwolf" => "nwolf",
        "noobsmoke" => "smnoob",
        "scorpion" => "scorp",
        "shujinko" => "shuj",
        "skab" => "sebek",
        "subzero" => "sz",
        _ => crate::roster::fighter(id)?.id,
    })
}

pub fn movement(round: &Round, fighters: &[&str], arena: &str) {
    for (i, p) in round.players.iter().enumerate() {
        if matches!(p.motion, Motion::Forward | Motion::Back | Motion::Circle(_) | Motion::Dash(_))
            && p.frame % 16 == 3
            && p.height() == 0.
        {
            let step = match arena {
                "skytemple" | "slaughterhouse" => 3420,
                "livingforest" | "fallingcliff" | "dragonmountain" => 3404,
                "dka" | "courtyard" | "kuatanpalace" | "fortress" => 3412,
                _ => 3396,
            };
            call(step + (p.frame as usize / 16 + i) % 4, 0.22, None);
        }
        let Some(bank) = voice_bank(fighters[i]) else { continue };
        let slot = if let Some(h) = round.impacts[i]
            && h.age == 0
            && !h.blocked
        {
            if p.hp == 0 || matches!(p.motion, Motion::Fall | Motion::Launch) {
                34
            } else {
                [12, 15, 19][round.ticks as usize % 3]
            }
        } else if let Motion::Strike(button) = p.motion
            && p.frame == 0
        {
            [0, 1, 3, 6][button % 4]
        } else {
            continue;
        };
        call(format_args!("{bank}/{slot}"), 0.48, Some(4 + i as u8));
    }
}

/// The sounds of a victory, when the round's own time stands still.
pub fn victory(round: &Round, fighters: &[&str]) {
    for (i, (p, book)) in
        round.players.iter().zip(&round.books).enumerate().filter(|(_, (p, _))| p.motion == Motion::Win)
    {
        for c in book.victory.cues.iter().filter(|c| c.at as u32 == p.frame) {
            match c.what.as_str() {
                "sound" => call(&c.name, level(&c.name), None),
                "voice" => {
                    if let Some(bank) = voice_bank(fighters[i]) {
                        call(format_args!("{bank}/{}", c.name), 0.7, Some(4 + i as u8));
                    }
                }
                _ => {}
            }
        }
    }
}

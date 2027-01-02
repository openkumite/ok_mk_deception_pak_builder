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

/// A recording of the disc by its number (or a voice by its fighter and number), and how it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub volume: f32,
    pub voice: Option<u8>,
}

fn call(id: impl std::fmt::Display, volume: f32, voice: Option<u8>) -> Call {
    Call { id: id.to_string(), volume, voice }
}

impl Call {
    pub fn play(self) {
        self.play_from("assets");
    }

    /// `root` is where the pak has this game's sounds.
    pub fn play_from(self, root: &str) {
        let path = format!("{root}/sfx/{}.wav", self.id);
        if sdk::file_size(&path).is_some() {
            let Self { volume, voice, .. } = self;
            sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice, loop_at: None });
        }
    }
}

/// One of the disc's six thunderclaps.
pub fn thunder(any: u32) -> Call {
    call(312 + any % 6, 0.5, None)
}

pub fn stamp() -> Call {
    call(244, 0.6, None)
}

/// A floor that breaks, and what comes down after it.
pub fn broken(arena: &str, down: bool) -> Vec<Call> {
    let ids: &[u32] = match (arena, down) {
        ("slaughterhouse", false) => &[342],
        ("slaughterhouse", true) => &[343, 344],
        ("beetlelair", true) => &[165],
        ("reddragon", false) => &[302],
        ("reddragon", true) => &[306],
        _ => &[],
    };
    ids.iter().map(|id| call(id, 0.6, None)).collect()
}

/// Something of glass that breaks.
pub fn smashed(arena: &str) -> Call {
    call(if arena == "beetlelair" { 168 } else { 307 }, 0.6, None)
}

/// A beetle under a foot.
pub fn squashed() -> Call {
    call(171, 0.5, None)
}

/// The wheels of the slaughterhouse bite, tug and let go.
pub fn grinds(n: u32) {
    let ids: &[u32] = [&[349, 352][..], &[350, 352], &[348, 349, 351]][n.min(2) as usize];
    ids.iter().for_each(|id| call(id, 0.7, None).play());
}

pub fn nightfall() -> Call {
    call(354, 0.6, None)
}

/// The throw of the spear is recorded four times as quiet as the others.
fn level(id: &str) -> f32 {
    if id == "711" { 2.8 } else { 0.8 }
}

impl Cue {
    pub fn play(self) {
        self.calls().into_iter().for_each(Call::play);
    }

    pub fn calls(self) -> Vec<Call> {
        // US announcer names are in roster order, with separate Noob,
        // Smoke and team entries. Wins occupy the following table, with the
        // team in two orders and two takes: a recording of the game has 133.
        const NAMES: [usize; 24] =
            [78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 96, 97, 98, 99, 104, 101, 102];
        vec![match self {
            Self::Name(i) | Self::Winner(i) => {
                let Some(&n) = NAMES.get(i) else { return vec![] };
                let won = matches!(self, Self::Winner(_));
                call(
                    if !won {
                        n
                    } else if n == 104 {
                        133
                    } else {
                        n + 27
                    },
                    0.87,
                    Some(1),
                )
            }
            Self::Round(n) if (1..=6).contains(&n) => call(71 + usize::from(n), 0.85, Some(1)),
            Self::Round(_) => return vec![],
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
            Self::SpearHit => return vec![call(712, 0.8, None), call(713, 0.8, Some(3))],
            Self::Bolt => call(3350, 0.57, None),
            Self::Weapon => call(3355, 0.52, None),
        }]
    }
}
/// Who wins, by the announcer.
pub fn winner(id: &str) -> Vec<Call> {
    if let Some(n) = FIGHTERS.iter().position(|f| f.id == id.trim_end_matches("_alt")) {
        Cue::Winner(n).calls()
    } else if id == "dragonking" {
        vec![call(134, 0.87, Some(1))]
    } else {
        vec![]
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
    for (i, fighter) in fighters.iter().enumerate().take(round.players.len()) {
        moves(round, i, fighter, arena).into_iter().for_each(Call::play);
    }
}

/// The step and the voice of one of them in this tick.
pub fn moves(round: &Round, i: usize, fighter: &str, arena: &str) -> Vec<Call> {
    let (p, mut calls) = (&round.players[i], vec![]);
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
        calls.push(call(step + (p.frame as usize / 16 + i) % 4, 0.22, None));
    }
    let slot = if let Some(h) = round.impacts[i]
        && h.age == 0
        && !h.blocked
    {
        let lost = p.hp == 0 || matches!(p.motion, Motion::Fall | Motion::Launch);
        Some(if lost { 34 } else { [12, 15, 19][round.ticks as usize % 3] })
    } else if let Motion::Strike(button) = p.motion
        && p.frame == 0
    {
        Some([0, 1, 3, 6][button % 4])
    } else {
        None
    };
    if let (Some(bank), Some(slot)) = (voice_bank(fighter), slot) {
        calls.push(call(format_args!("{bank}/{slot}"), 0.48, Some(4 + i as u8)));
    }
    calls
}

/// The sounds of a victory, when the round's own time stands still.
pub fn victory(round: &Round, fighters: &[&str]) {
    for (i, fighter) in fighters.iter().enumerate().take(round.players.len()) {
        won(round, i, fighter).into_iter().for_each(Call::play);
    }
}

/// Those of one of them.
pub fn won(round: &Round, i: usize, fighter: &str) -> Vec<Call> {
    let p = &round.players[i];
    let cues = round.books[i].victory.cues.iter().filter(|c| p.motion == Motion::Win && c.at as u32 == p.frame);
    let sound = |c: &crate::fx::Cue| match c.what.as_str() {
        "sound" => Some(call(&c.name, level(&c.name), None)),
        "voice" => Some(call(format_args!("{}/{}", voice_bank(fighter)?, c.name), 0.7, Some(4 + i as u8))),
        _ => None,
    };
    cues.filter_map(sound).collect()
}

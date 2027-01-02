//! Local combat simulation. Distances in millimetres, time in sixtieths of a second.
//! A strike's contact is decided for both players before either reaction is applied.
use crate::arms::{self, ARMED};
use crate::book::{self, Book, Push, SWITCH};
use crate::ground::{self, Ground, Level};
use crate::ring::{self, Camera};
use crate::sound::Cue;
use glam::Vec2;
use kumite_sdk::{self as sdk, Input, Key, button::*};
use std::sync::Arc;

pub mod guest;
pub mod trap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    Idle,
    Forward,
    Back,
    Dash(i32),
    Circle(i32),
    Throw,
    Thrown,
    Guard,
    LowGuard,
    Crouch,
    /// Takes a weapon off the ground. The reaction is which clip.
    Pick,
    Jump,
    Strike(usize),
    Hit,
    BodyHit,
    Fall,
    Launch,
    Rise,
    Frozen,
    Stagger,
    Breaker,
    Win,
    Victory,
    /// The finishing move, and the one who suffers it.
    Fatal,
    Doomed,
    /// Over an edge of the arena, and come down. The reaction is which of the `TRAPS` it is.
    Plunge,
    Crash,
}

impl Motion {
    /// The place in the fighter's book of the strike it is.
    pub fn step(self) -> Option<usize> {
        if let Self::Strike(n) = self { n.checked_sub(STEPS) } else { None }
    }

    /// One of two clips made for both fighters: they stand exactly where the clips say.
    pub fn paired(self) -> bool {
        matches!(self, Self::Throw | Self::Thrown | Self::Fatal | Self::Doomed)
    }
    /// With their eyes on the foe.
    pub fn ready(self) -> bool {
        !matches!(self, Self::Hit | Self::BodyHit | Self::Fall | Self::Launch | Self::Rise | Self::Frozen)
            && !matches!(self, Self::Stagger | Self::Win | Self::Victory | Self::Plunge | Self::Crash)
            && !self.paired()
    }
}

/// The numbers are of the fighter's own clips.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Special {
    Spear(u8),
    Ice(u8),
    Rush,
    /// A strike that goes forward: one clip, or three of them.
    Charge(u8),
    Trip(u8),
    Fly(u8),
    Bolt(u8),
    /// A bolt along the ground.
    Ground(u8),
    /// Seizes the foe wherever they stand.
    Slam(u8),
    /// Shakes the ground under them: only a jump or a low guard helps.
    Quake(u8),
    /// Vanishes, and strikes from behind.
    Blink(u8),
    /// Nothing hits them meanwhile.
    Parry(u8),
    /// Whoever strikes them meanwhile freezes.
    Clone(u8),
    /// Holds the foe where they stand, by a scream.
    Stun(u8),
    /// Gives back some health.
    Heal(u8),
    /// Out of sight for a while, or until something hits.
    Hide(u8),
    /// Projectiles pass them for a while.
    Ward,
}

impl Special {
    fn for_fighter(id: &str) -> Self {
        match id.trim_end_matches("_alt") {
            "scorpion" => Self::Spear(1),
            "subzero" => Self::Ice(6),
            "ashrah" => Self::Bolt(1),
            "baraka" => Self::Charge(2),
            "boraicho" => Self::Charge(5),
            "cassius" => Self::Bolt(4),
            "dairou" => Self::Bolt(4),
            "ermac" => Self::Bolt(1),
            "hotaru" => Self::Charge(1),
            "jade" => Self::Charge(2),
            "kabal" => Self::Bolt(2),
            "kenshi" => Self::Bolt(1),
            "kira" => Self::Bolt(4),
            "kobra" => Self::Bolt(1),
            "limei" => Self::Bolt(6),
            "liukang" => Self::Bolt(1),
            "mileena" => Self::Trip(1),
            "nightwolf" => Self::Bolt(1),
            "noobsmoke" => Self::Bolt(8),
            "raiden" => Self::Fly(7),
            "shujinko" => Self::Fly(6),
            "sindel" => Self::Bolt(1),
            "skab" => Self::Ground(1),
            "tanya" => Self::Bolt(4),
            _ => Self::Rush,
        }
    }

    /// By its name in the disc's move list.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "HEAVENLY LIGHT" | "HADO-ENERGY" | "FLYING SHARD" | "RAZOR-RANG" | "CHI-BLAST" => Self::Bolt(1),
            "TELEKINETIC PUSH" | "AIR FIRE BLAST" => Self::Bolt(1),
            "HIGH DRAGON FIRE" | "SPIRIT ARROW" | "STAR SCREAMER" => Self::Bolt(1),
            "LIGHTNING BLAST" | "PLASMA BLAST" => Self::Bolt(2),
            "TRICKY BLAST" | "NIGHTSHADE" | "SURGING BLAST" | "IRON LEG" => Self::Bolt(4),
            "NOVA BLAST" | "DARK SHADOWS" => Self::Bolt(6),
            "SOARING SAI" => Self::Bolt(7),
            "DARK ASSASSIN" => Self::Bolt(8),
            "LIGHTNING BOLT" => Self::Bolt(10),
            "CRACKLING LEGS PROJECTILE" => Self::Ground(1),
            "LOW DRAGON FIRE" => Self::Ground(2),
            "LAVA BURST" => Self::Ground(3),
            "CROUCHING CHI-BLAST" => Self::Ground(5),
            "PUKE PUDDLE" => Self::Ground(6),
            "GRASSHOPPER" | "FLIPPING HEEL KICK" | "SLIDE" => Self::Charge(1),
            "MUTANT BLADES" | "BLAZING NITRO KICK" | "BURNING FIST" | "RHINO CHARGE" => Self::Charge(2),
            "CHOP CHOP BLADES" | "NOMAD'S TOUCH" | "WINDMILL KICK" => Self::Charge(3),
            "FLYING BICYCLE KICK" | "SHOCKING TOUCH" => Self::Charge(3),
            "FLYING KICK" => Self::Charge(4),
            "TARGET PRACTICE" | "KISS OF DEATH" | "BACKFLIP KICK" | "BELLY BASH" | "CARNIVAL SPIN" => Self::Charge(5),
            "TWISTY KICK" => Self::Charge(6),
            "SLIDING FOOT GRAB" => Self::Charge(8),
            "TELE-FLURRY" => Self::Charge(10),
            "FLAMING FIST" | "SPLIT FLIP KICK" => Self::Charge(11),
            "COLD SHOULDER" => Self::Trip(14),
            "FLIP SCISSOR KICK" => Self::Charge(19),
            "BIKE KICKS" => Self::Charge(20),
            "MONKEY FLIPS" | "CHEST CRUNCHER" | "BLACK DRAGON BALL" | "ROLLING THUNDER" => Self::Trip(1),
            "FLYING FLURRY" => Self::Trip(2),
            "SPIN CYCLE" | "DIVING CORPSE" => Self::Trip(4),
            "HUMAN CANNON DRILL" => Self::Trip(5),
            "RAGING FLASH" => Self::Trip(6),
            "NATURE'S TORPEDO" | "TORSO SPIN" => Self::Trip(7),
            "FLYING JINKO" => Self::Fly(6),
            "FLYING THUNDER GOD" => Self::Fly(7),
            "BANSHEE SCREAM" => Self::Stun(2),
            "TELE-KINETIC SLAM" | "OPPONENT SLAM" | "LIGHTNING FROM ABOVE" => Self::Slam(4),
            "STINKY CLOUD" => Self::Slam(5),
            "TELEKINETIC SLAM" => Self::Slam(6),
            "TELEKINETIC TOSS" => Self::Slam(9),
            "TELEKINETIC THROW" => Self::Slam(11),
            "TOMBSTONE DROP" => Self::Quake(1),
            "EARTHQUAKE" => Self::Quake(4),
            "HELLFIRE" => Self::Quake(6),
            "SMOKEYCUT" => Self::Blink(1),
            "STEALTHY SHADOWS" => Self::Blink(2),
            "MIND WARP" | "TELE-PUNCH" => Self::Blink(4),
            "KICK FROM ABOVE" => Self::Blink(6),
            "DEATH FROM ABOVE" => Self::Blink(7),
            "FIND ME" => Self::Hide(12),
            "STATIC TELEPORT" => Self::Blink(11),
            "TELEPORT ATTACK" => Self::Blink(12),
            "VANISHING WINDS" => Self::Blink(3),
            "REFLECTOR" => Self::Parry(3),
            "DODGING SHADOWS" => Self::Ward,
            "HEAD SNAP" => Self::Heal(2),
            "CORPSE TAUNT" => Self::Heal(3),
            "MYSTIC FLOAT" | "DARKNESS" => Self::Parry(5),
            "ICE CLONE" => Self::Clone(1),
            "BLOODY SPEAR" => Self::Spear(1),
            "THROW SPEAR" => Self::Spear(12),
            "FREEZE BALL" => Self::Ice(6),
            "ICY BREEZE" => Self::Ice(15),
            _ => return None,
        })
    }

    /// The strike it is made with.
    pub fn action(self) -> usize {
        match self {
            Self::Ice(_) | Self::Spear(_) | Self::Bolt(_) | Self::Ground(_) => CAST,
            Self::Slam(_) | Self::Quake(_) | Self::Stun(_) => CAST,
            _ => RUSH,
        }
    }

    /// The number of its first clip.
    pub fn clip(self) -> Option<u8> {
        use Special::*;
        match self {
            Spear(n) | Ice(n) | Charge(n) | Trip(n) | Fly(n) | Bolt(n) | Ground(n) | Slam(n) | Quake(n) => Some(n),
            Blink(n) | Parry(n) | Clone(n) | Stun(n) | Heal(n) | Hide(n) => Some(n),
            Rush | Ward => None,
        }
    }

    /// It lands when its one clip says. The others go a way of their own.
    pub fn lands(self) -> bool {
        self.action() == CAST && !matches!(self, Self::Spear(_)) || matches!(self, Self::Charge(_))
    }

    /// It is where the foe is, however far.
    fn reaches(self) -> bool {
        matches!(self, Self::Slam(_) | Self::Quake(_) | Self::Stun(_))
    }

    /// Nothing the foe could be hit by, nor a thing to do while they are near.
    fn quiet(self) -> bool {
        matches!(self, Self::Parry(_) | Self::Clone(_) | Self::Heal(_) | Self::Hide(_) | Self::Ward)
    }
}

/// Where a strike lands, for those who guard or duck.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Height {
    /// Over a duck.
    High,
    /// Past a low guard.
    Mid,
    /// Past a high guard.
    Low,
    /// Any guard stops it.
    Any,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fall {
    No,
    Down,
    Up,
}

#[derive(Clone, Copy)]
pub struct Strike {
    pub contact: u32,
    pub duration: u32,
    pub reach: i32,
    pub damage: u8,
    pub advance: i32,
    /// From when on the next one of a string may follow.
    pub chain: u32,
    /// Which of the general strikes it is like, for its sound and the reaction to it.
    pub class: usize,
    pub height: Height,
    pub fall: Fall,
}

const fn general(class: usize, contact: u32, duration: u32, reach: i32, damage: u8, advance: i32) -> Strike {
    let height = match class {
        JAB | CROSS => Height::High,
        LOW | SWEEP | LOW_KICK => Height::Low,
        AIR | AIR_PUNCH | LUNGE => Height::Mid,
        _ => Height::Any,
    };
    let fall = match class {
        UPPER => Fall::Up,
        SWEEP | RUSH | SPIN => Fall::Down,
        _ => Fall::No,
    };
    Strike { contact, duration, reach, damage, advance, chain: contact + 3, class, height, fall }
}

/// The strikes of the fighter's own book come after the general ones.
pub const STEPS: usize = 16;
/// A button that waits for its strike, by its place in the book.
const PUSH: usize = 100;

pub const JAB: usize = 0;
pub const HEAVY: usize = 1;
pub const KICK: usize = 2;
pub const LOW: usize = 3;
pub const UPPER: usize = 4;
pub const SWEEP: usize = 5;
const AIR: usize = 6;
pub const RUSH: usize = 7;
pub const CAST: usize = 8;
const CROSS: usize = 9;
pub const ROUNDHOUSE: usize = 10;
pub const LOW_KICK: usize = 11;
pub const GRAB: usize = 12;
pub const LUNGE: usize = 13;
pub const SPIN: usize = 14;
pub const AIR_PUNCH: usize = 15;
pub type Style = [Strike; 16];
pub const STRIKES: Style = [
    general(JAB, 6, 20, 1100, 6, 18),
    general(HEAVY, 11, 32, 1160, 12, 24),
    general(KICK, 12, 34, 1440, 10, 12),
    general(LOW, 6, 22, 1030, 5, 8),
    general(UPPER, 12, 43, 1070, 17, 12),
    general(SWEEP, 13, 40, 1350, 11, 7),
    general(AIR, 7, 24, 1380, 12, 0),
    general(RUSH, 17, 46, 1600, 15, 62),
    general(CAST, 17, 44, 0, 7, 0),
    general(CROSS, 7, 23, 1090, 7, 22),
    general(ROUNDHOUSE, 14, 36, 1400, 12, 13),
    general(LOW_KICK, 10, 26, 1260, 7, 6),
    general(GRAB, 8, 31, 1180, 13, 10),
    general(LUNGE, 15, 38, 1290, 11, 32),
    general(SPIN, 17, 42, 1480, 14, 18),
    general(AIR_PUNCH, 6, 20, 1200, 8, 0),
];

// All four face buttons attack. Target is the keyboard equivalent of R2.
const BLOCK: u16 = TARGET | SHOULDERS[3];
const SPECIAL: u16 = ATTACKS[0] | ATTACKS[1];
const THROW: u16 = ATTACKS[0] | ATTACKS[2];
const THROW_TIME: u32 = 76;
/// From one special to the next.
pub const COOLDOWN: u32 = 72;
/// How long nothing thrown touches them, or nobody sees them.
const WARD: u32 = 300;

pub const LIMIT: u32 = 60 * 60;
// Leave 85 ticks for the spoken round number before the Fight cue.
pub const INTRO: u32 = 120;
pub const AIR_TIME: u32 = 40;
/// ... and until they stand again.
const LANDED: u32 = AIR_TIME + 20;
const FALL_TIME: u32 = 70;
/// When the hand has the weapon that it takes off the ground, and when they stand again.
pub const TAKES: u32 = 15;
const PICKED: u32 = 30;

#[derive(Clone, Copy)]
pub struct Player {
    pub team: usize,
    /// The one this player faces, and the one who last hit them.
    pub foe: usize,
    pub hitter: usize,
    /// On which side of the screen the foe is: 1 right, -1 left. `axis` points right on it.
    pub side: i32,
    /// Shown mirrored, as the players on the right are.
    pub mirror: bool,
    /// Which clip of its kind a reaction plays.
    pub reaction: usize,
    /// By their finishing move: it leaves them away from `pos`.
    pub won: bool,
    pub pos: Vec2,
    /// Where they were inside the walls after the last tick.
    kept: Vec2,
    pub axis: Vec2,
    pub hp: u8,
    pub trail: u8,
    pub motion: Motion,
    pub frame: u32,
    pub previous: (Motion, u32, usize),
    pub style: usize,
    pub style_count: usize,
    pub breakers: u8,
    pub combo: u8,
    pub damage: u8,
    pub combo_time: u32,
    pub special: Special,
    /// The one both punches do.
    first: Special,
    pub air: u32,
    pub cooldown: u32,
    /// How long the special before took to come back.
    pub rest: u32,
    /// Ticks out of sight, and with projectiles passing.
    pub veil: u32,
    ward: u32,
    held: u16,
    tap: (u16, u8),
    jump_buffer: u8,
    slam_damage: u8,
    /// What was pressed after it.
    queue: [Option<usize>; 6],
    /// The last directions, as `Push`es without a button, and how long ago they were let go.
    taps: [(Push, u8); 3],
    /// The strike follows one that hit.
    linked: bool,
    strike: Strike,
    pub step_speed: f32,
    buffer: Option<(usize, u8)>,
    pub speed: i32,
    air_speed: i32,
    /// How far above the floor they are in a fall between levels, or below it, in metres.
    pub drop: f32,
    /// From here to the weapon on the ground, if it can be taken.
    offer: Option<Vec2>,
    /// The step they take for it, in a tick.
    reach: Vec2,
    cancel: bool,
    stun: u32,
    last_hit: u32,
    /// What their own move sounds like, until somebody plays it.
    cue: Option<Cue>,
}

impl Player {
    fn new(pos: Vec2, special: Special) -> Self {
        Self {
            team: 0,
            foe: 0,
            hitter: 0,
            side: 1,
            mirror: false,
            reaction: 0,
            won: false,
            pos,
            kept: pos,
            axis: Vec2::X,
            hp: 100,
            trail: 100,
            motion: Motion::Idle,
            frame: 0,
            previous: (Motion::Idle, 0, 0),
            style: 0,
            style_count: 2,
            breakers: 3,
            combo: 0,
            damage: 0,
            combo_time: 0,
            special,
            first: special,
            air: 0,
            cooldown: 0,
            rest: COOLDOWN,
            veil: 0,
            ward: 0,
            held: 0,
            tap: (0, 0),
            jump_buffer: 0,
            slam_damage: 0,
            queue: [None; 6],
            taps: [(0, u8::MAX); 3],
            linked: false,
            strike: STRIKES[0],
            step_speed: 0.,
            buffer: None,
            speed: 0,
            air_speed: 0,
            drop: 0.,
            offer: None,
            reach: Vec2::ZERO,
            cancel: false,
            stun: 0,
            last_hit: 0,
            cue: None,
        }
    }

    fn set(&mut self, m: Motion) {
        if self.motion != m {
            self.previous = (self.motion, self.frame, self.style);
            self.motion = m;
            self.frame = 0;
            self.cancel = false;
        }
    }

    pub fn height(&self) -> f32 {
        let t = self.air as f32 / AIR_TIME as f32;
        2.24 * t * (1. - t)
    }

    /// The weapon from the ground goes back to where it lay.
    fn disarm(&mut self) {
        if self.style == ARMED {
            self.style = 0;
        }
    }

    /// Bends down for a weapon that lies so far away, with the clip that goes there.
    fn pick(&mut self, way: Vec2, facing: i32, book: &Book) {
        // The clips are of somebody who faces up the screen; the mirrored ones turn the other way.
        let ahead = self.axis * facing as f32;
        let left = -ahead.perp() * if self.mirror { -1. } else { 1. };
        let to = Vec2::new(way.dot(ahead), way.dot(left)) / 1000.;
        let off = |hands: &[Vec2; 2]| hands[0].normalize_or_zero().dot(to.normalize_or(Vec2::X));
        let clips = book.picks.iter().enumerate().filter(|(n, _)| *n != arms::UNUSED);
        let Some((clip, [_, hand])) = clips.max_by(|a, b| off(a.1).total_cmp(&off(b.1))) else { return };
        let rest = to - *hand;
        self.set(Motion::Pick);
        self.reaction = clip;
        self.reach = (ahead * rest.x + left * rest.y) * 1000. / TAKES as f32;
        self.cue = Some(Cue::Swing(false));
    }

    pub fn camera_lift(&self) -> f32 {
        if self.motion == Motion::Thrown {
            let t = (self.frame as f32 / 53.).min(1.);
            5.4 * t * (1. - t)
        } else if self.motion == Motion::Launch {
            let t = (self.frame as f32 / 27.).min(1.);
            3.4 * t * (1. - t)
        } else if self.motion == Motion::Strike(RUSH) && matches!(self.special, Special::Charge(1)) {
            let t = (self.frame as f32 / 46.).min(1.);
            3.6 * t * (1. - t)
        } else {
            self.height()
        }
    }

    pub fn fraction(m: Motion, frame: u32) -> Option<f32> {
        let frames = match m {
            Motion::Throw | Motion::Thrown => THROW_TIME,
            Motion::Dash(_) => 14,
            Motion::Hit | Motion::BodyHit => 19,
            Motion::Fall | Motion::Launch => FALL_TIME,
            Motion::Rise => 34,
            Motion::Breaker => 28,
            _ => return None,
        };
        Some((frame as f32 / frames as f32).min(1.))
    }

    /// Gone for a moment, on the way behind the foe.
    pub fn hidden(&self) -> bool {
        self.veil > 0
            || self.motion == Motion::Strike(RUSH)
                && matches!(self.special, Special::Blink(_))
                && (7..13).contains(&self.frame)
            || self.motion == Motion::Crash && trap::TRAPS.get(self.reaction).is_none_or(|t| t.lands.is_none())
    }

    /// Behind the ice that freezes whoever strikes it.
    pub fn cloned(&self) -> bool {
        self.motion == Motion::Strike(RUSH)
            && matches!(self.special, Special::Clone(_))
            && (4..38).contains(&self.frame)
    }

    /// Beaten, but up for the finishing move.
    fn dazed(&self) -> bool {
        self.hp == 0 && self.motion == Motion::Stagger
    }

    /// Out of the round: lying, or about to.
    pub fn beaten(&self) -> bool {
        self.hp == 0 && matches!(self.motion, Motion::Fall | Motion::Launch | Motion::Plunge | Motion::Crash)
    }

    /// How long the falls take.
    pub fn seconds(m: Motion) -> f32 {
        (if m == Motion::Thrown { THROW_TIME } else { FALL_TIME }) as f32 / 60.
    }

    pub fn down(&self) -> bool {
        matches!(
            self.motion,
            Motion::Fall
                | Motion::Launch
                | Motion::Rise
                | Motion::Breaker
                | Motion::Throw
                | Motion::Thrown
                | Motion::Fatal
                | Motion::Doomed
                | Motion::Plunge
                | Motion::Crash
        )
    }
    pub fn hurt(&self) -> bool {
        matches!(self.motion, Motion::Hit | Motion::BodyHit | Motion::Stagger | Motion::Frozen)
    }

    pub fn free(&self) -> bool {
        matches!(self.motion, Motion::Idle | Motion::Forward | Motion::Back | Motion::Circle(_) | Motion::Crouch)
    }

    fn input(&mut self, pad: u16, facing: i32, book: &Book) {
        let pressed = pad & !self.held;
        self.held = pad;
        if self.motion.paired() || matches!(self.motion, Motion::Plunge | Motion::Crash) {
            return;
        }
        let (forward, back) = if facing > 0 { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
        let tap = pressed & (RIGHT | LEFT);
        let diagonal = pad & UP != 0 && pad & (LEFT | RIGHT | BLOCK) != 0;
        if diagonal && pressed & (UP | LEFT | RIGHT | BLOCK) != 0 && self.air == 0 {
            self.jump_buffer = 6;
        }
        for (_, age) in &mut self.taps {
            *age = age.saturating_add(1);
        }
        for (dir, bit) in [UP, DOWN, forward, back].into_iter().enumerate().map(|(i, bit)| ((i + 1) * 4, bit)) {
            if pressed & bit != 0 {
                self.taps.rotate_right(1);
                self.taps[0] = (dir, 0);
            } else if pad & bit != 0
                && let Some(tap) = self.taps.iter_mut().find(|t| t.0 == dir)
            {
                tap.1 = 0;
            }
        }
        if tap != 0 && self.free() && pad & (UP | DOWN | BLOCK) == 0 {
            if self.tap.0 == tap && self.tap.1 > 0 {
                self.set(Motion::Dash(if tap == forward { 1 } else { -1 }));
                self.tap = (0, 0);
                self.cue = Some(Cue::Swing(false));
            } else {
                self.tap = (tap, 13);
            }
        }
        let button = ATTACKS.iter().position(|&b| pressed & b != 0);
        // The longest of the fighter's specials whose directions and button these are.
        let command = button.and_then(|button| {
            let asked = |keys: &[Push]| {
                let Some((last, before)) = keys.split_last() else { return false };
                let dirs = before.iter().chain((*last >= 4).then_some(last)).rev();
                let dirs: Vec<Push> = dirs.map(|k| k / 4 * 4).collect();
                last % 4 == button
                    && dirs.len() <= 3
                    && dirs.iter().zip(&self.taps).enumerate().all(|(i, (d, t))| *d == t.0 && t.1 < 12 + 8 * i as u8)
            };
            book.skills.iter().filter(|s| asked(&s.keys)).max_by_key(|s| s.keys.len()).map(|s| s.kind)
        });
        let command = command.filter(|_| self.cooldown == 0 && self.air == 0);
        let chord = |bits| pad & bits == bits && pressed & bits != 0;
        let action = if chord(SPECIAL) || command.is_some() || pressed & SHOULDERS[1] != 0 {
            if self.cooldown > 0 || self.air > 0 {
                return;
            }
            if matches!(self.motion, Motion::Strike(CAST | RUSH)) {
                return;
            }
            if command.is_some() && matches!(self.motion, Motion::Dash(_)) {
                self.set(Motion::Idle);
            }
            // The short way: both punches, and a direction for each of the others.
            let short = [forward, back, DOWN, UP].iter().position(|b| pad & b != 0).and_then(|i| book.skills.get(i));
            self.special = command.or(short.map(|s| s.kind)).unwrap_or(self.first);
            if self.special == Special::Ward {
                (self.ward, self.rest, self.cooldown) = (WARD, WARD, WARD);
                self.cue = Some(Cue::Swing(false));
                return;
            }
            Some(self.special.action())
        } else if chord(THROW) || pressed & SHOULDERS[2] != 0 {
            Some(GRAB)
        } else {
            button.map(|i| {
                let dir = [0, UP, DOWN, forward, back].iter().skip(1).position(|b| pad & b != 0).map_or(0, |d| d + 1);
                let push = i + dir * 4;
                if self.air == 0 && !book.steps.is_empty() && !diagonal && (dir != 1 || book.knows(push)) {
                    PUSH + push
                } else if self.air > 0 || pad & UP != 0 {
                    self.jump_buffer = 6;
                    if i < 2 { AIR_PUNCH } else { AIR }
                } else if pad & DOWN != 0 {
                    [LOW, UPPER, LOW_KICK, SWEEP][i]
                } else if pad & back != 0 && i == 3 {
                    SWEEP
                } else if pad & forward != 0 && i == 1 {
                    LUNGE
                } else if pad & forward != 0 && i == 3 {
                    SPIN
                } else {
                    [JAB, HEAVY, KICK, ROUNDHOUSE][i]
                }
            })
        };
        if let Some(i) = action {
            // Two keys pressed a frame or two apart should still produce
            // a chord, provided the first attack hasn't reached contact.
            if matches!(i, GRAB | CAST | RUSH)
                && matches!(self.motion, Motion::Strike(JAB | HEAVY | KICK | STEPS..))
                && self.frame < self.strike.contact.min(4)
            {
                self.set(Motion::Idle);
            }
            if self.buffer.is_some_and(|(b, _)| self.follows(b, book)) && !matches!(i, CAST | RUSH | GRAB) {
                if let Some(free) = self.queue.iter_mut().find(|q| q.is_none()) {
                    *free = Some(i);
                }
            } else {
                self.buffer = Some((i, if matches!(self.motion, Motion::Strike(STEPS..)) { 60 } else { 16 }));
                self.queue = [None; 6];
            }
        }
        let change = pressed & (TAG | SHOULDERS[0]) != 0 && pad & SHOULDERS[2] == 0;
        if change && matches!(self.motion, Motion::Strike(STEPS..)) {
            let push = Some(PUSH + SWITCH);
            if !self.buffer.is_some_and(|(b, _)| self.follows(b, book)) {
                self.buffer = push.map(|p| (p, 60));
                self.queue = [None; 6];
            } else if let Some(free) = self.queue.iter_mut().find(|q| q.is_none()) {
                *free = push;
            }
        } else if change && self.free() {
            self.previous = (self.motion, self.frame, self.style);
            self.frame = 0;
            // (one from the ground comes after all of their own)
            self.style = if self.style == ARMED { 0 } else { (self.style + 1) % self.style_count };
            self.cue = Some(Cue::Swing(false));
        }
    }

    /// Whether the string of the strike under way goes on with this press.
    fn follows(&self, action: usize, book: &Book) -> bool {
        matches!((self.motion, action.checked_sub(PUSH)), (Motion::Strike(i @ STEPS..), Some(push))
            if book.follow(Some(i - STEPS), self.style, push).is_some())
    }

    fn slide(&mut self) {
        self.pos += self.axis * self.speed as f32;
        self.speed = self.speed * 82 / 100;
    }

    fn advance(&mut self, facing: i32, gap: i32, book: &Book) -> Option<usize> {
        self.frame += 1;
        self.cooldown = self.cooldown.saturating_sub(1);
        self.combo_time = self.combo_time.saturating_sub(1);
        self.last_hit += 1;
        self.veil = self.veil.saturating_sub(1);
        self.ward = self.ward.saturating_sub(1);
        self.tap.1 = self.tap.1.saturating_sub(1);
        self.jump_buffer = self.jump_buffer.saturating_sub(1);
        if self.last_hit > 22 {
            self.trail = self.trail.saturating_sub(1).max(self.hp);
        }
        self.slide();
        let pad = self.held;
        let dir = i32::from(pad & RIGHT != 0) - i32::from(pad & LEFT != 0);
        self.buffer = self.buffer.and_then(|(i, n)| n.checked_sub(1).map(|t| (i, t)));
        if self.air > 0 {
            self.air -= 1;
            self.pos += self.axis * self.air_speed as f32;
            if self.air == 0 {
                // (a strike ends here, a jump in its landing)
                if self.motion != Motion::Jump {
                    self.set(Motion::Idle);
                }
                self.buffer = None;
            }
        }
        // The strike of the string to go on from, and whether it hit.
        let (mut after, mut hit) = (None, false);
        match self.motion {
            Motion::Dash(dir) if self.frame < 14 => {
                self.pos += self.axis * (facing * dir * (122 - self.frame as i32 * 6)) as f32;
                if self.frame < 7 || self.buffer.is_none() {
                    return None;
                }
            }
            Motion::Thrown => {
                if (16..48).contains(&self.frame) {
                    self.pos -= self.axis * facing as f32 * 95.;
                }
                if self.frame >= THROW_TIME {
                    self.set(if self.hp > 0 { Motion::Rise } else { Motion::Fall });
                    // The slam's clip has them on their back already.
                    self.frame = if self.hp > 0 { 0 } else { FALL_TIME };
                }
                return None;
            }
            Motion::Throw if self.frame < THROW_TIME => return None,
            // Where the clip has taken them.
            Motion::Throw => self.pos += self.axis * facing as f32 * 360.,
            Motion::Fall | Motion::Launch => {
                if self.frame >= FALL_TIME && self.hp > 0 {
                    self.set(Motion::Rise);
                }
                return None;
            }
            Motion::Fatal | Motion::Doomed | Motion::Plunge | Motion::Crash => return None,
            Motion::Pick if self.frame < PICKED => {
                if self.frame <= TAKES {
                    self.pos += self.reach;
                }
                // (somebody else may have been quicker)
                if self.frame == TAKES && self.offer.is_some() {
                    self.style = ARMED;
                    self.cue = Some(Cue::Weapon);
                }
                return None;
            }
            Motion::Rise if self.frame < 34 => return None,
            Motion::Breaker if self.frame < 28 => return None,
            Motion::Strike(i) => {
                let strike = self.strike;
                if self.frame <= strike.contact && gap > 875 {
                    self.pos += self.axis * (facing * strike.advance.min(gap - 875)) as f32;
                }
                if self.frame == strike.contact {
                    return Some(i);
                }
                if self.frame >= strike.chain
                    && self.air == 0
                    && self.buffer.is_some_and(|(b, _)| self.follows(b, book))
                {
                    after = Some(i - STEPS);
                }
                hit = self.cancel;
                let chain = after.is_some()
                    || self.cancel
                        && self.frame >= strike.contact + 3
                        && self.combo < 4
                        && matches!(i, JAB | CROSS | LOW | HEAVY | KICK | LUNGE)
                        && self.buffer.is_some();
                if self.frame < strike.duration && !chain {
                    return None;
                }
                // The next one goes on from the pose of this.
                if after.is_none() {
                    // (a press long before the end of a string was meant for the string)
                    self.buffer = self.buffer.filter(|(b, n)| *b < PUSH || *n > 60 - 16);
                    self.set(if self.air > 0 { Motion::Jump } else { Motion::Idle });
                }
            }
            _ if self.hurt() && self.frame < self.stun => return None,
            _ => {}
        }

        if self.air == 0 && self.jump_buffer > 0 && self.buffer.is_none_or(|(i, _)| matches!(i, AIR | AIR_PUNCH)) {
            self.jump_buffer = 0;
            self.air = AIR_TIME;
            self.air_speed = dir * 53;
            self.reaction = [2, 0, 1][(dir * facing + 1) as usize];
            self.set(Motion::Jump);
        }
        if self.air == 0 && pad & BLOCK != 0 {
            self.buffer = None;
            self.queue = [None; 6];
            self.set(if pad & DOWN != 0 { Motion::LowGuard } else { Motion::Guard });
            return None;
        }

        if let Some((mut i, _)) = self.buffer.take() {
            if self.air > 0 {
                if i != AIR_PUNCH {
                    i = AIR;
                }
            } else if matches!(i, AIR | AIR_PUNCH) {
                i = KICK;
            }
            if i == JAB && self.combo == 1 && self.combo_time > 50 {
                i = CROSS;
            }
            if i == GRAB
                && let Some(way) = self.offer.filter(|_| !book.picks.is_empty())
            {
                self.queue = [None; 6];
                self.pick(way, facing, book);
                return None;
            }
            if let Some(push) = i.checked_sub(PUSH) {
                if push == SWITCH && after.is_none() {
                    self.queue = [None; 6];
                    return None;
                }
                i = book.follow(after, self.style, push).map_or(
                    match push / 4 {
                        2 => [LOW, UPPER, LOW_KICK, SWEEP],
                        _ => [JAB, HEAVY, KICK, ROUNDHOUSE],
                    }[push % 4],
                    |step| STEPS + step,
                );
            }
            if matches!(i, RUSH | CAST) {
                self.rest = book.rest(self.special);
                self.cooldown = self.rest;
            }
            self.set(Motion::Strike(i));
            self.linked = hit && after.is_some();
            if let Some(step) = i.checked_sub(STEPS).and_then(|i| book.steps.get(i)) {
                self.strike = step.strike;
                self.style = if step.style == ARMED { ARMED } else { step.style.min(self.style_count - 1) };
            } else if matches!(i, RUSH | CAST) {
                self.strike = book.special(self.style, self.special);
            } else {
                self.strike = book.base[self.style][i];
            }
            let i = self.strike.class;
            // Dialled ahead is only what the string goes on with: the rest of a hammered button is forgotten.
            self.buffer = self.queue[0].take().filter(|n| self.follows(*n, book)).map(|n| (n, 60));
            self.queue.rotate_left(1);
            if self.buffer.is_none() {
                self.queue = [None; 6];
            }
            if i != CAST {
                self.cue = Some(if self.style >= 2 {
                    Cue::Weapon
                } else {
                    Cue::Swing(matches!(i, KICK | LOW_KICK | HEAVY | SWEEP | ROUNDHOUSE))
                });
            }
        } else if self.air == 0 {
            self.queue = [None; 6];
            let depth = i32::from(pad & DOWN != 0) - i32::from(pad & UP != 0);
            if dir != 0 && pad & DOWN != 0 {
                self.set(Motion::Crouch);
            } else if dir == 0 && depth != 0 {
                self.set(Motion::Circle(depth));
                // Arc about the opponent. Equal and opposite vertical inputs
                // orbit the pair, while equal inputs translate both together.
                let speed = 39.0_f32.min(gap as f32 * 0.034);
                let theta = speed / gap as f32;
                let (sin, cos) = theta.sin_cos();
                self.pos +=
                    (self.axis.perp() * (sin * depth as f32) + self.axis * ((1. - cos) * facing as f32)) * gap as f32;
                self.step_speed = speed;
            } else if self.motion == Motion::Jump && self.frame < LANDED && pad == 0 {
            } else {
                self.step_speed = if dir == facing { 46. } else { 35. };
                self.pos += self.axis * dir as f32 * self.step_speed;
                self.set(if dir == 0 {
                    Motion::Idle
                } else if dir == facing {
                    Motion::Forward
                } else {
                    Motion::Back
                });
            }
        }
        None
    }
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub pos: Vec2,
    pub velocity: Vec2,
    pub kind: Special,
}

impl Shot {
    pub fn height(&self) -> f32 {
        match self.kind {
            Special::Ground(_) => 0.3,
            Special::Spear(_) => 1.43,
            _ => 1.23,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub pos: Vec2,
    pub y: f32,
    pub age: u32,
    pub blocked: bool,
    pub kind: Option<Special>,
}

#[derive(Clone)]
pub struct Round {
    pub players: Vec<Player>,
    pub ticks: u32,
    pub impacts: Vec<Option<Impact>>,
    pub shots: Vec<Option<Shot>>,
    pub stop: u32,
    pub broken: u32,
    pub camera: Camera,
    pub books: Vec<Arc<Book>>,
    /// Whoever would lose the match by this blow stays up, dazed, for the finishing move.
    last_chance: Vec<bool>,
    pattern: u32,
    pub ground: Arc<Ground>,
    /// The level of it they are on.
    pub level: usize,
    /// Somebody falls out of it.
    pub plunge: Option<trap::Plunge>,
}

fn to_body(class: usize) -> bool {
    matches!(class, LOW | LOW_KICK | KICK | HEAVY | LUNGE | ROUNDHOUSE)
}
/// Where a blow of `class` landed, for the clip: head, side of the head, belly, legs, or thrown over by each.
fn landed(reaction: Motion, class: usize, dead: bool) -> usize {
    match (reaction, class) {
        (Motion::Fall, SWEEP) => 1,
        (Motion::Fall, SPIN | ROUNDHOUSE) => 2,
        (Motion::Fall, KICK | RUSH) => 3,
        (Motion::Hit, CROSS | AIR_PUNCH) => 1,
        (Motion::BodyHit, LOW | LOW_KICK) => 1,
        (Motion::BodyHit, HEAVY | LUNGE) => 2,
        (Motion::BodyHit, ROUNDHOUSE) => 3,
        (Motion::Launch, _) => usize::from(dead),
        _ => 0,
    }
}

impl Round {
    pub(crate) fn new(ids: &[Special], teams: &[usize]) -> Self {
        let count = ids.len();
        let mut players: Vec<Player> = ids.iter().map(|id| Player::new(Vec2::ZERO, *id)).collect();
        for (i, p) in players.iter_mut().enumerate() {
            let right = i % 2 == 1;
            (p.team, p.foe, p.hitter) = (teams[i], i ^ 1, i ^ 1);
            (p.side, p.mirror) = (if right { -1 } else { 1 }, right);
        }
        let mut round = Self {
            ticks: 0,
            impacts: vec![None; count],
            shots: vec![None; count],
            stop: 0,
            broken: 0,
            camera: Camera::default(),
            books: vec![Arc::default(); count],
            last_chance: vec![false; count],
            pattern: 0,
            ground: Arc::default(),
            level: 0,
            plunge: None,
            players,
        };
        round.settle(Arc::default());
        round
    }

    /// Puts everybody where a fight begins on this ground.
    pub fn settle(&mut self, mut ground: Arc<Ground>) {
        // What broke in the last round is whole again.
        if ground.levels.iter().any(Level::shattered) {
            Arc::make_mut(&mut ground).levels.iter_mut().for_each(|l| l.shatter(false));
        }
        (self.ground, self.level, self.plunge) = (ground, 0, None);
        self.line_up();
        self.choose_foes();
        self.separate();
    }

    /// Everybody stands where a fight begins on this level, each on the side they had.
    fn line_up(&mut self) {
        let Level { axis, apart, .. } = *self.floor();
        let crowd = self.players.len() > 2;
        for (i, p) in self.players.iter_mut().enumerate().filter(|(_, p)| p.motion != Motion::Crash || p.hp > 0) {
            let deep = if crowd { [-1., -1., 1., 1.][i % 4] * 900. } else { 0. };
            let right = if crowd { i % 2 == 1 } else { p.side < 0 };
            p.pos = axis * (if right { 0.5 } else { -0.5 } * apart) + axis.perp() * deep;
            (p.kept, p.axis, p.drop) = (p.pos, axis, 0.);
            p.disarm();
        }
        self.camera = Camera::along(axis);
    }

    /// Who has the weapon that lay on the ground.
    pub fn armed(&self) -> Option<usize> {
        self.players.iter().position(|p| p.style == ARMED)
    }

    /// Tells everybody near enough of the weapon on the ground.
    fn offer(&mut self) {
        let lies = self.ground.arm.filter(|a| a.level == self.level && self.armed().is_none());
        let lies = lies.filter(|a| !a.behind || self.floor().shattered());
        for p in &mut self.players {
            p.offer = lies.map(|a| a.at - p.pos).filter(|way| way.length() < arms::NEAR);
        }
    }

    pub fn floor(&self) -> &Level {
        &self.ground.levels[self.level]
    }

    fn enemies(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let team = self.players[i].team;
        (0..self.players.len()).filter(move |j| self.players[*j].team != team)
    }

    /// With more than one enemy, a player faces the nearest who still fights, and keeps to them for a while.
    fn choose_foes(&mut self) {
        if self.players.len() == 2 {
            return;
        }
        for i in 0..self.players.len() {
            let p = self.players[i];
            let lost = self.players[p.foe].hp == 0;
            if !(lost || p.free()) || p.down() {
                continue;
            }
            let far = |j: usize| {
                let d = p.pos.distance(self.players[j].pos);
                if j == p.foe { d * 0.75 } else { d }
            };
            let near = self.enemies(i).filter(|j| self.players[*j].hp > 0).min_by(|a, b| far(*a).total_cmp(&far(*b)));
            if let Some(j) = near {
                self.players[i].foe = j;
            }
        }
    }

    /// The teams with somebody left.
    fn standing(&self) -> usize {
        let teams = 1 + self.players.iter().map(|p| p.team).max().unwrap_or(0);
        (0..teams).filter(|t| self.players.iter().any(|p| p.team == *t && p.hp > 0)).count()
    }

    // Attract match. The left fighter sends the same directional and button
    // inputs as a human. Either player can hand the controls back at any time.
    fn demo_input(&self) -> u16 {
        let (a, b) = (self.players[0], self.players[1]);
        let n = self.ticks;
        if n < 29 || n % 432 > 395 {
            return UP;
        }
        if (225..255).contains(&(n % 432)) {
            return DOWN;
        }
        let gap = self.gap(0);
        if a.down() || a.hurt() {
            return 0;
        }
        if a.cancel && matches!(a.motion, Motion::Strike(JAB | CROSS)) && a.frame == a.strike.contact + 1 {
            return if a.combo == 1 { 1 } else { 4 };
        }
        if matches!(a.motion, Motion::Strike(_)) {
            return 0;
        }
        let desired = [0, 2, 1][((n + 65) / 255 % 3) as usize] % a.style_count;
        if a.free() && a.style != ARMED && a.style != desired && n.is_multiple_of(9) {
            return TAG;
        }
        if a.air > 0 {
            return if a.air <= 24 { 4 } else { 0 };
        }
        if n % 330 > 271 {
            return LEFT;
        }
        if a.style >= 2 && (1270..=1830).contains(&gap) {
            return if n.is_multiple_of(9) { RIGHT | 2 } else { 0 };
        }
        if gap > 1200 && a.cooldown == 0 {
            return SPECIAL;
        }
        if b.down() {
            return if gap > 1290 { RIGHT } else { UP };
        }
        if n % 244 > 216 {
            return TARGET;
        }
        if gap > 1640 && n > 100 && n.is_multiple_of(3) {
            return RIGHT | UP;
        }
        if gap > 965 {
            return RIGHT;
        }
        if n.is_multiple_of(16) {
            return [1, 2, DOWN | 2, 8, 1, 4, DOWN | 8, 1][(n / 16 % 8) as usize];
        }
        0
    }

    /// The pad of a player nobody holds. The choices are written for one on the right.
    fn computer(&self, i: usize, skill: usize) -> u16 {
        let pad = self.decide(i, skill);
        if self.players[i].side < 0 || pad & (LEFT | RIGHT) == 0 { pad } else { pad ^ (LEFT | RIGHT) }
    }

    /// The next button of a string for the computer, or a first one that reaches.
    fn dial(&self, i: usize, turn: u32, skill: usize) -> u16 {
        let (p, book) = (&self.players[i], &self.books[i]);
        let near = |s: &&usize| {
            let s = &book.steps[**s].strike;
            s.reach + s.advance * s.contact as i32 > self.gap(i)
        };
        let from = if let Motion::Strike(n) = p.motion {
            let Some(step) = n.checked_sub(STEPS).and_then(|n| book.steps.get(n)) else { return 0 };
            // A better one finishes more of the strings, and stops in a guard.
            if p.frame != p.strike.contact + 1 || !p.cancel || (turn + p.frame) % 7 > 2 + skill as u32 {
                return 0;
            }
            step.next.iter().collect()
        } else {
            // And it mostly starts with those that lead on.
            let all: Vec<_> = book.roots[p.style].iter().filter(near).collect();
            let on: Vec<_> = all.iter().copied().filter(|s| !book.steps[**s].next.is_empty()).collect();
            if on.is_empty() || turn as usize % 5 > skill { all } else { on }
        };
        let pick = from.get((turn as usize * 7 + p.frame as usize) % from.len().max(1));
        let pad = pick.map_or(0, |s| book::pad(book.steps[**s].push));
        // The choices are written for one on the right.
        if pad & (LEFT | RIGHT) == 0 { pad } else { pad ^ (LEFT | RIGHT) }
    }

    fn decide(&self, i: usize, skill: usize) -> u16 {
        let b = self.players[i];
        let a = self.players[b.foe];
        let gap = self.gap(i);
        // Each their own rhythm. The second player's is the plain one.
        let other = (i as u32 + 3) % 4;
        let phase = self.ticks + other * 37;
        let turn = phase / (49 - skill as u32 * 4);
        if self.ticks < 18 && skill < 2 {
            return 0;
        }
        let choice = (turn * 17 + turn / 3 * 5 + a.hp as u32 / 20 + self.pattern + other * 5) % 13;
        if b.hurt() && a.combo >= 2 && turn.is_multiple_of(4) {
            return LEFT | TARGET;
        }
        if b.free() && phase > 175 && phase.is_multiple_of(10) {
            let desired = [0, 1, 2][((phase + 95) / 317 % 3) as usize] % b.style_count;
            if b.style != desired && b.style != ARMED {
                return TAG;
            }
        }
        // A weapon is worth a moment, if the other is not upon them.
        if b.free() && b.offer.is_some() && gap > 1300 && choice % 3 <= skill as u32 && turn.is_multiple_of(3) {
            return if b.held & SHOULDERS[2] == 0 { SHOULDERS[2] } else { 0 };
        }
        if a.down() {
            return if gap > 2020 { LEFT } else { 0 };
        }
        if b.down() || b.hurt() {
            return 0;
        }
        if let Motion::Strike(STEPS..) = b.motion {
            return self.dial(i, turn, skill);
        }
        if matches!(b.motion, Motion::Strike(_)) {
            return if b.cancel && b.frame == b.strike.contact + 1 && choice.is_multiple_of(3) { 2 } else { 0 };
        }
        if self.shots[b.foe].is_some() && choice < 5 {
            return if gap > 2200 && choice == 2 { UP } else { TARGET };
        }
        if b.air > 0 {
            return if b.air < 25 { 4 } else { 0 };
        }
        if (60..88).contains(&(phase % 342)) && gap > 1160 && self.shots[b.foe].is_none() {
            return DOWN;
        }
        if gap > 1550 {
            if b.cooldown == 0 && phase > 95 && (choice > 7 || gap > 2600) {
                let n = turn as usize % 5;
                let still = |s: &book::Skill| s.kind.quiet();
                let other = self.books[i].skills.get(n).is_some_and(|s| !still(s));
                return SPECIAL | if other { [LEFT, RIGHT, DOWN, UP, 0][n] } else { 0 };
            }
            return if choice == 3 && phase > 120 { LEFT | UP } else { LEFT };
        }
        if choice == 10 && phase % 175 < 25 && gap > 1000 {
            return UP;
        }
        if phase % 203 > 160 && gap < 1930 && b.hp > 22 {
            return RIGHT;
        }
        if (phase % 136 < 22 || matches!(a.motion, Motion::Strike(_)) && choice <= 2) && phase > 50 {
            return if choice == 2 { DOWN | TARGET } else { TARGET };
        }
        if phase.is_multiple_of(49 - skill as u32 * 4) {
            if !self.books[i].steps.is_empty() && choice != 4 {
                return self.dial(i, turn, skill);
            }
            if gap > 1160 {
                return 4;
            }
            return [1, 2, 4, DOWN | 8, THROW, 2, DOWN | 2, 1, 8, 2, DOWN | 1, 4, 1][choice as usize];
        }
        let range = if b.style >= 2 { 1380 } else { 1060 };
        if gap > range { LEFT } else { 0 }
    }

    /// Whether this attack reached the target, guarded or not. `target` is as they were before the tick's blows.
    fn contact(&mut self, i: usize, (attack, kind): (usize, Special), j: usize, target: Player) -> bool {
        let source = self.players[i];
        let gap = source.pos.distance(self.players[j].pos).round() as i32;
        let s = if attack == CAST { self.books[i].special(source.style, kind) } else { source.strike };
        // One of the book, which says itself what it does.
        let own = attack >= STEPS;
        let attack = s.class;
        let stuns = matches!(attack, CAST | RUSH) && self.books[i].fact(kind).is_some_and(book::Fact::stuns);
        let seized = attack == CAST && matches!(kind, Special::Slam(_));
        let held = seized || attack == CAST && matches!(kind, Special::Stun(_));
        let low = !held && s.height == Height::Low
            || attack == CAST && matches!(kind, Special::Ground(_) | Special::Quake(_));
        let duck = matches!(target.motion, Motion::Crouch | Motion::LowGuard)
            || matches!(target.motion, Motion::Strike(_)) && target.strike.height == Height::Low;
        let projectile = attack == CAST;
        // Thrown up, they can be hit again before they land.
        let juggled = target.motion == Motion::Launch && (6..36).contains(&target.frame) && source.combo < 8;
        let delta = target.pos - source.pos;
        let lateral = delta.perp_dot(source.axis).abs();
        let width = match attack {
            HEAVY | LUNGE | CROSS if source.style >= 2 => 660.,
            SWEEP | SPIN | ROUNDHOUSE => 790.,
            KICK | AIR | HEAVY => 425.,
            GRAB => 245.,
            _ => 302.,
        };
        if (!projectile && (gap > s.reach || lateral > width || delta.dot(source.axis) * source.side as f32 <= 0.))
            || target.down() && !juggled
            || (duck
                && !low
                && !held
                && (s.height == Height::High || attack == GRAB || projectile && s.height == Height::Any))
            || (projectile && target.ward > 0 && !held && !matches!(kind, Special::Quake(_)))
            || (target.height() > 0.34 && (low || projectile || matches!(attack, JAB | GRAB)))
        {
            return false;
        }
        if target.motion == Motion::Strike(RUSH) && target.frame > 3 && target.frame < 38 {
            let ice = matches!(target.special, Special::Clone(_)) && !projectile;
            if ice {
                let p = &mut self.players[i];
                p.set(Motion::Frozen);
                (p.stun, p.speed, p.air, p.hitter) = (80, 0, 0, j);
                Cue::Freeze.play();
            }
            if ice || matches!(target.special, Special::Clone(_) | Special::Parry(_)) {
                return false;
            }
        }
        let blocked = match target.motion {
            Motion::Guard => !low && attack != GRAB,
            Motion::LowGuard => s.height != Height::Mid,
            _ => false,
        };
        let dir = source.side;
        self.impacts[j] = Some(Impact {
            pos: target.pos - source.axis * (dir as f32 * 190.),
            y: if low {
                0.56
            } else if duck {
                0.9
            } else if matches!(attack, JAB | CROSS | AIR | AIR_PUNCH) {
                1.53
            } else {
                1.25
            },
            age: 0,
            blocked,
            kind: projectile.then_some(kind),
        });
        self.stop = self.stop.max(if blocked {
            2
        } else if s.damage >= 12 {
            6
        } else {
            4
        });
        if blocked {
            self.push(j, i, 29);
            Cue::Block(attack).play();
            return true;
        }
        let attacker = &mut self.players[i];
        attacker.cancel = true;
        attacker.veil = 0;
        if !target.hurt() {
            attacker.combo = 0;
            attacker.damage = 0;
        }
        let combo = attacker.combo;
        let damage = self.damage(i, target.style, &s, own, kind, combo);
        let attacker = &mut self.players[i];
        attacker.damage = attacker.damage.saturating_add(damage);
        attacker.combo = attacker.combo.saturating_add(1);
        attacker.combo_time = 84;
        let finisher = !own && attacker.combo >= 4
            || !own && attacker.combo >= 3 && matches!(attack, KICK | HEAVY | ROUNDHOUSE | SPIN);
        if attack == GRAB {
            attacker.set(Motion::Throw);
            attacker.speed = 0;
            attacker.buffer = None;
            attacker.queue = [None; 6];
        }
        if attack == GRAB {
            self.hold(i, j);
        }
        let last_chance = self.last_chance[j];
        let other = &mut self.players[j];
        other.hitter = i;
        if attack == GRAB {
            other.slam_damage = damage;
        } else {
            other.hp = other.hp.saturating_sub(damage);
        }
        other.last_hit = 0;
        other.air = 0;
        other.veil = 0;
        other.buffer = None;
        other.queue = [None; 6];
        other.jump_buffer = 0;
        if attack == GRAB {
            other.set(Motion::Thrown);
            other.speed = 0;
            Cue::Impact(attack).play();
            return true;
        }
        let doomed = other.hp == 0 && last_chance;
        let (reaction, push, stun) = if doomed && target.hp > 0 {
            (Motion::Stagger, 20, u32::MAX)
        } else if stuns && !seized && other.hp > 0 && target.air == 0 && !juggled {
            (Motion::Stagger, 0, 61)
        } else if other.hp == 0
            || finisher
            || s.fall != Fall::No
            || seized
            || projectile && matches!(kind, Special::Quake(_))
            || target.air > 0
            || juggled
        {
            let up = s.fall == Fall::Up || seized || juggled;
            // Strings go on under whoever flies.
            let push = if own && up {
                90
            } else if up {
                322
            } else {
                222
            };
            (if up { Motion::Launch } else { Motion::Fall }, push, 0)
        } else if projectile {
            if matches!(kind, Special::Bolt(_) | Special::Ground(_)) {
                (Motion::BodyHit, 69, 26)
            } else if matches!(kind, Special::Ice(_)) {
                (Motion::Frozen, 0, 80)
            } else {
                (Motion::Stagger, -((gap - 890).max(0) * 18 / 100), 61)
            }
        } else if to_body(attack) {
            (Motion::BodyHit, if attack == HEAVY { 38 } else { 20 }, 20)
        } else {
            (Motion::Hit, 14, 16)
        };
        // Held until the string can go on.
        let next = source.motion.step().is_some_and(|s| !self.books[i].steps[s].next.is_empty());
        let stun = if next { stun.max(s.chain - s.contact + 3) } else { stun };
        // Who lands a blow is ready first. Who is stopped by a guard may not be.
        // shortcut: the disc's own times are in the reactions, whose numbers only the program knows.
        let stun = if own && matches!(reaction, Motion::Hit | Motion::BodyHit) {
            stun.max((s.duration - s.contact + 3).min(45))
        } else {
            stun
        };
        other.set(reaction);
        // Already in the air.
        other.frame = if juggled { 8 } else { 0 };
        other.stun = stun;
        other.reaction = landed(reaction, attack, other.hp == 0);
        let down = other.down();
        self.push(j, i, push);
        sdk::rumble(j as u8, 0.48, 0.12);
        match (attack, kind) {
            (CAST, Special::Ice(_)) => Cue::Freeze,
            (CAST, Special::Spear(_)) => Cue::SpearHit,
            _ if down => Cue::Slam,
            _ => Cue::Impact(attack),
        }
        .play();
        true
    }

    /// What a blow takes from one in that style, after so many others. `own`: one of the book, which says itself what it does.
    fn damage(&self, i: usize, style: usize, s: &Strike, own: bool, kind: Special, combo: u8) -> u8 {
        let (attacker, attack) = (&self.players[i], s.class);
        let stuns = matches!(attack, CAST | RUSH) && self.books[i].fact(kind).is_some_and(book::Fact::stuns);
        // The second stance trades some kick power for stronger punches.
        let base = match (attack, attacker.style, kind) {
            _ if own => s.damage,
            (CAST, _, Special::Slam(_)) if stuns => 8,
            _ if stuns => 0,
            (CAST, _, Special::Bolt(_) | Special::Ground(_) | Special::Slam(_)) => s.damage.max(8),
            (CAST, _, Special::Quake(_)) => s.damage.max(9),
            (CAST, _, _) => s.damage,
            (JAB | CROSS | HEAVY | LUNGE | SPIN, 2, _) => s.damage + 3,
            (JAB | CROSS | HEAVY, 1, _) => s.damage + 2,
            (KICK | SWEEP, 1, _) => s.damage - 2,
            _ => s.damage,
        };
        if own || matches!(attack, CAST | RUSH) {
            return base;
        }
        let exposed = u8::from(style >= 2 && attack != GRAB);
        (base + exposed).saturating_sub(combo.saturating_mul(2)).max(3)
    }

    /// Sends a player away from another, or towards them.
    fn push(&mut self, j: usize, from: usize, speed: i32) {
        let away = self.players[j].pos - self.players[from].pos;
        let p = &mut self.players[j];
        p.speed = if away.dot(p.axis) < 0. { -speed } else { speed };
    }

    /// Takes a player behind the one they face. In a duel both change sides, and the camera stays.
    fn pass(&mut self, i: usize) {
        let (p, j) = (self.players[i], self.players[i].foe);
        let dir = p.axis * p.side as f32;
        self.players[i].pos = self.floor().keep(self.players[j].pos, self.players[j].pos + dir * 960.);
        if self.players.len() == 2 {
            for p in &mut self.players {
                p.side = -p.side;
            }
        }
    }

    /// The throw's two clips were made for fighters this far apart. Both make room for its landing inside the ring.
    fn hold(&mut self, i: usize, j: usize) {
        let dir = self.players[i].axis * self.players[i].side as f32;
        let from = self.players[i].pos;
        let back = (4100. + ground::MARGIN - self.floor().reach(from, dir)).clamp(0., 3200.);
        let back = from.distance(self.floor().keep(from, from - dir * back));
        self.players[i].pos = from - dir * back;
        let p = &mut self.players[j];
        p.pos = from + dir * (1160. - back);
        p.foe = i;
        p.axis = -dir * p.side as f32;
    }

    /// Moves two players apart. Whoever stands at the edge leaves it to the other.
    pub fn shove(&mut self, i: usize, j: usize, by: Vec2) {
        for (me, by) in [(i, by * -0.5), (j, by * 0.5)] {
            let from = self.players[me].pos;
            let to = from + by;
            let kept = self.floor().keep(from, to);
            self.players[me].pos = kept;
            let other = if me == i { j } else { i };
            let from = self.players[other].pos;
            self.players[other].pos = self.floor().keep(from, from + kept - to);
        }
    }

    /// The leftmost and the rightmost.
    pub fn edges(&self) -> [Vec2; 2] {
        let right = self.camera.right();
        let by = |a: &&Player, b: &&Player| a.pos.dot(right).total_cmp(&b.pos.dot(right));
        [self.players.iter().min_by(by), self.players.iter().max_by(by)].map(|p| p.map_or(Vec2::ZERO, |p| p.pos))
    }

    /// What the camera has to show, across.
    pub fn width(&self) -> f32 {
        let [a, b] = self.edges();
        if self.players.len() == 2 { a.distance(b) } else { self.camera.width() }
    }

    /// Between a player and the one they face.
    pub fn gap(&self, i: usize) -> i32 {
        let p = &self.players[i];
        p.pos.distance(self.players[p.foe].pos).round() as i32
    }

    /// Two fighters stay inside the walls, and neither too near nor too far from each other.
    fn pair(&mut self) {
        let level = self.floor().clone();
        let kept = [0, 1].map(|i| self.players[i].kept);
        let mut at = [0, 1].map(|i| level.keep(kept[i], self.players[i].pos));
        let between = |at: [Vec2; 2]| (at[1] - at[0]).try_normalize().unwrap_or(self.players[0].axis);
        for _ in 0..4 {
            let far = at[0].distance(at[1]);
            let more = far.clamp(ring::MIN_GAP, ring::MAX_GAP) - far;
            if more.abs() < 0.01 {
                break;
            }
            let way = between(at) * more;
            // Whoever stands at a wall leaves the rest to the other.
            let first = level.keep(at[0], at[0] - way * 0.5);
            let rest = way - (at[0] - first);
            let second = level.keep(at[1], at[1] + rest);
            at = [first, second];
        }
        if at[0].distance(at[1]) < ring::MIN_GAP - 1. {
            // In a corner: away from it, along the first wall.
            let side = between(at).perp() * ring::MIN_GAP;
            let free = [side, -side].map(|by| level.keep(at[1], at[1] + by));
            at[1] = if free[0].distance(at[0]) > free[1].distance(at[0]) { free[0] } else { free[1] };
        }
        (self.players[0].pos, self.players[1].pos) = (at[0], at[1]);
    }

    fn separate(&mut self) {
        let duel = self.players.len() == 2;
        let apart = |p: &Player| p.motion.paired() || p.motion == Motion::Crash;
        if duel && !self.players.iter().any(apart) {
            self.pair();
        } else if !duel {
            for i in 0..self.players.len() {
                for j in 0..i {
                    let (a, b) = (self.players[i], self.players[j]);
                    let way = b.pos - a.pos;
                    let near = ring::MIN_GAP * 0.8 - way.length();
                    if near > 0. && !a.down() && !b.down() {
                        let half = way.normalize_or(Vec2::X) * near * 0.5;
                        self.players[i].pos -= half;
                        self.players[j].pos += half;
                    }
                }
            }
            let level = self.floor().clone();
            for p in self.players.iter_mut().filter(|p| p.motion != Motion::Crash) {
                p.pos = level.keep(p.kept, p.pos);
            }
        }
        for p in &mut self.players {
            p.kept = p.pos;
        }
        let right = (!duel).then(|| self.camera.right());
        for i in 0..self.players.len() {
            self.face(i, right);
        }
        let lift = self.players.iter().map(Player::camera_lift).fold(0., f32::max);
        if duel {
            let left = usize::from(self.players[0].side < 0);
            self.camera.follow([self.players[left].pos, self.players[1 - left].pos], lift);
        } else {
            let seen: Vec<Vec2> = self
                .players
                .iter()
                .filter(|p| p.hp > 0 || p.frame < 90 && p.motion != Motion::Crash)
                .map(|p| p.pos)
                .collect();
            self.camera.crowd(&seen, lift);
        }
    }

    /// Turns a player to the one they face. `right` is where that is on the screen, if they may walk round each other.
    fn face(&mut self, i: usize, right: Option<Vec2>) {
        let p = self.players[i];
        let way = (self.players[p.foe].pos - p.pos).normalize_or(p.axis * p.side as f32);
        let p = &mut self.players[i];
        if let Some(right) = right.filter(|_| !matches!(p.motion, Motion::Throw | Motion::Thrown)) {
            // The foe may walk round to the other side. Straight behind or before is on neither.
            let side = if way.dot(right) > 0. { 1 } else { -1 };
            if side != p.side && way.dot(right).abs() > 0.2 {
                p.side = side;
                p.axis = -p.axis;
                (p.speed, p.air_speed) = (-p.speed, -p.air_speed);
            }
        }
        let axis = way * p.side as f32;
        // Stay committed through contact. An opponent can move off
        // the attack line during startup, and a rush cannot home in.
        if let Motion::Strike(_) = p.motion {
            if p.frame > p.strike.contact {
                p.axis = p.axis.lerp(axis, 0.32).normalize_or(axis);
            }
        } else if !matches!(p.motion, Motion::Throw | Motion::Thrown) || right.is_none() {
            p.axis = axis;
        }
    }

    /// What a string and the specials do on the way. Gives the attack that lands in this tick, if one still does.
    fn go_on(&mut self, i: usize, mut attack: Option<usize>) -> Option<usize> {
        let p = self.players[i];
        let foe = &self.players[p.foe];
        let open = foe.hurt() || foe.motion == Motion::Launch;
        if std::mem::take(&mut self.players[i].linked) && open {
            // The strikes of a string connect: they step after whom the last one pushed. Only a breaker gets out.
            let gap = self.gap(i);
            let foe = &mut self.players[p.foe];
            foe.stun = foe.stun.max(foe.frame + p.strike.contact + 2);
            let slide = foe.speed.abs() * 82 / 18;
            let step = (gap + slide - p.strike.reach + 60) / p.strike.contact as i32 + 1;
            let strike = &mut self.players[i].strike;
            strike.advance = strike.advance.max(step.min(170));
            // Bodies that touch keep them apart, however far the step.
            strike.reach += 300;
        }
        if p.motion == Motion::Strike(RUSH) {
            match p.special {
                Special::Blink(_) if p.frame == 10 => self.pass(i),
                Special::Heal(_) | Special::Hide(_) if attack.is_some() => {
                    let heal = self.books[i].fact(p.special).map_or(0, |f| f.heal);
                    let me = &mut self.players[i];
                    me.hp = (me.hp + heal).min(100);
                    me.trail = me.trail.max(me.hp);
                    me.veil = if heal == 0 { WARD } else { 0 };
                    attack = None;
                }
                Special::Parry(_) | Special::Clone(_) => attack = None,
                _ => {}
            }
        }
        attack
    }

    /// What they throw leaves the hand.
    fn shoot(&mut self, i: usize) -> Cue {
        let p = self.players[i];
        let (kind, dir) = (p.special, p.axis * p.side as f32);
        self.shots[i] = Some(Shot {
            pos: p.pos + dir * 440.,
            velocity: dir * if matches!(kind, Special::Spear(_)) { 158. } else { self.books[i].flight(kind) },
            kind,
        });
        match kind {
            Special::Ice(_) => Cue::Ice,
            Special::Spear(_) => Cue::Spear,
            _ => Cue::Bolt,
        }
    }

    fn effects(&mut self) {
        for hit in &mut self.impacts {
            if let Some(h) = hit {
                h.age += 1;
                if h.age > 17 {
                    *hit = None
                }
            }
        }
        self.broken = self.broken.saturating_sub(1);
    }

    fn sound(&mut self) {
        self.players.iter_mut().filter_map(|p| p.cue.take()).for_each(Cue::play);
    }

    fn step(&mut self, pads: &[u16]) {
        self.effects();
        for ((p, &pad), book) in self.players.iter_mut().zip(pads).zip(&self.books) {
            p.input(pad, p.side, book);
        }
        self.sound();
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        if self.plunging() {
            return;
        }
        self.ticks += 1;
        let falls = |p: &Player| matches!(p.motion, Motion::Fall | Motion::Launch) && self.floor().shatters(p.pos);
        if self.players.iter().any(falls) {
            Arc::make_mut(&mut self.ground).levels[self.level].shatter(true);
        }
        self.choose_foes();
        for (i, &pad) in pads.iter().enumerate().take(self.players.len()) {
            let p = self.players[i];
            let toward = if p.side > 0 { RIGHT } else { LEFT };
            let j = p.hitter;
            let able = p.hp > 0 && p.hurt() && p.breakers > 0;
            if able && pad & toward != 0 && pad & BLOCK != 0 && self.players[j].combo >= 2 {
                let p = &mut self.players[i];
                p.set(Motion::Breaker);
                p.breakers -= 1;
                p.speed = 0;
                p.buffer = None;
                let victim = &mut self.players[j];
                victim.set(Motion::Fall);
                (victim.air, victim.combo_time, victim.reaction) = (0, 0, 0);
                self.push(j, i, 205);
                self.broken = 46;
                self.stop = 6;
                Cue::Slam.play();
                return;
            }
        }
        let gaps: Vec<i32> = (0..self.players.len()).map(|i| self.gap(i)).collect();
        self.offer();
        let mut attacks: Vec<Option<usize>> = vec![];
        for ((p, gap), book) in self.players.iter_mut().zip(gaps).zip(&self.books) {
            attacks.push(p.advance(p.side, gap, book));
        }
        self.sound();
        for (i, attack) in attacks.iter_mut().enumerate() {
            *attack = self.go_on(i, *attack);
        }
        for victim in self.players.iter_mut().filter(|p| p.motion == Motion::Thrown && p.frame == 49) {
            victim.hp = victim.hp.saturating_sub(victim.slam_damage);
            victim.slam_damage = 0;
            victim.last_hit = 0;
            self.stop = 5;
            Cue::Slam.play();
        }
        self.separate();
        self.trapped();
        if self.plunge.is_some() {
            return;
        }
        let before = self.players.clone();
        let mut struck: Vec<Option<(usize, Special)>> = vec![None; before.len()];
        for (i, attack) in attacks.iter_mut().enumerate() {
            if *attack == Some(CAST) && before[i].special.reaches() {
                Cue::Bolt.play();
                struck[i] = Some((before[i].foe, before[i].special));
            } else if *attack == Some(CAST) {
                self.shoot(i).play();
                *attack = None;
            }
            if let Some(shot) = &mut self.shots[i] {
                let from = shot.pos;
                let enemies = before.iter().enumerate().filter(|(_, p)| p.team != before[i].team && !p.beaten());
                let wall = self.ground.levels[self.level].reach(from, shot.velocity.normalize_or(Vec2::X));
                let past = enemies.clone().all(|(_, p)| (p.pos - from).dot(shot.velocity) < 0.);
                let hit = enemies.map(|(j, p)| (j, p.pos - from)).find(|(_, delta)| {
                    let u = (delta.dot(shot.velocity) / shot.velocity.length_squared()).clamp(0., 1.);
                    (*delta - shot.velocity * u).length() <= 235.
                });
                shot.pos += shot.velocity;
                if let Some((j, _)) = hit {
                    *attack = Some(CAST);
                    struck[i] = Some((j, shot.kind));
                    self.shots[i] = None;
                } else if wall < shot.velocity.length() || past {
                    self.shots[i] = None;
                }
            }
        }
        // Simultaneous grabs tech. A clean strike beats a grab.
        let thrown: Vec<bool> = attacks.iter().map(Option::is_some).collect();
        for (i, attack) in attacks.iter_mut().enumerate() {
            let foe = before[i].foe;
            if *attack == Some(GRAB) && thrown[foe] && before[foe].foe == i {
                *attack = None;
            }
        }
        for (i, attack) in attacks.into_iter().enumerate() {
            let Some(n) = attack else { continue };
            // One blow, one victim: the one they face, or another who stands in its way.
            let mut targets = vec![struck[i].map_or(before[i].foe, |s| s.0)];
            if struck[i].is_none() && n != GRAB {
                targets.extend(self.enemies(i).filter(|j| *j != before[i].foe));
            }
            for j in targets {
                if self.contact(i, (n, struck[i].map_or(before[i].special, |s| s.1)), j, before[j]) {
                    break;
                }
            }
        }
    }

    /// The team with the most health, if one has.
    pub fn best(&self) -> Option<usize> {
        let health = |t: usize| self.players.iter().filter(|p| p.team == t).map(|p| u32::from(p.hp)).sum::<u32>();
        let teams = 1 + self.players.iter().map(|p| p.team).max().unwrap_or(0);
        let most = (0..teams).map(health).max()?;
        let mut first = (0..teams).filter(|t| health(*t) == most);
        first.next().filter(|_| first.next().is_none())
    }

    /// The player to show for the winners.
    pub fn winner(&self) -> Option<usize> {
        let team = self.best()?;
        (0..self.players.len()).filter(|i| self.players[*i].team == team).max_by_key(|i| self.players[*i].hp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arcade,
    Versus,
    Solo,
    Practice,
    Teams,
    Free,
}

/// The finishing move of a player.
#[derive(Clone, Copy)]
pub struct Finisher {
    /// When the winner is called.
    pub ticks: u32,
    /// How far apart it starts, and how far back the other flies, in millimetres.
    pub far: f32,
    pub fly: f32,
    /// How far aside of the winner's line the other stands, in metres.
    pub aside: f32,
}

/// Ticks from the end of the match to the winner's name.
pub const CALL: u32 = 33;
/// Ticks the stage goes dark in before a finishing move begins.
pub const DUSK: u32 = 24;

pub struct Spar {
    /// The players' archives.
    pub cast: Vec<usize>,
    /// Who has a pad. The others are the computer's.
    pub humans: Vec<bool>,
    pub online: bool,
    /// Ticks since "Finish him".
    pub finish: u32,
    /// Ticks since a finishing move was asked for: the stage goes dark.
    pub dark: u32,
    pub fatal: Vec<Option<Finisher>>,
    pub arena: usize,
    pub mode: Mode,
    pub paused: bool,
    /// The open page of the move list: one of three styles, or the specials.
    pub page: Option<usize>,
    pub demo: bool,
    pub round: Round,
    /// By team.
    pub wins: Vec<u8>,
    pub number: u8,
    pub intro: u32,
    pub end: u32,
    pub skill: usize,
    pub history: [(u16, u32); 7],
}

impl Spar {
    pub fn new(cast: &[usize], arena: usize, mode: Mode, ids: &[&str], skill: usize) -> Self {
        let specials: Vec<Special> = ids.iter().map(|id| Special::for_fighter(id)).collect();
        let teams: Vec<usize> = (0..ids.len()).map(|i| if mode == Mode::Teams { i % 2 } else { i }).collect();
        Self {
            cast: cast.to_vec(),
            humans: (0..ids.len()).map(|i| i == 0 || i == 1 && mode == Mode::Versus).collect(),
            online: false,
            finish: 0,
            dark: 0,
            fatal: vec![None; ids.len()],
            arena,
            mode,
            paused: false,
            page: None,
            demo: false,
            round: Round::new(&specials, &teams),
            wins: vec![0; if mode == Mode::Teams { 2 } else { ids.len() }],
            number: 1,
            intro: if mode == Mode::Practice { 0 } else { INTRO },
            end: 0,
            skill: skill.min(4),
            history: [(0, 0); 7],
        }
    }

    /// The same on all computers of an online match.
    pub fn hash(&self) -> u32 {
        self.round.players.iter().fold(self.round.ticks, |h, p| {
            [p.pos.x.to_bits(), p.pos.y.to_bits(), p.hp.into(), p.frame]
                .iter()
                .fold(h, |h, v| h.wrapping_mul(16_777_619) ^ v)
        })
    }

    /// Won by the finishing move.
    pub fn fatality(&self) -> bool {
        self.end > 0 && self.round.players.iter().any(|p| p.won)
    }

    pub fn finished(&self) -> bool {
        self.wins.contains(&2)
    }

    fn reset(&mut self, rematch: bool) {
        let old = std::mem::take(&mut self.round.players);
        let books = std::mem::take(&mut self.round.books);
        let of = |f: fn(&Player) -> usize| old.iter().map(f).collect::<Vec<_>>();
        let ground = self.round.ground.clone();
        self.round = Round::new(&old.iter().map(|p| p.first).collect::<Vec<_>>(), &of(|p| p.team));
        self.round.settle(ground);
        (self.finish, self.dark) = (0, 0);
        self.round.books = books;
        for (new, previous) in self.round.players.iter_mut().zip(&old) {
            new.style_count = previous.style_count;
        }
        self.round.pattern = if rematch { 0 } else { self.number as u32 * 7 };
        if rematch {
            self.number = 1;
            self.wins.fill(0);
        } else {
            self.number += 1;
            for (p, q) in self.round.players.iter_mut().zip(&old) {
                p.breakers = q.breakers;
                p.style = q.style;
                p.disarm();
            }
        }
        self.intro = if self.mode == Mode::Practice { 0 } else { INTRO };
        self.paused = false;
        self.end = 0;
        self.history.fill((0, 0));
        sdk::release_keys();
    }

    /// Returns true when an arcade win should advance the ladder.
    pub fn tick(&mut self, input: &Input) -> bool {
        let press = |k| input.keys.iter().any(|(_, key)| *key == k);
        if self.demo && press(Key::Start) {
            self.demo = false;
            if self.finished() {
                self.reset(true);
            }
            self.paused = false;
            sdk::release_keys();
            return false;
        }
        if self.end > 0 {
            // Who was beaten at the edge falls first.
            if self.round.plunging() {
                self.round.effects();
                return false;
            }
            self.end += 1;
            self.dark += u32::from(self.dark > 0);
            self.round.effects();
            let winner = self.round.best();
            // A victory is for the match: after a round they stay ready.
            let last = self.finished();
            for (p, book) in self.round.players.iter_mut().zip(&self.round.books) {
                p.frame += 1;
                p.air = p.air.saturating_sub(1);
                p.combo_time = p.combo_time.saturating_sub(1);
                p.trail = p.trail.saturating_sub(1).max(p.hp);
                p.slide();
                if self.end == 34 {
                    p.air = 0;
                    if p.motion.paired() {
                        // They stay as the finishing move left them.
                    } else if last && winner == Some(p.team) && p.hp > 0 {
                        p.set(Motion::Win);
                    } else if p.hp > 0 {
                        p.set(Motion::Idle);
                    }
                }
                if p.motion == Motion::Win && p.frame >= book.win {
                    p.set(Motion::Victory);
                }
            }
            self.round.separate();
            if self.end < 34 {
                self.round.trapped();
            }
            if self.finished() {
                let seen = self.round.winner().and_then(|i| self.round.books.get(i));
                let seen = seen.map_or(226., |b| b.win as f32 + b.victory.wait.max(60.));
                if self.demo && self.end as f32 > 34. + seen {
                    self.reset(true);
                }
                if self.end > 48 && press(Key::Start) {
                    if self.mode == Mode::Arcade && winner == Some(0) {
                        return true;
                    }
                    self.reset(true);
                }
            } else if self.end >= 149 || (self.end > 48 && press(Key::Start)) {
                self.reset(false);
            }
            return false;
        }
        if press(Key::Start) {
            self.paused = !self.paused;
            self.page = None;
            Cue::Move.play();
        }
        self.paused |= input.blurred && !self.online;
        if self.paused {
            if press(Key::Button(0)) {
                let style = self.round.players[0].style;
                self.page = if self.page.is_none() { Some(style) } else { None };
            }
            if let Some(page) = &mut self.page {
                *page = (*page + usize::from(press(Key::Right)) + 3 * usize::from(press(Key::Left))) % 4;
            }
            if press(Key::Button(2)) {
                self.reset(true);
            }
            return false;
        }
        if self.intro > 0 {
            self.intro -= 1;
            for p in &mut self.round.players {
                p.frame += 1;
            }
            if self.intro == INTRO - 1 {
                Cue::Round(self.number).play();
            } else if self.intro == 35 {
                Cue::Fight.play();
            }
            return false;
        }
        let mut pads = vec![0; self.round.players.len()];
        for (i, pad) in pads.iter_mut().enumerate() {
            *pad = if self.humans[i] && !self.demo {
                input.pads.get(i).copied().unwrap_or(0)
            } else if self.mode == Mode::Practice {
                0
            } else if self.finish > 0 {
                self.finisher(i)
            } else if i == 0 && self.round.books[0].steps.is_empty() {
                self.round.demo_input()
            } else {
                self.round.computer(i, self.skill)
            };
        }
        let p1 = pads[0];
        if self.mode == Mode::Practice && p1 & !self.round.players[0].held != 0 {
            self.history.rotate_right(1);
            self.history[0] = (p1, self.round.ticks);
        }
        if self.finish > 0 {
            return self.finishing(&mut pads);
        }
        // shortcut: only a duel has the finishing move, until its clips are cut for a crowd.
        let duel = self.round.players.len() == 2 && self.mode != Mode::Practice;
        self.round.last_chance = (0..pads.len()).map(|i| duel && self.wins[1 - i] == 1).collect();
        self.round.step(&pads);
        if self.mode == Mode::Practice {
            for p in &mut self.round.players {
                // Nobody is beaten here, except by a deadly fall.
                if p.motion != Motion::Crash {
                    p.hp = p.hp.max(1);
                }
                if self.round.plunge.is_none() && (p.last_hit > 100 || p.hp == 1 && p.last_hit > 45) {
                    p.hp = 100;
                    p.trail = 100;
                    p.breakers = 3;
                }
            }
            // Out of a deadly fall they are back where they began.
            if self.round.plunge.is_none() && self.round.players.iter().any(|p| p.motion == Motion::Crash) {
                for p in &mut self.round.players {
                    (p.hp, p.trail, p.breakers) = (100, 100, 3);
                    p.set(Motion::Idle);
                }
                self.round.settle(self.round.ground.clone());
            }
        } else if self.round.standing() == 1 && self.round.players.iter().any(|p| p.dazed()) {
            self.finish = 1;
            self.round.shots.fill(None);
            // The rest of the last combo does not count.
            self.round.players.iter_mut().for_each(|p| p.buffer = None);
        } else if self.round.plunge.is_none() && (self.round.ticks >= LIMIT || self.round.standing() < 2) {
            self.conclude();
        }
        false
    }

    fn conclude(&mut self) {
        self.end = 1;
        for p in self.round.players.iter_mut().filter(|p| p.dazed()) {
            p.set(Motion::Fall);
        }
        if let Some(team) = self.round.best() {
            self.wins[team] += 1;
        }
        self.round.shots.fill(None);
    }

    /// What the computer does with a dazed loser.
    fn finisher(&self, i: usize) -> u16 {
        let p = &self.round.players[i];
        if p.hp == 0 || self.finish < 40 {
            0
        } else if self.round.gap(i) > 1500 {
            if p.side > 0 { RIGHT } else { LEFT }
        } else if self.finish > 75 {
            SPECIAL
        } else {
            0
        }
    }

    /// From "Finish him" until the loser lies: by the finishing move, any other blow, or by themselves.
    fn finishing(&mut self, pads: &mut [u16]) -> bool {
        self.finish += 1;
        let Some(loser) = self.round.players.iter().position(|p| p.hp == 0) else { return false };
        let i = 1 - loser;
        if self.dark > 0 {
            self.dark += 1;
        }
        if self.round.players[i].motion == Motion::Fatal {
            for p in &mut self.round.players {
                p.frame += 1;
            }
            self.round.separate();
            let long = self.fatal[i].map_or(0, |f| f.ticks);
            // Whoever has seen it goes on with a button.
            let p = &mut self.round.players[i];
            let skip = p.frame > 180 && pads[i] & !p.held & 15 != 0;
            p.held = pads[i];
            // The text comes a little after the end of the match.
            if p.frame + CALL >= long || skip {
                self.conclude();
            }
            return false;
        }
        pads[loser] = 0;
        let held = pads[i];
        if self.finish < 40 {
            pads[i] = 0;
        }
        let near = self.round.gap(i) < 2300 && self.round.players[i].free();
        let asked = pads[i] & SPECIAL == SPECIAL || pads[i] & SHOULDERS[1] != 0;
        if let Some(Finisher { far, fly, .. }) = self.fatal[i].filter(|_| self.dark == DUSK) {
            let p = self.round.players[i];
            let dir = p.axis * p.side as f32;
            // Room for both and what they do, away from the edge.
            let level = self.round.floor();
            let mut at = level.within(p.pos, p.pos + dir * far * 0.5, ground::MARGIN + 1500.);
            // The other lands inside too.
            let more = far * 0.5 + fly + ground::MARGIN + 400. - level.reach(at, dir);
            at = level.keep(at, at - dir * more.max(0.));
            for (n, m, end) in [(i, Motion::Fatal, -0.5), (loser, Motion::Doomed, 0.5)] {
                let p = &mut self.round.players[n];
                p.set(m);
                (p.frame, p.speed, p.air, p.style) = (0, 0, 0, if n == i { 0 } else { p.style });
                p.pos = at + dir * (far * end);
            }
            self.round.players[i].won = true;
            return false;
        }
        if self.fatal[i].is_some() && asked && near && self.dark == 0 {
            self.dark = 1;
            Cue::Slam.play();
        }
        if self.dark > 0 {
            self.round.players[i].held = held;
            self.round.players.iter_mut().for_each(|p| p.frame += 1);
            return false;
        }
        if asked {
            pads[i] &= !(SPECIAL | SHOULDERS[1]);
        }
        self.round.step(pads);
        // A button held since the last combo is not pressed again.
        self.round.players[i].held = held;
        let lying = matches!(self.round.players[loser].motion, Motion::Fall | Motion::Launch | Motion::Thrown);
        if self.finish > 330 && !lying {
            self.round.players[loser].set(Motion::Fall);
        }
        if lying && self.round.players[loser].motion != Motion::Thrown {
            self.conclude();
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    pub fn duel(gap: i32) -> Round {
        let mut r = Round::new(&[Special::Spear(1), Special::Ice(8)], &[0, 1]);
        r.players[0].pos.x = -(gap as f32) * 0.5;
        r.players[1].pos.x = gap as f32 * 0.5;
        r
    }

    fn both<T: std::fmt::Debug>(r: &Round, f: impl Fn(&Player) -> T) -> [T; 2] {
        [f(&r.players[0]), f(&r.players[1])]
    }

    pub fn wait(r: &mut Round, ticks: usize, pads: [u16; 2]) {
        for _ in 0..ticks {
            r.step(&pads);
        }
    }

    pub fn start() -> Input {
        Input { keys: vec![(0, Key::Start)], ..Default::default() }
    }

    #[test]
    fn a_weapon_is_taken_off_the_ground_and_goes_back() {
        let mut r = duel(3000);
        let picks = (0..arms::CLIPS).map(|n| [Vec2::from_angle(n as f32 * 0.7) * 0.5; 2]).collect();
        r.books[0] = Arc::new(Book { picks, ..Book::default() });
        let lies = ground::Lies { level: 0, at: Vec2::new(-700., 300.), behind: false };
        Arc::make_mut(&mut r.ground).arm = Some(lies);
        wait(&mut r, 1, [SHOULDERS[2], 0]);
        assert_eq!((r.players[0].motion, r.armed()), (Motion::Pick, None));
        wait(&mut r, TAKES as usize, [0, 0]);
        // The hand is where it lies.
        let [_, hand] = r.books[0].picks[r.players[0].reaction];
        let p = r.players[0];
        let at = p.pos + (p.axis * hand.x - p.axis.perp() * hand.y) * 1000.;
        assert!(at.distance(lies.at) < 120., "{at}");
        assert_eq!(r.armed(), Some(0));
        // Nobody else can have it now, and another style lets it go.
        wait(&mut r, 40, [0, 0]);
        assert!(r.players.iter().all(|p| p.offer.is_none()));
        wait(&mut r, 1, [TAG, 0]);
        assert_eq!((r.armed(), r.players[0].style), (None, 0));
        // Too far away it is the grip for a throw.
        Arc::make_mut(&mut r.ground).arm = Some(ground::Lies { at: Vec2::new(0., 4000.), ..lies });
        wait(&mut r, 1, [0, 0]);
        wait(&mut r, 1, [SHOULDERS[2], 0]);
        assert_eq!(r.players[0].motion, Motion::Strike(GRAB));
    }

    #[test]
    fn hits_have_one_contact_and_can_be_blocked_ducked_or_miss() {
        for (gap, guard, expected) in [(900, 0, 94), (900, TARGET, 100), (900, DOWN | RIGHT, 100), (1600, 0, 100)] {
            let mut r = duel(gap);
            wait(&mut r, 60, [1, guard]);
            assert_eq!(r.players[1].hp, expected);
        }
    }

    #[test]
    fn sweep_beats_high_block_and_jump_beats_sweep() {
        for (guard, hp) in [(TARGET, 89), (DOWN | TARGET, 100), (UP | RIGHT, 100)] {
            let mut r = duel(980);
            wait(&mut r, 24, [DOWN | 8, guard]);
            assert_eq!(r.players[1].hp, hp);
            wait(&mut r, 112, [0, 0]);
            assert_eq!(r.players[1].motion, Motion::Idle);
        }
    }

    #[test]
    fn a_jump_goes_up_or_flips_its_way_and_lands() {
        for (pad, flip) in [(UP | BLOCK, 0), (UP | RIGHT, 1), (UP | LEFT, 2)] {
            let mut r = duel(3000);
            wait(&mut r, 8, [pad, 0]);
            assert_eq!((r.players[0].motion, r.players[0].reaction), (Motion::Jump, flip));
            wait(&mut r, LANDED as usize + 2, [0, 0]);
            assert_eq!(r.players[0].motion, Motion::Idle);
        }
    }

    #[test]
    fn both_players_can_land_the_last_hit() {
        let mut r = duel(920);
        for p in &mut r.players {
            p.hp = 1;
        }
        wait(&mut r, 8, [1, 1]);
        assert_eq!(both(&r, |p| p.hp), [0, 0]);
        assert_eq!(r.winner(), None);
    }

    #[test]
    fn buffered_chain_finishes_or_consumes_a_breaker() {
        for defend in [false, true] {
            let mut r = duel(900);
            for t in 0..46 {
                let pad = match t {
                    0 | 10 => 1,
                    25 => 4,
                    _ => 0,
                };
                r.step(&[pad, if defend && t >= 23 { LEFT | TARGET } else { 0 }]);
            }
            if defend {
                assert_eq!(r.players[1].breakers, 2);
                assert_eq!(r.players[0].motion, Motion::Fall);
                assert!(r.broken > 0);
            } else {
                assert_eq!(r.players[0].combo, 3);
                assert_eq!(r.players[1].motion, Motion::Fall);
            }
        }
    }

    #[test]
    fn ranged_moves_pull_freeze_and_can_be_evaded() {
        let mut r = duel(3150);
        wait(&mut r, 56, [SPECIAL, 0]);
        assert_eq!(r.players[1].motion, Motion::Stagger);
        assert!(r.gap(0) < 1070);
        let mut r = duel(3150);
        wait(&mut r, 60, [0, SPECIAL]);
        assert_eq!(r.players[0].motion, Motion::Frozen);
        wait(&mut r, 84, [0, 0]);
        assert_eq!(r.players[0].motion, Motion::Idle);
        let mut r = duel(3150);
        wait(&mut r, 60, [DOWN | LEFT, SPECIAL]);
        assert_eq!(r.players[0].hp, 100);
    }

    #[test]
    fn cpu_finishes_two_rounds_pause_and_rematch_work() {
        let mut game = Spar::new(&[0, 1], 0, Mode::Solo, &["scorpion", "subzero"], 0);
        game.tick(&start());
        for _ in 0..80 {
            game.tick(&Input::default());
        }
        assert!(game.paused);
        assert_eq!(game.intro, INTRO);
        game.tick(&start());
        for _ in 0..2 * LIMIT {
            game.tick(&Input::default());
            if game.finished() && game.end > 60 {
                break;
            }
        }
        assert_eq!(game.wins, [0, 2]);
        assert_eq!(game.number, 2);
        assert_eq!(game.round.players[0].hp, 0);
        game.tick(&start());
        assert_eq!(game.wins, [0, 0]);
        assert_eq!(game.round.players[0].hp, 100);
        assert_eq!(game.number, 1);
    }

    #[test]
    fn only_the_match_ends_with_a_victory() {
        for (wins, last) in [(vec![0, 0], false), (vec![1, 0], true)] {
            let mut game = Spar::new(&[0, 1], 0, Mode::Versus, &["scorpion", "subzero"], 0);
            (game.intro, game.wins, game.round.players[1].hp) = (0, wins, 0);
            game.conclude();
            for _ in 0..40 {
                game.tick(&Input::default());
            }
            assert_eq!(game.round.players[0].motion, if last { Motion::Win } else { Motion::Idle });
            for _ in 0..game.round.books[0].win {
                game.tick(&Input::default());
            }
            assert_eq!(game.round.players[0].motion == Motion::Victory, last);
        }
        // The first shot: on the side they turn to, and there once its time is over.
        let shot = &Book::default().victory.shots[0];
        assert!(shot.view(9.).is_none());
        let (eye, _, share) = shot.view(35.).unwrap();
        assert!(eye.x < -4. && eye.z.abs() < 0.1 && share == 1.);
        // Another waits straight out from where they will come to.
        let shot = book::Shot { out: 1., angle: 1., away: 1.15, walks: false, ..*shot };
        let (eye, point, _) = shot.view(35.).unwrap();
        assert!((eye.z, eye.x) == (point.z, point.x - 1.15) && point.z > 0.5 && point.x < -0.8);
    }

    #[test]
    fn practice_restores_health_and_keeps_running() {
        let mut game = Spar::new(&[0, 1], 0, Mode::Practice, &["subzero", "kabal"], 0);
        game.round.players[1].hp = 10;
        for _ in 0..LIMIT + 128 {
            game.tick(&Input::default());
        }
        assert_eq!(game.round.players[1].hp, 100);
        assert_eq!(game.end, 0);
    }

    #[test]
    fn demo_and_takeover_use_normal_match_controls() {
        let mut game = Spar::new(&[0, 1], 0, Mode::Solo, &["scorpion", "subzero"], 2);
        game.demo = true;
        for _ in 0..300 {
            game.tick(&Input::default());
        }
        assert!(game.round.players[1].hp < 100);
        game.tick(&start());
        assert!(!game.demo && !game.paused);
    }

    #[test]
    fn double_tap_dashes_and_holding_jump_only_jumps_once() {
        let mut r = duel(3300);
        r.step(&[RIGHT, LEFT]);
        r.step(&[0, 0]);
        r.step(&[RIGHT, LEFT]);
        assert_eq!(both(&r, |p| p.motion), [Motion::Dash(1); 2]);
        wait(&mut r, 20, [0, 0]);
        assert!(r.gap(0) < 1500);
        wait(&mut r, 46, [UP | RIGHT, UP | LEFT]);
        assert_eq!(both(&r, |p| p.air), [0, 0]);
    }

    #[test]
    fn sidesteps_orbit_a_stationary_target_and_the_camera_tracks_across_pi() {
        let mut r = duel(1920);
        let target = r.players[1].pos;
        let mut last = Vec2::X;
        for _ in 0..354 {
            r.step(&[UP, 0]);
            assert_eq!(r.gap(0), 1920);
            assert!(target.distance(r.players[1].pos) < 0.1);
            let (_, _, yaw, _) = r.camera.frame(16. / 9., 1920.);
            let right = Vec2::new(yaw.cos(), -yaw.sin());
            assert!(last.dot(right) > 0.999);
            assert!(right.dot(r.players[0].axis) > 0.99);
            last = right;
        }
        assert!(r.players[0].pos.y.abs() > 500.);
        assert_eq!(r.players[0].air, 0);
        assert_eq!(r.players[0].motion, Motion::Circle(-1));
        wait(&mut r, 354, [DOWN, 0]);
        assert!(r.players[0].pos.distance(Vec2::new(-960., 0.)) < 0.2);
    }

    #[test]
    fn movement_and_hits_stay_relative_after_a_quarter_turn() {
        let mut r = duel(1800);
        wait(&mut r, 72, [UP, 0]);
        let (a, b) = (r.players[0], r.players[1]);
        assert!((a.pos.x - b.pos.x).abs() < 55.);
        wait(&mut r, 20, [RIGHT, 0]);
        assert!(r.gap(0) < 1000);
        let start = r.players[0].pos;
        wait(&mut r, 34, [0, 8]);
        assert_eq!(r.players[0].hp, 88);
        let delta = r.players[0].pos - start;
        assert!(delta.y < -80. && delta.x.abs() < 3., "knockback {delta:?}");
    }

    #[test]
    fn sidesteps_dodge_projectiles_and_committed_straight_attacks() {
        for (gap, p1, p2) in [(3500, SPECIAL, UP), (3500, DOWN, SPECIAL), (1100, RIGHT | 2, DOWN)] {
            let mut r = duel(gap);
            wait(&mut r, 70, [p1, p2]);
            assert_eq!(both(&r, |p| p.hp), [100, 100]);
            assert!(r.shots.iter().all(Option::is_none));
        }
        let mut r = duel(1050);
        wait(&mut r, 20, [8, UP]);
        assert!(r.players[1].hp < 100, "a wide kick catches the sidestep");
    }

    #[test]
    fn grab_breaks_standing_guard_and_applies_lethal_damage_on_landing() {
        let mut r = duel(890);
        r.players[1].hp = 9;
        wait(&mut r, 25, [THROW, TARGET]);
        assert_eq!(both(&r, |p| p.motion), [Motion::Throw, Motion::Thrown]);
        assert_eq!(r.players[1].hp, 9);
        wait(&mut r, 49, [0, 0]);
        assert_eq!(r.players[1].hp, 0);
        assert!(r.gap(0) > 3200);
        let mut r = duel(900);
        wait(&mut r, 40, [THROW, THROW]);
        assert_eq!(both(&r, |p| p.hp), [100, 100]);
    }

    #[test]
    fn face_buttons_and_ps2_shoulders_are_independent() {
        for (button, attack) in ATTACKS.into_iter().zip([JAB, HEAVY, KICK, ROUNDHOUSE]) {
            let mut r = duel(950);
            r.step(&[button, SHOULDERS[3]]);
            assert_eq!(both(&r, |p| p.motion), [Motion::Strike(attack), Motion::Guard]);
        }
        let mut r = duel(920);
        r.step(&[TAG | SHOULDERS[2], SHOULDERS[0]]);
        assert_eq!(both(&r, |p| p.style), [0, 1]);
        assert_eq!(r.players[0].motion, Motion::Strike(GRAB));
        let mut r = duel(3100);
        r.step(&[ATTACKS[0], 0]);
        r.step(&[SPECIAL, 0]);
        assert_eq!(r.players[0].motion, Motion::Strike(CAST));
    }

    #[test]
    fn special_commands_can_be_entered_from_either_side() {
        for (sides, pads) in [([1, 1], [LEFT, RIGHT, RIGHT | 1]), ([-1, -1], [RIGHT, LEFT, LEFT | 1])] {
            let mut r = duel(3200);
            r.books = vec![book::tests::sample().into(), book::tests::sample().into()];
            let i = usize::from(sides[0] < 0);
            for pad in [pads[0], 0, pads[1], pads[2]] {
                let mut both = [0, 0];
                both[i] = pad;
                r.step(&both);
            }
            assert_eq!((r.players[i].motion, r.players[i].special), (Motion::Strike(CAST), Special::Spear(1)));
        }
    }

    #[test]
    fn strings_connect_across_styles_and_need_the_right_buttons() {
        let play = |buttons: &[u16], guard: u16| {
            let mut r = duel(900);
            r.books = vec![book::tests::sample().into(), book::tests::sample().into()];
            for b in buttons {
                r.step(&[*b, guard]);
                r.step(&[0, guard]);
            }
            wait(&mut r, 130, [0, guard]);
            r
        };
        // Pressed ahead of time, all five hit.
        let r = play(&[1, 1, TAG, 1, 4], 0);
        assert_eq!((r.players[1].hp, r.players[0].style), (60, 1));
        // Another button is not of the string, and is too late to be the start of a new one.
        assert_eq!(play(&[1, 2], 0).players[0].style, 0);
        assert_eq!(play(&[1, 1, TAG, 1, 4], TARGET).players[1].hp, 100);
    }

    #[test]
    fn a_hammered_button_stops_with_the_hand() {
        for button in [1, 2, 4, 8] {
            let mut r = duel(2400);
            r.books = vec![book::tests::sample().into(), book::tests::sample().into()];
            for _ in 0..20 {
                r.step(&[button, 0]);
                r.step(&[0, 0]);
            }
            let mut begun = 0;
            for _ in 0..240 {
                let before = r.players[0].frame;
                r.step(&[0, 0]);
                let p = &r.players[0];
                begun += usize::from(matches!(p.motion, Motion::Strike(_)) && p.frame < before);
            }
            // (what the string still has, or the one press just before the end of a strike)
            assert!(begun <= 2 && r.players[0].free(), "{button}: {begun} more");
        }
    }

    #[test]
    fn a_teleport_ends_behind_the_foe_and_a_clone_freezes_the_attacker() {
        let mut r = duel(2400);
        r.players[0].first = Special::Blink(1);
        let far = r.players[1].pos.x;
        wait(&mut r, 12, [SPECIAL, 0]);
        assert!(r.players[0].pos.x > far && r.players[0].side == -1 && r.players[0].hidden());
        wait(&mut r, 60, [0, 0]);
        assert!(r.players[1].hp < 100 && r.camera.right().x > 0.9);
        let mut r = duel(900);
        r.players[1].first = Special::Clone(1);
        wait(&mut r, 5, [0, SPECIAL]);
        wait(&mut r, 12, [1, 0]);
        assert_eq!((r.players[0].motion, r.players[1].hp), (Motion::Frozen, 100));
    }

    #[test]
    fn ring_bounds_and_camera_survive_prolonged_wall_pressure() {
        let mut r = duel(2810);
        for pad in [[LEFT, RIGHT], [UP, DOWN], [RIGHT, RIGHT], [RIGHT, LEFT], [DOWN, DOWN], [LEFT, LEFT]] {
            for _ in 0..600 {
                r.step(&pad);
                let (center, distance, angle, pitch) = r.camera.frame(4. / 3., r.gap(0) as f32);
                assert!(center.is_finite() && distance.is_finite() && angle.is_finite() && pitch.is_finite());
                assert!(r.players.iter().all(|p| p.pos.length() <= 4640.1));
                assert!((850..=5700).contains(&r.gap(0)));
                assert!(r.players[0].axis.dot(r.players[1].axis) > 0.999);
            }
        }
    }

    #[test]
    fn arcade_win_advances_only_after_the_second_round() {
        let mut game = Spar::new(&[0, 1], 0, Mode::Arcade, &["scorpion", "subzero"], 0);
        for n in 1..=2 {
            game.intro = 0;
            game.round.ticks = LIMIT - 1;
            game.round.players[1].hp = 25;
            game.tick(&Input::default());
            assert_eq!(game.wins, [n, 0]);
            for _ in 0..60 {
                assert!(!game.tick(&Input::default()));
            }
            assert_eq!(game.tick(&start()), n == 2);
        }
    }

    #[test]
    fn four_fight_in_two_teams_or_each_for_themselves() {
        for (mode, sides) in [(Mode::Teams, 2), (Mode::Free, 4)] {
            let ids = ["scorpion", "subzero", "raiden", "kabal"];
            let mut game = Spar::new(&[0, 1, 2, 3], 0, mode, &ids, 2);
            assert_eq!(game.wins.len(), sides);
            game.demo = true;
            for _ in 0..60 * 400 {
                game.tick(&Input::default());
                for p in &game.round.players {
                    assert!(p.pos.length() <= 4641. && p.axis.is_normalized());
                    let foe = &game.round.players[p.foe];
                    assert_ne!(foe.team, p.team);
                    assert!((foe.pos - p.pos).dot(p.axis) * p.side as f32 > -200. || !p.free(), "faces its foe");
                }
                if game.finished() {
                    break;
                }
            }
            assert!(game.finished(), "{mode:?} is decided");
        }
    }

    #[test]
    fn a_beaten_duellist_stays_up_for_the_finishing_move() {
        let start = |mode| {
            let mut game = Spar::new(&[0, 1], 0, mode, &["scorpion", "subzero"], 0);
            (game.intro, game.wins, game.fatal) =
                (0, vec![1, 0], vec![Some(Finisher { ticks: 100, far: 1500., fly: 5000., aside: 0. }), None]);
            (game.round.players[0].pos.x, game.round.players[1].pos.x) = (-500., 500.);
            game.round.players[1].hp = 1;
            let pad = |pad| Input { pads: [pad, 0, 0, 0], ..Input::default() };
            for _ in 0..15 {
                game.tick(&pad(2));
                game.tick(&pad(0));
            }
            game
        };
        let mut game = start(Mode::Versus);
        assert!(game.finish > 0 && game.end == 0 && game.round.players[1].motion == Motion::Stagger);
        for _ in 0..60 {
            game.tick(&Input::default());
        }
        game.tick(&Input { pads: [SPECIAL, 0, 0, 0], ..Input::default() });
        assert_eq!(game.dark, 1);
        for _ in 1..DUSK {
            game.tick(&Input::default());
        }
        assert_eq!(both(&game.round, |p| p.motion), [Motion::Fatal, Motion::Doomed]);
        assert_eq!(game.round.gap(0), 1500);
        // However far the other flies, both stay inside.
        let [winner, loser] = both(&game.round, |p| p.pos);
        assert!(winner.length() < 4640. && (loser.x + 5000.).abs() < 4640., "{winner} {loser}");
        for _ in 0..100 {
            game.tick(&Input::default());
        }
        assert!(game.finished() && game.fatality());
        // No victory after it: the winner stays in the move's last pose.
        for _ in 0..100 {
            game.tick(&Input::default());
        }
        assert_eq!(both(&game.round, |p| p.motion), [Motion::Fatal, Motion::Doomed]);
        // Left alone, they fall by themselves.
        let mut game = start(Mode::Versus);
        for _ in 0..340 {
            game.tick(&Input::default());
        }
        assert!(game.finished() && !game.fatality());
        // Practice goes on.
        assert_eq!(start(Mode::Practice).finish, 0);
    }
}

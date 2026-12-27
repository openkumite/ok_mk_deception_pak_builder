//! Local combat simulation. Distances in millimetres, time in sixtieths of a second.
//! A strike's contact is decided for both players before either reaction is applied.
use crate::ring::{self, Camera};
use crate::sound::Cue;
use glam::Vec2;
use kumite_sdk::{self as sdk, Input, Key, button::*};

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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Special {
    Spear,
    Ice,
    Rush,
    Charge(u8),
    Roll,
    Fly,
    Bolt(u8),
}

impl Special {
    fn for_fighter(id: &str) -> Self {
        match id.trim_end_matches("_alt") {
            "scorpion" => Self::Spear,
            "subzero" => Self::Ice,
            "ashrah" => Self::Bolt(1),
            "baraka" => Self::Charge(2),
            "boraicho" => Self::Charge(7),
            "cassius" => Self::Bolt(4),
            "dairou" => Self::Bolt(4),
            "ermac" => Self::Bolt(1),
            "hotaru" => Self::Charge(1),
            "jade" => Self::Charge(2),
            "kabal" => Self::Bolt(2),
            "kenshi" => Self::Bolt(6),
            "kira" => Self::Bolt(4),
            "kobra" => Self::Bolt(1),
            "limei" => Self::Charge(5),
            "liukang" => Self::Bolt(1),
            "mileena" => Self::Roll,
            "nightwolf" => Self::Bolt(1),
            "noobsmoke" => Self::Bolt(8),
            "raiden" | "shujinko" => Self::Fly,
            "sindel" => Self::Bolt(1),
            "skab" => Self::Bolt(1),
            "tanya" => Self::Bolt(4),
            _ => Self::Rush,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Strike {
    pub contact: u32,
    pub duration: u32,
    pub reach: i32,
    damage: u8,
    advance: i32,
}

const JAB: usize = 0;
const HEAVY: usize = 1;
const KICK: usize = 2;
const LOW: usize = 3;
const UPPER: usize = 4;
const SWEEP: usize = 5;
const AIR: usize = 6;
const RUSH: usize = 7;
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
    Strike { contact: 6, duration: 20, reach: 1100, damage: 6, advance: 18 },
    Strike { contact: 11, duration: 32, reach: 1160, damage: 12, advance: 24 },
    Strike { contact: 12, duration: 34, reach: 1440, damage: 10, advance: 12 },
    Strike { contact: 6, duration: 22, reach: 1030, damage: 5, advance: 8 },
    Strike { contact: 12, duration: 43, reach: 1070, damage: 17, advance: 12 },
    Strike { contact: 13, duration: 40, reach: 1350, damage: 11, advance: 7 },
    Strike { contact: 7, duration: 24, reach: 1380, damage: 12, advance: 0 },
    Strike { contact: 17, duration: 46, reach: 1290, damage: 15, advance: 62 },
    Strike { contact: 17, duration: 44, reach: 0, damage: 7, advance: 0 },
    Strike { contact: 7, duration: 23, reach: 1090, damage: 7, advance: 22 },
    Strike { contact: 14, duration: 36, reach: 1400, damage: 12, advance: 13 },
    Strike { contact: 10, duration: 26, reach: 1260, damage: 7, advance: 6 },
    Strike { contact: 8, duration: 31, reach: 925, damage: 13, advance: 10 },
    Strike { contact: 15, duration: 38, reach: 1290, damage: 11, advance: 32 },
    Strike { contact: 17, duration: 42, reach: 1480, damage: 14, advance: 18 },
    Strike { contact: 6, duration: 20, reach: 1200, damage: 8, advance: 0 },
];

// All four face buttons attack. Target is the keyboard equivalent of R2.
const BLOCK: u16 = TARGET | SHOULDERS[3];
const SPECIAL: u16 = ATTACKS[0] | ATTACKS[1];
const THROW: u16 = ATTACKS[0] | ATTACKS[2];
const THROW_TIME: u32 = 76;

pub const LIMIT: u32 = 60 * 60;
// Leave 85 ticks for the spoken round number before the Fight cue.
pub const INTRO: u32 = 120;
const AIR_TIME: u32 = 40;
const FALL_TIME: u32 = 54;

#[derive(Clone, Copy)]
pub struct Player {
    pub pos: Vec2,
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
    pub air: u32,
    pub cooldown: u32,
    held: u16,
    tap: (u16, u8),
    jump_buffer: u8,
    down_input: u8,
    slam_damage: u8,
    follow_up: Option<usize>,
    strike: Strike,
    pub step_speed: f32,
    buffer: Option<(usize, u8)>,
    speed: i32,
    air_speed: i32,
    cancel: bool,
    stun: u32,
    last_hit: u32,
}

impl Player {
    fn new(x: f32, special: Special) -> Self {
        Self {
            pos: Vec2::new(x, 0.),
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
            air: 0,
            cooldown: 0,
            held: 0,
            tap: (0, 0),
            jump_buffer: 0,
            down_input: 0,
            slam_damage: 0,
            follow_up: None,
            strike: STRIKES[0],
            step_speed: 0.,
            buffer: None,
            speed: 0,
            air_speed: 0,
            cancel: false,
            stun: 0,
            last_hit: 0,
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
        3.45 * t * (1. - t)
    }

    pub fn camera_lift(&self) -> f32 {
        if self.motion == Motion::Thrown {
            let t = (self.frame as f32 / 53.).min(1.);
            5.4 * t * (1. - t)
        } else if self.motion == Motion::Launch {
            let t = (self.frame as f32 / 27.).min(1.);
            3.4 * t * (1. - t)
        } else if self.motion == Motion::Strike(RUSH) && self.special == Special::Charge(1) {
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
            Motion::Rise => 25,
            Motion::Jump => AIR_TIME,
            Motion::Breaker => 28,
            Motion::Win => 72,
            _ => return None,
        };
        Some((frame as f32 / frames as f32).min(1.))
    }

    fn down(&self) -> bool {
        matches!(
            self.motion,
            Motion::Fall | Motion::Launch | Motion::Rise | Motion::Breaker | Motion::Throw | Motion::Thrown
        )
    }
    fn hurt(&self) -> bool {
        matches!(self.motion, Motion::Hit | Motion::BodyHit | Motion::Stagger | Motion::Frozen)
    }

    fn free(&self) -> bool {
        matches!(self.motion, Motion::Idle | Motion::Forward | Motion::Back | Motion::Circle(_) | Motion::Crouch)
    }

    fn input(&mut self, pad: u16, facing: i32) {
        let pressed = pad & !self.held;
        self.held = pad;
        if matches!(self.motion, Motion::Throw | Motion::Thrown) {
            return;
        }
        let (forward, back) = if facing > 0 { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
        let tap = pressed & (RIGHT | LEFT);
        let diagonal = pad & UP != 0 && pad & (LEFT | RIGHT | BLOCK) != 0;
        if diagonal && pressed & (UP | LEFT | RIGHT | BLOCK) != 0 && self.air == 0 {
            self.jump_buffer = 6;
        }
        if pressed & DOWN != 0 {
            self.down_input = 14;
        }
        // Keep short direction sequences relative to the side of the screen.
        let mut command = false;
        if tap != 0 && self.free() && pad & (UP | DOWN | BLOCK) == 0 {
            if self.tap.0 == tap && self.tap.1 > 0 {
                self.set(Motion::Dash(if tap == forward { 1 } else { -1 }));
                self.tap = (0, 0);
                Cue::Swing(false).play();
            } else {
                self.tap = (tap, 13);
            }
        }
        if self.special == Special::Spear && self.motion == Motion::Dash(-1) && self.frame < 9 && pressed & 1 != 0 {
            command = true;
        }
        if self.special == Special::Ice && self.down_input > 0 && pad & forward != 0 && pressed & 4 != 0 {
            command = true;
        }
        let chord = |bits| pad & bits == bits && pressed & bits != 0;
        let action = if chord(SPECIAL) || command || pressed & SHOULDERS[1] != 0 {
            if self.cooldown > 0 || self.air > 0 {
                return;
            }
            if command && matches!(self.motion, Motion::Dash(_)) {
                self.set(Motion::Idle);
            }
            Some(if matches!(self.special, Special::Ice | Special::Spear | Special::Bolt(..)) { CAST } else { RUSH })
        } else if chord(THROW) || pressed & SHOULDERS[2] != 0 {
            Some(GRAB)
        } else {
            ATTACKS.iter().position(|&b| pressed & b != 0).map(|i| {
                if self.air > 0 || pad & UP != 0 {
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
                && matches!(self.motion, Motion::Strike(JAB | HEAVY | KICK))
                && self.frame < self.strike.contact.min(4)
            {
                self.set(Motion::Idle);
            }
            if self.buffer.is_some() && matches!(self.motion, Motion::Strike(_)) && !matches!(i, CAST | RUSH | GRAB) {
                self.follow_up = Some(i);
            } else {
                self.buffer = Some((i, 16));
                self.follow_up = None;
            }
        }
        if pressed & (TAG | SHOULDERS[0]) != 0 && pad & SHOULDERS[2] == 0 && self.free() {
            self.previous = (self.motion, self.frame, self.style);
            self.frame = 0;
            self.style = (self.style + 1) % self.style_count;
            Cue::Swing(false).play();
        }
    }

    fn slide(&mut self) {
        self.pos += self.axis * self.speed as f32;
        self.speed = self.speed * 82 / 100;
    }

    fn advance(&mut self, facing: i32, gap: i32, style: &Style) -> Option<usize> {
        self.frame += 1;
        self.cooldown = self.cooldown.saturating_sub(1);
        self.combo_time = self.combo_time.saturating_sub(1);
        self.last_hit += 1;
        self.tap.1 = self.tap.1.saturating_sub(1);
        self.jump_buffer = self.jump_buffer.saturating_sub(1);
        if self.last_hit > 22 {
            self.trail = self.trail.saturating_sub(1).max(self.hp);
        }
        self.slide();
        self.down_input = self.down_input.saturating_sub(1);
        let pad = self.held;
        let dir = i32::from(pad & RIGHT != 0) - i32::from(pad & LEFT != 0);
        self.buffer = self.buffer.and_then(|(i, n)| n.checked_sub(1).map(|t| (i, t)));
        if self.air > 0 {
            self.air -= 1;
            self.pos += self.axis * self.air_speed as f32;
            if self.air == 0 {
                self.set(Motion::Idle);
                self.buffer = None;
            }
        }
        match self.motion {
            Motion::Dash(dir) if self.frame < 14 => {
                self.pos += self.axis * (facing * dir * (122 - self.frame as i32 * 6)) as f32;
                if self.frame < 7 || self.buffer.is_none() {
                    return None;
                }
            }
            Motion::Thrown => {
                if (16..48).contains(&self.frame) {
                    self.pos -= self.axis * facing as f32 * 88.;
                }
                if self.frame >= THROW_TIME {
                    self.set(Motion::Rise);
                }
                return None;
            }
            Motion::Throw if self.frame < THROW_TIME => return None,
            Motion::Fall | Motion::Launch => {
                if self.frame >= FALL_TIME {
                    self.set(Motion::Rise);
                }
                return None;
            }
            Motion::Rise if self.frame < 25 => return None,
            Motion::Breaker if self.frame < 28 => return None,
            Motion::Strike(i) => {
                let strike = self.strike;
                if self.frame <= strike.contact && gap > 875 {
                    self.pos += self.axis * (facing * strike.advance.min(gap - 875)) as f32;
                }
                if self.frame == strike.contact {
                    return Some(i);
                }
                let chain = self.cancel
                    && self.frame >= strike.contact + 3
                    && self.combo < 4
                    && matches!(i, JAB | CROSS | LOW | HEAVY | KICK | LUNGE)
                    && self.buffer.is_some();
                if self.frame < strike.duration && !chain {
                    return None;
                }
                self.set(if self.air > 0 { Motion::Jump } else { Motion::Idle });
            }
            _ if self.hurt() && self.frame < self.stun => return None,
            _ => {}
        }

        if self.air == 0 && self.jump_buffer > 0 && self.buffer.is_none_or(|(i, _)| matches!(i, AIR | AIR_PUNCH)) {
            self.jump_buffer = 0;
            self.air = AIR_TIME;
            self.air_speed = dir * 53;
            self.set(Motion::Jump);
        }
        if self.air == 0 && pad & BLOCK != 0 {
            self.buffer = None;
            self.follow_up = None;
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
            if matches!(i, RUSH | CAST) {
                self.cooldown = 105;
            }
            self.set(Motion::Strike(i));
            self.strike = style[i];
            self.buffer = self.follow_up.take().map(|n| (n, 21));
            if i != CAST {
                if self.style == 2 {
                    Cue::Weapon
                } else {
                    Cue::Swing(matches!(i, KICK | LOW_KICK | HEAVY | SWEEP | ROUNDHOUSE))
                }
                .play();
            }
        } else if self.air == 0 {
            self.follow_up = None;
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

#[derive(Clone, Copy)]
pub struct Impact {
    pub pos: Vec2,
    pub y: f32,
    pub age: u32,
    pub blocked: bool,
    pub kind: Option<Special>,
}

pub struct Round {
    pub players: [Player; 2],
    pub ticks: u32,
    pub impacts: [Option<Impact>; 2],
    pub shots: [Option<Shot>; 2],
    pub stop: u32,
    pub broken: u32,
    pub camera: Camera,
    pub styles: [[Style; 3]; 2],
    pattern: u32,
}

fn direction(i: usize) -> i32 {
    if i == 0 { 1 } else { -1 }
}

impl Round {
    fn new(ids: [Special; 2]) -> Self {
        Self {
            players: [Player::new(-ring::OPENING * 0.5, ids[0]), Player::new(ring::OPENING * 0.5, ids[1])],
            ticks: 0,
            impacts: [None; 2],
            shots: [None; 2],
            stop: 0,
            broken: 0,
            camera: Camera::default(),
            styles: [[STRIKES; 3]; 2],
            pattern: 0,
        }
    }

    // Attract match. The left fighter sends the same directional and button
    // inputs as a human. Either player can hand the controls back at any time.
    fn demo_input(&self) -> u16 {
        let [a, b] = self.players;
        let n = self.ticks;
        if n < 29 || n % 432 > 395 {
            return UP;
        }
        if (225..255).contains(&(n % 432)) {
            return DOWN;
        }
        let gap = self.gap();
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
        if a.free() && a.style != desired && n.is_multiple_of(9) {
            return TAG;
        }
        if a.air > 0 {
            return if a.air <= 24 { 4 } else { 0 };
        }
        if n % 330 > 271 {
            return LEFT;
        }
        if a.style == 2 && (1270..=1830).contains(&gap) {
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

    fn computer(&self, skill: usize) -> u16 {
        let [a, b] = self.players;
        let gap = self.gap();
        let phase = self.ticks;
        let turn = phase / (49 - skill as u32 * 4);
        if phase < 18 && skill < 2 {
            return 0;
        }
        let choice = (turn * 17 + turn / 3 * 5 + self.players[0].hp as u32 / 20 + self.pattern) % 13;
        if b.hurt() && a.combo >= 2 && turn.is_multiple_of(4) {
            return LEFT | TARGET;
        }
        if b.free() && phase > 175 && phase.is_multiple_of(10) {
            let desired = [0, 1, 2][((phase + 95) / 317 % 3) as usize] % b.style_count;
            if b.style != desired {
                return TAG;
            }
        }
        if a.down() {
            return if gap > 2020 { LEFT } else { 0 };
        }
        if b.down() || b.hurt() {
            return 0;
        }
        if matches!(b.motion, Motion::Strike(_)) {
            return if b.cancel && b.frame == b.strike.contact + 1 && choice.is_multiple_of(3) { 2 } else { 0 };
        }
        if self.shots[0].is_some() && choice < 5 {
            return if gap > 2200 && choice == 2 { UP } else { TARGET };
        }
        if b.air > 0 {
            return if b.air < 25 { 4 } else { 0 };
        }
        if (60..88).contains(&(phase % 342)) && gap > 960 && self.shots[0].is_none() {
            return DOWN;
        }
        if gap > 1550 {
            if b.cooldown == 0 && phase > 95 && (choice > 7 || gap > 2600) {
                return SPECIAL;
            }
            return if choice == 3 && phase > 120 { LEFT | UP } else { LEFT };
        }
        if choice == 10 && phase % 175 < 25 && gap > 900 {
            return UP;
        }
        if phase % 203 > 160 && gap < 1930 && b.hp > 22 {
            return RIGHT;
        }
        if (phase % 136 < 22 || matches!(a.motion, Motion::Strike(_)) && choice <= 2) && phase > 50 {
            return if choice == 2 { DOWN | TARGET } else { TARGET };
        }
        if phase.is_multiple_of(49 - skill as u32 * 4) {
            if gap > 1160 {
                return 4;
            }
            return [1, 2, 4, DOWN | 8, THROW, 2, DOWN | 2, 1, 8, 2, DOWN | 1, 4, 1][choice as usize];
        }
        let range = if b.style == 2 {
            1380
        } else if choice == 4 {
            880
        } else {
            990
        };
        if gap > range { LEFT } else { 0 }
    }

    fn contact(&mut self, i: usize, attack: usize, target: Player, gap: i32) {
        let source = self.players[i];
        let s = if attack == CAST { STRIKES[CAST] } else { source.strike };
        let low = matches!(attack, LOW | SWEEP | LOW_KICK);
        let duck = matches!(target.motion, Motion::Crouch | Motion::LowGuard | Motion::Strike(LOW | SWEEP | LOW_KICK));
        let projectile = attack == CAST;
        let delta = target.pos - source.pos;
        let lateral = delta.perp_dot(source.axis).abs();
        let width = match attack {
            HEAVY | LUNGE | CROSS if source.style == 2 => 660.,
            SWEEP | SPIN | ROUNDHOUSE => 790.,
            KICK | AIR | HEAVY => 425.,
            GRAB => 245.,
            _ => 302.,
        };
        if (!projectile && (gap > s.reach || lateral > width || delta.dot(source.axis) * direction(i) as f32 <= 0.))
            || target.down()
            || (duck && matches!(attack, JAB | CROSS | CAST | GRAB))
            || (target.height() > 0.34 && (low || projectile || matches!(attack, JAB | GRAB)))
        {
            return;
        }
        let blocked = match target.motion {
            Motion::Guard => !low && attack != GRAB,
            Motion::LowGuard => !matches!(attack, AIR | AIR_PUNCH | LUNGE),
            _ => false,
        };
        let dir = direction(i);
        let j = 1 - i;
        let kind = self.players[i].special;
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
            self.players[j].speed = dir * 29;
            Cue::Block(attack).play();
            return;
        }
        let attacker = &mut self.players[i];
        attacker.cancel = true;
        if !target.hurt() {
            attacker.combo = 0;
            attacker.damage = 0;
        }
        // The second stance trades some kick power for stronger punches.
        let base = match (attack, attacker.style, kind) {
            (CAST, _, Special::Bolt(..)) => 12,
            (JAB | CROSS | HEAVY | LUNGE | SPIN, 2, _) => s.damage + 3,
            (JAB | CROSS | HEAVY, 1, _) => s.damage + 2,
            (KICK | SWEEP, 1, _) => s.damage - 2,
            _ => s.damage,
        };
        let exposed = u8::from(target.style == 2 && attack != GRAB);
        let damage = (base + exposed).saturating_sub(attacker.combo.saturating_mul(2)).max(3);
        attacker.damage = attacker.damage.saturating_add(damage);
        attacker.combo = attacker.combo.saturating_add(1);
        attacker.combo_time = 84;
        let finisher = attacker.combo >= 4 || attacker.combo >= 3 && matches!(attack, KICK | HEAVY | ROUNDHOUSE | SPIN);
        if attack == GRAB {
            attacker.set(Motion::Throw);
            attacker.speed = 0;
            attacker.buffer = None;
            attacker.follow_up = None;
        }
        let other = &mut self.players[j];
        if attack == GRAB {
            other.slam_damage = damage;
        } else {
            other.hp = other.hp.saturating_sub(damage);
        }
        other.last_hit = 0;
        other.air = 0;
        other.buffer = None;
        other.follow_up = None;
        other.jump_buffer = 0;
        if attack == GRAB {
            other.set(Motion::Thrown);
            other.speed = 0;
            Cue::Impact(attack).play();
            return;
        }
        let (reaction, push, stun) = if other.hp == 0
            || finisher
            || matches!(attack, UPPER | SWEEP | RUSH | SPIN)
            || target.air > 0
        {
            (if attack == UPPER { Motion::Launch } else { Motion::Fall }, if attack == UPPER { 322 } else { 222 }, 0)
        } else if projectile {
            if matches!(kind, Special::Bolt(..)) {
                (Motion::BodyHit, 69, 26)
            } else if kind == Special::Ice {
                (Motion::Frozen, 0, 80)
            } else {
                (Motion::Stagger, -((gap - 890).max(0) * 18 / 100), 61)
            }
        } else if matches!(attack, LOW | LOW_KICK | KICK | HEAVY | LUNGE | ROUNDHOUSE) {
            (Motion::BodyHit, if attack == HEAVY { 38 } else { 20 }, 20)
        } else {
            (Motion::Hit, 14, 16)
        };
        other.set(reaction);
        other.frame = 0;
        other.speed = dir * push;
        other.stun = stun;
        sdk::rumble(j as u8, 0.48, 0.12);
        match (attack, kind) {
            (CAST, Special::Ice) => Cue::Freeze,
            (CAST, Special::Spear) => Cue::SpearHit,
            _ if other.down() => Cue::Slam,
            _ => Cue::Impact(attack),
        }
        .play();
    }

    pub fn gap(&self) -> i32 {
        self.players[0].pos.distance(self.players[1].pos).round() as i32
    }

    fn separate(&mut self) {
        let [a, b] = ring::constrain(self.players.map(|p| p.pos), self.players[0].axis);
        let axis = (b - a).normalize();
        for (p, pos) in self.players.iter_mut().zip([a, b]) {
            p.pos = pos;
            // Stay committed through contact. An opponent can move off
            // the attack line during startup, and a rush cannot home in.
            if let Motion::Strike(_) = p.motion {
                if p.frame > p.strike.contact {
                    p.axis = p.axis.lerp(axis, 0.32).normalize_or(axis);
                }
            } else {
                p.axis = axis;
            }
        }
        let lift = self.players[0].camera_lift().max(self.players[1].camera_lift());
        self.camera.follow([a, b], lift);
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

    fn step(&mut self, pads: [u16; 2]) {
        self.effects();
        for (i, (p, pad)) in self.players.iter_mut().zip(pads).enumerate() {
            p.input(pad, direction(i));
        }
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        self.ticks += 1;
        for (i, pad) in pads.into_iter().enumerate() {
            let toward = if i == 0 { RIGHT } else { LEFT };
            let p = &mut self.players[i];
            if p.hurt() && p.breakers > 0 && pad & toward != 0 && pad & BLOCK != 0 && self.players[1 - i].combo >= 2 {
                let p = &mut self.players[i];
                p.set(Motion::Breaker);
                p.breakers -= 1;
                p.speed = 0;
                p.buffer = None;
                let victim = &mut self.players[1 - i];
                victim.set(Motion::Fall);
                victim.air = 0;
                victim.speed = direction(i) * 205;
                victim.combo_time = 0;
                self.broken = 46;
                self.stop = 6;
                Cue::Slam.play();
                return;
            }
        }
        let gap = self.gap();
        let [a, b] = &mut self.players;
        let mut attacks = [a.advance(1, gap, &self.styles[0][a.style]), b.advance(-1, gap, &self.styles[1][b.style])];
        if let Some(victim) = self.players.iter_mut().find(|p| p.motion == Motion::Thrown && p.frame == 49) {
            victim.hp = victim.hp.saturating_sub(victim.slam_damage);
            victim.slam_damage = 0;
            victim.last_hit = 0;
            self.stop = 5;
            Cue::Slam.play();
        }
        self.separate();
        let before = self.players;
        for (i, attack) in attacks.iter_mut().enumerate() {
            if *attack == Some(CAST) {
                let kind = before[i].special;
                let dir = before[i].axis * direction(i) as f32;
                self.shots[i] = Some(Shot {
                    pos: before[i].pos + dir * 440.,
                    velocity: dir * if kind == Special::Spear { 158. } else { 106. },
                    kind,
                });
                *attack = None;
                match kind {
                    Special::Ice => Cue::Ice,
                    Special::Spear => Cue::Spear,
                    _ => Cue::Bolt,
                }
                .play();
            }
            if let Some(shot) = &mut self.shots[i] {
                let delta = before[1 - i].pos - shot.pos;
                let u = (delta.dot(shot.velocity) / shot.velocity.length_squared()).clamp(0., 1.);
                let hit = (delta - shot.velocity * u).length() <= 235.;
                shot.pos += shot.velocity;
                if hit {
                    *attack = Some(CAST);
                    self.shots[i] = None;
                } else if shot.pos.length() > 5400. || delta.dot(shot.velocity) < 0. {
                    self.shots[i] = None;
                }
            }
        }
        // Simultaneous grabs tech. A clean strike beats a grab.
        if attacks.iter().all(Option::is_some) {
            for attack in &mut attacks {
                if *attack == Some(GRAB) {
                    *attack = None;
                }
            }
        }
        let gap = self.gap();
        for (i, attack) in attacks.into_iter().enumerate() {
            if let Some(n) = attack {
                self.contact(i, n, before[1 - i], gap);
            }
        }
    }

    pub fn winner(&self) -> Option<usize> {
        let [a, b] = self.players;
        (a.hp != b.hp).then_some(usize::from(a.hp < b.hp))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arcade,
    Versus,
    Solo,
    Practice,
}

pub struct Spar {
    pub opponent: usize,
    pub arena: usize,
    pub mode: Mode,
    pub paused: bool,
    pub demo: bool,
    pub round: Round,
    pub wins: [u8; 2],
    pub number: u8,
    pub intro: u32,
    pub end: u32,
    pub skill: usize,
    pub history: [(u16, u32); 7],
}

impl Spar {
    pub fn new(opponent: usize, arena: usize, mode: Mode, ids: [&str; 2], skill: usize) -> Self {
        Self {
            opponent,
            arena,
            mode,
            paused: false,
            demo: false,
            round: Round::new(ids.map(Special::for_fighter)),
            wins: [0; 2],
            number: 1,
            intro: if mode == Mode::Practice { 0 } else { INTRO },
            end: 0,
            skill: skill.min(4),
            history: [(0, 0); 7],
        }
    }

    pub fn finished(&self) -> bool {
        self.wins.contains(&2)
    }

    fn reset(&mut self, rematch: bool) {
        let old = self.round.players;
        let styles = self.round.styles;
        self.round = Round::new(old.map(|p| p.special));
        self.round.styles = styles;
        for (new, previous) in self.round.players.iter_mut().zip(old) {
            new.style_count = previous.style_count;
        }
        self.round.pattern = if rematch { 0 } else { self.number as u32 * 7 };
        if rematch {
            self.number = 1;
            self.wins = [0; 2];
        } else {
            self.number += 1;
            for (p, q) in self.round.players.iter_mut().zip(old) {
                p.breakers = q.breakers;
                p.style = q.style;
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
            self.end += 1;
            self.round.effects();
            let winner = self.round.winner();
            for (i, p) in self.round.players.iter_mut().enumerate() {
                p.frame += 1;
                p.air = p.air.saturating_sub(1);
                p.combo_time = p.combo_time.saturating_sub(1);
                p.trail = p.trail.saturating_sub(1).max(p.hp);
                p.slide();
                if self.end == 34 {
                    p.air = 0;
                    if winner == Some(i) {
                        p.set(Motion::Win);
                    } else if p.hp > 0 {
                        p.set(Motion::Idle);
                    }
                }
                if p.motion == Motion::Win && p.frame >= 72 {
                    p.set(Motion::Victory);
                }
            }
            self.round.separate();
            if self.finished() {
                if self.demo && self.end > 180 {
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
            Cue::Move.play();
        }
        self.paused |= input.blurred;
        if self.paused {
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
        let p2 = match self.mode {
            Mode::Versus => input.pads[1],
            Mode::Practice => 0,
            _ => self.round.computer(self.skill),
        };
        let p1 = if self.demo { self.round.demo_input() } else { input.pads[0] };
        if self.mode == Mode::Practice && p1 & !self.round.players[0].held != 0 {
            self.history.rotate_right(1);
            self.history[0] = (p1, self.round.ticks);
        }
        self.round.step([p1, p2]);
        if self.mode == Mode::Practice {
            for p in &mut self.round.players {
                if p.last_hit > 100 || p.hp == 0 && p.last_hit > 45 {
                    p.hp = 100;
                    p.trail = 100;
                    p.breakers = 3;
                }
            }
        } else if self.round.ticks >= LIMIT || self.round.players.iter().any(|p| p.hp == 0) {
            self.end = 1;
            if let Some(i) = self.round.winner() {
                self.wins[i] += 1;
            }
            self.round.shots = [None; 2];
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn duel(gap: i32) -> Round {
        let mut r = Round::new([Special::Spear, Special::Ice]);
        r.players[0].pos.x = -(gap as f32) * 0.5;
        r.players[1].pos.x = gap as f32 * 0.5;
        r
    }

    fn wait(r: &mut Round, ticks: usize, pads: [u16; 2]) {
        for _ in 0..ticks {
            r.step(pads);
        }
    }

    fn start() -> Input {
        Input { keys: vec![(0, Key::Start)], ..Default::default() }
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
            wait(&mut r, 90, [0, 0]);
            assert_eq!(r.players[1].motion, Motion::Idle);
        }
    }

    #[test]
    fn both_players_can_land_the_last_hit() {
        let mut r = duel(920);
        for p in &mut r.players {
            p.hp = 1;
        }
        wait(&mut r, 8, [1, 1]);
        assert_eq!(r.players.map(|p| p.hp), [0, 0]);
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
                r.step([pad, if defend && t >= 23 { LEFT | TARGET } else { 0 }]);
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
        assert!(r.gap() < 1070);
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
        let mut game = Spar::new(1, 0, Mode::Solo, ["scorpion", "subzero"], 0);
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
    fn practice_restores_health_and_keeps_running() {
        let mut game = Spar::new(1, 0, Mode::Practice, ["subzero", "kabal"], 0);
        game.round.players[1].hp = 10;
        for _ in 0..LIMIT + 128 {
            game.tick(&Input::default());
        }
        assert_eq!(game.round.players[1].hp, 100);
        assert_eq!(game.end, 0);
    }

    #[test]
    fn demo_and_takeover_use_normal_match_controls() {
        let mut game = Spar::new(1, 0, Mode::Solo, ["scorpion", "subzero"], 2);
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
        r.step([RIGHT, LEFT]);
        r.step([0, 0]);
        r.step([RIGHT, LEFT]);
        assert_eq!(r.players.map(|p| p.motion), [Motion::Dash(1); 2]);
        wait(&mut r, 20, [0, 0]);
        assert!(r.gap() < 1500);
        wait(&mut r, 46, [UP | RIGHT, UP | LEFT]);
        assert_eq!(r.players.map(|p| p.air), [0, 0]);
    }

    #[test]
    fn sidesteps_orbit_a_stationary_target_and_the_camera_tracks_across_pi() {
        let mut r = duel(1920);
        let target = r.players[1].pos;
        let mut last = Vec2::X;
        for _ in 0..354 {
            r.step([UP, 0]);
            assert_eq!(r.gap(), 1920);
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
        let [a, b] = r.players;
        assert!((a.pos.x - b.pos.x).abs() < 55.);
        wait(&mut r, 20, [RIGHT, 0]);
        assert!(r.gap() < 1000);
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
            assert_eq!(r.players.map(|p| p.hp), [100, 100]);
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
        assert_eq!(r.players.map(|p| p.motion), [Motion::Throw, Motion::Thrown]);
        assert_eq!(r.players[1].hp, 9);
        wait(&mut r, 49, [0, 0]);
        assert_eq!(r.players[1].hp, 0);
        assert!(r.gap() > 3200);
        let mut r = duel(900);
        wait(&mut r, 40, [THROW, THROW]);
        assert_eq!(r.players.map(|p| p.hp), [100, 100]);
    }

    #[test]
    fn face_buttons_and_ps2_shoulders_are_independent() {
        for (button, attack) in ATTACKS.into_iter().zip([JAB, HEAVY, KICK, ROUNDHOUSE]) {
            let mut r = duel(950);
            r.step([button, SHOULDERS[3]]);
            assert_eq!(r.players.map(|p| p.motion), [Motion::Strike(attack), Motion::Guard]);
        }
        let mut r = duel(920);
        r.step([TAG | SHOULDERS[2], SHOULDERS[0]]);
        assert_eq!(r.players.map(|p| p.style), [0, 1]);
        assert_eq!(r.players[0].motion, Motion::Strike(GRAB));
        let mut r = duel(3100);
        r.step([ATTACKS[0], 0]);
        r.step([SPECIAL, 0]);
        assert_eq!(r.players[0].motion, Motion::Strike(CAST));
    }

    #[test]
    fn special_commands_can_be_entered_from_either_side() {
        let mut r = duel(3200);
        r.step([LEFT, DOWN]);
        r.step([0, 0]);
        r.step([LEFT, LEFT | 4]);
        r.step([1, 0]);
        assert_eq!(r.players.map(|p| p.motion), [Motion::Strike(CAST); 2]);
    }

    #[test]
    fn ring_bounds_and_camera_survive_prolonged_wall_pressure() {
        let mut r = duel(2810);
        for pad in [[LEFT, RIGHT], [UP, DOWN], [RIGHT, RIGHT], [RIGHT, LEFT], [DOWN, DOWN], [LEFT, LEFT]] {
            for _ in 0..600 {
                r.step(pad);
                let (center, distance, angle, pitch) = r.camera.frame(4. / 3., r.gap() as f32);
                assert!(center.is_finite() && distance.is_finite() && angle.is_finite() && pitch.is_finite());
                assert!(r.players.iter().all(|p| p.pos.length() <= 4640.1));
                assert!((850..=5700).contains(&r.gap()));
                assert!(r.players[0].axis.dot(r.players[1].axis) > 0.999);
            }
        }
    }

    #[test]
    fn arcade_win_advances_only_after_the_second_round() {
        let mut game = Spar::new(1, 0, Mode::Arcade, ["scorpion", "subzero"], 0);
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
}

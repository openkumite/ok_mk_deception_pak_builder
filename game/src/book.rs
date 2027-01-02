//! What a fighter can do, read from the disc by the builder (`fights.json`): strikes, button strings and specials.
use crate::arms::ARMED;
use crate::fx::Cue;
use crate::spar::{self, Fall, Height, Motion, Player, STRIKES, Special, Strike, Style};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::button::*;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
struct Blow {
    /// Its buttons: `2,2,b+1`.
    keys: String,
    /// The number of its clip in the style.
    clip: usize,
    /// The frames of the clip in which it hits.
    first: f32,
    last: f32,
    speed: f32,
    damage: u8,
    height: u8,
    fall: u8,
    /// How the clip goes on after it: how fast, and until which frame. A negative one is from its end.
    after: Vec<[f32; 2]>,
}

/// What the disc says of a special move.
#[derive(Clone, Deserialize)]
pub struct Fact {
    /// The numbers of its clips, one after another.
    pub clips: Vec<u8>,
    first: f32,
    pub rate: f32,
    pub damage: u8,
    height: Option<u8>,
    /// How long until the next one, in ticks.
    rest: u32,
    pub heal: u8,
    /// Of its projectile, in metres a tick.
    speed: f32,
}

/// The disc's kinds of blows.
fn height(n: u8) -> Height {
    match n {
        1 => Height::Low,
        4 | 7 => Height::Mid,
        9 => Height::Any,
        _ => Height::High,
    }
}

impl Fact {
    /// Holds whoever it hits, and does not hurt.
    pub fn stuns(&self) -> bool {
        self.damage == 0 && self.height == Some(9)
    }
}

#[derive(Clone, Deserialize)]
pub struct Fight {
    styles: Vec<Vec<Blow>>,
    list: Vec<(usize, String, String)>,
    skills: Vec<Fact>,
    #[serde(default)]
    finish: Vec<Cue>,
    #[serde(default)]
    victory: Option<Victory>,
}

/// How they win a match.
#[derive(Clone, Deserialize)]
pub struct Victory {
    pub rate: f32,
    /// The numbers of the clips between the first and the loop.
    pub clips: Vec<u32>,
    /// How many frames the loop comes in over, before the end of the last.
    pub cut: f32,
    /// How many ticks the loop is seen.
    pub wait: f32,
    pub shots: Vec<Shot>,
    /// Their energy, their spear, their kick at the camera, and the sounds.
    #[serde(default)]
    pub cues: Vec<Cue>,
}

impl Victory {
    /// The lightning that takes them away for a moment.
    pub fn hidden(&self, tick: u32) -> bool {
        let last = self.cues.iter().rfind(|c| c.at <= tick as f32 && matches!(c.what.as_str(), "hide" | "show"));
        last.is_some_and(|c| c.what == "hide")
    }

    /// How far a spear is on its way to the camera, which it hits when that is first moved.
    pub fn spear(&self, tick: u32) -> Option<f32> {
        let at = |what: &str| self.cues.iter().find(|c| c.what == what).map(|c| c.at);
        let (from, until, tick) = (at("spear")?, at("unspear")?, tick as f32);
        let hits = self.shots.iter().map(|s| s.at).find(|t| *t > from)?;
        (from..until).contains(&tick).then(|| ((tick - from) / (hits - from)).min(1.))
    }

    /// The eye and what it looks at, each shot from where the last has brought the camera. `place` is where they
    /// stood, `hips` where the clip has taken them.
    pub fn camera(&self, tick: u32, place: Mat4, hips: Vec3, (mut eye, mut center): (Vec3, Vec3)) -> (Vec3, Vec3) {
        for shot in &self.shots {
            let Some((at, point, share)) = shot.view(tick as f32) else { continue };
            let along = if shot.walks { (hips - place.w_axis.truncate()).with_y(0.) } else { Vec3::ZERO };
            eye = eye.lerp(place.transform_point3(at) + along, share);
            center = center.lerp(place.transform_point3(point) + along, share);
        }
        let ahead = (center - eye).normalize_or(Vec3::NEG_Z);
        let jolt = self.jolt(tick);
        eye += ahead * jolt.x + ahead.cross(Vec3::Y) * jolt.y * 0.3;
        center += ahead.cross(Vec3::Y) * jolt.y;
        (eye, center)
    }

    /// How a kick or a blow moves the camera: along its look, and to the right.
    // shortcut: the disc says when the camera is kicked. How far it flies and how long it stays are measured from a
    // recording of the game; change here if the numbers are ever known
    pub fn jolt(&self, tick: u32) -> Vec2 {
        self.cues.iter().fold(Vec2::ZERO, |sum, c| {
            let age = tick as f32 - c.at;
            if age < 0. {
                return sum;
            }
            sum + match c.what.as_str() {
                "shake" if age < c.joint as f32 => {
                    Vec2::Y * c.name.parse::<f32>().unwrap_or(0.) * if tick.is_multiple_of(2) { 1. } else { -1. }
                }
                "kick" => {
                    // Off it flies, lies there, and comes back to them.
                    let (gone, back) = ((age / 14.).min(1.), ((age - 62.) / 30.).clamp(0., 1.));
                    Vec2::X * -4. * gone * (2. - gone) * (1. - back) * (1. - back)
                }
                _ => Vec2::ZERO,
            }
        })
    }
}

impl Default for Victory {
    fn default() -> Self {
        let shot = Shot { at: 10., out: 0., angle: 1.57, away: 4.3, height: 1., looks: 1.2, ticks: 25., walks: true };
        Self { rate: 1., clips: vec![], cut: 10., wait: 20., shots: vec![shot], cues: vec![] }
    }
}

/// Where the camera goes: straight out from a point on the side the winner turns to, or, if it walks, from the winner.
#[derive(Clone, Copy, Deserialize)]
pub struct Shot {
    pub at: f32,
    /// How far from the winner that point is.
    pub out: f32,
    /// Which way it is, or else the camera, from where they faced to that side.
    pub angle: f32,
    pub away: f32,
    pub height: f32,
    /// The height it looks at.
    pub looks: f32,
    /// How long it takes to get there.
    pub ticks: f32,
    /// Goes along with them, or else stays about where they stood.
    pub walks: bool,
}

impl Shot {
    /// The eye's place in the winner's own space, what it looks at, and how much of the way there it is.
    pub fn view(&self, tick: f32) -> Option<(Vec3, Vec3, f32)> {
        let share = ((tick - self.at) / self.ticks.max(1.)).min(1.);
        let (sin, cos) = self.angle.sin_cos();
        let way = Vec3::new(-sin, 0., cos);
        let point = way * self.out;
        let eye = point + if self.walks { way } else { Vec3::NEG_X } * self.away;
        (share >= 0.).then_some((eye.with_y(self.height), point.with_y(self.looks), share * share * (3. - 2. * share)))
    }
}

/// A button with a direction: `button + 4 * direction`, of none, up, down, forward and back.
pub type Push = usize;
/// The change of style inside a string.
pub const SWITCH: Push = 20;

fn push(key: &str) -> Option<Push> {
    if key == "S" {
        return Some(SWITCH);
    }
    let (dir, button) = key.split_once('+').unwrap_or(("", key));
    let dir = ["", "u", "d", "f", "b"].iter().position(|d| *d == dir)?;
    let button = button.parse::<usize>().ok().filter(|b| (1..=4).contains(b))?;
    Some(button - 1 + dir * 4)
}

/// The pad for it, of a player who faces right.
pub fn pad(push: Push) -> u16 {
    if push == SWITCH { TAG } else { ATTACKS[push % 4] | [0, UP, DOWN, RIGHT, LEFT][push / 4] }
}

/// A place in the fighter's strings: a strike, and what may follow it.
#[derive(Clone)]
pub struct Step {
    pub push: Push,
    pub style: usize,
    pub clip: usize,
    pub strike: Strike,
    /// Which frame of the clip is shown at which tick.
    pub path: Vec<(f32, f32)>,
    after: Vec<[f32; 2]>,
    pub next: Vec<usize>,
}

#[derive(Clone)]
pub struct Skill {
    pub keys: Vec<Push>,
    pub kind: Special,
}

#[derive(Clone)]
pub struct Book {
    /// The strikes of a fighter without a book, and everybody's in the air.
    pub base: [Style; 4],
    pub steps: Vec<Step>,
    pub roots: [Vec<usize>; 4],
    /// Where the hand of each clip that takes a weapon off the ground is when it does, ahead and to their left: from
    /// where they stood, and from their hips.
    pub picks: Vec<[Vec2; 2]>,
    pub skills: Vec<Skill>,
    pub facts: Vec<Fact>,
    /// The move list: its style (3 the specials), a name, the buttons.
    pub list: Vec<(usize, String, String)>,
    /// What happens in their finishing move.
    pub finish: Vec<Cue>,
    /// How long they take to their victory pose, in ticks.
    pub win: u32,
    pub victory: Victory,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            base: [STRIKES; 4],
            steps: vec![],
            roots: Default::default(),
            picks: vec![],
            skills: vec![],
            facts: vec![],
            list: vec![],
            finish: vec![],
            win: 72,
            victory: Victory::default(),
        }
    }
}

impl Book {
    /// How many ticks ago their victory began, if they are in it.
    pub fn since(&self, p: &Player) -> Option<u32> {
        match p.motion {
            Motion::Win => Some(p.frame),
            Motion::Victory => Some(self.win + p.frame),
            _ => None,
        }
    }

    pub fn new(fight: &Fight) -> Self {
        let mut book = Self::default();
        for (style, blows) in fight.styles.iter().enumerate().take(3) {
            for b in blows.iter().filter(|b| !b.keys.starts_with('S')) {
                book.add(&fight.styles, style, &b.keys);
            }
        }
        for (style, name, keys) in &fight.list {
            if *style < 3 {
                book.add(&fight.styles, *style, keys);
            } else if let Some(kind) = Special::named(name)
                // Without a direction before it, it belongs to another special.
                && keys.contains(',')
                && let Some(keys) = keys.split(',').map(|k| push(k).or_else(|| direction(k))).collect()
            {
                book.skills.push(Skill { keys, kind });
            }
        }
        book.link(0);
        book.list.clone_from(&fight.list);
        book.facts.clone_from(&fight.skills);
        book.finish.clone_from(&fight.finish);
        book.victory = fight.victory.clone().unwrap_or_default();
        book
    }

    /// The strikes of a weapon from the ground, which nobody has a move list for.
    pub fn arm(&mut self, fight: &Fight) {
        let Some(blows) = fight.styles.first() else { return };
        let (first, mut styles) = (self.steps.len(), vec![vec![]; ARMED]);
        styles.push(blows.clone());
        for b in blows {
            self.add(&styles, ARMED, &b.keys);
        }
        self.link(first);
    }

    /// What the place in a string makes of the strikes from this one on.
    fn link(&mut self, first: usize) {
        for i in first..self.steps.len() {
            // The last strike of a whole string knocks down.
            let deep = self.depth(i);
            let s = &mut self.steps[i];
            if s.next.is_empty() && deep >= 3 && s.strike.fall == Fall::No {
                s.strike.fall = Fall::Down;
            }
            // One inside a string throws up, for the next to hit.
            if !s.next.is_empty() && s.strike.fall == Fall::Down {
                s.strike.fall = Fall::Up;
            }
        }
    }

    fn depth(&self, i: usize) -> usize {
        self.steps.iter().position(|s| s.next.contains(&i)).map_or(1, |p| 1 + self.depth(p))
    }

    fn add(&mut self, styles: &[Vec<Blow>], from: usize, keys: &str) {
        // Two leftovers of the game before list moves of a style they lack.
        if from >= styles.len() {
            return;
        }
        let (mut style, mut done, mut at) = (from, vec![], None);
        for key in keys.split(',') {
            let Some(push) = push(key) else { return };
            if push == SWITCH {
                style = (style + 1) % styles.len();
                done.clear();
            }
            done.push(key);
            // The disc names a strike by the whole string, or by the end of it that other strings share.
            let shared = |b: &Blow| b.keys.split(',').rev().zip(done.iter().rev()).take_while(|(a, b)| a == *b).count();
            let first = |b: &&Blow| push == SWITCH && b.keys == "1";
            let blow = styles[style].iter().rev().max_by_key(|b| (shared(b), usize::MAX - b.keys.len()));
            let Some(blow) = blow.filter(|b| shared(b) > 0).or_else(|| styles[style].iter().find(first)) else {
                return;
            };
            let siblings = at.map_or(&self.roots[from], |i: usize| &self.steps[i].next);
            let old = siblings.iter().copied().find(|i| self.steps[*i].push == push);
            at = Some(old.unwrap_or_else(|| {
                let new = self.steps.len();
                let strike = strike(blow, push);
                let path = vec![(0., 0.), (strike.contact as f32, blow.first)];
                let after = blow.after.iter().map(|[r, to]| [if *r > 0. { *r } else { blow.speed }, *to]).collect();
                self.steps.push(Step { push, style, clip: blow.clip, strike, path, after, next: vec![] });
                at.map_or(&mut self.roots[from], |i| &mut self.steps[i].next).push(new);
                new
            }));
        }
    }

    /// The strike of a button after another one, or as the first. A direction it does not know is left out.
    pub fn follow(&self, after: Option<usize>, style: usize, push: Push) -> Option<usize> {
        let from = after.map_or(&self.roots[style], |i| &self.steps[i].next);
        let find = |push| from.iter().copied().find(|i| self.steps[*i].push == push);
        find(push).or_else(|| if push < SWITCH { find(push % 4) } else { None })
    }

    /// What the disc says of a special, by its first clip.
    pub fn fact(&self, kind: Special) -> Option<&Fact> {
        let clip = kind.clip()?;
        self.facts.iter().filter(|f| f.clips.first() == Some(&clip)).max_by_key(|f| (f.speed > 0., f.damage))
    }

    /// The strike a special is made with.
    pub fn special(&self, style: usize, kind: Special) -> Strike {
        let mut s = self.base[style][kind.action()];
        let Some(f) = self.fact(kind) else { return s };
        if kind.lands() && f.first > 0. {
            let (contact, rest) = (s.contact, s.duration - s.contact);
            s.contact = (f.first / f.rate.clamp(0.4, 3.)).round().clamp(5., 40.) as u32;
            s.duration = s.contact + rest;
            s.advance = s.advance * contact as i32 / s.contact as i32;
        }
        if f.damage > 0 || f.stuns() {
            s.damage = f.damage;
        }
        s.height = f.height.map_or(s.height, height);
        s
    }

    /// From one special to the next.
    pub fn rest(&self, kind: Special) -> u32 {
        self.fact(kind).map(|f| f.rest).filter(|n| *n > 0).unwrap_or(spar::COOLDOWN)
    }

    /// Millimetres a tick.
    pub fn flight(&self, kind: Special) -> f32 {
        let speed = self.fact(kind).map_or(0., |f| f.speed * 1000.);
        if speed > 0. { speed.clamp(60., 260.) } else { 120. }
    }

    pub fn knows(&self, push: Push) -> bool {
        self.steps.iter().any(|s| s.push == push)
    }
}

/// A direction by itself, before the button of a special: a push without a button.
fn direction(key: &str) -> Option<Push> {
    ["u", "d", "f", "b"].iter().position(|d| *d == key).map(|d| (d + 1) * 4)
}

impl Step {
    /// Follows the clip through the recovery. `frames` is its whole length.
    pub fn recover(&mut self, frames: f32) {
        self.path.truncate(2);
        let (mut tick, mut at) = self.path[1];
        for [rate, to] in &self.after {
            let to = if *to < 0. { frames + to } else { *to }.min(frames);
            if to > at {
                tick += (to - at) / rate.clamp(0.2, 5.);
                at = to;
                self.path.push((tick, at));
            }
        }
        let s = &mut self.strike;
        s.duration = (tick.round() as u32).clamp(s.contact + 8, s.contact + 60).max(s.chain + 2);
    }

    /// The frame of the clip at a tick.
    pub fn frame(&self, tick: f32) -> f32 {
        let i = self.path.partition_point(|p| p.0 <= tick).clamp(1, self.path.len() - 1);
        let (a, b) = (self.path[i - 1], self.path[i]);
        a.1 + (b.1 - a.1) * ((tick - a.0) / (b.0 - a.0).max(0.01)).min(1.)
    }
}

fn strike(b: &Blow, push: Push) -> Strike {
    let (button, dir) = (push % 4, push / 4);
    let class = match (dir, button) {
        _ if push == SWITCH => spar::HEAVY,
        (2, _) => [spar::LOW, spar::UPPER, spar::LOW_KICK, spar::SWEEP][button],
        (_, 3) if b.height == 1 => spar::SWEEP,
        (3, 1) => spar::LUNGE,
        (1.., 3) => spar::SPIN,
        _ => [spar::JAB, spar::HEAVY, spar::KICK, spar::ROUNDHOUSE][button],
    };
    // The disc counts frames of a clip, sixty a second.
    let ticks = |frame: f32| (frame / b.speed.clamp(0.4, 3.)).round().clamp(1., 120.) as u32;
    let contact = ticks(b.first).max(4);
    let base = STRIKES[class];
    Strike {
        class,
        contact,
        chain: ticks(b.last).max(contact + 2),
        // Until the clip is there to tell.
        duration: ticks(b.last + 10.).max(contact + 8),
        damage: b.damage.clamp(1, 40),
        advance: (base.advance * base.contact as i32 / contact as i32).max(4),
        height: match height(b.height) {
            Height::High if class == spar::UPPER => Height::Any,
            height => height,
        },
        fall: match b.fall {
            _ if class == spar::UPPER => Fall::Up,
            2 => Fall::Up,
            1 => Fall::Down,
            _ if class == spar::SWEEP && dir == 4 => Fall::Down,
            _ => Fall::No,
        },
        ..base
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> Book {
        let blow = |keys: &str, height, fall| {
            format!(
                r#"{{"keys":"{keys}","clip":1,"first":6,"last":8,"speed":1,"damage":8,"height":{height},"fall":{fall},"after":[[0,12],[0.5,-10]]}}"#
            )
        };
        let a = [blow("1", 0, 0), blow("1,1", 0, 0), blow("2", 0, 0), blow("3,u+4", 0, 2), blow("b+4", 1, 0)];
        let b = [blow("S", 0, 0), blow("1", 0, 0), blow("1,3", 4, 0), blow("d+2", 0, 0)];
        let list = r#"[0,"ONE","1,1,S,1,3"],[0,"TWO","2,u+4"],[3,"BLOODY SPEAR","b,f+1"],[3,"DIVE KICK","f+3"],[2,"NONE","1"]"#;
        let fact = r#"{"clips":[1],"first":9,"rate":0.9,"damage":14,"height":4,"rest":40,"heal":0,"speed":0.14}"#;
        let text = format!(r#"{{"styles":[[{}],[{}]],"list":[{list}],"skills":[{fact}]}}"#, a.join(","), b.join(","));
        Book::new(&serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn a_victory_has_its_spear_its_lightning_and_its_kick() {
        let cue =
            |at: f32, what: &str| Cue { part: 0, at, what: what.into(), name: String::new(), other: false, joint: 0 };
        let cues = vec![cue(20., "spear"), cue(30., "hide"), cue(33., "show"), cue(50., "unspear"), cue(60., "kick")];
        let mut won = Victory { cues, ..Victory::default() };
        assert_eq!(won.spear(25), None);
        won.shots[0].at = 40.;
        assert_eq!([19, 20, 30, 45, 50].map(|t| won.spear(t)), [None, Some(0.), Some(0.5), Some(1.), None]);
        assert_eq!([29, 30, 32, 33].map(|t| won.hidden(t)), [false, true, true, false]);
        assert_eq!(won.jolt(59), Vec2::ZERO);
        // Kicked far away, and with them again later.
        assert_eq!([60, 74, 122, 152].map(|t| won.jolt(t).x), [0., -4., -4., 0.]);
    }

    #[test]
    fn strings_find_their_strikes_across_styles() {
        let book = sample();
        let mut at = None;
        let mut seen = vec![];
        for (style, key) in [(0, "1"), (0, "1"), (0, "S"), (1, "1"), (1, "3")] {
            at = book.follow(at, style, push(key).unwrap());
            seen.push(book.steps[at.unwrap()].style);
        }
        assert_eq!(seen, [0, 0, 1, 1, 1]);
        let last = &book.steps[at.unwrap()];
        assert_eq!((last.strike.height, last.strike.fall, last.next.len()), (Height::Mid, Fall::Down, 0));
        // By the end of the string it shares with another.
        let up = book.follow(book.follow(None, 0, 1), 0, push("u+4").unwrap()).unwrap();
        assert_eq!(book.steps[up].strike.fall, Fall::Up);
        // An unknown direction is the plain button. A string only goes on as listed.
        assert_eq!(book.follow(None, 0, push("f+1").unwrap()), book.follow(None, 0, 0));
        assert_eq!(book.follow(book.follow(None, 0, 0), 0, 1), None);
        assert_eq!(book.skills.len(), 1);
    }

    #[test]
    fn a_strike_recovers_as_its_script_says() {
        let mut step = sample().steps.remove(0);
        step.recover(30.);
        // It hits at 6, goes on to 12, then at half the speed to ten before the end.
        assert_eq!(step.strike.duration, 12 + 16);
        assert_eq!([0., 3., 6., 14., 99.].map(|t| step.frame(t)), [0., 3., 6., 13., 20.]);
    }

    #[test]
    fn specials_have_the_numbers_of_the_disc() {
        let book = sample();
        let s = book.special(0, Special::Bolt(1));
        assert_eq!((s.contact, s.damage, s.height), (10, 14, Height::Mid));
        assert_eq!((book.rest(Special::Bolt(1)), book.flight(Special::Bolt(1))), (40, 140.));
        assert_eq!(book.rest(Special::Bolt(9)), spar::COOLDOWN);
    }
}

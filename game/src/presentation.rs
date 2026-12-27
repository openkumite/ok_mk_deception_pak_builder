//! Screen art, portraits, lettering and HUD components come from the local pak.
//! Positions use a 1280 x 720 canvas. Each uploaded texture lives across screens.
use crate::{
    Gallery, Preview,
    roster::{self, FIGHTERS, LADDER, MENU, Page, STAGES},
    spar::{LIMIT, Mode, Motion, Spar, Special},
};
use kumite_sdk::{self as sdk, Align, Draw, Row};
use std::collections::HashMap;

type Box2 = [f32; 4];
type Color = [u8; 4];
const WHITE: Color = [255; 4];
const GOLD: Color = [255, 192, 73, 255];
const SILVER: Color = [213, 223, 220, 255];
const RED: Color = [255, 78, 51, 255];
const BLUE: Color = [105, 182, 255, 255];
const FULL: Box2 = [0., 0., 1., 1.];
const FLIP: Box2 = [1., 0., -1., 1.];

#[derive(Default)]
pub struct Textures(HashMap<String, Option<u32>>);

impl Textures {
    fn load(&mut self, path: &str) -> Option<u32> {
        if let Some(id) = self.0.get(path) {
            return *id;
        }
        let id = 100 + self.0.len() as u32;
        let result = (|| {
            let bytes = crate::read(&format!("{path}.png")).ok()?;
            let pixels = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.into_rgba8();
            sdk::texture(id, [pixels.width(), pixels.height()], true, &pixels).then_some(id)
        })();
        if result.is_none() {
            sdk::log(&format!("Missing screen texture {path}"));
        }
        self.0.insert(path.to_owned(), result);
        result
    }
}

struct Painter<'a> {
    textures: &'a mut Textures,
    out: Vec<Draw>,
    sx: f32,
    sy: f32,
    aspect: f32,
}

pub fn draw(g: &Gallery, textures: &mut Textures, size: [f32; 2]) -> Vec<Draw> {
    let mut p = Painter {
        textures,
        out: vec![],
        sx: size[0] / 1280.,
        sy: size[1] / 720.,
        aspect: (size[0] / size[1].max(1.)).max(0.1),
    };
    match g.menu.page {
        Page::Title => p.title(g),
        Page::Roster(i) => p.roster(g, i),
        Page::Arena => p.arenas(g),
        Page::Ending(i) => p.ending(g, i),
        Page::Battle => {
            if let Some(game) = &g.spar {
                p.battle(g, game)
            }
        }
        _ => {}
    }
    p.out
}

fn centered(x: f32, y: f32, w: f32, h: f32) -> Box2 {
    [x - w / 2., y - h / 2., w, h]
}

impl Painter<'_> {
    fn pos(&self, [x, y, w, h]: Box2) -> Box2 {
        [x * self.sx, y * self.sy, w * self.sx, h * self.sy]
    }

    fn rect(&mut self, at: Box2, color: Color) {
        self.out.push(Draw::Rect { at: self.pos(at), round: 0., color });
    }

    fn frame(&mut self, at: Box2, width: f32, color: Color) {
        self.out.push(Draw::Frame { at: self.pos(at), round: 0., width: width * self.sy, color });
    }

    fn img(&mut self, name: &str, at: Box2, from: Box2, tint: Color) {
        if let Some(texture) = self.textures.load(name) {
            self.out.push(Draw::Image { texture, at: self.pos(at), from, tint });
        }
    }

    fn art(&mut self, name: &str, at: Box2) {
        self.img(name, at, FULL, WHITE);
    }

    fn text(&mut self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        for (off, ink) in [(1.8, [0, 0, 0, 240]), (0., color)] {
            self.out.push(Draw::Text {
                text: s.to_owned(),
                at: [(x + off) * self.sx, (y + off) * self.sy],
                size: size * self.sx.min(self.sy),
                align: Align::Center,
                row: Row::Middle,
                mono: false,
                color: ink,
            });
        }
    }

    // The disc stores irregularly packed letters in three rows, in texture order.
    fn glyph(c: u8) -> Option<Box2> {
        let rows: [(&[u8], &[u16], f32); 3] = [
            (b"QJFMWAHVN", &[0, 28, 45, 68, 103, 138, 166, 191, 216, 241], 0.),
            (b"UKRXYTEBG", &[0, 22, 48, 71, 102, 133, 161, 188, 214, 240], 30.),
            (b"ZCDOPSIL", &[23, 48, 73, 98, 122, 146, 168, 184, 206], 58.),
        ];
        if c == b' ' {
            return None;
        }
        for (letters, x, y) in rows {
            if let Some(i) = letters.iter().position(|&a| a == c) {
                return Some([x[i] as f32 / 256., y / 128., (x[i + 1] - x[i]) as f32 / 256., 28. / 128.]);
            }
        }
        None
    }

    fn name(&mut self, s: &str, x: f32, y: f32, h: f32, tint: Color) {
        let step = |g: Option<Box2>| g.map_or(0.55, |r| r[2] * 256. / 28.) * h;
        let width: f32 = s.bytes().map(|c| step(Self::glyph(c))).sum();
        let mut left = x - width / 2.;
        for c in s.bytes() {
            let g = Self::glyph(c);
            let w = step(g);
            if let Some(uv) = g {
                for (off, col) in [(2.4, [0, 0, 0, 232]), (0., tint)] {
                    self.img("gameart/remusext_28", [left + off, y - h * 0.5 + off, w, h], uv, col);
                }
            }
            left += w;
        }
    }

    fn line(&mut self, x: f32, y: f32, w: f32) {
        self.rect([x - w / 2., y, w, 1.6], [134, 103, 69, 255]);
        self.rect([x - w / 2., y + 1.6, w, 1.4], [0, 0, 0, 255]);
        for i in [-1., 1.] {
            self.img(
                "gameart/bar_spearhead",
                [x + i * w / 2. - 18., y - 9., 36., 18.],
                if i < 0. { FLIP } else { FULL },
                WHITE,
            );
        }
    }

    fn backdrop(&mut self) {
        self.rect([0., 0., 1280., 720.], [10, 21, 25, 255]);

        self.art("screen_engine/bganim_moon", [195., -94., 388., 388.]);
        self.img("screen_engine/bg_mountains_a", [0., 147., 1024., 573.], FULL, WHITE);
        self.img("screen_engine/bg_mountains_b", [1024., 147., 256., 573.], FULL, WHITE);
        self.art("screen_engine/bganim_largetemple1", [-42., 103., 634., 634.]);
        self.art("screen_engine/bganim_buildmed", [620., 243., 695., 388.]);
        self.img("screen_engine/bganim_fore1", [585., 41., 758., 710.], FULL, [170, 186, 204, 255]);
        self.rect([0., 0., 1280., 720.], [0, 0, 0, 40]);
    }

    fn footer(&mut self, help: &str) {
        self.rect([0., 650., 1280., 70.], [0, 0, 0, 176]);
        self.line(640., 650., 1165.);
        self.text(help, 640., 684., 20., SILVER);
    }

    fn title(&mut self, g: &Gallery) {
        self.backdrop();
        // The title is split across two source textures with padding on the top and outer edges.
        self.rect([0., 0., 1280., 720.], [0, 0, 0, 156]);

        let x = -66.;
        let y = 0.;
        let k = 1.26;
        self.img(
            "attract/hud_image",
            [x, y, 478. * k, 650.],
            [34. / 512., 65. / 512., 478. / 512., 447. / 512.],
            WHITE,
        );
        self.img(
            "attract/hud_image_2",
            [x + 478. * k, y, 222. * k, 650.],
            [0., 65. / 512., 222. / 256., 447. / 512.],
            WHITE,
        );
        let x = 1014.;
        self.line(x, 136., 296.);
        self.line(x, 519., 296.);
        for (i, s) in MENU.iter().enumerate() {
            let y = 199. + i as f32 * 65.;
            let selected = i == g.menu.choice;
            if selected {
                self.img("screen_engine/pf_mk_logo", [x - 174., y - 18., 38., 36.], [0., 0., 71. / 128., 1.], WHITE);
            }
            self.name(s, x, y, if selected { 34. } else { 29. }, if selected { GOLD } else { SILVER });
        }
        self.text(
            [
                "Fight a CPU opponent",
                "Climb the ladder and face Onaga",
                "Fight a second local player",
                "Train with unlimited time",
                "Explore models, animations and artwork",
            ][g.menu.choice],
            x,
            561.,
            18.,
            SILVER,
        );
        self.footer("Up / Down    Mode        Enter    Select        I    Opening        K    Quick fight        J    Demo        Esc    Exit");
    }

    fn roster(&mut self, g: &Gallery, side: usize) {
        self.backdrop();
        self.name("CHOOSE YOUR FIGHTER", 640., 70., 40., WHITE);
        self.line(640., 115., 690.);
        let who = if side == 0 {
            "PLAYER ONE"
        } else if g.menu.choice == 2 {
            "PLAYER TWO"
        } else {
            "OPPONENT"
        };
        self.name(who, 640., 159., 25., if side == 0 { RED } else { BLUE });
        self.rect([334., 196., 612., 324.], [4, 5, 7, 228]);
        self.frame([334., 196., 612., 324.], 3., [118, 111, 98, 255]);
        let cell = |i: usize| [340. + (i % 6) as f32 * 100., 202. + (i / 6) as f32 * 78., 100., 78.];
        for (n, f) in FIGHTERS.iter().enumerate() {
            let [x, y, _, _] = cell(n);
            self.img(
                &format!("pselect/head_{}", f.head()),
                [x + 2., y + 2., 96., 74.],
                [0., 0., 63. / 64., 46. / 64.],
                WHITE,
            );
            self.frame(cell(n), 1., [122, 109, 92, 255]);
        }
        for i in [1 - side, side] {
            if i == 1 && g.menu.choice == 1 {
                continue;
            }
            let n = g.menu.fighters[i];
            let f = &FIGHTERS[n];
            let color = if i == 0 { RED } else { BLUE };
            let x = if i == 0 { 161. } else { 1119. };
            let active = i == side;
            let tint = if active || side == 1 { WHITE } else { [149, 160, 172, 255] };
            self.frame(cell(n), if active { 5. } else { 3. }, color);
            let portrait = if !g.menu.alt[i] {
                format!("pselect/body_{}", f.portrait())
            } else if n == 0 {
                "pselect/body_alt".into()
            } else {
                format!("pselect/body_alt_{}", n + 1)
            };
            self.img(&portrait, centered(x, 328., 377., 382.), if i == 1 { FLIP } else { FULL }, tint);
            self.line(x, 519., 291.);
            self.name(f.label, x, 559., if f.label.len() > 8 { 26. } else { 30. }, color);
            self.text(if g.menu.alt[i] { "Alternate costume" } else { "Primary costume" }, x, 599., 18., SILVER);
        }
        self.name(MENU[g.menu.choice], 640., 575., 26., GOLD);
        self.footer("Arrows    Move                Enter    Confirm                I    Change costume                Esc    Back");
    }

    fn arenas(&mut self, g: &Gallery) {
        self.backdrop();
        let stage = g.menu.stage;
        self.name("CHOOSE YOUR ARENA", 640., 56., 39., WHITE);
        self.line(640., 98., 618.);
        self.rect([325., 118., 630., 296.], [0, 0, 0, 255]);
        self.art(&format!("pselect/bgs_{}", STAGES[stage].1), [329., 122., 622., 288.]);
        self.frame([325., 118., 630., 296.], 3., [170, 135, 83, 255]);
        self.name(STAGES[stage].2, 640., 448., 28., GOLD);
        for (i, (_, image, _)) in STAGES.iter().enumerate() {
            let x = 46. + (i % 11) as f32 * 108.;
            let y = 487. + (i / 11) as f32 * 64.;
            let chosen = i == stage;
            self.img(
                &format!("pselect/bgs_{image}"),
                [x, y, 105., 61.],
                FULL,
                if chosen { WHITE } else { [186, 186, 186, 255] },
            );
            self.frame([x, y, 105., 61.], if chosen { 4. } else { 1. }, if chosen { GOLD } else { [98, 97, 87, 255] });
        }
        self.footer("Arrows    Change arena                    Enter    Fight                    Esc    Back");
    }
}
impl Painter<'_> {
    fn timer(&mut self, game: &Spar) {
        let timed = game.mode != Mode::Practice;
        self.art(if timed { "gameart/bar_time" } else { "gameart/bar_notime" }, centered(640., 77., 191., 191.));
        if timed {
            let sec = LIMIT.saturating_sub(game.round.ticks).div_ceil(60);
            let digits = [
                (51., 17.),
                (150., 11.),
                (68., 16.),
                (0., 17.),
                (116., 17.),
                (84., 15.),
                (99., 17.),
                (133., 17.),
                (17., 17.),
                (34., 17.),
            ];
            for (i, n) in [sec / 10, sec % 10].into_iter().enumerate() {
                let (x, w) = digits[n as usize];
                self.img(
                    "gameart/bar_numberfont",
                    centered(627. + i as f32 * 26., 74., w * 1.7, 42.),
                    [x / 256., 0., w / 256., 25. / 32.],
                    if sec <= 10 { [255, 137, 93, 255] } else { WHITE },
                );
            }
        }
    }

    fn effects(&mut self, g: &Gallery, game: &Spar) {
        let Preview::Model(v) = &g.preview else { return };
        let aspect = self.aspect;
        let project = |x, y| {
            let [u, w] = v.project(x, y, aspect);
            [u * 1280., w * 720.]
        };
        let ids = [g.archive(), &g.sections[0].archives[game.opponent]].map(|a| a.name.trim_end_matches("_alt"));
        for (i, player) in game.round.players.iter().enumerate() {
            let id = ids[i];
            if let Some(shot) = game.round.shots[i] {
                let [x, y] = project(shot.pos, 1.23);
                let uv = if i == 0 { FULL } else { FLIP };
                if shot.kind == Special::Spear {
                    let [a, b] = project(player.pos + shot.velocity.normalize() * 420., 1.43);
                    let [x, y] = project(shot.pos, 1.43);
                    // Tile the actual rope texture along the tether to the 3D spear.
                    let count = ((x - a).abs() / 10.).ceil().clamp(1., 160.) as usize;
                    for n in 0..count {
                        let t = (n as f32 + 0.5) / count as f32;
                        self.img(
                            "scorpion/rope",
                            centered(a + (x - a) * t, b + (y - b) * t, (x - a).abs() / count as f32 + 1., 7.),
                            uv,
                            WHITE,
                        );
                    }
                } else {
                    let sprite = match id {
                        "ashrah" => Some("ashrah/ash_magic"),
                        "cassius" => Some("cassius/photon"),
                        "kabal" => Some("kabal/photon"),
                        "kira" => Some("kira/photon"),
                        "kobra" => Some("kobra/fireball"),
                        "liukang" => Some("liukang/fireball"),
                        "subzero" => Some("subzero/spray_ice"),
                        "nightwolf" => Some("nightwolf/arrowpfx"),
                        _ => None,
                    };
                    if let Some(path) = sprite {
                        self.img(path, centered(x, y, 83., 83.), uv, WHITE)
                    }
                }
            }
            if player.motion == Motion::Strike(7) && player.special == Special::Fly && (8..27).contains(&player.frame) {
                let [a, b] = project(player.pos, 1.23);
                self.img(
                    &format!("{id}/ele_bolt"),
                    centered(a, b, 315., 55.),
                    [0., (player.frame % 4) as f32 / 4., 1., 0.25],
                    WHITE,
                );
            }
        }
        for (i, impact) in game.round.impacts.iter().enumerate() {
            let Some(h) = impact else { continue };
            let [x, y] = project(h.pos, h.y);
            let id = ids[i];
            if h.blocked && h.age < 5 {
                self.art(&format!("{id}/hit_flash"), centered(x, y, 79., 79.));
            } else if !h.blocked && h.kind == Some(Special::Ice) && h.age < 10 {
                self.art("subzero/freeze", centered(x, y, 134., 134.));
            } else if !h.blocked && h.kind != Some(Special::Ice) && h.age < 12 {
                // Six cells in the disc's 128x128 blood sheet.
                let cell = h.age / 2;
                self.img(
                    &format!("{id}/blood6"),
                    centered(x, y, 107., 132.),
                    [(cell % 3) as f32 / 3., (cell / 3) as f32 * 0.5, 1. / 3., 0.5],
                    WHITE,
                );
            }
        }
    }

    fn inputs(&mut self, game: &Spar) {
        use kumite_sdk::button::*;
        for (index, (pad, since)) in game.history.into_iter().enumerate() {
            if pad == 0 || game.round.ticks.saturating_sub(since) > 194 {
                continue;
            }
            let mut parts = vec![];
            for (mask, label) in [
                (LEFT, "Left"),
                (RIGHT, "Right"),
                (UP, "Up"),
                (DOWN, "Down"),
                (1, "1"),
                (2, "2"),
                (4, "3"),
                (8, "4"),
                (TARGET | SHOULDERS[3], "Block"),
                (SHOULDERS[2], "Throw"),
                (SHOULDERS[1], "Special"),
            ] {
                if pad & mask != 0 {
                    parts.push(label);
                }
            }
            if pad & (TAG | SHOULDERS[0]) != 0 && pad & SHOULDERS[2] == 0 {
                parts.push("Style");
            }
            let y = 576. - index as f32 * 34.;
            let ink = if index == 0 { GOLD } else { SILVER };
            self.text(&parts.join(" + "), 100., y, 19., ink);
        }
    }

    fn battle(&mut self, g: &Gallery, game: &Spar) {
        if let Preview::Error(error) = &g.preview {
            self.text(error, 640., 350., 23., RED);
            self.text("Esc    Return to fighter selection", 640., 400., 20., SILVER);
            return;
        }
        self.effects(g, game);
        let fighters = [g.archive(), &g.sections[0].archives[game.opponent]];
        let names = fighters.map(roster::label);
        for (i, p) in game.round.players.iter().enumerate() {
            let left = i == 0;
            let mirror = |x: f32, w: f32| if left { x } else { 1280. - x - w };
            let uv = if left { FULL } else { FLIP };
            self.img("gameart/bar_backa", [mirror(27., 562.), -1., 562., 101.], uv, WHITE);
            let bar = |n: u8| {
                let width = 503. * n as f32 / 100.;
                [mirror(86., width), 43., width, 20.]
            };
            self.rect(bar(100), [24, 4, 4, 255]);
            if p.trail > p.hp {
                self.art("gameart/bar_red", bar(p.trail));
            }
            if p.hp > 0 {
                self.art("gameart/bar_green", bar(p.hp));
            }
            let name = &names[i];
            self.text(name, mirror(171., 0.), 53., if name.len() > 9 { 20. } else { 24. }, [255, 229, 42, 255]);
            let head = if left { [0.07, 0.25, 0.36, 0.75] } else { [0.43, 0.25, -0.36, 0.75] };
            self.img(&format!("{}/lilhead", fighters[i].name), [mirror(60., 78.), 64., 78., 42.], head, WHITE);
            for k in 0..game.wins[i] {
                self.art("gameart/bar_skull", [mirror(322. + k as f32 * 32., 30.), 71., 30., 32.]);
            }
            for k in 0..3 {
                self.img(
                    "gameart/bar_bolt",
                    [mirror(155. + 31. * k as f32, 25.), 74., 25., 23.],
                    FULL,
                    if k < p.breakers { WHITE } else { [56, 56, 56, 255] },
                );
            }
            let id = &fighters[i].name;
            if game.end > 48 && game.finished() {
                continue;
            }
            if let Some(f) = roster::fighter(id) {
                let style = f.styles.get(p.style).copied().or_else(|| f.weapon_style()).unwrap_or(f.styles[0]);
                let path = format!("{}/tga_style_{}", f.id, style);
                self.art(&path, [mirror(38., 316.), 647., 316., 37.]);
            } else if id == "dragonking" {
                self.art("dragonking/tga_style_dragon_king", [mirror(48., 248.), 647., 248., 36.]);
            }
            if p.cooldown > 0 {
                let w = (105. - p.cooldown as f32) * (184. / 105.);
                self.rect([mirror(55., 184.), 687., 184., 3.], [15, 10, 8, 210]);
                self.rect([mirror(55., w), 687., w, 3.], GOLD);
            }
            if p.combo >= 2 && p.combo_time > 0 && game.end < 32 {
                let x = mirror(164., 0.);
                self.name("COMBO", x, 161., 26., GOLD);
                self.text(&format!("{} HITS    {}% DAMAGE", p.combo, p.damage), x, 193., 20., WHITE);
            }
        }
        self.timer(game);
        if game.mode == Mode::Practice {
            self.inputs(game);
        }
        if game.demo && !(game.end > 48 && game.finished()) {
            self.text("DEMO     Enter to play", 640., 678., 18., GOLD);
        }
        if game.mode == Mode::Arcade {
            self.text(&format!("ARCADE     {} / {}", g.menu.bout + 1, LADDER.len()), 640., 678., 17., GOLD);
        }
        if game.intro > 35 {
            let s = 1.85 + 0.65 * ((game.intro - 35) as f32 / (crate::spar::INTRO - 35) as f32).powi(5);
            self.img(
                "gameart/round",
                centered(606., 291., 150. * s, 44. * s),
                [52. / 256., 8. / 64., 150. / 256., 44. / 64.],
                WHITE,
            );
            self.art(
                &format!("gameart/round_{}", game.number.min(5)),
                centered(610. + s * 91., 291., 32. * s, 64. * s),
            );
        } else if game.intro > 0 {
            let scale = 1.75 + ((game.intro as f32) / 35.).powi(5) * 1.05;
            self.art("gameart/fight29", centered(640., 278., 256. * scale, 128. * scale));
        } else if game.round.broken > 0 {
            self.art("gameart/breaker", centered(640., 174., 290., 72.));
        }
        if game.end > 32 {
            let result = game.round.winner().map_or("DRAW".to_string(), |i| format!("{} WINS", names[i]));
            self.name(&result, 640., 166., 38., GOLD);
            if game.finished() && game.end > 48 {
                let help = if game.demo {
                    "Enter    Play now                Esc    Main menu"
                } else if game.mode == Mode::Arcade && game.wins[0] == 2 {
                    if g.menu.bout + 1 == LADDER.len() {
                        "Arcade complete          Enter    View ending"
                    } else {
                        "Enter    Next opponent          Esc    Main menu"
                    }
                } else {
                    "Enter    Rematch                Esc    Main menu"
                };
                self.footer(help);
            }
        }
        if game.paused {
            self.pause(game);
        }
    }

    fn ending(&mut self, g: &Gallery, page: u8) {
        let fighter = &FIGHTERS[g.menu.fighters[0]];
        let id = if fighter.id == "noobsmoke" { "noob" } else { fighter.portrait() };
        let path = if page == 0 { "endings/champion".to_owned() } else { format!("endings/ending_{id}{page}") };
        self.rect([0., 0., 1280., 720.], [0, 0, 0, 255]);
        if page == 0 {
            self.img(&format!("{path}_a"), [76., 0., 752., 650.], [0., 0.125, 1., 0.875], WHITE);
            self.img(&format!("{path}_b"), [828., 0., 376., 650.], [0., 0.125, 1., 0.875], WHITE);
        } else {
            self.name(fighter.label, 640., 65., 35., GOLD);
            self.line(640., 104., 1100.);
            self.img(
                &format!("{path}_a"),
                [62., 133., 782.4, 492.8],
                [23. / 512., 116. / 512., 489. / 512., 308. / 512.],
                WHITE,
            );
            self.img(
                &format!("{path}_b"),
                [844.4, 133., 372.8, 492.8],
                [0., 116. / 512., 233. / 256., 308. / 512.],
                WHITE,
            );
        }
        self.footer(if page < 2 { "Enter    Continue                 Esc    Main menu" } else { "Enter    Main menu" });
    }

    fn pause(&mut self, game: &Spar) {
        self.rect([0., 0., 1280., 720.], [0, 0, 0, 183]);
        self.name("PAUSED", 640., 112., 43., GOLD);
        self.line(640., 161., 686.);
        let player = matches!(game.mode, Mode::Versus);
        let rows = if player {
            [
                "P1    WASD      F  G  V  B      H  Tab",
                "P2    Arrows      ;   '   .   /       Backslash  Comma",
                "Buttons 1 – 4    Two punches and two kicks",
                "Up / Down    Sidestep          Diagonal up / down    Jump / duck",
                "Tag    Style          Target    Block          Forward + Block    Breaker",
                "1 + 2    Special          1 + 3    Throw",
                "Down + 2    Uppercut          Down + 4    Sweep",
            ]
        } else {
            [
                "Left / Right    Walk or double-tap to dash          Up / Down    Sidestep",
                "Diagonal up    Jump          Diagonal down    Duck",
                "U   I    Punch          J   K    Kick          L    Change style",
                "O    Block          Down + O    Low block          Forward + O    Breaker",
                "U + I    Special          U + J    Throw          U, U, J    Combo",
                "Down + I    Uppercut          Down + K    Sweep",
                "Forward + I    Lunge          Forward + K    Spinning kick",
            ]
        };
        for (i, s) in rows.iter().enumerate() {
            self.text(s, 640., 211. + i as f32 * 49., 23., SILVER);
        }
        self.line(640., 559., 686.);
        self.text(
            if player {
                "Enter    Resume          Button 3    Restart          Esc    Main menu"
            } else {
                "Enter    Resume          J    Restart          Esc    Main menu"
            },
            640.,
            606.,
            22.,
            GOLD,
        );
    }
}

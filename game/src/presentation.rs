//! Screen art, portraits, lettering and HUD components come from the local pak.
//! Positions use a 1280 x 720 canvas. Each uploaded texture lives across screens.
use crate::{
    Gallery, Preview, arms,
    online::MODES,
    roster::{self, ARCADE, COLUMNS, FIGHTERS, FREE, LADDER, MENU, Page, STAGES, TEAMS},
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
const GREEN: Color = [112, 214, 104, 255];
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

/// Ticks until the bars are out of the picture.
const BARS: u32 = 12;

struct Painter<'a> {
    textures: &'a mut Textures,
    out: Vec<Draw>,
    sx: f32,
    sy: f32,
    aspect: f32,
    /// How far the bars have gone up out of the picture.
    lift: f32,
}

pub fn draw(g: &Gallery, textures: &mut Textures, size: [f32; 2]) -> Vec<Draw> {
    let mut p = Painter {
        textures,
        out: vec![],
        sx: size[0] / 1280.,
        sy: size[1] / 720.,
        aspect: (size[0] / size[1].max(1.)).max(0.1),
        lift: 0.,
    };
    match g.menu.page {
        Page::Title => p.title(g),
        Page::Roster => p.roster(g),
        Page::Online => p.online(g),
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

/// Teams have a colour each, and so has everyone for themselves.
fn color(team: usize) -> Color {
    [RED, BLUE, GOLD, GREEN][team % 4]
}

fn centered(x: f32, y: f32, w: f32, h: f32) -> Box2 {
    [x - w / 2., y - h / 2., w, h]
}

impl Painter<'_> {
    fn pos(&self, [x, y, w, h]: Box2) -> Box2 {
        [x * self.sx, (y - self.lift) * self.sy, w * self.sx, h * self.sy]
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
                at: [(x + off) * self.sx, (y + off - self.lift) * self.sy],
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
            (b"QJFMWAHVN'", &[0, 28, 45, 68, 103, 138, 166, 191, 216, 241, 252], 0.),
            (b"UKRXYTEBG", &[0, 22, 48, 71, 102, 133, 161, 188, 214, 240], 30.),
            (b"ZCDOPS!LI", &[23, 48, 73, 98, 122, 146, 168, 184, 206, 222], 58.),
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

    /// The main menu's own picture, in tiles of halving sizes.
    fn temple(&mut self) {
        let mut top = 0.;
        for (row, h) in [256., 128., 64., 32.].into_iter().enumerate() {
            let mut left = 0.;
            for (column, w) in [512., 128., 64., 16.].into_iter().enumerate() {
                let tile = format!("screen_engine/mc_main_bg16_{:02}", row * 4 + column + 1);
                self.art(&tile, [left * 16. / 9., top * 1.5, w * 16. / 9. + 0.5, h * 1.5 + 0.5]);
                left += w;
            }
            top += h;
        }
    }

    /// The disc's framed panel, its roof reaching out at the top.
    fn panel(&mut self, at: Box2) {
        self.img("screen_engine/ps_framemodule", at, [0., 7. / 256., 1., 167. / 256.], WHITE);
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

    /// The banner and the words that head the main menu's screens.
    fn heading(&mut self, words: &[(&str, f32)]) {
        self.temple();
        self.art("screen_engine/bannertop", [40., -8., 184., 640.]);
        self.art("screen_engine/decepcutout", [94., 150., 46., 640.]);
        for (word, x) in words {
            self.art(&format!("screen_engine/3dtitle_{word}"), [*x, 12., 435., 109.]);
        }
    }

    fn title(&mut self, g: &Gallery) {
        self.heading(&[("mortal", 335.), ("kombat", 667.)]);
        self.panel([370., 118., 712., 522.]);
        let x = 726.;
        for (i, (s, _)) in MENU.iter().enumerate() {
            let y = 228. + i as f32 * 39.;
            let selected = i == g.menu.choice;
            if selected {
                self.art("screen_engine/highlightbar", [x - 250., y - 21., 500., 42.]);
                self.img("screen_engine/pf_mk_logo", [x - 236., y - 17., 36., 34.], [0., 0., 71. / 128., 1.], WHITE);
            }
            self.name(s, x, y, if selected { 32. } else { 27. }, if selected { GOLD } else { SILVER });
        }
        self.text(MENU[g.menu.choice].1, x, 592., 20., SILVER);
        self.footer("Up / Down    Mode        Enter    Select        I    Opening        K    Quick fight        J    Demo        Esc    Exit");
    }

    fn online(&mut self, g: &Gallery) {
        let o = &g.online;
        self.heading(&[("mortal", 335.), ("online", 667.)]);
        self.panel([300., 118., 880., 522.]);
        let mid = 740.;
        if o.open {
            self.name("WAITING FOR PLAYERS", mid, 270., 32., GOLD);
            let code: String = o.code.iter().map(|n| char::from(b'0' + n)).collect();
            self.text(&format!("Room code    {code}"), mid, 350., 40., WHITE);
            self.text(&format!("{} of {} connected", o.connected, o.players()), mid, 420., 24., SILVER);
            return self.footer("Esc    Leave the room");
        }
        let room = if o.host { "Create a room" } else { "Join a room" };
        let players = if o.mode == 0 { "2".into() } else { o.players().to_string() };
        let server = if o.editing { format!("{}_", o.server) } else { o.server.clone() };
        let rows = [
            ("Mode", MODES[o.mode].1.to_owned()),
            ("Players", players),
            ("Room", room.to_owned()),
            ("Room code", String::new()),
            ("Server", server),
            ("", if o.host { "CREATE" } else { "JOIN" }.to_owned()),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 222. + i as f32 * 60.;
            let ink = if i == o.row { GOLD } else { SILVER };
            if i == o.row {
                self.art("screen_engine/highlightbar", [mid - 350., y - 26., 700., 52.]);
            }
            if label.is_empty() {
                self.name(value, mid, y, 34., ink);
                continue;
            }
            self.text(label, mid - 220., y, 24., SILVER);
            if i == 3 {
                for (k, n) in o.code.iter().enumerate() {
                    let x = mid + 40. + k as f32 * 44.;
                    let chosen = i == o.row && k == o.digit;
                    self.text(&n.to_string(), x, y, if chosen { 38. } else { 30. }, if chosen { GOLD } else { WHITE });
                }
            } else {
                // The end of a long address is what is being typed.
                let skip = value.chars().count().saturating_sub(34);
                self.text(&value.chars().skip(skip).collect::<String>(), mid + 128., y, 24., ink);
            }
        }
        if !o.note.is_empty() {
            self.text(&o.note, mid, 584., 20., RED);
        }
        self.footer(match o.row {
            _ if o.editing => "Type the server's address                Enter    Done",
            3 => "Left / Right    Digit            U / I    Change it            Esc    Back",
            4 => "Enter    Change the address            Esc    Back",
            5 => "Enter    Go            Esc    Back",
            _ => "Up / Down    Row            Left / Right    Change            Esc    Back",
        });
    }

    fn roster(&mut self, g: &Gallery) {
        self.backdrop();
        let seats = &g.menu.seats;
        let crowd = seats.len() > 2;
        // A seat nobody has come to yet waits its turn in the shade.
        let shown: Vec<usize> = (0..4).filter_map(|p| g.menu.turn(p)).collect();
        for (i, seat) in seats.iter().enumerate() {
            let fighter = &FIGHTERS[seat.fighter];
            let portrait = if !seat.alt {
                format!("pselect/body_{}", fighter.portrait())
            } else if seat.fighter == 0 {
                "pselect/body_alt".into()
            } else {
                format!("pselect/body_alt_{}", seat.fighter + 1)
            };
            let (x, at) = if crowd {
                // Partners stand together.
                let x = [150., 803., 477., 1130.][i];
                (x, centered(x, 228., 330., 334.))
            } else {
                let x = [228., 1052.][i];
                (x, centered(x, 292., 480., 486.))
            };
            let tint = if seat.locked || shown.contains(&i) { WHITE } else { [92, 100, 112, 255] };
            self.img(&portrait, at, if i % 2 == 1 { FLIP } else { FULL }, tint);
            let ink = color(if g.menu.choice == TEAMS { i % 2 } else { i });
            let (x, y) = if crowd { (x, 352.) } else { ([122., 1158.][i], 566.) };
            self.name(fighter.label, x, y, if crowd { 24. } else { 27. }, ink);
            let who = match g.online.seat {
                Some(me) if g.online.open && me == i => "You".to_owned(),
                _ if seat.human => format!("Player {}", i + 1),
                _ => "CPU".to_owned(),
            };
            let who = if seat.locked { format!("{who}    Ready") } else { who };
            self.text(&who, x, y + if crowd { 25. } else { 34. }, 18., if seat.locked { GOLD } else { SILVER });
        }
        if !crowd {
            self.name("CHOOSE", 640., 66., 38., WHITE);
            self.name("YOUR FIGHTER", 640., 112., 38., WHITE);
            self.line(640., 146., 420.);
            if g.menu.choice != ARCADE {
                self.art("screen_engine/ps_vsblur", centered(640., 262., 230., 230.));
                self.art("screen_engine/ps_vsblack", centered(640., 262., 128., 128.));
            }
        }
        self.name(MENU[g.menu.choice].0, 640., if crowd { 34. } else { 356. }, 24., GOLD);
        // The grid of the disc's own player select: 8 by 3, in two pieces.
        let k = 1.4;
        let (left, top) = (640. - 282. * k, 388.);
        self.art("screen_engine/ps_framebkgd_clarge", [left, top, 512. * k, 256. * k]);
        self.img(
            "screen_engine/ps_framebkgd_csmall",
            [left + 512. * k, top, 64. * k, 190. * k],
            [0., 0., 1., 190. / 256.],
            WHITE,
        );
        let cell = |i: usize| {
            let (x, y) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
            [left + (26. + x * 66.) * k, top + (29. + y * 50.) * k, 64. * k, 49. * k]
        };
        for (n, f) in FIGHTERS.iter().enumerate() {
            self.img(&format!("pselect/head_{}", f.head()), cell(n), [0., 0., 63. / 64., 46. / 64.], WHITE);
        }
        for (i, seat) in seats.iter().enumerate() {
            if !seat.locked && !shown.contains(&i) {
                continue;
            }
            let [x, y, w, h] = cell(seat.fighter);
            let team = if g.menu.choice == TEAMS { i % 2 } else { i };
            if team < 2 {
                // The light's own frame begins at this pixel of its picture.
                let (art, [a, b]) = [("ps_p1_hl", [63., 67.]), ("ps_p2_hl", [66.5, 75.])][team];
                let (sx, sy) = (w / 63., h / 46.);
                self.art(&format!("screen_engine/{art}"), [x - a * sx, y - b * sy, 256. * sx, 256. * sy]);
            } else {
                self.frame([x, y, w, h], 4., color(team));
            }
            let tag = if seat.human { format!("P{}", i + 1) } else { "CPU".into() };
            self.text(
                &tag,
                x + 17. + (i % 2) as f32 * (w - 34.),
                y + 11. + (i / 2) as f32 * (h - 22.),
                17.,
                color(team),
            );
        }
        let join = matches!(g.menu.choice, TEAMS | FREE) && !g.online.open && seats.iter().any(|s| !s.human);
        self.footer(if join {
            "Arrows    Move          Enter    Confirm          I    Costume          Esc    Back          Any button on another pad    Join"
        } else {
            "Arrows    Move                Enter    Confirm                I    Change costume                Esc    Back"
        });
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
    /// The third and the fourth player's health, smaller under their side's first.
    fn second_bar(&mut self, game: &Spar, i: usize, name: &str, head: &str) {
        let p = &game.round.players[i];
        let left = i.is_multiple_of(2);
        let mirror = |x: f32, w: f32| if left { x } else { 1280. - x - w };
        let bar = |n: u8| {
            let width = 330. * n as f32 / 100.;
            [mirror(86., width), 122., width, 15.]
        };
        let [x, y, w, h] = bar(100);
        self.rect([x - 3., y - 3., w + 6., h + 6.], [12, 14, 15, 230]);
        self.frame([x - 3., y - 3., w + 6., h + 6.], 2., [118, 124, 122, 255]);
        self.rect(bar(100), [24, 4, 4, 255]);
        if p.trail > p.hp {
            self.art("gameart/bar_red", bar(p.trail));
        }
        if p.hp > 0 {
            self.art("gameart/bar_green", bar(p.hp));
        }
        self.text(name, mirror(171., 0.), 129., 18., [255, 229, 42, 255]);
        let from = if left { [0.07, 0.25, 0.36, 0.75] } else { [0.43, 0.25, -0.36, 0.75] };
        self.img(head, [mirror(30., 52.), 114., 52., 30.], from, WHITE);
        if game.mode == Mode::Free {
            for k in 0..game.wins[p.team] {
                self.art("gameart/bar_skull", [mirror(424. + k as f32 * 28., 26.), 116., 26., 28.]);
            }
        }
    }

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
        let cast = g.cast(game);
        let ids: Vec<&str> = cast.iter().map(|a| a.name.trim_end_matches("_alt")).collect();
        for (i, player) in game.round.players.iter().enumerate() {
            let id = ids[i];
            if let Some(shot) = game.round.shots[i] {
                let [x, y] = project(shot.pos, 1.23);
                let uv = if player.side > 0 { FULL } else { FLIP };
                // A spear is solid, with its rope.
                if !matches!(shot.kind, Special::Spear(_)) {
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
            if ids.len() > 2 && player.hp > 0 && game.intro < 35 {
                let [x, y] = project(player.pos, 2.06 + player.height());
                let tag = if game.humans[i] { format!("P{}", i + 1) } else { "CPU".into() };
                self.text(&tag, x, y, 20., color(player.team));
            }
            if player.motion == Motion::Strike(7)
                && matches!(player.special, Special::Fly(_))
                && (8..27).contains(&player.frame)
            {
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
            } else if !h.blocked && matches!(h.kind, Some(Special::Ice(_))) && h.age < 10 {
                self.art("subzero/freeze", centered(x, y, 134., 134.));
            } else if !h.blocked && !matches!(h.kind, Some(Special::Ice(_))) && h.age < 12 {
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
        let fighters = g.cast(game);
        let arm = g.arenas().get(game.arena).and_then(|a| arms::of(&a.name));
        let names: Vec<String> = fighters.iter().map(|a| roster::label(a)).collect();
        // They leave before a finishing move.
        self.lift = game.dark as f32 * 12.;
        for (i, p) in game.round.players.iter().enumerate().filter(|_| game.dark < BARS) {
            let left = i % 2 == 0;
            let mirror = |x: f32, w: f32| if left { x } else { 1280. - x - w };
            if i > 1 {
                self.second_bar(game, i, &names[i], &format!("{}/lilhead", fighters[i].name));
                continue;
            }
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
            for k in 0..game.wins[p.team] {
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
                let path = match arm.filter(|_| p.style == arms::ARMED) {
                    Some(arm) => format!("{}/tga_style_{}", arm.arena, arm.style),
                    None => format!("{}/tga_style_{}", f.id, style),
                };
                self.art(&path, [mirror(38., 316.), 647., 316., 37.]);
            } else if id == "dragonking" {
                self.art("dragonking/tga_style_dragon_king", [mirror(48., 248.), 647., 248., 36.]);
            }
            if p.cooldown > 0 {
                let w = (1. - p.cooldown as f32 / p.rest.max(1) as f32) * 184.;
                self.rect([mirror(55., 184.), 687., 184., 3.], [15, 10, 8, 210]);
                self.rect([mirror(55., w), 687., w, 3.], GOLD);
            }
            if p.combo >= 2 && p.combo_time > 0 && game.end < 32 {
                let x = mirror(164., 0.);
                let low = if names.len() > 2 { 64. } else { 0. };
                self.name("COMBO", x, 161. + low, 26., GOLD);
                self.text(&format!("{} HITS    {}% DAMAGE", p.combo, p.damage), x, 193. + low, 20., WHITE);
            }
        }
        if game.dark < BARS {
            self.timer(game);
        }
        self.lift = 0.;
        if let Some(i) = game.round.players.iter().position(|p| p.motion == Motion::Fatal) {
            // In place of the style's name. The word fills the left of its picture.
            let x = if i == 0 { 37. } else { 938. };
            self.art("gameart/style_fatality", [x, 641., 503., 63.]);
        }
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
        } else if game.finish > 0 && game.finish < 130 && game.dark == 0 {
            let loser = game.round.players.iter().position(|p| p.hp == 0);
            let her = loser.and_then(|i| roster::fighter(&fighters[i].name)).is_some_and(|f| f.she());
            let k = 1.9 + (1. - game.finish as f32 / 12.).max(0.).powi(2);
            let (x, y) = (640. - 185. * k, 178. - 64. * k);
            self.art("gameart/fight_finish", [x, y, 256. * k, 128. * k]);
            let rest = if her { "gameart/fight_her" } else { "gameart/fight_him" };
            self.art(rest, [x + 256. * k, y, 128. * k, 128. * k]);
        } else if game.round.broken > 0 {
            self.art("gameart/breaker", centered(640., 174., 290., 72.));
        }
        if game.end > 32 {
            let result = match game.round.winner() {
                Some(i) if game.mode == Mode::Teams => ["RED TEAM WINS", "BLUE TEAM WINS"][i % 2].to_string(),
                Some(i) => format!("{} WINS", names[i]),
                None => "DRAW".to_string(),
            };
            if game.fatality() {
                // Measured in a recording of the game: white, over the picture's middle, then the word fades in.
                self.name(&format!("{result}!"), 640., 208., 45., WHITE);
                let ink = ((game.end as f32 - 200.) * 8.).clamp(0., 255.) as u8;
                for (half, x, wide) in [("a", 260., 503.), ("b", 763., 251.)] {
                    let name = format!("fatalityanims/fat_fatality_{half}");
                    self.img(&name, [x, 261., wide, 182.], FULL, [255, 255, 255, ink]);
                }
            } else {
                self.name(&result, 640., 540., 38., GOLD);
            }
            if game.finished() && game.end > if game.fatality() { 360 } else { 48 } {
                let help = if game.demo {
                    "Enter    Play now                Esc    Main menu"
                } else if game.mode == Mode::Arcade && game.wins[0] == 2 {
                    if g.menu.bout + 1 == LADDER.len() {
                        "Arcade complete          Enter    View ending"
                    } else {
                        "Enter    Next opponent          Esc    Main menu"
                    }
                } else {
                    "Enter    Rematch                K    Choose fighters                Esc    Main menu"
                };
                self.footer(help);
            }
        }
        if game.paused {
            self.pause(game, roster::fighter(&fighters[0].name));
        } else if g.online.stalled > 30 {
            self.text("Waiting for the other players", 640., 330., 26., GOLD);
        }
    }

    fn ending(&mut self, g: &Gallery, page: u8) {
        let fighter = &FIGHTERS[g.menu.seats[0].fighter];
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

    /// The disc's move list of the first player's fighter.
    fn moves(&mut self, game: &Spar, page: usize, fighter: Option<&roster::Fighter>) {
        let title = match (page, fighter) {
            (3, _) => "SPECIAL MOVES".to_string(),
            (_, Some(f)) => {
                f.styles.get(page).copied().or_else(|| f.weapon_style()).unwrap_or("").replace('_', " ").to_uppercase()
            }
            _ => String::new(),
        };
        self.name(&title, 640., 78., 40., GOLD);
        self.line(640., 116., 1000.);
        let rows: Vec<(String, String)> = game.round.books[0]
            .list
            .iter()
            .filter(|row| row.0 == page)
            .map(|(_, name, keys)| {
                let step = |k: &str| {
                    let word = |c: char| match c {
                        'f' => "Forward ".into(),
                        'b' => "Back ".into(),
                        'u' => "Up ".into(),
                        'd' => "Down ".into(),
                        'S' => "Style".into(),
                        'T' => "Throw".into(),
                        '+' => "+ ".into(),
                        c => c.to_string(),
                    };
                    k.chars().map(word).collect::<String>().trim().to_string()
                };
                (name.clone(), keys.split(',').map(step).collect::<Vec<_>>().join(", "))
            })
            .collect();
        let half = rows.len().div_ceil(2).max(1);
        let gap = (500. / half as f32).min(34.);
        for (i, (name, keys)) in rows.iter().enumerate() {
            let (x, y) = (if i < half { 200. } else { 820. }, 146. + (i % half) as f32 * gap);
            self.text(name, x, y, 17., SILVER);
            self.text(keys, x + 270., y, 17., GOLD);
        }
        self.text("Left / Right    Style          U    Close          Enter    Resume", 640., 676., 21., GOLD);
    }

    fn pause(&mut self, game: &Spar, first: Option<&roster::Fighter>) {
        self.rect([0., 0., 1280., 720.], [0, 0, 0, if game.page.is_some() { 225 } else { 183 }]);
        if let Some(page) = game.page {
            return self.moves(game, page, first);
        }
        self.name("PAUSED", 640., 112., 43., GOLD);
        self.line(640., 161., 686.);
        let player = game.humans.iter().filter(|h| **h).count() > 1 && !game.online;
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
                "Enter    Resume      Button 1    Move list      Button 3    Restart      Esc or button 4    Main menu"
            } else {
                "Enter    Resume          U    Move list          J    Restart          Esc or K    Main menu"
            },
            640.,
            606.,
            22.,
            GOLD,
        );
    }
}

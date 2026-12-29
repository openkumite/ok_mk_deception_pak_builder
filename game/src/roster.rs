//! The archive, portrait and style identifiers are different on the disc.
use crate::catalog::Archive;

pub struct Fighter {
    pub id: &'static str,
    pub label: &'static str,
    pub styles: [&'static str; 2],
}

impl Fighter {
    const fn new(id: &'static str, label: &'static str, a: &'static str, b: &'static str) -> Self {
        Self { id, label, styles: [a, b] }
    }

    pub fn portrait(&self) -> &'static str {
        match self.id {
            "skab" => "havik",
            "cassius" => "darrius",
            "noobsmoke" => "smokenoob",
            name => name,
        }
    }

    pub fn weapon_style(&self) -> Option<&'static str> {
        Some(match self.id {
            "ashrah" => "kriss",
            "baraka" => "blades",
            "boraicho" => "jojutsu",
            "dairou" => "autumn_dao",
            "cassius" => "gauntlets",
            "ermac" => "axe",
            "skab" => "morning_star",
            "hotaru" => "naginata",
            "jade" => "bojutsu",
            "kabal" => "hookswords",
            "kenshi" => "katana",
            "kira" => "dragon_teeth",
            "kobra" => "kalisticks",
            "limei" => "limei_sword",
            "liukang" => "nunchaku",
            "mileena" => "sai",
            "nightwolf" => "tomahawks",
            "raiden" => "staff",
            "scorpion" => "mugai_ryu",
            "shujinko" => "sj_katana",
            "sindel" => "kwan_do",
            "subzero" => "kori_blade",
            "tanya" => "tanfa",
            _ => return None,
        })
    }

    pub fn she(&self) -> bool {
        matches!(self.id, "ashrah" | "jade" | "kira" | "limei" | "mileena" | "sindel" | "tanya")
    }

    pub fn head(&self) -> &'static str {
        if self.id == "ashrah" { "ashra" } else { self.portrait() }
    }
}

pub const FIGHTERS: [Fighter; 24] = [
    Fighter::new("ashrah", "ASHRAH", "choujaio", "ba_gua"),
    Fighter::new("baraka", "BARAKA", "silate", "hung_gar"),
    Fighter::new("boraicho", "BO RAI CHO", "drunken_fist", "sumo"),
    Fighter::new("dairou", "DAIROU", "wing_chun", "escrima"),
    Fighter::new("cassius", "DARRIUS", "karate", "leopard"),
    Fighter::new("ermac", "ERMAC", "hua_chuan", "choy_lay_fut"),
    Fighter::new("skab", "HAVIK", "snake", "tang_soo_do"),
    Fighter::new("hotaru", "HOTARU", "pi_gua", "ba_shan_fan"),
    Fighter::new("jade", "JADE", "fan_zi", "kuo_shou"),
    Fighter::new("kabal", "KABAL", "sun_bin", "gojuryu"),
    Fighter::new("kenshi", "KENSHI", "tai_chi", "judo"),
    Fighter::new("kira", "KIRA", "xing_yi", "kenpo"),
    Fighter::new("kobra", "KOBRA", "shorin_ryu", "kickboxing"),
    Fighter::new("limei", "LI MEI", "lui_he_ba_fa", "mi_zong"),
    Fighter::new("liukang", "LIU KANG", "jun_fan", "pao_chui"),
    Fighter::new("mileena", "MILEENA", "ying_yeung", "mian_chuan"),
    Fighter::new("nightwolf", "NIGHTWOLF", "valtudo", "tae_kwon_do"),
    Fighter::new("raiden", "RAIDEN", "nanchuan", "jujutsu"),
    Fighter::new("scorpion", "SCORPION", "hapkido", "moifah"),
    Fighter::new("shujinko", "SHUJINKO", "mantis", "shaolin_fist"),
    Fighter::new("sindel", "SINDEL", "zha_chuan", "fu_jow_pai"),
    Fighter::new("noobsmoke", "NOOB SMOKE", "monkey", "mit_zu"),
    Fighter::new("subzero", "SUB ZERO", "shotokan", "dragon"),
    Fighter::new("tanya", "TANYA", "zi_ran_men", "yue_chuan"),
];

pub fn fighter(id: &str) -> Option<&'static Fighter> {
    FIGHTERS.iter().find(|f| f.id == id.trim_end_matches("_alt"))
}

pub fn label(a: &Archive) -> String {
    match a.name.as_str() {
        "dragonking" => "ONAGA".into(),
        id => fighter(id).map_or_else(|| id.replace('_', " ").to_uppercase(), |f| f.label.to_string()),
    }
}

// Arena archive, select-screen picture, in-game name.
pub const STAGES: [(&str, &str, &str); 22] = [
    ("beetlelair", "beetle", "BEETLE LAIR"),
    ("skytemple", "skytemple", "SKY TEMPLE"),
    ("courtyard", "courtyard", "COURTYARD"),
    ("deadpool", "deadpool", "DEAD POOL"),
    ("thepit", "thepit", "THE PIT"),
    ("livingforest", "forest", "LIVING FOREST"),
    ("darkprison", "prison", "DARK PRISON"),
    ("fortress", "fortress", "QUAN CHI'S FORTRESS"),
    ("fallingcliff", "cliff", "FALLING CLIFFS"),
    ("dragonmountain", "dragon", "DRAGON MOUNTAIN"),
    ("hellsfoundry", "foundry", "HELL'S FOUNDRY"),
    ("kangtomb", "kangtomb", "LIU KANG'S TOMB"),
    ("kuatanpalace", "kuatan", "KUATAN PALACE"),
    ("lostwarriors", "lostwarriors", "LOST WARRIORS"),
    ("lower_mines", "mines", "LOWER MINES"),
    ("netherbelly", "netherbelly", "NETHERBELLY"),
    ("nexus_arena", "nexus", "THE NEXUS"),
    ("portal", "portal", "THE PORTAL"),
    ("reddragon", "reddragon", "RED DRAGON"),
    ("slaughterhouse", "slaughter", "SLAUGHTERHOUSE"),
    ("yinyang", "yinyang", "YIN YANG ISLAND"),
    ("dka", "dka", "DRAGON KING'S ARENA"),
];

pub const LADDER: [(&str, usize); 5] =
    [("subzero", 0), ("mileena", 5), ("raiden", 1), ("noobsmoke", 4), ("dragonking", 21)];

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Title,
    Roster,
    Arena,
    Online,
    Battle,
    Ending(u8),
    Gallery,
}

pub const KOMBAT: usize = 0;
pub const ARCADE: usize = 1;
pub const VERSUS: usize = 2;
pub const TEAMS: usize = 3;
pub const FREE: usize = 4;
pub const ONLINE: usize = 5;
pub const PRACTICE: usize = 6;
pub const GALLERY: usize = 7;
pub const EXIT: usize = 8;

pub const MENU: [(&str, &str); 9] = [
    ("KOMBAT", "Fight a CPU opponent"),
    ("ARCADE", "Climb the ladder and face Onaga"),
    ("VERSUS", "Fight a second local player"),
    ("TEAM KOMBAT", "Two against two, up to four players"),
    ("FREE FOR ALL", "Four fighters, each for themselves"),
    ("ONLINE", "Play over the internet or a local network"),
    ("PRACTICE", "Train with unlimited time"),
    ("GALLERY", "Explore models, animations and artwork"),
    ("EXIT", "Leave the game"),
];

/// The columns of the player select.
pub const COLUMNS: usize = 8;

#[derive(Default, Clone, Copy)]
pub struct Seat {
    pub fighter: usize,
    pub alt: bool,
    pub locked: bool,
    /// Has a player. The others are the computer's, and the first player chooses for them.
    pub human: bool,
}

pub struct Menu {
    pub page: Page,
    pub choice: usize,
    pub seats: Vec<Seat>,
    pub stage: usize,
    pub bout: usize,
    pub clock: u32,
}

impl Default for Menu {
    fn default() -> Self {
        let mut menu = Self { page: Page::Title, choice: KOMBAT, seats: vec![], stage: 0, bout: 0, clock: 0 };
        menu.seat(2, 1);
        menu
    }
}

impl Menu {
    /// Empty seats for a new match, the first of them players'.
    pub fn seat(&mut self, count: usize, humans: usize) {
        let new = |(i, fighter)| Seat { fighter, human: i < humans, ..Seat::default() };
        self.seats = [18, 22, 17, 14].into_iter().enumerate().take(count).map(new).collect();
    }

    /// The seat whose fighter a player is choosing.
    pub fn turn(&self, player: usize) -> Option<usize> {
        let open = |i: &usize| !self.seats[*i].locked;
        if let Some(own) = self.seats.get(player).filter(|s| s.human).map(|_| player).filter(open) {
            return Some(own);
        }
        (0..self.seats.len()).filter(|_| player == 0).find(|i| !self.seats[*i].human && open(i))
    }
}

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
    ("fortress", "fortress", "QUAN CHIS FORTRESS"),
    ("fallingcliff", "cliff", "FALLING CLIFFS"),
    ("dragonmountain", "dragon", "DRAGON MOUNTAIN"),
    ("hellsfoundry", "foundry", "HELLS FOUNDRY"),
    ("kangtomb", "kangtomb", "LIU KANGS TOMB"),
    ("kuatanpalace", "kuatan", "KUATAN PALACE"),
    ("lostwarriors", "lostwarriors", "LOST WARRIORS"),
    ("lower_mines", "mines", "LOWER MINES"),
    ("netherbelly", "netherbelly", "NETHERBELLY"),
    ("nexus_arena", "nexus", "THE NEXUS"),
    ("portal", "portal", "THE PORTAL"),
    ("reddragon", "reddragon", "RED DRAGON"),
    ("slaughterhouse", "slaughter", "SLAUGHTERHOUSE"),
    ("yinyang", "yinyang", "YIN YANG ISLAND"),
    ("dka", "dka", "DRAGON KINGS ARENA"),
];

pub const LADDER: [(&str, usize); 5] =
    [("subzero", 0), ("mileena", 5), ("raiden", 1), ("noobsmoke", 4), ("dragonking", 21)];

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Title,
    Roster(usize),
    Arena,
    Battle,
    Ending(u8),
    Gallery,
}

pub const MENU: [&str; 5] = ["KOMBAT", "ARCADE", "VERSUS", "PRACTICE", "GALLERY"];

pub struct Menu {
    pub page: Page,
    pub choice: usize,
    pub fighters: [usize; 2],
    pub alt: [bool; 2],
    pub stage: usize,
    pub bout: usize,
    pub clock: u32,
}

impl Default for Menu {
    fn default() -> Self {
        Self { page: Page::Title, choice: 0, fighters: [18, 22], alt: [false; 2], stage: 0, bout: 0, clock: 0 }
    }
}

//! Base de cartes locale. Une copie compressée est embarquée dans l'exécutable
//! (`assets/cards.json.gz`) ; on peut la remplacer en déposant un `cards.json.gz`
//! plus récent dans le dossier de données d'Ardoise.

use std::collections::HashMap;
use std::io::Read;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub dbf: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_en: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_fr: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub atk: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub health: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub set: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub class: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rarity: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ctype: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub collectible: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub secret: bool,
    /// Texte de la carte (balises nettoyées).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_en: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_fr: String,
    /// Texte d'ambiance.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flavor_en: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flavor_fr: String,
    /// Races de serviteur (CARDRACE + tags de races supplémentaires) et école de sort.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub races: Vec<i32>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub school: i32,
    /// Mots-clés (BATTLECRY, DEATHRATTLE, DISCOVER…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanics: Vec<String>,
    /// Cartes liées (dbfId) : carte associée dans la collection, pouvoir héroïque…
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<u32>,
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

pub const RARITY_LEGENDARY: i32 = 5;
pub const CTYPE_HERO: i32 = 3;
pub const CTYPE_MINION: i32 = 4;
pub const CTYPE_SPELL: i32 = 5;
pub const CTYPE_ENCHANTMENT: i32 = 6;
pub const CTYPE_WEAPON: i32 = 7;
pub const CTYPE_HERO_POWER: i32 = 10;
pub const CTYPE_LOCATION: i32 = 39;

impl Card {
    pub fn name(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr if !self.name_fr.is_empty() => &self.name_fr,
            _ if !self.name_en.is_empty() => &self.name_en,
            _ => &self.id,
        }
    }
    pub fn is_legendary(&self) -> bool {
        self.rarity == RARITY_LEGENDARY
    }
    pub fn text(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr if !self.text_fr.is_empty() => &self.text_fr,
            _ => &self.text_en,
        }
    }
    pub fn flavor(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr if !self.flavor_fr.is_empty() => &self.flavor_fr,
            _ => &self.flavor_en,
        }
    }
    pub fn has(&self, mechanic: &str) -> bool {
        self.mechanics.iter().any(|m| m == mechanic)
    }
    pub fn is_minion(&self) -> bool {
        self.ctype == CTYPE_MINION
    }
    pub fn is_spell(&self) -> bool {
        self.ctype == CTYPE_SPELL
    }
}

/// Nettoie le texte des cartes : balises, marqueurs de valeurs (`$5`, `#3`), `[x]`,
/// espaces insécables (`_`) et pluriels (`|4(point,points)`).
pub fn clean_text(s: &str) -> String {
    let s = s.replace("[x]", "");
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '<' => {
                while i < chars.len() && chars[i] != '>' {
                    i += 1;
                }
            }
            '$' | '#'
                if chars
                    .get(i + 1)
                    .map(|n| n.is_ascii_digit())
                    .unwrap_or(false) => {}
            '_' => out.push(' '),
            '\n' => out.push(' '),
            '|' if chars.get(i + 1) == Some(&'4') && chars.get(i + 2) == Some(&'(') => {
                // |4(singulier,pluriel) : selon le dernier nombre écrit
                let end = chars[i..].iter().position(|&c| c == ')').map(|p| p + i);
                if let Some(end) = end {
                    let inner: String = chars[i + 3..end].iter().collect();
                    let mut parts = inner.splitn(2, ',');
                    let sing = parts.next().unwrap_or("");
                    let plur = parts.next().unwrap_or(sing);
                    let last_num: Option<u32> = out
                        .split(|c: char| !c.is_ascii_digit())
                        .filter(|t| !t.is_empty())
                        .next_back()
                        .and_then(|t| t.parse().ok());
                    out.push_str(if last_num.unwrap_or(2) > 1 {
                        plur
                    } else {
                        sing
                    });
                    i = end;
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    let collapsed: Vec<&str> = out.split_whitespace().collect();
    collapsed.join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    Fr,
    En,
}

#[derive(Serialize, Deserialize, Default)]
pub struct CardDbFile {
    pub build: String,
    #[serde(default)]
    pub standard_sets: Vec<i32>,
    pub cards: Vec<Card>,
}

#[derive(Default)]
pub struct CardDb {
    pub build: String,
    /// Extensions jouables en Standard (fournies par l'outil de génération).
    pub standard_sets: Vec<i32>,
    cards: Vec<Card>,
    by_id: HashMap<String, usize>,
    by_dbf: HashMap<u32, usize>,
}

static EMBEDDED: &[u8] = include_bytes!("../assets/cards.json.gz");

impl CardDb {
    pub fn from_gz(bytes: &[u8]) -> anyhow::Result<Self> {
        let mut s = String::new();
        flate2::read::GzDecoder::new(bytes).read_to_string(&mut s)?;
        let file: CardDbFile = serde_json::from_str(&s)?;
        let mut db = Self::from_cards(file.build, file.cards);
        db.standard_sets = file.standard_sets;
        Ok(db)
    }

    pub fn from_cards(build: String, cards: Vec<Card>) -> Self {
        let mut by_id = HashMap::with_capacity(cards.len());
        let mut by_dbf = HashMap::with_capacity(cards.len());
        for (i, c) in cards.iter().enumerate() {
            by_id.insert(c.id.clone(), i);
            by_dbf.insert(c.dbf, i);
        }
        Self {
            build,
            standard_sets: Vec::new(),
            cards,
            by_id,
            by_dbf,
        }
    }

    /// Charge la base : fichier utilisateur s'il existe, sinon la copie embarquée.
    pub fn load() -> Self {
        if let Some(p) = crate::settings::data_dir().map(|d| d.join("cards.json.gz")) {
            if let Ok(bytes) = std::fs::read(&p) {
                if let Ok(db) = Self::from_gz(&bytes) {
                    return db;
                }
            }
        }
        Self::from_gz(EMBEDDED).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<&Card> {
        self.by_id.get(id).map(|&i| &self.cards[i])
    }
    pub fn by_dbf(&self, dbf: u32) -> Option<&Card> {
        self.by_dbf.get(&dbf).map(|&i| &self.cards[i])
    }
    pub fn len(&self) -> usize {
        self.cards.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter()
    }

    /// Carte jouable en Standard ? (sans liste : les 8 extensions les plus récentes + le Cœur).
    pub fn is_standard(&self, c: &Card) -> bool {
        if !self.standard_sets.is_empty() {
            let max_known = self.standard_sets.iter().copied().max().unwrap_or(0);
            return self.standard_sets.contains(&c.set) || c.set > max_known;
        }
        true
    }
}

/// Tags « race supplémentaire » (une carte peut avoir deux races) -> valeur CARDRACE.
pub fn race_from_tag(enum_id: u32) -> Option<i32> {
    Some(match enum_id {
        2522 => 23,
        2523 => 24,
        2525 => 2,
        2534 => 11,
        2536 => 14,
        2537 => 15,
        2539 => 17,
        2540 => 18,
        2542 => 20,
        2543 => 21,
        2546 => 43,
        2553 => 92,
        _ => return None,
    })
}

/// Nom d'une race de serviteur (enum CARDRACE).
pub fn race_name(race: i32, lang: Lang) -> &'static str {
    let (fr, en) = match race {
        2 => ("Draeneï", "Draenei"),
        11 => ("Mort-vivant", "Undead"),
        21 => ("Totem", "Totem"),
        14 => ("Murloc", "Murloc"),
        15 => ("Démon", "Demon"),
        17 => ("Méca", "Mech"),
        18 => ("Élémentaire", "Elemental"),
        20 => ("Bête", "Beast"),
        23 => ("Pirate", "Pirate"),
        24 => ("Dragon", "Dragon"),
        26 => ("Tout", "All"),
        43 => ("Huran", "Quilboar"),
        92 => ("Naga", "Naga"),
        _ => ("", ""),
    };
    if lang == Lang::Fr {
        fr
    } else {
        en
    }
}

/// Nom d'une école de sort (enum SPELL_SCHOOL).
pub fn school_name(school: i32, lang: Lang) -> &'static str {
    let (fr, en) = match school {
        1 => ("Arcanes", "Arcane"),
        2 => ("Feu", "Fire"),
        3 => ("Givre", "Frost"),
        4 => ("Nature", "Nature"),
        5 => ("Sacré", "Holy"),
        6 => ("Ombre", "Shadow"),
        7 => ("Gangrené", "Fel"),
        _ => ("", ""),
    };
    if lang == Lang::Fr {
        fr
    } else {
        en
    }
}

/// Noms de classes (valeurs de l'enum CLASS du jeu).
pub fn class_name(class: i32, lang: Lang) -> &'static str {
    let (fr, en) = match class {
        1 => ("Chevalier de la mort", "Death Knight"),
        2 => ("Druide", "Druid"),
        3 => ("Chasseur", "Hunter"),
        4 => ("Mage", "Mage"),
        5 => ("Paladin", "Paladin"),
        6 => ("Prêtre", "Priest"),
        7 => ("Voleur", "Rogue"),
        8 => ("Chaman", "Shaman"),
        9 => ("Démoniste", "Warlock"),
        10 => ("Guerrier", "Warrior"),
        12 => ("Neutre", "Neutral"),
        14 => ("Chasseur de démons", "Demon Hunter"),
        _ => ("Inconnue", "Unknown"),
    };
    if lang == Lang::Fr {
        fr
    } else {
        en
    }
}

/// Couleur d'accent par classe (palette maison, pas celle du jeu).
pub fn class_color(class: i32) -> [u8; 3] {
    match class {
        1 => [80, 160, 190],
        2 => [140, 100, 50],
        3 => [60, 150, 70],
        4 => [80, 110, 210],
        5 => [210, 170, 60],
        6 => [200, 200, 200],
        7 => [90, 90, 100],
        8 => [40, 90, 180],
        9 => [130, 60, 160],
        10 => [170, 50, 40],
        14 => [40, 140, 90],
        _ => [120, 120, 120],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_cleanup() {
        assert_eq!(
            clean_text("Inflige 6_|4(point,points) de dégâts."),
            "Inflige 6 points de dégâts."
        );
        assert_eq!(clean_text("Inflige 1 |4(point,points)"), "Inflige 1 point");
        assert_eq!(
            clean_text("[x]<b>Battlecry:</b> Deal $3 damage."),
            "Battlecry: Deal 3 damage."
        );
    }
}

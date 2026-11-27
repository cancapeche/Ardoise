//! OutFinder : pour une carte qui génère du hasard (« Découvrez un Dragon », « Invoque un
//! serviteur aléatoire coûtant 4 »…), retrouver l'ensemble des cartes possibles (le « pool »)
//! à partir du texte anglais de la carte. Approche générique par motifs ; les effets qui
//! dépendent de la partie (« de votre deck », « mort pendant cette partie », copies…) ne sont
//! pas des pools fixes et sont signalés comme tels.

use crate::cards::{Card, CardDb, CTYPE_HERO, CTYPE_LOCATION, CTYPE_MINION, CTYPE_SPELL, CTYPE_WEAPON};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoolSpec {
    /// Découverte (classe du joueur + neutres) plutôt que « aléatoire » (toutes classes).
    pub discover: bool,
    /// 0 = tout type
    pub ctype: i32,
    pub race: Option<i32>,
    /// écoles de sort acceptées (vide = toutes)
    pub schools: Vec<i32>,
    pub cost: Option<i32>,
    /// « coûtant (N) ou plus » / « (N) ou moins »
    pub cost_min: Option<i32>,
    pub cost_max: Option<i32>,
    /// mot-clé exigé (TAUNT, DEATHRATTLE, BATTLECRY, CHOOSE_ONE, RUSH, LIFESTEAL…)
    pub mechanic: Option<String>,
    pub legendary: bool,
    pub secret: bool,
    /// classe imposée (« sort de Mage »)
    pub class: Option<i32>,
    /// « d'une autre classe » / « d'une classe différente »
    pub other_class: bool,
    /// « de la classe de votre adversaire »
    pub opponent_class: bool,
    /// « de votre classe »
    pub own_class: bool,
    /// « du passé » : cartes hors Standard
    pub past: bool,
}

#[derive(Debug, Clone)]
pub struct Pool {
    pub spec: PoolSpec,
    /// Phrase de la carte qui a servi à déduire le pool.
    pub phrase: String,
    pub cards: Vec<String>,
}

impl Pool {
    pub fn median_cost(&self, db: &CardDb) -> Option<f32> {
        let mut c: Vec<i32> = self.cards.iter().filter_map(|id| db.get(id)).map(|c| c.cost).collect();
        if c.is_empty() {
            return None;
        }
        c.sort();
        let n = c.len();
        Some(if n % 2 == 1 { c[n / 2] as f32 } else { (c[n / 2 - 1] + c[n / 2]) as f32 / 2.0 })
    }
}

const RACES: [(&str, i32); 13] = [
    ("draenei", 2),
    ("undead", 11),
    ("totem", 21),
    ("murloc", 14),
    ("demon", 15),
    ("mech", 17),
    ("elemental", 18),
    ("beast", 20),
    ("pirate", 23),
    ("dragon", 24),
    ("quilboar", 43),
    ("naga", 92),
    ("dragons", 24),
];
const SCHOOLS: [(&str, i32); 7] = [
    ("arcane", 1),
    ("fire", 2),
    ("frost", 3),
    ("nature", 4),
    ("holy", 5),
    ("shadow", 6),
    ("fel", 7),
];
const CLASSES: [(&str, i32); 11] = [
    ("death knight", 1),
    ("druid", 2),
    ("hunter", 3),
    ("mage", 4),
    ("paladin", 5),
    ("priest", 6),
    ("rogue", 7),
    ("shaman", 8),
    ("warlock", 9),
    ("warrior", 10),
    ("demon hunter", 14),
];
const MECHANICS: [(&str, &str); 12] = [
    ("taunt", "TAUNT"),
    ("deathrattle", "DEATHRATTLE"),
    ("battlecry", "BATTLECRY"),
    ("choose one", "CHOOSE_ONE"),
    ("rush", "RUSH"),
    ("lifesteal", "LIFESTEAL"),
    ("divine shield", "DIVINE_SHIELD"),
    ("combo", "COMBO"),
    ("windfury", "WINDFURY"),
    ("stealth", "STEALTH"),
    ("charge", "CHARGE"),
    ("reborn", "REBORN"),
];

/// Ce qui n'est pas un pool fixe (dépend de la partie en cours).
const GAME_DEPENDENT: [&str; 8] = [
    "from your deck",
    "in your deck",
    "died this game",
    "copy of",
    "in your opponent's",
    "your opponent's deck",
    "from your hand",
    "you've played",
];

/// Trouve la première phrase « Découvrez … » ou « … aléatoire … » exploitable du texte.
pub fn spec_of(card: &Card) -> Option<(PoolSpec, String)> {
    let text = card.text_en.replace('\n', " ");
    for raw in text.split(['.', ';']) {
        let s = raw.trim();
        let low = s.to_lowercase();
        let discover = low.contains("discover");
        let random = low.contains("random");
        if !discover && !random {
            continue;
        }
        if GAME_DEPENDENT.iter().any(|g| low.contains(g)) {
            continue;
        }
        // « aléatoire » ne crée un pool que s'il génère une carte (et ne vise pas un personnage)
        if random && !discover {
            let creates = ["summon", "add", "get", "cast", "transform", "shuffle", "fill", "equip"]
                .iter()
                .any(|v| low.split_whitespace().any(|w| w.trim_matches(|c: char| !c.is_alphabetic()) == *v || w.starts_with(&format!("{v}s"))));
            let targets = ["enemy", "friendly", "damage", "character"].iter().any(|t| low.contains(t));
            if !creates || targets {
                continue;
            }
        }
        // ne garder que la partie après « discover » / la proposition contenant « random »
        let part = if discover {
            low.split("discover").nth(1).unwrap_or("").to_string()
        } else {
            // sans le mot-clé de la carte elle-même (« Battlecry: … », « Deathrattle: … »)
            low.rsplit(':').next().unwrap_or(&low).to_string()
        }
        .replace(['(', ')'], "");
        let mut spec = PoolSpec {
            discover,
            ..Default::default()
        };
        let words: Vec<&str> = part
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .filter(|w| !w.is_empty())
            .collect();
        let has = |w: &str| words.contains(&w);
        if has("minion") || has("minions") {
            spec.ctype = CTYPE_MINION;
        } else if has("spell") || has("spells") {
            spec.ctype = CTYPE_SPELL;
        } else if has("weapon") || has("weapons") {
            spec.ctype = CTYPE_WEAPON;
        } else if has("location") || has("locations") {
            spec.ctype = CTYPE_LOCATION;
        } else if has("secret") || has("secrets") {
            spec.ctype = CTYPE_SPELL;
            spec.secret = true;
        }
        for (n, r) in RACES {
            if has(n) || has(&format!("{n}s")) {
                spec.race = Some(r);
                spec.ctype = CTYPE_MINION;
            }
        }
        for (n, sc) in SCHOOLS {
            if words.windows(2).any(|w| w[0] == n && (w[1] == "spell" || w[1] == "spells")) {
                spec.schools.push(sc);
            } else if words.windows(4).any(|w| w[0] == n && w[1] == "and" && (w[3] == "spell" || w[3] == "spells")) {
                spec.schools.push(sc);
            }
        }
        for (n, m) in MECHANICS {
            if part.contains(n) {
                spec.mechanic = Some(m.to_string());
                break;
            }
        }
        if has("legendary") {
            spec.legendary = true;
        }
        // « 4-cost », « (4)-cost », « that costs (3) »
        for w in &words {
            if let Some(n) = w.strip_suffix("-cost") {
                if let Ok(v) = n.parse::<i32>() {
                    spec.cost = Some(v);
                }
            }
        }
        if spec.cost.is_none() {
            if let Some(i) = words.iter().position(|w| *w == "costs") {
                if let Some(v) = words.get(i + 1).and_then(|w| w.parse::<i32>().ok()) {
                    if part.contains(&format!("{v} or more")) {
                        spec.cost_min = Some(v);
                    } else if part.contains(&format!("{v} or less")) {
                        spec.cost_max = Some(v);
                    } else {
                        spec.cost = Some(v);
                    }
                }
            }
        }
        if part.contains("another class") || part.contains("different class") {
            spec.other_class = true;
        }
        if part.contains("opponent's class") {
            spec.opponent_class = true;
        }
        if part.contains("your class") {
            spec.own_class = true;
        }
        if part.contains("from the past") {
            spec.past = true;
        }
        for (n, c) in CLASSES {
            if part.contains(&format!("{n} card"))
                || part.contains(&format!("{n} spell"))
                || part.contains(&format!("{n} minion"))
                || part.contains(&format!("a {n}"))
            {
                spec.class = Some(c);
            }
        }
        // rien d'exploitable (ex. « deal damage to a random enemy »)
        let typed = spec.ctype != 0 || part.contains(" card");
        if !typed {
            continue;
        }
        if random && !discover && spec.ctype == 0 && spec.class.is_none() && !spec.other_class && !spec.opponent_class {
            continue;
        }
        return Some((spec, raw.trim().to_string()));
    }
    None
}

/// Cartes possibles. `my_class` : classe du joueur (Découverte) ; `opp_class` : classe adverse ;
/// `standard` : se limiter aux extensions Standard.
pub fn pool(card: &Card, db: &CardDb, my_class: i32, opp_class: i32, standard: bool) -> Option<Pool> {
    let (spec, phrase) = spec_of(card)?;
    let mut cards: Vec<&Card> = db
        .iter()
        .filter(|c| c.collectible && c.ctype != CTYPE_HERO && c.id != card.id)
        .filter(|c| if spec.past { !db.is_standard(c) } else { !standard || db.is_standard(c) })
        .filter(|c| spec.ctype == 0 || c.ctype == spec.ctype)
        .filter(|c| spec.race.map(|r| c.races.contains(&r) || c.races.contains(&26)).unwrap_or(true))
        .filter(|c| spec.schools.is_empty() || spec.schools.contains(&c.school))
        .filter(|c| spec.cost.map(|v| c.cost == v).unwrap_or(true))
        .filter(|c| spec.cost_min.map(|v| c.cost >= v).unwrap_or(true))
        .filter(|c| spec.cost_max.map(|v| c.cost <= v).unwrap_or(true))
        .filter(|c| spec.mechanic.as_deref().map(|m| c.has(m)).unwrap_or(true))
        .filter(|c| !spec.legendary || c.is_legendary())
        .filter(|c| !spec.secret || c.secret)
        .collect();
    if let Some(cl) = spec.class {
        cards.retain(|c| c.class == cl);
    } else if spec.own_class && my_class != 0 {
        cards.retain(|c| c.class == my_class);
    } else if spec.opponent_class && opp_class != 0 {
        cards.retain(|c| c.class == opp_class);
    } else if spec.other_class {
        cards.retain(|c| c.class != my_class && c.class != 12 && c.class != 0);
    } else if spec.discover && my_class != 0 {
        // Découverte : cartes de ta classe + neutres
        cards.retain(|c| c.class == my_class || c.class == 12 || c.class == 0);
    }
    let mut ids: Vec<String> = cards.iter().map(|c| c.id.clone()).collect();
    ids.sort_by(|a, b| {
        let (ca, cb) = (db.get(a), db.get(b));
        let k = |c: Option<&Card>| c.map(|c| (c.cost, c.name_en.clone())).unwrap_or_default();
        k(ca).cmp(&k(cb))
    });
    ids.dedup_by(|a, b| db.get(a).map(|c| &c.name_en) == db.get(b).map(|c| &c.name_en));
    Some(Pool { spec, phrase, cards: ids })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, text: &str) -> Card {
        Card {
            id: id.into(),
            text_en: text.into(),
            collectible: true,
            ..Default::default()
        }
    }

    #[test]
    fn parses_common_phrasings() {
        let s = spec_of(&card("a", "Battlecry: Discover a Dragon.")).unwrap().0;
        assert!(s.discover && s.race == Some(24) && s.ctype == CTYPE_MINION);
        let s = spec_of(&card("b", "Summon a random 4-Cost minion.")).unwrap().0;
        assert!(!s.discover && s.cost == Some(4) && s.ctype == CTYPE_MINION);
        let s = spec_of(&card("c", "Discover a Fire spell.")).unwrap().0;
        assert_eq!(s.schools, vec![2]);
        let s = spec_of(&card("i", "Battlecry: Add 2 random Mage spells to your hand.")).unwrap().0;
        assert_eq!((s.class, s.mechanic.clone()), (Some(4), None));
        let s = spec_of(&card("j", "Deathrattle: Get a random Holy and Shadow spell.")).unwrap().0;
        assert_eq!(s.schools.len(), 2);
        let s = spec_of(&card("d", "Add a random Mage spell to your hand.")).unwrap().0;
        assert_eq!((s.class, s.ctype), (Some(4), CTYPE_SPELL));
        let s = spec_of(&card("e", "Discover a Taunt minion.")).unwrap().0;
        assert_eq!(s.mechanic.as_deref(), Some("TAUNT"));
        let s = spec_of(&card("f", "Discover a spell from another class.")).unwrap().0;
        assert!(s.other_class);
        assert!(spec_of(&card("g", "Discover a card from your deck.")).is_none());
        assert!(spec_of(&card("h", "Deal 3 damage to a random enemy minion.")).is_none());
    }

    #[test]
    fn builds_pool_from_db() {
        let mk = |id: &str, class: i32, cost: i32, races: Vec<i32>| Card {
            id: id.into(),
            name_en: id.into(),
            class,
            cost,
            races,
            ctype: CTYPE_MINION,
            collectible: true,
            ..Default::default()
        };
        let src = card("SRC", "Battlecry: Discover a Dragon.");
        let db = CardDb::from_cards(
            "1".into(),
            vec![
                src.clone(),
                mk("D1", 12, 4, vec![24]),
                mk("D2", 4, 5, vec![24]),
                mk("D3", 9, 2, vec![24]),
                mk("B1", 12, 1, vec![20]),
            ],
        );
        let p = pool(&src, &db, 4, 0, false).unwrap();
        assert_eq!(p.cards, vec!["D1".to_string(), "D2".to_string()]);
        assert_eq!(p.median_cost(&db), Some(4.5));
    }
}

#[cfg(test)]
mod real_db {
    #[test]
    #[ignore]
    fn survey() {
        let db = crate::cards::CardDb::load();
        let mut n = 0;
        for c in db.iter().filter(|c| c.collectible && db.is_standard(c)) {
            if let Some(p) = super::pool(c, &db, 9, 4, true) {
                n += 1;
                if n % 7 == 0 {
                    println!("{:<34} | {:<55} | {} cartes", c.name_en, p.phrase.chars().take(55).collect::<String>(), p.cards.len());
                }
            }
        }
        println!("{n} cartes Standard avec un pool");
    }
}

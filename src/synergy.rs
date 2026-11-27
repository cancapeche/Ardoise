//! Cartes du deck à surligner quand on survole une carte.
//!
//! Étudié sur HDT 1.59.7 avec REA (`RelatedCardsSystem.ICardWithHighlight`) : HDT ne surligne
//! rien par défaut. Seules ~1 350 cartes écrites à la main ont une règle `ShouldHighlight`
//! (ex. Arcanologue : `card.GetTag(SECRET)` → surligne les Secrets du deck). Ardoise n'a pas
//! cette liste : on lit le texte anglais de la carte survolée et on ne retient que les
//! références explicites à des cartes du deck (« Draw a Dragon », « Your Fire spells cost »,
//! « After you cast a Holy spell », « Summon a Taunt minion from your deck »…). Plus de
//! « même race » ou « même école » implicite : c'est ce qui surlignait des cartes sans rapport.

use crate::cards::{race_name, school_name, Card, Lang, CTYPE_LOCATION, CTYPE_WEAPON};

/// Ce que vise une phrase de la carte survolée.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Target {
    pub race: Option<i32>,
    pub school: Option<i32>,
    /// 4 serviteur, 5 sort, 7 arme, 39 lieu.
    pub ctype: Option<i32>,
    pub mechanic: Option<&'static str>,
    pub secret: bool,
    pub legendary: bool,
    pub cost: Option<(i32, std::cmp::Ordering)>,
}

impl Target {
    fn is_empty(&self) -> bool {
        *self == Target::default()
    }

    pub fn matches(&self, c: &Card) -> bool {
        if let Some(r) = self.race {
            if !(c.races.contains(&r) || c.races.contains(&26)) {
                return false;
            }
        }
        if let Some(s) = self.school {
            if c.school != s {
                return false;
            }
        }
        if let Some(t) = self.ctype {
            if c.ctype != t {
                return false;
            }
        }
        if let Some(m) = self.mechanic {
            if !c.has(m) {
                return false;
            }
        }
        if self.secret && !c.secret {
            return false;
        }
        if self.legendary && !c.is_legendary() {
            return false;
        }
        if let Some((n, ord)) = self.cost {
            match ord {
                std::cmp::Ordering::Equal if c.cost != n => return false,
                std::cmp::Ordering::Less if c.cost > n => return false,
                std::cmp::Ordering::Greater if c.cost < n => return false,
                _ => {}
            }
        }
        true
    }
}

const RACES: [i32; 12] = [2, 11, 21, 14, 15, 17, 18, 20, 23, 24, 43, 92];
const SCHOOLS: [i32; 7] = [1, 2, 3, 4, 5, 6, 7];

/// Mots-clés reconnus dans une phrase → mécanique de la carte visée.
const KEYWORDS: [(&str, &str); 10] = [
    ("taunt", "TAUNT"),
    ("deathrattle", "DEATHRATTLE"),
    ("battlecry", "BATTLECRY"),
    ("rush", "RUSH"),
    ("charge", "CHARGE"),
    ("divine shield", "DIVINE_SHIELD"),
    ("lifesteal", "LIFESTEAL"),
    ("spell damage", "SPELLPOWER"),
    ("combo", "COMBO"),
    ("overload", "OVERLOAD"),
];

/// Lit le groupe nominal d'une phrase (« a 3-Cost Fire spell », « Dragons », « Taunt minion »).
fn parse_phrase(p: &str) -> Target {
    let p = p.trim().to_lowercase();
    let words: Vec<&str> = p
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '(' || c == ')'))
        .filter(|w| !w.is_empty())
        .collect();
    let has = |w: &str| words.iter().any(|x| x.trim_end_matches('s') == w || *x == w);
    let mut t = Target::default();
    for r in RACES {
        let n = race_name(r, Lang::En).to_lowercase();
        if has(&n) || (n == "undead" && has("undead")) {
            t.race = Some(r);
        }
    }
    for s in SCHOOLS {
        let n = school_name(s, Lang::En).to_lowercase();
        if has(&n) && (has("spell") || has("spells")) {
            t.school = Some(s);
        }
    }
    if has("spell") {
        t.ctype = Some(crate::cards::CTYPE_SPELL);
    } else if has("minion") {
        t.ctype = Some(crate::cards::CTYPE_MINION);
    } else if has("weapon") {
        t.ctype = Some(CTYPE_WEAPON);
    } else if has("location") {
        t.ctype = Some(CTYPE_LOCATION);
    }
    if has("secret") {
        t.secret = true;
    }
    if has("legendary") {
        t.legendary = true;
    }
    for (kw, m) in KEYWORDS {
        if p.contains(kw) {
            t.mechanic = Some(m);
            break;
        }
    }
    // « 3-Cost », « costs (3) or less »
    for w in &words {
        if let Some(n) = w.strip_suffix("-cost").and_then(|n| n.parse::<i32>().ok()) {
            t.cost = Some((n, std::cmp::Ordering::Equal));
        }
    }
    if let Some(i) = p.find("cost") {
        let rest = &p[i..];
        let num: String = rest
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num.parse::<i32>() {
            if rest.contains("or less") {
                t.cost = Some((n, std::cmp::Ordering::Less));
            } else if rest.contains("or more") {
                t.cost = Some((n, std::cmp::Ordering::Greater));
            }
        }
    }
    t
}

/// Phrases de la carte qui parlent de cartes du deck. Chaque déclencheur ouvre un groupe
/// nominal lu jusqu'à la ponctuation.
fn phrases(text: &str) -> Vec<String> {
    let t = text.to_lowercase().replace(['\n', '&'], " ");
    let mut out = Vec::new();
    // déclencheur, mot de fin facultatif (le groupe s'arrête avant)
    const TRIGGERS: [&str; 14] = [
        "draw a ",
        "draw an ",
        "draw two ",
        "draw three ",
        "draw 2 ",
        "draw 3 ",
        "draw the ",
        "your ",
        "whenever you play a",
        "whenever you cast a",
        "after you play a",
        "after you cast a",
        "if you're holding a",
        "for each ",
    ];
    for trig in TRIGGERS {
        let mut start = 0;
        while let Some(i) = t[start..].find(trig) {
            let from = start + i + trig.len();
            let rest = &t[from..];
            let end = rest
                .find(['.', ',', ';', ':', '!'])
                .unwrap_or(rest.len());
            let mut ph = rest[..end].to_string();
            // « Your Dragons cost (1) less » : le groupe s'arrête au verbe
            if trig == "your " {
                match ph.find(" cost") {
                    Some(v) => ph.truncate(v),
                    None => {
                        start = from;
                        continue;
                    }
                }
                // « your deck », « your hand », « your hero »… : pas une catégorie de carte
                if ph.split_whitespace().count() > 3 || ph.contains(" into ") {
                    start = from;
                    continue;
                }
            }
            if trig == "for each " && !(ph.contains("in your deck") || ph.contains("in your hand")) {
                start = from;
                continue;
            }
            // « After you play a minion » : trop large, il faut une précision (race, mot-clé…)
            if trig.starts_with("whenever") || trig.starts_with("after") {
                let generic = ["minion", "card", "spell"].contains(&ph.trim());
                if generic && !trig.contains("cast") {
                    start = from;
                    continue;
                }
            }
            out.push(ph);
            start = from;
        }
    }
    // « … from your deck » : on remonte au verbe (« Summon a Taunt minion from your deck »)
    let mut start = 0;
    while let Some(i) = t[start..].find("from your deck") {
        let at = start + i;
        let before = &t[..at];
        let from = before
            .rfind(['.', ',', ';', ':'])
            .map(|j| j + 1)
            .unwrap_or(0);
        out.push(before[from..].to_string());
        start = at + 1;
    }
    out
}

/// Cibles explicites d'une carte (vide : rien à surligner).
pub fn targets(card: &Card) -> Vec<Target> {
    let mut v: Vec<Target> = phrases(&card.text_en)
        .iter()
        .map(|p| parse_phrase(p))
        .filter(|t| !t.is_empty())
        // une seule contrainte de coût ne suffit pas (« your cards cost (1) less »)
        .filter(|t| {
            t.race.is_some()
                || t.school.is_some()
                || t.ctype.is_some()
                || t.mechanic.is_some()
                || t.secret
                || t.legendary
        })
        .collect();
    v.dedup();
    v
}

/// La carte `other` (du deck) doit-elle être surlignée quand on survole `hovered` ?
pub fn highlights(hovered: &Card, other: &Card) -> bool {
    hovered.id != other.id && targets(hovered).iter().any(|t| t.matches(other))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::CardDb;

    fn card(text: &str) -> Card {
        Card {
            id: "X".into(),
            text_en: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn explicit_references_only() {
        let db = CardDb::load();
        let find = |name: &str| db.iter().find(|c| c.name_en == name && c.collectible).cloned();
        // pas de règle : « Draw a card. » ne surligne rien
        assert!(targets(&card("Draw a card.")).is_empty());
        // Draw a Secret
        let t = targets(&card("Battlecry: Draw a Secret from your deck."));
        assert!(t.iter().any(|t| t.secret));
        // Your Dragons cost (1) less
        let t = targets(&card("Your Dragons cost (1) less."));
        assert_eq!(t[0].race, Some(24));
        // Fire spell
        let t = targets(&card("After you cast a Fire spell, deal 1 damage."));
        assert_eq!(t[0].school, Some(2));
        if let (Some(a), Some(b)) = (find("Arcanologist"), find("Counterspell")) {
            assert!(highlights(&a, &b));
        }
        if let (Some(a), Some(b)) = (find("Arcanologist"), find("Fireball")) {
            assert!(!highlights(&a, &b));
        }
    }
}

#[cfg(test)]
mod survey {
    #[test]
    #[ignore]
    fn print_targets() {
        let db = crate::cards::CardDb::load();
        let mut n = 0;
        let mut with = 0;
        for c in db.iter().filter(|c| c.collectible && db.is_standard(c)) {
            n += 1;
            let t = super::targets(c);
            if !t.is_empty() {
                with += 1;
                if with % 12 == 0 {
                    println!("{} | {} | {:?}", c.name_en, c.text_en, t);
                }
            }
        }
        println!("{with}/{n}");
    }
}

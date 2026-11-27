//! Decks adverses : regroupement des decks rencontrés en archétypes et versions, et
//! prédiction du deck de l'adversaire en cours de partie.
//!
//! Chaque partie enregistrée garde les cartes **du deck de départ** de l'adversaire qu'on a vues
//! (jouées, révélées, brûlées) — les cartes créées en cours de partie sont exclues. Une partie ne
//! montre qu'une partie de son deck, on regroupe donc par recouvrement :
//! - une **version** (V1, V2…) réunit les parties dont presque toutes les cartes vues y figurent ;
//! - un **archétype** (« Guerrier Pirates ») réunit des versions qui se ressemblent nettement.
//!
//! En partie, la version la plus compatible avec les cartes déjà vues est affichée ; dès qu'une
//! carte du deck de départ la contredit, la prédiction bascule sur une autre version.

use std::collections::{BTreeMap, HashMap};

use crate::cards::{class_name, race_name, school_name, CardDb, Lang};

/// Part des cartes vues d'une partie qui doivent figurer dans une version pour s'y rattacher.
const VERSION_MATCH: f32 = 0.75;
/// Seuil plus lâche pour rattacher une nouvelle version à un archétype existant.
const ARCHETYPE_MATCH: f32 = 0.4;
/// Nombre minimum de cartes vues pour qu'une partie serve au regroupement.
const MIN_CARDS: u32 = 3;

/// Cartes vues chez l'adversaire dans une partie.
#[derive(Debug, Clone, Default)]
pub struct OppGame {
    pub class: i32,
    pub format: String,
    /// card_id -> exemplaires vus
    pub cards: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Version {
    pub number: usize,
    pub games: u32,
    /// card_id -> (parties où la carte a été vue, exemplaires max vus)
    pub cards: BTreeMap<String, (u32, u32)>,
}

impl Version {
    fn coverage(&self, seen: &BTreeMap<String, u32>) -> (u32, u32) {
        let mut matched = 0;
        let mut total = 0;
        for (c, n) in seen {
            total += n;
            if let Some((_, max)) = self.cards.get(c) {
                matched += (*n).min((*max).max(1));
            }
        }
        (matched, total)
    }

    fn add(&mut self, g: &OppGame) {
        self.games += 1;
        for (c, n) in &g.cards {
            let e = self.cards.entry(c.clone()).or_insert((0, 0));
            e.0 += 1;
            e.1 = e.1.max(*n);
        }
    }

    /// Liste estimée : (card_id, exemplaires), les cartes les plus souvent vues d'abord.
    pub fn deck(&self) -> Vec<(String, u32, u32)> {
        let mut v: Vec<(String, u32, u32)> = self
            .cards
            .iter()
            .map(|(c, (g, n))| (c.clone(), *n, *g))
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        v
    }
}

#[derive(Debug, Clone, Default)]
pub struct Archetype {
    pub class: i32,
    pub format: String,
    pub name: String,
    pub versions: Vec<Version>,
}

impl Archetype {
    fn union(&self) -> Version {
        let mut u = Version::default();
        for v in &self.versions {
            u.games += v.games;
            for (c, (g, n)) in &v.cards {
                let e = u.cards.entry(c.clone()).or_insert((0, 0));
                e.0 += g;
                e.1 = e.1.max(*n);
            }
        }
        u
    }

    pub fn games(&self) -> u32 {
        self.versions.iter().map(|v| v.games).sum()
    }
}

/// Regroupe les parties (dans l'ordre chronologique) en archétypes et versions.
pub fn build(games: &[OppGame], db: &CardDb, lang: Lang) -> Vec<Archetype> {
    let mut archs: Vec<Archetype> = Vec::new();
    for g in games {
        if g.class == 0 || g.class == 12 || g.cards.values().sum::<u32>() < MIN_CARDS {
            continue;
        }
        // meilleure version existante
        let mut best: Option<(usize, usize, f32)> = None;
        for (ai, a) in archs.iter().enumerate() {
            if a.class != g.class || a.format != g.format {
                continue;
            }
            for (vi, v) in a.versions.iter().enumerate() {
                let (m, t) = v.coverage(&g.cards);
                let r = m as f32 / t.max(1) as f32;
                if best.map(|b| r > b.2).unwrap_or(true) {
                    best = Some((ai, vi, r));
                }
            }
        }
        match best {
            Some((ai, vi, r)) if r >= VERSION_MATCH => archs[ai].versions[vi].add(g),
            _ => {
                // archétype le plus proche
                let mut best_a: Option<(usize, f32)> = None;
                for (ai, a) in archs.iter().enumerate() {
                    if a.class != g.class || a.format != g.format {
                        continue;
                    }
                    let (m, t) = a.union().coverage(&g.cards);
                    let r = m as f32 / t.max(1) as f32;
                    if best_a.map(|b| r > b.1).unwrap_or(true) {
                        best_a = Some((ai, r));
                    }
                }
                let mut v = Version::default();
                v.add(g);
                match best_a {
                    Some((ai, r)) if r >= ARCHETYPE_MATCH => {
                        v.number = archs[ai].versions.len() + 1;
                        archs[ai].versions.push(v);
                    }
                    _ => {
                        v.number = 1;
                        archs.push(Archetype {
                            class: g.class,
                            format: g.format.clone(),
                            name: String::new(),
                            versions: vec![v],
                        });
                    }
                }
            }
        }
    }
    // Noms
    let mut used: HashMap<String, u32> = HashMap::new();
    for a in archs.iter_mut() {
        let base = format!(
            "{} {}",
            class_name(a.class, lang),
            theme(&a.union(), db, lang)
        );
        let n = used.entry(base.clone()).or_default();
        *n += 1;
        a.name = if *n > 1 {
            format!("{base} ({n})")
        } else {
            base
        };
    }
    archs
}

fn plural(word: &str) -> String {
    match word {
        "Méca" => "Mécas".into(),
        "Mort-vivant" => "Morts-vivants".into(),
        "Huran" => "Hurans".into(),
        "Draeneï" => "Draeneïs".into(),
        w if w.ends_with('s') || w.ends_with('x') => w.to_string(),
        w => format!("{w}s"),
    }
}

/// Thème dominant d'un ensemble de cartes : race, école de sort ou mot-clé, sinon la carte
/// la plus vue.
fn theme(v: &Version, db: &CardDb, lang: Lang) -> String {
    let mut races: HashMap<i32, u32> = HashMap::new();
    let mut schools: HashMap<i32, u32> = HashMap::new();
    let mut mechs: HashMap<String, u32> = HashMap::new();
    for (c, (g, _)) in &v.cards {
        let Some(card) = db.get(c) else { continue };
        for r in &card.races {
            if *r != 26 {
                *races.entry(*r).or_default() += g;
            }
        }
        if card.school != 0 {
            *schools.entry(card.school).or_default() += g;
        }
        for m in &card.mechanics {
            *mechs.entry(m.clone()).or_default() += g;
        }
    }
    let top = |m: &HashMap<i32, u32>| {
        m.iter()
            .max_by_key(|x| (*x.1, -*x.0))
            .map(|(k, v)| (*k, *v))
    };
    let race = top(&races);
    let school = top(&schools);
    let threshold = (v.games * 2).max(3);
    if let Some((r, n)) = race {
        if n >= threshold && school.map(|s| n >= s.1).unwrap_or(true) {
            let name = race_name(r, lang);
            if !name.is_empty() {
                return plural(name);
            }
        }
    }
    if let Some((sc, n)) = school {
        if n >= threshold {
            let name = school_name(sc, lang);
            if !name.is_empty() {
                return name.to_string();
            }
        }
    }
    let mech_label = |m: &str| -> Option<&'static str> {
        Some(match m {
            "DEATHRATTLE" => "Râle d'agonie",
            "SECRET" => "Secrets",
            "OVERLOAD" => "Surcharge",
            "DISCOVER" => "Découverte",
            "TAUNT" => "Provocation",
            "COMBO" => "Combo",
            "SPELLPOWER" => "Dégâts des sorts",
            "QUEST" => "Quête",
            "EXCAVATE" => "Excavation",
            "IMBUE" => "Imprégnation",
            "KINDRED" => "Affinité",
            "STARSHIP_PIECE" => "Vaisseau",
            "RUSH" => "Ruée",
            "LIFESTEAL" => "Vol de vie",
            "DIVINE_SHIELD" => "Bouclier divin",
            _ => return None,
        })
    };
    if let Some((m, n)) = mechs
        .iter()
        .filter(|(m, _)| mech_label(m).is_some() && m.as_str() != "BATTLECRY")
        .max_by_key(|x| (*x.1, x.0.clone()))
    {
        if *n >= threshold {
            return mech_label(m).unwrap().to_string();
        }
    }
    // carte la plus vue
    v.cards
        .iter()
        .max_by_key(|(c, (g, _))| (*g, std::cmp::Reverse((*c).clone())))
        .and_then(|(c, _)| db.get(c))
        .map(|c| format!("« {} »", c.name(lang)))
        .unwrap_or_else(|| "?".into())
}

/// Deck probable de l'adversaire.
#[derive(Debug, Clone)]
pub struct Prediction {
    pub archetype: String,
    pub version: usize,
    /// Nombre de parties de cette version.
    pub games: u32,
    /// Cartes vues qui correspondent / cartes vues.
    pub matched: u32,
    pub seen: u32,
    /// (card_id, exemplaires estimés, parties où vue)
    pub deck: Vec<(String, u32, u32)>,
}

impl Prediction {
    pub fn label(&self) -> String {
        format!("{} V{}", self.archetype, self.version)
    }
}

/// Version la plus compatible avec les cartes déjà vues (même classe, même format de
/// préférence). `None` si rien ne correspond.
pub fn predict(
    archs: &[Archetype],
    class: i32,
    format: &str,
    seen: &BTreeMap<String, u32>,
) -> Option<Prediction> {
    let total: u32 = seen.values().sum();
    let mut best: Option<(f32, &Archetype, &Version, u32)> = None;
    for pass_same_format in [true, false] {
        for a in archs.iter().filter(|a| a.class == class) {
            if pass_same_format && a.format != format {
                continue;
            }
            for v in &a.versions {
                let (m, _) = v.coverage(seen);
                // Recouvrement (lissé), puis fréquence de la version pour départager.
                let score =
                    (m as f32 + 1.0) / (total as f32 + 2.0) + 0.01 * (v.games as f32).ln_1p();
                if best.map(|b| score > b.0).unwrap_or(true) {
                    best = Some((score, a, v, m));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    let (_, a, v, m) = best?;
    // Trop de cartes contredisent toutes les versions connues : on ne propose rien.
    if total >= 4 && (m as f32) < total as f32 * 0.5 {
        return None;
    }
    Some(Prediction {
        archetype: a.name.clone(),
        version: v.number,
        games: v.games,
        matched: m,
        seen: total,
        deck: v.deck(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(class: i32, cards: &[(&str, u32)]) -> OppGame {
        OppGame {
            class,
            format: "FT_STANDARD".into(),
            cards: cards.iter().map(|(c, n)| (c.to_string(), *n)).collect(),
        }
    }

    #[test]
    fn clusters_and_switches_version() {
        let db = CardDb::default();
        let games = vec![
            g(10, &[("A", 2), ("B", 1), ("C", 1), ("D", 1)]),
            g(10, &[("A", 1), ("B", 2), ("C", 1)]),
            // même base, mais E/F au lieu de C/D : nouvelle version du même archétype
            g(10, &[("A", 1), ("B", 1), ("E", 1), ("F", 2)]),
            // autre deck guerrier sans rapport
            g(10, &[("X", 1), ("Y", 1), ("Z", 2)]),
            // peu de cartes vues : ignorée
            g(10, &[("A", 1)]),
        ];
        let archs = build(&games, &db, Lang::Fr);
        assert_eq!(archs.len(), 2);
        assert_eq!(archs[0].versions.len(), 2);
        assert_eq!(archs[0].versions[0].games, 2);

        // Début de partie : rien vu -> version la plus jouée
        let p = predict(&archs, 10, "FT_STANDARD", &BTreeMap::new()).unwrap();
        assert_eq!(p.version, 1);
        // A et C vus : V1
        let seen: BTreeMap<String, u32> = [("A".to_string(), 1), ("C".to_string(), 1)].into();
        let p = predict(&archs, 10, "FT_STANDARD", &seen).unwrap();
        assert_eq!((p.archetype.clone(), p.version), (archs[0].name.clone(), 1));
        // F apparaît : bascule sur V2
        let seen: BTreeMap<String, u32> = [
            ("A".to_string(), 1),
            ("F".to_string(), 1),
            ("E".to_string(), 1),
        ]
        .into();
        let p = predict(&archs, 10, "FT_STANDARD", &seen).unwrap();
        assert_eq!(p.version, 2);
        // Cartes de l'autre deck : autre archétype
        let seen: BTreeMap<String, u32> = [("X".to_string(), 1), ("Z".to_string(), 1)].into();
        let p = predict(&archs, 10, "FT_STANDARD", &seen).unwrap();
        assert_eq!(p.archetype, archs[1].name);
        // Rien de connu
        let seen: BTreeMap<String, u32> = [
            ("Q".to_string(), 1),
            ("R".to_string(), 1),
            ("S".to_string(), 1),
            ("T".to_string(), 1),
        ]
        .into();
        assert!(predict(&archs, 10, "FT_STANDARD", &seen).is_none());
    }
}

//! Filtres de l'historique et statistiques calculées en mémoire (onglets Historique et
//! Statistiques) : période, mode, résultat, ordre, tours, classe, adversaire, version de deck ;
//! parties à ignorer ; winrate dans le temps ; meilleurs / pires matchups ; versions de deck.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, NaiveDate};

use crate::cards::CardDb;
use crate::db::{GameRecord, Stat};
use crate::tracker::Deck;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    All,
    Days7,
    Days30,
    /// Saison en cours (une saison classée = un mois civil).
    Season,
    PrevSeason,
    Custom,
}

impl Period {
    pub const ALL: [Period; 6] = [
        Period::All,
        Period::Days7,
        Period::Days30,
        Period::Season,
        Period::PrevSeason,
        Period::Custom,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Period::All => "Tout",
            Period::Days7 => "7 derniers jours",
            Period::Days30 => "30 derniers jours",
            Period::Season => "Saison en cours",
            Period::PrevSeason => "Saison précédente",
            Period::Custom => "Dates…",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeF {
    #[default]
    All,
    Ranked,
    Casual,
    Arena,
    Battlegrounds,
    Other,
}

impl ModeF {
    pub const ALL: [ModeF; 6] = [
        ModeF::All,
        ModeF::Ranked,
        ModeF::Casual,
        ModeF::Arena,
        ModeF::Battlegrounds,
        ModeF::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ModeF::All => "Tous les modes",
            ModeF::Ranked => "Classé",
            ModeF::Casual => "Libre",
            ModeF::Arena => "Arène",
            ModeF::Battlegrounds => "Champs de bataille",
            ModeF::Other => "Autres",
        }
    }
    fn matches(self, game_type: &str) -> bool {
        let arena = game_type.starts_with("GT_ARENA") || game_type.contains("UNDERGROUND");
        let bg = game_type.starts_with("GT_BATTLEGROUNDS");
        match self {
            ModeF::All => true,
            ModeF::Ranked => game_type == "GT_RANKED",
            ModeF::Casual => game_type == "GT_CASUAL",
            ModeF::Arena => arena,
            ModeF::Battlegrounds => bg,
            ModeF::Other => !arena && !bg && game_type != "GT_RANKED" && game_type != "GT_CASUAL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormatF {
    #[default]
    All,
    Standard,
    Wild,
    Twist,
}

impl FormatF {
    pub const ALL: [FormatF; 4] = [FormatF::All, FormatF::Standard, FormatF::Wild, FormatF::Twist];
    pub fn label(self) -> &'static str {
        match self {
            FormatF::All => "Tous formats",
            FormatF::Standard => "Standard",
            FormatF::Wild => "Libre (Wild)",
            FormatF::Twist => "Twist",
        }
    }
    fn matches(self, f: &str) -> bool {
        match self {
            FormatF::All => true,
            FormatF::Standard => f == "FT_STANDARD",
            FormatF::Wild => f == "FT_WILD",
            FormatF::Twist => f == "FT_TWIST",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub deck: Option<String>,
    pub period: Period,
    /// AAAA-MM-JJ (période « Dates… »)
    pub from: String,
    pub to: String,
    pub mode: ModeF,
    pub format: FormatF,
    /// None = tous ; Some(true) = victoires ; Some(false) = défaites
    pub won: Option<bool>,
    /// None = tous ; Some(true) = en commençant ; Some(false) = avec la pièce
    pub first: Option<bool>,
    pub turns_min: u32,
    /// 0 = pas de maximum
    pub turns_max: u32,
    /// 0 = toutes les classes
    pub opp_class: i32,
    /// texte contenu dans le pseudo adverse (insensible à la casse)
    pub opponent: String,
    /// code de deck exact (une version)
    pub version: Option<String>,
}

pub fn game_date(g: &GameRecord) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(g.played_at.get(..10)?, "%Y-%m-%d").ok()
}

fn month_start(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

fn prev_month_start(d: NaiveDate) -> NaiveDate {
    let m = month_start(d);
    let (y, mo) = if m.month() == 1 { (m.year() - 1, 12) } else { (m.year(), m.month() - 1) };
    NaiveDate::from_ymd_opt(y, mo, 1).unwrap_or(m)
}

impl Filter {
    pub fn is_default(&self) -> bool {
        Filter {
            deck: self.deck.clone(),
            ..Default::default()
        } == *self
    }

    pub fn matches(&self, g: &GameRecord, today: NaiveDate) -> bool {
        if let Some(d) = &self.deck {
            if &g.deck_name != d {
                return false;
            }
        }
        if let Some(v) = &self.version {
            if &g.deck_code != v {
                return false;
            }
        }
        if self.period != Period::All {
            let Some(d) = game_date(g) else { return false };
            let ok = match self.period {
                Period::All => true,
                Period::Days7 => (today - d).num_days() < 7,
                Period::Days30 => (today - d).num_days() < 30,
                Period::Season => d >= month_start(today),
                Period::PrevSeason => d >= prev_month_start(today) && d < month_start(today),
                Period::Custom => {
                    let from = NaiveDate::parse_from_str(self.from.trim(), "%Y-%m-%d").ok();
                    let to = NaiveDate::parse_from_str(self.to.trim(), "%Y-%m-%d").ok();
                    from.map(|f| d >= f).unwrap_or(true) && to.map(|t| d <= t).unwrap_or(true)
                }
            };
            if !ok {
                return false;
            }
        }
        if !self.mode.matches(&g.game_type) || !self.format.matches(&g.format) {
            return false;
        }
        if let Some(w) = self.won {
            if (g.result == "Victoire") != w {
                return false;
            }
        }
        if let Some(f) = self.first {
            if g.went_first != f {
                return false;
            }
        }
        if g.turns < self.turns_min || (self.turns_max > 0 && g.turns > self.turns_max) {
            return false;
        }
        if self.opp_class != 0 && g.opponent_class != self.opp_class {
            return false;
        }
        let q = self.opponent.trim().to_lowercase();
        if !q.is_empty() && !g.opponent_name.to_lowercase().contains(&q) {
            return false;
        }
        true
    }
}

/// Parties à ne pas compter : 0 tour joué, ou deck joué différent du deck enregistré.
#[derive(Debug, Clone, Default)]
pub struct Exclusions {
    pub zero_turns: bool,
    pub wrong_deck: bool,
    /// Clés des parties dont le deck ne correspond pas (voir `wrong_deck_games`).
    pub mismatched: HashSet<String>,
}

impl Exclusions {
    pub fn reason(&self, g: &GameRecord) -> Option<&'static str> {
        if self.zero_turns && g.turns == 0 {
            return Some("0 tour");
        }
        if self.wrong_deck && self.mismatched.contains(&g.key) {
            return Some("autre deck");
        }
        None
    }
}

/// Parties où au moins 3 cartes de départ révélées ne font pas partie du deck enregistré
/// (deck changé sans être réimporté, mauvaise détection…). `cards` : clé -> cartes de départ vues.
pub fn wrong_deck_games(
    games: &[GameRecord],
    cards: &HashMap<String, Vec<String>>,
    db: &CardDb,
) -> HashSet<String> {
    let mut decoded: HashMap<&str, Option<HashSet<String>>> = HashMap::new();
    let mut out = HashSet::new();
    for g in games {
        if g.deck_code.is_empty() {
            continue;
        }
        let set = decoded
            .entry(g.deck_code.as_str())
            .or_insert_with(|| {
                Deck::from_code("", &g.deck_code, db).ok().map(|d| {
                    let mut s: HashSet<String> = d.cards.iter().map(|c| c.0.clone()).collect();
                    for (_, side) in &d.sideboards {
                        s.extend(side.iter().map(|c| c.0.clone()));
                    }
                    s
                })
            })
            .clone();
        let (Some(set), Some(seen)) = (set, cards.get(&g.key)) else {
            continue;
        };
        let foreign = seen
            .iter()
            .filter(|c| !c.is_empty() && !set.contains(*c))
            .filter(|c| db.get(c).map(|x| x.collectible).unwrap_or(false))
            .count();
        if foreign >= 3 {
            out.insert(g.key.clone());
        }
    }
    out
}

/// Victoires / défaites regroupées par une clé, triées par nombre de parties.
pub fn stat_by(games: &[&GameRecord], key: impl Fn(&GameRecord) -> String) -> Vec<Stat> {
    let mut m: HashMap<String, Stat> = HashMap::new();
    for g in games {
        let k = key(g);
        let s = m.entry(k.clone()).or_insert_with(|| Stat {
            label: k,
            ..Default::default()
        });
        match g.result.as_str() {
            "Victoire" => s.wins += 1,
            "Défaite" => s.losses += 1,
            _ => {}
        }
    }
    let mut v: Vec<Stat> = m.into_values().collect();
    v.sort_by(|a, b| b.total().cmp(&a.total()).then(a.label.cmp(&b.label)));
    v
}

/// Point de la courbe de winrate : jour, parties du jour, winrate cumulé et glissant.
#[derive(Debug, Clone, PartialEq)]
pub struct DayPoint {
    pub day: NaiveDate,
    pub wins: u32,
    pub losses: u32,
    /// winrate cumulé depuis le début de la sélection
    pub cumulative: f32,
    /// winrate des 20 dernières parties
    pub rolling: f32,
}

pub fn timeline(games: &[&GameRecord]) -> Vec<DayPoint> {
    let mut sorted: Vec<&&GameRecord> = games
        .iter()
        .filter(|g| g.result == "Victoire" || g.result == "Défaite")
        .collect();
    sorted.sort_by(|a, b| a.played_at.cmp(&b.played_at));
    let mut days: BTreeMap<NaiveDate, (u32, u32)> = BTreeMap::new();
    let mut results: Vec<(NaiveDate, bool)> = Vec::new();
    for g in sorted {
        let Some(d) = game_date(g) else { continue };
        let won = g.result == "Victoire";
        let e = days.entry(d).or_default();
        if won {
            e.0 += 1
        } else {
            e.1 += 1
        }
        results.push((d, won));
    }
    let mut out = Vec::new();
    let (mut w, mut n) = (0u32, 0u32);
    for (day, (dw, dl)) in days {
        w += dw;
        n += dw + dl;
        // 20 dernières parties jouées jusqu'à la fin de ce jour
        let upto: Vec<bool> = results.iter().filter(|r| r.0 <= day).map(|r| r.1).collect();
        let last: Vec<&bool> = upto.iter().rev().take(20).collect();
        let rolling = last.iter().filter(|x| ***x).count() as f32 / last.len().max(1) as f32;
        out.push(DayPoint {
            day,
            wins: dw,
            losses: dl,
            cumulative: w as f32 / n.max(1) as f32,
            rolling,
        });
    }
    out
}

/// Meilleurs et pires matchups (classes adverses avec au moins `min` parties).
pub fn matchups(games: &[&GameRecord], min: u32) -> (Vec<Stat>, Vec<Stat>) {
    let mut v: Vec<Stat> = stat_by(games, |g| g.opponent_class.to_string())
        .into_iter()
        .filter(|s| s.total() >= min && s.label != "0")
        .collect();
    v.sort_by(|a, b| b.winrate().partial_cmp(&a.winrate()).unwrap_or(std::cmp::Ordering::Equal));
    // au plus la moitié des classes de chaque côté, sans doublon
    let half = v.len().div_ceil(2).min(3);
    let best: Vec<Stat> = v.iter().take(half).cloned().collect();
    let worst: Vec<Stat> = v
        .iter()
        .rev()
        .take(3)
        .filter(|s| !best.iter().any(|b| b.label == s.label))
        .cloned()
        .collect();
    (best, worst)
}

/// Une version d'un deck : un code de deck joué sous ce nom.
#[derive(Debug, Clone)]
pub struct Version {
    pub number: usize,
    pub code: String,
    pub first: String,
    pub last: String,
    pub stat: Stat,
    /// Cartes ajoutées / retirées par rapport à la version précédente (card_id, quantité).
    pub added: Vec<(String, u32)>,
    pub removed: Vec<(String, u32)>,
}

/// Versions successives d'un deck (par date de première partie), avec les différences.
pub fn versions(games: &[GameRecord], deck: &str, db: &CardDb) -> Vec<Version> {
    let mut by_code: Vec<(String, String, String, Stat)> = Vec::new();
    let mut sorted: Vec<&GameRecord> = games
        .iter()
        .filter(|g| g.deck_name == deck && !g.deck_code.is_empty())
        .collect();
    sorted.sort_by(|a, b| a.played_at.cmp(&b.played_at));
    for g in sorted {
        let i = match by_code.iter().position(|v| v.0 == g.deck_code) {
            Some(i) => i,
            None => {
                by_code.push((g.deck_code.clone(), g.played_at.clone(), g.played_at.clone(), Stat::default()));
                by_code.len() - 1
            }
        };
        let v = &mut by_code[i];
        v.2 = g.played_at.clone();
        match g.result.as_str() {
            "Victoire" => v.3.wins += 1,
            "Défaite" => v.3.losses += 1,
            _ => {}
        }
    }
    let counts = |code: &str| -> BTreeMap<String, u32> {
        Deck::from_code("", code, db)
            .map(|d| d.cards.into_iter().collect())
            .unwrap_or_default()
    };
    let mut out: Vec<Version> = Vec::new();
    let mut prev: Option<BTreeMap<String, u32>> = None;
    for (i, (code, first, last, mut stat)) in by_code.into_iter().enumerate() {
        stat.label = format!("v{}", i + 1);
        let cur = counts(&code);
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        if let Some(p) = &prev {
            for (c, n) in &cur {
                let o = p.get(c).copied().unwrap_or(0);
                if *n > o {
                    added.push((c.clone(), n - o));
                }
            }
            for (c, o) in p {
                let n = cur.get(c).copied().unwrap_or(0);
                if *o > n {
                    removed.push((c.clone(), o - n));
                }
            }
        }
        out.push(Version {
            number: i + 1,
            code,
            first,
            last,
            stat,
            added,
            removed,
        });
        prev = Some(cur);
    }
    out
}

/// Une série d'arène : parties d'arène jouées avec le même deck (code), dans l'ordre.
#[derive(Debug, Clone)]
pub struct ArenaRun {
    pub class: i32,
    pub code: String,
    pub start: String,
    pub wins: u32,
    pub losses: u32,
}

pub fn arena_runs(games: &[&GameRecord]) -> Vec<ArenaRun> {
    let mut sorted: Vec<&&GameRecord> = games.iter().filter(|g| ModeF::Arena.matches(&g.game_type)).collect();
    sorted.sort_by(|a, b| a.played_at.cmp(&b.played_at));
    let mut runs: Vec<ArenaRun> = Vec::new();
    for g in sorted {
        let same = runs.last().map(|r| !g.deck_code.is_empty() && r.code == g.deck_code).unwrap_or(false);
        if !same {
            runs.push(ArenaRun {
                class: g.player_class,
                code: g.deck_code.clone(),
                start: g.played_at.clone(),
                wins: 0,
                losses: 0,
            });
        }
        let r = runs.last_mut().unwrap();
        match g.result.as_str() {
            "Victoire" => r.wins += 1,
            "Défaite" => r.losses += 1,
            _ => {}
        }
    }
    runs.reverse();
    runs
}

/// Champs de bataille : place moyenne, top 4 et victoires.
#[derive(Debug, Clone, Default)]
pub struct BgStat {
    pub label: String,
    pub games: u32,
    pub top4: u32,
    pub firsts: u32,
    pub sum: u32,
}

impl BgStat {
    pub fn avg(&self) -> f32 {
        self.sum as f32 / self.games.max(1) as f32
    }
}

/// Statistiques BG globales (`label` vide) puis par héros (plus joués d'abord).
pub fn bg_stats(games: &[&GameRecord]) -> (BgStat, Vec<BgStat>) {
    let mut all = BgStat::default();
    let mut by: HashMap<String, BgStat> = HashMap::new();
    for g in games.iter().filter(|g| ModeF::Battlegrounds.matches(&g.game_type) && g.placement > 0) {
        for s in [&mut all, by.entry(g.hero.clone()).or_insert_with(|| BgStat { label: g.hero.clone(), ..Default::default() })] {
            s.games += 1;
            s.sum += g.placement;
            if g.placement <= 4 {
                s.top4 += 1;
            }
            if g.placement == 1 {
                s.firsts += 1;
            }
        }
    }
    let mut v: Vec<BgStat> = by.into_values().collect();
    v.sort_by(|a, b| b.games.cmp(&a.games).then(a.avg().partial_cmp(&b.avg()).unwrap_or(std::cmp::Ordering::Equal)));
    (all, v)
}

/// Carte adverse vue : nombre de parties où elle a été vue et mon bilan dans ces parties.
#[derive(Debug, Clone)]
pub struct MetaCard {
    pub card_id: String,
    pub stat: Stat,
}

/// Méta locale : part de chaque classe adverse (en % des parties) et cartes adverses les plus vues.
pub fn meta(games: &[&GameRecord], top: usize) -> (Vec<(Stat, f32)>, Vec<MetaCard>) {
    let n = games.len().max(1) as f32;
    let classes: Vec<(Stat, f32)> = stat_by(games, |g| g.opponent_class.to_string())
        .into_iter()
        .filter(|s| s.label != "0")
        .map(|s| {
            let share = s.total() as f32 / n;
            (s, share)
        })
        .collect();
    let mut cards: HashMap<String, Stat> = HashMap::new();
    for g in games {
        let seen: Vec<(String, u32)> = serde_json::from_str(&g.opponent_cards).unwrap_or_default();
        let mut uniq: HashSet<String> = HashSet::new();
        for (c, _) in seen {
            if !uniq.insert(c.clone()) {
                continue;
            }
            let s = cards.entry(c.clone()).or_insert_with(|| Stat { label: c, ..Default::default() });
            match g.result.as_str() {
                "Victoire" => s.wins += 1,
                "Défaite" => s.losses += 1,
                _ => {}
            }
        }
    }
    let mut v: Vec<MetaCard> = cards
        .into_values()
        .map(|stat| MetaCard { card_id: stat.label.clone(), stat })
        .collect();
    v.sort_by(|a, b| b.stat.total().cmp(&a.stat.total()).then(a.card_id.cmp(&b.card_id)));
    v.truncate(top);
    (classes, v)
}

/// Session classée du jour : victoires, défaites, série en cours (> 0 victoires, < 0 défaites).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    pub wins: u32,
    pub losses: u32,
    pub streak: i32,
}

pub fn session(games: &[GameRecord], day: NaiveDate, format: &str) -> Session {
    let mut today: Vec<&GameRecord> = games
        .iter()
        .filter(|g| g.game_type == "GT_RANKED" && (format.is_empty() || g.format == format))
        .filter(|g| game_date(g) == Some(day))
        .collect();
    today.sort_by(|a, b| a.played_at.cmp(&b.played_at));
    let mut s = Session::default();
    for g in today {
        match g.result.as_str() {
            "Victoire" => {
                s.wins += 1;
                s.streak = if s.streak > 0 { s.streak + 1 } else { 1 };
            }
            "Défaite" => {
                s.losses += 1;
                s.streak = if s.streak < 0 { s.streak - 1 } else { -1 };
            }
            _ => {}
        }
    }
    s
}

/// Temps de jeu : moyenne par tour (s), tours de plus de 65 s, parties concernées.
pub fn timing(games: &[&GameRecord]) -> Option<(f32, u32, u32)> {
    let timed: Vec<&&GameRecord> = games.iter().filter(|g| g.my_timed_turns > 0).collect();
    if timed.is_empty() {
        return None;
    }
    let secs: u32 = timed.iter().map(|g| g.my_time).sum();
    let turns: u32 = timed.iter().map(|g| g.my_timed_turns).sum();
    let long: u32 = timed.iter().map(|g| g.long_turns).sum();
    let long_games = timed.iter().filter(|g| g.long_turns > 0).count() as u32;
    Some((secs as f32 / turns.max(1) as f32, long, long_games))
}

/// Export CSV (séparateur « ; », pour Excel en français).
pub fn to_csv(games: &[&GameRecord], db: &CardDb) -> String {
    let esc = |s: &str| {
        if s.contains([';', '"', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let class = |c: i32| crate::cards::class_name(c, crate::cards::Lang::Fr).to_string();
    let mut out = String::from("date;mode;format;deck;version;ma classe;adversaire;classe adverse;résultat;ordre;tours;durée (s);temps par tour (s);tours > 65 s;place BG;héros\n");
    for g in games {
        let per_turn = if g.my_timed_turns > 0 { format!("{:.0}", g.my_time as f32 / g.my_timed_turns as f32) } else { String::new() };
        let hero = db.get(&g.hero).map(|c| c.name_fr.clone()).unwrap_or_default();
        let row = [
            g.played_at.clone(),
            g.mode.clone(),
            g.format.clone(),
            g.deck_name.clone(),
            g.deck_code.clone(),
            class(g.player_class),
            g.opponent_name.clone(),
            class(g.opponent_class),
            g.result.clone(),
            if g.went_first { "1er".into() } else { "pièce".into() },
            g.turns.to_string(),
            g.duration.to_string(),
            per_turn,
            g.long_turns.to_string(),
            if g.placement > 0 { g.placement.to_string() } else { String::new() },
            hero,
        ];
        out.push_str(&row.iter().map(|x| esc(x)).collect::<Vec<_>>().join(";"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(at: &str, res: &str, turns: u32, class: i32) -> GameRecord {
        GameRecord {
            key: at.into(),
            played_at: at.into(),
            result: res.into(),
            turns,
            opponent_class: class,
            game_type: "GT_RANKED".into(),
            format: "FT_STANDARD".into(),
            deck_name: "D".into(),
            ..Default::default()
        }
    }

    #[test]
    fn filters_and_periods() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        let a = g("2026-10-25 10:00", "Victoire", 8, 3);
        let b = g("2026-09-30 10:00", "Défaite", 0, 9);
        let mut f = Filter::default();
        assert!(f.matches(&a, today) && f.matches(&b, today));
        f.period = Period::Season;
        assert!(f.matches(&a, today) && !f.matches(&b, today));
        f.period = Period::PrevSeason;
        assert!(!f.matches(&a, today) && f.matches(&b, today));
        f.period = Period::All;
        f.turns_min = 1;
        assert!(!f.matches(&b, today));
        f.turns_min = 0;
        f.opp_class = 3;
        assert!(f.matches(&a, today) && !f.matches(&b, today));
        f.opp_class = 0;
        f.won = Some(false);
        assert!(!f.matches(&a, today));
        let ex = Exclusions { zero_turns: true, ..Default::default() };
        assert_eq!(ex.reason(&b), Some("0 tour"));
        assert_eq!(ex.reason(&a), None);
    }

    #[test]
    fn session_meta_csv() {
        let mut a = g("2026-10-27 10:00", "Victoire", 8, 3);
        a.opponent_cards = "[[\"X\",1],[\"Y\",2]]".into();
        let mut b = g("2026-10-27 11:00", "Victoire", 8, 9);
        b.opponent_cards = "[[\"X\",1]]".into();
        let c = g("2026-10-26 11:00", "Défaite", 8, 9);
        let day = NaiveDate::from_ymd_opt(2026, 10, 27).unwrap();
        let v = vec![a.clone(), b.clone(), c.clone()];
        assert_eq!(session(&v, day, "FT_STANDARD"), Session { wins: 2, losses: 0, streak: 2 });
        let refs: Vec<&GameRecord> = v.iter().collect();
        let (classes, cards) = meta(&refs, 10);
        assert_eq!(classes[0].0.label, "9");
        assert_eq!(cards[0].card_id, "X");
        assert_eq!(cards[0].stat.total(), 2);
        let db = CardDb::from_cards("1".into(), vec![]);
        let csv = to_csv(&refs, &db);
        assert_eq!(csv.lines().count(), 4);
        assert!(csv.starts_with("date;mode"));
    }

    #[test]
    fn arena_and_bg() {
        let mut a = g("2026-10-01 10:00", "Victoire", 5, 3);
        a.game_type = "GT_ARENA".into();
        a.deck_code = "X".into();
        let mut b = a.clone();
        b.played_at = "2026-10-01 11:00".into();
        b.result = "Défaite".into();
        let mut c = a.clone();
        c.played_at = "2026-10-02 11:00".into();
        c.deck_code = "Y".into();
        let refs = vec![&a, &b, &c];
        let runs = arena_runs(&refs);
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[1].wins, runs[1].losses), (1, 1));
        let mut p = g("2026-10-01 10:00", "Défaite", 9, 0);
        p.game_type = "GT_BATTLEGROUNDS".into();
        p.placement = 3;
        p.hero = "H1".into();
        let mut q = p.clone();
        q.placement = 6;
        let (all, by) = bg_stats(&[&p, &q]);
        assert_eq!((all.games, all.top4), (2, 1));
        assert!((all.avg() - 4.5).abs() < 1e-6);
        assert_eq!(by[0].label, "H1");
    }

    #[test]
    fn timeline_and_matchups() {
        let v = [
            g("2026-10-01 10:00", "Victoire", 5, 3),
            g("2026-10-01 11:00", "Défaite", 5, 3),
            g("2026-10-02 10:00", "Victoire", 5, 9),
            g("2026-10-02 11:00", "Victoire", 5, 9),
            g("2026-10-02 12:00", "Victoire", 5, 9),
            g("2026-10-03 12:00", "Défaite", 5, 3),
        ];
        let refs: Vec<&GameRecord> = v.iter().collect();
        let t = timeline(&refs);
        assert_eq!(t.len(), 3);
        assert!((t[0].cumulative - 0.5).abs() < 1e-6);
        assert!((t[1].cumulative - 0.8).abs() < 1e-6);
        assert!((t[2].rolling - 4.0 / 6.0).abs() < 1e-6);
        let (best, worst) = matchups(&refs, 3);
        assert_eq!(best[0].label, "9");
        assert_eq!(worst[0].label, "3");
    }
}

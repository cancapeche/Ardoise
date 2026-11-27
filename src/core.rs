//! Cœur applicatif partagé par l'interface et la ligne de commande :
//! journaux -> état de partie -> deck actif -> historique.

use crate::cards::{CardDb, Lang};
use crate::db::{CardGame, Db, DeckSummary, GameRecord, Play};
use crate::logwatch::{LogKind, LogMsg};
use crate::power::DecksEvent;
use crate::processor::{Notice, Processor};
use crate::ranked::{self, Eta, Rank};
use crate::settings::{RankState, Settings};
use crate::tracker::{self, Deck};
use std::path::Path;

pub struct Core {
    pub proc: Processor,
    pub settings: Settings,
    pub db: Option<Db>,
    pub cards: CardDb,
    /// Deck utilisé pour la partie en cours.
    pub game_deck: Option<Deck>,
    /// Dernier deck annoncé par Decks.log (« Finding Game With Deck »).
    pending_deck: Option<Deck>,
    pub messages: Vec<String>,
    pub settings_dirty: bool,
    pub history_dirty: bool,
    /// Deck adverse renseigné à la main pour la partie en cours.
    pub opponent_deck: Option<Deck>,
    /// Import d'anciens journaux en cours : pas de suivi du rang, journal discret.
    pub importing: bool,
}

/// Estimation « objectif Légende » pour un deck.
#[derive(Debug, Clone)]
pub struct LegendInfo {
    pub format: String,
    pub rank: Option<RankState>,
    /// Le rang enregistré date d'une saison précédente.
    pub stale: bool,
    pub summary: DeckSummary,
    pub winrate: f64,
    /// D'où vient le winrate : « classé Standard », « toutes parties »…
    pub winrate_source: String,
    pub avg_secs: f64,
    pub legend: Option<Eta>,
    pub next_floor: Option<Eta>,
}

/// Mois en cours (AAAA-MM) : une saison classée dure un mois calendaire.
pub fn current_season() -> String {
    chrono::Local::now().format("%Y-%m").to_string()
}

pub fn format_label(f: &str) -> &'static str {
    match f {
        "FT_STANDARD" => "Standard",
        "FT_WILD" => "Libre",
        "FT_CLASSIC" => "Classique",
        "FT_TWIST" => "Twist",
        _ => "?",
    }
}

impl Core {
    pub fn new(mut settings: Settings, db: Option<Db>, cards: CardDb) -> Self {
        // Les decks enregistrés par les versions précédentes mélangeaient les cartes annexes
        // (E.T.C.…) au deck : on les relit depuis leur code.
        let mut reparsed = false;
        for d in settings.decks.iter_mut() {
            if let Ok(n) = Deck::from_code(&d.name, &d.code, &cards) {
                if n.cards != d.cards || n.sideboards != d.sideboards || n.format != d.format {
                    d.cards = n.cards;
                    d.sideboards = n.sideboards;
                    d.format = n.format;
                    reparsed = true;
                    if d.class == 0 {
                        d.class = n.class;
                    }
                }
            }
        }
        Self {
            proc: Processor::new(),
            settings,
            db,
            cards,
            game_deck: None,
            pending_deck: None,
            messages: Vec::new(),
            settings_dirty: reparsed,
            history_dirty: true,
            opponent_deck: None,
            importing: false,
        }
    }

    /// Rejoue tous les anciens dossiers de journaux (sauf `skip`) pour enregistrer les parties
    /// qui ne l'ont pas encore été. Renvoie (dossiers lus, nouvelles parties).
    pub fn import_logs(&mut self, logs_root: &Path, skip: Option<&str>) -> (usize, u32) {
        let before = self.db.as_ref().and_then(|d| d.count().ok()).unwrap_or(0);
        let mut dirs: Vec<std::path::PathBuf> = std::fs::read_dir(logs_root)
            .map(|r| {
                r.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .filter(|p| {
                        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        n.starts_with("Hearthstone_") && Some(n) != skip
                    })
                    .collect()
            })
            .unwrap_or_default();
        dirs.sort();
        if logs_root.join("Power.log").exists() && skip.is_some() {
            dirs.push(logs_root.to_path_buf());
        }
        self.importing = true;
        let mut n = 0;
        for d in &dirs {
            let name = d
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Logs")
                .to_string();
            let lines = merged_log_lines(d);
            if lines.is_empty() {
                continue;
            }
            n += 1;
            self.handle(LogMsg::Session(name));
            for (kind, l) in lines {
                self.handle(LogMsg::Lines(kind, vec![l]));
            }
        }
        self.importing = false;
        let after = self.db.as_ref().and_then(|d| d.count().ok()).unwrap_or(0);
        (n, after.saturating_sub(before))
    }

    /// Format d'un deck pour le classé (`FT_STANDARD` par défaut).
    pub fn deck_format(deck: Option<&Deck>) -> &'static str {
        match deck.map(|d| d.format) {
            Some(1) => "FT_WILD",
            Some(3) => "FT_CLASSIC",
            Some(4) => "FT_TWIST",
            _ => "FT_STANDARD",
        }
    }

    /// Estimation du temps de jeu jusqu'à la Légende et jusqu'au prochain palier avec ce deck.
    pub fn legend_info(&self, deck: Option<&Deck>, format: Option<&str>) -> LegendInfo {
        let format = format
            .map(str::to_string)
            .unwrap_or_else(|| Self::deck_format(deck).to_string());
        let rank = self.settings.rank(&format).cloned();
        let stale = rank
            .as_ref()
            .map(|r| r.season != current_season())
            .unwrap_or(false);
        let name = deck.map(|d| d.name.as_str()).unwrap_or("");
        let (mut summary, mut source) = (DeckSummary::default(), String::new());
        if let Some(db) = &self.db {
            let ranked = db.deck_summary(name, Some(&format)).unwrap_or_default();
            if ranked.total() >= self.settings.legend_min_games.max(1) {
                summary = ranked;
                source = format!("classé {}", format_label(&format));
            } else {
                summary = db.deck_summary(name, None).unwrap_or_default();
                source = "toutes les parties du deck".into();
            }
        }
        // Peu de parties : on tire le winrate vers 50 % (lissage, 4 parties fictives).
        let winrate = (summary.wins as f64 + 2.0) / (summary.total() as f64 + 4.0);
        let avg_secs = if summary.timed_games > 0 {
            summary.avg_duration as f64
        } else {
            8.0 * 60.0
        };
        let (legend, next_floor) = match &rank {
            Some(r) if !stale => ranked::estimate(
                &r.rank,
                winrate,
                avg_secs,
                r.streak,
                self.settings.rank_track_streaks,
                r.star_bonus.max(1),
            ),
            _ => (None, None),
        };
        LegendInfo {
            format,
            rank,
            stale,
            summary,
            winrate,
            winrate_source: source,
            avg_secs,
            legend,
            next_floor,
        }
    }

    /// Fixe le rang actuel (saisi par l'utilisateur).
    pub fn set_rank(&mut self, format: &str, rank: Rank) {
        self.set_rank_bonus(format, rank, 1);
    }

    /// Fixe le rang actuel et le bonus d'étoiles de la saison (×N).
    pub fn set_rank_bonus(&mut self, format: &str, rank: Rank, star_bonus: u32) {
        self.settings.ranks.insert(
            format.to_string(),
            RankState {
                rank,
                season: current_season(),
                streak: 0,
                star_bonus: star_bonus.clamp(1, 11),
            },
        );
        self.settings_dirty = true;
    }

    pub fn lang(&self) -> Lang {
        self.settings.lang
    }

    fn note(&mut self, s: impl Into<String>) {
        let s = format!("{} {}", chrono::Local::now().format("%H:%M:%S"), s.into());
        self.messages.push(s);
        if self.messages.len() > 200 {
            self.messages.remove(0);
        }
    }

    pub fn handle(&mut self, msg: LogMsg) {
        match msg {
            LogMsg::Session(name) => {
                self.proc.reset_session(&name);
                self.game_deck = None;
                if !name.is_empty() {
                    self.note(format!("Lecture des journaux : {name}"));
                }
            }
            LogMsg::Lines(LogKind::Power, lines) => {
                for l in &lines {
                    for n in self.proc.feed_power(l) {
                        self.on_notice(n);
                    }
                }
                self.proc.flush();
            }
            LogMsg::Lines(LogKind::Decks, lines) => {
                for l in &lines {
                    if let Some(n) = self.proc.feed_decks(l) {
                        self.on_notice(n);
                    }
                }
            }
        }
    }

    fn on_notice(&mut self, n: Notice) {
        match n {
            Notice::GameStarted => {
                self.opponent_deck = None;
                self.game_deck = if self.settings.auto_deck {
                    self.pending_deck
                        .take()
                        .or_else(|| self.settings.active().cloned())
                } else {
                    self.settings.active().cloned()
                };
                let deck = self
                    .game_deck
                    .as_ref()
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| "aucun deck".into());
                self.note(format!("Nouvelle partie ({deck})"));
            }
            Notice::GameEnded => self.record_game(),
            Notice::Deck(DecksEvent::Selected {
                name,
                deck_id,
                code,
            }) => {
                if let Ok(mut d) = Deck::from_code(&name, &code, &self.cards) {
                    d.deck_id = deck_id;
                    if self.settings.upsert_deck(d.clone()) {
                        self.settings_dirty = true;
                    }
                    if self.settings.auto_deck {
                        self.settings.active_deck = Some(d.name.clone());
                        self.settings_dirty = true;
                        let in_game = self
                            .proc
                            .game
                            .as_ref()
                            .map(|g| !g.ended && g.turn() <= 2)
                            .unwrap_or(false);
                        if in_game {
                            self.game_deck = Some(d.clone());
                        } else {
                            self.pending_deck = Some(d.clone());
                        }
                    }
                    self.note(format!("Deck détecté : {}", d.name));
                }
            }
            Notice::Deck(DecksEvent::Collection {
                name,
                deck_id,
                code,
            }) => {
                if self.settings.import_collection {
                    if let Ok(mut d) = Deck::from_code(&name, &code, &self.cards) {
                        d.deck_id = deck_id;
                        if self.settings.upsert_deck(d) {
                            self.settings_dirty = true;
                        }
                    }
                }
            }
        }
    }

    fn record_game(&mut self) {
        let Some(g) = self.proc.game.as_ref() else {
            return;
        };
        if g.spectator || g.friendly_id().is_none() {
            return;
        }
        let me = g.friendly_id().unwrap();
        let opp = g.opponent_id().unwrap_or(0);
        let class_of = |pid: u32| {
            g.hero_card(pid)
                .and_then(|h| self.cards.get(h))
                .map(|c| c.class)
                .unwrap_or(0)
        };
        let opp_cards = tracker::opponent_view(g, &self.cards, Lang::En)
            .map(|v| {
                v.played
                    .iter()
                    .map(|r| (r.card_id.clone(), r.total))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let outcome = g.outcome();
        let rec = GameRecord {
            key: self.proc.game_key(),
            played_at: g
                .started_at
                .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default(),
            mode: g.mode_label(),
            deck_name: self
                .game_deck
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "(sans deck)".into()),
            deck_code: self
                .game_deck
                .as_ref()
                .map(|d| d.code.clone())
                .unwrap_or_default(),
            player_name: g.player(me).map(|p| p.name.clone()).unwrap_or_default(),
            player_class: class_of(me),
            opponent_name: g.player(opp).map(|p| p.name.clone()).unwrap_or_default(),
            opponent_class: class_of(opp),
            result: outcome.label().to_string(),
            went_first: g.went_first(me).unwrap_or(false),
            turns: if g.turns_of(me) > 0 {
                g.turns_of(me)
            } else {
                g.turn().div_ceil(2)
            },
            opponent_cards: serde_json::to_string(&opp_cards).unwrap_or_default(),
            duration: g.duration().map(|d| d.round() as u32).unwrap_or(0),
            game_type: g.game_type.clone(),
            format: g.format_type.clone(),
            placement: if g.is_battlegrounds() {
                g.hero_entity(me).map(|h| h.tag("PLAYER_LEADERBOARD_PLACE").max(0) as u32).unwrap_or(0)
            } else {
                0
            },
            hero: g.hero_card(me).unwrap_or("").to_string(),
            my_time: g.stats_of(me).time_used.round() as u32,
            my_timed_turns: g.stats_of(me).timed_turns,
            long_turns: g.stats_of(me).long_turns,
        };
        // Cartes du deck dans cette partie (guide de mulligan, statistiques par carte).
        let mut per_card: std::collections::BTreeMap<String, CardGame> = Default::default();
        for e in g.entities.values() {
            if e.original_controller != me || !e.in_starting_deck || e.card_id.is_empty() {
                continue;
            }
            let c = per_card
                .entry(e.card_id.clone())
                .or_insert_with(|| CardGame {
                    card_id: e.card_id.clone(),
                    ..Default::default()
                });
            c.offered |= e.mulligan_offered;
            c.kept |= e.kept;
            c.drawn |= e.was_drawn || e.zone() != crate::power::zone::DECK;
            c.played |= e.was_played;
        }
        let card_rows: Vec<CardGame> = per_card.into_values().collect();
        let ranked_update = (g.game_type == "GT_RANKED").then(|| (g.format_type.clone(), outcome));
        let label = format!(
            "{} contre {} ({})",
            rec.result,
            rec.opponent_name,
            crate::cards::class_name(rec.opponent_class, self.lang())
        );
        // Cartes jouées par les deux joueurs, tour par tour.
        let first_me = g.went_first(me).unwrap_or(false);
        let plays: Vec<Play> = g
            .events
            .iter()
            .filter(|ev| {
                matches!(
                    ev.kind,
                    crate::game::EventKind::Play
                        | crate::game::EventKind::SecretPlayed
                        | crate::game::EventKind::HeroPower
                        | crate::game::EventKind::Draw
                        | crate::game::EventKind::DeckDiscard
                )
            })
            .filter_map(|ev| {
                let e = g.entities.get(&ev.entity)?;
                if e.card_id.is_empty() {
                    return None;
                }
                let mine = ev.player_id == me;
                let first = if mine { first_me } else { !first_me };
                let turn = if first {
                    ev.turn.div_ceil(2)
                } else {
                    ev.turn / 2
                };
                Some(Play {
                    mine,
                    card_id: e.card_id.clone(),
                    turn,
                    created: !e.in_starting_deck,
                    kind: match ev.kind {
                        crate::game::EventKind::SecretPlayed => "secret",
                        crate::game::EventKind::HeroPower => "pouvoir",
                        crate::game::EventKind::Draw => "piochée",
                        crate::game::EventKind::DeckDiscard => "brûlée",
                        _ => "jouée",
                    }
                    .into(),
                })
            })
            .collect();
        // Mulligan (tour 0) : cartes proposées, gardées ou renvoyées.
        let mut plays = plays;
        let mut mull: Vec<Play> = g
            .entities
            .values()
            .filter(|e| e.original_controller == me && e.mulligan_offered && !e.card_id.is_empty())
            .map(|e| Play {
                mine: true,
                card_id: e.card_id.clone(),
                turn: 0,
                created: false,
                kind: if e.kept { "mulligan gardée" } else { "mulligan renvoyée" }.into(),
            })
            .collect();
        mull.append(&mut plays);
        let plays = mull;
        let mut inserted = false;
        if let Some(db) = &self.db {
            match db.insert(&rec) {
                Ok(true) => {
                    inserted = true;
                    let mut errors = Vec::new();
                    if let Err(e) = db.insert_cards(&rec, &card_rows) {
                        errors.push(format!("cartes : {e}"));
                    }
                    if let Err(e) = db.insert_plays(&rec.key, &plays) {
                        errors.push(format!("cartes jouées : {e}"));
                    }
                    self.history_dirty = true;
                    self.note(format!("Partie enregistrée : {label}"));
                    for e in errors {
                        self.note(format!("Erreur d'enregistrement ({e})"));
                    }
                }
                Ok(false) => {
                    // Partie déjà connue (relecture des journaux) : on complète les cartes du
                    // deck si elles manquent (bases touchées par le bug de `game_cards`).
                    if !card_rows.is_empty() && !db.has_cards(&rec.key).unwrap_or(true) {
                        match db.insert_cards(&rec, &card_rows) {
                            Ok(()) => self.history_dirty = true,
                            Err(e) => self.note(format!("Erreur d'enregistrement (cartes : {e})")),
                        }
                    }
                }
                Err(e) => self.note(format!("Erreur d'enregistrement : {e}")),
            }
        }
        // Suivi automatique du rang (uniquement pour une partie nouvellement enregistrée).
        if self.importing {
            return;
        }
        if let (true, Some((format, outcome))) = (inserted, ranked_update) {
            self.track_rank(&format, outcome);
        }
    }

    fn track_rank(&mut self, format: &str, outcome: crate::game::Outcome) {
        let season = current_season();
        let streaks = self.settings.rank_track_streaks;
        let Some(st) = self.settings.ranks.get_mut(format) else {
            return;
        };
        if st.season != season {
            self.note("Nouvelle saison classée : indique ton rang dans l'onglet Classé.");
            return;
        }
        let before = st.rank.label();
        match outcome {
            crate::game::Outcome::Win => {
                st.streak += 1;
                // Séries : à partir de la 3e victoire d'affilée, étoiles doublées (jusqu'à
                // Diamant 5). Bonus de saison : ×N étoiles, −1 à chaque palier atteint.
                let double = streaks && st.streak >= 3 && st.rank.stars < ranked::STREAK_LIMIT;
                st.star_bonus = st.rank.win_with_bonus(st.star_bonus.max(1), double);
            }
            crate::game::Outcome::Loss => {
                st.streak = 0;
                st.rank.loss();
            }
            _ => {}
        }
        let mut after = st.rank.label();
        if st.star_bonus > 1 {
            after.push_str(&format!(" (bonus ×{})", st.star_bonus));
        }
        self.settings_dirty = true;
        if before != after {
            self.note(format!(
                "Rang {} : {before} → {after}",
                format_label(format)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Outcome;

    #[test]
    fn rank_tracking_with_streaks_and_floors() {
        let mut core = Core::new(Settings::default(), None, CardDb::default());
        core.set_rank("FT_STANDARD", Rank::new(2, 6, 1)); // Or 6 · 1★
        for _ in 0..3 {
            core.track_rank("FT_STANDARD", Outcome::Win);
        }
        // +1, +1, puis +2 (3e victoire d'affilée) = Or 5 · 2★
        let r = core.settings.rank("FT_STANDARD").unwrap().clone();
        assert_eq!(r.rank.parts(), (2, 5, 2));
        assert_eq!(r.streak, 3);
        for _ in 0..5 {
            core.track_rank("FT_STANDARD", Outcome::Loss);
        }
        // palier Or 5 atteint : on ne redescend pas en dessous
        let r = core.settings.rank("FT_STANDARD").unwrap().clone();
        assert_eq!(r.rank.parts(), (2, 5, 0));
        assert_eq!(r.streak, 0);
        // Saison périmée : pas de mise à jour
        core.settings.ranks.get_mut("FT_STANDARD").unwrap().season = "2000-01".into();
        core.track_rank("FT_STANDARD", Outcome::Win);
        assert_eq!(
            core.settings.rank("FT_STANDARD").unwrap().rank.parts(),
            (2, 5, 0)
        );
        let info = core.legend_info(None, Some("FT_STANDARD"));
        assert!(info.stale);
    }
}

/// Lignes de `Power.log` et `Decks.log` d'un dossier de session, fusionnées dans l'ordre
/// chronologique (le passage de minuit est géré).
pub fn merged_log_lines(dir: &Path) -> Vec<(LogKind, String)> {
    let mut all: Vec<(f64, usize, LogKind, String)> = Vec::new();
    let mut seq = 0usize;
    for (kind, file) in [(LogKind::Decks, "Decks.log"), (LogKind::Power, "Power.log")] {
        let Ok(bytes) = std::fs::read(dir.join(file)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut day = 0.0;
        let mut last = 0.0;
        for line in text.lines() {
            let t = line
                .split_whitespace()
                .nth(1)
                .and_then(crate::game::parse_log_time);
            let t = match t {
                Some(t) => {
                    if t + 43200.0 < last {
                        day += 86400.0;
                    }
                    last = t;
                    t + day
                }
                None => last + day,
            };
            all.push((t, seq, kind, line.to_string()));
            seq += 1;
        }
    }
    all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
    all.into_iter().map(|(_, _, k, l)| (k, l)).collect()
}

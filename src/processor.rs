//! Aiguillage des lignes de journal vers l'état de partie, cycle de vie des parties.

use crate::game::Game;
use crate::power::{self, DecksEvent, DecksLogParser, GameInfoLine, PowerLine};

#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    GameStarted,
    GameEnded,
    Deck(DecksEvent),
}

#[derive(Default)]
pub struct Processor {
    pub game: Option<Game>,
    /// Le client écrit deux flux quasi identiques : `GameState` (côté serveur, en avance)
    /// et `PowerTaskList` (synchronisé avec les animations). Dès que `PowerTaskList`
    /// apparaît, on l'utilise exclusivement (comme le font les trackers établis).
    power_task_list: bool,
    info: Vec<GameInfoLine>,
    spectating: bool,
    decks: DecksLogParser,
    /// Identifiant de la session de journal (nom du dossier `Hearthstone_AAAA_MM_JJ…`).
    pub session: String,
    pub game_counter: u32,
    pub game_start_time: String,
}

impl Processor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_session(&mut self, session: &str) {
        *self = Self {
            session: session.to_string(),
            ..Default::default()
        };
    }

    pub fn feed_power(&mut self, line: &str) -> Vec<Notice> {
        let mut out = Vec::new();
        let Some(raw) = power::split_line(line) else {
            return out;
        };
        if raw.body.contains("Begin Spectating") || raw.body.contains("Start Spectator") {
            self.spectating = true;
        }
        if raw.body.contains("End Spectator") {
            self.spectating = false;
        }
        match raw.method {
            "GameState.DebugPrintGame" => {
                if let Some(info) = power::parse_game_info(raw.body) {
                    self.info.push(info.clone());
                    if let Some(g) = self.game.as_mut() {
                        g.apply_info(info);
                    }
                }
            }
            "GameState.DebugPrintPower" | "PowerTaskList.DebugPrintPower" => {
                let is_pt = raw.method.starts_with("PowerTaskList");
                let parsed = power::parse_power_body(raw.body);
                if !is_pt && parsed == PowerLine::CreateGame {
                    self.info.clear();
                }
                if is_pt && !self.power_task_list {
                    self.power_task_list = true;
                    // on repartira du CREATE_GAME de PowerTaskList
                    if parsed != PowerLine::CreateGame {
                        return out;
                    }
                }
                if is_pt != self.power_task_list {
                    return out;
                }
                if parsed == PowerLine::CreateGame {
                    let mut g = Game::new();
                    g.spectator = self.spectating;
                    for i in &self.info {
                        g.apply_info(i.clone());
                    }
                    self.game_counter += 1;
                    self.game_start_time = raw.time.to_string();
                    self.game = Some(g);
                    out.push(Notice::GameStarted);
                }
                if let Some(g) = self.game.as_mut() {
                    if let Some(t) = crate::game::parse_log_time(raw.time) {
                        g.set_time(t);
                    }
                    let was_ended = g.ended;
                    g.apply(parsed);
                    if g.ended && !was_ended {
                        g.flush();
                        out.push(Notice::GameEnded);
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn feed_decks(&mut self, line: &str) -> Option<Notice> {
        let raw = power::split_line(line)?;
        self.decks.feed(&raw).map(Notice::Deck)
    }

    pub fn flush(&mut self) {
        if let Some(g) = self.game.as_mut() {
            g.flush();
        }
    }

    /// Clé unique d'une partie (pour ne pas enregistrer deux fois la même lors d'une relecture).
    pub fn game_key(&self) -> String {
        let accounts: Vec<String> = self
            .game
            .as_ref()
            .map(|g| g.players.iter().map(|p| p.account_lo.to_string()).collect())
            .unwrap_or_default();
        format!(
            "{}|{}|{}",
            self.session,
            self.game_start_time,
            accounts.join("-")
        )
    }
}

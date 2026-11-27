//! Reconstruction de l'état de partie à partir des lignes `DebugPrintPower`.
//!
//! Le principe (le même que celui de tous les trackers basés sur les journaux) :
//! chaque carte est une *entité* numérotée portant des *tags* (ZONE, CONTROLLER, COST…).
//! On rejoue les créations et changements de tags ; les transitions de ZONE
//! (DECK→HAND = pioche, HAND→PLAY = carte jouée, etc.) produisent des événements.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::power::{self, zone, EntityRef, GameInfoLine, PowerLine};

#[derive(Debug, Clone, Default)]
pub struct Entity {
    pub id: u32,
    /// Dernier identifiant de carte connu (conservé même après un HIDE_ENTITY).
    pub card_id: String,
    pub tags: HashMap<String, i32>,
    /// Contrôleur au moment de la création.
    pub original_controller: u32,
    /// Entité créée dans le deck pendant la mise en place : fait partie du deck de départ.
    pub in_starting_deck: bool,
    /// Créée en cours de partie (découverte, générée…).
    pub created: bool,
    /// Entité qui a créé celle-ci (tag CREATOR / bloc en cours).
    pub creator: Option<u32>,
    pub drawn_turn: Option<u32>,
    /// Carte reçue en remplacement au mulligan.
    pub mulliganed: bool,
    /// Revenue en main après avoir été jouée / révélée : la carte est connue de l'adversaire.
    pub returned_to_hand: bool,
    /// Carte proposée au mulligan (main de départ avant échange).
    pub mulligan_offered: bool,
    /// Carte de la main de départ gardée au mulligan.
    pub kept: bool,
    /// Carte piochée par l'effet d'une autre carte (et non la pioche du tour).
    pub drawn_by: Option<u32>,
    /// Ordre d'arrivée sur le plateau (serviteurs, armes, lieux), pour toute la partie.
    pub play_order: Option<u32>,
    /// Bloc (entité source) qui a placé la carte dans le deck, si connu.
    pub put_in_deck_by: Option<u32>,
    /// Ordre de placement dans le deck (pour trier « en haut » / « en bas »).
    pub deck_seq: u32,
    /// Position révélée dans le deck (Draguer…) : > 0 en haut, < 0 en bas, 0 inconnue.
    /// Plus la valeur absolue est grande, plus la révélation est récente (comme
    /// `EntityInfo.DeckIndex` de HDT, alimenté par un compteur global).
    pub deck_index: i32,
    /// La carte a été piochée au moins une fois par son propriétaire.
    pub was_drawn: bool,
    /// La carte a été jouée depuis la main.
    pub was_played: bool,
}

impl Entity {
    pub fn tag(&self, t: &str) -> i32 {
        self.tags.get(t).copied().unwrap_or(0)
    }
    pub fn zone(&self) -> i32 {
        self.tag("ZONE")
    }
    pub fn controller(&self) -> u32 {
        self.tag("CONTROLLER") as u32
    }
    pub fn card_type(&self) -> i32 {
        self.tag("CARDTYPE")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Player {
    pub player_id: u32,
    pub entity_id: u32,
    pub name: String,
    pub account_lo: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventKind {
    Draw,
    Mulligan,
    Play,
    SecretPlayed,
    HandToPlay,
    Discard,
    ReturnToDeck,
    DeckToPlay,
    DeckDiscard,
    RemovedFromDeck,
    CreatedInHand,
    CreatedInDeck,
    ReturnToHand,
    /// Attaque : `entity` attaque `target` (dans `GameEvent::target`).
    Attack,
    /// Serviteur mort (PLAY -> GRAVEYARD).
    Death,
    /// Pouvoir héroïque utilisé.
    HeroPower,
    /// Début du tour d'un joueur (`player_id`).
    TurnStart,
    /// Le héros (`entity`) subit des dégâts.
    HeroDamaged,
}

#[derive(Debug, Clone)]
pub struct GameEvent {
    pub kind: EventKind,
    pub entity: u32,
    pub player_id: u32,
    pub card_id: String,
    pub turn: u32,
    /// Cible (attaques).
    pub target: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Win,
    Loss,
    Tie,
    Unknown,
}

impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Win => "Victoire",
            Outcome::Loss => "Défaite",
            Outcome::Tie => "Égalité",
            Outcome::Unknown => "?",
        }
    }
}

struct Block {
    block_type: String,
    entity: u32,
}

/// Compteurs par joueur (indexés par PlayerID).
#[derive(Debug, Clone, Default)]
pub struct PlayerStats {
    /// Nombre de tours commencés par ce joueur.
    pub turns: u32,
    /// Dégâts subis par son héros (PV + armure perdus).
    pub damage_taken: i32,
    /// Sorts joués depuis la main.
    pub spells_played: u32,
    /// Cartes brûlées en piochant main pleine.
    pub overdraw: u32,
    /// Temps de jeu cumulé (secondes, tours terminés).
    pub time_used: f64,
    /// Tours terminés et chronométrés.
    pub timed_turns: u32,
    /// Plus long tour (secondes).
    pub longest_turn: f64,
    /// Tours de plus de 65 secondes (chrono presque écoulé).
    pub long_turns: u32,
}

#[derive(Default)]
pub struct Game {
    pub entities: BTreeMap<u32, Entity>,
    pub players: Vec<Player>,
    pub game_entity: u32,
    pub friendly: Option<u32>,
    /// Le joueur local a été déduit d'un SHOW_ENTITY (fiable) et non d'une carte connue à la création.
    friendly_from_show: bool,
    pub build: u32,
    pub game_type: String,
    pub format_type: String,
    pub scenario: u32,
    pub names: HashMap<u32, String>,
    /// Joueurs dont le nom est masqué (« UNKNOWN HUMAN PLAYER ») : l'adversaire en classé.
    hidden_names: HashSet<u32>,
    /// Le joueur local a été déduit des noms (le seul nom visible est le nôtre) : fait foi.
    friendly_from_name: bool,
    pub events: Vec<GameEvent>,
    pub started_at: Option<chrono::DateTime<chrono::Local>>,
    pub ended: bool,
    pub spectator: bool,
    /// Vrai tant que la mise en place (création des decks, main de départ) n'est pas terminée.
    setup: bool,
    current: Option<u32>,
    blocks: Vec<Block>,
    pending_zone: Vec<(u32, i32, i32)>,
    /// Cartes renvoyées au mulligan dont le remplacement n'a pas encore été pioché, par joueur.
    mulligan_pending: HashMap<u32, u32>,
    /// Compteurs par joueur (clé : PlayerID).
    pub stats: HashMap<u32, PlayerStats>,
    /// Compteur global d'arrivées sur le plateau.
    board_counter: u32,
    deck_counter: u32,
    /// Compteur des positions révélées dans les decks (voir `Entity::deck_index`).
    reveal_counter: i32,
    /// Dernier mélange du deck de chaque joueur (valeur de `deck_counter` à ce moment) :
    /// les positions connues avant sont perdues.
    pub shuffled_at: HashMap<u32, u32>,
    /// SHOW_ENTITY d'une carte du deck pendant un Draguer : traité une fois ses tags lus.
    pending_show: Option<u32>,
    /// Carte de capacité de C'Thun (ou son enchantement) qui vient d'apparaître :
    /// (entité, créée hors de tout bloc). Traitée une fois ses tags lus.
    pending_cthun: Option<(u32, bool)>,
    /// Dernière carte piochée par joueur (entité).
    pub last_drawn: HashMap<u32, u32>,
    /// Horodatage (secondes depuis minuit, horloge du journal) de la dernière ligne lue.
    pub now: f64,
    /// Horodatages de début et de fin de partie (journal).
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    /// Joueur dont c'est le tour et début de ce tour (horloge du journal).
    pub turn_player: Option<u32>,
    pub turn_start: Option<f64>,
    /// Capacités de C'Thun déclenchées, par joueur (identifiant normalisé).
    pub cthun_used: HashMap<u32, std::collections::BTreeSet<String>>,
}

impl Game {
    pub fn new() -> Self {
        Self {
            setup: true,
            started_at: Some(chrono::Local::now()),
            ..Default::default()
        }
    }

    pub fn turn(&self) -> u32 {
        self.entities
            .get(&self.game_entity)
            .map(|e| e.tag("TURN") as u32)
            .unwrap_or(0)
    }

    /// Nombre de tours joués (commencés) par un joueur.
    pub fn turns_of(&self, player_id: u32) -> u32 {
        self.stats.get(&player_id).map(|s| s.turns).unwrap_or(0)
    }

    pub fn stats_of(&self, player_id: u32) -> PlayerStats {
        self.stats.get(&player_id).cloned().unwrap_or_default()
    }

    /// Durée de la partie en secondes (horloge du journal).
    pub fn duration(&self) -> Option<f64> {
        let s = self.start_time?;
        let e = self.end_time.unwrap_or(self.now);
        Some(secs_between(s, e))
    }

    pub fn is_battlegrounds(&self) -> bool {
        self.game_type.starts_with("GT_BATTLEGROUNDS")
    }

    pub fn is_arena(&self) -> bool {
        self.game_type.starts_with("GT_ARENA") || self.game_type == "GT_UNDERGROUND_ARENA"
    }

    /// Champs de bataille : numéro du tour (recrutement + combat = 1 tour).
    pub fn bg_turn(&self) -> u32 {
        self.turn().div_ceil(2)
    }

    /// Champs de bataille : types de serviteurs vus dans la partie (taverne et combats). Tous les
    /// serviteurs viennent des types en jeu ce jour-là : après quelques tours, c'est la liste des
    /// types disponibles. `race_of` donne les races d'une carte.
    pub fn bg_races_seen(&self, race_of: impl Fn(&str) -> Option<Vec<i32>>) -> Vec<i32> {
        let mut out: Vec<i32> = Vec::new();
        for e in self.entities.values() {
            if e.card_id.is_empty() {
                continue;
            }
            for r in race_of(&e.card_id).unwrap_or_default() {
                if r != 26 && r != 0 && !out.contains(&r) {
                    out.push(r);
                }
            }
        }
        out.sort();
        out
    }

    /// Le joueur local est-il en train de jouer son tour ?
    pub fn is_friendly_turn(&self) -> bool {
        self.friendly.is_some() && self.turn_player == self.friendly
    }

    /// Mulligan du joueur terminé ?
    pub fn mulligan_finished(&self, player_id: u32) -> bool {
        self.mulligan_done(player_id)
    }

    /// Phase de mulligan en cours pour le joueur local.
    pub fn in_mulligan(&self) -> bool {
        match self.friendly {
            Some(f) => {
                !self.setup
                    && !self.mulligan_done(f)
                    && self
                        .player_entity(f)
                        .map(|e| e.tag("MULLIGAN_STATE"))
                        .unwrap_or(0)
                        >= 1
            }
            None => false,
        }
    }

    pub fn player_id_of_entity(&self, entity_id: u32) -> Option<u32> {
        self.players
            .iter()
            .find(|p| p.entity_id == entity_id)
            .map(|p| p.player_id)
    }

    pub fn hero_entity(&self, player_id: u32) -> Option<&Entity> {
        let pe = self.player_entity(player_id)?;
        self.entities.get(&(pe.tag("HERO_ENTITY") as u32))
    }

    pub fn friendly_id(&self) -> Option<u32> {
        self.friendly
    }
    pub fn opponent_id(&self) -> Option<u32> {
        let f = self.friendly?;
        self.players.iter().map(|p| p.player_id).find(|&p| p != f)
    }

    pub fn player(&self, player_id: u32) -> Option<&Player> {
        self.players.iter().find(|p| p.player_id == player_id)
    }

    pub fn player_entity(&self, player_id: u32) -> Option<&Entity> {
        self.player(player_id)
            .and_then(|p| self.entities.get(&p.entity_id))
    }

    /// Héros (carte) d'un joueur.
    pub fn hero_card(&self, player_id: u32) -> Option<&str> {
        let pe = self.player_entity(player_id)?;
        let hero = self.entities.get(&(pe.tag("HERO_ENTITY") as u32))?;
        (!hero.card_id.is_empty()).then_some(hero.card_id.as_str())
    }

    pub fn went_first(&self, player_id: u32) -> Option<bool> {
        self.player_entity(player_id)
            .map(|e| e.tag("FIRST_PLAYER") == 1)
    }

    pub fn outcome(&self) -> Outcome {
        let Some(f) = self.friendly else {
            return Outcome::Unknown;
        };
        match self.player_entity(f).map(|e| e.tag("PLAYSTATE")) {
            Some(4) => Outcome::Win,
            Some(5) | Some(8) => Outcome::Loss,
            Some(6) => Outcome::Tie,
            _ => Outcome::Unknown,
        }
    }

    pub fn is_constructed(&self) -> bool {
        matches!(
            self.game_type.as_str(),
            "GT_RANKED"
                | "GT_CASUAL"
                | "GT_VS_FRIEND"
                | "GT_VS_AI"
                | "GT_ARENA"
                | "GT_TAVERNBRAWL"
                | "GT_PVPDR"
                | "GT_PVPDR_PAID"
                | ""
        )
    }

    pub fn mode_label(&self) -> String {
        let m = match self.game_type.as_str() {
            "GT_RANKED" => "Classé",
            "GT_CASUAL" => "Partie libre",
            "GT_VS_FRIEND" => "Ami",
            "GT_VS_AI" => "Entraînement",
            "GT_ARENA" | "GT_UNDERGROUND_ARENA" => "Arène",
            "GT_TAVERNBRAWL" => "Bras de fer",
            "GT_BATTLEGROUNDS" | "GT_BATTLEGROUNDS_FRIENDLY" | "GT_BATTLEGROUNDS_DUO" => {
                "Champs de bataille"
            }
            "GT_MERCENARIES_PVP" | "GT_MERCENARIES_PVE" => "Mercenaires",
            "" => "?",
            other => other,
        };
        let f = match self.format_type.as_str() {
            "FT_STANDARD" => " · Standard",
            "FT_WILD" => " · Libre",
            "FT_CLASSIC" => " · Classique",
            "FT_TWIST" => " · Twist",
            _ => "",
        };
        format!("{m}{f}")
    }

    // ---------------------------------------------------------------- application des lignes

    /// Le jeu n'écrit que notre propre pseudo (`Pseudo#1234`) ; celui de l'adversaire est
    /// masqué (`UNKNOWN HUMAN PLAYER`). Un nom visible + un nom masqué désignent donc le joueur
    /// local à coup sûr — plus fiable que le premier SHOW_ENTITY, qui peut révéler une carte
    /// adverse quand un effet de début de partie se déclenche (ex. Briseuse d'âme Azalina).
    fn friendly_from_names(&mut self) {
        if self.hidden_names.len() != 1 || self.names.len() != 1 {
            return;
        }
        let (&me, _) = self.names.iter().next().unwrap();
        if self.hidden_names.contains(&me) {
            return;
        }
        self.friendly = Some(me);
        self.friendly_from_name = true;
        self.friendly_from_show = true;
    }

    pub fn apply_info(&mut self, info: GameInfoLine) {
        match info {
            GameInfoLine::Build(b) => self.build = b,
            GameInfoLine::GameType(t) => self.game_type = t,
            GameInfoLine::FormatType(f) => self.format_type = f,
            GameInfoLine::Scenario(s) => self.scenario = s,
            GameInfoLine::PlayerName { player_id, name } => {
                if name != "UNKNOWN HUMAN PLAYER" {
                    self.hidden_names.remove(&player_id);
                    self.names.insert(player_id, name.clone());
                    if let Some(p) = self.players.iter_mut().find(|p| p.player_id == player_id) {
                        p.name = name;
                    }
                } else {
                    self.hidden_names.insert(player_id);
                }
                self.friendly_from_names();
            }
        }
    }

    pub fn apply(&mut self, line: PowerLine) {
        if !matches!(line, PowerLine::Tag { .. }) {
            self.flush_pending();
            if let Some((id, outside)) = self.pending_cthun.take() {
                // La capacité choisie n'est pas « jouée » : le jeu en crée une copie hors de tout
                // bloc (montrée en grand), et « Domaine de C'Thun » (+2/+3) ne laisse que ses
                // enchantements. Les copies proposées au choix sont créées dans le bloc de la
                // carte source : ignorées.
                if let Some(e) = self.entities.get(&id) {
                    let ench = e.card_type() == crate::cards::CTYPE_ENCHANTMENT;
                    let chosen = outside && e.zone() == zone::SETASIDE;
                    let c = e.controller();
                    if (ench || chosen) && c != 0 && !self.setup {
                        if let Some(a) = cthun_ability(&e.card_id) {
                            self.cthun_used.entry(c).or_default().insert(a);
                        }
                    }
                }
            }
            if let Some(id) = self.pending_show.take() {
                // La carte choisie par Draguer est remise sur le dessus du deck.
                if self.entities.get(&id).map(|e| e.zone() == zone::DECK).unwrap_or(false) {
                    self.reveal_counter += 1;
                    let n = self.reveal_counter;
                    self.entities.get_mut(&id).unwrap().deck_index = n;
                }
            }
        }
        match line {
            PowerLine::CreateGame => {}
            PowerLine::GameEntity { id } => {
                self.game_entity = id;
                self.ensure(id);
                self.current = Some(id);
            }
            PowerLine::PlayerEntity {
                id,
                player_id,
                account_lo,
            } => {
                self.ensure(id);
                let name = self.names.get(&player_id).cloned().unwrap_or_default();
                self.players.push(Player {
                    player_id,
                    entity_id: id,
                    name,
                    account_lo,
                });
                self.current = Some(id);
            }
            PowerLine::FullEntity { entity, card_id } => {
                let id = self.resolve(&entity);
                if let Some(id) = id {
                    let creator = self.blocks.last().map(|b| b.entity);
                    let setup = self.setup;
                    if cthun_ability(&card_id).is_some() {
                        self.pending_cthun = Some((id, self.blocks.is_empty()));
                    }
                    let e = self.ensure(id);
                    if !card_id.is_empty() {
                        e.card_id = card_id;
                    }
                    if !setup {
                        e.created = true;
                        e.creator = creator;
                    }
                }
                self.current = id;
            }
            PowerLine::ShowEntity { entity, card_id } => {
                let id = self.resolve(&entity);
                if let Some(id) = id {
                    // Le premier SHOW_ENTITY de la partie concerne toujours une carte du joueur local.
                    if !self.friendly_from_show && !self.friendly_from_name {
                        let c = self.entities.get(&id).map(|e| e.controller()).unwrap_or(0);
                        if c != 0 {
                            self.friendly = Some(c);
                            self.friendly_from_show = true;
                        }
                    }
                    let in_deck = self.entities.get(&id).map(|e| e.zone() == zone::DECK).unwrap_or(false);
                    if in_deck && self.in_dredge_block() {
                        self.pending_show = Some(id);
                    }
                    if card_id.starts_with("BE_013t2e") {
                        self.pending_cthun = Some((id, false));
                    }
                    if !card_id.is_empty() {
                        self.ensure(id).card_id = card_id;
                    }
                }
                self.current = id;
            }
            PowerLine::ChangeEntity { entity, card_id } => {
                let id = self.resolve(&entity);
                if let Some(id) = id {
                    if !card_id.is_empty() {
                        self.ensure(id).card_id = card_id;
                    }
                }
                self.current = id;
            }
            PowerLine::HideEntity { entity, tag, value } => {
                if let Some(id) = self.resolve(&entity) {
                    self.set_tag(id, &tag, &value, false);
                }
                self.current = None;
            }
            PowerLine::TagChange { entity, tag, value } => {
                if let Some(id) = self.resolve_for_tag(&entity) {
                    self.set_tag(id, &tag, &value, false);
                }
                self.current = None;
            }
            PowerLine::Tag { tag, value } => {
                if let Some(id) = self.current {
                    self.set_tag(id, &tag, &value, true);
                }
            }
            PowerLine::BlockStart {
                block_type,
                entity,
                target,
            } => {
                let id = self.resolve(&entity).unwrap_or(0);
                let target_id = self.resolve(&target).unwrap_or(0);
                if block_type == "ATTACK" && id != 0 {
                    let controller = self.entities.get(&id).map(|e| e.controller()).unwrap_or(0);
                    let card_id = self
                        .entities
                        .get(&id)
                        .map(|e| e.card_id.clone())
                        .unwrap_or_default();
                    let turn = self.turn();
                    self.events.push(GameEvent {
                        kind: EventKind::Attack,
                        entity: id,
                        player_id: controller,
                        card_id,
                        turn,
                        target: target_id,
                    });
                }
                if let Some(e) = self.entities.get(&id) {
                    if let Some(a) = cthun_ability(&e.card_id) {
                        let c = e.controller();
                        self.cthun_used.entry(c).or_default().insert(a);
                    }
                }
                if block_type == "PLAY" {
                    if let Some(e) = self.entities.get(&id) {
                        if e.card_type() == crate::cards::CTYPE_HERO_POWER {
                            let ev = GameEvent {
                                kind: EventKind::HeroPower,
                                entity: id,
                                player_id: e.controller(),
                                card_id: e.card_id.clone(),
                                turn: self.turn(),
                                target: target_id,
                            };
                            self.events.push(ev);
                        }
                    }
                }
                self.blocks.push(Block {
                    block_type,
                    entity: id,
                });
                self.current = None;
            }
            PowerLine::BlockEnd => {
                self.blocks.pop();
                self.current = None;
            }
            PowerLine::ShuffleDeck { player_id } => {
                // Deck mélangé : plus aucune position connue.
                self.shuffled_at.insert(player_id, self.deck_counter);
                for e in self.entities.values_mut() {
                    if e.controller() == player_id {
                        e.deck_index = 0;
                    }
                }
                self.current = None;
            }
            PowerLine::Other => {
                self.current = None;
            }
        }
    }

    /// À appeler en fin de lot de lignes : applique les transitions de zone en attente.
    pub fn flush(&mut self) {
        self.flush_pending();
        // (les capacités de C'Thun en attente sont traitées à la ligne suivante)
    }

    fn ensure(&mut self, id: u32) -> &mut Entity {
        self.entities.entry(id).or_insert_with(|| Entity {
            id,
            ..Default::default()
        })
    }

    fn resolve(&mut self, r: &EntityRef) -> Option<u32> {
        match r {
            EntityRef::Id(id) => Some(*id),
            EntityRef::Bracket { id, card_id } => {
                if !card_id.is_empty() {
                    let e = self.ensure(*id);
                    if e.card_id.is_empty() {
                        e.card_id = card_id.clone();
                    }
                }
                Some(*id)
            }
            EntityRef::Name(n) => self.resolve_name(n),
        }
    }

    fn resolve_for_tag(&mut self, r: &EntityRef) -> Option<u32> {
        self.resolve(r)
    }

    /// Résout `GameEntity` ou un nom de joueur vers un identifiant d'entité.
    fn resolve_name(&mut self, n: &str) -> Option<u32> {
        if n == "GameEntity" {
            return Some(self.game_entity);
        }
        if let Some(p) = self.players.iter().find(|p| p.name == n) {
            return Some(p.entity_id);
        }
        if n == "UNKNOWN HUMAN PLAYER" {
            // Le nom de l'adversaire est masqué au début : c'est le joueur sans nom.
            let unnamed: Vec<_> = self.players.iter().filter(|p| p.name.is_empty()).collect();
            if unnamed.len() == 1 {
                return Some(unnamed[0].entity_id);
            }
            return None;
        }
        // Nom encore inconnu : on l'attribue au seul joueur sans nom (ou nommé « UNKNOWN… »).
        let unnamed: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.name.is_empty() || p.name == "UNKNOWN HUMAN PLAYER")
            .map(|(i, _)| i)
            .collect();
        if unnamed.len() == 1 {
            let p = &mut self.players[unnamed[0]];
            p.name = n.to_string();
            return Some(p.entity_id);
        }
        None
    }

    fn set_tag(&mut self, id: u32, tag: &str, value: &str, in_block: bool) {
        let v = power::tag_value(tag, value);
        let game_entity = self.game_entity;
        let e = self.ensure(id);
        let prev = e.tag(tag);
        e.tags.insert(tag.to_string(), v);
        match tag {
            "CONTROLLER" if e.original_controller == 0 => e.original_controller = v as u32,
            "CREATOR" | "DISPLAYED_CREATOR" if v > 0 && e.creator.is_none() => {
                e.creator = Some(v as u32)
            }
            _ => {}
        }
        // Draguer : les cartes du bas du deck sont montrées par des copies qui pointent vers
        // elles (LINKED_ENTITY / COPIED_FROM_ENTITY_ID) — HDT : TagChangeActions.OnDredge.
        if (tag == "LINKED_ENTITY" || tag == "COPIED_FROM_ENTITY_ID") && v > 0 && self.in_dredge_block() {
            let target = v as u32;
            let copy_card = self.entities.get(&id).map(|e| e.card_id.clone()).unwrap_or_default();
            if self.entities.get(&target).map(|t| t.zone() == zone::DECK).unwrap_or(false) {
                self.reveal_counter += 1;
                let n = self.reveal_counter;
                let t = self.entities.get_mut(&target).unwrap();
                if t.deck_index == 0 {
                    t.deck_index = -n;
                }
                if t.card_id.is_empty() && !copy_card.is_empty() {
                    t.card_id = copy_card;
                }
            }
        }
        if tag == "ZONE" && prev != v {
            if in_block {
                self.pending_zone.push((id, prev, v));
            } else {
                self.zone_change(id, prev, v);
            }
        }
        // Début de tour d'un joueur : CURRENT_PLAYER passe à 1 sur son entité joueur.
        if tag == "CURRENT_PLAYER" && v == 1 && prev != 1 {
            if let Some(pid) = self.player_id_of_entity(id) {
                self.on_turn_start(pid);
            }
        }
        // Dégâts subis par un héros
        if (tag == "DAMAGE" || tag == "ARMOR") && prev != v {
            let (is_hero, in_play, controller, card_id) = {
                let e = &self.entities[&id];
                (
                    e.card_type() == crate::cards::CTYPE_HERO,
                    e.zone() == zone::PLAY,
                    e.controller(),
                    e.card_id.clone(),
                )
            };
            let lost = if tag == "DAMAGE" { v - prev } else { prev - v };
            if is_hero && in_play && lost > 0 && !self.setup {
                self.stats.entry(controller).or_default().damage_taken += lost;
                let turn = self.turn();
                self.events.push(GameEvent {
                    kind: EventKind::HeroDamaged,
                    entity: id,
                    player_id: controller,
                    card_id,
                    turn,
                    target: 0,
                });
            }
        }
        if id == game_entity {
            if tag == "STEP" && v >= 4 {
                // BEGIN_MULLIGAN ou plus tard : la mise en place est terminée.
                self.setup = false;
            }
            if tag == "STATE" && v == 3 {
                self.ended = true;
                self.end_time = Some(self.now);
                self.close_turn();
            }
        }
        if tag == "MULLIGAN_STATE" && v >= 1 {
            self.setup = false;
        }
    }

    fn flush_pending(&mut self) {
        let pending = std::mem::take(&mut self.pending_zone);
        for (id, prev, v) in pending {
            self.zone_change(id, prev, v);
        }
    }

    fn mulligan_done(&self, player_id: u32) -> bool {
        self.player_entity(player_id)
            .map(|e| e.tag("MULLIGAN_STATE") >= 4)
            .unwrap_or(false)
    }

    fn zone_change(&mut self, id: u32, prev: i32, v: i32) {
        if self.players.iter().any(|p| p.entity_id == id) || id == self.game_entity {
            return;
        }
        let turn = self.turn();
        let setup = self.setup;
        let block_play = self
            .blocks
            .last()
            .map(|b| b.block_type == "PLAY")
            .unwrap_or(false)
            || self
                .blocks
                .iter()
                .any(|b| b.block_type == "PLAY" && b.entity == id);
        let Some(e) = self.entities.get(&id) else {
            return;
        };
        let controller = e.controller();
        if e.card_type() == 6 {
            return; // enchantements : bruit
        }
        let card_id = e.card_id.clone();
        let ctype = e.card_type();
        let mulligan_done = self.mulligan_done(controller);
        let block_source = self.blocks.last().map(|b| b.entity).filter(|&b| {
            b != 0
                && b != id
                && b != self.game_entity
                && !self.players.iter().any(|p| p.entity_id == b)
        });

        // Arrivée sur le plateau : ordre global (serviteurs, armes, lieux).
        if v == zone::PLAY && prev != zone::PLAY && matches!(ctype, 4 | 7 | 39) {
            self.board_counter += 1;
            let n = self.board_counter;
            self.entities.get_mut(&id).unwrap().play_order = Some(n);
        }
        if prev == zone::DECK && v != zone::DECK {
            self.entities.get_mut(&id).unwrap().deck_index = 0;
        }
        if v == zone::DECK && prev != zone::DECK && !setup {
            self.deck_counter += 1;
            let n = self.deck_counter;
            let e = self.entities.get_mut(&id).unwrap();
            e.deck_seq = n;
            e.put_in_deck_by = block_source;
        }
        if let Some(a) = cthun_ability(&card_id) {
            if v == zone::GRAVEYARD || v == zone::PLAY {
                self.cthun_used.entry(controller).or_default().insert(a);
            }
        }
        // Mort d'un serviteur
        if prev == zone::PLAY && v == zone::GRAVEYARD && ctype == 4 {
            self.events.push(GameEvent {
                kind: EventKind::Death,
                entity: id,
                player_id: controller,
                card_id: card_id.clone(),
                turn,
                target: 0,
            });
        }

        let kind = match (prev, v) {
            (zone::INVALID, zone::DECK) | (zone::INVALID, zone::HAND) if setup => {
                // Anciens journaux : les cartes du joueur local sont créées avec leur CardID.
                if self.friendly.is_none()
                    && !card_id.is_empty()
                    && card_id != "GAME_005"
                    && controller != 0
                {
                    self.friendly = Some(controller);
                }
                if card_id != "GAME_005" {
                    self.entities.get_mut(&id).unwrap().in_starting_deck = true;
                }
                return;
            }
            (zone::INVALID, _) if setup => return,
            (zone::INVALID, zone::HAND) => Some(EventKind::CreatedInHand),
            (zone::INVALID, zone::DECK)
            | (zone::SETASIDE, zone::DECK)
            | (zone::REMOVEDFROMGAME, zone::DECK) => Some(EventKind::CreatedInDeck),
            (zone::DECK, zone::HAND) => Some(EventKind::Draw),
            (zone::DECK, zone::PLAY) => Some(EventKind::DeckToPlay),
            (zone::DECK, zone::GRAVEYARD) => Some(EventKind::DeckDiscard),
            (zone::DECK, zone::SETASIDE) | (zone::DECK, zone::REMOVEDFROMGAME) => {
                if setup {
                    None
                } else {
                    Some(EventKind::RemovedFromDeck)
                }
            }
            (zone::DECK, zone::SECRET) => Some(EventKind::SecretPlayed),
            (zone::HAND, zone::PLAY) if block_play => Some(EventKind::Play),
            (zone::HAND, zone::PLAY) => Some(EventKind::HandToPlay),
            (zone::HAND, zone::SECRET) => Some(EventKind::SecretPlayed),
            (zone::HAND, zone::GRAVEYARD)
            | (zone::HAND, zone::SETASIDE)
            | (zone::HAND, zone::REMOVEDFROMGAME) => {
                if block_play && self.blocks.last().map(|b| b.entity == id).unwrap_or(false) {
                    Some(EventKind::Play) // sort joué qui file directement au cimetière
                } else {
                    Some(EventKind::Discard)
                }
            }
            (zone::HAND, zone::DECK) if !mulligan_done => Some(EventKind::Mulligan),
            (zone::HAND, zone::DECK) => Some(EventKind::ReturnToDeck),
            (zone::PLAY, zone::HAND)
            | (zone::SECRET, zone::HAND)
            | (zone::GRAVEYARD, zone::HAND) => Some(EventKind::ReturnToHand),
            (zone::SETASIDE, zone::HAND) | (zone::REMOVEDFROMGAME, zone::HAND) => {
                Some(EventKind::CreatedInHand)
            }
            _ => None,
        };
        let Some(kind) = kind else { return };
        let replacement = kind == EventKind::Draw
            && match self.mulligan_pending.get_mut(&controller) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    true
                }
                _ => false,
            };
        if kind == EventKind::Mulligan {
            *self.mulligan_pending.entry(controller).or_default() += 1;
        }
        // Surpioche : carte brûlée depuis le deck alors que la main est pleine.
        if kind == EventKind::DeckDiscard {
            let max_hand = self
                .player_entity(controller)
                .map(|e| e.tag("MAXHANDSIZE"))
                .filter(|&m| m > 0)
                .unwrap_or(10) as usize;
            if self.hand(controller).len() >= max_hand {
                self.stats.entry(controller).or_default().overdraw += 1;
            }
        }
        if kind == EventKind::Play && ctype == crate::cards::CTYPE_SPELL {
            self.stats.entry(controller).or_default().spells_played += 1;
        }
        if kind == EventKind::Draw {
            self.last_drawn.insert(controller, id);
        }
        {
            let e = self.entities.get_mut(&id).unwrap();
            match kind {
                EventKind::Draw | EventKind::CreatedInHand => {
                    e.mulliganed = replacement;
                    if !mulligan_done {
                        e.mulligan_offered = true;
                        e.kept = true;
                    }
                    if kind == EventKind::Draw {
                        e.was_drawn = true;
                        if mulligan_done {
                            e.drawn_by = block_source;
                        }
                    }
                    // Main de départ (avant la fin du mulligan) : pas de numéro de tour.
                    e.drawn_turn = if mulligan_done { Some(turn) } else { None };
                    if kind == EventKind::CreatedInHand && !e.in_starting_deck {
                        e.created = true;
                    }
                }
                EventKind::Mulligan => {
                    e.mulliganed = false;
                    e.kept = false;
                }
                EventKind::Play | EventKind::SecretPlayed => e.was_played = true,
                EventKind::ReturnToHand => {
                    e.returned_to_hand = true;
                    e.drawn_turn = Some(turn);
                }
                _ => {}
            }
        }
        self.events.push(GameEvent {
            kind,
            entity: id,
            player_id: controller,
            card_id,
            turn,
            target: 0,
        });
    }

    fn on_turn_start(&mut self, player_id: u32) {
        self.close_turn();
        self.stats.entry(player_id).or_default().turns += 1;
        self.turn_player = Some(player_id);
        self.turn_start = Some(self.now);
        let turn = self.turn();
        self.events.push(GameEvent {
            kind: EventKind::TurnStart,
            entity: 0,
            player_id,
            card_id: String::new(),
            turn,
            target: 0,
        });
    }

    /// Termine le chronométrage du tour en cours.
    fn close_turn(&mut self) {
        if let (Some(p), Some(start)) = (self.turn_player, self.turn_start) {
            let d = secs_between(start, self.now);
            let st = self.stats.entry(p).or_default();
            st.time_used += d;
            st.timed_turns += 1;
            st.longest_turn = st.longest_turn.max(d);
            if d >= 65.0 {
                st.long_turns += 1;
            }
        }
        self.turn_start = None;
    }

    /// Met à jour l'horloge (horodatage de la ligne de journal en cours).
    pub fn set_time(&mut self, t: f64) {
        if self.start_time.is_none() {
            self.start_time = Some(t);
        }
        self.now = t;
    }

    /// Durée réglementaire du tour en cours (tag TIMEOUT du joueur, 75 s par défaut).
    pub fn turn_timeout(&self) -> f64 {
        self.turn_player
            .and_then(|p| self.player_entity(p))
            .map(|e| e.tag("TIMEOUT"))
            .filter(|&t| t > 0)
            .unwrap_or(75) as f64
    }

    /// Enchantements actifs rattachés à un joueur ou à son héros.
    pub fn active_effects(&self, player_id: u32) -> Vec<&Entity> {
        let pe = self.player(player_id).map(|p| p.entity_id).unwrap_or(0);
        let hero = self
            .player_entity(player_id)
            .map(|e| e.tag("HERO_ENTITY") as u32)
            .unwrap_or(0);
        let mut seen = std::collections::HashSet::new();
        self.entities
            .values()
            .filter(|e| {
                e.card_type() == crate::cards::CTYPE_ENCHANTMENT
                    && e.zone() == zone::PLAY
                    && !e.card_id.is_empty()
                    && {
                        let a = e.tag("ATTACHED") as u32;
                        a != 0 && (a == pe || a == hero)
                    }
            })
            .filter(|e| seen.insert(e.card_id.clone()))
            .collect()
    }

    /// Serviteurs d'un joueur sur le plateau, de gauche à droite.
    pub fn board(&self, player_id: u32) -> Vec<&Entity> {
        let mut b: Vec<_> = self
            .entities_of(player_id)
            .filter(|e| e.zone() == zone::PLAY && e.card_type() == crate::cards::CTYPE_MINION)
            .collect();
        b.sort_by_key(|e| e.tag("ZONE_POSITION"));
        b
    }

    /// Arme équipée.
    pub fn weapon(&self, player_id: u32) -> Option<&Entity> {
        self.entities_of(player_id)
            .find(|e| e.zone() == zone::PLAY && e.card_type() == crate::cards::CTYPE_WEAPON)
    }

    /// Un bloc en cours vient-il d'une carte avec Draguer ?
    fn in_dredge_block(&self) -> bool {
        self.blocks.iter().any(|b| {
            self.entities
                .get(&b.entity)
                .map(|e| e.tag("DREDGE") == 1)
                .unwrap_or(false)
        })
    }

    /// Le joueur a-t-il un serviteur avec Provocation (visible, donc pas camouflé) ?
    pub fn has_taunt(&self, player_id: u32) -> bool {
        self.board(player_id)
            .iter()
            .any(|m| m.tag("TAUNT") == 1 && m.tag("STEALTH") == 0 && m.tag("DORMANT") == 0)
    }

    /// Dégâts que le joueur peut infliger avec son plateau : serviteurs et héros prêts à attaquer
    /// pendant son tour, ou tout ce qui pourra attaquer à son prochain tour sinon.
    pub fn board_attack(&self, player_id: u32) -> i32 {
        // Seulement ce qui peut frapper le héros adverse : pas les serviteurs arrivés ce tour
        // sans Charge (Ruée = serviteurs seulement), ni gelés, ni « ne peut pas attaquer ».
        let my_turn = self.turn_player == Some(player_id);
        let mut total = 0;
        for m in self.board(player_id) {
            let atk = m.tag("ATK");
            if atk <= 0
                || m.tag("CANT_ATTACK") == 1
                || m.tag("CANNOT_ATTACK_HEROES") == 1
                || m.tag("DORMANT") == 1
                || m.tag("UNTOUCHABLE") == 1
                || m.tag("FROZEN") == 1
            {
                continue;
            }
            let wf = m.tag("WINDFURY");
            let max_attacks = if wf >= 3 {
                4
            } else if wf >= 1 {
                2
            } else {
                1
            };
            let attacks = if my_turn {
                let new_this_turn = m.tag("NUM_TURNS_IN_PLAY") == 0 && m.tag("CHARGE") == 0;
                let exhausted = m.tag("EXHAUSTED") == 1 && m.tag("CHARGE") == 0;
                if new_this_turn || exhausted {
                    0
                } else {
                    (max_attacks - m.tag("NUM_ATTACKS_THIS_TURN")).max(0)
                }
            } else {
                max_attacks
            };
            total += atk * attacks;
        }
        if let Some(h) = self.hero_entity(player_id) {
            let atk = h.tag("ATK");
            let blocked = h.tag("FROZEN") == 1 || h.tag("CANT_ATTACK") == 1;
            let can = if my_turn {
                !blocked && h.tag("NUM_ATTACKS_THIS_TURN") == 0
            } else {
                !blocked
            };
            if atk > 0 && can {
                total += atk;
            } else if !my_turn && !blocked {
                if let Some(w) = self.weapon(player_id) {
                    total += w.tag("ATK");
                }
            }
        }
        total
    }

    pub fn entities_of(&self, player_id: u32) -> impl Iterator<Item = &Entity> {
        self.entities
            .values()
            .filter(move |e| e.controller() == player_id)
    }

    /// Nombre de cartes dans le deck d'un joueur.
    pub fn deck_count(&self, player_id: u32) -> usize {
        self.entities_of(player_id)
            .filter(|e| e.zone() == zone::DECK && e.card_type() != 6)
            .count()
    }

    pub fn hand(&self, player_id: u32) -> Vec<&Entity> {
        let mut h: Vec<_> = self
            .entities_of(player_id)
            .filter(|e| e.zone() == zone::HAND)
            .collect();
        h.sort_by_key(|e| e.tag("ZONE_POSITION"));
        h
    }
}

/// Capacités de C'Thun (cartes « BE_013t1 » à « BE_013t4 », « BE_013t6 » = variante de t3).
pub const CTHUN_ABILITIES: [&str; 4] = ["BE_013t1", "BE_013t2", "BE_013t3", "BE_013t4"];

/// Cartes qui permettent de déclencher des capacités de C'Thun.
pub const CTHUN_RELATED: [&str; 7] = [
    "BE_013", "BE_012", "BE_014", "BE_204", "BE_726", "BE_771", "BE_778",
];

/// Identifiant normalisé d'une capacité de C'Thun (versions améliorées comprises).
pub fn cthun_ability(card_id: &str) -> Option<String> {
    let rest = card_id.strip_prefix("BE_013t")?;
    let n = rest.chars().next()?;
    let n = match n {
        '6' => '3',
        '1'..='4' => n,
        _ => return None,
    };
    Some(format!("BE_013t{n}"))
}

/// Écart en secondes entre deux horodatages « secondes depuis minuit » (passage de minuit géré).
pub fn secs_between(a: f64, b: f64) -> f64 {
    let d = b - a;
    if d < -43200.0 {
        d + 86400.0
    } else {
        d.max(0.0)
    }
}

/// `10:48:03.7428683` -> secondes depuis minuit.
pub fn parse_log_time(t: &str) -> Option<f64> {
    let mut it = t.split(':');
    let h: f64 = it.next()?.parse().ok()?;
    let m: f64 = it.next()?.parse().ok()?;
    let s: f64 = it.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{parse_power_body, split_line};

    fn run(lines: &[&str]) -> Game {
        let mut g = Game::new();
        for l in lines {
            let r = split_line(l).unwrap();
            if let Some(t) = parse_log_time(r.time) {
                g.set_time(t);
            }
            g.apply(parse_power_body(r.body));
        }
        g.flush();
        g
    }

    #[test]
    fn local_player_from_visible_name() {
        // Effet de début de partie : une carte ADVERSE (joueur 1) est révélée en premier.
        let mut g = run(&[
            "D 00:00:00.0 GameState.DebugPrintPower() - CREATE_GAME",
            "D 00:00:00.0 GameState.DebugPrintPower() -     GameEntity EntityID=1",
            "D 00:00:00.0 GameState.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]",
            "D 00:00:00.0 GameState.DebugPrintPower() -     Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]",
            "D 00:00:00.0 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=4 CardID=",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=DECK",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=CONTROLLER value=1",
            "D 00:00:00.0 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=4 CardID=JAIL_430",
        ]);
        assert_eq!(g.friendly, Some(1)); // ancienne heuristique : trompée
        g.apply_info(GameInfoLine::PlayerName { player_id: 1, name: "UNKNOWN HUMAN PLAYER".into() });
        g.apply_info(GameInfoLine::PlayerName { player_id: 2, name: "Moi#1234".into() });
        assert_eq!(g.friendly, Some(2));
    }

    #[test]
    fn dredge_reveals_bottom_then_top() {
        let pre = "D 00:00:00.0 GameState.DebugPrintPower() - ";
        let mut lines: Vec<String> = vec![
            "CREATE_GAME".into(),
            "    GameEntity EntityID=1".into(),
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]".into(),
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]".into(),
        ];
        for id in 4..=8 {
            lines.push(format!("FULL_ENTITY - Creating ID={id} CardID="));
            lines.push("    tag=ZONE value=DECK".into());
            lines.push("    tag=CONTROLLER value=1".into());
        }
        lines.extend([
            "FULL_ENTITY - Creating ID=9 CardID=TSC_001".to_string(),
            "    tag=ZONE value=HAND".into(),
            "    tag=CONTROLLER value=1".into(),
            "    tag=DREDGE value=1".into(),
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION".into(),
            "BLOCK_START BlockType=POWER Entity=[entityName=X id=9 zone=PLAY zonePos=1 cardId=TSC_001 player=1] EffectCardId= EffectIndex=0 Target=0 SubOption=-1".into(),
            "FULL_ENTITY - Creating ID=20 CardID=CS2_029".into(),
            "    tag=ZONE value=SETASIDE".into(),
            "    tag=CONTROLLER value=1".into(),
            "TAG_CHANGE Entity=20 tag=LINKED_ENTITY value=6".into(),
            "FULL_ENTITY - Creating ID=21 CardID=CS2_032".into(),
            "    tag=ZONE value=SETASIDE".into(),
            "    tag=CONTROLLER value=1".into(),
            "TAG_CHANGE Entity=21 tag=LINKED_ENTITY value=7".into(),
            "SHOW_ENTITY - Updating Entity=7 CardID=CS2_032".into(),
            "    tag=ZONE value=DECK".into(),
            "    tag=CONTROLLER value=1".into(),
            "BLOCK_END".into(),
        ]);
        let refs: Vec<String> = lines.iter().map(|l| format!("{pre}{l}")).collect();
        let r: Vec<&str> = refs.iter().map(|s| s.as_str()).collect();
        let g = run(&r);
        assert!(g.entities[&6].deck_index < 0, "6 au fond");
        assert_eq!(g.entities[&6].card_id, "CS2_029");
        assert!(g.entities[&7].deck_index > 0, "7 sur le dessus");
        // mélange : positions perdues
        let mut lines2 = refs.clone();
        lines2.push(format!("{pre}    SHUFFLE_DECK PlayerID=1"));
        let r2: Vec<&str> = lines2.iter().map(|s| s.as_str()).collect();
        let g2 = run(&r2);
        assert_eq!(g2.entities[&7].deck_index, 0);
    }

    #[test]
    fn draw_and_play() {
        let g = run(&[
            "D 00:00:00.0 GameState.DebugPrintPower() - CREATE_GAME",
            "D 00:00:00.0 GameState.DebugPrintPower() -     GameEntity EntityID=1",
            "D 00:00:00.0 GameState.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]",
            "D 00:00:00.0 GameState.DebugPrintPower() -     Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]",
            "D 00:00:00.0 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=4 CardID=",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=DECK",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=CONTROLLER value=1",
            "D 00:00:00.0 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=5 CardID=",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=DECK",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=CONTROLLER value=2",
            "D 00:00:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "D 00:00:00.0 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=4 CardID=CS2_029",
            "D 00:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=HAND",
            "D 00:00:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=5 tag=ZONE value=HAND",
            "D 00:00:00.0 GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[entityName=Fireball id=4 zone=HAND zonePos=1 cardId=CS2_029 player=1] EffectCardId= EffectIndex=0 Target=0 SubOption=-1",
            "D 00:00:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Fireball id=4 zone=HAND zonePos=1 cardId=CS2_029 player=1] tag=ZONE value=PLAY",
            "D 00:00:00.0 GameState.DebugPrintPower() - BLOCK_END",
        ]);
        assert_eq!(g.friendly, Some(1));
        assert!(g.entities[&4].in_starting_deck);
        let kinds: Vec<_> = g
            .events
            .iter()
            .map(|e| (e.kind.clone(), e.entity))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (EventKind::Draw, 4),
                (EventKind::Draw, 5),
                (EventKind::Play, 4)
            ]
        );
        assert_eq!(g.deck_count(1), 0);
    }

    #[test]
    fn turns_per_player_and_board_order() {
        let g = run(&[
            "D 10:00:00.0 GameState.DebugPrintPower() - CREATE_GAME",
            "D 10:00:00.0 GameState.DebugPrintPower() -     GameEntity EntityID=1",
            "D 10:00:00.0 GameState.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]",
            "D 10:00:00.0 GameState.DebugPrintPower() -     Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]",
            "D 10:00:00.0 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=4 CardID=",
            "D 10:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=DECK",
            "D 10:00:00.0 GameState.DebugPrintPower() -     tag=CONTROLLER value=1",
            "D 10:00:00.0 GameState.DebugPrintPower() -     tag=CARDTYPE value=MINION",
            "D 10:00:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "D 10:00:00.0 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=4 CardID=CS2_182",
            "D 10:00:00.0 GameState.DebugPrintPower() -     tag=ZONE value=HAND",
            "D 10:00:01.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=1",
            "D 10:00:30.0 GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=4 EffectCardId= EffectIndex=0 Target=0 SubOption=-1",
            "D 10:00:30.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=4 tag=ZONE value=PLAY",
            "D 10:00:30.0 GameState.DebugPrintPower() - BLOCK_END",
            "D 10:00:41.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=0",
            "D 10:00:41.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=3 tag=CURRENT_PLAYER value=1",
            "D 10:01:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=3 tag=CURRENT_PLAYER value=0",
            "D 10:01:00.0 GameState.DebugPrintPower() - TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=1",
        ]);
        assert_eq!(g.turns_of(1), 2);
        assert_eq!(g.turns_of(2), 1);
        assert_eq!(g.entities[&4].play_order, Some(1));
        // Temps : tour 1 du joueur 1 = 40 s, tour de l'adversaire = 19 s
        assert!((g.stats_of(1).time_used - 40.0).abs() < 0.01);
        assert!((g.stats_of(2).time_used - 19.0).abs() < 0.01);
        assert!(g.entities[&4].was_played);
        assert!(g.entities[&4].kept);
    }
}

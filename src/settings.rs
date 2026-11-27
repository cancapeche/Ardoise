//! Réglages et decks de l'utilisateur, stockés en JSON dans le dossier de données.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cards::Lang;
use crate::ranked::Rank;
use crate::tracker::Deck;

pub fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Ardoise"))
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct OverlayPos {
    pub x: f32,
    pub y: f32,
}

/// Blocs de l'overlay « mon deck », dans l'ordre d'affichage choisi.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PlayerSection {
    Title,
    Wins,
    Session,
    TopCards,
    Cards,
    BottomCards,
    Sideboards,
    CardCounter,
    DrawChances,
    Legend,
}

impl PlayerSection {
    pub fn label(self) -> &'static str {
        match self {
            PlayerSection::Title => "Nom du deck",
            PlayerSection::Wins => "Bilan du deck",
            PlayerSection::Session => "Session classée du jour (bilan, série)",
            PlayerSection::TopCards => "Cartes connues en haut du deck",
            PlayerSection::Cards => "Liste des cartes",
            PlayerSection::BottomCards => "Cartes connues en bas du deck",
            PlayerSection::Sideboards => "Cartes annexes (groupe d'E.T.C.…)",
            PlayerSection::CardCounter => "Main / deck",
            PlayerSection::DrawChances => "Chances de pioche",
            PlayerSection::Legend => "Objectif Légende",
        }
    }
    pub fn all() -> Vec<(PlayerSection, bool)> {
        use PlayerSection::*;
        [
            Title,
            Wins,
            Session,
            TopCards,
            Cards,
            BottomCards,
            Sideboards,
            CardCounter,
            DrawChances,
            Legend,
        ]
        .into_iter()
        .map(|s| (s, true))
        .collect()
    }
}

/// Blocs de l'overlay adversaire.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum OpponentSection {
    Winrate,
    Cards,
    CardCounter,
    DrawChances,
    /// Section supprimée (ex. l'ancien « deck probable ») lue dans un ancien settings.json :
    /// retirée au chargement.
    #[serde(other)]
    Removed,
}

impl OpponentSection {
    pub fn label(self) -> &'static str {
        match self {
            OpponentSection::Winrate => "Mon bilan contre cette classe",
            OpponentSection::Cards => "Cartes jouées / main",
            OpponentSection::CardCounter => "Main / deck",
            OpponentSection::DrawChances => "Chances de pioche",
            OpponentSection::Removed => "",
        }
    }
    pub fn all() -> Vec<(OpponentSection, bool)> {
        use OpponentSection::*;
        [Winrate, Cards, CardCounter, DrawChances]
            .into_iter()
            .map(|s| (s, true))
            .collect()
    }
}

/// Rang classé suivi par Ardoise pour un format.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RankState {
    pub rank: Rank,
    /// Mois de la saison (AAAA-MM) auquel le rang se rapporte.
    pub season: String,
    /// Série de victoires en cours (pour le suivi du rang).
    pub streak: u32,
    /// Bonus d'étoiles de la saison (×N par victoire) ; 0 ou 1 = aucun. Baisse de 1 à chaque
    /// palier atteint.
    #[serde(default)]
    pub star_bonus: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hs_dir: Option<PathBuf>,
    pub lang: Lang,
    pub decks: Vec<Deck>,
    /// Nom du deck actif (choisi à la main ou détecté).
    pub active_deck: Option<String>,
    /// Utiliser automatiquement le deck sélectionné en jeu (Decks.log).
    pub auto_deck: bool,
    /// Ajouter automatiquement à la liste les decks de la collection vus dans Decks.log.
    pub import_collection: bool,
    pub show_player_overlay: bool,
    pub show_opponent_overlay: bool,
    /// Fenêtres « surpioche Godfrey » (cartes en attente de place en main).
    pub godfrey_windows: bool,
    /// Overlays verrouillés : les clics passent à travers vers le jeu.
    pub overlay_locked: bool,
    pub overlay_opacity: f32,
    /// Ancienne échelle commune (v0.1), reprise pour les deux overlays.
    pub overlay_scale: f32,
    pub player_pos: Option<OverlayPos>,
    pub opponent_pos: Option<OverlayPos>,
    pub show_draw_chance: bool,
    /// « Retirer les cartes dont il ne reste aucun exemplaire ».
    pub hide_empty_rows: bool,

    // ---- Général
    pub hide_all: bool,
    pub hide_in_menu: bool,
    pub hide_in_spectator: bool,
    pub show_gameplay_in_background: bool,
    pub show_menu_in_background: bool,
    pub hide_decks: bool,
    pub hide_timers: bool,
    pub card_tooltips: bool,
    pub flavor_on_hover: bool,
    pub board_order: bool,
    /// Petit panneau « Objectif Légende » posé sur le jeu (déplaçable).
    pub legend_panel: bool,
    pub card_images: bool,
    /// Couche posée sur le jeu (compteurs, chrono, secrets, âge des cartes…).
    pub board_layer: bool,
    /// Décalage choisi à la souris pour chaque élément d'overlay, en fraction de la taille
    /// de la fenêtre du jeu (clé = nom de l'élément).
    pub offsets: BTreeMap<String, (f32, f32)>,
    /// Taille choisie à la souris pour les listes (largeur, hauteur max), en points.
    pub list_sizes: BTreeMap<String, (f32, f32)>,
    /// Fenêtres dont la hauteur choisie est un maximum (Alt + étirer) et non une taille fixe.
    pub list_max: std::collections::BTreeSet<String>,
    /// Statistiques : ne pas compter les parties à 0 tour.
    pub ignore_zero_turns: bool,
    /// Statistiques : ne pas compter les parties jouées avec un autre deck que celui enregistré.
    pub ignore_wrong_deck: bool,
    /// OutFinder : pool des cartes aléatoires dans l'aperçu de carte.
    pub outfinder: bool,
    /// Notifications : clignotement (et son) au début de mon tour, bulle de résultat.
    pub notify_turn_flash: bool,
    pub notify_turn_sound: bool,
    pub notify_result: bool,
    /// Zone de notification (Windows).
    pub tray_icon: bool,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub start_in_tray: bool,
    /// Listes dans des fenêtres Windows normales (2e écran, stream) au lieu de l'overlay.
    pub separate_windows: bool,
    /// Parties enregistrées à l'envers (avant la v0.9) déjà réparées.
    pub swapped_repaired: bool,
    /// Couleurs pour daltoniens (bleu / orange).
    pub colorblind: bool,
    /// Dossier où chercher un installateur plus récent (vide = Téléchargements\ardoise\dist).
    pub update_dir: Option<PathBuf>,
    /// Installer automatiquement (sans fenêtre) un installateur plus récent au démarrage.
    pub auto_update: bool,
    /// Dernière version dont l'installation automatique a été lancée (évite de boucler si elle
    /// échoue).
    pub update_attempt: Option<String>,
    /// Les parties des anciens journaux ont déjà été importées.
    pub old_logs_imported: bool,

    // ---- Mulligan
    pub mulligan_guide: bool,
    pub mulligan_availability: bool,
    pub mulligan_other_modes: bool,
    pub mulligan_auto_show: bool,

    // ---- Joueur
    /// Taille du chrono (molette dessus quand l'overlay est déverrouillé, ou réglage).
    pub timer_scale: f32,
    pub player_scale: f32,
    pub player_effects: bool,
    pub player_counters: bool,
    pub player_related: bool,
    pub player_synergies: bool,
    pub player_max_resources: bool,
    pub player_attack: bool,
    pub player_center: bool,
    pub highlight_in_hand: bool,
    pub highlight_last_drawn: bool,
    pub include_created_in_hand: bool,
    pub player_sections: Vec<(PlayerSection, bool)>,

    // ---- Adversaire
    pub opponent_scale: f32,
    pub opponent_card_age: bool,
    pub opponent_card_marks: bool,
    pub opponent_secrets: bool,
    pub opponent_effects: bool,
    pub opponent_counters: bool,
    pub opponent_related: bool,
    pub opponent_max_resources: bool,
    pub opponent_attack: bool,
    pub opponent_center: bool,
    pub opponent_include_created: bool,
    pub opponent_highlight_discarded: bool,
    pub opponent_deck_any_mode: bool,
    pub opponent_sections: Vec<(OpponentSection, bool)>,

    // ---- Classé
    /// Rang par format (`FT_STANDARD`, `FT_WILD`…).
    pub ranks: BTreeMap<String, RankState>,
    /// Appliquer les séries de victoires au suivi automatique du rang.
    pub rank_track_streaks: bool,
    /// Nombre minimum de parties classées avec le deck pour utiliser son propre winrate.
    pub legend_min_games: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hs_dir: None,
            lang: Lang::Fr,
            decks: Vec::new(),
            active_deck: None,
            auto_deck: true,
            import_collection: true,
            show_player_overlay: true,
            show_opponent_overlay: true,
            godfrey_windows: true,
            overlay_locked: false,
            overlay_opacity: 0.88,
            overlay_scale: 1.0,
            player_pos: None,
            opponent_pos: None,
            show_draw_chance: true,
            hide_empty_rows: false,

            hide_all: false,
            hide_in_menu: true,
            hide_in_spectator: true,
            show_gameplay_in_background: false,
            show_menu_in_background: false,
            hide_decks: false,
            hide_timers: false,
            card_tooltips: true,
            flavor_on_hover: true,
            board_order: false,
            legend_panel: true,
            card_images: true,
            board_layer: true,
            offsets: BTreeMap::new(),
            list_sizes: BTreeMap::new(),
            list_max: Default::default(),
            ignore_zero_turns: true,
            ignore_wrong_deck: true,
            outfinder: true,
            notify_turn_flash: true,
            notify_turn_sound: false,
            notify_result: true,
            tray_icon: true,
            minimize_to_tray: false,
            close_to_tray: false,
            start_in_tray: false,
            separate_windows: false,
            swapped_repaired: false,
            colorblind: false,
            update_dir: None,
            auto_update: true,
            update_attempt: None,
            old_logs_imported: false,

            mulligan_guide: true,
            mulligan_availability: true,
            mulligan_other_modes: true,
            mulligan_auto_show: true,

            timer_scale: 1.0,
            player_scale: 1.0,
            player_effects: true,
            player_counters: true,
            player_related: true,
            player_synergies: true,
            player_max_resources: true,
            player_attack: true,
            player_center: false,
            highlight_in_hand: false,
            highlight_last_drawn: true,
            include_created_in_hand: true,
            player_sections: PlayerSection::all(),

            opponent_scale: 1.0,
            opponent_card_age: true,
            opponent_card_marks: true,
            opponent_secrets: true,
            opponent_effects: true,
            opponent_counters: true,
            opponent_related: true,
            opponent_max_resources: true,
            opponent_attack: true,
            opponent_center: false,
            opponent_include_created: true,
            opponent_highlight_discarded: true,
            opponent_deck_any_mode: false,
            opponent_sections: OpponentSection::all(),

            ranks: BTreeMap::new(),
            rank_track_streaks: true,
            legend_min_games: 10,
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        data_dir().map(|d| d.join("settings.json"))
    }

    pub fn load() -> Self {
        let mut s: Self = Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        s.normalize();
        s
    }

    /// Complète les listes de sections (nouvelles sections ajoutées par une mise à jour)
    /// et reprend l'ancienne échelle commune.
    pub fn normalize(&mut self) {
        // Nouvelles sections : insérées à leur place par défaut.
        for (i, (sec, on)) in PlayerSection::all().into_iter().enumerate() {
            if !self.player_sections.iter().any(|x| x.0 == sec) {
                let at = i.min(self.player_sections.len());
                self.player_sections.insert(at, (sec, on));
            }
        }
        for (i, (sec, on)) in OpponentSection::all().into_iter().enumerate() {
            if !self.opponent_sections.iter().any(|x| x.0 == sec) {
                let at = i.min(self.opponent_sections.len());
                self.opponent_sections.insert(at, (sec, on));
            }
        }
        let mut seen = std::collections::HashSet::new();
        self.player_sections.retain(|x| seen.insert(x.0));
        let mut seen = std::collections::HashSet::new();
        self.opponent_sections
            .retain(|x| x.0 != OpponentSection::Removed && seen.insert(x.0));
        if (self.overlay_scale - 1.0).abs() > 0.01
            && (self.player_scale - 1.0).abs() < 0.01
            && (self.opponent_scale - 1.0).abs() < 0.01
        {
            self.player_scale = self.overlay_scale;
            self.opponent_scale = self.overlay_scale;
            self.overlay_scale = 1.0;
        }
    }

    pub fn player_section(&self, s: PlayerSection) -> bool {
        self.player_sections
            .iter()
            .find(|x| x.0 == s)
            .map(|x| x.1)
            .unwrap_or(true)
    }

    pub fn opponent_section(&self, s: OpponentSection) -> bool {
        self.opponent_sections
            .iter()
            .find(|x| x.0 == s)
            .map(|x| x.1)
            .unwrap_or(true)
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                // écriture atomique : fichier temporaire puis renommage
                let tmp = p.with_extension("json.tmp");
                if std::fs::write(&tmp, s).is_ok() {
                    let _ = std::fs::rename(&tmp, &p);
                }
            }
        }
    }

    pub fn active(&self) -> Option<&Deck> {
        let name = self.active_deck.as_ref()?;
        self.decks.iter().find(|d| &d.name == name)
    }

    /// Ajoute ou met à jour un deck (même nom ou même code).
    pub fn upsert_deck(&mut self, deck: Deck) -> bool {
        if let Some(d) = self
            .decks
            .iter_mut()
            .find(|d| d.name == deck.name || (deck.deck_id.is_some() && d.deck_id == deck.deck_id))
        {
            if *d == deck {
                return false;
            }
            *d = deck;
            return true;
        }
        self.decks.push(deck);
        true
    }

    /// Rang suivi pour un format (`FT_STANDARD`…).
    pub fn rank(&self, format: &str) -> Option<&RankState> {
        self.ranks.get(format)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_still_load() {
        let json = r#"{"hs_dir":null,"lang":"Fr","decks":[],"overlay_scale":1.2,"show_draw_chance":false}"#;
        let mut s: Settings = serde_json::from_str(json).unwrap();
        s.normalize();
        assert!(!s.show_draw_chance);
        assert!((s.player_scale - 1.2).abs() < 1e-6);
        assert_eq!(s.player_sections.len(), PlayerSection::all().len());
        assert!(s.mulligan_guide);
    }

    #[test]
    fn removed_opponent_section_is_dropped() {
        let json = r#"{"decks":[],"opponent_sections":[["Winrate",true],["Prediction",true],["Cards",false]]}"#;
        let mut s: Settings = serde_json::from_str(json).unwrap();
        s.normalize();
        assert!(!s
            .opponent_sections
            .iter()
            .any(|x| x.0 == OpponentSection::Removed));
        assert_eq!(s.opponent_sections.len(), OpponentSection::all().len());
        assert!(s
            .opponent_sections
            .contains(&(OpponentSection::Cards, false)));
    }
}

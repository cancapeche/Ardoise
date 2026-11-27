//! Ardoise — deck tracker Hearthstone 100 % local.
//!
//! Chaîne de traitement :
//! `logwatch` (lit Power.log / Decks.log) -> `power` (découpe les lignes)
//! -> `processor` / `game` (rejoue les entités et tags) -> `tracker` (vues pour l'overlay)
//! -> `db` (historique SQLite).

pub mod cards;
pub mod core;
pub mod db;
pub mod deckstring;
pub mod game;
pub mod history;
pub mod hsconfig;
pub mod images;
pub mod logwatch;
pub mod outfinder;
pub mod platform;
pub mod power;
pub mod processor;
pub mod ranked;
pub mod settings;
pub mod synergy;
pub mod tracker;
pub mod update;

//! Données factices pour placer les overlays hors partie.
#![allow(unused_imports, private_interfaces)]

use std::collections::HashSet;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, ViewportBuilder,
    ViewportCommand, ViewportId,
};

use ardoise::cards::{class_color, class_name, Card, CardDb, Lang};
use ardoise::core::LegendInfo;
use ardoise::db::{DeckSummary, Stat};
use ardoise::game::{secs_between, Game};
use ardoise::images::Kind;
use ardoise::platform;
use ardoise::ranked::{floor_label, format_duration};
use ardoise::settings::{OpponentSection, PlayerSection, Settings};
use ardoise::tracker::{
    self, BoardBadge, CardRow, Counters, Deck, EffectRow, HandSlot, MaxResources, OpponentView,
    PlayerView, SecretView,
};

use crate::ui::widgets::*;
use crate::ui::{App, Hover};
use super::*;

/// Données factices pour positionner les overlays hors partie.
pub(in crate::ui) fn sample_views(db: &CardDb, deck: Option<&Deck>, lang: Lang) -> (PlayerView, OpponentView) {
    let mk = |id: &str, total: u32, remaining: u32| {
        let c = db.get(id);
        CardRow {
            card_id: id.into(),
            name: c
                .map(|c| c.name(lang).to_string())
                .unwrap_or_else(|| id.into()),
            cost: c.map(|c| c.cost).unwrap_or(0),
            rarity: c.map(|c| c.rarity).unwrap_or(1),
            total,
            remaining,
            draw_chance: remaining as f32 / 20.0,
            ..Default::default()
        }
    };
    let mut rows: Vec<CardRow> = match deck {
        Some(d) => d
            .cards
            .iter()
            .enumerate()
            .map(|(i, (id, n))| mk(id, *n, if i % 3 == 0 { n.saturating_sub(1) } else { *n }))
            .collect(),
        None => vec![
            mk("CS2_029", 2, 1),
            mk("CS2_032", 1, 1),
            mk("LOE_011", 1, 0),
            mk("EX1_279", 1, 1),
        ],
    };
    rows.sort_by(|a, b| a.cost.cmp(&b.cost).then(a.name.cmp(&b.name)));
    if let Some(r) = rows.get_mut(1) {
        r.last_drawn = true;
        r.in_hand = 1;
    }
    let counters = Counters {
        board_attack: 7,
        health: 24,
        armor: 3,
        next_fatigue: 1,
        overdraw: 1,
        spells: 4,
        corpses: 0,
        show_spells: true,
        show_fatigue: false,
        show_overdraw: true,
        show_corpses: false,
        lethal: true,
    };
    let max = MaxResources {
        health: 30,
        mana: 10,
        hand: 10,
    };
    let pv = PlayerView {
        rows,
        deck_count: 20,
        hand_count: 5,
        unknown_in_deck: 0,
        has_list: true,
        top: vec![mk("EX1_279", 1, 1)],
        bottom: vec![],
        sideboards: vec![],
        turns: 5,
        counters: counters.clone(),
        effects: vec![EffectRow {
            card_id: String::new(),
            name: "Exemple d'effet".into(),
            source: None,
            source_id: None,
        }],
        max,
        godfrey_void: ["JAIL_511", "TIME_031"]
            .iter()
            .map(|id| {
                let mut r = mk(id, 1, 1);
                r.cost = (r.cost - 1).max(0);
                r
            })
            .collect(),
        cthun: ardoise::game::CTHUN_ABILITIES
            .iter()
            .enumerate()
            .map(|(i, id)| {
                (
                    id.to_string(),
                    db.get(id)
                        .map(|c| c.name(lang).to_string())
                        .unwrap_or_default(),
                    i % 2 == 0,
                )
            })
            .collect(),
    };
    let secret_names: Vec<(String, String, i32, bool)> = db
        .iter()
        .filter(|c| c.collectible && c.secret && c.class == 4 && db.is_standard(c))
        .take(5)
        .enumerate()
        .map(|(i, c)| (c.id.clone(), c.name(lang).to_string(), c.cost, i % 3 == 1))
        .collect();
    let ov = OpponentView {
        played: vec![mk("CS2_029", 1, 0), mk("EX1_279", 1, 0)],
        created_played: vec![],
        created_rows: vec![],
        hand: (1..=5)
            .map(|i| HandSlot {
                position: i,
                drawn_turn: if i < 4 { None } else { Some(i as u32 * 2) },
                mulliganed: i == 2,
                card: None,
                card_id: None,
                created_by: None,
                mark: match i {
                    2 => 'M',
                    5 => 'c',
                    _ => ' ',
                },
                age: if i < 4 { None } else { Some(i as u32) },
                drawn_by: None,
                created_by_id: (i == 4).then(|| "CS2_029".to_string()),
            })
            .collect(),
        deck_count: 18,
        secrets: vec![format!("Secret ({})", class_name(4, lang))],
        secret_views: vec![SecretView {
            entity: 0,
            known: None,
            known_id: None,
            candidates: secret_names,
        }],
        class: 4,
        name: "Aperçu".into(),
        turns: 5,
        counters: Counters { lethal: false, board_attack: 4, ..counters },
        effects: vec![],
        max,
        deck_rows: None,
        godfrey_void: {
            let mut r = mk("BE_726", 1, 1);
            r.cost = (r.cost - 1).max(0);
            vec![r]
        },
        cthun: vec![],
    };
    (pv, ov)
}

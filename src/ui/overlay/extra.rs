//! Bulle de résultat, panneau Champs de bataille, cache des requêtes.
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

impl App {
    /// Bulle de fin de partie, en haut au centre du jeu, pendant 6 secondes.
    pub(in crate::ui) fn toast_window(&mut self, ctx: &egui::Context) {
        let Some((text, color, t0)) = self.toast.clone() else { return };
        let age = t0.elapsed().as_secs_f32();
        if age > 6.0 {
            self.toast = None;
            return;
        }
        let geo = self.geometry(ctx);
        let size = egui::vec2(300.0, 64.0);
        let pos = Pos2::new(geo.origin.x + geo.size.x / 2.0 - size.x / 2.0, geo.origin.y + geo.y(0.06));
        let alpha = if age < 5.0 { 1.0 } else { 6.0 - age };
        let builder = ViewportBuilder::default()
            .with_title("Ardoise — notification")
            .with_decorations(false)
            .with_transparent(true)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_inner_size(size)
            .with_position(pos)
            .with_mouse_passthrough(true);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("ardoise-toast"), builder, |ctx, _| {
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    let r = ui.max_rect().shrink(2.0);
                    let p = ui.painter();
                    p.rect_filled(r, 8.0, with_alpha(SLATE, 0.95 * alpha));
                    p.rect_stroke(r, 8.0, Stroke::new(2.0_f32, with_alpha(color, alpha)), egui::StrokeKind::Inside);
                    let g = p.layout(text.clone(), FontId::proportional(16.0), with_alpha(CHALK, alpha), r.width() - 16.0);
                    let at = r.center() - g.size() / 2.0;
                    p.galley(at, g, CHALK);
                });
        });
        let _ = platform::colorkey_window("Ardoise — notification");
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

impl App {
    /// Champs de bataille : tour, types de serviteurs en jeu, session.
    pub(in crate::ui) fn bg_window(&mut self, ctx: &egui::Context, geo: Geo) {
        let Some(g) = self.core.proc.game.as_ref() else { return };
        let lang = self.core.settings.lang;
        let cards = &self.core.cards;
        let turn = g.bg_turn();
        let races = g.bg_races_seen(|id| cards.get(id).filter(|c| c.is_minion()).map(|c| c.races.clone()));
        let race_txt = if races.is_empty() {
            "—".to_string()
        } else {
            races.iter().map(|r| ardoise::cards::race_name(*r, lang)).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ")
        };
        let session = self.core.proc.session.clone();
        let sess: Vec<&ardoise::db::GameRecord> = self
            .all_games
            .iter()
            .filter(|x| !session.is_empty() && x.key.starts_with(session.as_str()) && x.placement > 0)
            .collect();
        let (st_sess, _) = ardoise::history::bg_stats(&sess);
        let scale = self.core.settings.player_scale;
        let fit4 = self.fit[4];
        let st = self.row_style(scale * fit4);
        let width = 236.0 * scale;
        let default = Pos2::new(geo.origin.x + geo.x(0.995) - width, geo.origin.y + geo.y(0.02));
        self.list_window(
            ctx,
            4,
            "ardoise-bg",
            "Ardoise — champs de bataille",
            &geo,
            default,
            width,
            geo.origin.y + geo.y(0.6),
            fit4,
            |ui, _tex| {
                header_box(ui, "Champs de bataille", "", Some(turn), ACCENT, &st);
                info_line(ui, format!("Types en jeu : {race_txt}"), CHALK, &st);
                if st_sess.games > 0 {
                    info_line(
                        ui,
                        format!("Session : {} partie(s) · place moy. {:.2}", st_sess.games, st_sess.avg()),
                        CHALK_DIM,
                        &st,
                    );
                }
                Vec::new()
            },
        );
    }
}

/// Format classé de la partie (`FT_…`), pour l'objectif Légende.
pub(in crate::ui) fn format_of(g: &Game) -> Option<String> {
    Some(g.format_type.clone()).filter(|f| f.starts_with("FT_"))
}

#[derive(Default)]
pub struct MullStats {
    pub(in crate::ui) all: Vec<ardoise::db::CardStat>,
    pub(in crate::ui) vs: Vec<ardoise::db::CardStat>,
    pub(in crate::ui) all_class: Vec<ardoise::db::CardStat>,
    pub(in crate::ui) vs_class: Vec<ardoise::db::CardStat>,
}

/// Résultats des requêtes SQLite de l'overlay, recalculés seulement quand la clé change.
#[derive(Default)]
pub struct QueryCache {
    pub(in crate::ui) key: String,
    pub(in crate::ui) met: Option<ardoise::db::Encounter>,
    pub(in crate::ui) summary: Option<DeckSummary>,
    pub(in crate::ui) vs_class: Option<Stat>,
    pub(in crate::ui) mulligan_games: u32,
    pub(in crate::ui) legend: Option<LegendInfo>,
    pub(in crate::ui) mull: Option<MullStats>,
    pub(in crate::ui) session: Option<ardoise::history::Session>,
}

impl QueryCache {
    pub(in crate::ui) fn fill(&mut self, core: &ardoise::core::Core, g: &Game, deck: Option<&Deck>, opp_class: i32, my_class: i32, format: &Option<String>) {
        self.legend = Some(core.legend_info(deck, format.as_deref()));
        let Some(db) = &core.db else { return };
        if let (Some(me), Some(opp)) = (g.friendly_id(), g.opponent_id()) {
            let acc = g.player(opp).map(|p| p.account_lo).unwrap_or(0);
            let mine = g.player(me).map(|p| p.account_lo).unwrap_or(0);
            if acc != 0 && acc != mine {
                let my_name = g.player(me).map(|p| p.name.as_str()).unwrap_or("");
                self.met = db.encounters(acc, my_name, &core.proc.game_key()).ok().filter(|e| e.games > 0);
            }
        }
        let Some(deck) = deck else { return };
        self.summary = db.deck_summary(&deck.name, None).ok();
        self.vs_class = db
            .stats_by_opponent_class(Some(&deck.name))
            .ok()
            .and_then(|v| v.into_iter().find(|x| x.label == opp_class.to_string()));
        if g.in_mulligan() {
            self.mulligan_games = db.mulligan_games(&deck.name).unwrap_or(0);
            self.mull = Some(MullStats {
                all: db.card_stats(&deck.name, None).unwrap_or_default(),
                vs: db.card_stats(&deck.name, Some(opp_class)).unwrap_or_default(),
                all_class: db.card_stats_all_decks(Some(my_class), None).unwrap_or_default(),
                vs_class: db.card_stats_all_decks(Some(my_class), Some(opp_class)).unwrap_or_default(),
            });
        }
    }
}

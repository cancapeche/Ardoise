//! Listes : mon deck, adversaire, surpioche Godfrey.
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

/// Compteurs utiles (pastilles) : fatigue, surpioche, sorts — seulement si une carte s'en sert.
/// PV, cadavres et maximums retirés (0.16).
pub(in crate::ui) fn counter_chips(c: &Counters) -> Vec<(&'static str, String, Color32)> {
    let mut v = Vec::new();
    if c.show_fatigue {
        v.push(("Fatigue", c.next_fatigue.to_string(), CHALK));
    }
    if c.show_spells {
        v.push(("Sorts lancés", c.spells.to_string(), CHALK));
    }
    v
}

/// Section « C'Thun » commune aux deux panneaux ; renvoie la capacité cliquée.
fn cthun_section(
    ui: &mut egui::Ui,
    ab: &[ardoise::tracker::CthunAbility],
    st: &RowStyle,
) -> Option<(String, bool)> {
    if ab.is_empty() {
        return None;
    }
    let used = ab.iter().filter(|a| a.2).count();
    section_head(ui, "C'Thun", Some(&format!("{used}/{}", ab.len())), st);
    let mut clicked = None;
    for (i, (id, name, done)) in ab.iter().enumerate() {
        let r = bullet_row(ui, name, None, Some(*done), *done, false, st);
        let resp = ui.interact(r, ui.id().with(("cthun", i)), Sense::click());
        if resp.clicked() {
            clicked = Some((id.clone(), !done));
        }
    }
    clicked
}

impl App {
    /// Fenêtre « Surpioche · Godfrey » : cartes surpiochées sauvées par Godfrey, le traître,
    /// qui reviendront en main (1 cristal de moins). À part, et seulement s'il y en a.
    pub(in crate::ui) fn godfrey_window(&mut self, ctx: &egui::Context, data: &Data, geo: Geo, mine: bool) {
        let rows = if mine {
            data.pv.as_ref().map(|v| &v.godfrey_void)
        } else {
            data.ov.as_ref().map(|o| &o.godfrey_void)
        };
        let Some(rows) = rows.filter(|r| !r.is_empty()) else {
            return;
        };
        let scale = if mine { self.core.settings.player_scale } else { self.core.settings.opponent_scale };
        let (slot, list_slot, key, title) = if mine {
            (2, 0, "ardoise-godfrey", "Ardoise — surpioche")
        } else {
            (3, 1, "ardoise-godfrey-adv", "Ardoise — surpioche adverse")
        };
        let fit = self.fit[slot];
        let st = self.row_style(scale * fit);
        let width = 228.0 * scale;
        let list_w = 248.0 * scale;
        let default = match self.win_rects[list_slot] {
            Some(r) if mine => Pos2::new(r.min.x - width - 6.0, r.min.y),
            Some(r) => Pos2::new(r.max.x + 6.0, r.min.y),
            None if mine => Pos2::new(geo.origin.x + geo.x(0.995) - list_w - width - 6.0, geo.origin.y + geo.y(0.02)),
            None => Pos2::new(geo.origin.x + geo.x(0.005) + list_w + 6.0, geo.origin.y + geo.y(0.10)),
        };
        let n: u32 = rows.iter().map(|r| r.total).sum();
        let hov = self.list_window(
            ctx,
            slot,
            key,
            title,
            &geo,
            default,
            width,
            geo.origin.y + geo.y(0.95),
            fit,
            |ui, tex| {
                let mut hits = Vec::new();
                panel_header(
                    ui,
                    if mine { "Surpioche" } else { "Surpioche adverse" },
                    &format!("{n} en attente  ·  coûtent 1 de moins"),
                    None,
                    rgb(class_color(9)),
                    &st,
                );
                for r in rows {
                    push_hit(&mut hits, card_row(ui, r, &st, true, RowMarks::default(), tex), r);
                }
                hits
            },
        );
        if hov.is_some() {
            self.hover_next = hov;
        }
    }

    /// Fenêtre « Secrets » : Secrets adverses en jeu et cartes encore possibles (avec leur
    /// image ; les éliminées sont assombries). À part, et seulement s'il y a un Secret.
    pub(in crate::ui) fn secrets_window(&mut self, ctx: &egui::Context, data: &Data, geo: Geo) {
        let Some(o) = data.ov.as_ref().filter(|o| !o.secret_views.is_empty()) else {
            return;
        };
        let scale = self.core.settings.opponent_scale;
        let fit = self.fit[5];
        let mut st = self.row_style(scale * fit);
        st.show_pct = false;
        let width = 228.0 * scale;
        let list_w = 248.0 * scale;
        // à droite du panneau adverse (et de sa surpioche s'il y en a une)
        let shift = if self.core.settings.godfrey_windows && !o.godfrey_void.is_empty() { width + 6.0 } else { 0.0 };
        let default = match self.win_rects[1] {
            Some(r) => Pos2::new(r.max.x + 6.0 + shift, r.min.y),
            None => Pos2::new(geo.origin.x + geo.x(0.005) + list_w + 6.0 + shift, geo.origin.y + geo.y(0.10)),
        };
        let class = o.class;
        let hov = self.list_window(
            ctx,
            5,
            "ardoise-secrets",
            "Ardoise — secrets",
            &geo,
            default,
            width,
            geo.origin.y + geo.y(0.95),
            fit,
            |ui, tex| {
                let mut hits = Vec::new();
                let n = o.secret_views.len();
                panel_header(
                    ui,
                    if n > 1 { "Secrets adverses" } else { "Secret adverse" },
                    &format!("{n} en jeu"),
                    None,
                    rgb(class_color(class)),
                    &st,
                );
                let mk = |id: &str, name: &str, cost: i32, out: bool| CardRow {
                    card_id: id.to_string(),
                    name: name.to_string(),
                    cost,
                    rarity: 1,
                    total: 1,
                    remaining: if out { 0 } else { 1 },
                    ..Default::default()
                };
                for (i, sv) in o.secret_views.iter().enumerate() {
                    if let Some(name) = &sv.known {
                        section_head(ui, &format!("Secret {}", i + 1), Some("révélé"), &st);
                        let r = mk(sv.known_id.as_deref().unwrap_or(""), name, 0, false);
                        push_hit(&mut hits, card_row(ui, &r, &st, true, RowMarks::default(), tex), &r);
                        continue;
                    }
                    let left = sv.candidates.iter().filter(|c| !c.3).count();
                    section_head(ui, &format!("Secret {}", i + 1), Some(&format!("{left} possible(s)")), &st);
                    let mut list: Vec<&(String, String, i32, bool)> = sv.candidates.iter().collect();
                    list.sort_by_key(|c| c.3);
                    for c in list.iter().take(14) {
                        let r = mk(&c.0, &c.1, c.2, c.3);
                        push_hit(&mut hits, card_row(ui, &r, &st, false, RowMarks::default(), tex), &r);
                    }
                    if list.len() > 14 {
                        note_row(ui, &format!("+ {} autres", list.len() - 14), CHALK_DIM, &st);
                    }
                }
                hits
            },
        );
        if hov.is_some() {
            self.hover_next = hov;
        }
    }

    /// Panneau « mon deck » : tout ce qui me concerne dans une seule fenêtre (en-tête, chrono,
    /// compteurs, bilan, objectif Légende, surpioche, haut du deck, liste, bas du deck, C'Thun).
    pub(in crate::ui) fn player_window(&mut self, ctx: &egui::Context, data: &Data, geo: Geo) {
        let Some(v) = &data.pv else { return };
        let s = self.core.settings.clone();
        let scale = s.player_scale;
        let fit = self.fit[0];
        let st = self.row_style(scale * fit);
        let width = 248.0 * scale;
        let area_top = geo.origin.y + geo.y(0.02);
        let area_h = geo.y(0.9);
        let est_h = (self.content_h[0] + 10.0).min(area_h);
        let y = if s.player_center {
            area_top + (area_h - est_h) / 2.0
        } else {
            area_top
        };
        let default = Pos2::new(geo.origin.x + geo.x(0.995) - width, y);
        let hover = self.hover.clone();
        let synergy = &data.synergy;
        let clicked: std::cell::Cell<Option<(String, bool)>> = std::cell::Cell::new(None);
        let hov = self.list_window(
            ctx,
            0,
            "ardoise-joueur",
            "Ardoise — mon deck",
            &geo,
            default,
            width,
            // jusqu'en bas de l'écran, sans recouvrir le bouton des options (coin bas droit)
            geo.origin.y + geo.y(0.955),
            fit,
            |ui, tex| {
                let mut hits = Vec::new();
                let row_marks = |r: &CardRow| RowMarks {
                    in_hand: s.highlight_in_hand && r.in_hand > 0 && !r.created_in_hand,
                    last_drawn: s.highlight_last_drawn && r.last_drawn,
                    synergy: synergy.contains(&r.card_id)
                        && hover.as_ref().map(|h| h.mine).unwrap_or(false),
                    discarded: false,
                };
                let on = |x: PlayerSection| s.player_sections.iter().any(|(p, o)| *p == x && *o);
                if on(PlayerSection::Title) {
                    let sub = if data.menu {
                        format!("{} cartes", v.deck_count)
                    } else {
                        format!(
                            "Deck {}  ·  Main {}{}",
                            v.deck_count,
                            v.hand_count,
                            if v.has_list { "" } else { "  ·  sans liste" }
                        )
                    };
                    let turn = (!data.menu).then_some(v.turns);
                    panel_header(ui, &data.deck_name, &sub, turn, rgb(class_color(data.my_class)), &st);
                }
                if !data.menu && s.player_counters {
                    chip_row(ui, &counter_chips(&v.counters), &st);
                }
                for (sec, on) in &s.player_sections {
                    if !on {
                        continue;
                    }
                    match sec {
                        PlayerSection::Title | PlayerSection::CardCounter => {}
                        PlayerSection::Session => {
                            if let Some(se) = data.session.as_ref().filter(|x| x.wins + x.losses > 0) {
                                let streak = match se.streak {
                                    n if n >= 2 => format!("  ·  série {n} V"),
                                    n if n <= -2 => format!("  ·  série {} D", -n),
                                    _ => String::new(),
                                };
                                info_row(
                                    ui,
                                    "Aujourd'hui",
                                    &format!("{} V – {} D{streak}", se.wins, se.losses),
                                    CHALK_DIM,
                                    if se.wins >= se.losses { win() } else { loss() },
                                    &st,
                                );
                            }
                        }
                        PlayerSection::Wins => {
                            if let Some(sum) = data.summary.as_ref().filter(|x| x.total() > 0) {
                                info_row(
                                    ui,
                                    "Bilan du deck",
                                    &format!(
                                        "{} V – {} D  ·  {:.0} %",
                                        sum.wins,
                                        sum.losses,
                                        sum.winrate() * 100.0
                                    ),
                                    CHALK_DIM,
                                    if sum.winrate() >= 0.5 { win() } else { loss() },
                                    &st,
                                );
                            }
                            if data.menu && s.mulligan_availability {
                                let n = data.mulligan_games;
                                info_row(
                                    ui,
                                    "Guide de mulligan",
                                    &if n >= 20 { format!("prêt ({n} p.)") } else { format!("{n}/20 parties") },
                                    CHALK_DIM,
                                    if n >= 20 { win() } else { CHALK_DIM },
                                    &st,
                                );
                            }
                        }
                        PlayerSection::Legend => {
                            if let Some(l) = &data.legend {
                                section_head(ui, "Objectif Légende", None, &st);
                                for (txt, col) in legend_lines(l) {
                                    match txt.split_once(" : ").filter(|(_, b)| b.chars().count() <= 22) {
                                        Some((a, b)) => info_row(ui, a, b, CHALK_DIM, col, &st),
                                        None => note_row(ui, &txt, col, &st),
                                    }
                                }
                            }
                        }
                        PlayerSection::TopCards => {
                            if !v.top.is_empty() {
                                section_head(ui, "Haut du deck", Some("prochaine pioche"), &st);
                                for r in &v.top {
                                    push_hit(&mut hits, card_row(ui, r, &st, false, RowMarks::default(), tex), r);
                                }
                            }
                        }
                        PlayerSection::Cards => {
                            let left: u32 = v.rows.iter().map(|r| r.remaining).sum();
                            section_head(
                                ui,
                                "Deck",
                                (!data.menu).then(|| format!("{left} restantes")).as_deref(),
                                &st,
                            );
                            for r in &v.rows {
                                if s.hide_empty_rows && r.remaining == 0 {
                                    continue;
                                }
                                push_hit(&mut hits, card_row(ui, r, &st, false, row_marks(r), tex), r);
                            }
                            if !v.has_list && v.unknown_in_deck > 0 {
                                info_row(
                                    ui,
                                    &format!("{} carte(s) pas encore vue(s)", v.unknown_in_deck),
                                    "",
                                    CHALK_DIM,
                                    CHALK_DIM,
                                    &st,
                                );
                            }
                        }
                        PlayerSection::BottomCards => {
                            if !v.bottom.is_empty() {
                                section_head(ui, "Bas du deck", None, &st);
                                for r in &v.bottom {
                                    push_hit(&mut hits, card_row(ui, r, &st, false, RowMarks::default(), tex), r);
                                }
                            }
                        }
                        PlayerSection::Sideboards => {
                            for (owner, rows) in &v.sideboards {
                                section_head(ui, owner, None, &st);
                                for r in rows {
                                    push_hit(&mut hits, card_row(ui, r, &st, false, RowMarks::default(), tex), r);
                                }
                            }
                        }
                        PlayerSection::DrawChances => {
                            if !data.menu && v.deck_count > 0 {
                                let n = v.deck_count as u32;
                                info_row(
                                    ui,
                                    "Pioche",
                                    &format!(
                                        "1 ex. {:.0} %  ·  2 ex. {:.0} %",
                                        tracker::draw_probability(1, n, 1) * 100.0,
                                        tracker::draw_probability(2, n, 1) * 100.0
                                    ),
                                    CHALK_DIM,
                                    CHALK,
                                    &st,
                                );
                            }
                        }
                    }
                }
                if !data.menu {
                    if let Some(c) = cthun_section(ui, &v.cthun, &st) {
                        clicked.set(Some(c));
                    }
                }
                hits
            },
        );
        if let Some((id, val)) = clicked.take() {
            self.cthun_marks.1.insert((CTHUN_KEYS[0], id), val);
            ctx.request_repaint();
        }
        if hov.is_some() {
            self.hover_next = hov;
        }
    }

    /// Panneau « adversaire » : en-tête, déjà croisé, winrate contre sa classe, compteurs,
    /// Secrets possibles, main, cartes jouées, surpioche, C'Thun, chances de pioche.
    pub(in crate::ui) fn opponent_window(&mut self, ctx: &egui::Context, data: &Data, geo: Geo) {
        let Some(o) = &data.ov else { return };
        let s = self.core.settings.clone();
        let scale = s.opponent_scale;
        let fit = self.fit[1];
        let st = self.row_style(scale * fit);
        let width = 248.0 * scale;
        let area_top = geo.origin.y + geo.y(0.10);
        let area_h = geo.y(0.78);
        let est_h = (self.content_h[1] + 10.0).min(area_h);
        let y = if s.opponent_center {
            area_top + (area_h - est_h) / 2.0
        } else {
            area_top
        };
        let default = Pos2::new(geo.origin.x + geo.x(0.005), y);
        let lang = s.lang;
        let clicked: std::cell::Cell<Option<(String, bool)>> = std::cell::Cell::new(None);
        let hov = self.list_window(
            ctx,
            1,
            "ardoise-adversaire",
            "Ardoise — adversaire",
            &geo,
            default,
            width,
            geo.origin.y + geo.y(0.995),
            fit,
            |ui, tex| {
                let mut hits = Vec::new();
                // nom masqué en début de partie : on reprend celui des parties précédentes
                let known = data.met.as_ref().map(|m| m.name.clone()).unwrap_or_default();
                let title = if !o.name.is_empty() && o.name != "UNKNOWN HUMAN PLAYER" {
                    o.name.clone()
                } else if !known.is_empty() {
                    known
                } else {
                    "Adversaire".to_string()
                };
                let sub = format!(
                    "{}  ·  Main {}  ·  Deck {}",
                    class_name(o.class, lang),
                    o.hand.len(),
                    o.deck_count
                );
                panel_header(ui, &title, &sub, Some(o.turns), rgb(class_color(o.class)), &st);
                if let Some(m) = &data.met {
                    info_row(
                        ui,
                        &format!("Déjà croisé {} fois", m.games),
                        &format!("{} V – {} D", m.wins, m.losses),
                        ACCENT,
                        if m.wins >= m.losses { win() } else { loss() },
                        &st,
                    );
                }
                if s.opponent_counters {
                    chip_row(ui, &counter_chips(&o.counters), &st);
                }
                for (sec, on) in &s.opponent_sections {
                    if !on {
                        continue;
                    }
                    match sec {
                        OpponentSection::Winrate => {
                            if let Some(v) = data.vs_class.as_ref().filter(|v| v.total() > 0) {
                                info_row(
                                    ui,
                                    &format!("Contre {}", class_name(o.class, lang)),
                                    &format!("{:.0} %  ·  {} V – {} D", v.winrate() * 100.0, v.wins, v.losses),
                                    CHALK_DIM,
                                    if v.winrate() >= 0.5 { win() } else { loss() },
                                    &st,
                                );
                            }
                        }
                        OpponentSection::Cards => {
                            if !o.hand.is_empty() {
                                section_head(ui, "Main", Some(&format!("{} cartes", o.hand.len())), &st);
                                hits.extend(hand_chips(ui, &o.hand, &st));
                            }
                            match &o.deck_rows {
                                Some(rows) => {
                                    section_head(ui, "Deck renseigné", None, &st);
                                    for r in rows {
                                        if s.hide_empty_rows && r.remaining == 0 {
                                            continue;
                                        }
                                        let marks = RowMarks {
                                            discarded: s.opponent_highlight_discarded && r.discarded,
                                            ..Default::default()
                                        };
                                        push_hit(&mut hits, card_row(ui, r, &st, false, marks, tex), r);
                                    }
                                }
                                None => {
                                    if !o.played.is_empty() {
                                        let n: u32 = o.played.iter().map(|r| r.total).sum();
                                        section_head(ui, "Cartes vues", Some(&n.to_string()), &st);
                                    }
                                    for r in &o.played {
                                        let marks = RowMarks {
                                            discarded: s.opponent_highlight_discarded && r.discarded,
                                            ..Default::default()
                                        };
                                        push_hit(&mut hits, card_row(ui, r, &st, true, marks, tex), r);
                                    }
                                }
                            }
                            if s.opponent_include_created && !o.created_rows.is_empty() {
                                section_head(ui, "Créées et jouées", None, &st);
                                for r in &o.created_rows {
                                    push_hit(&mut hits, card_row(ui, r, &st, true, RowMarks::default(), tex), r);
                                }
                            }
                        }
                        OpponentSection::Removed | OpponentSection::CardCounter => {}
                        OpponentSection::DrawChances => {
                            let deck = o.deck_count as u32;
                            if deck > 0 {
                                let coin = o.hand.iter().any(|h| h.mark == 'c') as u32;
                                let hand = (o.hand.len() as u32).saturating_sub(coin);
                                info_row(
                                    ui,
                                    "Pioche",
                                    &format!(
                                        "1 ex. {:.0} %  ·  2 ex. {:.0} %",
                                        tracker::draw_probability(1, deck, 1) * 100.0,
                                        tracker::draw_probability(2, deck, 1) * 100.0
                                    ),
                                    CHALK_DIM,
                                    CHALK,
                                    &st,
                                );
                                info_row(
                                    ui,
                                    "Prochain tour",
                                    &format!(
                                        "{:.0} %  ·  {:.0} %",
                                        tracker::draw_probability(1, deck + hand, hand + 1) * 100.0,
                                        tracker::draw_probability(2, deck + hand, hand + 1) * 100.0
                                    ),
                                    CHALK_DIM,
                                    CHALK_DIM,
                                    &st,
                                );
                            }
                        }
                    }
                }
                if let Some(c) = cthun_section(ui, &o.cthun, &st) {
                    clicked.set(Some(c));
                }
                hits
            },
        );
        if let Some((id, val)) = clicked.take() {
            self.cthun_marks.1.insert((CTHUN_KEYS[1], id), val);
            ctx.request_repaint();
        }
        if hov.is_some() {
            self.hover_next = hov;
        }
    }
}


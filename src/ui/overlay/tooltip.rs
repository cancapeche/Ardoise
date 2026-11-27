//! Aperçu de carte au survol (image, ambiance, cartes liées, pool OutFinder).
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

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn tooltip(
    p: &egui::Painter,
    geo: &Geo,
    h: &Hover,
    card: &Card,
    lang: Lang,
    img: Option<&egui::TextureHandle>,
    related: &[String],
    pool: Option<&str>,
    s: &Settings,
    k: f32,
    draw: bool,
) -> Rect {
    let row = Rect::from_min_max(geo.local(h.screen_rect.min), geo.local(h.screen_rect.max));
    let flavor = card.flavor(lang);
    if h.in_game {
        // Survol en jeu : texte d'ambiance seulement.
        if flavor.is_empty() {
            return Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0));
        }
        let w = 260.0 * k;
        let g = p.layout(
            flavor.to_string(),
            FontId::proportional(12.0 * k),
            CHALK,
            w - 16.0 * k,
        );
        let r = Rect::from_min_size(
            Pos2::new(row.center().x - w / 2.0, row.min.y - g.size().y - 24.0 * k),
            egui::vec2(w, g.size().y + 16.0 * k),
        );
        if !draw {
            return r;
        }
        p.rect_filled(r, 6.0, with_alpha(SLATE, 0.94));
        p.rect_stroke(
            r,
            6.0,
            Stroke::new(1.0_f32, ACCENT),
            egui::StrokeKind::Inside,
        );
        p.galley(r.min + egui::vec2(8.0 * k, 8.0 * k), g, CHALK);
        return r;
    }
    let w = 250.0 * k;
    let img = if s.card_images { img } else { None };
    let img_h = img.map(|t| {
        let sz = t.size_vec2();
        w * sz.y / sz.x.max(1.0)
    });
    // texte : nom + texte (si pas d'image) + ambiance + cartes liées
    let mut text = String::new();
    if img.is_none() {
        text.push_str(&format!("{} — coût {}\n", card.name(lang), card.cost));
        if !card.text(lang).is_empty() {
            text.push_str(card.text(lang));
            text.push('\n');
        }
    }
    let flavor_txt = if s.flavor_on_hover && !flavor.is_empty() {
        Some(flavor.to_string())
    } else {
        None
    };
    let related_txt = if related.is_empty() {
        None
    } else {
        Some(format!("Cartes liées : {}", related.join(", ")))
    };
    let mut galleys = Vec::new();
    for (t, col) in [
        (Some(text).filter(|t| !t.is_empty()), CHALK),
        (flavor_txt, CHALK_DIM),
        (related_txt, SYNERGY),
        (pool.map(str::to_string), ACCENT),
    ] {
        if let Some(t) = t {
            galleys.push(p.layout(
                t.trim_end().to_string(),
                FontId::proportional(13.0 * k),
                col,
                w - 16.0 * k,
            ));
        }
    }
    let cap = h.caption.as_ref().map(|c| {
        p.layout_no_wrap(
            format!("{c} {}", card.name(lang)),
            FontId::proportional(13.0 * k),
            ACCENT,
        )
    });
    let cap_h = cap.as_ref().map(|g| g.size().y + 10.0 * k).unwrap_or(0.0);
    let text_h: f32 = galleys.iter().map(|g| g.size().y + 6.0 * k).sum();
    let total_h =
        cap_h + img_h.unwrap_or(0.0) + text_h + if galleys.is_empty() { 0.0 } else { 12.0 * k };
    let x = if h.left_side {
        row.max.x + 8.0
    } else {
        row.min.x - w - 8.0
    };
    let y = (row.center().y - total_h / 2.0).clamp(4.0, (geo.size.y - total_h - 4.0).max(4.0));
    let x = x.clamp(4.0, (geo.size.x - w - 4.0).max(4.0));
    let full = Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, total_h));
    if !draw {
        return full;
    }
    // fond sous tout l'aperçu : rien de noir (ni coins transparents de l'image) ne reste visible
    p.rect_filled(full, 8.0, with_alpha(PANEL_BG, 0.96));
    p.rect_stroke(full, 8.0, Stroke::new(1.0_f32, with_alpha(PANEL_EDGE, 1.0)), egui::StrokeKind::Inside);
    let mut cy = y;
    if let Some(g) = cap {
        let r = Rect::from_min_size(Pos2::new(x, cy), egui::vec2(w, cap_h));
        p.with_clip_rect(r)
            .galley(Pos2::new(x + 8.0 * k, cy + 5.0 * k), g, ACCENT);
        cy += cap_h;
    }
    if let (Some(t), Some(ih)) = (img, img_h) {
        p.image(
            t.id(),
            Rect::from_min_size(Pos2::new(x, cy), egui::vec2(w, ih)),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        cy += ih;
    }
    if !galleys.is_empty() {
        let mut ty = cy + 6.0 * k;
        for g in galleys {
            let gh = g.size().y;
            p.galley(Pos2::new(x + 8.0 * k, ty), g, CHALK);
            ty += gh + 6.0 * k;
        }
    }
    full
}

/// Résumé d'un pool pour l'aperçu : nombre de cartes, coût médian, cartes par coût.
pub(in crate::ui) fn pool_summary(p: &ardoise::outfinder::Pool, db: &CardDb, lang: Lang) -> String {
    let kind = if p.spec.discover { "Découverte" } else { "aléatoire" };
    let mut out = format!("OutFinder ({kind}) : {} carte(s)", p.cards.len());
    if let Some(m) = p.median_cost(db) {
        out.push_str(&format!(" · coût médian {m}"));
    }
    let mut by_cost: std::collections::BTreeMap<i32, Vec<String>> = Default::default();
    for id in &p.cards {
        if let Some(c) = db.get(id) {
            by_cost.entry(c.cost.min(10)).or_default().push(c.name(lang).to_string());
        }
    }
    let mut shown = 0;
    for (cost, names) in by_cost {
        if shown >= 40 {
            out.push_str("\n…");
            break;
        }
        let take: Vec<&String> = names.iter().take(40 - shown).collect();
        shown += take.len();
        let more = if names.len() > take.len() { format!(" (+{})", names.len() - take.len()) } else { String::new() };
        out.push_str(&format!(
            "\n{}{} : {}{}",
            cost,
            if cost == 10 { "+" } else { "" },
            take.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "),
            more
        ));
    }
    out
}

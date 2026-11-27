//! Couche « plateau » : compteurs, chrono, secrets, marques, mulligan, objectif Légende.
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
    /// Éléments posés sur le jeu. Chacun a sa propre petite fenêtre transparente, à la taille
    /// de son contenu : une grande fenêtre transparente couvrant le jeu s'affiche en noir sur
    /// certaines configurations Windows (pilote / plein écran fenêtré), les petites non.
    pub(in crate::ui) fn board_layer(&mut self, ctx: &egui::Context, data: &Data, geo: Geo) {
        let s = self.core.settings.clone();
        if !s.board_layer && !self.preview_overlays {
            return;
        }
        // Aperçu uniquement au survol des listes (pas des cartes du jeu).
        let hover = self.hover.clone().filter(|h| !h.in_game);
        let lang = s.lang;
        let k = geo.k();
        let mut floats: Vec<(&'static str, Rect, Box<dyn Fn(&egui::Painter) + '_>)> = Vec::new();
        // Éléments en plusieurs morceaux (une petite fenêtre par marque / par badge) :
        // (clé, groupe de déplacement, zone, dessin).
        let mut pieces: Vec<(
            &'static str,
            &'static str,
            Rect,
            Box<dyn Fn(&egui::Painter) + '_>,
        )> = Vec::new();
        let sref = &s;
        let g = geo;

        if data.in_game {
            if let Some(o) = &data.ov {
                if s.opponent_card_age || s.opponent_card_marks {
                    for (i, (r, txt, mark, _)) in hand_mark_rects(&g, &o.hand, &s, k)
                        .into_iter()
                        .enumerate()
                        .take(AGE_KEYS.len())
                    {
                        pieces.push((
                            AGE_KEYS[i],
                            "ardoise-age",
                            r.expand(1.0),
                            Box::new(move |p| draw_mark(p, r, &txt, mark, k)),
                        ));
                    }
                }
                if s.opponent_attack {
                    let c = Pos2::new(g.sx(0.255), g.y(0.2239));
                    let (atk, lethal) = (o.counters.board_attack, o.counters.lethal);
                    floats.push((
                        "ardoise-atq-adv",
                        Rect::from_center_size(c, Vec2::splat(ATK_BOX * k)),
                        Box::new(move |p| attack_badge(p, c, atk, lethal, false, k)),
                    ));
                }
            }
            if let Some(v) = &data.pv {
                if s.player_attack {
                    let c = Pos2::new(g.sx(0.255), g.y(0.6762));
                    let (atk, lethal) = (v.counters.board_attack, v.counters.lethal);
                    floats.push((
                        "ardoise-atq",
                        Rect::from_center_size(c, Vec2::splat(ATK_BOX * k)),
                        Box::new(move |p| attack_badge(p, c, atk, lethal, true, k)),
                    ));
                }
            }
            if !s.hide_timers {
                if let Some(t) = &data.timers {
                    let kt = k * s.timer_scale.clamp(0.4, 4.0);
                    let pos = Pos2::new(g.x(0.72), g.y(0.445));
                    floats.push((
                        "ardoise-chrono",
                        Rect::from_min_size(pos, egui::vec2(TIMER_W * kt + 1.0, TIMER_H * kt + 1.0)),
                        Box::new(move |p| timer_box(p, pos, t, kt)),
                    ));
                }
            }
            if s.board_order {
                for (i, b) in data.badges.iter().enumerate().take(ORDER_KEYS.len()) {
                    let c = badge_center(&g, b, k);
                    let rank = b.rank;
                    pieces.push((
                        ORDER_KEYS[i],
                        "ardoise-ordre",
                        Rect::from_center_size(c, Vec2::splat(26.0 * k)),
                        Box::new(move |p| draw_badge(p, c, rank, k)),
                    ));
                }
            }
            if s.mulligan_auto_show && !data.mulligan.is_empty() {
                // Disposition du mulligan (étudiée sur HDT, ConstructedMulliganGuide) : bande de
                // 1020 × H/1080 centrée, une colonne par carte, cartes centrées à H/2 − 15.
                let n = data.mulligan.len().min(MULL_KEYS.len());
                let deck_wr = data.summary.as_ref().filter(|x| x.total() > 0).map(|x| x.winrate());
                for (i, r) in data.mulligan.iter().take(n).enumerate() {
                    let rect = mull_rect(&g, i, n);
                    pieces.push((
                        MULL_KEYS[i],
                        "ardoise-mulligan",
                        rect,
                        Box::new(move |p| mull_card_panel(p, rect, r, deck_wr, k)),
                    ));
                }
                let games = data.mulligan_games;
                let tr = mull_title_rect(&g, n, k);
                pieces.push((
                    "ardoise-mull-titre",
                    "ardoise-mulligan",
                    tr,
                    Box::new(move |p| mull_title(p, tr, games, deck_wr, k)),
                ));
            }
        }

        // Aperçu de la carte survolée (fenêtre gardée ouverte, réduite à 1 pixel sans survol,
        // pour éviter de recréer une fenêtre à chaque survol).
        // Survol d'une marque « cadeau » au-dessus de la main adverse : carte créatrice.
        let hover = hover.or_else(|| {
            let o = data.ov.as_ref()?;
            let (cx, cy) = platform::cursor()?;
            let ppp = ctx
                .input(|i| i.viewport().native_pixels_per_point)
                .unwrap_or(1.0)
                .max(0.5);
            let off = s.offsets.get("ardoise-age").copied().unwrap_or((0.0, 0.0));
            let c = g.local(Pos2::new(cx / ppp, cy / ppp))
                - egui::vec2(off.0 * g.size.x, off.1 * g.size.y);
            hand_mark_rects(&g, &o.hand, &s, k)
                .into_iter()
                .find(|(r, ..)| r.contains(c))
                .and_then(|(r, _, _, i)| {
                    let creator = o.hand.get(i)?.created_by_id.clone()?;
                    let r = r.translate(egui::vec2(off.0 * g.size.x, off.1 * g.size.y));
                    Some(Hover {
                        card_id: creator,
                        screen_rect: r.translate(g.origin.to_vec2()),
                        left_side: true,
                        in_game: false,
                        mine: false,
                        caption: Some("Créée par :".into()),
                    })
                })
        });
        let tip = hover.filter(|_| s.card_tooltips);
        if data.in_game || tip.is_some() {
            // Copies (la carte survolée et son image) : la fermeture ne doit pas emprunter `self`.
            let card = tip
                .as_ref()
                .and_then(|h| self.core.cards.get(&h.card_id).cloned());
            let img = tip.as_ref().and_then(|h| {
                self.textures
                    .get(&(Kind::Render(lang), h.card_id.clone()))
                    .cloned()
            });
            let related = &data.related;
            let pool = data.pool.clone();
            // Fenêtre à la taille exacte de l'aperçu (plus de grande zone vide autour).
            let tip_rect = match (&tip, &card) {
                (Some(h), Some(c)) => {
                    let mp = egui::Painter::new(ctx.clone(), egui::LayerId::debug(), Rect::EVERYTHING);
                    tooltip(&mp, &g, h, c, lang, img.as_ref(), related, pool.as_deref(), sref, k, false)
                        .expand(1.0)
                }
                _ => Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)),
            };
            floats.push((
                "ardoise-apercu",
                tip_rect,
                Box::new(move |p| {
                    if let (Some(h), Some(card)) = (&tip, &card) {
                        tooltip(p, &g, h, card, lang, img.as_ref(), related, pool.as_deref(), sref, k, true);
                    }
                }),
            ));
        }

        let ppp = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0)
            .max(0.5);
        let locked = s.overlay_locked;
        let mut shown = Vec::new();
        let all = floats
            .into_iter()
            .map(|(k, r, d)| (k, k, r, d))
            .chain(pieces);
        for (key, group, rect, draw) in all {
            let fixed = key == "ardoise-apercu";
            let default = g.origin + rect.min.to_vec2();
            let (target, mv) = if fixed {
                let mv = match self.last_pos.get(key) {
                    Some(p) if (*p - default).length() < 0.5 => None,
                    _ => Some(default),
                };
                if mv.is_some() {
                    self.last_pos.insert(key, default);
                }
                (default, mv)
            } else {
                self.place_in(key, group, &g, default)
            };
            // Les capacités de C'Thun se cochent à la main : leur panneau reçoit toujours
            // les clics (même verrouillé).
            let clickable = CTHUN_KEYS.contains(&key);
            let pass_value = (locked || fixed) && !clickable;
            let draggable = !(locked || fixed);
            let pass = self.passthrough_cmd(key, pass_value);
            let size_changed = self
                .float_state
                .get(key)
                .map(|(_, sz)| (*sz - rect.size()).length() > 0.5)
                .unwrap_or(false);
            self.float_state.insert(key, (target, rect.size()));
            // Cadre : au survol (overlay déverrouillé), pendant un déplacement ou une aimantation.
            let over = draggable
                && platform::cursor()
                    .map(|(cx, cy)| {
                        Rect::from_min_size(target, rect.size()).contains(Pos2::new(cx / ppp, cy / ppp))
                    })
                    .unwrap_or(false);
            let framed = over || self.framed.contains(key);
            let (drag, reset, click, scroll) = show_float(
                ctx,
                key,
                target,
                rect,
                mv,
                size_changed,
                pass.then_some(pass_value),
                draggable,
                clickable,
                framed,
                &*draw,
            );
            if reset {
                self.reset_offset(group);
                if key == "ardoise-chrono" && self.core.settings.timer_scale != 1.0 {
                    self.core.settings.timer_scale = 1.0;
                    self.mark_dirty();
                }
            }
            // Molette sur le chrono (overlay déverrouillé) : agrandir / rétrécir.
            if key == "ardoise-chrono" && scroll != 0.0 {
                let f = if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 };
                let ts = &mut self.core.settings.timer_scale;
                *ts = (*ts * f).clamp(0.4, 4.0);
                self.mark_dirty();
                ctx.request_repaint();
            }
            if let Some(c) = click.filter(|_| clickable) {
                let abilities = if key == CTHUN_KEYS[0] {
                    data.pv.as_ref().map(|v| &v.cthun)
                } else {
                    data.ov.as_ref().map(|o| &o.cthun)
                };
                if let Some(i) = cthun_row_at(rect.min, c, k) {
                    if let Some((id, _, done)) = abilities.and_then(|a| a.get(i)) {
                        self.cthun_marks.1.insert((key, id.clone()), !done);
                        ctx.request_repaint();
                    }
                }
            }
            if fixed {
                // L'aperçu n'est ni déplaçable ni aimanté, mais son fond noir doit rester
                // transparent comme celui des autres fenêtres (sinon : rectangle noir).
                let _ = platform::colorkey_window(&float_title(key));
            } else {
                shown.push((key, group, default, rect.size(), drag));
            }
        }
        for (key, group, default, size, drag) in shown {
            let title = float_title(key);
            self.after_show(key, group, &title, &g, default, size, drag);
        }
    }
}

pub(in crate::ui) fn float_title(key: &str) -> String {
    format!("Ardoise — {}", key.trim_start_matches("ardoise-"))
}

/// Petite fenêtre transparente posée sur le jeu ; `draw` dessine en coordonnées relatives
/// au jeu (`rect` donne la zone couverte). Renvoie vrai si un déplacement à la souris commence.
#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn show_float(
    ctx: &egui::Context,
    key: &'static str,
    pos: Pos2,
    rect: Rect,
    move_to: Option<Pos2>,
    resized: bool,
    passthrough: Option<bool>,
    draggable: bool,
    clickable: bool,
    framed: bool,
    draw: &dyn Fn(&egui::Painter),
) -> (Option<bool>, bool, Option<Pos2>, f32) {
    let size = rect.size().max(Vec2::splat(1.0));
    let mut scroll = 0.0f32;
    let builder = ViewportBuilder::default()
        .with_title(float_title(key))
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(egui::WindowLevel::AlwaysOnTop)
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false)
        .with_inner_size(size)
        .with_position(pos)
        .with_mouse_passthrough(!draggable && !clickable);
    let offset = rect.min.to_vec2();
    let mut drag = None;
    let mut reset = false;
    let mut click = None;
    ctx.show_viewport_immediate(ViewportId::from_hash_of(key), builder, |ctx, _| {
        if let Some(p) = move_to {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
        }
        if resized {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
        if let Some(v) = passthrough {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(v));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                if draggable {
                    let r =
                        ui.interact(ui.max_rect(), ui.id().with("drag"), Sense::click_and_drag());
                    if r.drag_started_by(egui::PointerButton::Primary) {
                        drag = Some(ctx.input(|i| i.modifiers.shift));
                    }
                    // Clic droit : remettre l'élément à sa place par défaut.
                    reset = r.secondary_clicked();
                    if r.hovered() || ctx.pointer_hover_pos().is_some() {
                        scroll = ctx.input(|i| i.raw_scroll_delta.y);
                    }
                    if r.clicked() {
                        click = r.interact_pointer_pos().map(|p| p + offset);
                    }
                } else if clickable {
                    let r = ui.interact(ui.max_rect(), ui.id().with("click"), Sense::click());
                    if r.clicked() {
                        click = r.interact_pointer_pos().map(|p| p + offset);
                    }
                }
                let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new(key));
                ctx.set_transform_layer(layer, egui::emath::TSTransform::from_translation(-offset));
                let p = egui::Painter::new(ctx.clone(), layer, Rect::EVERYTHING);
                draw(&p);
                if framed {
                    super::draw_frame(ctx, egui::Id::new("cadre").with(key), false);
                }
            });
    });
    (drag, reset, click, scroll)
}

/// Ajoute les zones de survol d'une ligne (l'icône cadeau d'abord : survol = carte créatrice).
pub(in crate::ui) fn push_hit(hits: &mut Vec<(Rect, String)>, out: RowOut, r: &CardRow) {
    if let (Some(g), Some(c)) = (out.gift, &r.created_by) {
        hits.push((g, format!("gift:{c}")));
    }
    hits.push((out.rect, r.card_id.clone()));
}

/// Lignes « objectif Légende ».
pub(in crate::ui) fn legend_lines(l: &LegendInfo) -> Vec<(String, Color32)> {
    let mut out = Vec::new();
    match &l.rank {
        None => out.push((
            "Classé : indique ton rang (onglet Classé)".into(),
            CHALK_DIM,
        )),
        Some(_) if l.stale => out.push(("Nouvelle saison : mets ton rang à jour".into(), ACCENT)),
        Some(r) if r.rank.is_legend() => out.push(("Légende atteinte !".into(), win())),
        Some(r) => {
            out.push((
                format!(
                    "{}{} · {:.0} % sur {} p.",
                    r.rank.label(),
                    if r.star_bonus > 1 { format!(" ×{}", r.star_bonus) } else { String::new() },
                    l.winrate * 100.0,
                    l.summary.total()
                ),
                CHALK,
            ));
            if let Some(e) = &l.next_floor {
                if e.target < ardoise::ranked::LEGEND {
                    out.push((
                        format!(
                            "{} : ≈ {} ({:.0} p.)",
                            floor_label(e.target),
                            format_duration(e.seconds),
                            e.games
                        ),
                        CHALK,
                    ));
                }
            }
            if let Some(e) = &l.legend {
                out.push((
                    format!(
                        "Légende : ≈ {} ({:.0} p.)",
                        format_duration(e.seconds),
                        e.games
                    ),
                    ACCENT,
                ));
            }
        }
    }
    out
}



/// Pastilles de la main adverse dans la liste (tour d'arrivée, mulligan…).
pub(in crate::ui) fn hand_chips(ui: &mut egui::Ui, hand: &[HandSlot], st: &RowStyle) -> Vec<(Rect, String)> {
    let mut hits = Vec::new();
    if hand.is_empty() {
        return hits;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for h in hand {
            let label = match h.age {
                None => {
                    if h.mulliganed {
                        "M".to_string()
                    } else {
                        "D".to_string()
                    }
                }
                Some(t) => format!("T{t}"),
            };
            let known = h.card.is_some() || h.created_by.is_some();
            let gift = h.created_by_id.is_some();
            let size = egui::vec2(if gift { 44.0 } else { 30.0 } * st.scale, 22.0 * st.scale);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let fill = if known {
                Color32::from_rgb(120, 86, 36)
            } else {
                SLATE_LIGHT
            };
            ui.painter()
                .rect_filled(rect, 4.0, with_alpha(fill, st.opacity));
            let text_c = if gift {
                Pos2::new(rect.min.x + 15.0 * st.scale, rect.center().y)
            } else {
                rect.center()
            };
            ui.painter().text(
                text_c,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0 * st.scale),
                CHALK,
            );
            if let Some(c) = &h.created_by_id {
                gift_icon(
                    ui.painter(),
                    Pos2::new(rect.max.x - 10.0 * st.scale, rect.center().y),
                    13.0 * st.scale,
                );
                hits.push((rect, format!("gift:{c}")));
            } else if let Some(c) = &h.card_id {
                hits.push((rect, c.clone()));
            }
        }
    });
    hits
}

/// Position (locale) de la i-ème carte (0..n) de la main adverse, en haut de l'écran.
pub(in crate::ui) fn opp_hand_pos(geo: &Geo, i: usize, n: usize) -> Pos2 {
    let cx = 0.469f32;
    let span = if n > 1 {
        (0.079 * (n as f32 - 1.0)).min(0.235)
    } else {
        0.0
    };
    let fx = if n > 1 {
        cx - span / 2.0 + span * i as f32 / (n as f32 - 1.0)
    } else {
        cx
    };
    let dx = fx - cx;
    let fy = (0.0625 - 4.35 * dx * dx).max(0.004);
    Pos2::new(geo.sx(fx), geo.y(fy))
}

/// Rectangles (relatifs au jeu) et textes des marques au-dessus de la main adverse.
pub(in crate::ui) fn hand_mark_rects(
    geo: &Geo,
    hand: &[HandSlot],
    s: &Settings,
    k: f32,
) -> Vec<(Rect, String, char, usize)> {
    let n = hand.len();
    let mut out = Vec::new();
    for (i, h) in hand.iter().enumerate() {
        let c = opp_hand_pos(geo, i, n);
        let mut parts = Vec::new();
        if s.opponent_card_age {
            parts.push(match h.age {
                Some(t) => format!("{t}"),
                None => "–".into(),
            });
        }
        if s.opponent_card_marks && h.mark != ' ' {
            parts.push(h.mark.to_string());
        }
        if parts.is_empty() {
            continue;
        }
        let txt = parts.join(" ");
        let r = Rect::from_center_size(
            Pos2::new(c.x, c.y.max(12.0 * k)),
            egui::vec2((14.0 + 8.0 * txt.chars().count() as f32) * k, 20.0 * k),
        );
        out.push((r, txt, h.mark, i));
    }
    out
}

const AGE_KEYS: [&str; 12] = [
    "ardoise-age-1",
    "ardoise-age-2",
    "ardoise-age-3",
    "ardoise-age-4",
    "ardoise-age-5",
    "ardoise-age-6",
    "ardoise-age-7",
    "ardoise-age-8",
    "ardoise-age-9",
    "ardoise-age-10",
    "ardoise-age-11",
    "ardoise-age-12",
];
const ORDER_KEYS: [&str; 16] = [
    "ardoise-ordre-1",
    "ardoise-ordre-2",
    "ardoise-ordre-3",
    "ardoise-ordre-4",
    "ardoise-ordre-5",
    "ardoise-ordre-6",
    "ardoise-ordre-7",
    "ardoise-ordre-8",
    "ardoise-ordre-9",
    "ardoise-ordre-10",
    "ardoise-ordre-11",
    "ardoise-ordre-12",
    "ardoise-ordre-13",
    "ardoise-ordre-14",
    "ardoise-ordre-15",
    "ardoise-ordre-16",
];

pub(in crate::ui) fn draw_mark(p: &egui::Painter, r: Rect, txt: &str, mark: char, k: f32) {
    let fill = match mark {
        'C' | 'D' => Color32::from_rgb(44, 92, 60),
        'R' => Color32::from_rgb(120, 86, 36),
        'M' => Color32::from_rgb(70, 60, 110),
        'c' => Color32::from_rgb(140, 116, 40),
        _ => SLATE,
    };
    p.rect_filled(r, 5.0, with_alpha(fill, 0.92));
    p.rect_stroke(
        r,
        5.0,
        Stroke::new(1.0_f32, with_alpha(CHALK, 0.4)),
        egui::StrokeKind::Inside,
    );
    if mark == 'C' {
        // carte créée : icône cadeau à la place de la lettre
        let t = txt.trim_end_matches('C').trim_end();
        if !t.is_empty() {
            p.text(
                Pos2::new(r.min.x + 5.0 * k, r.center().y),
                Align2::LEFT_CENTER,
                t,
                FontId::proportional(12.0 * k),
                CHALK,
            );
        }
        gift_icon(p, Pos2::new(r.max.x - 9.0 * k, r.center().y), 13.0 * k);
        return;
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        txt,
        FontId::proportional(12.0 * k),
        CHALK,
    );
}

/// Panneaux de C'Thun (mon côté, adversaire).
pub(in crate::ui) const CTHUN_KEYS: [&str; 2] = ["ardoise-cthun", "ardoise-cthun-adv"];

/// Ligne du panneau C'Thun sous un point (coordonnées du jeu, panneau posé en `pos`).
pub(in crate::ui) fn cthun_row_at(pos: Pos2, c: Pos2, k: f32) -> Option<usize> {
    let step = 18.0 * k + 2.0;
    let y = c.y - pos.y - step;
    if y < 0.0 {
        return None;
    }
    Some((y / step) as usize)
}









/// Taille de la fenêtre du compteur de dégâts (× k).
pub(in crate::ui) const ATK_BOX: f32 = 64.0;

/// Deux épées croisées (icône du compteur de dégâts).
fn crossed_swords(p: &egui::Painter, c: Pos2, r: f32, col: Color32, w: f32) {
    for sgn in [-1.0f32, 1.0] {
        let a = Pos2::new(c.x - sgn * r, c.y + r);
        let b = Pos2::new(c.x + sgn * r, c.y - r);
        p.line_segment([a, b], Stroke::new(w, col));
        let d = (b - a).normalized();
        let n = egui::vec2(-d.y, d.x);
        let g = a + d * (r * 0.55);
        p.line_segment([g - n * (r * 0.4), g + n * (r * 0.4)], Stroke::new(w, col));
    }
}

/// Compteur de dégâts possibles sur le héros adverse. `lethal` : icône agressive (éclat rouge
/// à pointes, « LÉTAL »).
pub(in crate::ui) fn attack_badge(p: &egui::Painter, c: Pos2, atk: i32, lethal: bool, mine: bool, k: f32) {
    if lethal {
        // éclat à 12 pointes
        let spikes = 12;
        let (ro, ri) = (30.0 * k, 21.0 * k);
        let pts: Vec<Pos2> = (0..spikes * 2)
            .map(|i| {
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / spikes as f32;
                let rr = if i % 2 == 0 { ro } else { ri };
                Pos2::new(c.x + rr * ang.cos(), c.y + rr * ang.sin())
            })
            .collect();
        let mut m = egui::epaint::Mesh::default();
        m.colored_vertex(c, Color32::from_rgb(255, 120, 40));
        for q in &pts {
            m.colored_vertex(*q, Color32::from_rgb(190, 24, 20));
        }
        for i in 0..(spikes * 2) as u32 {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % (spikes * 2) as u32);
        }
        p.add(egui::Shape::mesh(m));
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.5_f32, Color32::from_rgb(255, 214, 90))));
        p.circle_filled(c, 17.0 * k, Color32::from_rgb(120, 10, 10));
        p.circle_stroke(c, 17.0 * k, Stroke::new(2.0_f32, Color32::from_rgb(255, 214, 90)));
        text_o_bold(p, Pos2::new(c.x, c.y + 1.0 * k), Align2::CENTER_CENTER, &atk.to_string(), 19.0 * k, 32.0 * k, Color32::WHITE);
        let lbl = Rect::from_center_size(Pos2::new(c.x, c.y + 26.0 * k), egui::vec2(46.0 * k, 13.0 * k));
        p.rect_filled(lbl, 3.0 * k, Color32::from_rgb(150, 14, 14));
        p.rect_stroke(lbl, 3.0 * k, Stroke::new(1.0_f32, Color32::from_rgb(255, 214, 90)), egui::StrokeKind::Inside);
        p.text(lbl.center(), Align2::CENTER_CENTER, if mine { "LÉTAL !" } else { "DANGER" }, FontId::proportional(9.5 * k), Color32::WHITE);
        return;
    }
    let r = 19.0 * k;
    p.circle_filled(c, r, with_alpha(PANEL_BG, 0.94));
    p.circle_stroke(c, r, Stroke::new(1.5_f32, with_alpha(ACCENT, 0.9)));
    crossed_swords(p, Pos2::new(c.x, c.y - 8.0 * k), 5.0 * k, with_alpha(CHALK_DIM, 0.9), 1.4 * k);
    text_o_bold(p, Pos2::new(c.x, c.y + 5.0 * k), Align2::CENTER_CENTER, &atk.to_string(), 15.0 * k, 30.0 * k, Color32::WHITE);
}






/// Rectangles (locaux) des serviteurs sur le plateau.
pub(in crate::ui) fn minion_rect(geo: &Geo, friendly: bool, i: usize, n: usize) -> Rect {
    let mw = geo.size.x * 0.63 / 7.0 * geo.ratio();
    let bh = geo.y(0.158);
    let top = if friendly {
        geo.y(0.5) - geo.y(0.03)
    } else {
        geo.y(0.5) - bh - geo.y(0.045)
    };
    let cx = geo.size.x / 2.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * mw;
    Rect::from_min_size(Pos2::new(cx - mw / 2.0, top), egui::vec2(mw, bh))
}

pub(in crate::ui) fn badge_center(geo: &Geo, b: &BoardBadge, k: f32) -> Pos2 {
    match b.slot {
        Some((i, n)) => {
            let r = minion_rect(geo, b.friendly, i, n);
            Pos2::new(r.center().x, r.min.y + 10.0 * k)
        }
        None => {
            if b.friendly {
                Pos2::new(geo.sx(0.364), geo.y(0.7))
            } else {
                Pos2::new(geo.sx(0.380), geo.y(0.144))
            }
        }
    }
}

pub(in crate::ui) fn draw_badge(p: &egui::Painter, c: Pos2, rank: u32, k: f32) {
    p.circle_filled(c, 11.0 * k, with_alpha(Color32::from_rgb(40, 60, 90), 0.95));
    p.circle_stroke(c, 11.0 * k, Stroke::new(1.5_f32, CHALK));
    p.text(
        c,
        Align2::CENTER_CENTER,
        rank.to_string(),
        FontId::proportional(13.0 * k),
        Color32::WHITE,
    );
}

const MULL_KEYS: [&str; 5] = [
    "ardoise-mull-1",
    "ardoise-mull-2",
    "ardoise-mull-3",
    "ardoise-mull-4",
    "ardoise-mull-5",
];

/// Zone (locale) du panneau au-dessus de la i-ème carte du mulligan (n cartes).
pub(in crate::ui) fn mull_rect(geo: &Geo, i: usize, n: usize) -> Rect {
    let s = geo.size.y / 1080.0;
    let band = 1020.0 * s;
    let col = band / n.max(1) as f32;
    let cx = geo.size.x / 2.0 + 3.0 * s - band / 2.0 + (i as f32 + 0.5) * col;
    let card_top = geo.size.y / 2.0 - 15.0 * s - 240.0 * s;
    let w = (col - 16.0 * s).min(200.0 * s);
    let h = 112.0 * s;
    Rect::from_min_size(Pos2::new(cx - w / 2.0, card_top - h - 10.0 * s), egui::vec2(w, h))
}

pub(in crate::ui) fn mull_title_rect(geo: &Geo, n: usize, k: f32) -> Rect {
    let first = mull_rect(geo, 0, n);
    let w = 360.0 * k;
    Rect::from_min_size(
        Pos2::new(geo.size.x / 2.0 - w / 2.0, first.min.y - 40.0 * k),
        egui::vec2(w, 30.0 * k),
    )
}

pub(in crate::ui) fn mull_title(p: &egui::Painter, r: Rect, games: u32, deck_wr: Option<f32>, k: f32) {
    p.rect_filled(r, 8.0 * k, with_alpha(PANEL_BG, 0.95));
    p.rect_stroke(r, 8.0 * k, Stroke::new(1.0_f32, with_alpha(ACCENT, 0.8)), egui::StrokeKind::Inside);
    let txt = match deck_wr {
        Some(w) => format!("Guide de mulligan  ·  {games} parties  ·  deck {:.0} %", w * 100.0),
        None => format!("Guide de mulligan  ·  {games} parties"),
    };
    text_o(p, r.center(), Align2::CENTER_CENTER, &txt, 13.5 * k, r.width() - 16.0 * k, CHALK);
}

/// Panneau d'une carte du mulligan : surtout le winrate quand la carte est dans la main de
/// départ (gros chiffre, vert / rouge selon l'écart au winrate du deck), puis gardée.
pub(in crate::ui) fn mull_card_panel(p: &egui::Painter, r: Rect, row: &MullRow, deck_wr: Option<f32>, k: f32) {
    let s = r.height() / 112.0;
    let _ = k;
    p.rect_filled(r, 8.0 * s, with_alpha(PANEL_BG, 0.95));
    p.rect_stroke(r, 8.0 * s, Stroke::new(1.0_f32, with_alpha(PANEL_EDGE, 1.0)), egui::StrokeKind::Inside);
    let col_for = |st: &Stat| {
        if st.total() < 3 {
            CHALK
        } else {
            let base = deck_wr.unwrap_or(0.5);
            let d = st.winrate() - base;
            if d >= 0.03 {
                win()
            } else if d <= -0.03 {
                loss()
            } else {
                CHALK
            }
        }
    };
    p.text(
        Pos2::new(r.center().x, r.min.y + 13.0 * s),
        Align2::CENTER_CENTER,
        "MAIN DE DÉPART",
        FontId::proportional(11.5 * s),
        ACCENT,
    );
    let (big, col) = if row.opening.total() == 0 {
        ("–".to_string(), CHALK_DIM)
    } else {
        (format!("{:.0} %", row.opening.winrate() * 100.0), col_for(&row.opening))
    };
    text_o_bold(p, Pos2::new(r.center().x, r.min.y + 40.0 * s), Align2::CENTER_CENTER, &big, 32.0 * s, r.width() - 10.0 * s, col);
    let sub = if row.opening.total() == 0 {
        "pas encore de données".to_string()
    } else if row.all_decks {
        format!("{} parties (tous tes decks)", row.opening.total())
    } else {
        format!("{} parties", row.opening.total())
    };
    p.text(
        Pos2::new(r.center().x, r.min.y + 63.0 * s),
        Align2::CENTER_CENTER,
        sub,
        FontId::proportional(12.0 * s),
        CHALK_DIM,
    );
    p.line_segment(
        [Pos2::new(r.min.x + 10.0 * s, r.min.y + 73.0 * s), Pos2::new(r.max.x - 10.0 * s, r.min.y + 73.0 * s)],
        Stroke::new(1.0_f32, with_alpha(PANEL_EDGE, 0.8)),
    );
    let kept = if row.kept.total() == 0 {
        "gardée : –".to_string()
    } else {
        format!("gardée : {:.0} %", row.kept.winrate() * 100.0)
    };
    let rate = if row.offered == 0 { String::new() } else { format!("  ·  {:.0} % du temps", row.keep_rate * 100.0) };
    p.with_clip_rect(r).text(
        Pos2::new(r.center().x, r.min.y + 86.0 * s),
        Align2::CENTER_CENTER,
        format!("{kept}{rate}"),
        FontId::proportional(12.5 * s),
        col_for(&row.kept),
    );
    if row.vs.total() > 0 {
        p.with_clip_rect(r).text(
            Pos2::new(r.center().x, r.min.y + 101.0 * s),
            Align2::CENTER_CENTER,
            format!("contre cette classe : {}", pct(&row.vs)),
            FontId::proportional(11.5 * s),
            CHALK_DIM,
        );
    }
}


pub(in crate::ui) const TIMER_W: f32 = 104.0;
pub(in crate::ui) const TIMER_H: f32 = 46.0;
/// Jaune du chrono.
const TIMER_YELLOW: Color32 = Color32::from_rgb(255, 214, 64);

/// Chrono (fenêtre à part, sans fond) : temps restant du tour en grand, puis mon temps total
/// à gauche et celui de l'adversaire à droite. Tout en jaune, à contour.
pub(in crate::ui) fn timer_box(p: &egui::Painter, pos: Pos2, t: &Timers, k: f32) {
    let r = Rect::from_min_size(pos, egui::vec2(TIMER_W * k, TIMER_H * k));
    text_o(
        p,
        Pos2::new(r.center().x, r.min.y + 15.0 * k),
        Align2::CENTER_CENTER,
        &fmt_clock(t.remaining),
        26.0 * k,
        r.width() - 4.0 * k,
        TIMER_YELLOW,
    );
    text_o(
        p,
        Pos2::new(r.min.x + 4.0 * k, r.min.y + 37.0 * k),
        Align2::LEFT_CENTER,
        &fmt_clock(t.me),
        13.0 * k,
        r.width() / 2.0,
        TIMER_YELLOW,
    );
    text_o(
        p,
        Pos2::new(r.max.x - 4.0 * k, r.min.y + 37.0 * k),
        Align2::RIGHT_CENTER,
        &fmt_clock(t.opp),
        13.0 * k,
        r.width() / 2.0,
        TIMER_YELLOW,
    );
}

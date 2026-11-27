//! Overlays : listes (mon deck / adversaire) et couche « plateau » posée sur la fenêtre du jeu.
//!
//! Les positions par défaut reprennent celles d'un tracker classique, exprimées en fractions de la
//! zone cliente du jeu (le jeu dessine son plateau en 4:3 centré, d'où `sx()`), afin de retrouver
//! chaque compteur au même endroit : liste du joueur en haut à droite, adversaire à gauche, âge des
//! cartes au-dessus de la main adverse, attaque près des héros, chrono à droite du plateau…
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

use super::widgets::*;
use super::{App, Hover};

mod board;
mod extra;
mod lists;
mod sample;
mod tooltip;

pub use extra::QueryCache;
use board::*;
use extra::*;
use lists::*;
use sample::*;
use tooltip::*;

/// Zone cliente du jeu, en points écran.
#[derive(Clone, Copy)]
struct Geo {
    origin: Pos2,
    size: Vec2,
}

impl Geo {
    /// Rapport « plateau 4:3 » / fenêtre (1 en 4:3, < 1 en 16:9).
    pub(in crate::ui) fn ratio(&self) -> f32 {
        (4.0 / 3.0) / (self.size.x / self.size.y.max(1.0))
    }
    /// Abscisse locale d'une fraction du plateau 4:3 centré.
    pub(in crate::ui) fn sx(&self, f: f32) -> f32 {
        let w = self.size.x;
        let r = self.ratio();
        w * r * f + w * (1.0 - r) / 2.0
    }
    pub(in crate::ui) fn x(&self, f: f32) -> f32 {
        self.size.x * f
    }
    pub(in crate::ui) fn y(&self, f: f32) -> f32 {
        self.size.y * f
    }
    pub(in crate::ui) fn local(&self, screen: Pos2) -> Pos2 {
        (screen - self.origin).to_pos2()
    }
    /// Échelle des éléments du plateau (1 à 1080 px de haut).
    pub(in crate::ui) fn k(&self) -> f32 {
        (self.size.y / 1080.0).clamp(0.6, 2.0)
    }
}

#[allow(dead_code)]
pub struct Timers {
    pub my_turn: bool,
    pub remaining: f64,
    pub timeout: f64,
    pub me: f64,
    pub opp: f64,
}

#[allow(dead_code)]
pub struct MullRow {
    /// Statistiques tirées de toutes les parties de la classe (le deck a trop peu de données).
    pub all_decks: bool,
    pub name: String,
    pub kept: Stat,
    pub keep_rate: f32,
    pub offered: u32,
    pub vs: Stat,
    /// Winrate quand la carte est dans la main de départ (proposée, gardée ou non).
    pub opening: Stat,
}

#[derive(Default)]
struct Data {
    pv: Option<PlayerView>,
    ov: Option<OpponentView>,
    deck_name: String,
    my_class: i32,
    in_game: bool,
    menu: bool,
    summary: Option<DeckSummary>,
    legend: Option<LegendInfo>,
    vs_class: Option<Stat>,
    /// Adversaire déjà croisé (parties précédentes contre le même compte).
    met: Option<ardoise::db::Encounter>,
    timers: Option<Timers>,
    badges: Vec<BoardBadge>,
    mulligan: Vec<MullRow>,
    mulligan_games: u32,
    my_board: Vec<String>,
    opp_board: Vec<String>,
    my_hand: Vec<String>,
    /// Cartes en synergie avec la carte survolée.
    synergy: HashSet<String>,
    /// Cartes liées à la carte survolée (noms).
    related: Vec<String>,
    /// OutFinder : résumé du pool de la carte survolée.
    pool: Option<String>,
    /// Session classée du jour.
    session: Option<ardoise::history::Session>,
}


pub(in crate::ui) fn now_secs() -> f64 {
    use chrono::Timelike;
    let n = chrono::Local::now();
    n.num_seconds_from_midnight() as f64 + n.nanosecond() as f64 / 1e9
}

pub(in crate::ui) fn timers(g: &Game) -> Option<Timers> {
    let me = g.friendly_id()?;
    let opp = g.opponent_id()?;
    let cur = g.turn_player?;
    let start = g.turn_start?;
    let elapsed = secs_between(start, now_secs()).min(600.0);
    let timeout = g.turn_timeout();
    let me_used = g.stats_of(me).time_used + if cur == me { elapsed } else { 0.0 };
    let opp_used = g.stats_of(opp).time_used + if cur == opp { elapsed } else { 0.0 };
    Some(Timers {
        my_turn: cur == me,
        remaining: (timeout - elapsed).max(0.0),
        timeout,
        me: me_used,
        opp: opp_used,
    })
}

pub(in crate::ui) fn fmt_clock(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Lignes « deck complet » (hors partie : overlay de menu, aperçu).
pub(in crate::ui) fn deck_rows(deck: &Deck, db: &CardDb, lang: Lang) -> Vec<CardRow> {
    let mut rows: Vec<CardRow> = deck
        .cards
        .iter()
        .map(|(id, n)| {
            let c = db.get(id);
            CardRow {
                card_id: id.clone(),
                name: c
                    .map(|c| c.name(lang).to_string())
                    .unwrap_or_else(|| id.clone()),
                cost: c.map(|c| c.cost).unwrap_or(0),
                rarity: c.map(|c| c.rarity).unwrap_or(0),
                total: *n,
                remaining: *n,
                draw_chance: *n as f32 / deck.size().max(1) as f32,
                ..Default::default()
            }
        })
        .collect();
    rows.sort_by(|a, b| a.cost.cmp(&b.cost).then(a.name.cmp(&b.name)));
    rows
}

impl App {
    pub(in crate::ui) fn geometry(&self, ctx: &egui::Context) -> Geo {
        let ppp = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0)
            .max(0.5);
        if let Some(r) = platform::hs_client_rect() {
            return Geo {
                origin: Pos2::new(r.x / ppp, r.y / ppp),
                size: Vec2::new(r.w / ppp, r.h / ppp),
            };
        }
        let size = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        Geo {
            origin: Pos2::ZERO,
            size,
        }
    }

    pub(in crate::ui) fn row_style(&self, scale: f32) -> RowStyle {
        RowStyle {
            scale,
            opacity: self.core.settings.overlay_opacity,
            show_pct: self.core.settings.show_draw_chance,
            images: self.core.settings.card_images,
        }
    }

    /// Rassemble tout ce que les overlays affichent (ou des données d'exemple en aperçu).
    pub(in crate::ui) fn overlay_data(&mut self) -> Option<Data> {
        let s = &self.core.settings;
        let preview = self.preview_overlays;
        if s.hide_all && !preview {
            return None;
        }
        let fg = platform::hs_or_self_foreground().unwrap_or(true);
        let game = self.core.proc.game.as_ref();
        let in_game = game
            .map(|g| {
                !g.ended
                    && g.is_constructed()
                    && !(g.spectator && s.hide_in_spectator)
                    && g.friendly_id().is_some()
            })
            .unwrap_or(false);
        let lang = s.lang;
        let mut d = Data::default();
        if in_game && !preview {
            if !fg && !s.show_gameplay_in_background && !s.separate_windows {
                return None;
            }
            let g = game.unwrap();
            let deck = self.core.game_deck.as_ref();
            d.in_game = true;
            d.pv = tracker::player_view(g, deck, &self.core.cards, lang);
            let opp_deck = self.core.opponent_deck.as_ref();
            d.ov = tracker::opponent_view_with(g, &self.core.cards, lang, opp_deck);
            d.my_class = g
                .friendly_id()
                .and_then(|me| g.hero_card(me))
                .and_then(|h| self.core.cards.get(h))
                .map(|c| c.class)
                .or(deck.map(|d| d.class))
                .unwrap_or(0);
            d.deck_name = deck
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "Mon deck".into());
            d.timers = timers(g);
            d.badges = tracker::board_badges(g);
            if let (Some(me), Some(opp)) = (g.friendly_id(), g.opponent_id()) {
                d.my_board = g.board(me).iter().map(|e| e.card_id.clone()).collect();
                d.opp_board = g.board(opp).iter().map(|e| e.card_id.clone()).collect();
                d.my_hand = g.hand(me).iter().map(|e| e.card_id.clone()).collect();
            }
            // Requêtes SQLite : une fois par partie / deck / classe adverse (et après chaque
            // partie enregistrée), plutôt qu'à chaque image.
            let opp_class_now = d.ov.as_ref().map(|o| o.class).unwrap_or(0);
            let qkey = format!(
                "{}|{}|{}|{}|{}",
                self.core.proc.game_key(),
                deck.map(|d| d.name.as_str()).unwrap_or(""),
                opp_class_now,
                self.history_gen,
                g.in_mulligan()
            );
            if self.qcache.key != qkey {
                self.qcache = QueryCache { key: qkey, ..Default::default() };
                self.qcache.fill(&self.core, g, deck, opp_class_now, d.my_class, &format_of(g));
                self.qcache.session = Some(ardoise::history::session(
                    &self.all_games,
                    chrono::Local::now().date_naive(),
                    &g.format_type,
                ));
            }
            d.session = self.qcache.session.clone();
            let qc = &self.qcache;
            d.met = qc.met.clone();
            d.summary = qc.summary.clone();
            d.vs_class = qc.vs_class.clone();
            d.mulligan_games = qc.mulligan_games;
            d.legend = qc.legend.clone();
            if deck.is_some() {
                // Guide de mulligan
                let mode_ok = s.mulligan_other_modes || g.format_type == "FT_STANDARD";
                if s.mulligan_guide && mode_ok && g.in_mulligan() {
                    let empty = MullStats::default();
                    let ms = self.qcache.mull.as_ref().unwrap_or(&empty);
                    let (all, vs, all_class, vs_class) = (&ms.all, &ms.vs, &ms.all_class, &ms.vs_class);
                    if let Some(me) = g.friendly_id() {
                        for e in g.hand(me) {
                            if e.card_id.is_empty() || e.card_id.starts_with("GAME_005") {
                                continue;
                            }
                            let mut st = all.iter().find(|c| c.card_id == e.card_id);
                            let mut v = vs.iter().find(|c| c.card_id == e.card_id);
                            let few = st.map(|c| c.offered < 3).unwrap_or(true);
                            if few {
                                if let Some(x) = all_class.iter().find(|c| c.card_id == e.card_id) {
                                    if x.offered > st.map(|c| c.offered).unwrap_or(0) {
                                        st = Some(x);
                                        v = vs_class.iter().find(|c| c.card_id == e.card_id);
                                    }
                                }
                            }
                            let all_decks = few
                                && st
                                    .map(|c| all_class.iter().any(|x| std::ptr::eq(x, c)))
                                    .unwrap_or(false);
                            d.mulligan.push(MullRow {
                                all_decks,
                                name: self
                                    .core
                                    .cards
                                    .get(&e.card_id)
                                    .map(|c| c.name(lang).to_string())
                                    .unwrap_or_else(|| e.card_id.clone()),
                                kept: st.map(|c| c.kept.clone()).unwrap_or_default(),
                                keep_rate: st.map(|c| c.keep_rate()).unwrap_or(0.0),
                                offered: st.map(|c| c.offered).unwrap_or(0),
                                vs: v.map(|c| c.opening.clone()).unwrap_or_default(),
                                opening: st.map(|c| c.opening.clone()).unwrap_or_default(),
                            });
                        }
                    }
                }
            }
        } else if preview {
            let (pv, ov) = sample_views(&self.core.cards, s.active(), lang);
            d.pv = Some(pv);
            d.ov = Some(ov);
            d.deck_name = s
                .active()
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "Aperçu".into());
            d.my_class = s.active().map(|d| d.class).unwrap_or(5);
            d.in_game = true;
            d.timers = Some(Timers {
                my_turn: true,
                remaining: 42.0,
                timeout: 75.0,
                me: 312.0,
                opp: 287.0,
            });
            d.badges = vec![
                BoardBadge {
                    friendly: true,
                    slot: Some((0, 2)),
                    rank: 1,
                },
                BoardBadge {
                    friendly: false,
                    slot: Some((0, 1)),
                    rank: 2,
                },
                BoardBadge {
                    friendly: true,
                    slot: Some((1, 2)),
                    rank: 3,
                },
            ];
            d.my_board = vec![String::new(); 2];
            d.opp_board = vec![String::new(); 1];
            d.summary = Some(DeckSummary {
                wins: 12,
                losses: 8,
                avg_duration: 480.0,
                timed_games: 20,
            });
            d.vs_class = Some(Stat {
                label: "4".into(),
                wins: 3,
                losses: 2,
            });
            d.met = Some(ardoise::db::Encounter {
                games: 2,
                wins: 1,
                losses: 1,
                name: String::new(),
            });
            d.legend = Some(self.core.legend_info(s.active(), None));
            let st = |w: u32, l: u32| Stat { label: String::new(), wins: w, losses: l };
            let names: Vec<String> = d
                .pv
                .as_ref()
                .map(|v| v.rows.iter().take(4).map(|r| r.name.clone()).collect())
                .unwrap_or_default();
            let samples = [(9, 5, 7, 4, 0.8), (4, 7, 2, 4, 0.35), (6, 6, 5, 5, 0.6), (0, 0, 0, 0, 0.0)];
            d.mulligan = names
                .into_iter()
                .zip(samples)
                .map(|(name, (ow, ol, kw, kl, rate))| MullRow {
                    all_decks: false,
                    name,
                    kept: st(kw, kl),
                    keep_rate: rate,
                    offered: ow + ol,
                    vs: st(2, 1),
                    opening: st(ow, ol),
                })
                .collect();
            d.mulligan_games = 24;
        } else {
            // Menu : liste du deck actif (si l'option « cacher dans le menu » est décochée).
            if s.hide_in_menu || !platform::hs_running() {
                return None;
            }
            if !fg && !s.show_menu_in_background {
                return None;
            }
            let deck = s.active()?;
            d.menu = true;
            d.deck_name = deck.name.clone();
            d.my_class = deck.class;
            d.pv = Some(PlayerView {
                rows: deck_rows(deck, &self.core.cards, lang),
                deck_count: deck.size() as usize,
                hand_count: 0,
                unknown_in_deck: 0,
                has_list: true,
                top: vec![],
                bottom: vec![],
                sideboards: vec![],
                turns: 0,
                counters: Counters::default(),
                effects: vec![],
                max: MaxResources::default(),
                godfrey_void: vec![],
                cthun: vec![],
            });
            let qkey = format!("menu|{}|{}", deck.name, self.history_gen);
            if self.qcache.key != qkey {
                let deck = deck.clone();
                self.qcache = QueryCache { key: qkey, ..Default::default() };
                if let Some(db) = &self.core.db {
                    self.qcache.summary = db.deck_summary(&deck.name, None).ok();
                    self.qcache.mulligan_games = db.mulligan_games(&deck.name).unwrap_or(0);
                }
                self.qcache.legend = Some(self.core.legend_info(Some(&deck), None));
                self.qcache.session = Some(ardoise::history::session(
                    &self.all_games,
                    chrono::Local::now().date_naive(),
                    "",
                ));
            }
            d.session = self.qcache.session.clone();
            d.summary = self.qcache.summary.clone();
            d.mulligan_games = self.qcache.mulligan_games;
            d.legend = self.qcache.legend.clone();
        }

        // Survol précédent : synergies et cartes liées.
        if let Some(h) = &self.hover {
            if let Some(hc) = self.core.cards.get(&h.card_id) {
                if h.mine && self.core.settings.player_synergies {
                    if let Some(pv) = &d.pv {
                        for r in &pv.rows {
                            if let Some(c) = self.core.cards.get(&r.card_id) {
                                if ardoise::synergy::highlights(hc, c) {
                                    d.synergy.insert(r.card_id.clone());
                                }
                            }
                        }
                    }
                }
                let related_on = if h.mine {
                    self.core.settings.player_related
                } else {
                    self.core.settings.opponent_related
                };
                if related_on && !h.in_game {
                    let mut names: Vec<String> = hc
                        .related
                        .iter()
                        .filter_map(|dbf| self.core.cards.by_dbf(*dbf))
                        .map(|c| c.name(lang).to_string())
                        .collect();
                    if let Some(g) = game {
                        let mut created: Vec<String> = g
                            .entities
                            .values()
                            .filter(|e| {
                                e.created
                                    && !e.card_id.is_empty()
                                    && e.creator
                                        .and_then(|c| g.entities.get(&c))
                                        .map(|c| c.card_id == h.card_id)
                                        .unwrap_or(false)
                            })
                            .filter_map(|e| self.core.cards.get(&e.card_id))
                            .filter(|c| c.ctype != ardoise::cards::CTYPE_ENCHANTMENT)
                            .map(|c| c.name(lang).to_string())
                            .collect();
                        names.append(&mut created);
                    }
                    let mut seen = HashSet::new();
                    names.retain(|n| seen.insert(n.clone()));
                    d.related = names;
                }
                if self.core.settings.outfinder && !h.in_game {
                    let cls = |p: Option<u32>| {
                        p.and_then(|p| game.and_then(|g| g.hero_card(p)))
                            .and_then(|h| self.core.cards.get(h))
                            .map(|c| c.class)
                            .unwrap_or(0)
                    };
                    let me = game.and_then(|g| g.friendly_id());
                    let opp = game.and_then(|g| g.opponent_id());
                    let (my_class, opp_class) = if h.mine {
                        (cls(me).max(d.my_class), cls(opp))
                    } else {
                        (cls(opp), cls(me).max(d.my_class))
                    };
                    let standard = game.map(|g| g.format_type != "FT_WILD").unwrap_or(true);
                    let k = (hc.id.clone(), my_class, opp_class, standard);
                    if !self.pool_cache.contains_key(&k) {
                        let v = ardoise::outfinder::pool(hc, &self.core.cards, my_class, opp_class, standard)
                            .map(|p| pool_summary(&p, &self.core.cards, lang));
                        if self.pool_cache.len() > 200 {
                            self.pool_cache.clear();
                        }
                        self.pool_cache.insert(k.clone(), v);
                    }
                    d.pool = self.pool_cache.get(&k).cloned().flatten();
                }
            }
        }
        Some(d)
    }

    /// Applique les capacités de C'Thun cochées / décochées à la main (oubliées à chaque
    /// nouvelle partie).
    pub(in crate::ui) fn apply_cthun_marks(&mut self, data: &mut Data) {
        let key = self.core.proc.game_key();
        if self.cthun_marks.0 != key {
            self.cthun_marks = (key, std::collections::HashMap::new());
        }
        let marks = &self.cthun_marks.1;
        let lists = [
            (CTHUN_KEYS[0], data.pv.as_mut().map(|v| &mut v.cthun)),
            (CTHUN_KEYS[1], data.ov.as_mut().map(|o| &mut o.cthun)),
        ];
        for (panel, list) in lists {
            for (id, _, done) in list.into_iter().flatten() {
                if let Some(m) = marks.get(&(panel, id.clone())) {
                    *done = *m;
                }
            }
        }
    }

    pub(in crate::ui) fn overlays(&mut self, ctx: &egui::Context) {
        // Champs de bataille : panneau à part (pas de liste de deck dans ce mode)
        let bg = self
            .core
            .proc
            .game
            .as_ref()
            .map(|g| g.is_battlegrounds() && !g.ended && g.friendly_id().is_some())
            .unwrap_or(false);
        if bg && !self.core.settings.hide_all {
            let geo = self.geometry(ctx);
            self.bg_window(ctx, geo);
        }
        let Some(mut data) = self.overlay_data() else {
            self.hover = None;
            self.drag_op = None;
            self.framed.clear();
            return;
        };
        self.apply_cthun_marks(&mut data);
        let geo = self.geometry(ctx);
        // Animation : durée de l'image ; si le jeu a bougé / changé de taille, pas de glissement.
        self.frame_dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        self.animating = false;
        let area = Rect::from_min_size(geo.origin, geo.size);
        if self.anim_geo != Some(area) {
            self.anim_geo = Some(area);
            self.anim_pos.clear();
        }
        self.win_geom.clear();
        // images utiles
        if self.core.settings.card_images {
            let mut ids: Vec<String> = Vec::new();
            if let Some(pv) = &data.pv {
                ids.extend(pv.rows.iter().map(|r| r.card_id.clone()));
                ids.extend(pv.top.iter().chain(&pv.bottom).chain(&pv.godfrey_void).map(|r| r.card_id.clone()));
                for (_, rows) in &pv.sideboards {
                    ids.extend(rows.iter().map(|r| r.card_id.clone()));
                }
            }
            if let Some(ov) = &data.ov {
                ids.extend(ov.created_rows.iter().chain(&ov.godfrey_void).map(|r| r.card_id.clone()));
                if self.core.settings.opponent_secrets {
                    for sv in &ov.secret_views {
                        ids.extend(sv.known_id.iter().cloned());
                        ids.extend(sv.candidates.iter().map(|c| c.0.clone()));
                    }
                }
                ids.extend(ov.played.iter().map(|r| r.card_id.clone()));
                if let Some(dr) = &ov.deck_rows {
                    ids.extend(dr.iter().map(|r| r.card_id.clone()));
                }
            }
            for id in ids {
                self.want_image(Kind::Tile, &id);
            }
            if let Some(h) = &self.hover {
                if !h.in_game && self.core.settings.card_tooltips {
                    let id = h.card_id.clone();
                    let lang = self.lang();
                    self.want_image(Kind::Render(lang), &id);
                }
            }
        }
        self.hover_next = None;
        // La couche plateau est créée en premier : les listes (créées ensuite) restent au-dessus.
        // L'aperçu de carte utilise le survol de l'image précédente.
        self.board_layer(ctx, &data, geo);
        let show_lists = !self.core.settings.hide_decks || self.preview_overlays;
        if show_lists && !bg {
            if self.core.settings.show_player_overlay {
                self.player_window(ctx, &data, geo);
            }
            if self.core.settings.show_opponent_overlay && !data.menu {
                self.opponent_window(ctx, &data, geo);
            }
        }
        // Fenêtres à part, affichées seulement quand il y a quelque chose : surpioche
        // (Godfrey) de chaque joueur et Secrets adverses.
        if !bg && !data.menu {
            if self.core.settings.godfrey_windows {
                self.godfrey_window(ctx, &data, geo, true);
                self.godfrey_window(ctx, &data, geo, false);
            }
            if self.core.settings.opponent_secrets {
                self.secrets_window(ctx, &data, geo);
            }
        }
        let ppp = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0)
            .max(0.5);
        self.process_drag(&geo, ppp);
        if self.animating || self.drag_op.is_some() {
            ctx.request_repaint();
        }
        self.hover = self.hover_next.take();
    }

    // -------------------------------------------------------------------------------- listes

    /// Position d'un élément : position par défaut + décalage choisi à la souris.
    /// Renvoie (position cible, commande de déplacement à envoyer).
    pub(in crate::ui) fn place(&mut self, key: &'static str, geo: &Geo, default: Pos2) -> (Pos2, Option<Pos2>) {
        self.place_in(key, key, geo, default)
    }

    /// Comme `place`, le décalage étant partagé par tout un groupe (ex. toutes les marques
    /// de la main adverse se déplacent ensemble). La position renvoyée est animée : la fenêtre
    /// glisse vers sa place (aimantation, retour à la place par défaut…).
    pub(in crate::ui) fn place_in(
        &mut self,
        key: &'static str,
        group: &'static str,
        geo: &Geo,
        default: Pos2,
    ) -> (Pos2, Option<Pos2>) {
        let target = self.offset_target(group, geo, default);
        let shown = self.animate(key, target);
        let mv = match self.last_pos.get(key) {
            Some(p) if (*p - shown).length() < 0.25 => None,
            _ => Some(shown),
        };
        if mv.is_some() {
            self.last_pos.insert(key, shown);
        }
        (shown, mv)
    }

    /// Position cible d'un élément : position par défaut + décalage de son groupe.
    fn offset_target(&self, group: &str, geo: &Geo, default: Pos2) -> Pos2 {
        let off = self
            .core
            .settings
            .offsets
            .get(group)
            .copied()
            .unwrap_or((0.0, 0.0));
        default + egui::vec2(off.0 * geo.size.x, off.1 * geo.size.y)
    }

    /// Rapproche la position affichée de la cible (amorti exponentiel, ~40 ms).
    fn animate(&mut self, key: &'static str, target: Pos2) -> Pos2 {
        let dt = self.frame_dt;
        let cur = self.anim_pos.entry(key).or_insert(target);
        let d = target - *cur;
        if d.length() < 0.3 || d.length() > 3000.0 || self.resizing.is_some() {
            *cur = target;
        } else {
            *cur += d * (1.0 - (-dt * ANIM_RATE).exp());
            self.animating = true;
        }
        *cur
    }

    /// Après affichage : transparence par couleur clé (Windows), mémorisation du rectangle
    /// de la fenêtre (aimantation) et début d'un déplacement à la souris.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn after_show(
        &mut self,
        key: &'static str,
        group: &'static str,
        title: &str,
        geo: &Geo,
        default: Pos2,
        size: Vec2,
        drag_started: Option<bool>,
    ) {
        let _ = platform::colorkey_window(title);
        let rect = Rect::from_min_size(self.offset_target(group, geo, default), size);
        self.win_geom.insert(key, WinGeom { group, rect, default });
        if let Some(shift) = drag_started {
            if self.drag_op.is_none() {
                self.drag_req = Some((key, shift));
            }
        }
    }

    /// Fenêtres collées (bord contre bord) à `key`, de proche en proche, `key` comprise.
    fn glued(&self, key: &'static str) -> Vec<&'static str> {
        let single: Vec<(&'static str, Rect)> = self
            .win_geom
            .iter()
            .filter(|(k, w)| **k == w.group)
            .map(|(k, w)| (*k, w.rect))
            .collect();
        let mut out = vec![key];
        let mut i = 0;
        while i < out.len() {
            let Some(a) = self.win_geom.get(out[i]).map(|w| w.rect) else {
                i += 1;
                continue;
            };
            for (k, b) in &single {
                if !out.contains(k) && touching(a, *b) {
                    out.push(k);
                }
            }
            i += 1;
        }
        out
    }

    /// Déplacement à la souris (appelé une fois par image, après l'affichage de toutes les
    /// fenêtres) : la fenêtre attrapée emmène celles qui lui sont collées (Maj : seule), et
    /// s'aimante aux autres fenêtres et aux bords du jeu.
    fn process_drag(&mut self, geo: &Geo, ppp: f32) {
        let cursor = platform::cursor().map(|(x, y)| Pos2::new(x / ppp, y / ppp));
        if let Some((key, shift)) = self.drag_req.take() {
            if let (Some(c), Some(me)) = (cursor, self.win_geom.get(key).cloned()) {
                let single = key == me.group;
                let keys: Vec<&'static str> = if single && !shift {
                    self.glued(key)
                } else {
                    // élément en plusieurs morceaux : tout le groupe
                    self.win_geom
                        .iter()
                        .filter(|(_, w)| w.group == me.group)
                        .map(|(k, _)| *k)
                        .collect()
                };
                let members = keys
                    .iter()
                    .filter_map(|k| {
                        let w = self.win_geom.get(k)?;
                        Some(DragMember { key: k, group: w.group, start: w.rect, default: w.default })
                    })
                    .collect();
                self.drag_op = Some(DragOp { start_cursor: c, members, snap: single });
            }
        }
        let Some(op) = self.drag_op.clone() else {
            self.framed.clear();
            return;
        };
        if !platform::left_button_down() {
            self.drag_op = None;
            self.framed.clear();
            self.mark_dirty();
            return;
        }
        let Some(c) = cursor else { return };
        let delta = c - op.start_cursor;
        let moving: HashSet<&'static str> = op.members.iter().map(|m| m.key).collect();
        let mut framed = moving.clone();
        let mut adj = Vec2::ZERO;
        if op.snap {
            let others: Vec<(Option<&'static str>, Rect)> = self
                .win_geom
                .iter()
                .filter(|(k, w)| **k == w.group && !moving.contains(*k))
                .map(|(k, w)| (Some(*k), w.rect))
                .collect();
            let area = Rect::from_min_size(geo.origin, geo.size);
            let rects: Vec<Rect> = op.members.iter().map(|m| m.start.translate(delta)).collect();
            let (mut bx, mut by): ((f32, Option<&'static str>), (f32, Option<&'static str>)) =
                ((SNAP + 1.0, None), (SNAP + 1.0, None));
            let take = |best: &mut (f32, Option<&'static str>), d: f32, k: Option<&'static str>| {
                if d.abs() < best.0.abs() && d.abs() <= SNAP {
                    *best = (d, k);
                }
            };
            for m in &rects {
                // bords intérieurs de la zone de jeu
                take(&mut bx, area.min.x - m.min.x, None);
                take(&mut bx, area.max.x - m.max.x, None);
                take(&mut by, area.min.y - m.min.y, None);
                take(&mut by, area.max.y - m.max.y, None);
                for (k, o) in &others {
                    let near_y = m.min.y < o.max.y + SNAP && m.max.y > o.min.y - SNAP;
                    let near_x = m.min.x < o.max.x + SNAP && m.max.x > o.min.x - SNAP;
                    // pas de chevauchement sur l'autre axe : l'une est au-dessus / à côté de l'autre
                    let stacked = m.min.y >= o.max.y - SNAP || m.max.y <= o.min.y + SNAP;
                    let beside = m.min.x >= o.max.x - SNAP || m.max.x <= o.min.x + SNAP;
                    if near_y {
                        // côte à côte
                        take(&mut bx, o.max.x + GAP - m.min.x, *k);
                        take(&mut bx, o.min.x - GAP - m.max.x, *k);
                    }
                    if near_x && stacked {
                        // l'une au-dessus de l'autre : bords gauches / droits alignés
                        take(&mut bx, o.min.x - m.min.x, *k);
                        take(&mut bx, o.max.x - m.max.x, *k);
                    }
                    if near_x {
                        take(&mut by, o.max.y + GAP - m.min.y, *k);
                        take(&mut by, o.min.y - GAP - m.max.y, *k);
                    }
                    if near_y && beside {
                        take(&mut by, o.min.y - m.min.y, *k);
                        take(&mut by, o.max.y - m.max.y, *k);
                    }
                }
            }
            if bx.0.abs() <= SNAP {
                adj.x = bx.0;
                framed.extend(bx.1);
            }
            if by.0.abs() <= SNAP {
                adj.y = by.0;
                framed.extend(by.1);
            }
        }
        for m in &op.members {
            let p = m.start.min + delta + adj;
            let off = (
                (p.x - m.default.x) / geo.size.x.max(1.0),
                (p.y - m.default.y) / geo.size.y.max(1.0),
            );
            self.core.settings.offsets.insert(m.group.to_string(), off);
        }
        self.framed = framed;
        self.animating = true;
    }

    /// Remet un élément (ou tout son groupe) à sa position par défaut ; la fenêtre y glisse
    /// aux images suivantes.
    pub(in crate::ui) fn reset_offset(&mut self, group: &str) {
        if self.core.settings.offsets.remove(group).is_some() {
            self.drag_op = None;
            self.mark_dirty();
        }
    }

    pub(in crate::ui) fn passthrough_cmd(&mut self, key: &'static str, value: bool) -> bool {
        let changed = self.passthrough.get(key) != Some(&value);
        self.passthrough.insert(key, value);
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn list_window(
        &mut self,
        ctx: &egui::Context,
        slot: usize,
        key: &'static str,
        title: &'static str,
        geo: &Geo,
        default_pos: Pos2,
        width: f32,
        bottom: f32,
        drawn_fit: f32,
        content: impl FnOnce(&mut egui::Ui, &super::widgets::Textures) -> Vec<(Rect, String)>,
    ) -> Option<Hover> {
        let locked = self.core.settings.overlay_locked;
        let ppp = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0)
            .max(0.5);
        // Taille : largeur choisie à la souris (sinon par défaut). Hauteur : celle choisie à la
        // souris si elle existe (la fenêtre fait alors exactement cette taille), sinon celle du
        // contenu. Seule autre limite : le bas autorisé (`bottom`, coordonnée écran), pour ne
        // pas recouvrir le bouton des options du jeu.
        let user = self.core.settings.list_sizes.get(key).copied();
        let default_w = width;
        let width = user.map(|u| u.0).unwrap_or(width).max(120.0);
        let (target, move_to) = self.place(key, geo, default_pos);
        let top_now = self.win_rects[slot].map(|r| r.min.y).unwrap_or(target.y);
        let room = (bottom - top_now.min(target.y).max(geo.origin.y)).max(60.0);
        let user_h = user.map(|u| u.1).filter(|h| *h > 0.0).map(|h| h.min(room));
        let limit = user_h.unwrap_or(room);
        // Avec une taille choisie plus large que la taille par défaut, le contenu peut grossir.
        let max_fit = if user_h.is_some() { (width / default_w.max(1.0)).clamp(1.0, 2.0) } else { 1.0 };
        // Réduction pour tenir dans la hauteur disponible. La hauteur mesurée l'a été avec la
        // réduction `fit_meas` (celle réellement dessinée) : on n'en change qu'après une mesure
        // faite avec la réduction en cours, et avec une hystérésis (grandir seulement si on
        // gagne nettement), sinon la fenêtre « respire » (grandit / rétrécit en boucle).
        if (self.fit_meas[slot] - self.fit[slot]).abs() < 0.001 {
            let natural = self.content_h[slot] / self.fit_meas[slot].max(0.01);
            let want = ((limit - 9.0) / natural.max(1.0)).clamp(0.45, max_fit);
            let cur = self.fit[slot];
            if want < cur - 0.004 || want > cur + 0.04 || (want >= max_fit && cur < max_fit && want - cur > 0.01) {
                self.fit[slot] = (want * 200.0).floor() / 200.0;
                ctx.request_repaint();
            }
        }
        // Alt + étirer : la hauteur choisie n'est qu'un maximum, la fenêtre suit son contenu.
        let max_only = self.core.settings.list_max.contains(key);
        // Pendant un Alt + étirer du bas, la fenêtre prend toute la hauteur maximale pour
        // montrer, par un cadre bleu, jusqu'où elle pourra s'étendre.
        let alt_resize = self
            .resizing
            .as_ref()
            .map(|r| r.slot == slot && r.max_only && r.edge.bottom)
            .unwrap_or(false);
        let h = match user_h {
            Some(h) if !max_only || alt_resize => h.max(60.0),
            _ => (self.content_h[slot] + 9.0).clamp(40.0, limit.max(40.0)),
        };
        let size = egui::vec2(width, h);
        let separate = self.core.settings.separate_windows;
        let builder = if separate {
            // fenêtre Windows normale : déplaçable sur un 2e écran, capturable par un logiciel de stream
            ViewportBuilder::default()
                .with_title(title)
                .with_decorations(true)
                .with_transparent(false)
                .with_taskbar(true)
                .with_active(false)
                .with_resizable(true)
                .with_inner_size(size)
                .with_position(target)
        } else {
            ViewportBuilder::default()
                .with_title(title)
                .with_decorations(false)
                .with_transparent(true)
                .with_window_level(egui::WindowLevel::AlwaysOnTop)
                .with_taskbar(false)
                .with_active(false)
                .with_resizable(false)
                .with_inner_size(size)
                .with_position(target)
                .with_mouse_passthrough(locked)
        };
        let locked = locked && !separate;
        let resize = (self.sizes[slot] - size).length() > 1.0;
        if resize {
            self.sizes[slot] = size;
        }
        let pass = self.passthrough_cmd(key, locked);
        let panel_op = self.core.settings.overlay_opacity.max(0.88);
        let textures = &self.textures;
        let mut content = Some(content);
        let mut measured = None;
        let mut hover = None;
        let mut drag: Option<bool> = None;
        let mut reset = false;
        let framed = self.framed.contains(key);
        let mut start_resize: Option<Edge> = None;
        let mut sep_size: Option<egui::Vec2> = None;
        let resizing_me = self.resizing.as_ref().map(|r| r.slot == slot).unwrap_or(false);
        let vid = if separate { ViewportId::from_hash_of((key, "fenetre")) } else { ViewportId::from_hash_of(key) };
        ctx.show_viewport_immediate(vid, builder, |ctx, _class| {
            if separate {
                // l'utilisateur gère position et taille : on lit la hauteur disponible
                if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                    sep_size = Some(r.size());
                }
            } else {
                if resize {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                }
                if let Some(p) = move_to {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
                }
            }
            if pass && !separate {
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(locked));
            }
            let inner = ctx.input(|i| i.viewport().inner_rect);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::default()
                        .fill(if separate { PANEL_BG } else { Color32::TRANSPARENT })
                        .inner_margin(4.0),
                )
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 2.0);
                    let top = ui.max_rect().min.y;
                    // fond unique du panneau, posé sous tout le contenu une fois mesuré
                    let bg_idx = ui.painter().add(egui::Shape::Noop);
                    let full = ctx.screen_rect();
                    // bord sous la souris (redimensionnement)
                    let edge = ctx
                        .pointer_hover_pos()
                        .filter(|_| !locked && !separate)
                        .and_then(|p| resize_edge(full, p));
                    if let Some(e) = edge {
                        ctx.set_cursor_icon(e.cursor());
                        if ctx.input(|i| i.pointer.primary_pressed()) {
                            start_resize = Some(e);
                        }
                    }
                    let bg =
                        ui.interact(ui.max_rect(), ui.id().with("drag"), Sense::click_and_drag());
                    if !locked
                        && !separate
                        && edge.is_none()
                        && bg.drag_started_by(egui::PointerButton::Primary)
                    {
                        drag = Some(ctx.input(|i| i.modifiers.shift));
                    }
                    if !locked && bg.secondary_clicked() {
                        reset = true;
                    }
                    let rows = match content.take() {
                        Some(c) => c(ui, textures),
                        None => Vec::new(),
                    };
                    measured = Some(ui.cursor().min.y - top);
                    if !separate {
                        let mut r = ctx.screen_rect().shrink(0.5);
                        if alt_resize {
                            // le fond suit le contenu, le reste de la fenêtre montre la limite
                            let content_bottom = r.min.y + measured.unwrap_or(r.height()) + 8.5;
                            r.max.y = r.max.y.min(content_bottom.max(r.min.y + 20.0));
                        }
                        let op = panel_op;
                        ui.painter().set(
                            bg_idx,
                            egui::Shape::Vec(vec![
                                egui::Shape::rect_filled(r, 8.0, with_alpha(PANEL_BG, op)),
                                egui::Shape::rect_stroke(
                                    r,
                                    8.0,
                                    Stroke::new(1.0_f32, with_alpha(PANEL_EDGE, 0.9)),
                                    egui::StrokeKind::Inside,
                                ),
                            ]),
                        );
                    }
                    // cadre de la fenêtre au survol (et pendant un redimensionnement)
                    let over = ctx.pointer_hover_pos().is_some()
                        || platform::cursor()
                            .zip(inner)
                            .map(|((cx, cy), r)| r.contains(Pos2::new(cx / ppp, cy / ppp)))
                            .unwrap_or(false);
                    if alt_resize && !separate {
                        let room_below = measured.map(|m| ctx.screen_rect().height() - m > 30.0).unwrap_or(false);
                        draw_max_frame(ctx, egui::Id::new("cadre-max").with(slot), room_below);
                    } else if (over || resizing_me || framed) && !separate {
                        draw_frame(ctx, egui::Id::new("cadre").with(slot), !locked);
                    }
                    // Survol : pointeur egui si l'overlay reçoit la souris, sinon position globale.
                    let cursor = ctx.pointer_hover_pos().or_else(|| {
                        let (cx, cy) = platform::cursor()?;
                        let o = inner?.min;
                        Some(Pos2::new(cx / ppp - o.x, cy / ppp - o.y))
                    });
                    if let (Some(c), Some(inner)) = (cursor, inner) {
                        if let Some((r, id)) = rows.iter().find(|(r, _)| r.contains(c)) {
                            let (card_id, caption) = match id.strip_prefix("gift:") {
                                Some(c) => (c.to_string(), Some("Créée par :".to_string())),
                                None => (id.clone(), None),
                            };
                            hover = Some(Hover {
                                card_id,
                                // l'aperçu se place à côté de la liste entière, pas de la ligne
                                screen_rect: Rect::from_min_max(
                                    Pos2::new(inner.min.x, inner.min.y + r.min.y),
                                    Pos2::new(inner.max.x, inner.min.y + r.max.y),
                                ),
                                left_side: slot % 2 == 1,
                                in_game: false,
                                mine: slot == 0 && caption.is_none(),
                                caption,
                            });
                        }
                    }
                });
            if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                self.win_rects[slot] = Some(r);
            }
        });
        if let Some(sz) = sep_size {
            let natural = self.content_h[slot] / self.fit_meas[slot].max(0.01);
            let want = ((sz.y - 6.0) / natural.max(1.0)).clamp(0.45, 1.0);
            if (want - self.fit[slot]).abs() > 0.015 {
                self.fit[slot] = want;
                ctx.request_repaint();
            }
        }
        if reset {
            self.reset_offset(key);
            if self.core.settings.list_sizes.remove(key).is_some() {
                self.mark_dirty();
            }
        }
        if let (Some(e), Some(r), Some((cx, cy))) =
            (start_resize, self.win_rects[slot], platform::cursor())
        {
            self.resizing = Some(ResizeOp {
                slot,
                edge: e,
                start_cursor: Pos2::new(cx / ppp, cy / ppp),
                start_rect: r,
                start_h: h,
                max_only: platform::alt_down() || ctx.input(|i| i.modifiers.alt),
            });
        }
        if let Some(op) = self.resizing.clone().filter(|r| r.slot == slot) {
            if let Some((cx, cy)) = platform::cursor() {
                let d = Pos2::new(cx / ppp, cy / ppp) - op.start_cursor;
                let mut w = op.start_rect.width();
                let mut nh = op.start_h;
                if op.edge.left {
                    w -= d.x;
                }
                if op.edge.right {
                    w += d.x;
                }
                if op.edge.bottom {
                    nh += d.y;
                }
                let w = w.max(120.0);
                let nh = if op.edge.bottom { nh.max(80.0).min(room) } else { user.map(|u| u.1).unwrap_or(0.0) };
                self.core.settings.list_sizes.insert(key.to_string(), (w, nh));
                if op.edge.bottom {
                    if op.max_only {
                        self.core.settings.list_max.insert(key.to_string());
                    } else {
                        self.core.settings.list_max.remove(key);
                    }
                }
                if op.edge.left {
                    // le bord droit reste en place
                    let new_x = op.start_rect.max.x - w;
                    let off = self.core.settings.offsets.entry(key.to_string()).or_insert((0.0, 0.0));
                    off.0 = (new_x - default_pos.x) / geo.size.x.max(1.0);
                }
                ctx.request_repaint();
            }
            if !platform::left_button_down() {
                self.resizing = None;
                self.mark_dirty();
            }
        }
        if !separate {
            self.after_show(key, key, title, geo, default_pos, size, drag);
        }
        if let Some(m) = measured {
            if (m - self.content_h[slot]).abs() > 0.5 || self.fit_meas[slot] != drawn_fit {
                self.content_h[slot] = m;
                ctx.request_repaint();
            }
            self.fit_meas[slot] = drawn_fit;
        }
        hover
    }
}

/// Distance d'aimantation et écart entre deux fenêtres collées (points).
const SNAP: f32 = 12.0;
const GAP: f32 = 2.0;
/// Vitesse de l'animation des fenêtres (1/s).
const ANIM_RATE: f32 = 28.0;

/// Rectangle cible d'une fenêtre affichée à cette image.
#[derive(Clone, Copy, Debug)]
pub(in crate::ui) struct WinGeom {
    pub group: &'static str,
    pub rect: Rect,
    pub default: Pos2,
}

#[derive(Clone, Debug)]
struct DragMember {
    key: &'static str,
    group: &'static str,
    start: Rect,
    default: Pos2,
}

/// Déplacement en cours : fenêtres emmenées et position de la souris au départ.
#[derive(Clone, Debug)]
pub(in crate::ui) struct DragOp {
    start_cursor: Pos2,
    members: Vec<DragMember>,
    /// Aimantation (fenêtres d'un seul tenant).
    snap: bool,
}

/// Deux fenêtres se touchent-elles (bord contre bord, à quelques points près) ?
fn touching(a: Rect, b: Rect) -> bool {
    const T: f32 = GAP + 3.0;
    let overlap_y = a.min.y < b.max.y - 1.0 && a.max.y > b.min.y + 1.0;
    let overlap_x = a.min.x < b.max.x - 1.0 && a.max.x > b.min.x + 1.0;
    let side = (a.min.x - b.max.x).abs() <= T || (b.min.x - a.max.x).abs() <= T;
    let stack = (a.min.y - b.max.y).abs() <= T || (b.min.y - a.max.y).abs() <= T;
    (side && overlap_y) || (stack && overlap_x)
}

/// Cadre d'une fenêtre (survol, déplacement, aimantation), avec la poignée de redimensionnement.
pub(in crate::ui) fn draw_frame(ctx: &egui::Context, id: egui::Id, handle: bool) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
    let r = ctx.screen_rect().shrink(0.5);
    let stroke = Stroke::new(1.5_f32, with_alpha(ACCENT, 0.9));
    p.rect_stroke(r, 3.0, stroke, egui::StrokeKind::Inside);
    if handle {
        for k in 1..=3 {
            let d = 4.0 * k as f32;
            p.line_segment(
                [Pos2::new(r.max.x - d, r.max.y - 1.0), Pos2::new(r.max.x - 1.0, r.max.y - d)],
                stroke,
            );
        }
    }
}

/// Bleu du cadre de hauteur maximale (Alt + étirer).
const MAX_BLUE: Color32 = Color32::from_rgb(70, 150, 255);

/// Cadre bleu de la hauteur maximale : toute la fenêtre (agrandie à cette hauteur pendant
/// le réglage), voile bleu léger, pointillés et mention « hauteur max » en bas s'il y a la place.
pub(in crate::ui) fn draw_max_frame(ctx: &egui::Context, id: egui::Id, label: bool) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
    let r = ctx.screen_rect().shrink(1.0);
    p.rect_filled(r, 6.0, with_alpha(MAX_BLUE, 0.10));
    let stroke = Stroke::new(2.0_f32, MAX_BLUE);
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    p.extend(egui::Shape::dashed_line(&corners, stroke, 7.0, 4.0));
    // trait plein en bas : c'est la limite qu'on est en train de régler
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(2.5_f32, MAX_BLUE));
    if !label {
        return;
    }
    p.text(
        Pos2::new(r.center().x, r.max.y - 4.0),
        egui::Align2::CENTER_BOTTOM,
        "hauteur max",
        egui::FontId::proportional(11.0),
        MAX_BLUE,
    );
}

/// Bord (ou coin) d'une liste attrapé à la souris pour la redimensionner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Edge {
    left: bool,
    right: bool,
    bottom: bool,
}

impl Edge {
    pub(in crate::ui) fn cursor(self) -> egui::CursorIcon {
        match (self.left, self.right, self.bottom) {
            (true, _, true) => egui::CursorIcon::ResizeSouthWest,
            (_, true, true) => egui::CursorIcon::ResizeSouthEast,
            (_, _, true) => egui::CursorIcon::ResizeVertical,
            _ => egui::CursorIcon::ResizeHorizontal,
        }
    }
}

/// Redimensionnement en cours (coordonnées écran, en points).
#[derive(Clone, Debug)]
pub struct ResizeOp {
    slot: usize,
    edge: Edge,
    start_cursor: Pos2,
    start_rect: Rect,
    start_h: f32,
    /// Alt enfoncé au début : on règle la taille maximale, pas une taille fixe.
    max_only: bool,
}

/// Bord sous le pointeur : 6 px à gauche, à droite et en bas (le haut sert à déplacer).
pub(in crate::ui) fn resize_edge(full: Rect, p: Pos2) -> Option<Edge> {
    const M: f32 = 6.0;
    let e = Edge {
        left: p.x <= full.min.x + M,
        right: p.x >= full.max.x - M,
        bottom: p.y >= full.max.y - M,
    };
    (e.left || e.right || e.bottom).then_some(e)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    #[test]
    fn touching_windows() {
        // côte à côte, écart de 2 points
        assert!(touching(r(0.0, 0.0, 100.0, 50.0), r(102.0, 10.0, 80.0, 80.0)));
        // l'une sous l'autre
        assert!(touching(r(0.0, 0.0, 100.0, 50.0), r(20.0, 52.0, 100.0, 40.0)));
        // trop loin
        assert!(!touching(r(0.0, 0.0, 100.0, 50.0), r(120.0, 0.0, 50.0, 50.0)));
        // seulement un coin commun
        assert!(!touching(r(0.0, 0.0, 100.0, 50.0), r(102.0, 52.0, 50.0, 50.0)));
    }
}

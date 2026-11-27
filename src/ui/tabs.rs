//! Onglets de la fenêtre principale.

use std::path::PathBuf;

use eframe::egui::{self, RichText, Sense};

use ardoise::cards::{class_color, class_name, Lang};
use ardoise::core::{format_label, Core};
use ardoise::ranked::{floor_label, format_duration, Rank, LEAGUES};
use ardoise::settings::{OpponentSection, PlayerSection};
use ardoise::db::GameRecord;
use ardoise::tracker::{self, CardRow, Deck};

use super::widgets::*;
use super::App;

const FORMATS: [&str; 4] = ["FT_STANDARD", "FT_WILD", "FT_TWIST", "FT_CLASSIC"];

impl App {
    fn simple_style(&self) -> RowStyle {
        RowStyle {
            scale: 1.0,
            opacity: 1.0,
            show_pct: self.core.settings.show_draw_chance,
            images: self.core.settings.card_images,
        }
    }

    pub(super) fn tab_live(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let st = self.simple_style();
        let Some(g) = self.core.proc.game.as_ref() else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("En attente d'une partie…").size(18.0));
                ui.add_space(6.0);
                ui.label(RichText::new("Lance Hearthstone puis une partie : Ardoise lit les journaux du jeu, rien n'est envoyé sur Internet.").color(CHALK_DIM));
                if let Some(m) = &self.log_config_msg {
                    ui.add_space(6.0);
                    ui.label(RichText::new(m).color(ACCENT));
                }
            });
            return;
        };
        let me = g.friendly_id();
        let opp = g.opponent_id();
        ui.horizontal(|ui| {
            ui.label(RichText::new(g.mode_label()).size(16.0).strong());
            if let (Some(me), Some(opp)) = (me, opp) {
                ui.label(
                    RichText::new(format!(
                        "Tours : toi {} · adversaire {}",
                        g.turns_of(me),
                        g.turns_of(opp)
                    ))
                    .color(CHALK_DIM),
                );
            }
            if g.ended {
                let o = g.outcome();
                let c = match o {
                    ardoise::game::Outcome::Win => win(),
                    ardoise::game::Outcome::Loss => loss(),
                    _ => CHALK_DIM,
                };
                ui.label(
                    RichText::new(format!("Terminée — {}", o.label()))
                        .color(c)
                        .strong(),
                );
            }
            if g.spectator {
                ui.label(RichText::new("Spectateur").color(CHALK_DIM));
            }
        });
        // Deck adverse renseigné à la main
        let allowed = g.game_type == "GT_VS_FRIEND" || self.core.settings.opponent_deck_any_mode;
        if allowed && !g.ended {
            ui.horizontal(|ui| {
                ui.label("Deck adverse :");
                ui.add(
                    egui::TextEdit::singleline(&mut self.opp_code)
                        .hint_text("code de deck de l'adversaire")
                        .desired_width(300.0),
                );
                if ui.button("Utiliser").clicked() {
                    match Deck::from_code("Adversaire", &self.opp_code, &self.core.cards) {
                        Ok(d) => {
                            self.opp_code_msg = Some(format!("{} cartes renseignées.", d.size()));
                            self.core.opponent_deck = Some(d);
                        }
                        Err(e) => self.opp_code_msg = Some(e.to_string()),
                    }
                }
                if self.core.opponent_deck.is_some() && ui.button("Retirer").clicked() {
                    self.core.opponent_deck = None;
                }
                if let Some(m) = &self.opp_code_msg {
                    ui.label(RichText::new(m).color(CHALK_DIM));
                }
            });
        }
        ui.separator();
        let g = self.core.proc.game.as_ref().unwrap();
        let deck = self.core.game_deck.clone();
        let pv = tracker::player_view(g, deck.as_ref(), &self.core.cards, lang);
        let ov = tracker::opponent_view_with(
            g,
            &self.core.cards,
            lang,
            self.core.opponent_deck.as_ref(),
        );
        let my_class = me
            .and_then(|me| g.hero_card(me))
            .and_then(|h| self.core.cards.get(h))
            .map(|c| c.class)
            .unwrap_or(0);
        let tex = &self.textures;
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("live-me")
                .show(&mut cols[0], |ui| match &pv {
                    Some(v) => {
                        let name = deck
                            .as_ref()
                            .map(|d| d.name.as_str())
                            .unwrap_or("Mon deck (aucune liste)");
                        header_box(
                            ui,
                            name,
                            &format!("Deck {} · Main {}", v.deck_count, v.hand_count),
                            Some(v.turns),
                            rgb(class_color(my_class)),
                            &st,
                        );
                        for r in &v.rows {
                            card_row(ui, r, &st, false, RowMarks::default(), tex);
                        }
                        ui.add_space(6.0);
                        let c = &v.counters;
                        ui.label(
                            RichText::new(format!(
                                "Plateau {} · PV {}+{} · fatigue {} · sorts {} · surpioche {}",
                                c.board_attack, c.health, c.armor,
                                c.next_fatigue, c.spells, c.overdraw
                            ))
                            .small()
                            .color(CHALK_DIM),
                        );
                    }
                    None => {
                        ui.label("Joueur local pas encore identifié.");
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt("live-opp")
                .show(&mut cols[1], |ui| {
                    if let Some(o) = &ov {
                        let title = if o.name.is_empty() { "Adversaire".to_string() } else { o.name.clone() };
                        header_box(
                            ui,
                            &title,
                            &format!("{} · Main {} · Deck {}", class_name(o.class, lang), o.hand.len(), o.deck_count),
                            Some(o.turns),
                            rgb(class_color(o.class)),
                            &st,
                        );
                        for sv in &o.secret_views {
                            match &sv.known {
                                Some(k) => {
                                    ui.label(RichText::new(format!("Secret : {k}")).color(ACCENT));
                                }
                                None => {
                                    let left: Vec<&str> = sv
                                        .candidates
                                        .iter()
                                        .filter(|c| !c.3)
                                        .map(|c| c.1.as_str())
                                        .collect();
                                    ui.label(
                                        RichText::new(format!("Secret possible : {}", left.join(", ")))
                                            .color(ACCENT),
                                    );
                                }
                            }
                        }
                        let rows = o.deck_rows.as_ref().unwrap_or(&o.played);
                        let played_mode = o.deck_rows.is_none();
                        for r in rows {
                            card_row(ui, r, &st, played_mode, RowMarks { discarded: r.discarded, ..Default::default() }, tex);
                        }
                        if !o.created_played.is_empty() {
                            ui.label(RichText::new("Créées et jouées").small().color(CHALK_DIM));
                            for (name, n) in &o.created_played {
                                ui.label(RichText::new(format!("  {name} ×{n}")).small().color(CHALK_DIM));
                            }
                        }
                    }
                });
        });
    }

    pub(super) fn tab_decks(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.heading("Mes decks");
            if ui.checkbox(&mut self.core.settings.auto_deck, "Utiliser le deck choisi en jeu").changed() {
                self.core.settings_dirty = true;
            }
            if ui.checkbox(&mut self.core.settings.import_collection, "Importer les decks de ma collection (Decks.log)").changed() {
                self.core.settings_dirty = true;
            }
            ui.separator();
            let mut remove = None;
            let show_avail = self.core.settings.mulligan_availability;
            egui::ScrollArea::vertical().id_salt("decklist").max_height(ui.available_height() - 210.0).show(ui, |ui| {
                if self.core.settings.decks.is_empty() {
                    ui.label(RichText::new("Aucun deck. Colle un code de deck ci-dessous, ou lance une partie : le deck choisi en jeu est détecté automatiquement.").color(CHALK_DIM));
                }
                for d in &self.core.settings.decks {
                    let active = self.core.settings.active_deck.as_deref() == Some(d.name.as_str());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, rgb(class_color(d.class)));
                        let sel = self.selected_deck.as_deref() == Some(d.name.as_str());
                        let label = if active { RichText::new(format!("{}  (actif)", d.name)).color(ACCENT) } else { RichText::new(&d.name) };
                        if ui.selectable_label(sel, label).clicked() {
                            self.selected_deck = Some(d.name.clone());
                        }
                        ui.label(RichText::new(format!("{} · {} cartes", class_name(d.class, lang), d.size())).small().color(CHALK_DIM));
                        if show_avail {
                            if let Some(db) = &self.core.db {
                                let n = db.mulligan_games(&d.name).unwrap_or(0);
                                let (txt, col) = if n >= 20 { ("mulligan ✔", win()) } else { ("mulligan", CHALK_DIM) };
                                ui.label(RichText::new(format!("{txt} {n}/20")).small().color(col))
                                    .on_hover_text("Parties enregistrées avec ce deck pour le guide de mulligan (pertinent après une vingtaine).");
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Supprimer").clicked() {
                                remove = Some(d.name.clone());
                            }
                        });
                    });
                }
            });
            if let Some(n) = remove {
                self.core.settings.decks.retain(|d| d.name != n);
                if self.core.settings.active_deck.as_deref() == Some(n.as_str()) {
                    self.core.settings.active_deck = None;
                }
                self.core.settings_dirty = true;
            }
            ui.separator();
            ui.label(RichText::new("Importer un code de deck").strong());
            ui.add(egui::TextEdit::singleline(&mut self.import_name).hint_text("Nom (facultatif)"));
            ui.add(egui::TextEdit::multiline(&mut self.import_code).desired_rows(3).hint_text("Colle ici le code copié depuis le jeu (AAEC…)"));
            if ui.button("Importer").clicked() {
                let name_from_block = self.import_code.lines().find_map(|l| l.trim().strip_prefix("### ").map(|s| s.trim().to_string()));
                let name = if !self.import_name.trim().is_empty() {
                    self.import_name.trim().to_string()
                } else {
                    name_from_block.unwrap_or_else(|| format!("Deck {}", self.core.settings.decks.len() + 1))
                };
                match Deck::from_code(&name, &self.import_code, &self.core.cards) {
                    Ok(d) => {
                        self.import_msg = Some((true, format!("« {} » importé ({} cartes).", d.name, d.size())));
                        self.selected_deck = Some(d.name.clone());
                        self.core.settings.upsert_deck(d);
                        self.core.settings_dirty = true;
                        self.import_code.clear();
                        self.import_name.clear();
                    }
                    Err(e) => self.import_msg = Some((false, e.to_string())),
                }
            }
            if let Some((ok, m)) = &self.import_msg {
                ui.label(RichText::new(m).color(if *ok { win() } else { loss() }));
            }

            // Détail du deck sélectionné
            let ui = &mut cols[1];
            let Some(name) = self.selected_deck.clone() else {
                ui.label(RichText::new("Sélectionne un deck pour voir sa liste.").color(CHALK_DIM));
                return;
            };
            let Some(deck) = self.core.settings.decks.iter().find(|d| d.name == name).cloned() else { return };
            ui.heading(&deck.name);
            ui.horizontal(|ui| {
                let active = self.core.settings.active_deck.as_deref() == Some(deck.name.as_str());
                if ui.add_enabled(!active, egui::Button::new("Utiliser ce deck")).clicked() {
                    self.core.settings.active_deck = Some(deck.name.clone());
                    if self.core.proc.game.as_ref().map(|g| !g.ended).unwrap_or(false) {
                        self.core.game_deck = Some(deck.clone());
                    }
                    self.core.settings_dirty = true;
                }
                if ui.button("Copier le code").clicked() {
                    ui.ctx().copy_text(deck.code.clone());
                }
            });
            // Objectif Légende pour ce deck
            let info = self.core.legend_info(Some(&deck), None);
            legend_summary(ui, &info);
            let mut rows: Vec<CardRow> = deck
                .cards
                .iter()
                .map(|(id, n)| {
                    let c = self.core.cards.get(id);
                    CardRow {
                        card_id: id.clone(),
                        name: c.map(|c| c.name(lang).to_string()).unwrap_or_else(|| id.clone()),
                        cost: c.map(|c| c.cost).unwrap_or(0),
                        rarity: c.map(|c| c.rarity).unwrap_or(0),
                        total: *n,
                        remaining: *n,
                        ..Default::default()
                    }
                })
                .collect();
            rows.sort_by(|a, b| a.cost.cmp(&b.cost).then(a.name.cmp(&b.name)));
            let mut curve = [0u32; 8];
            for r in &rows {
                curve[(r.cost.clamp(0, 7)) as usize] += r.total;
            }
            mana_curve(ui, &curve);
            let st = RowStyle { scale: 1.0, opacity: 1.0, show_pct: false, images: self.core.settings.card_images };
            let ids: Vec<String> = rows.iter().map(|r| r.card_id.clone()).collect();
            for id in ids {
                self.want_image(ardoise::images::Kind::Tile, &id);
            }
            let tex = &self.textures;
            egui::ScrollArea::vertical().id_salt("deckdetail").show(ui, |ui| {
                for r in &rows {
                    card_row(ui, r, &st, false, RowMarks::default(), tex);
                }
                for (owner, cards) in &deck.sideboards {
                    let owner_name = self.core.cards.get(owner).map(|c| c.name(lang)).unwrap_or(owner);
                    ui.label(RichText::new(format!("Annexe de {owner_name}")).small().color(ACCENT));
                    for (id, n) in cards {
                        let c = self.core.cards.get(id);
                        let r = CardRow {
                            card_id: id.clone(),
                            name: c.map(|c| c.name(lang).to_string()).unwrap_or_else(|| id.clone()),
                            cost: c.map(|c| c.cost).unwrap_or(0),
                            rarity: c.map(|c| c.rarity).unwrap_or(0),
                            total: *n,
                            remaining: *n,
                            ..Default::default()
                        };
                        card_row(ui, &r, &st, false, RowMarks::default(), tex);
                    }
                }
            });
        });
    }

    pub(super) fn tab_history(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        if self.core.db.is_none() {
            ui.label("Historique indisponible (base SQLite inaccessible).");
            return;
        }
        self.deck_filter(ui);
        ui.separator();
        let mut open_replay: Option<GameRecord> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("history")
                .striped(true)
                .num_columns(10)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "", "Date", "Mode", "Deck", "Adversaire", "Classe", "Résultat", "Tours", "Durée",
                        "Ordre",
                    ] {
                        ui.label(RichText::new(h).strong().color(ACCENT));
                    }
                    ui.end_row();
                    for g in &self.history {
                        let ignored = self.excl.reason(g);
                        let dim = |t: RichText| if ignored.is_some() { t.color(CHALK_DIM).italics() } else { t };
                        if ui
                            .small_button("▶")
                            .on_hover_text("Revoir la partie tour par tour")
                            .clicked()
                        {
                            open_replay = Some(g.clone());
                        }
                        ui.label(dim(RichText::new(&g.played_at)));
                        ui.label(dim(RichText::new(&g.mode)));
                        ui.label(dim(RichText::new(&g.deck_name)));
                        let opp_cards: Vec<(String, u32)> =
                            serde_json::from_str(&g.opponent_cards).unwrap_or_default();
                        let tip = opp_cards
                            .iter()
                            .map(|(id, n)| {
                                format!(
                                    "{n} × {}",
                                    self.core.cards.get(id).map(|c| c.name(lang)).unwrap_or(id)
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        let r = ui.label(dim(RichText::new(if g.opponent_name.is_empty() {
                            "?"
                        } else {
                            &g.opponent_name
                        })));
                        if !tip.is_empty() {
                            r.on_hover_text(format!("Cartes vues :\n{tip}"));
                        }
                        ui.label(
                            RichText::new(class_name(g.opponent_class, lang))
                                .color(rgb(class_color(g.opponent_class))),
                        );
                        let c = match g.result.as_str() {
                            "Victoire" => win(),
                            "Défaite" => loss(),
                            _ => CHALK_DIM,
                        };
                        match ignored {
                            Some(why) => {
                                ui.label(RichText::new(format!("{} (ignorée : {why})", g.result)).color(CHALK_DIM).italics());
                            }
                            None => {
                                ui.label(RichText::new(&g.result).color(c).strong());
                            }
                        }
                        ui.label(dim(RichText::new(g.turns.to_string())));
                        ui.label(dim(RichText::new(if g.duration > 0 {
                            format!("{}:{:02}", g.duration / 60, g.duration % 60)
                        } else {
                            "–".into()
                        })));
                        ui.label(dim(RichText::new(if g.went_first { "1er" } else { "Pièce" })));
                        ui.end_row();
                    }
                });
        });
        if let Some(g) = open_replay {
            let plays = self
                .core
                .db
                .as_ref()
                .and_then(|db| db.plays(&g.key).ok())
                .unwrap_or_default();
            let last = plays.iter().map(|p| p.turn).max().unwrap_or(1).max(1);
            self.replay = Some(Replay { game: g, plays, turn: last, show_draws: true, show_burned: true });
        }
    }

    /// Barre de filtres commune à l'historique et aux statistiques.
    fn deck_filter(&mut self, ui: &mut egui::Ui) {
        use ardoise::history::{FormatF, ModeF, Period};
        let lang = self.lang();
        let mut changed = false;
        let mut decks: Vec<String> = Vec::new();
        for g in &self.all_games {
            if !decks.contains(&g.deck_name) {
                decks.push(g.deck_name.clone());
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Deck :");
            let mut f = self.filter_deck.clone();
            egui::ComboBox::from_id_salt("filter")
                .selected_text(f.clone().unwrap_or_else(|| "Tous".into()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut f, None, "Tous");
                    for d in &decks {
                        ui.selectable_value(&mut f, Some(d.clone()), d);
                    }
                });
            if f != self.filter_deck {
                self.filter_deck = f;
                self.hfilter.version = None;
                self.reload_history();
            }
            let fl = &mut self.hfilter;
            egui::ComboBox::from_id_salt("period")
                .selected_text(fl.period.label())
                .show_ui(ui, |ui| {
                    for p in Period::ALL {
                        changed |= ui.selectable_value(&mut fl.period, p, p.label()).changed();
                    }
                });
            if fl.period == Period::Custom {
                ui.label("du");
                changed |= ui.add(egui::TextEdit::singleline(&mut fl.from).hint_text("AAAA-MM-JJ").desired_width(84.0)).changed();
                ui.label("au");
                changed |= ui.add(egui::TextEdit::singleline(&mut fl.to).hint_text("AAAA-MM-JJ").desired_width(84.0)).changed();
            }
            egui::ComboBox::from_id_salt("mode")
                .selected_text(fl.mode.label())
                .show_ui(ui, |ui| {
                    for m in ModeF::ALL {
                        changed |= ui.selectable_value(&mut fl.mode, m, m.label()).changed();
                    }
                });
            egui::ComboBox::from_id_salt("format")
                .selected_text(fl.format.label())
                .show_ui(ui, |ui| {
                    for m in FormatF::ALL {
                        changed |= ui.selectable_value(&mut fl.format, m, m.label()).changed();
                    }
                });
            if ui
                .selectable_label(self.show_filters, "Plus de filtres…")
                .clicked()
            {
                self.show_filters = !self.show_filters;
            }
            let n = self.history.len();
            let counted = self.counted().len();
            ui.label(
                RichText::new(if counted == n {
                    format!("{n} partie(s)")
                } else {
                    format!("{n} partie(s), {counted} comptée(s)")
                })
                .color(CHALK_DIM),
            );
            if ui.button("Exporter (CSV)").on_hover_text("Les parties affichées, dans un fichier lisible par Excel (dossier Documents).").clicked() {
                let refs: Vec<&GameRecord> = self.history.iter().collect();
                let csv = ardoise::history::to_csv(&refs, &self.core.cards);
                let dir = dirs::document_dir().or_else(ardoise::settings::data_dir).unwrap_or_default();
                let path = dir.join(format!("ardoise-historique-{}.csv", chrono::Local::now().format("%Y-%m-%d_%H%M")));
                self.export_msg = Some(match std::fs::write(&path, format!("\u{feff}{csv}")) {
                    Ok(_) => format!("Exporté : {}", path.display()),
                    Err(e) => format!("Export impossible : {e}"),
                });
            }
            if let Some(m) = &self.export_msg {
                ui.label(RichText::new(m).small().color(CHALK_DIM));
            }
        });
        if self.show_filters {
            let fl = &mut self.hfilter;
            ui.horizontal_wrapped(|ui| {
                ui.label("Résultat :");
                changed |= ui.selectable_value(&mut fl.won, None, "tous").changed();
                changed |= ui.selectable_value(&mut fl.won, Some(true), "victoires").changed();
                changed |= ui.selectable_value(&mut fl.won, Some(false), "défaites").changed();
                ui.separator();
                ui.label("Ordre :");
                changed |= ui.selectable_value(&mut fl.first, None, "tous").changed();
                changed |= ui.selectable_value(&mut fl.first, Some(true), "1er").changed();
                changed |= ui.selectable_value(&mut fl.first, Some(false), "pièce").changed();
                ui.separator();
                ui.label("Tours :");
                changed |= ui.add(egui::DragValue::new(&mut fl.turns_min).range(0..=60).prefix("min ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut fl.turns_max).range(0..=60).prefix("max ").custom_formatter(|v, _| if v == 0.0 { "–".into() } else { format!("{v}") })).changed();
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Classe adverse :");
                egui::ComboBox::from_id_salt("oppclass")
                    .selected_text(if fl.opp_class == 0 { "toutes".to_string() } else { class_name(fl.opp_class, lang).to_string() })
                    .show_ui(ui, |ui| {
                        changed |= ui.selectable_value(&mut fl.opp_class, 0, "toutes").changed();
                        for c in [2, 3, 4, 5, 6, 7, 8, 9, 10, 14, 1] {
                            changed |= ui.selectable_value(&mut fl.opp_class, c, class_name(c, lang)).changed();
                        }
                    });
                ui.label("Adversaire :");
                changed |= ui.add(egui::TextEdit::singleline(&mut fl.opponent).hint_text("pseudo").desired_width(120.0)).changed();
                if let Some(v) = &fl.version {
                    ui.label(RichText::new(format!("version : {}…", &v[..v.len().min(12)])).color(ACCENT));
                    if ui.small_button("✖").clicked() {
                        fl.version = None;
                        changed = true;
                    }
                }
                if ui.button("Réinitialiser").clicked() {
                    *fl = ardoise::history::Filter { deck: fl.deck.clone(), ..Default::default() };
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Ne pas compter :");
                let s = &mut self.core.settings;
                let a = ui.checkbox(&mut s.ignore_zero_turns, "les parties à 0 tour").changed();
                let b = ui
                    .checkbox(&mut s.ignore_wrong_deck, "les parties jouées avec un autre deck")
                    .on_hover_text("Au moins 3 cartes de départ révélées absentes du deck enregistré (deck modifié sans réimport, mauvaise détection…).")
                    .changed();
                if a || b {
                    self.excl.zero_turns = s.ignore_zero_turns;
                    self.excl.wrong_deck = s.ignore_wrong_deck;
                    self.core.settings_dirty = true;
                    changed = true;
                }
            });
        }
        if changed {
            self.apply_filters();
        }
    }

    pub(super) fn tab_stats(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        if self.all_games.is_empty() {
            ui.label(RichText::new("Pas encore de partie enregistrée.").color(CHALK_DIM));
            return;
        }
        self.deck_filter(ui);
        ui.separator();
        let counted: Vec<GameRecord> = self.counted().into_iter().cloned().collect();
        let refs: Vec<&GameRecord> = counted.iter().collect();
        egui::ScrollArea::vertical().show(ui, |ui| {
            // --- winrate dans le temps
            ui.heading("Winrate dans le temps");
            let tl = ardoise::history::timeline(&refs);
            if tl.len() < 2 {
                ui.label(RichText::new("Il faut des parties sur au moins deux jours.").color(CHALK_DIM));
            } else {
                line_chart(ui, &tl);
            }
            ui.add_space(10.0);
            // --- meilleurs / pires matchups
            let (best, worst) = ardoise::history::matchups(&refs, 3);
            if !best.is_empty() {
                ui.columns(2, |cols| {
                    cols[0].heading("Meilleurs matchups");
                    for s in &best {
                        let c: i32 = s.label.parse().unwrap_or(0);
                        winrate_bar(&mut cols[0], class_name(c, lang), s, rgb(class_color(c)));
                    }
                    cols[1].heading("Pires matchups");
                    for s in &worst {
                        let c: i32 = s.label.parse().unwrap_or(0);
                        winrate_bar(&mut cols[1], class_name(c, lang), s, rgb(class_color(c)));
                    }
                });
                ui.label(RichText::new("Classes adverses affrontées au moins 3 fois.").small().color(CHALK_DIM));
                ui.add_space(10.0);
            }
            if let Some((avg, long, long_games)) = ardoise::history::timing(&refs) {
                ui.heading("Temps de jeu");
                ui.label(format!(
                    "{avg:.0} s par tour en moyenne · {long} tour(s) de plus de 65 s (chrono presque écoulé) dans {long_games} partie(s)"
                ));
                ui.label(RichText::new("Mesuré à partir de la v0.12.").small().color(CHALK_DIM));
                ui.add_space(10.0);
            }
            ui.columns(2, |cols| {
                cols[0].heading("Par deck");
                for s in &self.stats_deck {
                    winrate_bar(&mut cols[0], &s.label, s, CHALK);
                }
                cols[0].add_space(10.0);
                cols[0].heading("Par mode");
                for s in &self.stats_mode {
                    winrate_bar(&mut cols[0], &s.label, s, CHALK);
                }
                let ui = &mut cols[1];
                ui.heading("Contre chaque classe");
                class_bars(ui, &self.stats_class, lang);
                ui.add_space(10.0);
                ui.heading("Ordre de jeu");
                let (a, b) = self.stats_order.clone();
                winrate_bar(ui, &a.label, &a, CHALK);
                winrate_bar(ui, &b.label, &b, CHALK);
            });
            ui.add_space(12.0);
            // --- versions du deck
            if let Some(deck) = self.filter_deck.clone() {
                let vers = ardoise::history::versions(&self.all_games, &deck, &self.core.cards);
                if !vers.is_empty() {
                    ui.heading("Versions du deck");
                    let mut pick: Option<Option<String>> = None;
                    for v in vers.iter().rev() {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let cur = self.hfilter.version.as_deref() == Some(v.code.as_str());
                                ui.label(RichText::new(format!("v{}", v.number)).strong().color(ACCENT));
                                ui.label(format!("du {} au {}", &v.first[..v.first.len().min(10)], &v.last[..v.last.len().min(10)]));
                                winrate_bar(ui, "", &v.stat, CHALK);
                                if cur {
                                    if ui.button("Toutes les versions").clicked() {
                                        pick = Some(None);
                                    }
                                } else if ui.button("Filtrer").clicked() {
                                    pick = Some(Some(v.code.clone()));
                                }
                                if ui.small_button("Copier le code").clicked() {
                                    ui.ctx().copy_text(v.code.clone());
                                }
                            });
                            if v.number > 1 {
                                let name = |c: &String| self.core.cards.get(c).map(|x| x.name(lang).to_string()).unwrap_or_else(|| c.clone());
                                let plus: Vec<String> = v.added.iter().map(|(c, n)| format!("+{n} {}", name(c))).collect();
                                let minus: Vec<String> = v.removed.iter().map(|(c, n)| format!("−{n} {}", name(c))).collect();
                                if plus.is_empty() && minus.is_empty() {
                                    ui.label(RichText::new("même liste (ordre ou sideboard modifié)").small().color(CHALK_DIM));
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        for t in &plus {
                                            ui.label(RichText::new(t).color(win()));
                                        }
                                        for t in &minus {
                                            ui.label(RichText::new(t).color(loss()));
                                        }
                                    });
                                }
                            } else {
                                ui.label(RichText::new("première version jouée").small().color(CHALK_DIM));
                            }
                        });
                    }
                    if let Some(p) = pick {
                        self.hfilter.version = p;
                        self.apply_filters();
                    }
                    ui.add_space(12.0);
                }
            }
            match &self.filter_deck {
                None => {
                    ui.label(RichText::new("Choisis un deck ci-dessus pour voir ses versions et les statistiques par carte.").color(CHALK_DIM));
                }
                Some(_) if self.card_stats.is_empty() => {
                    ui.label(RichText::new("Pas encore de statistiques par carte pour ce deck (enregistrées à partir de la v0.3).").color(CHALK_DIM));
                }
                Some(_) => {
                    ui.heading("Par carte");
                    let mut stats = self.card_stats.clone();
                    stats.sort_by(|a, b| {
                        let ca = self.core.cards.get(&a.card_id).map(|c| c.cost).unwrap_or(0);
                        let cb = self.core.cards.get(&b.card_id).map(|c| c.cost).unwrap_or(0);
                        ca.cmp(&cb)
                    });
                    egui::Grid::new("cardstats").striped(true).num_columns(6).spacing([14.0, 4.0]).show(ui, |ui| {
                        for h in ["Carte", "Gardée au mulligan", "Gardée (fréquence)", "Piochée", "Jouée", "Jamais piochée"] {
                            ui.label(RichText::new(h).strong().color(ACCENT));
                        }
                        ui.end_row();
                        for c in &stats {
                            ui.label(self.core.cards.get(&c.card_id).map(|x| x.name(lang)).unwrap_or(&c.card_id));
                            ui.label(pct(&c.kept));
                            ui.label(if c.offered > 0 { format!("{:.0} % ({} prop.)", c.keep_rate() * 100.0, c.offered) } else { "–".into() });
                            ui.label(pct(&c.drawn));
                            ui.label(pct(&c.played));
                            ui.label(pct(&c.not_drawn));
                            ui.end_row();
                        }
                    });
                    ui.label(RichText::new(if self.hfilter.version.is_some() {
                        "Pourcentage de victoires des parties concernées (nombre de parties entre parenthèses). Version filtrée uniquement."
                    } else {
                        "Pourcentage de victoires des parties concernées (nombre de parties entre parenthèses). Toutes versions : « Filtrer » sur une version ci-dessus pour ses chiffres seuls."
                    }).small().color(CHALK_DIM));
                }
            }
        });
    }

    /// OutFinder : choisir une carte qui génère du hasard et parcourir son pool avec filtres.
    pub(super) fn tab_outfinder(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let my_class = self
            .core
            .proc
            .game
            .as_ref()
            .and_then(|g| g.friendly_id().and_then(|p| g.hero_card(p)))
            .and_then(|h| self.core.cards.get(h))
            .map(|c| c.class)
            .or_else(|| self.core.settings.active().map(|d| d.class))
            .unwrap_or(0);
        ui.horizontal(|ui| {
            ui.label("Carte :");
            ui.add(egui::TextEdit::singleline(&mut self.of_query).hint_text("nom de la carte (fr ou en)").desired_width(220.0));
            ui.checkbox(&mut self.of_wild, "Libre (Wild)");
            ui.label(RichText::new(format!("Classe : {}", class_name(my_class, lang))).color(CHALK_DIM))
                .on_hover_text("Les Découvertes proposent les cartes de ta classe et neutres (classe du deck actif ou de la partie en cours).");
        });
        ui.separator();
        let standard = !self.of_wild;
        ui.columns(2, |cols| {
            // --- liste des cartes à pool
            let ui = &mut cols[0];
            egui::ScrollArea::vertical().id_salt("of_list").show(ui, |ui| {
                let q = self.of_query.trim().to_lowercase();
                let mut shown = 0;
                if q.is_empty() {
                    if let Some(deck) = self.core.settings.active().cloned() {
                        ui.label(RichText::new(format!("Dans « {} »", deck.name)).strong().color(ACCENT));
                        for (cid, _) in &deck.cards {
                            let Some(c) = self.core.cards.get(cid) else { continue };
                            if ardoise::outfinder::spec_of(c).is_none() {
                                continue;
                            }
                            shown += 1;
                            if ui.selectable_label(self.of_card.as_deref() == Some(cid), format!("({}) {}", c.cost, c.name(lang))).clicked() {
                                self.of_card = Some(cid.clone());
                                self.of_cost = None;
                            }
                        }
                        if shown == 0 {
                            ui.label(RichText::new("Aucune carte de ce deck ne génère de carte aléatoire.").color(CHALK_DIM));
                        }
                    } else {
                        ui.label(RichText::new("Tape le nom d'une carte, ou choisis un deck actif.").color(CHALK_DIM));
                    }
                } else {
                    let cards = &self.core.cards;
                    let index = self.of_index.get_or_insert_with(|| {
                        cards
                            .iter()
                            .filter(|c| c.collectible && ardoise::outfinder::spec_of(c).is_some())
                            .map(|c| c.id.clone())
                            .collect()
                    });
                    let mut hits: Vec<(i32, String, String)> = index
                        .iter()
                        .filter_map(|id| cards.get(id))
                        .filter(|c| c.name_fr.to_lowercase().contains(&q) || c.name_en.to_lowercase().contains(&q))
                        .map(|c| (c.cost, c.name(lang).to_string(), c.id.clone()))
                        .collect();
                    hits.sort();
                    hits.dedup_by(|a, b| a.1 == b.1);
                    for (cost, name, id) in hits.iter().take(80) {
                        if ui.selectable_label(self.of_card.as_deref() == Some(id), format!("({cost}) {name}")).clicked() {
                            self.of_card = Some(id.clone());
                            self.of_cost = None;
                        }
                    }
                    if hits.is_empty() {
                        ui.label(RichText::new("Aucune carte trouvée qui génère du hasard.").color(CHALK_DIM));
                    }
                }
            });
            // --- pool de la carte choisie
            let ui = &mut cols[1];
            let Some(cid) = self.of_card.clone() else {
                ui.label(RichText::new("Choisis une carte à gauche.").color(CHALK_DIM));
                return;
            };
            let Some(card) = self.core.cards.get(&cid).cloned() else { return };
            let Some(pool) = ardoise::outfinder::pool(&card, &self.core.cards, my_class, 0, standard) else {
                ui.label("Pas de pool fixe pour cette carte.");
                return;
            };
            ui.label(RichText::new(card.name(lang)).heading().color(ACCENT));
            ui.label(RichText::new(format!("« {} »", pool.phrase)).italics().color(CHALK_DIM));
            let median = pool.median_cost(&self.core.cards).map(|m| format!(" · coût médian {m}")).unwrap_or_default();
            ui.label(format!(
                "{} — {} carte(s){median}",
                if pool.spec.discover { "Découverte (ta classe + neutres)" } else { "Aléatoire (toutes classes)" },
                pool.cards.len()
            ));
            ui.horizontal_wrapped(|ui| {
                ui.label("Coût :");
                if ui.selectable_label(self.of_cost.is_none(), "tous").clicked() {
                    self.of_cost = None;
                }
                for c in 0..=10 {
                    let n = pool.cards.iter().filter(|id| self.core.cards.get(id).map(|x| x.cost.min(10) == c).unwrap_or(false)).count();
                    if n == 0 {
                        continue;
                    }
                    let label = if c == 10 { format!("10+ ({n})") } else { format!("{c} ({n})") };
                    if ui.selectable_label(self.of_cost == Some(c), label).clicked() {
                        self.of_cost = Some(c);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Mot-clé :");
                ui.add(egui::TextEdit::singleline(&mut self.of_text).hint_text("ex. provocation, pioche, dégâts…").desired_width(200.0));
            });
            let kw = self.of_text.trim().to_lowercase();
            let st = RowStyle { show_pct: false, ..self.simple_style() };
            let mut want = Vec::new();
            egui::ScrollArea::vertical().id_salt("of_pool").show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for id in &pool.cards {
                    let Some(c) = self.core.cards.get(id) else { continue };
                    if self.of_cost.map(|v| c.cost.min(10) != v).unwrap_or(false) {
                        continue;
                    }
                    if !kw.is_empty()
                        && !c.text_fr.to_lowercase().contains(&kw)
                        && !c.text_en.to_lowercase().contains(&kw)
                        && !c.name(lang).to_lowercase().contains(&kw)
                    {
                        continue;
                    }
                    want.push(id.clone());
                    let row = CardRow {
                        card_id: id.clone(),
                        name: c.name(lang).to_string(),
                        cost: c.cost,
                        rarity: c.rarity,
                        total: 1,
                        remaining: 1,
                        ..Default::default()
                    };
                    let r = card_row(ui, &row, &st, true, RowMarks::default(), &self.textures);
                    let resp = ui.interact(r.rect, ui.id().with(("of", id)), Sense::hover());
                    resp.on_hover_text(c.text(lang));
                }
            });
            for id in want {
                self.want_image(ardoise::images::Kind::Tile, &id);
            }
        });
    }

    /// Méta locale : classes et cartes adverses les plus croisées (selon les filtres).
    pub(super) fn tab_meta(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        if self.all_games.is_empty() {
            ui.label(RichText::new("Pas encore de partie enregistrée.").color(CHALK_DIM));
            return;
        }
        self.deck_filter(ui);
        ui.label(RichText::new("Calculée sur tes parties uniquement (filtres ci-dessus ; « Saison en cours » conseillé).").small().color(CHALK_DIM));
        ui.separator();
        let counted: Vec<GameRecord> = self.counted().into_iter().cloned().collect();
        let refs: Vec<&GameRecord> = counted.iter().collect();
        let (classes, cards) = ardoise::history::meta(&refs, 40);
        let mut want = Vec::new();
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.heading("Classes adverses");
            egui::Grid::new("metaclasses").striped(true).num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                for h in ["Classe", "Part", "Mon bilan"] {
                    ui.label(RichText::new(h).strong().color(ACCENT));
                }
                ui.end_row();
                for (st, share) in &classes {
                    let c: i32 = st.label.parse().unwrap_or(0);
                    ui.label(RichText::new(class_name(c, lang)).color(rgb(class_color(c))));
                    ui.label(format!("{:.0} %", share * 100.0));
                    ui.label(format!("{:.0} % ({} V – {} D)", st.winrate() * 100.0, st.wins, st.losses));
                    ui.end_row();
                }
            });
            let ui = &mut cols[1];
            ui.heading("Cartes adverses les plus vues");
            egui::ScrollArea::vertical().id_salt("metacards").show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let st = RowStyle { show_pct: false, ..self.simple_style() };
                for m in &cards {
                    let Some(c) = self.core.cards.get(&m.card_id) else { continue };
                    want.push(m.card_id.clone());
                    let row = CardRow {
                        card_id: m.card_id.clone(),
                        name: format!("{} — {} partie(s), {:.0} %", c.name(lang), m.stat.total(), m.stat.winrate() * 100.0),
                        cost: c.cost,
                        rarity: c.rarity,
                        total: 1,
                        remaining: 1,
                        ..Default::default()
                    };
                    card_row(ui, &row, &st, true, RowMarks::default(), &self.textures);
                }
            });
        });
        for id in want {
            self.want_image(ardoise::images::Kind::Tile, &id);
        }
    }

    /// Arène : séries (deck par deck), bilan par classe.
    pub(super) fn tab_arena(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let games: Vec<&GameRecord> = self
            .all_games
            .iter()
            .filter(|g| self.excl.reason(g).is_none())
            .collect();
        let runs = ardoise::history::arena_runs(&games);
        if runs.is_empty() {
            ui.label(RichText::new("Aucune partie d'arène enregistrée pour l'instant. Les séries apparaîtront ici (une série = un deck d'arène).").color(CHALK_DIM));
            return;
        }
        let total_w: u32 = runs.iter().map(|r| r.wins).sum();
        let total_l: u32 = runs.iter().map(|r| r.losses).sum();
        let avg = total_w as f32 / runs.len() as f32;
        ui.label(RichText::new(format!(
            "{} série(s) · {} V – {} D · {:.1} victoire(s) par série en moyenne",
            runs.len(),
            total_w,
            total_l,
            avg
        ))
        .strong());
        ui.add_space(6.0);
        let arena_games: Vec<&GameRecord> = games
            .iter()
            .copied()
            .filter(|g| g.game_type.starts_with("GT_ARENA") || g.game_type == "GT_UNDERGROUND_ARENA")
            .collect();
        ui.columns(2, |cols| {
            cols[0].heading("Séries");
            egui::ScrollArea::vertical().id_salt("runs").show(&mut cols[0], |ui| {
                egui::Grid::new("runs").striped(true).num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
                    for h in ["Début", "Classe", "Bilan", ""] {
                        ui.label(RichText::new(h).strong().color(ACCENT));
                    }
                    ui.end_row();
                    for r in &runs {
                        ui.label(&r.start[..r.start.len().min(16)]);
                        ui.label(RichText::new(class_name(r.class, lang)).color(rgb(class_color(r.class))));
                        ui.label(RichText::new(format!("{} – {}", r.wins, r.losses)).strong());
                        if !r.code.is_empty() && ui.small_button("Copier le code").clicked() {
                            ui.ctx().copy_text(r.code.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            cols[1].heading("Ma classe");
            let by_class = ardoise::history::stat_by(&arena_games, |g| g.player_class.to_string());
            class_bars(&mut cols[1], &by_class, lang);
            cols[1].add_space(8.0);
            cols[1].heading("Contre chaque classe");
            let vs = ardoise::history::stat_by(&arena_games, |g| g.opponent_class.to_string());
            class_bars(&mut cols[1], &vs, lang);
        });
    }

    /// Champs de bataille : place moyenne, top 4, par héros, dernières parties.
    pub(super) fn tab_bg(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let games: Vec<&GameRecord> = self.all_games.iter().collect();
        let (all, by_hero) = ardoise::history::bg_stats(&games);
        if all.games == 0 {
            ui.label(RichText::new("Aucune partie de Champs de bataille enregistrée (la place finale est enregistrée à partir de la v0.11).").color(CHALK_DIM));
            return;
        }
        ui.label(RichText::new(format!(
            "{} partie(s) · place moyenne {:.2} · top 4 : {:.0} % · victoires : {}",
            all.games,
            all.avg(),
            all.top4 as f32 * 100.0 / all.games as f32,
            all.firsts
        ))
        .strong());
        ui.add_space(6.0);
        let session = &self.core.proc.session;
        let sess: Vec<&GameRecord> = games
            .iter()
            .copied()
            .filter(|g| !session.is_empty() && g.key.starts_with(session.as_str()) && g.placement > 0)
            .collect();
        ui.columns(2, |cols| {
            cols[0].heading("Par héros");
            egui::Grid::new("bgheroes").striped(true).num_columns(4).spacing([14.0, 4.0]).show(&mut cols[0], |ui| {
                for h in ["Héros", "Parties", "Place moy.", "Top 4"] {
                    ui.label(RichText::new(h).strong().color(ACCENT));
                }
                ui.end_row();
                for s in by_hero.iter().take(40) {
                    ui.label(self.core.cards.get(&s.label).map(|c| c.name(lang)).unwrap_or(&s.label));
                    ui.label(s.games.to_string());
                    ui.label(format!("{:.2}", s.avg()));
                    ui.label(format!("{:.0} %", s.top4 as f32 * 100.0 / s.games.max(1) as f32));
                    ui.end_row();
                }
            });
            cols[1].heading("Session en cours");
            if sess.is_empty() {
                cols[1].label(RichText::new("Pas encore de partie depuis le lancement du jeu.").color(CHALK_DIM));
            } else {
                let (s, _) = ardoise::history::bg_stats(&sess);
                cols[1].label(format!("{} partie(s) · place moyenne {:.2}", s.games, s.avg()));
                for g in &sess {
                    let c = if g.placement <= 4 { win() } else { loss() };
                    cols[1].label(RichText::new(format!(
                        "{} — {}e — {}",
                        &g.played_at[g.played_at.len().saturating_sub(5)..],
                        g.placement,
                        self.core.cards.get(&g.hero).map(|c| c.name(lang)).unwrap_or(&g.hero)
                    ))
                    .color(c));
                }
            }
        });
    }

    /// Fenêtre de la visionneuse de replay (dans la fenêtre principale).
    pub(super) fn replay_window(&mut self, ctx: &egui::Context) {
        let Some(mut rp) = self.replay.take() else { return };
        let lang = self.lang();
        let mut open = true;
        let st = self.simple_style();
        let tex = &self.textures;
        let mut want: Vec<String> = Vec::new();
        let title = format!(
            "Replay — {} contre {} ({}) · {}",
            rp.game.deck_name,
            if rp.game.opponent_name.is_empty() { "?" } else { &rp.game.opponent_name },
            class_name(rp.game.opponent_class, lang),
            rp.game.result
        );
        egui::Window::new(title)
            .id(egui::Id::new("replay"))
            .open(&mut open)
            .default_size([620.0, 560.0])
            .resizable(true)
            .show(ctx, |ui| {
                if rp.plays.is_empty() {
                    ui.label(RichText::new("Pas de détail tour par tour pour cette partie (enregistré à partir de la v0.4).").color(CHALK_DIM));
                    return;
                }
                let max = rp.plays.iter().map(|p| p.turn).max().unwrap_or(1).max(1);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut rp.show_draws, "Pioches");
                    ui.checkbox(&mut rp.show_burned, "Cartes brûlées");
                });
                ui.horizontal(|ui| {
                    if ui.button("⏮").clicked() {
                        rp.turn = 0;
                    }
                    if ui.button("◀").clicked() && rp.turn > 0 {
                        rp.turn -= 1;
                    }
                    ui.add(egui::Slider::new(&mut rp.turn, 0..=max).text("tour (0 = mulligan)"));
                    if ui.button("▶").clicked() && rp.turn < max {
                        rp.turn += 1;
                    }
                    if ui.button("⏭").clicked() {
                        rp.turn = max;
                    }
                    ui.label(RichText::new(if rp.game.went_first { "tu commences" } else { "tu as la pièce" }).color(CHALK_DIM));
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let shown = |p: &&ardoise::db::Play| {
                        (rp.show_draws || p.kind != "piochée") && (rp.show_burned || p.kind != "brûlée")
                    };
                    for t in (0..=rp.turn).rev() {
                        let cur = t == rp.turn;
                        let mine: Vec<&ardoise::db::Play> = rp.plays.iter().filter(|p| p.turn == t && p.mine).filter(shown).collect();
                        let theirs: Vec<&ardoise::db::Play> = rp.plays.iter().filter(|p| p.turn == t && !p.mine).filter(shown).collect();
                        if mine.is_empty() && theirs.is_empty() {
                            continue;
                        }
                        let title = if t == 0 { "Mulligan".to_string() } else { format!("Tour {t}") };
                        ui.label(RichText::new(title).strong().color(if cur { ACCENT } else { CHALK_DIM }));
                        ui.columns(2, |cols| {
                            for (col, list, who) in [(0usize, &mine, "Moi"), (1, &theirs, "Adversaire")] {
                                let ui = &mut cols[col];
                                if list.is_empty() {
                                    ui.label(RichText::new(format!("{who} : rien")).small().color(CHALK_DIM));
                                }
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for p in list.iter() {
                                    let c = self.core.cards.get(&p.card_id);
                                    want.push(p.card_id.clone());
                                    let mut name = c.map(|c| c.name(lang).to_string()).unwrap_or_else(|| p.card_id.clone());
                                    if p.kind != "jouée" {
                                        name = format!("{name} ({})", p.kind);
                                    }
                                    let row = CardRow {
                                        card_id: p.card_id.clone(),
                                        name,
                                        cost: c.map(|c| c.cost).unwrap_or(0),
                                        rarity: c.map(|c| c.rarity).unwrap_or(0),
                                        total: 1,
                                        // pioches et cartes renvoyées : assombries
                                        remaining: if p.kind == "piochée" || p.kind == "mulligan renvoyée" { 0 } else { 1 },
                                        added: p.created,
                                        discarded: p.kind == "brûlée",
                                        ..Default::default()
                                    };
                                    let st2 = RowStyle { show_pct: false, ..st.clone() };
                                    card_row(ui, &row, &st2, false, RowMarks::default(), tex);
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
            });
        for id in want {
            self.want_image(ardoise::images::Kind::Tile, &id);
        }
        if open {
            self.replay = Some(rp);
        }
    }

    pub(super) fn tab_ranked(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Mon rang");
            ui.label(RichText::new("Le jeu n'écrit pas ton rang dans ses journaux : indique-le une fois par saison, Ardoise le met ensuite à jour après chaque partie classée (+1 étoile par victoire, −1 par défaite, paliers aux rangs 10 et 5 de chaque ligue).").color(CHALK_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Format :");
                for f in FORMATS {
                    if ui.selectable_label(self.rank_format == f, format_label(f)).clicked() {
                        self.rank_format = f.to_string();
                        self.sync_rank_edit();
                    }
                }
            });
            let current = self.core.settings.rank(&self.rank_format).cloned();
            match &current {
                Some(r) => {
                    let stale = r.season != ardoise::core::current_season();
                    ui.label(RichText::new(format!(
                        "Rang actuel : {}{}",
                        r.rank.label(),
                        if r.star_bonus > 1 { format!("  ·  bonus ×{} étoiles par victoire", r.star_bonus) } else { String::new() }
                    )).size(16.0).color(ACCENT));
                    ui.label(RichText::new(format!(
                        "Palier garanti : {} · saison {}{}",
                        floor_label(r.rank.floor),
                        r.season,
                        if r.streak >= 2 { format!(" · série de {} victoires", r.streak) } else { String::new() }
                    )).color(CHALK_DIM));
                    if stale {
                        ui.label(RichText::new("Nouvelle saison : le rang a été réinitialisé par le jeu, indique ton nouveau rang et ton bonus d'étoiles (×N).").color(loss()));
                    }
                }
                None => {
                    ui.label(RichText::new("Aucun rang enregistré pour ce format.").color(CHALK_DIM));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (mut league, mut rank, mut stars) = self.rank_edit;
                egui::ComboBox::from_id_salt("league")
                    .selected_text(if league >= 5 { "Légende" } else { LEAGUES[league] })
                    .show_ui(ui, |ui| {
                        for (i, l) in LEAGUES.iter().enumerate() {
                            ui.selectable_value(&mut league, i, *l);
                        }
                        ui.selectable_value(&mut league, 5, "Légende");
                    });
                if league < 5 {
                    ui.label("rang");
                    ui.add(egui::DragValue::new(&mut rank).range(1..=10));
                    ui.label("étoiles");
                    ui.add(egui::DragValue::new(&mut stars).range(0..=2));
                }
                if league < 5 {
                    ui.label("bonus d'étoiles ×");
                    ui.add(egui::DragValue::new(&mut self.rank_bonus_edit).range(1..=11))
                        .on_hover_text("Le « ×N » affiché sur ton rang en début de saison : N étoiles par victoire. Ardoise le baisse de 1 à chaque palier atteint (rang 10 et rang 5 de chaque ligue). Mets 1 s'il n'y en a pas.");
                }
                self.rank_edit = (league, rank, stars);
                if ui.button("Enregistrer ce rang").clicked() {
                    let r = if league >= 5 { Rank::legend() } else { Rank::new(league, rank, stars) };
                    let f = self.rank_format.clone();
                    let b = self.rank_bonus_edit;
                    self.core.set_rank_bonus(&f, r, b);
                }
            });
            let mut changed = false;
            changed |= ui
                .checkbox(&mut self.core.settings.rank_track_streaks, "Compter les séries de victoires dans le suivi du rang (étoile bonus dès la 3e victoire d'affilée, jusqu'à Diamant 5)")
                .changed();
            ui.horizontal(|ui| {
                ui.label("Utiliser le winrate classé du deck à partir de");
                changed |= ui.add(egui::DragValue::new(&mut self.core.settings.legend_min_games).range(1..=200)).changed();
                ui.label("parties (sinon toutes ses parties)");
            });
            if changed {
                self.core.settings_dirty = true;
            }

            ui.add_space(14.0);
            ui.heading("Temps de jeu estimé jusqu'à la Légende");
            ui.label(RichText::new("Calcul simple : winrate du deck (légèrement ramené vers 50 % quand il y a peu de parties) × durée moyenne de ses parties, en tenant compte des paliers où l'on ne redescend plus. Le bonus d'étoiles de début de saison (×N par victoire, −1 à chaque palier) et, si l'option est cochée, les séries de victoires sont comptés.").color(CHALK_DIM));
            ui.add_space(6.0);
            let decks: Vec<Deck> = self
                .core
                .settings
                .decks
                .iter()
                .filter(|d| Core::deck_format(Some(d)) == self.rank_format)
                .cloned()
                .collect();
            egui::Grid::new("legend").striped(true).num_columns(6).spacing([16.0, 5.0]).show(ui, |ui| {
                for h in ["Deck", "Winrate utilisé", "Durée moyenne", "Prochain palier", "Légende", "Parties"] {
                    ui.label(RichText::new(h).strong().color(ACCENT));
                }
                ui.end_row();
                for d in &decks {
                    let info = self.core.legend_info(Some(d), Some(&self.rank_format));
                    if info.summary.total() == 0 {
                        continue;
                    }
                    let active = self.core.settings.active_deck.as_deref() == Some(d.name.as_str());
                    ui.label(if active { RichText::new(&d.name).color(ACCENT) } else { RichText::new(&d.name) });
                    ui.label(format!("{:.0} % ({} p., {})", info.winrate * 100.0, info.summary.total(), info.winrate_source));
                    ui.label(format!("{}:{:02}", info.avg_secs as u64 / 60, info.avg_secs as u64 % 60));
                    match (&info.rank, &info.next_floor) {
                        (Some(_), Some(e)) => ui.label(format!("{} : {}", floor_label(e.target), format_duration(e.seconds))),
                        _ => ui.label("–"),
                    };
                    match &info.legend {
                        Some(e) => ui.label(RichText::new(format_duration(e.seconds)).color(ACCENT)),
                        None => ui.label("–"),
                    };
                    match &info.legend {
                        Some(e) => ui.label(format!("≈ {:.0}", e.games)),
                        None => ui.label("–"),
                    };
                    ui.end_row();
                }
            });
            if decks.is_empty() {
                ui.label(RichText::new(format!("Aucun deck {} enregistré.", format_label(&self.rank_format))).color(CHALK_DIM));
            }
        });
    }

    pub(super) fn tab_settings(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Hearthstone");
            ui.horizontal(|ui| {
                ui.label("Dossier d'installation :");
                ui.add(egui::TextEdit::singleline(&mut self.hs_dir_edit).desired_width(360.0));
                if ui.button("Appliquer").clicked() {
                    let p = PathBuf::from(self.hs_dir_edit.trim());
                    self.core.settings.hs_dir = (!self.hs_dir_edit.trim().is_empty()).then_some(p);
                    self.core.settings_dirty = true;
                    let ctx = ui.ctx().clone();
                    self.restart_watcher(&ctx);
                }
                if ui.button("Détecter").clicked() {
                    if let Some(p) = ardoise::hsconfig::find_install_dir() {
                        self.hs_dir_edit = p.display().to_string();
                        self.core.settings.hs_dir = Some(p);
                        self.core.settings_dirty = true;
                        let ctx = ui.ctx().clone();
                        self.restart_watcher(&ctx);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Vérifier log.config").clicked() {
                    self.log_config_msg = Some(match ardoise::hsconfig::ensure_log_config() {
                        Ok(true) => "log.config mis à jour : relance Hearthstone.".into(),
                        Ok(false) => "log.config est correct.".into(),
                        Err(e) => format!("Erreur : {e}"),
                    });
                }
                if let Some(m) = &self.log_config_msg {
                    ui.label(RichText::new(m).color(CHALK_DIM));
                }
            });
            ui.add_space(8.0);

            let mut changed = false;
            let preview = &mut self.preview_overlays;
            let s = &mut self.core.settings;
            let mut reset = false;

            group(ui, "Affichage général", |ui| {
                changed |= ui.checkbox(&mut s.hide_all, "Masquer tous les overlays").changed();
                changed |= ui.checkbox(&mut s.hide_in_menu, "Overlays seulement pendant les parties (rien dans les menus)").changed();
                changed |= ui.checkbox(&mut s.hide_in_spectator, "Masquer en mode spectateur").changed();
                changed |= ui.checkbox(&mut s.show_gameplay_in_background, "Garder l'overlay de partie quand le jeu n'est pas la fenêtre active").changed();
                changed |= ui.checkbox(&mut s.show_menu_in_background, "Garder l'overlay de menu quand le jeu n'est pas la fenêtre active").changed();
                changed |= ui.checkbox(&mut s.board_layer, "Éléments posés sur le jeu (dégâts possibles, âge des cartes, ordre du plateau, mulligan)").changed();
                changed |= ui.checkbox(&mut s.hide_decks, "Masquer les panneaux (mon deck / adversaire), garder les éléments posés sur le jeu").changed();
                changed |= ui.checkbox(&mut s.hide_timers, "Masquer le chrono (fenêtre à part)").changed();
                changed |= ui.add(egui::Slider::new(&mut s.timer_scale, 0.4..=4.0).text("Taille du chrono (ou molette dessus, overlay déverrouillé)")).changed();
                changed |= ui.checkbox(&mut s.card_tooltips, "Aperçu de la carte au survol d'une ligne des listes").changed();
                changed |= ui.checkbox(&mut s.flavor_on_hover, "Texte d'ambiance dans l'aperçu de carte").changed();
                changed |= ui.checkbox(&mut s.board_order, "Numéroter l'ordre d'arrivée des serviteurs et armes sur le plateau").changed();
                changed |= ui.checkbox(&mut s.godfrey_windows, "Fenêtre « Surpioche » à part (cartes surpiochées qui reviendront en main avec Godfrey), seulement s'il y en a").changed();
                changed |= ui.checkbox(&mut s.card_images, "Images des cartes (téléchargées une fois depuis HearthstoneJSON)").changed();
                changed |= ui.add(egui::Slider::new(&mut s.overlay_opacity, 0.3..=1.0).text("Opacité")).changed();
                ui.horizontal(|ui| {
                    let label = if s.overlay_locked { "Déverrouiller pour déplacer les éléments à la souris" } else { "Verrouiller (les clics traversent vers le jeu)" };
                    if ui.button(label).clicked() {
                        s.overlay_locked = !s.overlay_locked;
                        changed = true;
                    }
                    if ui.button("Replacer tous les éléments à leur position par défaut").clicked() {
                        reset = true;
                    }
                });
                ui.checkbox(preview, "Aperçu hors partie (pour placer et régler les overlays)");
                ui.label(RichText::new("Déverrouillé : glisser un élément pour le déplacer, clic droit dessus pour le remettre à sa place. Étirer un panneau par son bord = taille fixe ; Alt + étirer le bas = hauteur maximale (le panneau suit son contenu jusqu'à cette limite).").small().color(CHALK_DIM));
            });

            group(ui, "Guide de mulligan (calculé sur tes parties)", |ui| {
                changed |= ui.checkbox(&mut s.mulligan_guide, "Activer le guide de mulligan").changed();
                changed |= ui.checkbox(&mut s.mulligan_availability, "Indiquer sur les decks si le guide a assez de données").changed();
                changed |= ui.checkbox(&mut s.mulligan_other_modes, "Aussi en Libre, Twist, Arène et autres modes").changed();
                changed |= ui.checkbox(&mut s.mulligan_auto_show, "Afficher le guide sur le jeu au début de la partie").changed();
            });

            group(ui, "Mon deck", |ui| {
                changed |= ui.add(egui::Slider::new(&mut s.player_scale, 0.6..=1.8).text("Taille")).changed();
                changed |= ui.checkbox(&mut s.player_counters, "Compteurs dans le panneau (fatigue, surpioche, sorts lancés — s'ils servent au deck)").changed();
                changed |= ui.checkbox(&mut s.player_related, "Cartes liées dans l'aperçu").changed();
                changed |= ui.checkbox(&mut s.player_synergies, "Surligner les cartes en synergie avec la carte survolée").changed();
                changed |= ui.checkbox(&mut s.player_attack, "Dégâts possibles sur le héros adverse (icône agressive si létal)").changed();
                changed |= ui.checkbox(&mut s.player_center, "Centrer la liste verticalement").changed();
                changed |= ui.checkbox(&mut s.highlight_in_hand, "Surligner les cartes que j'ai en main").changed();
                changed |= ui.checkbox(&mut s.highlight_last_drawn, "Surligner la dernière carte piochée").changed();
                changed |= ui.checkbox(&mut s.hide_empty_rows, "Retirer les cartes dont il ne reste aucun exemplaire").changed();
                changed |= ui.checkbox(&mut s.show_draw_chance, "Probabilité de pioche sur chaque ligne").changed();
                ui.add_space(4.0);
                ui.label(RichText::new("Blocs de la liste (ordre et affichage)").strong());
                changed |= order_list(ui, "psec", &mut s.player_sections, PlayerSection::label);
            });

            group(ui, "Adversaire", |ui| {
                changed |= ui.add(egui::Slider::new(&mut s.opponent_scale, 0.6..=1.8).text("Taille")).changed();
                changed |= ui.checkbox(&mut s.opponent_card_age, "Tour d'arrivée de chaque carte au-dessus de sa main").changed();
                changed |= ui.checkbox(&mut s.opponent_card_marks, "Marques des cartes en main (mulligan, créée, renvoyée, Pièce…)").changed();
                changed |= ui.checkbox(&mut s.opponent_secrets, "Fenêtre « Secrets » à part (cartes possibles, avec images), seulement s'il y a un Secret").changed();
                changed |= ui.checkbox(&mut s.opponent_counters, "Compteurs dans le panneau (fatigue, surpioche, sorts lancés)").changed();
                changed |= ui.checkbox(&mut s.opponent_related, "Cartes liées dans l'aperçu").changed();
                changed |= ui.checkbox(&mut s.opponent_attack, "Dégâts qu'il peut m'infliger au prochain tour (alerte si létal)").changed();
                changed |= ui.checkbox(&mut s.opponent_center, "Centrer la liste verticalement").changed();
                changed |= ui.checkbox(&mut s.opponent_include_created, "Inclure les cartes créées jouées").changed();
                changed |= ui.checkbox(&mut s.opponent_highlight_discarded, "Signaler les cartes brûlées ou défaussées depuis son deck").changed();
                changed |= ui.checkbox(&mut s.opponent_deck_any_mode, "Pouvoir renseigner le deck adverse dans toutes les parties (pas seulement entre amis)").changed();
                ui.add_space(4.0);
                ui.label(RichText::new("Blocs de la liste (ordre et affichage)").strong());
                changed |= order_list(ui, "osec", &mut s.opponent_sections, OpponentSection::label);
            });

            group(ui, "Fenêtres et notifications", |ui| {
                changed |= ui.checkbox(&mut s.separate_windows, "Listes dans des fenêtres Windows normales (2e écran, stream) au lieu de l'overlay").changed();
                changed |= ui.checkbox(&mut s.outfinder, "OutFinder : pool des cartes aléatoires dans l'aperçu de carte").changed();
                changed |= ui.checkbox(&mut s.colorblind, "Couleurs pour daltoniens (bleu / orange au lieu de vert / rouge)").changed();
                changed |= ui.checkbox(&mut s.notify_turn_flash, "Faire clignoter Hearthstone au début de mon tour (si le jeu n'est pas au premier plan)").changed();
                changed |= ui.checkbox(&mut s.notify_turn_sound, "Petit son au début de mon tour").changed();
                changed |= ui.checkbox(&mut s.notify_result, "Bulle de résultat en fin de partie").changed();
                changed |= ui.checkbox(&mut s.tray_icon, "Icône dans la zone de notification (au prochain lancement)").changed();
                ui.add_enabled_ui(s.tray_icon, |ui| {
                    changed |= ui.checkbox(&mut s.minimize_to_tray, "Réduire dans la zone de notification").changed();
                    changed |= ui.checkbox(&mut s.close_to_tray, "Fermer dans la zone de notification (Quitter depuis le menu de l'icône)").changed();
                    changed |= ui.checkbox(&mut s.start_in_tray, "Démarrer rangé dans la zone de notification").changed();
                });
                ui.label(RichText::new("Les listes de l'overlay se redimensionnent en tirant leurs bords gauche, droit ou bas ; clic droit pour revenir à la position et à la taille d'origine.").small().color(CHALK_DIM));
            });

            ui.add_space(6.0);
            ui.heading("Langue des cartes");
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut s.lang, Lang::Fr, "Français").changed();
                changed |= ui.radio_value(&mut s.lang, Lang::En, "English").changed();
            });
            if reset {
                s.player_pos = None;
                s.opponent_pos = None;
                s.offsets.clear();
                changed = true;
            }
            if changed {
                self.core.settings_dirty = true;
            }
            if reset {
                self.last_pos.clear();
            }
            ui.add_space(10.0);
            ui.heading("Données");
            if let Some(d) = ardoise::settings::data_dir() {
                ui.label(format!("Dossier : {}", d.display()));
                ui.label(RichText::new("settings.json (réglages, decks, rang), ardoise.sqlite (historique), cache\\ (images des cartes). Dépose un cards.json.gz plus récent ici pour mettre à jour la base de cartes.").small().color(CHALK_DIM));
            }
            ui.label(RichText::new(format!(
                "Images : {} chargée(s), {} indisponible(s).",
                self.images.loaded, self.images.failed
            )).small().color(CHALK_DIM));
            if let Some(db) = &self.core.db {
                ui.label(format!("{} partie(s) enregistrée(s)", db.count().unwrap_or(0)));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Exporter les réglages").on_hover_text("Copie de settings.json (réglages, decks, rang, positions) dans le dossier Documents.").clicked() {
                    self.core.settings.save();
                    let dir = dirs::document_dir().unwrap_or_default();
                    let dest = dir.join(format!("ardoise-reglages-{}.json", chrono::Local::now().format("%Y-%m-%d_%H%M")));
                    let src = ardoise::settings::data_dir().map(|d| d.join("settings.json"));
                    self.export_msg = Some(match src.map(|s| std::fs::copy(s, &dest)) {
                        Some(Ok(_)) => format!("Réglages exportés : {}", dest.display()),
                        Some(Err(e)) => format!("Export impossible : {e}"),
                        None => "Dossier de données introuvable".into(),
                    });
                }
                // import : le plus récent fichier exporté dans Documents
                let latest = dirs::document_dir().and_then(|d| {
                    let mut v: Vec<PathBuf> = std::fs::read_dir(&d).ok()?.flatten().map(|e| e.path())
                        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("ardoise-reglages-") && n.ends_with(".json")).unwrap_or(false))
                        .collect();
                    v.sort();
                    v.pop()
                });
                if let Some(p) = latest {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    if ui.button(format!("Importer {name}")).on_hover_text("Remplace les réglages actuels (une copie de sécurité est faite).").clicked() {
                        let res = std::fs::read_to_string(&p)
                            .map_err(|e| e.to_string())
                            .and_then(|t| serde_json::from_str::<ardoise::settings::Settings>(&t).map_err(|e| e.to_string()));
                        self.export_msg = Some(match res {
                            Ok(mut st) => {
                                if let Some(d) = ardoise::settings::data_dir() {
                                    let _ = std::fs::copy(d.join("settings.json"), d.join("settings.avant-import.json"));
                                }
                                st.normalize();
                                self.core.settings = st;
                                self.core.settings.save();
                                format!("Réglages importés depuis {name}")
                            }
                            Err(e) => format!("Fichier illisible : {e}"),
                        });
                    }
                }
            });
            if let Some(m) = &self.export_msg {
                ui.label(RichText::new(m).small().color(CHALK_DIM));
            }
            if ui
                .checkbox(&mut self.core.settings.auto_update, "Mettre à jour automatiquement au démarrage")
                .on_hover_text("Si un installateur plus récent est dans le dossier ci-dessous au lancement d'Ardoise, il est installé sans fenêtre et Ardoise redémarre.")
                .changed()
            {
                self.core.settings_dirty = true;
            }
            ui.horizontal(|ui| {
                ui.label("Mises à jour : dossier des installateurs");
                let mut t = self.core.settings.update_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                let hint = ardoise::update::default_dir().map(|p| p.display().to_string()).unwrap_or_default();
                if ui.add(egui::TextEdit::singleline(&mut t).hint_text(hint).desired_width(320.0)).changed() {
                    self.core.settings.update_dir = (!t.trim().is_empty()).then(|| PathBuf::from(t.trim()));
                    self.core.settings_dirty = true;
                    self.update_checked = None;
                    self.update_dismissed = false;
                }
            });
            ui.horizontal(|ui| {
                let busy = self.import_rx.is_some();
                if ui
                    .add_enabled(!busy, egui::Button::new("Importer les parties des anciens journaux du jeu"))
                    .on_hover_text("Rejoue tous les dossiers Logs\\Hearthstone_* encore présents : historique, statistiques et guide de mulligan. Les parties déjà enregistrées sont ignorées.")
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_import(&ctx);
                }
                if busy {
                    ui.spinner();
                    ui.label(RichText::new("import en cours…").color(CHALK_DIM));
                }
            });
        });
    }

    pub(super) fn tab_journal(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for m in &self.core.messages {
                    ui.label(RichText::new(m).monospace().size(12.0));
                }
            });
    }
}

/// Bloc de réglages encadré.
fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(egui::Color32::from_rgb(33, 38, 45))
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).color(ACCENT).strong());
            ui.add_space(2.0);
            add(ui);
        });
    ui.add_space(8.0);
}

/// Liste réordonnable de blocs (flèches + case à cocher).
fn order_list<T: Copy>(
    ui: &mut egui::Ui,
    id: &str,
    items: &mut [(T, bool)],
    label: impl Fn(T) -> &'static str,
) -> bool {
    let mut changed = false;
    let mut swap: Option<(usize, usize)> = None;
    let n = items.len();
    for (i, (sec, on)) in items.iter_mut().enumerate() {
        ui.push_id((id, i), |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new("↑").small())
                    .clicked()
                {
                    swap = Some((i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < n, egui::Button::new("↓").small())
                    .clicked()
                {
                    swap = Some((i, i + 1));
                }
                changed |= ui.checkbox(on, label(*sec)).changed();
            });
        });
    }
    if let Some((a, b)) = swap {
        items.swap(a, b);
        changed = true;
    }
    changed
}

/// Résumé « objectif Légende » dans l'onglet Decks.
fn legend_summary(ui: &mut egui::Ui, info: &ardoise::core::LegendInfo) {
    let fmt = format_label(&info.format);
    match &info.rank {
        None => {
            ui.label(RichText::new(format!("Classé {fmt} : indique ton rang dans l'onglet Classé pour estimer le temps jusqu'à la Légende.")).small().color(CHALK_DIM));
        }
        Some(_) if info.stale => {
            ui.label(
                RichText::new("Nouvelle saison : mets ton rang à jour dans l'onglet Classé.")
                    .small()
                    .color(ACCENT),
            );
        }
        Some(r) => {
            let mut t = format!(
                "{fmt} · {} · winrate {:.0} % ({} p.) · {} par partie",
                r.rank.label(),
                info.winrate * 100.0,
                info.summary.total(),
                format_duration(info.avg_secs)
            );
            if let Some(e) = &info.next_floor {
                t.push_str(&format!(
                    " · {} dans ≈ {}",
                    floor_label(e.target),
                    format_duration(e.seconds)
                ));
            }
            if let Some(e) = &info.legend {
                t.push_str(&format!(" · Légende dans ≈ {}", format_duration(e.seconds)));
            }
            ui.label(RichText::new(t).small().color(CHALK));
        }
    }
}

/// Partie ouverte dans la visionneuse de replay.
pub struct Replay {
    pub game: GameRecord,
    pub plays: Vec<ardoise::db::Play>,
    pub turn: u32,
    pub show_draws: bool,
    pub show_burned: bool,
}

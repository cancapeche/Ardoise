//! Interface : fenêtre principale + overlays transparents.
//!
//! - deux listes déplaçables (mon deck à droite, adversaire à gauche, comme dans les trackers
//!   classiques) ;
//! - une couche « plateau » transparente posée exactement sur la fenêtre du jeu, qui laisse
//!   toujours passer les clics et place chaque compteur à l'endroit habituel (âge des cartes au-dessus
//!   de la main adverse, attaque près des héros, chrono à droite, secrets en haut à gauche…).

mod overlay;
mod tabs;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Stroke, Vec2, ViewportBuilder};

use ardoise::cards::{CardDb, Lang};
use ardoise::core::Core;
use ardoise::db::{CardStat, Db, GameRecord, Stat};
use ardoise::images::{ImageStore, Kind};
use ardoise::logwatch::{self, LogMsg, Watcher};
use ardoise::platform;
use ardoise::settings::Settings;

use widgets::*;

// ------------------------------------------------------------------------------------------ lancement

pub fn run() {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Ardoise")
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([720.0, 460.0])
            // Indispensable : eframe choisit le format OpenGL (avec ou sans canal alpha) d'après la
            // fenêtre principale. Sans transparence ici, les overlays seraient opaques (noirs).
            .with_transparent(true)
            .with_icon(std::sync::Arc::new(icon())),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Ardoise",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    ) {
        eprintln!("Impossible de lancer l'interface : {e}");
    }
}

/// Icône générée : une petite ardoise avec trois traits de craie.
fn icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) * 4;
            let border = x < 4 || y < 4 || x >= n - 4 || y >= n - 4;
            let chalk = (18..46).contains(&x)
                && [18usize, 30, 42].iter().any(|&l| (l..l + 4).contains(&y))
                && !(y >= 42 && x > 36);
            let c: [u8; 4] = if border {
                [150, 104, 60, 255]
            } else if chalk {
                [236, 234, 226, 255]
            } else {
                [34, 40, 46, 255]
            };
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    egui::IconData {
        rgba,
        width: n as u32,
        height: n as u32,
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Live,
    Decks,
    History,
    Stats,
    Meta,
    Arena,
    Battlegrounds,
    OutFinder,
    Ranked,
    Settings,
    Journal,
}

/// Carte survolée (dans une liste d'overlay ou sur le plateau).
#[derive(Clone, Debug)]
pub struct Hover {
    pub card_id: String,
    /// Rectangle de la ligne survolée, en coordonnées écran (points).
    pub screen_rect: egui::Rect,
    /// Liste de gauche (adversaire) : l'aperçu s'affiche à droite de la ligne.
    pub left_side: bool,
    /// Survol d'une carte du jeu (plateau / main) : texte d'ambiance seulement.
    pub in_game: bool,
    /// Ligne de mon deck (pour les synergies).
    pub mine: bool,
    /// Légende affichée en tête de l'aperçu (ex. « Créée par »).
    pub caption: Option<String>,
}

pub struct App {
    core: Core,
    rx: Receiver<LogMsg>,
    _watcher: Option<Watcher>,
    logs_root: Option<PathBuf>,
    tab: Tab,
    // Decks
    import_name: String,
    import_code: String,
    import_msg: Option<(bool, String)>,
    selected_deck: Option<String>,
    // Historique / stats
    history: Vec<GameRecord>,
    /// Toutes les parties (non filtrées) et filtres de l'historique / des statistiques.
    all_games: Vec<GameRecord>,
    hfilter: ardoise::history::Filter,
    excl: ardoise::history::Exclusions,
    show_filters: bool,
    replay: Option<tabs::Replay>,
    /// Incrémenté à chaque rechargement de l'historique (invalide les caches).
    history_gen: u64,
    qcache: overlay::QueryCache,
    /// OutFinder : pool déjà calculé par (carte, classe, classe adverse, standard).
    pool_cache: HashMap<(String, i32, i32, bool), Option<String>>,
    /// OutFinder (onglet) : cartes collectionnables qui ont un pool (calculé une fois).
    of_index: Option<Vec<String>>,
    /// Message après un export CSV / de réglages.
    export_msg: Option<String>,
    /// Installateur plus récent trouvé (version, chemin) et dernière vérification.
    update: Option<(String, PathBuf)>,
    update_checked: Option<Instant>,
    update_dismissed: bool,
    /// Vérification du démarrage faite (mise à jour automatique).
    update_startup_done: bool,
    /// Résultat du bouton « Mettre à jour » (texte, moment).
    update_msg: Option<(String, Instant)>,
    /// OutFinder (onglet) : recherche, carte choisie, filtres
    of_query: String,
    of_card: Option<String>,
    of_cost: Option<i32>,
    of_text: String,
    of_wild: bool,
    // Zone de notification et notifications
    #[cfg(windows)]
    tray: Option<tray::Tray>,
    stashed: Option<(i32, i32)>,
    quitting: bool,
    first_frame: bool,
    was_my_turn: bool,
    notified_game: u32,
    /// Bulle affichée sur le jeu : texte, couleur, apparition.
    toast: Option<(String, Color32, Instant)>,
    stats_deck: Vec<Stat>,
    stats_class: Vec<Stat>,
    stats_mode: Vec<Stat>,
    stats_order: (Stat, Stat),
    card_stats: Vec<CardStat>,
    filter_deck: Option<String>,
    // Réglages
    hs_dir_edit: String,
    log_config_msg: Option<String>,
    preview_overlays: bool,
    last_save: Instant,
    dirty_since: Option<Instant>,
    // Classé
    rank_format: String,
    rank_edit: (usize, u32, u32),
    /// Bonus d'étoiles saisi dans l'onglet Classé.
    rank_bonus_edit: u32,
    // Adversaire : code de deck saisi
    opp_code: String,
    opp_code_msg: Option<String>,
    // Overlays
    images: ImageStore,
    textures: widgets::Textures,
    /// Hauteur de contenu mesurée (par overlay) pour ajuster la fenêtre.
    content_h: [f32; 6],
    /// Réduction automatique de chaque liste (1 = taille normale) quand elle ne tient pas.
    fit: [f32; 6],
    /// Réduction avec laquelle `content_h` a été mesurée (anti-rebond).
    fit_meas: [f32; 6],
    /// Redimensionnement d'une liste à la souris en cours.
    resizing: Option<overlay::ResizeOp>,
    sizes: [Vec2; 6],
    /// Rectangles écran des listes (points), pour placer l'aperçu.
    win_rects: [Option<egui::Rect>; 6],
    hover: Option<Hover>,
    hover_next: Option<Hover>,
    /// Dernière position imposée à chaque liste (pour ne renvoyer la commande qu'au besoin).
    last_pos: HashMap<&'static str, egui::Pos2>,
    /// Position et taille des petites fenêtres posées sur le jeu.
    float_state: HashMap<&'static str, (egui::Pos2, Vec2)>,
    /// Capacités de C'Thun cochées / décochées à la main pendant la partie en cours :
    /// (clé de partie, (panneau, capacité) -> fait).
    cthun_marks: (String, HashMap<(&'static str, String), bool>),
    /// Import des anciens journaux en arrière-plan.
    import_rx: Option<Receiver<String>>,
    /// Déplacement à la souris en cours (fenêtre attrapée + fenêtres collées).
    drag_op: Option<overlay::DragOp>,
    /// Début de déplacement demandé à cette image : (fenêtre, Maj enfoncée).
    drag_req: Option<(&'static str, bool)>,
    /// Rectangles cibles (points écran) des fenêtres affichées à cette image.
    win_geom: HashMap<&'static str, overlay::WinGeom>,
    /// Position affichée de chaque fenêtre (animée vers sa position cible).
    anim_pos: HashMap<&'static str, egui::Pos2>,
    /// Zone du jeu à l'image précédente (si elle change, pas d'animation).
    anim_geo: Option<egui::Rect>,
    /// Durée de l'image (s) et animation en cours.
    frame_dt: f32,
    animating: bool,
    /// Fenêtres dont le cadre est affiché (déplacées ou aimantées).
    framed: HashSet<&'static str>,
    /// Dernier état « laisse passer les clics » envoyé à chaque fenêtre.
    passthrough: HashMap<&'static str, bool>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        style(&cc.egui_ctx);
        let settings = Settings::load();
        let db = match Db::open_default() {
            Ok(db) => Some(db),
            Err(e) => {
                eprintln!("historique indisponible : {e}");
                None
            }
        };
        let cards = CardDb::load();
        let mut core = Core::new(settings, db, cards);
        let log_config_msg = if cfg!(any(windows, target_os = "macos")) {
            match ardoise::hsconfig::ensure_log_config() {
                Ok(true) => Some(
                    "log.config mis à jour : relance Hearthstone pour activer les journaux."
                        .to_string(),
                ),
                Ok(false) => Some("log.config est correct.".to_string()),
                Err(e) => Some(format!("Impossible d'écrire log.config : {e}")),
            }
        } else {
            None
        };
        if core.settings.hs_dir.is_none() {
            core.settings.hs_dir = ardoise::hsconfig::find_install_dir();
        }
        let hs_dir_edit = core
            .settings
            .hs_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();
        let images = ImageStore::new(move || ctx.request_repaint());
        let mut app = Self {
            core,
            rx,
            _watcher: None,
            logs_root: None,
            tab: Tab::Live,
            import_name: String::new(),
            import_code: String::new(),
            import_msg: None,
            selected_deck: None,
            history: Vec::new(),
            all_games: Vec::new(),
            hfilter: Default::default(),
            excl: Default::default(),
            show_filters: false,
            replay: None,
            history_gen: 0,
            qcache: Default::default(),
            pool_cache: HashMap::new(),
            of_index: None,
            export_msg: None,
            update: None,
            update_checked: None,
            update_dismissed: false,
            update_startup_done: false,
            update_msg: None,
            of_query: String::new(),
            of_card: None,
            of_cost: None,
            of_text: String::new(),
            of_wild: false,
            #[cfg(windows)]
            tray: None,
            stashed: None,
            quitting: false,
            first_frame: true,
            was_my_turn: false,
            notified_game: 0,
            toast: None,
            stats_deck: Vec::new(),
            stats_class: Vec::new(),
            stats_mode: Vec::new(),
            stats_order: Default::default(),
            card_stats: Vec::new(),
            filter_deck: None,
            hs_dir_edit,
            log_config_msg,
            preview_overlays: false,
            last_save: Instant::now(),
            dirty_since: None,
            rank_format: "FT_STANDARD".into(),
            rank_edit: (0, 10, 0),
            rank_bonus_edit: 1,
            opp_code: String::new(),
            opp_code_msg: None,
            images,
            textures: HashMap::new(),
            content_h: [120.0, 120.0, 60.0, 60.0, 80.0, 60.0],
            fit: [1.0; 6],
            fit_meas: [1.0; 6],
            resizing: None,
            sizes: [Vec2::ZERO; 6],
            win_rects: [None; 6],
            hover: None,
            hover_next: None,
            last_pos: HashMap::new(),
            float_state: HashMap::new(),
            cthun_marks: (String::new(), HashMap::new()),
            import_rx: None,
            drag_op: None,
            drag_req: None,
            win_geom: HashMap::new(),
            anim_pos: HashMap::new(),
            anim_geo: None,
            frame_dt: 1.0 / 60.0,
            animating: false,
            framed: HashSet::new(),
            passthrough: HashMap::new(),
        };
        app.sync_rank_edit();
        if !app.core.settings.swapped_repaired {
            if let Some(db) = &app.core.db {
                if let Ok(n) = db.repair_swapped() {
                    app.core.settings.swapped_repaired = true;
                    app.core.settings_dirty = true;
                    if n > 0 {
                        app.core.messages.push(format!("{n} partie(s) enregistrée(s) à l'envers ont été corrigées."));
                        app.reload_history();
                    }
                }
            }
        }
        #[cfg(windows)]
        if app.core.settings.tray_icon {
            let ic = icon();
            app.tray = tray::Tray::new(ic.rgba.clone(), ic.width, ic.height);
        }
        // Aides au développement : ARDOISE_APERCU=1 (overlays d'exemple), ARDOISE_ONGLET=…
        if std::env::var("ARDOISE_APERCU").is_ok() {
            app.preview_overlays = true;
        }
        if let Ok(t) = std::env::var("ARDOISE_ONGLET") {
            app.tab = match t.as_str() {
                "decks" => Tab::Decks,
                "historique" => Tab::History,
                "stats" => Tab::Stats,
                "outfinder" => Tab::OutFinder,
                "arene" => Tab::Arena,
                "meta" => Tab::Meta,
                "bg" => Tab::Battlegrounds,
                "classe" => Tab::Ranked,
                "reglages" => Tab::Settings,
                "journal" => Tab::Journal,
                _ => Tab::Live,
            };
            if let Some(d) = app.core.settings.active_deck.clone() {
                app.selected_deck = Some(d.clone());
                if t == "stats" {
                    app.filter_deck = Some(d);
                    app.reload_history();
                }
            }
        }
        app.start_watcher(&cc.egui_ctx, tx);
        // Première fois : récupère les parties des anciens journaux du jeu (statistiques,
        // guide de mulligan, decks adverses).
        if !app.core.settings.old_logs_imported {
            app.start_import(&cc.egui_ctx);
        }
        app
    }

    /// Lance l'import des anciens dossiers de journaux en arrière-plan.
    fn start_import(&mut self, ctx: &egui::Context) {
        if self.import_rx.is_some() {
            return;
        }
        let Some(root) = self.logs_root.clone().filter(|p| p.is_dir()) else {
            return;
        };
        let skip = logwatch::active_log_dir(&root)
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()));
        let settings = self.core.settings.clone();
        let (tx, rx) = channel();
        self.import_rx = Some(rx);
        self.core
            .messages
            .push("Import des anciens journaux en cours…".to_string());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match Db::open_default() {
                Ok(db) => {
                    let mut core = Core::new(settings, Some(db), CardDb::load());
                    let (dirs, n) = core.import_logs(&root, skip.as_deref());
                    format!("Import terminé : {dirs} dossier(s) de journaux lus, {n} nouvelle(s) partie(s) enregistrée(s).")
                }
                Err(e) => format!("Import impossible : {e}"),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    fn poll_import(&mut self) {
        let Some(rx) = &self.import_rx else { return };
        if let Ok(msg) = rx.try_recv() {
            let now = chrono::Local::now().format("%H:%M:%S");
            self.core.messages.push(format!("{now} {msg}"));
            self.import_rx = None;
            self.core.settings.old_logs_imported = true;
            self.core.settings_dirty = true;
            self.reload_history();
        }
    }

    fn start_watcher(&mut self, ctx: &egui::Context, tx: std::sync::mpsc::Sender<LogMsg>) {
        self._watcher = None;
        let root = self.core.settings.hs_dir.as_ref().map(|d| d.join("Logs"));
        self.logs_root = root.clone();
        if let Some(root) = root {
            let ctx = ctx.clone();
            self._watcher = Some(logwatch::spawn(root, tx, move || ctx.request_repaint()));
        }
    }

    fn restart_watcher(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        self.rx = rx;
        self.start_watcher(ctx, tx);
    }

    fn reload_history(&mut self) {
        if let Some(db) = &self.core.db {
            self.all_games = db.recent(1_000_000, None).unwrap_or_default();
            let cards = db.starting_cards().unwrap_or_default();
            self.excl = ardoise::history::Exclusions {
                zero_turns: self.core.settings.ignore_zero_turns,
                wrong_deck: self.core.settings.ignore_wrong_deck,
                mismatched: ardoise::history::wrong_deck_games(&self.all_games, &cards, &self.core.cards),
            };
        }
        self.apply_filters();
        self.history_gen += 1;
        self.core.history_dirty = false;
    }

    /// Recalcule la liste filtrée et les statistiques (sans relire la base).
    fn apply_filters(&mut self) {
        use ardoise::history::stat_by;
        self.hfilter.deck = self.filter_deck.clone();
        if let Some(db) = &self.core.db {
            self.card_stats = match (&self.filter_deck, &self.hfilter.version) {
                (Some(d), Some(v)) => db.card_stats_version(d, v).unwrap_or_default(),
                (Some(d), None) => db.card_stats(d, None).unwrap_or_default(),
                _ => Vec::new(),
            };
        }
        let today = chrono::Local::now().date_naive();
        self.history = self
            .all_games
            .iter()
            .filter(|g| self.hfilter.matches(g, today))
            .cloned()
            .collect();
        let counted_owned: Vec<GameRecord> = self.counted().into_iter().cloned().collect();
        let counted: Vec<&GameRecord> = counted_owned.iter().collect();
        // « Par deck » ignore le filtre de deck (pour pouvoir comparer)
        let all_decks: Vec<GameRecord> = {
            let f = ardoise::history::Filter { deck: None, version: None, ..self.hfilter.clone() };
            self.all_games
                .iter()
                .filter(|g| f.matches(g, today) && self.excl.reason(g).is_none())
                .cloned()
                .collect()
        };
        let all_refs: Vec<&GameRecord> = all_decks.iter().collect();
        self.stats_deck = stat_by(&all_refs, |g| g.deck_name.clone());
        self.stats_class = stat_by(&counted, |g| g.opponent_class.to_string());
        self.stats_mode = stat_by(&counted, |g| g.mode.clone());
        let order = stat_by(&counted, |g| if g.went_first { "En commençant".into() } else { "Avec la pièce".into() });
        let get = |l: &str| order.iter().find(|s| s.label == l).cloned().unwrap_or(Stat { label: l.into(), ..Default::default() });
        self.stats_order = (get("En commençant"), get("Avec la pièce"));
    }

    /// Parties filtrées qui comptent dans les statistiques.
    fn counted(&self) -> Vec<&GameRecord> {
        self.history.iter().filter(|g| self.excl.reason(g).is_none()).collect()
    }

    /// Zone de notification : réduire / fermer vers la zone, clics sur l'icône et son menu.
    fn system_events(&mut self, ctx: &egui::Context) {
        let s = &self.core.settings;
        let tray_on = s.tray_icon && cfg!(windows);
        if self.first_frame {
            self.first_frame = false;
            if tray_on && s.start_in_tray {
                self.stashed = platform::stash_main_window().or(self.stashed);
            }
        }
        if tray_on {
            let (minimized, close) = ctx.input(|i| (i.viewport().minimized, i.viewport().close_requested()));
            if close && s.close_to_tray && !self.quitting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.stashed.is_none() {
                    self.stashed = platform::stash_main_window();
                }
            } else if minimized == Some(true) && s.minimize_to_tray && self.stashed.is_none() {
                self.stashed = platform::stash_main_window();
            }
        }
        #[cfg(windows)]
        if let Some(t) = &self.tray {
            for a in t.poll() {
                match a {
                    tray::Action::Show => {
                        if let Some(p) = self.stashed.take() {
                            platform::unstash_main_window(p);
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    tray::Action::ToggleOverlays => {
                        self.core.settings.hide_all = !self.core.settings.hide_all;
                        self.mark_dirty();
                    }
                    tray::Action::Quit => {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Début de mon tour (clignotement / son) et bulle de résultat en fin de partie.
    fn notifications(&mut self) {
        let s = &self.core.settings;
        let Some(g) = self.core.proc.game.as_ref() else { return };
        let mine = !g.ended && g.is_friendly_turn() && !g.spectator;
        if mine && !self.was_my_turn {
            if s.notify_turn_flash && platform::hs_or_self_foreground() != Some(true) {
                platform::flash_hs();
            }
            if s.notify_turn_sound {
                platform::beep();
            }
        }
        self.was_my_turn = mine;
        let counter = self.core.proc.game_counter;
        if g.ended && self.notified_game != counter {
            self.notified_game = counter;
            if s.notify_result && g.friendly_id().is_some() && !g.spectator {
                let o = g.outcome();
                let opp = g
                    .opponent_id()
                    .and_then(|p| g.hero_card(p))
                    .and_then(|h| self.core.cards.get(h))
                    .map(|c| ardoise::cards::class_name(c.class, s.lang))
                    .unwrap_or("?");
                let color = match o {
                    ardoise::game::Outcome::Win => win(),
                    ardoise::game::Outcome::Loss => loss(),
                    _ => CHALK,
                };
                let deck = self.core.game_deck.as_ref().map(|d| d.name.clone()).unwrap_or_default();
                let mut text = format!("{} contre {opp}", o.label());
                if !deck.is_empty() {
                    if let Some(sum) = self.core.db.as_ref().and_then(|db| db.deck_summary(&deck, None).ok()) {
                        text.push_str(&format!("\n{deck} : {} V – {} D", sum.wins, sum.losses));
                    }
                }
                self.toast = Some((text, color, Instant::now()));
            }
        }
    }

    fn mark_dirty(&mut self) {
        self.core.settings_dirty = true;
    }

    /// Bouton « Mettre à jour » : relit tout de suite le dossier des installateurs.
    fn check_update_now(&mut self, ctx: &egui::Context) {
        self.update_checked = Some(Instant::now());
        let dir = self.core.settings.update_dir.clone().or_else(ardoise::update::default_dir);
        self.update = dir
            .as_ref()
            .and_then(|d| ardoise::update::newer_installer(d, env!("CARGO_PKG_VERSION")));
        match self.update.clone() {
            Some((v, path)) => self.install_update(ctx, &v, &path),
            None => {
                let m = match dir {
                    Some(d) if d.is_dir() => format!("Ardoise est à jour (v{}).", env!("CARGO_PKG_VERSION")),
                    Some(d) => format!("Dossier des mises à jour introuvable : {}", d.display()),
                    None => "Dossier des mises à jour non configuré (Réglages).".to_string(),
                };
                self.update_msg = Some((m, Instant::now()));
            }
        }
    }

    /// Installe une mise à jour sans fenêtre puis ferme Ardoise (l'installateur le relance).
    fn install_update(&mut self, ctx: &egui::Context, version: &str, path: &std::path::Path) {
        self.core.settings.update_attempt = Some(version.to_string());
        self.core.settings.save();
        match ardoise::update::launch_silent(path) {
            Ok(()) => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                let m = format!("Impossible de lancer l'installateur : {e}");
                self.update_msg = Some((m.clone(), Instant::now()));
                self.core.messages.push(m);
            }
        }
    }

    fn lang(&self) -> Lang {
        self.core.settings.lang
    }

    /// Reprend le rang enregistré pour le format affiché dans l'onglet Classé.
    fn sync_rank_edit(&mut self) {
        if let Some(r) = self.core.settings.rank(&self.rank_format) {
            self.rank_bonus_edit = r.star_bonus.max(1);
            self.rank_edit = if r.rank.is_legend() {
                (5, 1, 0)
            } else {
                r.rank.parts()
            };
        }
    }

    /// Demande les images nécessaires et intègre celles qui sont prêtes.
    fn pump_images(&mut self, ctx: &egui::Context) {
        for mut d in self.images.poll() {
            if d.key.0 == Kind::Tile {
                trim_white_left(&mut d.rgba, &mut d.width, d.height);
            }
            // Le noir pur sert de couleur « transparente » aux overlays (Windows) :
            // on l'éclaircit à peine dans les images pour ne pas y faire de trous.
            // Les fenêtres posées sur le jeu n'ont pas de vraie transparence partielle :
            // le bord adouci des cartes complètes y ferait un liseré sombre, on le tranche net.
            let render = matches!(d.key.0, Kind::Render(_));
            for px in d.rgba.chunks_exact_mut(4) {
                if render && px[3] < 255 {
                    if px[3] < 128 {
                        px.copy_from_slice(&[0, 0, 0, 0]);
                        continue;
                    }
                    px[3] = 255;
                }
                if px[3] > 0 && px[0] < 8 && px[1] < 8 && px[2] < 8 {
                    px[0] = 8;
                    px[1] = 8;
                    px[2] = 8;
                }
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([d.width, d.height], &d.rgba);
            let name = format!("{:?}-{}", d.key.0, d.key.1);
            let t = ctx.load_texture(name, img, egui::TextureOptions::LINEAR);
            self.textures.insert(d.key, t);
        }
    }

    fn want_image(&mut self, kind: Kind, id: &str) {
        if self.core.settings.card_images
            && !self.textures.contains_key(&(kind.clone(), id.to_string()))
        {
            self.images.request(kind, id);
        }
    }
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = SLATE;
    v.window_fill = SLATE;
    v.extreme_bg_color = Color32::from_rgb(20, 23, 28);
    v.faint_bg_color = SLATE_LIGHT;
    v.selection.bg_fill = Color32::from_rgb(120, 86, 36);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, CHALK);
    v.widgets.inactive.bg_fill = SLATE_LIGHT;
    v.widgets.inactive.weak_bg_fill = SLATE_LIGHT;
    // Thème sombre forcé, quel que soit le thème de Windows.
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.button_padding = egui::vec2(10.0, 4.0);
    ctx.set_style(s);
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Nouvelles lignes de journal
        let deadline = Instant::now() + Duration::from_millis(30);
        while let Ok(msg) = self.rx.try_recv() {
            self.core.handle(msg);
            if Instant::now() > deadline {
                ctx.request_repaint();
                break;
            }
        }
        if self.core.history_dirty {
            self.reload_history();
        }
        self.pump_images(ctx);
        self.poll_import();
        self.system_events(ctx);
        self.notifications();
        widgets::set_colorblind(self.core.settings.colorblind);
        // Mise à jour : un coup d'œil au dossier des installateurs toutes les 10 minutes
        if self.update_checked.map(|t| t.elapsed() > Duration::from_secs(600)).unwrap_or(true) {
            self.update_checked = Some(Instant::now());
            let dir = self.core.settings.update_dir.clone().or_else(ardoise::update::default_dir);
            self.update = dir.and_then(|d| ardoise::update::newer_installer(&d, env!("CARGO_PKG_VERSION")));
        }
        // Mise à jour automatique au démarrage (une seule tentative par version).
        if !self.update_startup_done {
            self.update_startup_done = true;
            if let Some((v, path)) = self.update.clone() {
                let tried = self.core.settings.update_attempt.as_deref() == Some(v.as_str());
                if self.core.settings.auto_update && !tried {
                    self.install_update(ctx, &v, &path);
                } else if tried {
                    self.core.messages.push(format!(
                        "La mise à jour automatique vers {v} n'a pas abouti : utilise le bouton « Mettre à jour »."
                    ));
                }
            }
        }
        // 2. Sauvegarde des réglages (différée)
        if self.core.settings_dirty {
            self.core.settings_dirty = false;
            self.dirty_since.get_or_insert(Instant::now());
        }
        if let Some(t) = self.dirty_since {
            if t.elapsed() > Duration::from_millis(800)
                && self.last_save.elapsed() > Duration::from_millis(800)
            {
                self.core.settings.save();
                self.last_save = Instant::now();
                self.dirty_since = None;
            }
        }

        // 3. Fenêtre principale
        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Ardoise").size(20.0).color(ACCENT).strong());
                ui.add_space(12.0);
                for (t, label) in [
                    (Tab::Live, "En jeu"),
                    (Tab::Decks, "Decks"),
                    (Tab::History, "Historique"),
                    (Tab::Stats, "Statistiques"),
                    (Tab::Meta, "Méta"),
                    (Tab::Arena, "Arène"),
                    (Tab::Battlegrounds, "Champs de bat."),
                    (Tab::OutFinder, "OutFinder"),
                    (Tab::Ranked, "Classé"),
                    (Tab::Settings, "Réglages"),
                    (Tab::Journal, "Journal"),
                ] {
                    ui.selectable_value(&mut self.tab, t, label);
                }
                ui.add_space(12.0);
                {
                    let lock = self.core.settings.overlay_locked;
                    let label = if lock {
                        "Overlays verrouillés"
                    } else {
                        "Overlays déplaçables"
                    };
                    if ui
                        .selectable_label(lock, label)
                        .on_hover_text("Verrouillés : les clics traversent l'overlay vers le jeu.")
                        .clicked()
                    {
                        self.core.settings.overlay_locked = !lock;
                        self.mark_dirty();
                    }
                }
                ui.add_space(8.0);
                let (label, color) = match &self.update {
                    Some((v, _)) => (format!("⬆ Mettre à jour ({v})"), ACCENT),
                    None => ("⟳ Mettre à jour".to_string(), CHALK),
                };
                if ui
                    .button(RichText::new(label).color(color))
                    .on_hover_text("Cherche un installateur plus récent dans le dossier des mises à jour et l'installe (Ardoise redémarre).")
                    .clicked()
                {
                    self.check_update_now(ui.ctx());
                }
                if let Some((m, t)) = &self.update_msg {
                    if t.elapsed() < Duration::from_secs(6) {
                        ui.label(RichText::new(m).small().color(CHALK_DIM));
                    }
                }
            });
            ui.add_space(2.0);
        });
        if let Some((v, path)) = self.update.clone().filter(|_| !self.update_dismissed) {
            egui::TopBottomPanel::top("maj").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Ardoise {v} est disponible.")).color(ACCENT).strong());
                    if ui.button("Installer et redémarrer").clicked() {
                        self.install_update(ctx, &v, &path);
                    }
                    if ui.button("Plus tard").clicked() {
                        self.update_dismissed = true;
                    }
                });
            });
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let watching = match &self.logs_root {
                    Some(p) if p.is_dir() => format!("Journaux : {}", p.display()),
                    Some(p) => format!("Dossier introuvable : {}", p.display()),
                    None => "Dossier de Hearthstone non configuré (onglet Réglages)".to_string(),
                };
                ui.label(RichText::new(watching).small().color(CHALK_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} cartes · build {} · v{}",
                            self.core.cards.len(),
                            self.core.cards.build,
                            env!("CARGO_PKG_VERSION")
                        ))
                        .small()
                        .color(CHALK_DIM),
                    );
                });
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Live => self.tab_live(ui),
            Tab::Decks => self.tab_decks(ui),
            Tab::History => self.tab_history(ui),
            Tab::Stats => self.tab_stats(ui),
            Tab::OutFinder => self.tab_outfinder(ui),
            Tab::Arena => self.tab_arena(ui),
            Tab::Meta => self.tab_meta(ui),
            Tab::Battlegrounds => self.tab_bg(ui),
            Tab::Ranked => self.tab_ranked(ui),
            Tab::Settings => self.tab_settings(ui),
            Tab::Journal => self.tab_journal(ui),
        });
        self.replay_window(ctx);

        // 4. Overlays
        self.overlays(ctx);
        self.toast_window(ctx);
        let fast = self
            .core
            .proc
            .game
            .as_ref()
            .map(|g| !g.ended)
            .unwrap_or(false)
            || self.preview_overlays;
        // Rythme de rafraîchissement : vif en partie au premier plan, lent sinon.
        let ms = if !platform::hs_running() && !self.preview_overlays && cfg!(windows) {
            1000
        } else if fast {
            if platform::hs_or_self_foreground() == Some(false) && !self.core.settings.separate_windows {
                300
            } else {
                100
            }
        } else {
            300
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.core.settings.save();
    }
}

/// Certains bandeaux de cartes (surtout les légendaires) ont une bande blanche sur leur
/// bord gauche (≈ 30 à 40 px sur 256). On coupe tout jusqu'à la dernière colonne
/// « presque entièrement blanche » du premier tiers de l'image.
fn trim_white_left(rgba: &mut Vec<u8>, width: &mut usize, height: usize) {
    let (w, h) = (*width, height);
    if w < 8 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    // colonne « vide » : presque toute blanche (ou très claire), ou sombre / transparente
    let stats = |x: usize| {
        let (mut white, mut dark) = (0, 0);
        for y in 0..h {
            let i = (y * w + x) * 4;
            let (r, g, b, al) = (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]);
            if al > 128 && r.min(g).min(b) > 215 {
                white += 1;
            }
            if al < 40 || r.max(g).max(b) < 40 {
                dark += 1;
            }
        }
        (white, dark)
    };
    let blank = |x: usize| {
        let (wh, dk) = stats(x);
        (wh + dk) * 10 >= h * 7
    };
    let white_col = |x: usize| stats(x).0 * 10 >= h * 8;
    // 1. bande continue depuis le bord gauche (jusqu'à 85 % : certains bandeaux n'ont leur
    //    illustration que tout à droite) ; 2. dernière colonne blanche de la moitié gauche,
    //    même si la bande ne touche pas le bord.
    let run = (0..w * 85 / 100).take_while(|&x| blank(x)).count();
    let last_white = (0..w / 2).rev().find(|&x| white_col(x)).map(|x| x + 1).unwrap_or(0);
    let mut cut = run.max(last_white);
    // bord flou de la bande : on avance tant que la colonne reste très claire
    while cut > 0 && cut < w * 85 / 100 && {
        let (wh, _) = stats(cut);
        wh * 10 >= h * 3
    } {
        cut += 1;
    }
    if cut == 0 {
        return;
    }
    let nw = w - cut;
    let mut out = Vec::with_capacity(nw * h * 4);
    for y in 0..h {
        let start = (y * w + cut) * 4;
        out.extend_from_slice(&rgba[start..start + nw * 4]);
    }
    *rgba = out;
    *width = nw;
}

#[cfg(test)]
mod trim_tests {
    #[test]
    fn trims_left_white_band() {
        let (w, h) = (12usize, 4usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let v = if x < 3 { 255 } else { 90 };
                px[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let mut width = w;
        super::trim_white_left(&mut px, &mut width, h);
        assert_eq!(width, 9);
        assert_eq!(px.len(), 9 * h * 4);
        assert_eq!(px[0], 90);
    }
}

/// `ardoise apercu-lignes <dossier de bandeaux>` : fenêtre de test qui dessine quelques lignes
/// de deck (pour vérifier le rendu sans lancer Hearthstone).
pub fn demo_rows(tiles: std::path::PathBuf) {
    use ardoise::tracker::CardRow;
    struct Demo {
        tex: widgets::Textures,
        rows: Vec<(CardRow, widgets::RowMarks)>,
        tiles: std::path::PathBuf,
        loaded: bool,
    }
    impl eframe::App for Demo {
        fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
            if !self.loaded {
                self.loaded = true;
                style(ctx);
                for (r, _) in &self.rows {
                    let p = self.tiles.join(format!("{}.png", r.card_id));
                    if let Ok(b) = std::fs::read(&p) {
                        if let Ok(img) = image::load_from_memory(&b) {
                            let img = img.to_rgba8();
                            let (mut w, h) = (img.width() as usize, img.height() as usize);
                            let mut px = img.into_raw();
                            trim_white_left(&mut px, &mut w, h);
                            let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
                            let t = ctx.load_texture(r.card_id.clone(), ci, egui::TextureOptions::LINEAR);
                            self.tex.insert((Kind::Tile, r.card_id.clone()), t);
                        }
                    }
                }
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(egui::Color32::from_rgb(90, 70, 50)).inner_margin(8.0))
                .show(ctx, |ui| {
                    ui.set_width(236.0);
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 2.0);
                    let st = widgets::RowStyle { scale: 1.0, opacity: 1.0, show_pct: true, images: true };
                    for (r, m) in &self.rows {
                        widgets::card_row(ui, r, &st, false, *m, &self.tex);
                    }
                });
        }
    }
    let mk = |id: &str, name: &str, cost: i32, rarity: i32, total: u32, rem: u32| CardRow {
        card_id: id.into(),
        name: name.into(),
        cost,
        rarity,
        total,
        remaining: rem,
        draw_chance: rem as f32 / 25.0,
        ..Default::default()
    };
    let rows = vec![
        (mk("JAIL_511", "Rituel de C'Thun", 1, 3, 2, 2), widgets::RowMarks::default()),
        (mk("EDR_000", "Abîme obscur", 2, 1, 2, 2), widgets::RowMarks { in_hand: true, ..Default::default() }),
        (mk("JAIL_513", "Kazakus, le parrain", 3, 5, 1, 1), widgets::RowMarks::default()),
        (mk("JAIL_509", "Godfrey, le traître", 4, 5, 1, 1), widgets::RowMarks { last_drawn: true, ..Default::default() }),
        (mk("TIME_005t1", "Rafaam, le chef de guerre", 5, 5, 1, 0), widgets::RowMarks::default()),
        (mk("TIME_005", "Rafaam, le voleur de temps", 10, 5, 1, 1), widgets::RowMarks { synergy: true, ..Default::default() }),
    ];
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_inner_size([252.0, 230.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Aperçu lignes",
        options,
        Box::new(move |_| Ok(Box::new(Demo { tex: Default::default(), rows, tiles, loaded: false }))),
    );
}

/// Icône d'Ardoise dans la zone de notification (Windows).
#[cfg(windows)]
mod tray {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub enum Action {
        Show,
        ToggleOverlays,
        Quit,
    }

    pub struct Tray {
        _icon: TrayIcon,
        show: MenuItem,
        overlays: MenuItem,
        quit: MenuItem,
    }

    impl Tray {
        pub fn new(rgba: Vec<u8>, w: u32, h: u32) -> Option<Self> {
            let show = MenuItem::new("Afficher Ardoise", true, None);
            let overlays = MenuItem::new("Masquer / afficher les overlays", true, None);
            let quit = MenuItem::new("Quitter", true, None);
            let menu = Menu::new();
            menu.append_items(&[&show, &overlays, &PredefinedMenuItem::separator(), &quit]).ok()?;
            let icon = Icon::from_rgba(rgba, w, h).ok()?;
            let ti = TrayIconBuilder::new()
                .with_tooltip("Ardoise")
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;
            Some(Self { _icon: ti, show, overlays, quit })
        }

        pub fn poll(&self) -> Vec<Action> {
            let mut out = Vec::new();
            while let Ok(e) = TrayIconEvent::receiver().try_recv() {
                match e {
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                    | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => out.push(Action::Show),
                    _ => {}
                }
            }
            while let Ok(e) = MenuEvent::receiver().try_recv() {
                if e.id == *self.show.id() {
                    out.push(Action::Show);
                } else if e.id == *self.overlays.id() {
                    out.push(Action::ToggleOverlays);
                } else if e.id == *self.quit.id() {
                    out.push(Action::Quit);
                }
            }
            out
        }
    }
}

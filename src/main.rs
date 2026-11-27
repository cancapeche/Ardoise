#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ui;

use ardoise::cards::{CardDb, Lang};
use ardoise::core::Core;
use ardoise::logwatch::{LogKind, LogMsg};
use ardoise::settings::Settings;
use ardoise::tracker::{self, Deck};

fn usage() {
    println!(
        "Ardoise — deck tracker Hearthstone local\n\n\
         ardoise                      lance l'interface (overlay + fenêtre principale)\n\
         ardoise setup                active les journaux nécessaires dans log.config\n\
         ardoise replay <Power.log> [code de deck]\n\
         \u{20}                            rejoue un journal et affiche l'état final de chaque partie\n\
         ardoise deck <code>          décode un code de deck\n\
         ardoise import [dossier Logs] enregistre les parties des anciens journaux"
    );
}

/// En cas de plantage : l'erreur, l'endroit et la pile d'appels sont ajoutés à
/// `plantages.log` dans le dossier de données (les 200 derniers Ko sont gardés).
fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = ardoise::settings::data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("plantages.log");
            let bt = std::backtrace::Backtrace::force_capture();
            let entry = format!(
                "===== {} — Ardoise {} =====\n{info}\n{bt}\n\n",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                env!("CARGO_PKG_VERSION"),
            );
            let mut old = std::fs::read_to_string(&path).unwrap_or_default();
            if old.len() > 200_000 {
                let cut = old.len() - 150_000;
                let cut = (cut..old.len()).find(|i| old.is_char_boundary(*i)).unwrap_or(0);
                old = old[cut..].to_string();
                if let Some(i) = old.find("=====") {
                    old = old[i..].to_string();
                }
            }
            let _ = std::fs::write(&path, old + &entry);
        }
        default(info);
    }));
}

fn main() {
    install_crash_log();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => ui::run(),
        Some("setup") => match ardoise::hsconfig::ensure_log_config() {
            Ok(true) => println!("log.config mis à jour — relance Hearthstone."),
            Ok(false) => println!("log.config déjà correct."),
            Err(e) => eprintln!("Erreur : {e}"),
        },
        Some("replay") if args.len() >= 2 => replay(&args[1], args.get(2).map(String::as_str)),
        Some("import") => import(args.get(1).map(String::as_str)),
        Some("apercu-lignes") if args.len() >= 2 => ui::demo_rows(args[1].clone().into()),
        Some("deck") if args.len() >= 2 => {
            let db = CardDb::load();
            match Deck::from_code("Deck", &args[1], &db) {
                Ok(d) => {
                    for (cid, n) in &d.cards {
                        let c = db.get(cid);
                        println!(
                            "{n} x ({}) {}",
                            c.map(|c| c.cost).unwrap_or(0),
                            c.map(|c| c.name(Lang::Fr)).unwrap_or(cid)
                        );
                    }
                    println!(
                        "{} cartes — {}",
                        d.size(),
                        ardoise::cards::class_name(d.class, Lang::Fr)
                    );
                }
                Err(e) => eprintln!("{e}"),
            }
        }
        _ => usage(),
    }
}

/// Mode texte : rejoue un Power.log complet et affiche ce que l'overlay montrerait.
fn replay(path: &str, deck_code: Option<&str>) {
    let text = match std::fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => {
            eprintln!("{path} : {e}");
            return;
        }
    };
    let cards = CardDb::load();
    let mut settings = Settings {
        auto_deck: false,
        ..Default::default()
    };
    if let Some(code) = deck_code {
        match Deck::from_code("Deck fourni", code, &cards) {
            Ok(d) => {
                settings.active_deck = Some(d.name.clone());
                settings.decks.push(d);
            }
            Err(e) => eprintln!("code de deck ignoré : {e}"),
        }
    }
    let db = ardoise::db::Db::in_memory().ok();
    let mut core = Core::new(settings, db, cards);
    core.handle(LogMsg::Session("replay".into()));

    let mut games = 0;
    let mut was_ended = false;
    let mut last_counter = 0;
    for line in text.lines() {
        core.handle(LogMsg::Lines(LogKind::Power, vec![line.to_string()]));
        let counter = core.proc.game_counter;
        if counter != last_counter {
            last_counter = counter;
            was_ended = false;
        }
        let ended = core.proc.game.as_ref().map(|g| g.ended).unwrap_or(false);
        if ended && !was_ended {
            print_state(&core);
            games += 1;
        }
        was_ended = ended;
    }
    if core.proc.game.as_ref().map(|g| !g.ended).unwrap_or(false) {
        println!("\n(partie en cours à la fin du journal)");
        print_state(&core);
        games += 1;
    }
    println!("\n{games} partie(s) analysée(s).");
    for m in &core.messages {
        println!("  {m}");
    }
}

fn print_state(core: &Core) {
    let Some(g) = core.proc.game.as_ref() else {
        return;
    };
    let lang = core.lang();
    println!(
        "\n══════ {} — tour {} — {}",
        g.mode_label(),
        g.turn().div_ceil(2),
        g.outcome().label()
    );
    if let Some(me) = g.friendly_id() {
        let name = g.player(me).map(|p| p.name.as_str()).unwrap_or("?");
        let hero = g
            .hero_card(me)
            .and_then(|h| core.cards.get(h))
            .map(|c| c.class)
            .unwrap_or(0);
        println!(
            "Joueur local : {name} (joueur {me}, {})",
            ardoise::cards::class_name(hero, lang)
        );
        if let Some(v) = tracker::player_view(g, core.game_deck.as_ref(), &core.cards, lang) {
            println!(
                "  Deck : {} cartes restantes, main : {} — {}",
                v.deck_count,
                v.hand_count,
                if v.has_list {
                    "liste fournie"
                } else {
                    "cartes vues"
                }
            );
            for r in v.rows.iter().take(40) {
                println!(
                    "   [{:>2}] {:<32} {}/{}{}  {:>4.1}%",
                    r.cost,
                    r.name,
                    r.remaining,
                    r.total,
                    if r.added { " (ajoutée)" } else { "" },
                    r.draw_chance * 100.0
                );
            }
        }
    } else {
        println!("Joueur local non déterminé");
    }
    if let Some(me) = g.friendly_id() {
        let c = tracker::counters(g, me);
        println!(
            "  Tours joués : moi {} / adversaire {} — durée {} — attaque plateau {} — PV {}+{} — sorts {} — surpioche {}",
            g.turns_of(me),
            g.opponent_id().map(|o| g.turns_of(o)).unwrap_or(0),
            g.duration().map(|d| format!("{:.0} s", d)).unwrap_or("?".into()),
            c.board_attack,
            c.health,
            c.armor,
            c.spells,
            c.overdraw
        );
        for e in tracker::effects(g, me, &core.cards, lang) {
            println!(
                "   effet actif : {}{}",
                e.name,
                e.source.map(|s| format!(" ({s})")).unwrap_or_default()
            );
        }
        let badges = tracker::board_badges(g);
        if !badges.is_empty() {
            println!(
                "   ordre d'arrivée : {}",
                badges
                    .iter()
                    .map(|b| format!("{}{}", if b.friendly { "moi#" } else { "adv#" }, b.rank))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    if let Some(o) = tracker::opponent_view(g, &core.cards, lang) {
        println!(
            "Adversaire : {} ({}) — main {}, deck {}",
            o.name,
            ardoise::cards::class_name(o.class, lang),
            o.hand.len(),
            o.deck_count
        );
        for sv in &o.secret_views {
            match &sv.known {
                Some(k) => println!("   secret révélé : {k}"),
                None => println!(
                    "   secret possible : {}",
                    sv.candidates
                        .iter()
                        .map(|c| format!("{}{}", if c.3 { "~" } else { "" }, c.1))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        }
        for h in &o.hand {
            println!(
                "   main #{:<2} [{}] {}{}{}{}",
                h.position,
                h.mark,
                h.drawn_turn
                    .map(|t| format!("tour {}", t.div_ceil(2)))
                    .unwrap_or("départ".into()),
                if h.mulliganed {
                    " (reçue au mulligan)"
                } else {
                    ""
                },
                h.card
                    .as_ref()
                    .map(|c| format!(" = {c}"))
                    .unwrap_or_default(),
                h.created_by
                    .as_ref()
                    .map(|c| format!(" créée par {c}"))
                    .unwrap_or_default()
            );
        }
        for r in &o.played {
            println!("   joué : {} x [{}] {}", r.total, r.cost, r.name);
        }
        for (n, c) in &o.created_played {
            println!("   joué (créée) : {c} x {n}");
        }
        for s in &o.secrets {
            println!("   secret : {s}");
        }
    }
}

/// Enregistre dans l'historique toutes les parties des anciens dossiers de journaux.
fn import(dir: Option<&str>) {
    let settings = Settings::load();
    let root = match dir {
        Some(d) => std::path::PathBuf::from(d),
        None => match settings
            .hs_dir
            .clone()
            .or_else(ardoise::hsconfig::find_install_dir)
        {
            Some(d) => d.join("Logs"),
            None => {
                eprintln!("Dossier de Hearthstone introuvable : ardoise import <dossier Logs>");
                return;
            }
        },
    };
    let cards = CardDb::load();
    let db = match ardoise::db::Db::open_default() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("historique indisponible : {e}");
            return;
        }
    };
    let mut core = Core::new(settings, Some(db), cards);
    let (dirs, n) = core.import_logs(&root, None);
    println!("{dirs} dossier(s) de journaux lus, {n} nouvelle(s) partie(s) enregistrée(s).");
}

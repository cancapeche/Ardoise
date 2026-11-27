//! Vues calculées pour l'affichage : deck restant du joueur, informations sur l'adversaire,
//! compteurs, effets actifs, secrets possibles, ordre d'arrivée sur le plateau.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::cards::{Card, CardDb, Lang};
use crate::deckstring::DeckCode;
use crate::game::{Entity, EventKind, Game};
use crate::power::zone;

/// Deck enregistré par l'utilisateur ou détecté dans `Decks.log`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Deck {
    pub name: String,
    pub code: String,
    #[serde(default)]
    pub deck_id: Option<u64>,
    #[serde(default)]
    pub class: i32,
    /// (card_id, quantité) — cartes réellement mélangées dans le deck.
    pub cards: Vec<(String, u32)>,
    /// Cartes « annexes » rattachées à une carte du deck (ex. groupe d'E.T.C., modules de Zilliax) :
    /// (card_id du propriétaire, [(card_id, quantité)]). Elles ne sont pas dans le deck en jeu.
    #[serde(default)]
    pub sideboards: Vec<(String, Vec<(String, u32)>)>,
    /// Format du code (1 Libre, 2 Standard, 3 Classique, 4 Twist).
    #[serde(default)]
    pub format: u32,
}

impl Deck {
    pub fn from_code(
        name: &str,
        code: &str,
        db: &CardDb,
    ) -> Result<Self, crate::deckstring::DeckError> {
        let d = DeckCode::parse(code)?;
        let class = d
            .heroes
            .first()
            .and_then(|h| db.by_dbf(*h))
            .map(|c| c.class)
            .unwrap_or(0);
        let id_of = |dbf: u32| {
            db.by_dbf(dbf)
                .map(|c| c.id.clone())
                .unwrap_or_else(|| format!("dbf:{dbf}"))
        };
        let cards = d.cards.iter().map(|(dbf, n)| (id_of(*dbf), *n)).collect();
        let mut sideboards: Vec<(String, Vec<(String, u32)>)> = Vec::new();
        for (dbf, n, owner) in &d.sideboards {
            let owner = id_of(*owner);
            match sideboards.iter_mut().find(|s| s.0 == owner) {
                Some(s) => s.1.push((id_of(*dbf), *n)),
                None => sideboards.push((owner, vec![(id_of(*dbf), *n)])),
            }
        }
        let code = code
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or(code)
            .to_string();
        Ok(Self {
            name: name.to_string(),
            code,
            deck_id: None,
            class,
            cards,
            sideboards,
            format: d.format,
        })
    }

    pub fn size(&self) -> u32 {
        self.cards.iter().map(|c| c.1).sum()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CardRow {
    pub card_id: String,
    pub name: String,
    pub cost: i32,
    pub rarity: i32,
    /// Exemplaires dans la liste de départ.
    pub total: u32,
    /// Exemplaires encore dans le deck.
    pub remaining: u32,
    /// Carte ajoutée au deck en cours de partie (mélangée, générée…).
    pub added: bool,
    /// Probabilité de la piocher au prochain tirage.
    pub draw_chance: f32,
    /// Exemplaires actuellement dans la main du joueur.
    pub in_hand: u32,
    /// Dernière carte piochée.
    pub last_drawn: bool,
    /// Carte créée actuellement en main (ex. La Pièce), affichée à part.
    pub created_in_hand: bool,
    /// Carte brûlée / défaussée depuis le deck (adversaire).
    pub discarded: bool,
    /// Carte qui a créé celle-ci (card_id), pour les cartes générées.
    pub created_by: Option<String>,
}

/// Capacité de C'Thun : (card_id, nom, déjà déclenchée).
pub type CthunAbility = (String, String, bool);

/// Compteurs affichés pour un joueur.
#[derive(Debug, Clone, Default)]
pub struct Counters {
    /// Dégâts possibles avec le plateau.
    pub board_attack: i32,
    pub health: i32,
    pub armor: i32,
    /// Dégâts de la prochaine fatigue.
    pub next_fatigue: i32,
    pub overdraw: u32,
    pub spells: u32,
    pub corpses: i32,
    /// Compteurs à afficher (cartes liées dans le deck / jouées par l'adversaire).
    pub show_spells: bool,
    pub show_fatigue: bool,
    pub show_overdraw: bool,
    pub show_corpses: bool,
    /// Le plateau peut tuer l'adversaire (dégâts ≥ PV + armure, pas de Provocation en face).
    pub lethal: bool,
}

/// PV maximum, cristaux de mana maximum, taille de main maximum.
#[derive(Debug, Clone, Copy, Default)]
pub struct MaxResources {
    pub health: i32,
    pub mana: i32,
    pub hand: i32,
}

#[derive(Debug, Clone)]
pub struct EffectRow {
    pub card_id: String,
    pub name: String,
    /// Carte qui a créé l'effet.
    pub source: Option<String>,
    pub source_id: Option<String>,
}

pub struct PlayerView {
    pub rows: Vec<CardRow>,
    pub deck_count: usize,
    pub hand_count: usize,
    /// Cartes du deck de départ non encore identifiées (sans liste de deck).
    pub unknown_in_deck: usize,
    pub has_list: bool,
    /// Cartes connues en haut / en bas du deck (la plus récente d'abord).
    pub top: Vec<CardRow>,
    pub bottom: Vec<CardRow>,
    /// Cartes annexes (E.T.C., …) : (nom du propriétaire, lignes).
    pub sideboards: Vec<(String, Vec<CardRow>)>,
    pub turns: u32,
    pub counters: Counters,
    pub effects: Vec<EffectRow>,
    pub max: MaxResources,
    /// Cartes surpiochées mises de côté (Godfrey) en attente de place en main.
    pub godfrey_void: Vec<CardRow>,
    /// Capacités de C'Thun (vide si le deck n'en utilise pas).
    pub cthun: Vec<CthunAbility>,
}

#[derive(Debug, Clone)]
pub struct HandSlot {
    pub position: i32,
    pub drawn_turn: Option<u32>,
    pub mulliganed: bool,
    pub card: Option<String>,
    pub card_id: Option<String>,
    pub created_by: Option<String>,
    /// Marque : 'c' Pièce, 'R' renvoyée en main, 'M' reçue au mulligan, 'C' créée,
    /// 'K' gardée au mulligan, 'D' piochée par une carte, ' ' rien.
    pub mark: char,
    /// Âge de la carte en main : tour (du joueur) où elle est arrivée.
    pub age: Option<u32>,
    pub drawn_by: Option<String>,
    /// Carte qui a créé celle-ci (card_id).
    pub created_by_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SecretView {
    pub entity: u32,
    /// Nom si révélé.
    pub known: Option<String>,
    /// Carte révélée (pour son image).
    pub known_id: Option<String>,
    /// (card_id, nom, coût, éliminé)
    pub candidates: Vec<(String, String, i32, bool)>,
}

pub struct OpponentView {
    pub played: Vec<CardRow>,
    pub created_played: Vec<(String, u32)>,
    /// Cartes créées jouées, sous forme de lignes (option « inclure les cartes créées »).
    pub created_rows: Vec<CardRow>,
    pub hand: Vec<HandSlot>,
    pub deck_count: usize,
    pub secrets: Vec<String>,
    pub secret_views: Vec<SecretView>,
    pub class: i32,
    pub name: String,
    pub turns: u32,
    pub counters: Counters,
    pub effects: Vec<EffectRow>,
    pub max: MaxResources,
    /// Liste restante si un deck adverse a été renseigné.
    pub deck_rows: Option<Vec<CardRow>>,
    /// Cartes surpiochées mises de côté (Godfrey) en attente de place dans sa main.
    pub godfrey_void: Vec<CardRow>,
    pub cthun: Vec<CthunAbility>,
}

/// Badge d'ordre d'arrivée sur le plateau.
#[derive(Debug, Clone)]
pub struct BoardBadge {
    pub friendly: bool,
    /// Position (index, nombre de serviteurs) de gauche à droite ; `None` pour l'arme.
    pub slot: Option<(usize, usize)>,
    pub rank: u32,
}

fn row(db: &CardDb, lang: Lang, card_id: &str) -> CardRow {
    let c = db.get(card_id);
    CardRow {
        card_id: card_id.to_string(),
        name: c
            .map(|c| c.name(lang).to_string())
            .unwrap_or_else(|| card_id.to_string()),
        cost: c.map(|c| c.cost).unwrap_or(0),
        rarity: c.map(|c| c.rarity).unwrap_or(0),
        ..Default::default()
    }
}

fn sort_rows(rows: &mut [CardRow]) {
    rows.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));
}

fn name_of(db: &CardDb, lang: Lang, cid: &str) -> String {
    db.get(cid)
        .map(|c| c.name(lang).to_string())
        .unwrap_or_else(|| cid.to_string())
}

/// Compteurs communs aux deux joueurs.
pub fn counters(game: &Game, player_id: u32) -> Counters {
    let st = game.stats_of(player_id);
    let pe = game.player_entity(player_id);
    let hero = game.hero_entity(player_id);
    let attack = game.board_attack(player_id);
    let other = if game.friendly_id() == Some(player_id) {
        game.opponent_id()
    } else {
        game.friendly_id()
    };
    let lethal = other
        .and_then(|o| {
            let h = game.hero_entity(o)?;
            let life = h.tag("HEALTH") - h.tag("DAMAGE") + h.tag("ARMOR");
            Some(
                attack > 0
                    && life > 0
                    && attack >= life
                    && h.tag("IMMUNE") == 0
                    && !game.has_taunt(o),
            )
        })
        .unwrap_or(false);
    Counters {
        lethal,
        board_attack: attack,
        health: hero.map(|h| h.tag("HEALTH") - h.tag("DAMAGE")).unwrap_or(0),
        armor: hero.map(|h| h.tag("ARMOR")).unwrap_or(0),
        next_fatigue: pe.map(|e| e.tag("FATIGUE")).unwrap_or(0) + 1,
        overdraw: st.overdraw,
        spells: st.spells_played,
        corpses: pe.map(|e| e.tag("CORPSES")).unwrap_or(0),
        ..Default::default()
    }
}

pub fn max_resources(game: &Game, player_id: u32) -> MaxResources {
    let pe = game.player_entity(player_id);
    let get = |t: &str, d: i32| pe.map(|e| e.tag(t)).filter(|&v| v > 0).unwrap_or(d);
    MaxResources {
        health: game
            .hero_entity(player_id)
            .map(|h| h.tag("HEALTH"))
            .filter(|&h| h > 0)
            .unwrap_or(30),
        mana: get("MAXRESOURCES", 10),
        hand: get("MAXHANDSIZE", 10),
    }
}

pub fn effects(game: &Game, player_id: u32, db: &CardDb, lang: Lang) -> Vec<EffectRow> {
    game.active_effects(player_id)
        .into_iter()
        .map(|e| {
            let src = e
                .creator
                .and_then(|c| game.entities.get(&c))
                .filter(|c| !c.card_id.is_empty());
            EffectRow {
                card_id: e.card_id.clone(),
                name: name_of(db, lang, &e.card_id),
                source: src.map(|s| name_of(db, lang, &s.card_id)),
                source_id: src.map(|s| s.card_id.clone()),
            }
        })
        .collect()
}

/// Carte qui a créé une entité (card_id), si connue.
fn creator_id(game: &Game, e: &Entity) -> Option<String> {
    e.creator
        .or(e.put_in_deck_by)
        .and_then(|c| game.entities.get(&c))
        .filter(|c| !c.card_id.is_empty())
        .map(|c| c.card_id.clone())
}

/// Enchantement « Atlas de Godfrey » posé en début de partie par Godfrey, le traître.
pub const GODFREY_ATLAS: &str = "JAIL_509e";

/// Cartes surpiochées sauvées par Godfrey, le traître, en attente de revenir en main.
///
/// Ce que le jeu écrit (journaux réels, PowerTaskList) : la carte surpiochée est brûlée
/// normalement (DECK -> GRAVEYARD, `META_DATA BURNED_CARD`), puis dans un bloc TRIGGER de
/// l'Atlas, deux copies sont créées en SETASIDE (CREATOR = l'Atlas) :
/// - la copie « en réserve », `COPIED_FROM_ENTITY_ID` = la carte brûlée (cachée chez l'adversaire) ;
/// - une copie d'affichage, révélée, dont `COPIED_FROM_ENTITY_ID` = la copie en réserve.
/// Dès qu'il y a de la place, un autre bloc de l'Atlas lui pose un enchantement (−1 cristal) et la
/// copie en réserve passe de SETASIDE à HAND. La copie d'affichage reste en SETASIDE.
pub fn godfrey_void(game: &Game, player_id: u32, db: &CardDb, lang: Lang) -> Vec<CardRow> {
    // Créateur : tag CREATOR (présent aussi quand le jeu renvoie tout l'état d'un coup après une
    // reconnexion), sinon le bloc en cours à la création.
    let from_atlas = |e: &&Entity| {
        let tag = e.tag("CREATOR");
        let creator = if tag > 0 { Some(tag as u32) } else { e.creator };
        creator
            .and_then(|c| game.entities.get(&c))
            .map(|c| c.card_id == GODFREY_ATLAS)
            .unwrap_or(false)
    };
    let created: Vec<&Entity> = game
        .entities
        .values()
        .filter(from_atlas)
        .filter(|e| e.controller() == player_id)
        .collect();
    let ids: HashSet<u32> = created.iter().map(|e| e.id).collect();
    // Copies d'affichage : elles désignent la copie en réserve (et donnent son identité).
    let mut shown: HashMap<u32, String> = HashMap::new();
    let mut display: HashSet<u32> = HashSet::new();
    for e in &created {
        let src = e.tag("COPIED_FROM_ENTITY_ID");
        if src > 0 && ids.contains(&(src as u32)) {
            display.insert(e.id);
            if !e.card_id.is_empty() {
                shown.insert(src as u32, e.card_id.clone());
            }
        }
    }
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for e in &created {
        if display.contains(&e.id) || e.zone() != zone::SETASIDE || e.tag("ATTACHED") != 0 {
            continue;
        }
        // Tant que ni la carte d'origine (COPIED_FROM_ENTITY_ID) ni la copie d'affichage ne
        // sont connues, la copie est en cours de création (ou c'est un enchantement) : on attend.
        let cid = match shown.get(&e.id) {
            Some(c) => c.clone(),
            None if e.tag("COPIED_FROM_ENTITY_ID") > 0 && !e.card_id.is_empty() => {
                e.card_id.clone()
            }
            None => continue,
        };
        if db
            .get(&cid)
            .map(|c| c.ctype == crate::cards::CTYPE_ENCHANTMENT)
            .unwrap_or(false)
        {
            continue;
        }
        *counts.entry(cid).or_default() += 1;
    }
    let mut rows: Vec<CardRow> = counts
        .into_iter()
        .map(|(cid, n)| {
            let mut r = if cid.is_empty() {
                CardRow {
                    name: "Carte inconnue".into(),
                    ..Default::default()
                }
            } else {
                row(db, lang, &cid)
            };
            // Elle coûtera 1 de moins en revenant.
            r.cost = (r.cost - 1).max(0);
            r.total = n;
            r.remaining = n;
            r
        })
        .collect();
    sort_rows(&mut rows);
    rows
}

/// Cartes qui comptent pour décider quels panneaux afficher pour un joueur.
/// - Moi : la liste du deck (si connue) et mes cartes connues en main / en jeu / au cimetière.
/// - Adversaire (`deck` = None, `opponent` = vrai) : seulement ce qu'il a joué ou révélé (jeu,
///   cimetière, secrets, retirées du jeu) ; ni sa main, ni son deck, ni la zone « de côté »
///   (choix de Découverte, options de C'Thun, copies d'affichage de Godfrey…).
pub fn relevant_cards(
    game: &Game,
    player_id: u32,
    deck: Option<&Deck>,
    opponent: bool,
) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    if let Some(d) = deck {
        out.extend(d.cards.iter().map(|(c, _)| c.clone()));
    }
    for e in game.entities_of(player_id) {
        if e.card_id.is_empty() {
            continue;
        }
        let ok = match e.zone() {
            zone::PLAY | zone::GRAVEYARD | zone::SECRET | zone::REMOVEDFROMGAME => true,
            zone::HAND => !opponent,
            _ => false,
        };
        if ok {
            out.insert(e.card_id.clone());
        }
    }
    out
}

/// Une des cartes `cards` a-t-elle un texte (anglais) qui correspond à `pred` ?
fn any_text(cards: &HashSet<String>, db: &CardDb, pred: impl Fn(&str) -> bool) -> bool {
    cards.iter().any(|id| {
        db.get(id)
            .map(|c| pred(&c.text_en.to_lowercase()))
            .unwrap_or(false)
    })
}

/// Choisit les compteurs utiles d'après les cartes du joueur (comme HDT, qui n'affiche un
/// compteur que si une carte liée est dans le deck ou a été jouée par l'adversaire).
pub fn set_counter_relevance(
    c: &mut Counters,
    cards: &HashSet<String>,
    db: &CardDb,
    deck_count: usize,
) {
    c.show_spells = any_text(cards, db, |t| {
        t.contains("spell") && (t.contains("cast this game") || t.contains("you've cast"))
    });
    c.show_fatigue = deck_count <= 3 || any_text(cards, db, |t| t.contains("fatigue"));
    c.show_overdraw = c.overdraw > 0
        || cards.contains("JAIL_509")
        || any_text(cards, db, |t| t.contains("overdraw") || t.contains("hand is full"));
    c.show_corpses = c.corpses > 0 || any_text(cards, db, |t| t.contains("corpse"));
}

/// Capacités de C'Thun d'un joueur : seulement si une carte liée à C'Thun est dans son deck
/// (moi) ou a été jouée (adversaire), ou si une capacité a déjà été déclenchée.
pub fn cthun(
    game: &Game,
    player_id: u32,
    db: &CardDb,
    lang: Lang,
    cards: &HashSet<String>,
) -> Vec<CthunAbility> {
    let used = game.cthun_used.get(&player_id);
    let related = cards.iter().any(|c| {
        crate::game::CTHUN_RELATED.contains(&c.as_str()) || crate::game::cthun_ability(c).is_some()
    });
    if !related && used.map(|u| u.is_empty()).unwrap_or(true) {
        return Vec::new();
    }
    crate::game::CTHUN_ABILITIES
        .iter()
        .map(|id| {
            (
                id.to_string(),
                name_of(db, lang, id),
                used.map(|u| u.contains(*id)).unwrap_or(false),
            )
        })
        .collect()
}

/// Position connue dans le deck : 1 = en haut, -1 = en bas, 0 = inconnue.
/// Déduite du texte de la carte qui l'y a placée (Draguer, « en haut de votre deck »…).
fn deck_side(game: &Game, e: &Entity, db: &CardDb) -> i32 {
    let Some(src) = e.put_in_deck_by.and_then(|s| game.entities.get(&s)) else {
        return 0;
    };
    let Some(c) = db.get(&src.card_id) else {
        return 0;
    };
    let t = c.text_en.to_lowercase();
    if c.has("DREDGE") || t.contains("top of your deck") || t.contains("on top of") {
        1
    } else if t.contains("bottom of your deck") || t.contains("on the bottom") {
        -1
    } else {
        0
    }
}

pub fn player_view(
    game: &Game,
    deck: Option<&Deck>,
    db: &CardDb,
    lang: Lang,
) -> Option<PlayerView> {
    let me = game.friendly_id()?;
    let deck_count = game.deck_count(me);
    let hand = game.hand(me);
    let hand_count = hand.len();
    let last_drawn = game
        .last_drawn
        .get(&me)
        .and_then(|id| game.entities.get(id))
        .filter(|e| e.zone() == zone::HAND)
        .map(|e| e.card_id.clone());

    let mut left: BTreeMap<String, u32> = BTreeMap::new();
    let mut known_starting: BTreeMap<String, u32> = BTreeMap::new();
    let mut unknown_in_deck = 0usize;
    let mut added: BTreeMap<String, u32> = BTreeMap::new();
    let mut creators: HashMap<String, String> = HashMap::new();
    // Positions connues : (ordre, carte). Ordre = plus récent d'abord.
    let mut top: Vec<(i64, String)> = Vec::new();
    let mut bottom: Vec<(i64, String)> = Vec::new();
    let shuffled = game.shuffled_at.get(&me).copied().unwrap_or(0);
    for e in game.entities.values() {
        if e.original_controller != me || e.card_type() == 6 {
            continue;
        }
        if e.zone() == zone::DECK && !e.card_id.is_empty() && e.controller() == me {
            // 1. révélée par Draguer (comme HDT) ; 2. placée par une carte qui dit « en haut /
            // en bas de votre deck », si le deck n'a pas été mélangé depuis.
            if e.deck_index > 0 {
                top.push((1_000_000 + e.deck_index as i64, e.card_id.clone()));
            } else if e.deck_index < 0 {
                bottom.push((1_000_000 - e.deck_index as i64, e.card_id.clone()));
            } else if e.deck_seq > shuffled {
                match deck_side(game, e, db) {
                    1 => top.push((e.deck_seq as i64, e.card_id.clone())),
                    -1 => bottom.push((e.deck_seq as i64, e.card_id.clone())),
                    _ => {}
                }
            }
        }
        if e.in_starting_deck {
            if e.card_id.is_empty() {
                if e.zone() == zone::DECK {
                    unknown_in_deck += 1;
                }
                continue;
            }
            *known_starting.entry(e.card_id.clone()).or_default() += 1;
            if e.zone() != zone::DECK {
                *left.entry(e.card_id.clone()).or_default() += 1;
            }
        } else if e.zone() == zone::DECK && !e.card_id.is_empty() && e.controller() == me {
            *added.entry(e.card_id.clone()).or_default() += 1;
        }
        if !e.in_starting_deck && !e.card_id.is_empty() {
            if let Some(c) = creator_id(game, e) {
                creators.entry(e.card_id.clone()).or_insert(c);
            }
        }
    }
    let mut in_hand: HashMap<String, u32> = HashMap::new();
    let mut created_hand: BTreeMap<String, u32> = BTreeMap::new();
    for e in &hand {
        if e.card_id.is_empty() {
            continue;
        }
        *in_hand.entry(e.card_id.clone()).or_default() += 1;
        if !e.in_starting_deck {
            *created_hand.entry(e.card_id.clone()).or_default() += 1;
        }
    }

    let mut rows = Vec::new();
    let pool = deck_count.max(1) as f32;
    let list: Vec<(String, u32)> = match deck {
        Some(d) => d.cards.clone(),
        None => known_starting
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
    };
    for (cid, n) in &list {
        let mut r = row(db, lang, cid);
        r.total = *n;
        r.remaining = n.saturating_sub(*left.get(cid).unwrap_or(&0));
        r.draw_chance = r.remaining as f32 / pool;
        r.in_hand = in_hand.get(cid).copied().unwrap_or(0);
        r.last_drawn = last_drawn.as_deref() == Some(cid.as_str());
        rows.push(r);
    }
    // Cartes obtenues pendant la partie (mélangées dans le deck, créées en main) : pas dans la
    // liste du deck (demande de Victor, 0.16).
    let added: BTreeMap<String, u32> = BTreeMap::new();
    let created_hand: BTreeMap<String, u32> = created_hand.into_iter().filter(|_| false).collect();
    for (cid, n) in added {
        let mut r = row(db, lang, &cid);
        r.total = n;
        r.remaining = n;
        r.added = true;
        r.draw_chance = n as f32 / pool;
        r.created_by = creators.get(&cid).cloned();
        rows.push(r);
    }
    for (cid, n) in created_hand {
        let mut r = row(db, lang, &cid);
        r.total = n;
        r.remaining = n;
        r.in_hand = n;
        r.created_in_hand = true;
        r.created_by = creators.get(&cid).cloned();
        rows.push(r);
    }
    sort_rows(&mut rows);

    top.sort_by(|a, b| b.0.cmp(&a.0));
    bottom.sort_by(|a, b| b.0.cmp(&a.0));
    let mk = |v: Vec<(i64, String)>| -> Vec<CardRow> {
        v.into_iter()
            .map(|(_, cid)| {
                let mut r = row(db, lang, &cid);
                r.total = 1;
                r.remaining = 1;
                r
            })
            .collect()
    };

    // Cartes annexes : « utilisées » dès qu'une carte de ce nom apparaît en jeu chez le joueur.
    let seen: HashSet<&str> = game
        .entities
        .values()
        .filter(|e| e.controller() == me && e.zone() != zone::DECK && !e.card_id.is_empty())
        .map(|e| e.card_id.as_str())
        .collect();
    let sideboards = deck
        .map(|d| {
            d.sideboards
                .iter()
                .map(|(owner, cards)| {
                    let rows = cards
                        .iter()
                        .map(|(cid, n)| {
                            let mut r = row(db, lang, cid);
                            r.total = *n;
                            r.remaining = if seen.contains(cid.as_str()) { 0 } else { *n };
                            r
                        })
                        .collect();
                    (name_of(db, lang, owner), rows)
                })
                .collect()
        })
        .unwrap_or_default();

    let cards = relevant_cards(game, me, deck, false);
    let mut my_counters = counters(game, me);
    set_counter_relevance(&mut my_counters, &cards, db, deck_count);
    Some(PlayerView {
        rows,
        deck_count,
        hand_count,
        unknown_in_deck,
        has_list: deck.is_some(),
        top: mk(top),
        bottom: mk(bottom),
        sideboards,
        turns: game.turns_of(me),
        counters: my_counters,
        effects: effects(game, me, db, lang),
        max: max_resources(game, me),
        godfrey_void: godfrey_void(game, me, db, lang),
        cthun: cthun(game, me, db, lang, &cards),
    })
}

pub fn opponent_view(game: &Game, db: &CardDb, lang: Lang) -> Option<OpponentView> {
    opponent_view_with(game, db, lang, None)
}

pub fn opponent_view_with(
    game: &Game,
    db: &CardDb,
    lang: Lang,
    opp_deck: Option<&Deck>,
) -> Option<OpponentView> {
    let opp = game.opponent_id()?;
    let mut discarded: HashSet<u32> = HashSet::new();
    for ev in &game.events {
        if ev.player_id == opp
            && matches!(ev.kind, EventKind::DeckDiscard | EventKind::RemovedFromDeck)
        {
            discarded.insert(ev.entity);
        }
    }
    // Cartes de son deck de départ qu'on a vues : retenues pour toute la partie, même si
    // elles retournent ensuite dans le deck (mélangées, renvoyées) ou sont transformées.
    // Identité retenue : la première révélée (événement), sinon la carte actuelle.
    // `played` (hors du deck en ce moment) sert au décompte du deck renseigné.
    let mut played: BTreeMap<String, u32> = BTreeMap::new();
    let mut seen_as: HashMap<u32, String> = HashMap::new();
    let starting = |id: u32| {
        game.entities
            .get(&id)
            .filter(|e| e.original_controller == opp && e.in_starting_deck)
    };
    for ev in &game.events {
        if ev.player_id != opp
            || ev.card_id.is_empty()
            || ev.card_id == "GAME_005"
            || !matches!(
                ev.kind,
                EventKind::Play
                    | EventKind::SecretPlayed
                    | EventKind::HandToPlay
                    | EventKind::Discard
                    | EventKind::DeckToPlay
                    | EventKind::DeckDiscard
                    | EventKind::RemovedFromDeck
            )
        {
            continue;
        }
        if starting(ev.entity).is_some() {
            seen_as
                .entry(ev.entity)
                .or_insert_with(|| ev.card_id.clone());
        }
    }
    for e in game.entities.values() {
        if e.original_controller == opp
            && e.in_starting_deck
            && !e.card_id.is_empty()
            && e.card_id != "GAME_005"
            && e.zone() != zone::DECK
        {
            let hero = db
                .get(&e.card_id)
                .map(|c| c.ctype == crate::cards::CTYPE_HERO)
                .unwrap_or(false);
            if !hero || e.zone() != zone::PLAY {
                *played.entry(e.card_id.clone()).or_default() += 1;
                seen_as.entry(e.id).or_insert_with(|| e.card_id.clone());
            }
        }
    }
    let mut remembered: BTreeMap<String, u32> = BTreeMap::new();
    let mut discarded_ids: HashSet<String> = HashSet::new();
    for (id, cid) in &seen_as {
        *remembered.entry(cid.clone()).or_default() += 1;
        if discarded.contains(id) {
            discarded_ids.insert(cid.clone());
        }
    }
    let mut rows: Vec<CardRow> = remembered
        .iter()
        .map(|(cid, n)| {
            let mut r = row(db, lang, cid);
            r.total = *n;
            r.discarded = discarded_ids.contains(cid);
            r
        })
        .collect();
    sort_rows(&mut rows);

    let mut created_played: BTreeMap<String, u32> = BTreeMap::new();
    let mut opp_creators: HashMap<String, String> = HashMap::new();
    for ev in &game.events {
        if ev.player_id == opp && matches!(ev.kind, EventKind::Play | EventKind::SecretPlayed) {
            if let Some(e) = game.entities.get(&ev.entity) {
                if !e.in_starting_deck && !e.card_id.is_empty() {
                    *created_played.entry(e.card_id.clone()).or_default() += 1;
                    if let Some(c) = creator_id(game, e) {
                        opp_creators.entry(e.card_id.clone()).or_insert(c);
                    }
                }
            }
        }
    }
    let mut created_rows: Vec<CardRow> = created_played
        .iter()
        .map(|(cid, n)| {
            let mut r = row(db, lang, cid);
            r.total = *n;
            r.added = true;
            r.created_by = opp_creators.get(cid).cloned();
            r
        })
        .collect();
    sort_rows(&mut created_rows);

    // Âge exprimé en tours *du joueur adverse*.
    let opp_first = game.went_first(opp).unwrap_or(false);
    let player_turn = move |t: u32| -> u32 {
        if opp_first {
            t.div_ceil(2)
        } else {
            t / 2
        }
    };
    let hand = game
        .hand(opp)
        .into_iter()
        .map(|e| {
            let created_by = e
                .creator
                .filter(|_| e.created)
                .and_then(|c| game.entities.get(&c))
                .filter(|c| !c.card_id.is_empty())
                .map(|c| name_of(db, lang, &c.card_id));
            let drawn_by = e
                .drawn_by
                .and_then(|c| game.entities.get(&c))
                .filter(|c| !c.card_id.is_empty())
                .map(|c| name_of(db, lang, &c.card_id));
            let mark = if e.card_id.starts_with("GAME_005") {
                'c'
            } else if e.returned_to_hand {
                'R'
            } else if e.created && !e.in_starting_deck {
                'C'
            } else if e.mulliganed {
                'M'
            } else if drawn_by.is_some() {
                'D'
            } else if e.kept && e.drawn_turn.is_none() {
                'K'
            } else {
                ' '
            };
            HandSlot {
                position: e.tag("ZONE_POSITION"),
                drawn_turn: e.drawn_turn,
                mulliganed: e.mulliganed,
                card: (!e.card_id.is_empty()).then(|| name_of(db, lang, &e.card_id)),
                card_id: (!e.card_id.is_empty()).then(|| e.card_id.clone()),
                created_by,
                mark,
                age: e.drawn_turn.map(player_turn),
                drawn_by,
                created_by_id: e
                    .creator
                    .filter(|_| e.created)
                    .and_then(|c| game.entities.get(&c))
                    .filter(|c| !c.card_id.is_empty())
                    .map(|c| c.card_id.clone()),
            }
        })
        .collect();

    let secrets = game
        .entities_of(opp)
        .filter(|e| e.zone() == zone::SECRET && e.tag("SECRET") == 1)
        .map(|e| {
            if e.card_id.is_empty() {
                format!(
                    "Secret ({})",
                    crate::cards::class_name(e.tag("CLASS"), lang)
                )
            } else {
                name_of(db, lang, &e.card_id)
            }
        })
        .collect();

    let class = game
        .hero_card(opp)
        .and_then(|h| db.get(h))
        .map(|c| c.class)
        .unwrap_or(0);
    let name = game.player(opp).map(|p| p.name.clone()).unwrap_or_default();

    // Deck adverse renseigné : même calcul que pour le joueur.
    let deck_rows = opp_deck.map(|d| {
        let pool = game.deck_count(opp).max(1) as f32;
        let mut v: Vec<CardRow> = d
            .cards
            .iter()
            .map(|(cid, n)| {
                let mut r = row(db, lang, cid);
                r.total = *n;
                r.remaining = n.saturating_sub(played.get(cid).copied().unwrap_or(0));
                r.draw_chance = r.remaining as f32 / pool;
                r.discarded = discarded_ids.contains(cid);
                r
            })
            .collect();
        sort_rows(&mut v);
        v
    });

    let opp_cards = relevant_cards(game, opp, opp_deck, true);
    let mut opp_counters = counters(game, opp);
    set_counter_relevance(&mut opp_counters, &opp_cards, db, game.deck_count(opp));
    Some(OpponentView {
        played: rows,
        created_played: created_played
            .into_iter()
            .map(|(c, n)| (name_of(db, lang, &c), n))
            .collect(),
        created_rows,
        hand,
        deck_count: game.deck_count(opp),
        secrets,
        secret_views: secret_views(game, db, lang),
        class,
        name,
        turns: game.turns_of(opp),
        counters: opp_counters,
        effects: effects(game, opp, db, lang),
        max: max_resources(game, opp),
        deck_rows,
        godfrey_void: godfrey_void(game, opp, db, lang),
        cthun: cthun(game, opp, db, lang, &opp_cards),
    })
}

// ------------------------------------------------------------------------------------------ secrets

/// Déclencheurs de secrets, déduits du texte anglais de la carte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// L'adversaire (du propriétaire du secret) joue un serviteur.
    PlayMinion,
    CastSpell,
    /// Le héros du propriétaire est attaqué.
    HeroAttacked,
    /// Un de ses serviteurs est attaqué.
    MinionAttacked,
    /// Un serviteur ennemi attaque (n'importe quelle cible).
    MinionAttacks,
    /// Le héros ennemi attaque.
    HeroAttacks,
    /// N'importe quelle attaque.
    AnyAttack,
    /// Un de ses serviteurs meurt.
    FriendlyMinionDies,
    /// Son héros subit des dégâts.
    HeroDamaged,
    /// L'adversaire utilise son pouvoir héroïque.
    HeroPower,
    /// Fin du tour adverse.
    OpponentTurnEnd,
}

pub fn secret_triggers(c: &Card) -> Vec<Trigger> {
    let t = c.text_en.to_lowercase();
    let mut v = Vec::new();
    if t.contains("plays a minion") || t.contains("play a minion") {
        v.push(Trigger::PlayMinion);
    }
    if t.contains("casts a spell") || t.contains("cast a spell") {
        v.push(Trigger::CastSpell);
    }
    if t.contains("hero is attacked") {
        v.push(Trigger::HeroAttacked);
    }
    if t.contains("minion is attacked") || t.contains("minions is attacked") {
        v.push(Trigger::MinionAttacked);
    }
    if t.contains("minion attacks") {
        v.push(Trigger::MinionAttacks);
    }
    if t.contains("hero attacks") {
        v.push(Trigger::HeroAttacks);
    }
    if t.contains("character attacks") || t.contains("an enemy attacks") {
        v.push(Trigger::AnyAttack);
    }
    if t.contains("minion dies") || t.contains("minions die") {
        v.push(Trigger::FriendlyMinionDies);
    }
    if t.contains("takes damage") {
        v.push(Trigger::HeroDamaged);
    }
    if t.contains("hero power") {
        v.push(Trigger::HeroPower);
    }
    if t.contains("end of your opponent's turn") || t.contains("opponent's turn ends") {
        v.push(Trigger::OpponentTurnEnd);
    }
    v
}

/// Candidats pour chaque secret adverse en jeu. Un candidat est éliminé si, depuis la pose du
/// secret, une de tes actions aurait dû le déclencher (approximation : les conditions
/// particulières — plateau plein, cible valide… — ne sont pas vérifiées).
pub fn secret_views(game: &Game, db: &CardDb, lang: Lang) -> Vec<SecretView> {
    let (Some(opp), Some(me)) = (game.opponent_id(), game.friendly_id()) else {
        return Vec::new();
    };
    let hero_class = game
        .hero_card(opp)
        .and_then(|h| db.get(h))
        .map(|c| c.class)
        .unwrap_or(0);
    let standard = game.format_type == "FT_STANDARD";
    // Une même carte existe parfois en plusieurs versions (originale, Cœur, Héritage) :
    // on garde un seul candidat par nom.
    let pool_for = |class: i32| -> Vec<&Card> {
        let mut v: Vec<&Card> = db
            .iter()
            .filter(|c| c.collectible && c.secret && c.class == class && class != 0)
            .filter(|c| !standard || db.is_standard(c))
            .collect();
        v.sort_by(|a, b| a.cost.cmp(&b.cost).then(a.name(lang).cmp(b.name(lang))));
        let mut seen = HashSet::new();
        v.retain(|c| seen.insert(c.name(lang).to_lowercase()));
        v
    };
    let active: Vec<&Entity> = game
        .entities_of(opp)
        .filter(|e| e.zone() == zone::SECRET && e.tag("SECRET") == 1)
        .collect();
    // Un secret déjà en jeu et connu ne peut pas être posé une deuxième fois.
    let in_play_known: HashSet<String> = active
        .iter()
        .filter(|e| !e.card_id.is_empty())
        .map(|e| name_of(db, lang, &e.card_id).to_lowercase())
        .collect();

    let mut out = Vec::new();
    for s in active {
        if !s.card_id.is_empty() {
            out.push(SecretView {
                entity: s.id,
                known: Some(name_of(db, lang, &s.card_id)),
                known_id: Some(s.card_id.clone()),
                candidates: Vec::new(),
            });
            continue;
        }
        let start = game
            .events
            .iter()
            .rposition(|ev| ev.entity == s.id && ev.kind == EventKind::SecretPlayed)
            .map(|i| i + 1)
            .unwrap_or(0);
        let mut current: Option<u32> = None;
        for ev in &game.events[..start] {
            if ev.kind == EventKind::TurnStart {
                current = Some(ev.player_id);
            }
        }
        let mut fired: HashSet<Trigger> = HashSet::new();
        for ev in &game.events[start..] {
            if ev.kind == EventKind::TurnStart {
                if current == Some(me) && ev.player_id == opp {
                    fired.insert(Trigger::OpponentTurnEnd);
                }
                current = Some(ev.player_id);
                continue;
            }
            if current != Some(me) {
                continue;
            }
            let ctype = game
                .entities
                .get(&ev.entity)
                .map(|e| e.card_type())
                .unwrap_or(0);
            match ev.kind {
                EventKind::Play if ev.player_id == me => {
                    if ctype == crate::cards::CTYPE_MINION {
                        fired.insert(Trigger::PlayMinion);
                    } else if ctype == crate::cards::CTYPE_SPELL {
                        fired.insert(Trigger::CastSpell);
                    }
                }
                EventKind::Attack if ev.player_id == me => {
                    fired.insert(Trigger::AnyAttack);
                    if ctype == crate::cards::CTYPE_MINION {
                        fired.insert(Trigger::MinionAttacks);
                    } else if ctype == crate::cards::CTYPE_HERO {
                        fired.insert(Trigger::HeroAttacks);
                    }
                    let tt = game
                        .entities
                        .get(&ev.target)
                        .map(|e| e.card_type())
                        .unwrap_or(0);
                    if tt == crate::cards::CTYPE_HERO {
                        fired.insert(Trigger::HeroAttacked);
                    } else if tt == crate::cards::CTYPE_MINION {
                        fired.insert(Trigger::MinionAttacked);
                    }
                }
                EventKind::Death if ev.player_id == opp => {
                    fired.insert(Trigger::FriendlyMinionDies);
                }
                EventKind::HeroDamaged if ev.player_id == opp => {
                    fired.insert(Trigger::HeroDamaged);
                }
                EventKind::HeroPower if ev.player_id == me => {
                    fired.insert(Trigger::HeroPower);
                }
                _ => {}
            }
        }
        let class = match s.tag("CLASS") {
            0 | 12 => hero_class,
            c => c,
        };
        let pool = pool_for(class);
        let candidates = pool
            .iter()
            .filter(|c| !in_play_known.contains(&c.name(lang).to_lowercase()))
            .map(|c| {
                let eliminated = secret_triggers(c).iter().any(|t| fired.contains(t));
                (c.id.clone(), c.name(lang).to_string(), c.cost, eliminated)
            })
            .collect();
        out.push(SecretView {
            entity: s.id,
            known: None,
            known_id: None,
            candidates,
        });
    }
    out
}

// ------------------------------------------------------------------------------------------ plateau

/// Rang d'arrivée sur le plateau de chaque serviteur (et arme) actuellement en jeu,
/// numérotés à partir de 1 pour le plus ancien, tous camps confondus.
pub fn board_badges(game: &Game) -> Vec<BoardBadge> {
    let (Some(me), Some(opp)) = (game.friendly_id(), game.opponent_id()) else {
        return Vec::new();
    };
    let mut items: Vec<(u32, bool, Option<(usize, usize)>)> = Vec::new();
    for (pid, friendly) in [(me, true), (opp, false)] {
        let b = game.board(pid);
        let n = b.len();
        for (i, m) in b.iter().enumerate() {
            if let Some(o) = m.play_order {
                items.push((o, friendly, Some((i, n))));
            }
        }
        if let Some(w) = game.weapon(pid) {
            if let Some(o) = w.play_order {
                items.push((o, friendly, None));
            }
        }
    }
    items.sort_by_key(|x| x.0);
    items
        .into_iter()
        .enumerate()
        .map(|(i, (_, friendly, slot))| BoardBadge {
            friendly,
            slot,
            rank: i as u32 + 1,
        })
        .collect()
}

/// Probabilité d'avoir au moins un des `copies` exemplaires parmi `draws` cartes tirées
/// dans un paquet de `pool` cartes (loi hypergéométrique).
pub fn draw_probability(copies: u32, pool: u32, draws: u32) -> f32 {
    if copies == 0 || pool == 0 {
        return 0.0;
    }
    if draws >= pool || copies >= pool {
        return 1.0;
    }
    let mut none = 1.0f64;
    for i in 0..draws {
        let num = (pool - copies).saturating_sub(i) as f64;
        let den = (pool - i) as f64;
        none *= num / den;
    }
    (1.0 - none) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opponent_played_cards_are_remembered() {
        use crate::power::{parse_power_body, split_line};
        let lines = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]",
            "FULL_ENTITY - Creating ID=4 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=1",
            "FULL_ENTITY - Creating ID=5 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=2",
            "FULL_ENTITY - Creating ID=6 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=2",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "SHOW_ENTITY - Updating Entity=4 CardID=CS2_029",
            "    tag=ZONE value=HAND",
            "TAG_CHANGE Entity=5 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=6 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION",
            // l'adversaire joue l'entité 5, qui est ensuite renvoyée dans son deck
            "BLOCK_START BlockType=PLAY Entity=5 EffectCardId= EffectIndex=0 Target=0 SubOption=-1",
            "SHOW_ENTITY - Updating Entity=5 CardID=CS2_024",
            "    tag=ZONE value=PLAY",
            "BLOCK_END",
            "TAG_CHANGE Entity=5 tag=ZONE value=DECK",
            // l'entité 6 est jouée puis transformée
            "BLOCK_START BlockType=PLAY Entity=6 EffectCardId= EffectIndex=0 Target=0 SubOption=-1",
            "SHOW_ENTITY - Updating Entity=6 CardID=CS2_022",
            "    tag=ZONE value=PLAY",
            "BLOCK_END",
            "CHANGE_ENTITY - Updating Entity=6 CardID=CS2_tk1",
        ];
        let mut g = Game::new();
        for l in lines {
            let full = format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}");
            g.apply(parse_power_body(split_line(&full).unwrap().body));
        }
        g.flush();
        let db = CardDb::from_cards(String::new(), Vec::new());
        let o = opponent_view(&g, &db, Lang::En).unwrap();
        let ids: Vec<&str> = o.played.iter().map(|r| r.card_id.as_str()).collect();
        assert!(ids.contains(&"CS2_024"), "{ids:?}");
        assert!(ids.contains(&"CS2_022"), "{ids:?}");
        assert!(!ids.contains(&"CS2_tk1"), "{ids:?}");
    }

    #[test]
    fn godfrey_void_follows_the_atlas() {
        use crate::power::{parse_power_body, split_line};
        // Lignes calquées sur un vrai Power.log (PowerTaskList, octobre 2026).
        let lines = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=2]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=3]",
            "FULL_ENTITY - Creating ID=4 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=1",
            "FULL_ENTITY - Creating ID=40 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=1",
            "FULL_ENTITY - Creating ID=11 CardID=",
            "    tag=ZONE value=DECK",
            "    tag=CONTROLLER value=2",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "SHOW_ENTITY - Updating Entity=4 CardID=CS2_029",
            "    tag=ZONE value=HAND",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION",
            // Atlas des deux joueurs
            "FULL_ENTITY - Creating ID=75 CardID=JAIL_509e",
            "    tag=ZONE value=PLAY",
            "    tag=CONTROLLER value=1",
            "FULL_ENTITY - Creating ID=78 CardID=JAIL_509e",
            "    tag=ZONE value=PLAY",
            "    tag=CONTROLLER value=2",
            // moi : surpioche de l'entité 40 (JAIL_511), copie en réserve 263 + copie d'affichage 264
            "BLOCK_START BlockType=TRIGGER Entity=[entityName=Atlas id=75 zone=PLAY zonePos=0 cardId=JAIL_509e player=1] EffectCardId=x EffectIndex=3 Target=0 SubOption=-1 TriggerKeyword=TRIGGER_VISUAL",
            "FULL_ENTITY - Updating [entityName=Fleche id=263 zone=SETASIDE zonePos=0 cardId=JAIL_511 player=1] CardID=JAIL_511",
            "    tag=CONTROLLER value=1",
            "    tag=ZONE value=SETASIDE",
            "    tag=CREATOR value=75",
            "TAG_CHANGE Entity=263 tag=COPIED_FROM_ENTITY_ID value=40",
            "FULL_ENTITY - Updating [entityName=Fleche id=264 zone=SETASIDE zonePos=0 cardId=JAIL_511 player=1] CardID=JAIL_511",
            "    tag=CONTROLLER value=1",
            "    tag=ZONE value=SETASIDE",
            "    tag=CREATOR value=75",
            "TAG_CHANGE Entity=264 tag=COPIED_FROM_ENTITY_ID value=263",
            "TAG_CHANGE Entity=264 tag=REVEALED value=1",
            "BLOCK_END",
            "SHOW_ENTITY - Updating Entity=40 CardID=JAIL_511",
            "    tag=ZONE value=GRAVEYARD",
            // adversaire : copie en réserve 91 cachée, copie d'affichage 92 révélée
            "BLOCK_START BlockType=TRIGGER Entity=[entityName=Atlas id=78 zone=PLAY zonePos=0 cardId=JAIL_509e player=2] EffectCardId=x EffectIndex=3 Target=0 SubOption=-1 TriggerKeyword=TRIGGER_VISUAL",
            "FULL_ENTITY - Updating [entityName=UNKNOWN ENTITY [cardType=INVALID] id=91 zone=SETASIDE zonePos=0 cardId= player=2] CardID=",
            "    tag=ZONE value=SETASIDE",
            "    tag=CONTROLLER value=2",
            "FULL_ENTITY - Updating [entityName=UNKNOWN ENTITY [cardType=INVALID] id=92 zone=SETASIDE zonePos=0 cardId= player=2] CardID=",
            "    tag=ZONE value=SETASIDE",
            "    tag=CONTROLLER value=2",
            "SHOW_ENTITY - Updating Entity=92 CardID=BE_726",
            "    tag=CONTROLLER value=2",
            "    tag=ZONE value=SETASIDE",
            "    tag=CREATOR value=78",
            "    tag=REVEALED value=1",
            "    tag=COPIED_FROM_ENTITY_ID value=91",
            "BLOCK_END",
        ];
        let mut g = Game::new();
        let feed = |g: &mut Game, l: &str| {
            let full = format!("D 00:00:00.0 PowerTaskList.DebugPrintPower() - {l}");
            g.apply(parse_power_body(split_line(&full).unwrap().body));
        };
        for l in lines {
            feed(&mut g, l);
        }
        g.flush();
        let db = CardDb::from_cards(String::new(), Vec::new());
        let ids = |g: &Game, p: u32| -> Vec<(String, u32)> {
            godfrey_void(g, p, &db, Lang::En)
                .into_iter()
                .map(|r| (r.card_id, r.total))
                .collect()
        };
        assert_eq!(ids(&g, 1), vec![("JAIL_511".to_string(), 1)]);
        assert_eq!(ids(&g, 2), vec![("BE_726".to_string(), 1)]);
        // Retour en main dès qu'il y a de la place
        for l in [
            "BLOCK_START BlockType=TRIGGER Entity=[entityName=Atlas id=75 zone=PLAY zonePos=0 cardId=JAIL_509e player=1] EffectCardId=x EffectIndex=5 Target=0 SubOption=-1 TriggerKeyword=TAG_NOT_SET",
            "TAG_CHANGE Entity=263 tag=COST value=4",
            "TAG_CHANGE Entity=263 tag=ZONE value=HAND",
            "BLOCK_END",
            "TAG_CHANGE Entity=91 tag=ZONE value=HAND",
        ] {
            feed(&mut g, l);
        }
        g.flush();
        assert!(ids(&g, 1).is_empty());
        assert!(ids(&g, 2).is_empty());
    }

    #[test]
    fn counters_and_cthun_only_when_relevant() {
        let mk = |id: &str, text: &str| Card {
            id: id.into(),
            text_en: text.into(),
            ..Default::default()
        };
        let db = CardDb::from_cards(
            String::new(),
            vec![
                mk("OWL", "Rush. Costs (1) less for each spell you've cast this game."),
                mk("FIRE", "Deal 6 damage."),
                mk("BE_726", "Ritual card."),
            ],
        );
        let set = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let mut c = Counters::default();
        set_counter_relevance(&mut c, &set(&["FIRE"]), &db, 20);
        assert!(!c.show_spells && !c.show_fatigue && !c.show_overdraw && !c.show_corpses);
        set_counter_relevance(&mut c, &set(&["FIRE", "OWL"]), &db, 2);
        assert!(c.show_spells && c.show_fatigue);
        // C'Thun : rien sans carte liée, le panneau avec une carte liée
        let g = Game::new();
        assert!(cthun(&g, 1, &db, Lang::En, &set(&["FIRE"])).is_empty());
        assert_eq!(cthun(&g, 1, &db, Lang::En, &set(&["BE_726"])).len(), 4);
    }

    #[test]
    fn hypergeometric() {
        assert!((draw_probability(1, 10, 1) - 0.1).abs() < 1e-6);
        assert!((draw_probability(1, 10, 2) - 0.2).abs() < 1e-6);
        assert!((draw_probability(2, 10, 1) - 0.2).abs() < 1e-6);
        assert_eq!(draw_probability(0, 10, 3), 0.0);
    }

    #[test]
    fn triggers_from_text() {
        let c = Card {
            text_en: "Secret: When an enemy minion attacks, return it to its owner's hand.".into(),
            ..Default::default()
        };
        assert_eq!(secret_triggers(&c), vec![Trigger::MinionAttacks]);
        let c = Card {
            text_en: "Secret: After your opponent plays a minion, summon a copy of it.".into(),
            ..Default::default()
        };
        assert_eq!(secret_triggers(&c), vec![Trigger::PlayMinion]);
    }
}

//! Génère `assets/cards.json.gz` à partir d'un `CardDefs.xml` (données du client Hearthstone,
//! publiées par exemple dans le dépôt communautaire `hsdata`).
//!
//! Usage : cargo run --release --features build-cards --bin build_cards -- CardDefs.xml assets/cards.json.gz

use std::{fs::File, io::BufReader, io::Write};

use ardoise::cards::{clean_text, race_from_tag, Card};

/// Mots-clés conservés (servent aux synergies et aux secrets).
const MECHANICS: &[&str] = &[
    "BATTLECRY",
    "DEATHRATTLE",
    "DISCOVER",
    "TAUNT",
    "DIVINE_SHIELD",
    "RUSH",
    "CHARGE",
    "LIFESTEAL",
    "SPELLPOWER",
    "COMBO",
    "OVERLOAD",
    "FREEZE",
    "POISONOUS",
    "WINDFURY",
    "STEALTH",
    "REBORN",
    "OUTCAST",
    "SPELLBURST",
    "FRENZY",
    "TRADEABLE",
    "EXCAVATE",
    "QUEST",
    "FORGE",
    "INFUSE",
    "MANATHIRST",
    "DREDGE",
    "SECRET",
    "IMBUE",
    "TITAN",
    "STARSHIP_PIECE",
    "KINDRED",
    "COLOSSAL",
    "CHOOSE_ONE",
    "ELUSIVE",
    "CORRUPT",
    "SIDE_QUEST",
    "QUESTLINE",
];

/// Extensions jouables en Standard pour l'année en cours (CardSet du client).
/// Année 2026 (enum CardSet) : CORE, EVENT, EMERALD_DREAM, THE_LOST_CITY, TIME_TRAVEL,
/// CATACLYSM, ESCAPEFROM_VIOLET_HOLD, BE. Les extensions plus récentes que la plus grande
/// valeur de cette liste sont aussi considérées comme Standard.
const STANDARD_SETS: &[i32] = &[1637, 1941, 1946, 1952, 1957, 1980, 1988, 1994];
use quick_xml::{events::Event, reader::Reader};

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: build_cards <CardDefs.xml> <sortie.json.gz>");
        std::process::exit(2);
    }
    let mut reader = Reader::from_reader(BufReader::new(File::open(&args[1])?));
    reader.config_mut().trim_text(true);

    let mut cards: Vec<Card> = Vec::new();
    let mut cur: Option<Card> = None;
    let mut cur_tag: Option<String> = None; // nom du tag LocString en cours
    let mut cur_lang: Option<String> = None;
    let mut related_dbf: Vec<u32> = Vec::new();
    let mut buf = Vec::new();
    let mut build = String::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().as_ref().to_vec();
                match name.as_slice() {
                    b"CardDefs" => build = attr(&e, b"build").unwrap_or_default(),
                    b"Entity" => {
                        related_dbf.clear();
                        cur = Some(Card {
                            id: attr(&e, b"CardID").unwrap_or_default(),
                            dbf: attr(&e, b"ID").and_then(|v| v.parse().ok()).unwrap_or(0),
                            ..Default::default()
                        });
                    }
                    b"Tag" => {
                        if let Some(c) = cur.as_mut() {
                            let tname = attr(&e, b"name").unwrap_or_default();
                            let ty = attr(&e, b"type").unwrap_or_default();
                            let enum_id: u32 = attr(&e, b"enumID")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0);
                            if ty == "LocString" {
                                cur_tag = Some(tname);
                            } else if ty == "Card" {
                                if tname == "HERO_POWER" {
                                    if let Some(v) = attr(&e, b"value").and_then(|v| v.parse().ok())
                                    {
                                        related_dbf.push(v);
                                    }
                                }
                            } else {
                                let v: i32 =
                                    attr(&e, b"value").and_then(|v| v.parse().ok()).unwrap_or(0);
                                match tname.as_str() {
                                    "COST" => c.cost = v,
                                    "ATK" => c.atk = v,
                                    "HEALTH" => c.health = v,
                                    "CARD_SET" => c.set = v,
                                    "CLASS" => c.class = v,
                                    "RARITY" => c.rarity = v,
                                    "CARDTYPE" => c.ctype = v,
                                    "COLLECTIBLE" => c.collectible = v == 1,
                                    "SECRET" => c.secret = v == 1,
                                    "CARDRACE" if v != 0 => {
                                        if !c.races.contains(&v) {
                                            c.races.insert(0, v)
                                        }
                                    }
                                    "SPELL_SCHOOL" => c.school = v,
                                    "COLLECTION_RELATED_CARD_DATABASE_ID" if v > 0 => {
                                        related_dbf.push(v as u32)
                                    }
                                    _ => {}
                                }
                                if v == 1 && MECHANICS.contains(&tname.as_str()) {
                                    c.mechanics.push(tname.clone());
                                }
                                if v == 1 {
                                    if let Some(r) = race_from_tag(enum_id) {
                                        if !c.races.contains(&r) {
                                            c.races.push(r);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"enUS" | b"frFR" => {
                        if matches!(
                            cur_tag.as_deref(),
                            Some("CARDNAME") | Some("CARDTEXT") | Some("FLAVORTEXT")
                        ) {
                            cur_lang = Some(String::from_utf8_lossy(&name).into_owned());
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if let (Some(lang), Some(c)) = (cur_lang.as_deref(), cur.as_mut()) {
                    let txt = t.unescape()?.into_owned();
                    let fr = lang != "enUS";
                    match (cur_tag.as_deref(), fr) {
                        (Some("CARDNAME"), false) => c.name_en = txt,
                        (Some("CARDNAME"), true) => c.name_fr = txt,
                        (Some("CARDTEXT"), false) => c.text_en = clean_text(&txt),
                        (Some("CARDTEXT"), true) => c.text_fr = clean_text(&txt),
                        (Some("FLAVORTEXT"), false) => c.flavor_en = clean_text(&txt),
                        (Some("FLAVORTEXT"), true) => c.flavor_fr = clean_text(&txt),
                        _ => {}
                    }
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"Entity" => {
                    if let Some(mut c) = cur.take() {
                        c.related = std::mem::take(&mut related_dbf);
                        if !c.id.is_empty() {
                            cards.push(c);
                        }
                    }
                }
                b"Tag" => cur_tag = None,
                b"enUS" | b"frFR" => cur_lang = None,
                _ => {}
            },
            _ => {}
        }
        buf.clear();
    }

    let db = ardoise::cards::CardDbFile {
        build,
        standard_sets: STANDARD_SETS.to_vec(),
        cards,
    };
    let json = serde_json::to_vec(&db)?;
    let mut enc =
        flate2::write::GzEncoder::new(File::create(&args[2])?, flate2::Compression::best());
    enc.write_all(&json)?;
    enc.finish()?;
    eprintln!(
        "{} cartes écrites (build {}) dans {}",
        db.cards.len(),
        db.build,
        args[2]
    );
    Ok(())
}

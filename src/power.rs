//! Analyse ligne à ligne des journaux du client (`Power.log`, `Decks.log`).
//!
//! Le client écrit des lignes de la forme :
//! `D 10:48:03.7428683 GameState.DebugPrintPower() -     TAG_CHANGE Entity=2 tag=ZONE value=HAND`
//! On découpe : niveau, horodatage, méthode émettrice, puis le corps (indentation ignorée).

/// Ligne brute découpée.
#[derive(Debug, Clone, PartialEq)]
pub struct RawLine<'a> {
    pub time: &'a str,
    /// Ex. `GameState.DebugPrintPower`, `PowerTaskList.DebugPrintPower`, `GameState.DebugPrintGame`.
    pub method: &'a str,
    pub body: &'a str,
}

pub fn split_line(line: &str) -> Option<RawLine<'_>> {
    let line = line.trim_end_matches(['\r', '\n']);
    let mut it = line.splitn(3, ' ');
    let lvl = it.next()?;
    if lvl.len() != 1 {
        return None;
    }
    let time = it.next()?;
    let rest = it.next()?;
    match rest.find("() - ") {
        Some(i) => Some(RawLine {
            time,
            method: &rest[..i],
            body: rest[i + 5..].trim(),
        }),
        None => Some(RawLine {
            time,
            method: "",
            body: rest.trim(),
        }),
    }
}

/// Référence à une entité telle qu'écrite dans le journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityRef {
    Id(u32),
    /// Forme `[entityName=... id=31 zone=HAND zonePos=2 cardId=REV_952 player=1]`
    Bracket {
        id: u32,
        card_id: String,
    },
    /// `GameEntity`, nom de joueur (`Pseudo#1234`) ou `UNKNOWN HUMAN PLAYER`.
    Name(String),
}

impl EntityRef {
    pub fn parse(s: &str) -> EntityRef {
        let s = s.trim();
        let s = s.strip_prefix("UNKNOWN ENTITY ").unwrap_or(s);
        if let Ok(id) = s.parse::<u32>() {
            return EntityRef::Id(id);
        }
        if s.starts_with('[') {
            if let Some(id) = field(s, "id=").and_then(|v| v.parse().ok()) {
                let card_id = field(s, "cardId=").unwrap_or("").to_string();
                return EntityRef::Bracket { id, card_id };
            }
        }
        EntityRef::Name(s.to_string())
    }
}

/// Valeur d'un champ `clé=valeur` (jusqu'à l'espace ou au `]` suivant).
/// On cherche la clé précédée d'un espace ou d'un `[` pour ne pas confondre `id=` et `cardId=`.
fn field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let mut start = 0;
    while let Some(pos) = s[start..].find(key) {
        let abs = start + pos;
        let ok = abs == 0 || matches!(s.as_bytes()[abs - 1], b' ' | b'[');
        if ok {
            let v = &s[abs + key.len()..];
            let end = v.find([' ', ']']).unwrap_or(v.len());
            return Some(&v[..end]);
        }
        start = abs + key.len();
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub enum PowerLine {
    CreateGame,
    GameEntity {
        id: u32,
    },
    PlayerEntity {
        id: u32,
        player_id: u32,
        account_lo: u64,
    },
    FullEntity {
        entity: EntityRef,
        card_id: String,
    },
    ShowEntity {
        entity: EntityRef,
        card_id: String,
    },
    ChangeEntity {
        entity: EntityRef,
        card_id: String,
    },
    HideEntity {
        entity: EntityRef,
        tag: String,
        value: String,
    },
    TagChange {
        entity: EntityRef,
        tag: String,
        value: String,
    },
    /// Ligne `tag=X value=Y` appartenant à l'entité en cours de description.
    Tag {
        tag: String,
        value: String,
    },
    BlockStart {
        block_type: String,
        entity: EntityRef,
        target: EntityRef,
    },
    BlockEnd,
    ShuffleDeck {
        player_id: u32,
    },
    Other,
}

fn after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.find(key).map(|i| &s[i + key.len()..])
}

/// `X CardID=Y` -> (X, Y)
fn split_card_id(s: &str) -> (&str, String) {
    match s.rfind(" CardID=") {
        Some(i) => (&s[..i], s[i + 8..].trim().to_string()),
        None => (s, String::new()),
    }
}

/// `Entity=<E> tag=<T> value=<V>[ DEF CHANGE]`
fn parse_tag_change(s: &str) -> Option<(EntityRef, String, String)> {
    let s = s.strip_prefix("Entity=")?;
    let t = s.rfind(" tag=")?;
    let ent = &s[..t];
    let rest = &s[t + 5..];
    let v = rest.find(" value=")?;
    let tag = rest[..v].to_string();
    let value = rest[v + 7..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    Some((EntityRef::parse(ent), tag, value))
}

pub fn parse_power_body(body: &str) -> PowerLine {
    if body == "CREATE_GAME" {
        return PowerLine::CreateGame;
    }
    if let Some(rest) = body.strip_prefix("GameEntity EntityID=") {
        if let Ok(id) = rest.trim().parse() {
            return PowerLine::GameEntity { id };
        }
    }
    if let Some(rest) = body.strip_prefix("Player EntityID=") {
        let id = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        let pid = after(rest, "PlayerID=")
            .and_then(|v| v.split_whitespace().next())
            .and_then(|v| v.parse().ok());
        let lo = after(rest, "lo=")
            .map(|v| v.trim_end_matches(']'))
            .and_then(|v| v.split([' ', ']']).next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if let (Some(id), Some(player_id)) = (id, pid) {
            return PowerLine::PlayerEntity {
                id,
                player_id,
                account_lo: lo,
            };
        }
    }
    if let Some(rest) = body.strip_prefix("TAG_CHANGE ") {
        if let Some((entity, tag, value)) = parse_tag_change(rest) {
            return PowerLine::TagChange { entity, tag, value };
        }
    }
    if let Some(rest) = body.strip_prefix("tag=") {
        if let Some(i) = rest.find(" value=") {
            return PowerLine::Tag {
                tag: rest[..i].to_string(),
                value: rest[i + 7..].trim().to_string(),
            };
        }
    }
    if let Some(rest) = body.strip_prefix("FULL_ENTITY - ") {
        if let Some(r) = rest.strip_prefix("Creating ID=") {
            let (id, card_id) = split_card_id(r);
            if let Ok(id) = id.trim().parse() {
                return PowerLine::FullEntity {
                    entity: EntityRef::Id(id),
                    card_id,
                };
            }
        }
        if let Some(r) = rest.strip_prefix("Updating ") {
            let (e, card_id) = split_card_id(r);
            return PowerLine::FullEntity {
                entity: EntityRef::parse(e),
                card_id,
            };
        }
    }
    if let Some(rest) = body.strip_prefix("SHOW_ENTITY - Updating Entity=") {
        let (e, card_id) = split_card_id(rest);
        return PowerLine::ShowEntity {
            entity: EntityRef::parse(e),
            card_id,
        };
    }
    if let Some(rest) = body.strip_prefix("CHANGE_ENTITY - Updating Entity=") {
        let (e, card_id) = split_card_id(rest);
        return PowerLine::ChangeEntity {
            entity: EntityRef::parse(e),
            card_id,
        };
    }
    if let Some(rest) = body.strip_prefix("HIDE_ENTITY - ") {
        if let Some((entity, tag, value)) = parse_tag_change(rest) {
            return PowerLine::HideEntity { entity, tag, value };
        }
    }
    if let Some(rest) = body.strip_prefix("BLOCK_START ") {
        let block_type = after(rest, "BlockType=")
            .and_then(|v| v.split_whitespace().next())
            .unwrap_or("")
            .to_string();
        let ent = after(rest, "Entity=").map(|v| match v.find(" EffectCardId=") {
            Some(i) => &v[..i],
            None => v,
        });
        let target = after(rest, " Target=").map(|v| match v.find(" SubOption=") {
            Some(i) => &v[..i],
            None => v,
        });
        return PowerLine::BlockStart {
            block_type,
            entity: EntityRef::parse(ent.unwrap_or("")),
            target: EntityRef::parse(target.unwrap_or("0")),
        };
    }
    if body == "BLOCK_END" || body == "ACTION_END" {
        return PowerLine::BlockEnd;
    }
    if let Some(rest) = body.strip_prefix("SHUFFLE_DECK PlayerID=") {
        if let Ok(player_id) = rest.trim().parse() {
            return PowerLine::ShuffleDeck { player_id };
        }
    }
    PowerLine::Other
}

/// Informations de `GameState.DebugPrintGame()`.
#[derive(Debug, Clone, PartialEq)]
pub enum GameInfoLine {
    Build(u32),
    GameType(String),
    FormatType(String),
    Scenario(u32),
    PlayerName { player_id: u32, name: String },
}

pub fn parse_game_info(body: &str) -> Option<GameInfoLine> {
    if let Some(v) = body.strip_prefix("BuildNumber=") {
        return v.trim().parse().ok().map(GameInfoLine::Build);
    }
    if let Some(v) = body.strip_prefix("GameType=") {
        return Some(GameInfoLine::GameType(v.trim().to_string()));
    }
    if let Some(v) = body.strip_prefix("FormatType=") {
        return Some(GameInfoLine::FormatType(v.trim().to_string()));
    }
    if let Some(v) = body.strip_prefix("ScenarioID=") {
        return v.trim().parse().ok().map(GameInfoLine::Scenario);
    }
    if let Some(v) = body.strip_prefix("PlayerID=") {
        let (id, name) = v.split_once(", PlayerName=")?;
        return Some(GameInfoLine::PlayerName {
            player_id: id.trim().parse().ok()?,
            name: name.trim().to_string(),
        });
    }
    None
}

/// Valeur numérique d'un tag. Le client écrit soit un entier, soit le nom d'une valeur d'énumération.
pub fn tag_value(tag: &str, value: &str) -> i32 {
    if let Ok(v) = value.parse::<i32>() {
        return v;
    }
    let table: &[&str] = match tag {
        "ZONE" => &[
            "INVALID",
            "PLAY",
            "DECK",
            "HAND",
            "GRAVEYARD",
            "REMOVEDFROMGAME",
            "SETASIDE",
            "SECRET",
        ],
        "CARDTYPE" => &[
            "INVALID",
            "GAME",
            "PLAYER",
            "HERO",
            "MINION",
            "SPELL",
            "ENCHANTMENT",
            "WEAPON",
            "ITEM",
            "TOKEN",
            "HERO_POWER",
        ],
        "PLAYSTATE" => &[
            "INVALID",
            "PLAYING",
            "WINNING",
            "LOSING",
            "WON",
            "LOST",
            "TIED",
            "DISCONNECTED",
            "CONCEDED",
        ],
        "MULLIGAN_STATE" => &["INVALID", "INPUT", "DEALING", "WAITING", "DONE"],
        "STATE" => &["INVALID", "LOADING", "RUNNING", "COMPLETE"],
        "STEP" | "NEXT_STEP" => &[
            "INVALID",
            "BEGIN_FIRST",
            "BEGIN_SHUFFLE",
            "BEGIN_DRAW",
            "BEGIN_MULLIGAN",
            "MAIN_BEGIN",
            "MAIN_READY",
            "MAIN_RESOURCE",
            "MAIN_DRAW",
            "MAIN_START",
            "MAIN_ACTION",
            "MAIN_COMBAT",
            "MAIN_END",
            "MAIN_NEXT",
            "FINAL_WRAPUP",
            "FINAL_GAMEOVER",
            "MAIN_CLEANUP",
            "MAIN_START_TRIGGERS",
        ],
        "CLASS" => &[
            "INVALID",
            "DEATHKNIGHT",
            "DRUID",
            "HUNTER",
            "MAGE",
            "PALADIN",
            "PRIEST",
            "ROGUE",
            "SHAMAN",
            "WARLOCK",
            "WARRIOR",
            "DREAM",
            "NEUTRAL",
            "WHIZBANG",
            "DEMONHUNTER",
        ],
        _ => &[],
    };
    if tag == "CARDTYPE" && value == "LOCATION" {
        return 39;
    }
    table
        .iter()
        .position(|v| *v == value)
        .map(|p| p as i32)
        .unwrap_or(0)
}

pub mod zone {
    pub const INVALID: i32 = 0;
    pub const PLAY: i32 = 1;
    pub const DECK: i32 = 2;
    pub const HAND: i32 = 3;
    pub const GRAVEYARD: i32 = 4;
    pub const REMOVEDFROMGAME: i32 = 5;
    pub const SETASIDE: i32 = 6;
    pub const SECRET: i32 = 7;
}

/// `Decks.log` : le client y écrit le deck choisi au lancement d'une partie
/// (`Finding Game With Deck:` suivi de `### Nom`, `# Deck ID: n`, puis le code),
/// et la liste des decks du joueur (`Deck Contents Received:`).
#[derive(Default)]
pub struct DecksLogParser {
    mode: DecksMode,
    pending_name: Option<String>,
    pending_id: Option<u64>,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum DecksMode {
    #[default]
    Idle,
    Finding,
    Contents,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DecksEvent {
    /// Deck sélectionné pour la partie qui démarre.
    Selected {
        name: String,
        deck_id: Option<u64>,
        code: String,
    },
    /// Un deck de la collection du joueur.
    Collection {
        name: String,
        deck_id: Option<u64>,
        code: String,
    },
}

impl DecksLogParser {
    pub fn feed(&mut self, raw: &RawLine) -> Option<DecksEvent> {
        let body = raw.body;
        if body.starts_with("Finding Game With Deck")
            || body.starts_with("Starting Arena Game With Deck")
            || body.starts_with("Duels deck")
        {
            self.mode = DecksMode::Finding;
            self.pending_name = None;
            self.pending_id = None;
            return None;
        }
        if body.starts_with("Deck Contents Received") || body.starts_with("Editing Deck") {
            self.mode = DecksMode::Contents;
            self.pending_name = None;
            self.pending_id = None;
            return None;
        }
        if self.mode == DecksMode::Idle {
            return None;
        }
        if let Some(name) = body.strip_prefix("### ") {
            self.pending_name = Some(name.trim().to_string());
            return None;
        }
        if let Some(id) = body.strip_prefix("# Deck ID:") {
            self.pending_id = id.trim().parse().ok();
            return None;
        }
        if body.starts_with('#') || body.is_empty() {
            return None;
        }
        // Une ligne qui n'est pas un commentaire : c'est le code du deck s'il est décodable.
        if crate::deckstring::DeckCode::parse(body).is_ok() {
            let name = self.pending_name.take().unwrap_or_else(|| "Deck".into());
            let deck_id = self.pending_id.take();
            let code = body.to_string();
            return Some(match self.mode {
                DecksMode::Finding => {
                    self.mode = DecksMode::Idle;
                    DecksEvent::Selected {
                        name,
                        deck_id,
                        code,
                    }
                }
                _ => DecksEvent::Collection {
                    name,
                    deck_id,
                    code,
                },
            });
        }
        self.mode = DecksMode::Idle;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split() {
        let r = split_line("D 10:48:03.7428683 GameState.DebugPrintPower() -     TAG_CHANGE Entity=2 tag=ZONE value=HAND ").unwrap();
        assert_eq!(r.method, "GameState.DebugPrintPower");
        assert_eq!(r.body, "TAG_CHANGE Entity=2 tag=ZONE value=HAND");
    }

    #[test]
    fn tag_change_bracket() {
        let p = parse_power_body("TAG_CHANGE Entity=[entityName=Sinful Sous Chef id=31 zone=HAND zonePos=2 cardId=REV_952 player=1] tag=ZONE value=PLAY DEF CHANGE");
        assert_eq!(
            p,
            PowerLine::TagChange {
                entity: EntityRef::Bracket {
                    id: 31,
                    card_id: "REV_952".into()
                },
                tag: "ZONE".into(),
                value: "PLAY".into()
            }
        );
    }

    #[test]
    fn tag_change_player_name() {
        let p = parse_power_body("TAG_CHANGE Entity=ImaSugu#1183 tag=MULLIGAN_STATE value=INPUT");
        assert!(
            matches!(p, PowerLine::TagChange { entity: EntityRef::Name(ref n), .. } if n == "ImaSugu#1183")
        );
        let p = parse_power_body("TAG_CHANGE Entity=UNKNOWN HUMAN PLAYER tag=TIMEOUT value=75");
        assert!(
            matches!(p, PowerLine::TagChange { entity: EntityRef::Name(ref n), .. } if n == "UNKNOWN HUMAN PLAYER")
        );
    }

    #[test]
    fn entities() {
        assert_eq!(
            parse_power_body("FULL_ENTITY - Creating ID=4 CardID="),
            PowerLine::FullEntity {
                entity: EntityRef::Id(4),
                card_id: String::new()
            }
        );
        assert_eq!(
            parse_power_body("SHOW_ENTITY - Updating Entity=4 CardID=LOE_011"),
            PowerLine::ShowEntity {
                entity: EntityRef::Id(4),
                card_id: "LOE_011".into()
            }
        );
        assert_eq!(
            parse_power_body("FULL_ENTITY - Updating [entityName=UNKNOWN ENTITY [cardType=INVALID] id=26 zone=DECK zonePos=0 cardId= player=1] CardID=CS2_029"),
            PowerLine::FullEntity { entity: EntityRef::Bracket { id: 26, card_id: String::new() }, card_id: "CS2_029".into() }
        );
        assert_eq!(parse_power_body("PLAYER EntityID=2"), PowerLine::Other);
        assert_eq!(
            parse_power_body(
                "Player EntityID=2 PlayerID=1 GameAccountId=[hi=144115193835963207 lo=37067302]"
            ),
            PowerLine::PlayerEntity {
                id: 2,
                player_id: 1,
                account_lo: 37067302
            }
        );
    }

    #[test]
    fn hide() {
        let p = parse_power_body("HIDE_ENTITY - Entity=[entityName=City Tax id=27 zone=HAND zonePos=8 cardId=SW_046 player=1] tag=ZONE value=DECK");
        assert!(matches!(p, PowerLine::HideEntity { ref value, .. } if value == "DECK"));
    }

    #[test]
    fn block() {
        let p = parse_power_body("BLOCK_START BlockType=PLAY Entity=[entityName=Reno Jackson id=4 zone=HAND zonePos=1 cardId=LOE_011 player=1] EffectCardId=System.Collections.Generic.List`1[System.String] EffectIndex=0 Target=0 SubOption=-1 ");
        match p {
            PowerLine::BlockStart {
                block_type, entity, ..
            } => {
                assert_eq!(block_type, "PLAY");
                assert_eq!(
                    entity,
                    EntityRef::Bracket {
                        id: 4,
                        card_id: "LOE_011".into()
                    }
                );
            }
            _ => panic!("{p:?}"),
        }
    }

    #[test]
    fn values() {
        assert_eq!(tag_value("ZONE", "HAND"), 3);
        assert_eq!(tag_value("PLAYSTATE", "WON"), 4);
        assert_eq!(tag_value("COST", "7"), 7);
    }

    #[test]
    fn decks_log() {
        let code = crate::deckstring::DeckCode {
            format: 2,
            heroes: vec![7],
            cards: vec![(1, 2)],
            sideboards: vec![],
        }
        .encode();
        let lines = [
            "I 20:31:46.1234567 Finding Game With Deck:".to_string(),
            "I 20:31:46.1234567 ### Mon Guerrier".to_string(),
            "I 20:31:46.1234567 # Deck ID: 1234".to_string(),
            format!("I 20:31:46.1234567 {code}"),
        ];
        let mut p = DecksLogParser::default();
        let mut out = None;
        for l in &lines {
            if let Some(e) = p.feed(&split_line(l).unwrap()) {
                out = Some(e);
            }
        }
        assert_eq!(
            out,
            Some(DecksEvent::Selected {
                name: "Mon Guerrier".into(),
                deck_id: Some(1234),
                code
            })
        );
    }
}

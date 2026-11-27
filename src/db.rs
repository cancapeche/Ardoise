//! Historique local des parties (SQLite, fichier `ardoise.sqlite` dans le dossier de données).

use rusqlite::{params, Connection};

#[derive(Debug, Clone, Default)]
pub struct GameRecord {
    pub key: String,
    pub played_at: String,
    pub mode: String,
    pub deck_name: String,
    pub deck_code: String,
    pub player_name: String,
    pub player_class: i32,
    pub opponent_name: String,
    pub opponent_class: i32,
    pub result: String,
    pub went_first: bool,
    pub turns: u32,
    /// Cartes vues chez l'adversaire (JSON [[id, n], …]).
    pub opponent_cards: String,
    /// Durée de la partie en secondes.
    pub duration: u32,
    /// `GT_RANKED`, `GT_CASUAL`…
    pub game_type: String,
    /// `FT_STANDARD`, `FT_WILD`…
    pub format: String,
    /// Champs de bataille : place finale (1 à 8), 0 sinon.
    pub placement: u32,
    /// Carte du héros joué (Champs de bataille surtout).
    pub hero: String,
    /// Mon temps de jeu (secondes) et mes tours chronométrés / de plus de 65 s.
    pub my_time: u32,
    pub my_timed_turns: u32,
    pub long_turns: u32,
}

/// Une carte du deck dans une partie : sert au guide de mulligan et aux statistiques par carte.
#[derive(Debug, Clone, Default)]
pub struct CardGame {
    pub card_id: String,
    /// Proposée dans la main de départ (avant le mulligan).
    pub offered: bool,
    /// Gardée au mulligan.
    pub kept: bool,
    /// Piochée pendant la partie (main de départ comprise).
    pub drawn: bool,
    pub played: bool,
}

/// Une carte jouée pendant une partie.
#[derive(Debug, Clone, Default)]
pub struct Play {
    /// Jouée par moi (sinon par l'adversaire).
    pub mine: bool,
    pub card_id: String,
    /// Tour du joueur.
    pub turn: u32,
    /// Carte créée en cours de partie (pas dans le deck de départ).
    pub created: bool,
    /// « jouée », « secret », « pouvoir », « attaque »…
    pub kind: String,
}

pub struct Db {
    conn: Connection,
}

#[derive(Debug, Clone, Default)]
pub struct Stat {
    pub label: String,
    pub wins: u32,
    pub losses: u32,
}

impl Stat {
    pub fn total(&self) -> u32 {
        self.wins + self.losses
    }
    pub fn winrate(&self) -> f32 {
        if self.total() == 0 {
            0.0
        } else {
            self.wins as f32 / self.total() as f32
        }
    }
}

/// Statistiques d'une carte sur l'ensemble des parties d'un deck.
#[derive(Debug, Clone, Default)]
pub struct CardStat {
    pub card_id: String,
    pub games: u32,
    pub offered: u32,
    pub kept: Stat,
    /// Présente dans la main de départ (proposée au mulligan, gardée ou non).
    pub opening: Stat,
    pub drawn: Stat,
    pub played: Stat,
    pub not_drawn: Stat,
}

impl CardStat {
    /// Fréquence à laquelle la carte est gardée quand elle est proposée.
    pub fn keep_rate(&self) -> f32 {
        if self.offered == 0 {
            0.0
        } else {
            self.kept.total() as f32 / self.offered as f32
        }
    }
}

/// Parties déjà jouées contre un même adversaire.
#[derive(Debug, Clone, Default)]
pub struct Encounter {
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    /// Dernier pseudo connu de ce compte.
    pub name: String,
}

/// Résumé d'un deck : victoires, défaites, durée moyenne.
#[derive(Debug, Clone, Default)]
pub struct DeckSummary {
    pub wins: u32,
    pub losses: u32,
    /// Durée moyenne (s) des parties dont la durée est connue.
    pub avg_duration: f32,
    pub timed_games: u32,
}

impl DeckSummary {
    pub fn total(&self) -> u32 {
        self.wins + self.losses
    }
    pub fn winrate(&self) -> f32 {
        if self.total() == 0 {
            0.0
        } else {
            self.wins as f32 / self.total() as f32
        }
    }
}

impl Db {
    pub fn open_default() -> anyhow::Result<Self> {
        let dir = crate::settings::data_dir()
            .ok_or_else(|| anyhow::anyhow!("dossier de données introuvable"))?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("ardoise.sqlite");
        if let Err(e) = backup(&path, &dir.join("sauvegardes"), 5) {
            eprintln!("sauvegarde de la base : {e}");
        }
        Self::open(&path)
    }

    pub fn open(path: &std::path::Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        // Plusieurs connexions possibles (import des anciens journaux en arrière-plan).
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        Self::init(conn)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> anyhow::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS games (
                id INTEGER PRIMARY KEY,
                key TEXT UNIQUE NOT NULL,
                played_at TEXT NOT NULL,
                mode TEXT NOT NULL,
                deck_name TEXT NOT NULL,
                deck_code TEXT NOT NULL,
                player_name TEXT NOT NULL,
                player_class INTEGER NOT NULL,
                opponent_name TEXT NOT NULL,
                opponent_class INTEGER NOT NULL,
                result TEXT NOT NULL,
                went_first INTEGER NOT NULL,
                turns INTEGER NOT NULL,
                opponent_cards TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS games_deck ON games(deck_name);
            CREATE TABLE IF NOT EXISTS game_cards (
                game_key TEXT NOT NULL,
                deck_name TEXT NOT NULL,
                card_id TEXT NOT NULL,
                opponent_class INTEGER NOT NULL,
                result TEXT NOT NULL,
                offered INTEGER NOT NULL,
                kept INTEGER NOT NULL,
                drawn INTEGER NOT NULL,
                played INTEGER NOT NULL,
                PRIMARY KEY (game_key, card_id)
            );
            CREATE INDEX IF NOT EXISTS game_cards_deck ON game_cards(deck_name);
            CREATE TABLE IF NOT EXISTS game_plays (
                game_key TEXT NOT NULL,
                mine INTEGER NOT NULL,
                card_id TEXT NOT NULL,
                turn INTEGER NOT NULL,
                created INTEGER NOT NULL,
                kind TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS game_plays_key ON game_plays(game_key);",
        )?;
        // Colonnes ajoutées en 0.3 (bases créées par les versions précédentes).
        let cols: Vec<String> = {
            let mut st = conn.prepare("PRAGMA table_info(games)")?;
            let v = st
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<Result<_, _>>()?;
            v
        };
        for (name, def) in [
            ("duration", "INTEGER NOT NULL DEFAULT 0"),
            ("game_type", "TEXT NOT NULL DEFAULT ''"),
            ("format", "TEXT NOT NULL DEFAULT ''"),
            ("placement", "INTEGER NOT NULL DEFAULT 0"),
            ("hero", "TEXT NOT NULL DEFAULT ''"),
            ("my_time", "INTEGER NOT NULL DEFAULT 0"),
            ("my_timed_turns", "INTEGER NOT NULL DEFAULT 0"),
            ("long_turns", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            if !cols.iter().any(|c| c == name) {
                conn.execute_batch(&format!("ALTER TABLE games ADD COLUMN {name} {def}"))?;
            }
        }
        // Très anciennes bases : `game_cards` avait une colonne `won` (0/1) au lieu de `result`,
        // et `CREATE TABLE IF NOT EXISTS` ne la met pas à jour (toutes les insertions échouaient).
        let card_cols: Vec<String> = {
            let mut st = conn.prepare("PRAGMA table_info(game_cards)")?;
            let v = st
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<Result<_, _>>()?;
            v
        };
        if !card_cols.iter().any(|c| c == "result") {
            let won = if card_cols.iter().any(|c| c == "won") {
                "CASE WHEN won THEN 'Victoire' ELSE 'Défaite' END"
            } else {
                "''"
            };
            conn.execute_batch(&format!(
                "BEGIN;
                 ALTER TABLE game_cards RENAME TO game_cards_old;
                 DROP INDEX IF EXISTS game_cards_deck;
                 CREATE TABLE game_cards (
                    game_key TEXT NOT NULL,
                    deck_name TEXT NOT NULL,
                    card_id TEXT NOT NULL,
                    opponent_class INTEGER NOT NULL,
                    result TEXT NOT NULL,
                    offered INTEGER NOT NULL,
                    kept INTEGER NOT NULL,
                    drawn INTEGER NOT NULL,
                    played INTEGER NOT NULL,
                    PRIMARY KEY (game_key, card_id)
                 );
                 INSERT OR IGNORE INTO game_cards (game_key, deck_name, card_id, opponent_class, result,
                    offered, kept, drawn, played)
                    SELECT game_key, deck_name, card_id, opponent_class, {won}, offered, kept, drawn, played
                    FROM game_cards_old;
                 DROP TABLE game_cards_old;
                 CREATE INDEX IF NOT EXISTS game_cards_deck ON game_cards(deck_name);
                 COMMIT;"
            ))?;
        }
        Ok(Self { conn })
    }

    /// Enregistre une partie ; renvoie `false` si elle était déjà connue.
    pub fn insert(&self, g: &GameRecord) -> anyhow::Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO games (key, played_at, mode, deck_name, deck_code, player_name, player_class,
                opponent_name, opponent_class, result, went_first, turns, opponent_cards, duration, game_type, format,
                placement, hero, my_time, my_timed_turns, long_turns)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            params![
                g.key, g.played_at, g.mode, g.deck_name, g.deck_code, g.player_name, g.player_class,
                g.opponent_name, g.opponent_class, g.result, g.went_first, g.turns, g.opponent_cards,
                g.duration, g.game_type, g.format, g.placement, g.hero, g.my_time, g.my_timed_turns,
                g.long_turns
            ],
        )?;
        Ok(n > 0)
    }

    /// Enregistre les cartes du deck pour une partie (mulligan, pioche, jeu).
    pub fn insert_cards(&self, g: &GameRecord, cards: &[CardGame]) -> anyhow::Result<()> {
        let mut st = self.conn.prepare(
            "INSERT OR REPLACE INTO game_cards (game_key, deck_name, card_id, opponent_class, result,
                offered, kept, drawn, played)
             VALUES (?1, COALESCE((SELECT deck_name FROM games WHERE key = ?1), ?2), ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        for c in cards {
            st.execute(params![
                g.key,
                g.deck_name,
                c.card_id,
                g.opponent_class,
                g.result,
                c.offered,
                c.kept,
                c.drawn,
                c.played
            ])?;
        }
        Ok(())
    }

    pub fn recent(&self, limit: u32, deck: Option<&str>) -> anyhow::Result<Vec<GameRecord>> {
        let mut st = self.conn.prepare(
            "SELECT key, played_at, mode, deck_name, deck_code, player_name, player_class, opponent_name,
                    opponent_class, result, went_first, turns, opponent_cards, duration, game_type, format,
                    placement, hero, my_time, my_timed_turns, long_turns
             FROM games WHERE (?1 IS NULL OR deck_name = ?1) ORDER BY played_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![deck, limit], |r| {
            Ok(GameRecord {
                key: r.get(0)?,
                played_at: r.get(1)?,
                mode: r.get(2)?,
                deck_name: r.get(3)?,
                deck_code: r.get(4)?,
                player_name: r.get(5)?,
                player_class: r.get(6)?,
                opponent_name: r.get(7)?,
                opponent_class: r.get(8)?,
                result: r.get(9)?,
                went_first: r.get(10)?,
                turns: r.get(11)?,
                opponent_cards: r.get(12)?,
                duration: r.get(13)?,
                game_type: r.get(14)?,
                format: r.get(15)?,
                placement: r.get(16)?,
                hero: r.get(17)?,
                my_time: r.get(18)?,
                my_timed_turns: r.get(19)?,
                long_turns: r.get(20)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn stats_by(&self, column: &str, deck: Option<&str>) -> anyhow::Result<Vec<(String, Stat)>> {
        let sql = format!(
            "SELECT {column}, SUM(result = 'Victoire'), SUM(result = 'Défaite')
             FROM games WHERE (?1 IS NULL OR deck_name = ?1) GROUP BY {column} ORDER BY COUNT(*) DESC"
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params![deck], |r| {
            let key: rusqlite::types::Value = r.get(0)?;
            let label = match key {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Text(t) => t,
                _ => String::new(),
            };
            Ok((
                label.clone(),
                Stat {
                    label,
                    wins: r.get(1)?,
                    losses: r.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn stats_by_deck(&self) -> anyhow::Result<Vec<Stat>> {
        Ok(self
            .stats_by("deck_name", None)?
            .into_iter()
            .map(|x| x.1)
            .collect())
    }

    /// Statistiques par classe adverse (label = numéro de classe).
    pub fn stats_by_opponent_class(&self, deck: Option<&str>) -> anyhow::Result<Vec<Stat>> {
        Ok(self
            .stats_by("opponent_class", deck)?
            .into_iter()
            .map(|x| x.1)
            .collect())
    }

    pub fn stats_by_mode(&self) -> anyhow::Result<Vec<Stat>> {
        Ok(self
            .stats_by("mode", None)?
            .into_iter()
            .map(|x| x.1)
            .collect())
    }

    /// Victoires en commençant / avec la pièce pour un deck : (premier, pièce).
    pub fn stats_by_order(&self, deck: Option<&str>) -> anyhow::Result<(Stat, Stat)> {
        let v = self.stats_by("went_first", deck)?;
        let get = |k: &str, label: &str| {
            v.iter()
                .find(|x| x.0 == k)
                .map(|x| Stat {
                    label: label.into(),
                    ..x.1.clone()
                })
                .unwrap_or(Stat {
                    label: label.into(),
                    ..Default::default()
                })
        };
        Ok((get("1", "En commençant"), get("0", "Avec la pièce")))
    }

    /// Résumé d'un deck. `ranked_format` : ne compter que les parties classées de ce format.
    pub fn deck_summary(
        &self,
        deck: &str,
        ranked_format: Option<&str>,
    ) -> anyhow::Result<DeckSummary> {
        let (sql, fmt) = match ranked_format {
            Some(f) => (
                "SELECT COALESCE(SUM(result = 'Victoire'),0), COALESCE(SUM(result = 'Défaite'),0),
                        COALESCE(AVG(CASE WHEN duration > 0 THEN duration END),0), COALESCE(SUM(duration > 0),0)
                 FROM games WHERE deck_name = ?1 AND game_type = 'GT_RANKED' AND format = ?2",
                f.to_string(),
            ),
            None => (
                "SELECT COALESCE(SUM(result = 'Victoire'),0), COALESCE(SUM(result = 'Défaite'),0),
                        COALESCE(AVG(CASE WHEN duration > 0 THEN duration END),0), COALESCE(SUM(duration > 0),0)
                 FROM games WHERE deck_name = ?1 AND ?2 = ?2",
                String::new(),
            ),
        };
        Ok(self.conn.query_row(sql, params![deck, fmt], |r| {
            Ok(DeckSummary {
                wins: r.get(0)?,
                losses: r.get(1)?,
                avg_duration: r.get::<_, f64>(2)? as f32,
                timed_games: r.get(3)?,
            })
        })?)
    }

    /// Parties déjà jouées contre ce compte (identifiant `lo` du GameAccountId, présent dans la
    /// clé de partie `session|heure|lo1-lo2`). `me` = mon pseudo : une partie enregistrée à
    /// l'envers (joueur local mal détecté avant la v0.9) a mon pseudo en adversaire ; son
    /// résultat est alors inversé.
    pub fn encounters(&self, opp_account: u64, me: &str, current_key: &str) -> anyhow::Result<Encounter> {
        let lo = opp_account.to_string();
        let mut st = self.conn.prepare(
            "SELECT key, result, player_name, opponent_name FROM games
             WHERE key <> ?1 AND (key LIKE '%|' || ?2 || '-%' OR key LIKE '%-' || ?2)",
        )?;
        let rows = st.query_map(params![current_key, lo], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut e = Encounter::default();
        for row in rows {
            let (key, result, player, opponent) = row?;
            // la clé se termine par « lo1-lo2 » : on vérifie l'égalité exacte
            let accounts = key.rsplit('|').next().unwrap_or("");
            if !accounts.split('-').any(|a| a == lo) {
                continue;
            }
            let swapped = !me.is_empty() && opponent == me;
            let won = (result == "Victoire") != swapped;
            let lost = (result == "Défaite") != swapped;
            e.games += 1;
            if won {
                e.wins += 1;
            } else if lost {
                e.losses += 1;
            }
            let name = if swapped { player } else { opponent };
            if name.contains('#') {
                e.name = name;
            }
        }
        Ok(e)
    }

    /// Statistiques par carte d'un deck (option : contre une classe).
    pub fn card_stats(
        &self,
        deck: &str,
        opponent_class: Option<i32>,
    ) -> anyhow::Result<Vec<CardStat>> {
        self.card_stats_query(Some(deck), None, opponent_class, None)
    }

    /// Statistiques par carte d'une seule version d'un deck (code de deck exact).
    pub fn card_stats_version(&self, deck: &str, code: &str) -> anyhow::Result<Vec<CardStat>> {
        self.card_stats_query(Some(deck), None, None, Some(code))
    }

    /// Statistiques par carte sur toutes les parties (tous decks) d'une classe : sert de repli
    /// au guide de mulligan quand un deck a encore peu de parties.
    pub fn card_stats_all_decks(
        &self,
        player_class: Option<i32>,
        opponent_class: Option<i32>,
    ) -> anyhow::Result<Vec<CardStat>> {
        self.card_stats_query(None, player_class, opponent_class, None)
    }

    fn card_stats_query(
        &self,
        deck: Option<&str>,
        player_class: Option<i32>,
        opponent_class: Option<i32>,
        code: Option<&str>,
    ) -> anyhow::Result<Vec<CardStat>> {
        let mut st = self.conn.prepare(
            "SELECT gc.card_id, COUNT(*), SUM(gc.offered),
                SUM(gc.kept AND gc.result='Victoire'), SUM(gc.kept AND gc.result='Défaite'),
                SUM(gc.drawn AND gc.result='Victoire'), SUM(gc.drawn AND gc.result='Défaite'),
                SUM(gc.played AND gc.result='Victoire'), SUM(gc.played AND gc.result='Défaite'),
                SUM(NOT gc.drawn AND gc.result='Victoire'), SUM(NOT gc.drawn AND gc.result='Défaite'),
                SUM(gc.offered AND gc.result='Victoire'), SUM(gc.offered AND gc.result='Défaite')
             FROM game_cards gc LEFT JOIN games g ON g.key = gc.game_key
             WHERE (?1 IS NULL OR gc.deck_name = ?1)
               AND (?2 IS NULL OR g.player_class = ?2)
               AND (?3 IS NULL OR gc.opponent_class = ?3)
               AND (?4 IS NULL OR g.deck_code = ?4)
             GROUP BY gc.card_id",
        )?;
        let rows = st.query_map(params![deck, player_class, opponent_class, code], |r| {
            let s = |w: u32, l: u32| Stat {
                label: String::new(),
                wins: w,
                losses: l,
            };
            Ok(CardStat {
                card_id: r.get(0)?,
                games: r.get(1)?,
                offered: r.get(2)?,
                kept: s(r.get(3)?, r.get(4)?),
                opening: s(r.get(11)?, r.get(12)?),
                drawn: s(r.get(5)?, r.get(6)?),
                played: s(r.get(7)?, r.get(8)?),
                not_drawn: s(r.get(9)?, r.get(10)?),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Enregistre les cartes jouées pendant la partie (les deux joueurs).
    /// Répare les parties enregistrées « à l'envers » avant la v0.9 (joueur local mal détecté :
    /// mon pseudo en adversaire). Joueur, classe, résultat et ordre sont inversés ; les cartes
    /// (mulligan, cartes adverses vues, tour par tour) étaient celles de l'autre camp et sont
    /// retirées. Renvoie le nombre de parties corrigées.
    pub fn repair_swapped(&self) -> anyhow::Result<usize> {
        let me: Option<String> = self
            .conn
            .query_row(
                "SELECT player_name FROM games WHERE player_name LIKE '%#%'
                 GROUP BY player_name ORDER BY COUNT(*) DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok();
        let Some(me) = me else { return Ok(0) };
        let keys: Vec<String> = {
            let mut st = self.conn.prepare("SELECT key FROM games WHERE opponent_name = ?1 AND player_name <> ?1")?;
            let v = st.query_map(params![me], |r| r.get(0))?.collect::<Result<_, _>>()?;
            v
        };
        for k in &keys {
            self.conn.execute(
                "UPDATE games SET
                    player_name = opponent_name, opponent_name = player_name,
                    player_class = opponent_class, opponent_class = player_class,
                    result = CASE result WHEN 'Victoire' THEN 'Défaite' WHEN 'Défaite' THEN 'Victoire' ELSE result END,
                    went_first = 1 - went_first, opponent_cards = '[]'
                 WHERE key = ?1",
                params![k],
            )?;
            self.conn.execute("DELETE FROM game_cards WHERE game_key = ?1", params![k])?;
            self.conn.execute("DELETE FROM game_plays WHERE game_key = ?1", params![k])?;
        }
        Ok(keys.len())
    }

    /// Cartes de départ vues dans chaque partie (clé de partie -> card_ids), pour repérer les
    /// parties jouées avec un autre deck que celui enregistré.
    pub fn starting_cards(&self) -> anyhow::Result<std::collections::HashMap<String, Vec<String>>> {
        let mut st = self.conn.prepare("SELECT game_key, card_id FROM game_cards")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut m: std::collections::HashMap<String, Vec<String>> = Default::default();
        for row in rows {
            let (k, c) = row?;
            m.entry(k).or_default().push(c);
        }
        Ok(m)
    }

    /// Cartes jouées d'une partie, dans l'ordre (visionneuse de replay).
    pub fn plays(&self, key: &str) -> anyhow::Result<Vec<Play>> {
        let mut st = self.conn.prepare(
            "SELECT mine, card_id, turn, created, kind FROM game_plays WHERE game_key = ?1 ORDER BY rowid",
        )?;
        let rows = st.query_map(params![key], |r| {
            Ok(Play {
                mine: r.get(0)?,
                card_id: r.get(1)?,
                turn: r.get(2)?,
                created: r.get(3)?,
                kind: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// La partie a-t-elle déjà ses lignes `game_cards` ?
    pub fn has_cards(&self, key: &str) -> anyhow::Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM game_cards WHERE game_key = ?1)",
            params![key],
            |r| r.get(0),
        )?)
    }

    pub fn insert_plays(&self, key: &str, plays: &[Play]) -> anyhow::Result<()> {
        let mut st = self.conn.prepare(
            "INSERT INTO game_plays (game_key, mine, card_id, turn, created, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for p in plays {
            st.execute(params![key, p.mine, p.card_id, p.turn, p.created, p.kind])?;
        }
        Ok(())
    }

    /// Nombre de parties d'un deck pour lesquelles les données de mulligan existent.
    pub fn mulligan_games(&self, deck: &str) -> anyhow::Result<u32> {
        Ok(self.conn.query_row(
            "SELECT COUNT(DISTINCT game_key) FROM game_cards WHERE deck_name = ?1",
            params![deck],
            |r| r.get(0),
        )?)
    }

    pub fn count(&self) -> anyhow::Result<u32> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM games", [], |r| r.get(0))?)
    }
}

/// Copie la base dans `dir` au lancement (au plus une copie toutes les 6 heures) et ne garde
/// que les `keep` plus récentes. Renvoie le chemin de la copie créée.
pub fn backup(db: &std::path::Path, dir: &std::path::Path, keep: usize) -> anyhow::Result<Option<std::path::PathBuf>> {
    if !db.exists() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let mut existing: Vec<std::path::PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("ardoise-") && n.ends_with(".sqlite"))
                .unwrap_or(false)
        })
        .collect();
    existing.sort();
    let recent = existing
        .last()
        .and_then(|p| p.metadata().ok()?.modified().ok())
        .map(|t| t.elapsed().map(|d| d.as_secs() < 6 * 3600).unwrap_or(false))
        .unwrap_or(false);
    let mut made = None;
    if !recent {
        let name = format!("ardoise-{}.sqlite", chrono::Local::now().format("%Y-%m-%d_%H%M%S"));
        let dest = dir.join(name);
        std::fs::copy(db, &dest)?;
        existing.push(dest.clone());
        made = Some(dest);
    }
    while existing.len() > keep {
        let old = existing.remove(0);
        let _ = std::fs::remove_file(old);
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_game_cards_schema_is_migrated() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE game_cards (
                game_key TEXT NOT NULL, deck_name TEXT NOT NULL, opponent_class INTEGER NOT NULL,
                card_id TEXT NOT NULL, offered INTEGER NOT NULL, kept INTEGER NOT NULL,
                drawn INTEGER NOT NULL, played INTEGER NOT NULL, won INTEGER NOT NULL,
                PRIMARY KEY (game_key, card_id));
             CREATE INDEX game_cards_deck ON game_cards(deck_name);
             INSERT INTO game_cards VALUES ('k1', 'Vieux', 4, 'CS2_029', 1, 1, 1, 0, 1);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        assert_eq!(db.mulligan_games("Vieux").unwrap(), 1);
        let rec = GameRecord {
            key: "k2".into(),
            deck_name: "falbala".into(),
            result: "Victoire".into(),
            ..Default::default()
        };
        assert!(db.insert(&rec).unwrap());
        assert!(!db.has_cards("k2").unwrap());
        db.insert_cards(&rec, &[CardGame { card_id: "CS2_029".into(), offered: true, ..Default::default() }])
            .unwrap();
        assert!(db.has_cards("k2").unwrap());
        assert_eq!(db.mulligan_games("falbala").unwrap(), 1);
        let r: String = db
            .conn
            .query_row("SELECT result FROM game_cards WHERE game_key = 'k1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(r, "Victoire");
        // Une seconde ouverture ne refait rien.
        let db = Db::init(db.conn).unwrap();
        assert_eq!(db.mulligan_games("Vieux").unwrap(), 1);
    }

    #[test]
    fn backups_are_rotated() {
        let tmp = std::env::temp_dir().join(format!("ardoise-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("ardoise.sqlite");
        std::fs::write(&db, b"x").unwrap();
        let dir = tmp.join("sauvegardes");
        for i in 0..7 {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("ardoise-2020-01-0{i}_000000.sqlite")), b"old").unwrap();
        }
        // les vieilles copies sont anciennes (date du fichier = maintenant, mais on force une copie
        // en vidant d'abord) : on vérifie surtout la rotation
        let made = backup(&db, &dir, 5).unwrap();
        let n = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(n, 5);
        assert!(made.is_none(), "copie récente (moins de 6 h) : pas de nouvelle copie");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn repairs_swapped_games() {
        let db = Db::in_memory().unwrap();
        let rec = |key: &str, res: &str, me: &str, opp: &str, pc: i32, oc: i32| GameRecord {
            key: key.into(),
            result: res.into(),
            player_name: me.into(),
            opponent_name: opp.into(),
            player_class: pc,
            opponent_class: oc,
            went_first: true,
            ..Default::default()
        };
        db.insert(&rec("a", "Victoire", "Moi#1", "A#2", 9, 4)).unwrap();
        db.insert(&rec("b", "Défaite", "Moi#1", "B#3", 9, 5)).unwrap();
        db.insert(&rec("c", "Victoire", "C#4", "Moi#1", 6, 9)).unwrap();
        assert_eq!(db.repair_swapped().unwrap(), 1);
        let g = db.recent(10, None).unwrap().into_iter().find(|g| g.key == "c").unwrap();
        assert_eq!((g.player_name.as_str(), g.opponent_name.as_str()), ("Moi#1", "C#4"));
        assert_eq!((g.player_class, g.opponent_class, g.result.as_str(), g.went_first), (9, 6, "Défaite", false));
        assert_eq!(db.repair_swapped().unwrap(), 0);
    }

    #[test]
    fn encounters_by_account() {
        let db = Db::in_memory().unwrap();
        let rec = |key: &str, res: &str, me: &str, opp: &str| GameRecord {
            key: key.into(),
            result: res.into(),
            player_name: me.into(),
            opponent_name: opp.into(),
            ..Default::default()
        };
        db.insert(&rec("s1|10:00|111-555", "Victoire", "Moi#1", "Lui#2")).unwrap();
        // partie enregistrée à l'envers (avant la v0.9) : résultat de son point de vue
        db.insert(&rec("s1|11:00|555-111", "Victoire", "Lui#2", "Moi#1")).unwrap();
        db.insert(&rec("s1|12:00|111-5550", "Défaite", "Moi#1", "Autre#3")).unwrap();
        let e = db.encounters(555, "Moi#1", "s2|09:00|111-555").unwrap();
        assert_eq!((e.games, e.wins, e.losses), (2, 1, 1));
        assert_eq!(e.name, "Lui#2");
        assert_eq!(db.encounters(777, "Moi#1", "x").unwrap().games, 0);
    }

    #[test]
    fn insert_and_stats() {
        let db = Db::in_memory().unwrap();
        let mut g = GameRecord {
            key: "a".into(),
            deck_name: "Mage".into(),
            result: "Victoire".into(),
            opponent_class: 9,
            duration: 600,
            game_type: "GT_RANKED".into(),
            format: "FT_STANDARD".into(),
            ..Default::default()
        };
        assert!(db.insert(&g).unwrap());
        assert!(!db.insert(&g).unwrap()); // doublon ignoré
        db.insert_cards(
            &g,
            &[CardGame {
                card_id: "CS2_029".into(),
                offered: true,
                kept: true,
                drawn: true,
                played: true,
            }],
        )
        .unwrap();
        g.key = "b".into();
        g.result = "Défaite".into();
        g.duration = 0;
        db.insert(&g).unwrap();
        let s = db.stats_by_deck().unwrap();
        assert_eq!(s[0].wins, 1);
        assert_eq!(s[0].losses, 1);
        let c = db.stats_by_opponent_class(Some("Mage")).unwrap();
        assert_eq!(c[0].label, "9");
        assert_eq!(db.recent(10, None).unwrap().len(), 2);
        let sum = db.deck_summary("Mage", Some("FT_STANDARD")).unwrap();
        assert_eq!(sum.total(), 2);
        assert_eq!(sum.timed_games, 1);
        assert!((sum.avg_duration - 600.0).abs() < 0.1);
        let cs = db.card_stats("Mage", None).unwrap();
        assert_eq!(cs[0].kept.wins, 1);
        assert_eq!(db.mulligan_games("Mage").unwrap(), 1);
    }

    #[test]
    fn migrates_old_schema() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, key TEXT UNIQUE NOT NULL, played_at TEXT NOT NULL,
             mode TEXT NOT NULL, deck_name TEXT NOT NULL, deck_code TEXT NOT NULL, player_name TEXT NOT NULL,
             player_class INTEGER NOT NULL, opponent_name TEXT NOT NULL, opponent_class INTEGER NOT NULL,
             result TEXT NOT NULL, went_first INTEGER NOT NULL, turns INTEGER NOT NULL, opponent_cards TEXT NOT NULL);
             INSERT INTO games VALUES (1,'k','2026-01-01','Classé','D','',
             'p',4,'o',9,'Victoire',1,8,'[]');",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let r = db.recent(5, None).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].duration, 0);
    }
}

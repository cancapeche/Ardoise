//! Format « deckstring » (codes de deck copiables depuis le jeu).
//!
//! Structure (base64 standard) :
//!   0x00 | varint version(=1) | varint format
//!   varint nb_héros, [varint dbf]*
//!   varint nb_x1, [dbf]* | varint nb_x2, [dbf]* | varint nb_xn, [dbf, count]*
//!   (optionnel) 0x01 + sideboards : nb_x1 [dbf, owner]* | nb_x2 [dbf, owner]* | nb_xn [dbf, count, owner]*

use base64::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckCode {
    pub format: u32,
    pub heroes: Vec<u32>,
    /// (dbf, quantité)
    pub cards: Vec<(u32, u32)>,
    /// (dbf, quantité, dbf du propriétaire)
    pub sideboards: Vec<(u32, u32, u32)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DeckError {
    Base64,
    Header,
    Version(u64),
    Eof,
}

impl std::fmt::Display for DeckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeckError::Base64 => write!(f, "code de deck invalide (base64)"),
            DeckError::Header => write!(f, "code de deck invalide (en-tête)"),
            DeckError::Version(v) => write!(f, "version de code de deck non supportée ({v})"),
            DeckError::Eof => write!(f, "code de deck tronqué"),
        }
    }
}
impl std::error::Error for DeckError {}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl Rd<'_> {
    fn byte(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }
    fn varint(&mut self) -> Result<u32, DeckError> {
        let mut shift = 0u32;
        let mut out: u64 = 0;
        loop {
            let c = self.byte().ok_or(DeckError::Eof)?;
            out |= ((c & 0x7f) as u64) << shift;
            shift += 7;
            if c & 0x80 == 0 || shift > 35 {
                break;
            }
        }
        Ok(out as u32)
    }
}

fn write_varint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            out.push(b | 0x80);
        } else {
            out.push(b);
            break;
        }
    }
}

impl DeckCode {
    /// Décode un code de deck. Accepte aussi un bloc copié depuis le jeu
    /// (lignes `### Nom`, `# ...`) : la première ligne qui n'est pas un commentaire est utilisée.
    pub fn parse(input: &str) -> Result<Self, DeckError> {
        let code = input
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("");
        let raw = base64::engine::general_purpose::STANDARD
            .decode(code)
            .map_err(|_| DeckError::Base64)?;
        let mut r = Rd { b: &raw, p: 0 };
        if r.byte() != Some(0) {
            return Err(DeckError::Header);
        }
        let version = r.varint()?;
        if version != 1 {
            return Err(DeckError::Version(version as u64));
        }
        let format = r.varint()?;
        let mut heroes = Vec::new();
        for _ in 0..r.varint()? {
            heroes.push(r.varint()?);
        }
        let mut cards = Vec::new();
        for _ in 0..r.varint()? {
            cards.push((r.varint()?, 1));
        }
        for _ in 0..r.varint()? {
            cards.push((r.varint()?, 2));
        }
        for _ in 0..r.varint()? {
            let id = r.varint()?;
            cards.push((id, r.varint()?));
        }
        cards.sort();
        let mut sideboards = Vec::new();
        if r.byte() == Some(1) {
            for _ in 0..r.varint()? {
                let id = r.varint()?;
                sideboards.push((id, 1, r.varint()?));
            }
            for _ in 0..r.varint()? {
                let id = r.varint()?;
                sideboards.push((id, 2, r.varint()?));
            }
            for _ in 0..r.varint()? {
                let id = r.varint()?;
                let n = r.varint()?;
                sideboards.push((id, n, r.varint()?));
            }
        }
        Ok(Self {
            format,
            heroes,
            cards,
            sideboards,
        })
    }

    pub fn encode(&self) -> String {
        let mut out = vec![0u8];
        write_varint(&mut out, 1);
        write_varint(&mut out, self.format);
        write_varint(&mut out, self.heroes.len() as u32);
        for &h in &self.heroes {
            write_varint(&mut out, h);
        }
        let mut sorted = self.cards.clone();
        sorted.sort();
        for bucket in [1u32, 2, 0] {
            let sel: Vec<_> = sorted
                .iter()
                .filter(|(_, n)| if bucket == 0 { *n > 2 } else { *n == bucket })
                .collect();
            write_varint(&mut out, sel.len() as u32);
            for (id, n) in sel {
                write_varint(&mut out, *id);
                if bucket == 0 {
                    write_varint(&mut out, *n);
                }
            }
        }
        if self.sideboards.is_empty() {
            out.push(0);
        } else {
            out.push(1);
            for bucket in [1u32, 2, 0] {
                let sel: Vec<_> = self
                    .sideboards
                    .iter()
                    .filter(|(_, n, _)| if bucket == 0 { *n > 2 } else { *n == bucket })
                    .collect();
                write_varint(&mut out, sel.len() as u32);
                for (id, n, owner) in sel {
                    write_varint(&mut out, *id);
                    if bucket == 0 {
                        write_varint(&mut out, *n);
                    }
                    write_varint(&mut out, *owner);
                }
            }
        }
        base64::engine::general_purpose::STANDARD.encode(out)
    }

    pub fn total_cards(&self) -> u32 {
        self.cards.iter().map(|c| c.1).sum()
    }

    pub fn format_name(&self) -> &'static str {
        match self.format {
            1 => "Libre",
            2 => "Standard",
            3 => "Classique",
            4 => "Twist",
            _ => "?",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let d = DeckCode {
            format: 2,
            heroes: vec![7],
            cards: vec![(1, 2), (300, 1), (70000, 2), (5, 3)],
            sideboards: vec![],
        };
        let s = d.encode();
        let back = DeckCode::parse(&s).unwrap();
        let mut expect = d.cards.clone();
        expect.sort();
        assert_eq!(back.cards, expect);
        assert_eq!(back.heroes, vec![7]);
        assert_eq!(back.format, 2);
        assert_eq!(back.total_cards(), 8);
    }

    #[test]
    fn game_block_with_comments() {
        let d = DeckCode {
            format: 2,
            heroes: vec![274],
            cards: vec![(64, 2)],
            sideboards: vec![],
        };
        let block = format!(
            "### Mon deck\n# Classe : Druide\n#\n{}\n#\n# Pour utiliser ce deck...",
            d.encode()
        );
        assert_eq!(DeckCode::parse(&block).unwrap().cards, vec![(64, 2)]);
    }

    #[test]
    fn sideboard_roundtrip() {
        let d = DeckCode {
            format: 1,
            heroes: vec![7],
            cards: vec![(90749, 1)],
            sideboards: vec![(1001, 1, 90749), (1002, 2, 90749)],
        };
        let back = DeckCode::parse(&d.encode()).unwrap();
        assert_eq!(back.sideboards.len(), 2);
    }

    #[test]
    fn invalid() {
        assert_eq!(DeckCode::parse("pas un code"), Err(DeckError::Base64));
    }
}

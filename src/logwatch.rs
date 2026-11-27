//! Lecture en continu des journaux du client.
//!
//! Depuis 2022 environ, le client crée à chaque lancement un sous-dossier
//! `Logs/Hearthstone_AAAA_MM_JJ_HH_MM_SS/` contenant `Power.log`, `Decks.log`, etc.
//! On suit le plus récent, on lit les octets ajoutés depuis la dernière lecture
//! (comme un `tail -f`) et on envoie les lignes complètes au thread de l'interface.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Power,
    Decks,
}

#[derive(Debug)]
pub enum LogMsg {
    /// Nouveau dossier de session détecté (relance du jeu).
    Session(String),
    Lines(LogKind, Vec<String>),
}

struct Tail {
    kind: LogKind,
    file: &'static str,
    offset: u64,
    partial: Vec<u8>,
}

impl Tail {
    fn new(kind: LogKind, file: &'static str) -> Self {
        Self {
            kind,
            file,
            offset: 0,
            partial: Vec::new(),
        }
    }

    fn read(&mut self, dir: &Path) -> Vec<String> {
        let path = dir.join(self.file);
        let Ok(mut f) = File::open(&path) else {
            return Vec::new();
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            // fichier recréé / tronqué
            self.offset = 0;
            self.partial.clear();
        }
        if len == self.offset {
            return Vec::new();
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::with_capacity((len - self.offset) as usize);
        if f.take(len - self.offset).read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        self.offset += buf.len() as u64;
        self.partial.extend_from_slice(&buf);
        let mut lines = Vec::new();
        let mut start = 0;
        for i in 0..self.partial.len() {
            if self.partial[i] == b'\n' {
                lines.push(
                    String::from_utf8_lossy(&self.partial[start..i])
                        .trim_end_matches('\r')
                        .to_string(),
                );
                start = i + 1;
            }
        }
        self.partial.drain(..start);
        lines
    }
}

/// Dossier de journaux actif : le sous-dossier `Hearthstone_*` le plus récent, sinon `Logs/` lui-même.
pub fn active_log_dir(logs_root: &Path) -> Option<PathBuf> {
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(logs_root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("Hearthstone_"))
                    .unwrap_or(false)
        })
        .collect();
    subdirs.sort();
    subdirs.pop().or_else(|| {
        logs_root
            .join("Power.log")
            .exists()
            .then(|| logs_root.to_path_buf())
    })
}

pub struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn spawn(logs_root: PathBuf, tx: Sender<LogMsg>, wake: impl Fn() + Send + 'static) -> Watcher {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::Builder::new()
        .name("ardoise-logs".into())
        .spawn(move || {
            let mut current: Option<PathBuf> = None;
            let mut tails = [
                Tail::new(LogKind::Power, "Power.log"),
                Tail::new(LogKind::Decks, "Decks.log"),
            ];
            let mut tick = 0u32;
            while !stop2.load(Ordering::Relaxed) {
                // On revérifie le dossier actif toutes les ~2 s.
                if tick % 20 == 0 {
                    let dir = active_log_dir(&logs_root);
                    if dir != current {
                        current = dir;
                        tails = [
                            Tail::new(LogKind::Power, "Power.log"),
                            Tail::new(LogKind::Decks, "Decks.log"),
                        ];
                        let name = current
                            .as_ref()
                            .and_then(|d| d.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if tx.send(LogMsg::Session(name)).is_err() {
                            return;
                        }
                    }
                }
                tick = tick.wrapping_add(1);
                if let Some(dir) = &current {
                    let mut any = false;
                    for t in tails.iter_mut() {
                        let lines = t.read(dir);
                        if !lines.is_empty() {
                            any = true;
                            if tx.send(LogMsg::Lines(t.kind, lines)).is_err() {
                                return;
                            }
                        }
                    }
                    if any {
                        wake();
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })
        .expect("thread de lecture des journaux");
    Watcher { stop }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn tail_reads_increments() {
        let dir = std::env::temp_dir().join(format!("ardoise-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("Power.log");
        std::fs::write(&p, "ligne 1\nligne 2\npartiel").unwrap();
        let mut t = Tail::new(LogKind::Power, "Power.log");
        assert_eq!(t.read(&dir), vec!["ligne 1", "ligne 2"]);
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        write!(f, "le\r\nligne 4\n").unwrap();
        assert_eq!(t.read(&dir), vec!["partielle", "ligne 4"]);
        std::fs::write(&p, "nouveau\n").unwrap();
        assert_eq!(t.read(&dir), vec!["nouveau"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

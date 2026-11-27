//! Configuration côté jeu : activation des journaux (`log.config`) et emplacement d'installation.
//!
//! Le client ne journalise que les catégories listées dans
//! `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config`. Il faut relancer le jeu après modification.

use std::path::{Path, PathBuf};

/// Catégories nécessaires : (nom, verbeux)
const REQUIRED: &[(&str, bool)] = &[
    ("Power", true),
    ("Decks", false),
    ("LoadingScreen", false),
    ("Arena", false),
];

pub fn log_config_path() -> Option<PathBuf> {
    // Sous Windows : %LOCALAPPDATA%\Blizzard\Hearthstone ; macOS : ~/Library/Preferences/Blizzard/Hearthstone
    if cfg!(target_os = "macos") {
        return dirs::home_dir()
            .map(|h| h.join("Library/Preferences/Blizzard/Hearthstone/log.config"));
    }
    dirs::data_local_dir().map(|d| d.join("Blizzard").join("Hearthstone").join("log.config"))
}

#[derive(Debug, Default, Clone)]
struct Section {
    name: String,
    entries: Vec<(String, String)>,
}

fn parse(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            out.push(Section {
                name: l[1..l.len() - 1].to_string(),
                entries: Vec::new(),
            });
        } else if let Some((k, v)) = l.split_once('=') {
            if let Some(s) = out.last_mut() {
                s.entries.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

fn set(s: &mut Section, k: &str, v: &str) -> bool {
    match s
        .entries
        .iter_mut()
        .find(|(key, _)| key.eq_ignore_ascii_case(k))
    {
        Some((_, val)) if val.eq_ignore_ascii_case(v) => false,
        Some((_, val)) => {
            *val = v.to_string();
            true
        }
        None => {
            s.entries.push((k.to_string(), v.to_string()));
            true
        }
    }
}

/// Renvoie le nouveau contenu de log.config et indique s'il a changé.
pub fn updated_log_config(existing: &str) -> (String, bool) {
    let mut sections = parse(existing);
    let mut changed = false;
    for (name, verbose) in REQUIRED {
        let idx = match sections.iter().position(|s| s.name == *name) {
            Some(i) => i,
            None => {
                sections.push(Section {
                    name: name.to_string(),
                    entries: Vec::new(),
                });
                changed = true;
                sections.len() - 1
            }
        };
        let s = &mut sections[idx];
        changed |= set(s, "LogLevel", "1");
        changed |= set(s, "FilePrinting", "true");
        if *verbose {
            changed |= set(s, "Verbose", "true");
        }
    }
    let mut out = String::new();
    for s in &sections {
        out.push_str(&format!("[{}]\r\n", s.name));
        for (k, v) in &s.entries {
            out.push_str(&format!("{k}={v}\r\n"));
        }
    }
    (out, changed)
}

/// Met à jour log.config. Renvoie `Ok(true)` si le fichier a été modifié (relancer le jeu).
pub fn ensure_log_config() -> std::io::Result<bool> {
    let Some(path) = log_config_path() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "dossier LOCALAPPDATA introuvable",
        ));
    };
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let (text, changed) = updated_log_config(&existing);
    if changed {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&path, text)?;
    }
    Ok(changed)
}

fn looks_like_install(p: &Path) -> bool {
    p.join("Hearthstone.exe").exists()
        || p.join("Hearthstone.app").exists()
        || p.join("Logs").is_dir()
}

/// Cherche le dossier d'installation du jeu.
pub fn find_install_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // Entrée de désinstallation écrite par le lanceur.
        use std::os::windows::process::CommandExt;
        for key in [
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Hearthstone",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Hearthstone",
        ] {
            if let Ok(out) = std::process::Command::new("reg")
                .args(["query", key, "/v", "InstallLocation"])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .output()
            {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(line) = s.lines().find(|l| l.contains("InstallLocation")) {
                    if let Some(i) = line.find("REG_SZ") {
                        let p = PathBuf::from(line[i + 6..].trim());
                        if looks_like_install(&p) {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    let candidates = [
        r"C:\Program Files (x86)\Hearthstone",
        r"C:\Program Files\Hearthstone",
        r"D:\Program Files (x86)\Hearthstone",
        r"D:\Hearthstone",
        r"E:\Hearthstone",
        "/Applications/Hearthstone",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| looks_like_install(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_sections() {
        let (t, changed) = updated_log_config("");
        assert!(changed);
        assert!(t.contains("[Power]\r\nLogLevel=1\r\nFilePrinting=true\r\nVerbose=true"));
        assert!(t.contains("[Decks]"));
        let (_, again) = updated_log_config(&t);
        assert!(!again);
    }

    #[test]
    fn keeps_other_sections() {
        let (t, _) =
            updated_log_config("[Net]\nLogLevel=1\n[Power]\nLogLevel=1\nFilePrinting=false\n");
        assert!(t.contains("[Net]"));
        assert!(t.contains("FilePrinting=true"));
    }
}

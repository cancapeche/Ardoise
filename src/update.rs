//! Mise à jour en un clic : cherche un installateur `Ardoise-Setup-X.Y.Z.exe` plus récent que la
//! version en cours dans un dossier local (par défaut `Téléchargements\ardoise\dist`). Rien n'est
//! téléchargé : Ardoise reste 100 % local.

use std::path::{Path, PathBuf};

/// Version « 0.12.3 » -> (0, 12, 3).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

/// Version d'un nom de fichier `Ardoise-Setup-0.12.0.exe`.
pub fn installer_version(name: &str) -> Option<(u32, u32, u32)> {
    let v = name.strip_prefix("Ardoise-Setup-")?.strip_suffix(".exe")?;
    parse_version(v)
}

/// Dossier surveillé par défaut.
pub fn default_dir() -> Option<PathBuf> {
    dirs::download_dir().map(|d| d.join("ardoise").join("dist"))
}

/// Installateur le plus récent du dossier, s'il est plus récent que `current`.
pub fn newer_installer(dir: &Path, current: &str) -> Option<(String, PathBuf)> {
    let cur = parse_version(current)?;
    let mut best: Option<((u32, u32, u32), PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(v) = installer_version(&name) {
            if v > cur && best.as_ref().map(|b| v > b.0).unwrap_or(true) {
                best = Some((v, e.path()));
            }
        }
    }
    best.map(|(v, p)| (format!("{}.{}.{}", v.0, v.1, v.2), p))
}

/// Lance l'installateur (l'appelant ferme ensuite Ardoise).
pub fn launch(path: &Path) -> std::io::Result<()> {
    std::process::Command::new(path).spawn().map(|_| ())
}

/// Lance l'installateur sans fenêtre (`/S`) : il remplace Ardoise puis le relance.
pub fn launch_silent(path: &Path) -> std::io::Result<()> {
    std::process::Command::new(path).arg("/S").spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(installer_version("Ardoise-Setup-0.12.0.exe"), Some((0, 12, 0)));
        assert_eq!(installer_version("autre.exe"), None);
        assert!(parse_version("0.12.0") > parse_version("0.9.2"));
        let dir = std::env::temp_dir().join(format!("ardoise-maj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["Ardoise-Setup-0.9.0.exe", "Ardoise-Setup-0.12.1.exe", "Ardoise-Setup-0.10.0.exe"] {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        let (v, _) = newer_installer(&dir, "0.11.0").unwrap();
        assert_eq!(v, "0.12.1");
        assert!(newer_installer(&dir, "0.12.1").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

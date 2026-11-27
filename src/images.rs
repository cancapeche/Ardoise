//! Images des cartes : bandeaux (pour les lignes du deck) et cartes complètes (aperçu au survol).
//!
//! Téléchargées une seule fois depuis la banque d'images communautaire HearthstoneJSON,
//! puis lues depuis le cache local (`%APPDATA%\Ardoise\cache`). Le téléchargement se fait dans
//! un fil d'exécution séparé ; l'interface récupère les images décodées avec [`ImageStore::poll`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use crate::cards::Lang;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Bandeau horizontal de la carte.
    Tile,
    /// Carte complète.
    Render(Lang),
}

pub type Key = (Kind, String);

/// Image décodée (RGBA 8 bits).
pub struct Decoded {
    pub key: Key,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pending,
    Ready,
    Failed,
}

pub struct ImageStore {
    tx: Sender<Key>,
    rx: Receiver<Result<Decoded, Key>>,
    states: HashMap<Key, State>,
    pub loaded: usize,
    pub failed: usize,
}

fn cache_dir() -> Option<PathBuf> {
    crate::settings::data_dir().map(|d| d.join("cache"))
}

fn url_and_path(key: &Key) -> (String, Option<PathBuf>) {
    let id = &key.1;
    match &key.0 {
        Kind::Tile => (
            format!("https://art.hearthstonejson.com/v1/tiles/{id}.png"),
            cache_dir().map(|d| d.join("tiles").join(format!("{id}.png"))),
        ),
        Kind::Render(lang) => {
            let loc = if *lang == Lang::Fr { "frFR" } else { "enUS" };
            (
                format!("https://art.hearthstonejson.com/v1/render/latest/{loc}/256x/{id}.png"),
                cache_dir().map(|d| d.join(loc).join(format!("{id}.png"))),
            )
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn load(key: &Key) -> anyhow::Result<Decoded> {
    let (url, path) = url_and_path(key);
    let bytes = match path.as_ref().and_then(|p| std::fs::read(p).ok()) {
        Some(b) => b,
        None => {
            let resp = ureq::get(&url)
                .timeout(std::time::Duration::from_secs(15))
                .call()?;
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut resp.into_reader().take(4_000_000), &mut b)?;
            if let Some(p) = &path {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(p, &b);
            }
            b
        }
    };
    let img = image::load_from_memory(&bytes)?.to_rgba8();
    Ok(Decoded {
        key: key.clone(),
        width: img.width() as usize,
        height: img.height() as usize,
        rgba: img.into_raw(),
    })
}

use std::io::Read as _;

impl ImageStore {
    /// `wake` est appelé à chaque image prête (pour redessiner l'interface).
    pub fn new(wake: impl Fn() + Send + Clone + 'static) -> Self {
        let (tx, req_rx) = channel::<Key>();
        let (res_tx, rx) = channel();
        let req_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for _ in 0..2 {
            let req_rx = req_rx.clone();
            let res_tx = res_tx.clone();
            let wake = wake.clone();
            std::thread::spawn(move || loop {
                let key = match req_rx.lock() {
                    Ok(r) => match r.recv() {
                        Ok(k) => k,
                        Err(_) => return,
                    },
                    Err(_) => return,
                };
                let out = load(&key).map_err(|_| key);
                if res_tx.send(out).is_err() {
                    return;
                }
                wake();
            });
        }
        Self {
            tx,
            rx,
            states: HashMap::new(),
            loaded: 0,
            failed: 0,
        }
    }

    /// Demande une image (sans effet si déjà demandée).
    pub fn request(&mut self, kind: Kind, id: &str) -> State {
        let key = (kind, id.to_string());
        if let Some(s) = self.states.get(&key) {
            return *s;
        }
        if !valid_id(id) {
            self.states.insert(key, State::Failed);
            return State::Failed;
        }
        self.states.insert(key.clone(), State::Pending);
        let _ = self.tx.send(key);
        State::Pending
    }

    /// Images prêtes depuis le dernier appel.
    pub fn poll(&mut self) -> Vec<Decoded> {
        let mut out = Vec::new();
        while let Ok(r) = self.rx.try_recv() {
            match r {
                Ok(d) => {
                    self.states.insert(d.key.clone(), State::Ready);
                    self.loaded += 1;
                    out.push(d);
                }
                Err(k) => {
                    self.states.insert(k, State::Failed);
                    self.failed += 1;
                }
            }
        }
        out
    }
}

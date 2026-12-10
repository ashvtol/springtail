//! Favourite hosts, apps and services (R-MON-09), persisted as JSON.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Favourite {
    /// App key (signing ID or path).
    App(String),
    /// Host name or IP as shown.
    Host(String),
    /// Service name, e.g. "https".
    Service(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Favourites {
    items: BTreeSet<Favourite>,
}

impl Favourites {
    pub fn contains(&self, f: &Favourite) -> bool {
        self.items.contains(f)
    }

    /// Adds or removes. Returns true when `f` is now a favourite.
    pub fn toggle(&mut self, f: Favourite) -> bool {
        if self.items.remove(&f) {
            false
        } else {
            self.items.insert(f);
            true
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Favourite> {
        self.items.iter()
    }
}

/// Where favourites live on disk.
#[derive(Debug, Clone)]
pub struct FavouritesFile(pub PathBuf);

impl FavouritesFile {
    /// `~/Library/Application Support/Springtail/favourites.json` on macOS.
    pub fn default_location() -> Option<Self> {
        let home = std::env::var_os("HOME")?;
        Some(Self(Path::new(&home).join(
            "Library/Application Support/Springtail/favourites.json",
        )))
    }

    pub fn load(&self) -> Favourites {
        std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, favs: &Favourites) -> std::io::Result<()> {
        if let Some(dir) = self.0.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(favs).map_err(std::io::Error::other)?;
        std::fs::write(&self.0, text)
    }
}

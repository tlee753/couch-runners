//! Your settings and the game in progress, kept as JSON.

use crate::game::Game;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub name: String,
    pub color: usize,
    pub opponents: usize,
    pub dark: bool,
    pub speed: usize,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { name: String::new(), color: 4, opponents: 3, dark: true, speed: 1 }
    }
}

#[derive(Deserialize)]
struct Loaded {
    prefs: Prefs,
    game: Option<Game>,
}

#[derive(Serialize)]
struct Saved<'a> {
    prefs: &'a Prefs,
    game: Option<&'a Game>,
}

/// `SAVE_FILE`, or the usual place for app data.
pub fn path() -> PathBuf {
    std::env::var_os("SAVE_FILE").map(PathBuf::from).unwrap_or_else(|| {
        dirs::data_dir().unwrap_or_else(|| ".".into()).join("couch-runners-iced").join("save.json")
    })
}

pub fn load(path: &Path) -> (Prefs, Option<Game>) {
    let Ok(text) = std::fs::read_to_string(path) else { return Default::default() };
    match serde_json::from_str::<Loaded>(&text) {
        Ok(s) => (s.prefs, s.game),
        Err(e) => {
            // Keep the unreadable file instead of overwriting it.
            let bad = path.with_extension("json.bad");
            let _ = std::fs::rename(path, &bad);
            eprintln!("Couldn't read {} ({e}); moved it to {}.", path.display(), bad.display());
            Default::default()
        }
    }
}

/// Write to a temp file then rename, so a crash mid-write can't corrupt the save.
pub fn store(path: &Path, prefs: &Prefs, game: Option<&Game>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(&Saved { prefs, game })?)?;
    std::fs::rename(&tmp, path)
}

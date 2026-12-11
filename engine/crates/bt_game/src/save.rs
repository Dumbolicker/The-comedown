//! Saving: the profile (records, feats, the chrome bank, outfits, daily challenges, the tutorial) and the settings, as
//! JSON in a file on desktop or in the browser's local storage. A missing or damaged save starts fresh.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const PROFILE_KEY: &str = "bte_profile";
pub const SETTINGS_KEY: &str = "bte_settings";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outfit {
    /// Index into the colour palettes in `draw::SHIRTS` etc.
    pub shirt: usize,
    pub pants: usize,
    pub skin: usize,
    /// An unlockable item by id, or empty.
    pub item: String,
}

impl Default for Outfit {
    fn default() -> Self {
        Self { shirt: 0, pants: 0, skin: 1, item: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Daily {
    /// Days since 1970 these challenges are for.
    pub day: i64,
    pub progress: [u32; 3],
    pub done: [bool; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub runs: u32,
    pub best_time: f32,
    pub best_chaos: u64,
    pub total_time: f32,
    pub total_chaos: u64,
    pub total_people: u32,
    pub total_stashes: u32,
    pub total_dollas: u64,
    pub feats: BTreeSet<String>,
    /// Dollas carried between runs.
    pub chrome: u32,
    pub outfit: Outfit,
    pub daily: Daily,
    pub streak: u32,
    pub streak_day: i64,
    pub tutorial_done: bool,
    /// The tutorial step to pick up at next run, and the steps already shown done (a bit each).
    pub tutorial_step: usize,
    pub tutorial_seen: u8,
    /// Play time since the last break reminder, seconds.
    pub since_break: f32,
}

pub trait Store {
    fn load(&self, key: &str) -> Option<String>;
    fn save(&mut self, key: &str, value: &str) -> Result<(), String>;
}

/// In memory, for tests.
#[derive(Default)]
pub struct MemStore(pub std::collections::HashMap<String, String>);

impl Store for MemStore {
    fn load(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn save(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
}

/// Files in the user's data folder.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileStore {
    pub dir: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileStore {
    /// `%APPDATA%\BorrowedTimeEngine` on Windows, `~/Library/Application Support/BorrowedTimeEngine` on macOS,
    /// `$XDG_DATA_HOME/borrowed-time-engine` (or `~/.local/share/...`) elsewhere.
    pub fn default_dir() -> std::path::PathBuf {
        let env = |k: &str| std::env::var_os(k).map(std::path::PathBuf::from);
        if cfg!(windows) {
            env("APPDATA").unwrap_or_else(|| ".".into()).join("BorrowedTimeEngine")
        } else if cfg!(target_os = "macos") {
            env("HOME").unwrap_or_else(|| ".".into()).join("Library/Application Support/BorrowedTimeEngine")
        } else {
            env("XDG_DATA_HOME").unwrap_or_else(|| env("HOME").unwrap_or_else(|| ".".into()).join(".local/share")).join("borrowed-time-engine")
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Store for FileStore {
    fn load(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(format!("{key}.json"))).ok()
    }
    fn save(&mut self, key: &str, value: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        // write then rename, so a crash mid-write can't leave half a file
        let tmp = self.dir.join(format!("{key}.json.tmp"));
        std::fs::write(&tmp, value).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.dir.join(format!("{key}.json"))).map_err(|e| e.to_string())
    }
}

/// The browser's local storage. Every access is guarded: private windows and blocked storage just don't save.
#[cfg(target_arch = "wasm32")]
pub struct WebStore;

#[cfg(target_arch = "wasm32")]
impl Store for WebStore {
    fn load(&self, key: &str) -> Option<String> {
        web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
    }
    fn save(&mut self, key: &str, value: &str) -> Result<(), String> {
        let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).ok_or("no local storage")?;
        storage.set_item(key, value).map_err(|_| "storage refused the write".to_string())
    }
}

pub fn load_json<T: for<'de> Deserialize<'de> + Default>(store: &dyn Store, key: &str) -> T {
    store.load(key).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_json<T: Serialize>(store: &mut dyn Store, key: &str, value: &T) -> Result<(), String> {
    let s = serde_json::to_string(value).map_err(|e| e.to_string())?;
    store.save(key, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn round_trip_and_damaged_saves() {
        let mut store = MemStore::default();
        let mut p = Profile { runs: 3, best_time: 181.5, chrome: 120, ..Default::default() };
        p.feats.insert("bowling_night".into());
        save_json(&mut store, PROFILE_KEY, &p).unwrap();
        let back: Profile = load_json(&store, PROFILE_KEY);
        assert_eq!(back, p);
        store.save(PROFILE_KEY, "{not json").unwrap();
        let fresh: Profile = load_json(&store, PROFILE_KEY);
        assert_eq!(fresh, Profile::default());
        let s: Settings = load_json(&store, SETTINGS_KEY);
        assert_eq!(s, Settings::default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_store_writes_atomically() {
        let dir = std::env::temp_dir().join(format!("bte-save-test-{}", std::process::id()));
        let mut fs = FileStore { dir: dir.clone() };
        fs.save("x", "{\"a\":1}").unwrap();
        assert_eq!(fs.load("x").as_deref(), Some("{\"a\":1}"));
        assert!(!dir.join("x.json.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}

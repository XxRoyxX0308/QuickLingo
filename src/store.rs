//! Remembers the choices for the next start.

use crate::lang::Language;
use crate::model::Model;
use crate::shortcut::Shortcut;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// `None` until there is a choice. Then it depends on the computer.
    pub model: Option<Model>,
    /// Held to look up the word under the mouse.
    pub word: Shortcut,
    /// Pressed to choose a passage.
    pub passage: Shortcut,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: Language::default(),
            model: None,
            word: Shortcut::alt('Q'),
            passage: Shortcut::alt('W'),
        }
    }
}

/// A small JSON file.
pub struct Store {
    file: PathBuf,
}

impl Store {
    pub fn new(folder: PathBuf) -> Store {
        Store {
            file: folder.join("settings.json"),
        }
    }

    pub fn default_folder() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("QuickLingo"))
    }

    pub fn load(&self) -> Settings {
        let bytes = std::fs::read(&self.file).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    /// Writes to a second file first, so a crash halfway never damages the saved one.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let temp = self.file.with_extension("tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(settings)?)?;
        std::fs::rename(temp, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back() {
        let folder = std::env::temp_dir().join(format!("quicklingo-store-{}", std::process::id()));
        let store = Store::new(folder.clone());
        assert_eq!(store.load(), Settings::default());
        let settings = Settings {
            language: "ja".to_owned().into(),
            model: Some(Model::Light),
            passage: Shortcut::alt('E'),
            ..Settings::default()
        };
        store.save(&settings).unwrap();
        assert_eq!(store.load(), settings);
        // Settings from other versions can lack something, or be broken.
        std::fs::write(folder.join("settings.json"), r#"{"language": "fr"}"#).unwrap();
        assert_eq!(store.load().language.name(), "French");
        assert_eq!(store.load().word, Shortcut::alt('Q'));
        std::fs::write(folder.join("settings.json"), "{").unwrap();
        assert_eq!(store.load(), Settings::default());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

//! User settings, stored as JSON in `%LOCALAPPDATA%\ShredForge\settings.json`.

use crate::core::Verify;
use crate::method::{Method, DEFAULT_METHOD};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Id of the default algorithm (`random`, `dod`, `gutmann`, ..., or `custom`).
    pub method: String,
    /// The passes of the custom method, comma separated.
    pub custom_passes: String,
    /// Read files back after the last pass.
    pub verify_files: bool,
    /// How whole volumes and disks are verified.
    pub verify_devices: Verify,
    /// How many times names are replaced before deletion.
    pub rename_rounds: u8,
    /// Ask to type SHRED before jobs with folders or many files.
    pub typed_confirmation: bool,
    /// Also fill the file table with tiny files when wiping free space.
    pub small_files: bool,
    /// Save an HTML copy of every report next to the text one.
    pub html_reports: bool,
    /// The first-run explanation has been read.
    pub welcomed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::Dark,
            method: DEFAULT_METHOD.into(),
            custom_passes: "random, zeros".into(),
            verify_files: false,
            verify_devices: Verify::Sample,
            rename_rounds: 3,
            typed_confirmation: true,
            small_files: true,
            html_reports: true,
            welcomed: false,
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        let mut s: Settings = std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.rename_rounds = s.rename_rounds.min(10);
        s
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        if crate::core::is_demo() {
            return Err("Demo mode: settings are not saved.".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("settings.json"), json)
            .map_err(|e| format!("Could not save settings: {e}"))
    }

    /// The default method; falls back to one random pass if the stored choice
    /// is not usable (for example a custom list that no longer parses).
    pub fn default_method(&self) -> Method {
        Method::resolve(&self.method, &self.custom_passes)
            .or_else(|_| Method::resolve(DEFAULT_METHOD, ""))
            .expect("the built-in default exists")
    }

    /// Every method on offer: the built-in ones, then the custom one if valid.
    pub fn methods(&self) -> Vec<Method> {
        let mut all = Method::builtin();
        if let Ok(custom) = Method::custom(&self.custom_passes) {
            all.push(custom);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tolerant_loading() {
        let dir =
            std::env::temp_dir().join(format!("shredforge-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Settings::load(&dir), Settings::default());
        let s = Settings {
            theme: ThemeChoice::Light,
            method: "dod-ece".into(),
            verify_files: true,
            ..Default::default()
        };
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), s);
        std::fs::write(
            dir.join("settings.json"),
            r#"{"theme":"System","rename_rounds":200,"future":1}"#,
        )
        .unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.theme, ThemeChoice::System);
        assert_eq!(loaded.rename_rounds, 10);
        assert_eq!(loaded.method, "random");
        std::fs::write(dir.join("settings.json"), "{{{").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn defaults_are_the_safe_ones() {
        let s = Settings::default();
        assert_eq!(s.default_method().id, "random");
        assert!(s.typed_confirmation && !s.welcomed);
        assert_eq!(s.methods().len(), 17);
        let broken = Settings {
            method: "custom".into(),
            custom_passes: "nonsense".into(),
            ..Default::default()
        };
        assert_eq!(broken.default_method().id, "random");
        assert_eq!(broken.methods().len(), 16);
    }
}

//! Application preferences (Settings > General): kept per user, not per project.

use crate::platform::store;
use serde::{Deserialize, Serialize};

const KEY: &str = "prefs";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The chosen theme's id (`theme::library`).
    #[serde(deserialize_with = "theme_id")]
    pub theme: String,
    /// Minutes between timed backups of changed projects (`<project>.bak`); 0 turns them off.
    pub backup_minutes: f64,
    /// Allow several Project Reports windows at once (otherwise reopening replaces the window).
    pub multiple_project_reports: bool,
    /// Pop-up tips on node editing screens.
    pub show_tips: bool,
    /// Open the Messages window when a calculation produces new hints, warnings or errors.
    pub show_messages: bool,
    /// Folder holding rainfall library files (.hcr, .huh, .hci, *-Rain.txt); desktop only.
    pub rainfall_folder: String,
    /// Save changed projects to their own files automatically (desktop; projects that have
    /// been saved once).
    pub autosave: bool,
    /// Minutes between automatic saves.
    pub autosave_minutes: f64,
    /// Ask GitHub at startup whether a newer release is out (desktop).
    pub check_updates: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: crate::theme::library::DEFAULT.to_string(),
            backup_minutes: 5.0,
            multiple_project_reports: false,
            show_tips: true,
            show_messages: true,
            rainfall_folder: String::new(),
            autosave: false,
            autosave_minutes: 2.0,
            check_updates: true,
        }
    }
}

/// A theme id; earlier versions saved the four built-in themes by these names.
fn theme_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    Ok(match id.as_str() {
        "Classic" => "classic".into(),
        "Modern" => "modern".into(),
        "ModernDark" => "modern-dark".into(),
        "Glass" => "glass".into(),
        _ => id,
    })
}

impl Prefs {
    /// Saved preferences, or the defaults when none are stored or they cannot be read.
    pub fn load() -> Self {
        store::read(KEY).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            store::write(KEY, &t);
        }
    }

    /// Seconds between backups, or None when backups are off.
    pub fn backup_interval(&self) -> Option<f64> {
        (self.backup_minutes.is_finite() && self.backup_minutes > 0.0).then_some(self.backup_minutes * 60.0)
    }

    /// Seconds between automatic saves, or None when autosave is off (always off in the
    /// browser, where projects are files the user downloads).
    pub fn autosave_interval(&self) -> Option<f64> {
        (cfg!(not(target_arch = "wasm32")) && self.autosave && self.autosave_minutes.is_finite())
            .then_some(self.autosave_minutes.max(0.25) * 60.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let p: Prefs = serde_json::from_str(r#"{"theme":"ModernDark"}"#).unwrap();
        assert_eq!(p.theme, "modern-dark");
        let p: Prefs = serde_json::from_str(r#"{"theme":"sea-glass"}"#).unwrap();
        assert_eq!(p.theme, "sea-glass");
        assert_eq!(serde_json::from_str::<Prefs>("{}").unwrap().theme, "classic");
        assert_eq!(p.backup_minutes, 5.0);
        assert!(p.check_updates);
        assert_eq!(Prefs { backup_minutes: 0.0, ..p }.backup_interval(), None);
    }
}

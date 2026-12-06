//! FORK: export settings, persisted in `export_settings.json` in the app data folder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "export_settings.json";
const STORE_KEY: &str = "settings";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FolderStructure {
    #[default]
    Flat,
    Year,
    YearMonth,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    /// Master switch. Off: meetings stay in Notewright's own data folder.
    pub enabled: bool,
    /// Meetings folder (root). Every meeting gets one folder in here;
    /// `meetings.jsonl` always lives here.
    pub root: String,
    /// Optional year / year-month folders above the meeting folders.
    pub structure: FolderStructure,
    pub export_summary: bool,
    pub export_transcript: bool,
    pub export_metadata: bool,
    /// F9: `notes.md`, when I wrote notes.
    pub export_notes: bool,
    /// FORK: F11 - `outputs/<name>.md` for each saved quick-action result.
    pub export_outputs: bool,
    /// Update exported files when the title or summary changes.
    pub re_export_on_edit: bool,
    pub run_after_enabled: bool,
    pub run_after_command: String,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            root: default_root().to_string_lossy().to_string(),
            structure: FolderStructure::Flat,
            export_summary: true,
            export_transcript: true,
            export_metadata: true,
            export_notes: true,
            export_outputs: true, // FORK: F11
            re_export_on_edit: true,
            run_after_enabled: false,
            run_after_command: String::new(),
        }
    }
}

pub fn default_root() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Meetings")
}

/// Expands a leading `~/` and trims whitespace.
pub fn expand(path: &str) -> PathBuf {
    let path = path.trim();
    if path == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

impl ExportSettings {
    pub fn root_path(&self) -> PathBuf {
        expand(&self.root)
    }

    /// Returns a description of the first problem, if any.
    pub fn validate(&self) -> Result<(), String> {
        if self.root.trim().is_empty() {
            return Err("Meetings folder is not set".to_string());
        }
        if !expand(&self.root).is_absolute() {
            return Err(format!(
                "Meetings folder must be a full path (it is \"{}\")",
                self.root
            ));
        }
        if self.run_after_enabled && self.run_after_command.trim().is_empty() {
            return Err("\"Run after export\" is on but no command is set".to_string());
        }
        Ok(())
    }
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> ExportSettings {
    let store = match app.store(STORE_FILE) {
        Ok(store) => store,
        Err(e) => {
            log::warn!("Could not open export settings, using defaults: {}", e);
            return ExportSettings::default();
        }
    };
    // FORK: F13 - write the folder in use into the file when it names none,
    // so the MCP server (which reads only `root`) serves exactly the folder
    // the app exports to.
    let (settings, record) = settings_in_use(store.get(STORE_KEY));
    if let Some(value) = record {
        store.set(STORE_KEY, value);
        if let Err(e) = store.save() {
            log::warn!(
                "Could not record the meetings folder in export settings: {}",
                e
            );
        }
    }
    settings
}

/// FORK: F13 - the settings in use for what is stored, and the value to
/// store when the entry does not name the meetings folder: nothing stored,
/// or a readable entry without `root` (the app then uses [`default_root`]).
/// The value is those same settings, so where meetings are exported does not
/// change. An entry that names a folder, or that cannot be read, is never
/// rewritten.
fn settings_in_use(
    stored: Option<serde_json::Value>,
) -> (ExportSettings, Option<serde_json::Value>) {
    let Some(value) = stored else {
        let settings = ExportSettings::default();
        let record = serde_json::to_value(&settings).ok();
        return (settings, record);
    };
    let names_root = value.get("root").is_some_and(|r| r.is_string());
    match serde_json::from_value::<ExportSettings>(value) {
        Ok(settings) => {
            let record = if names_root {
                None
            } else {
                serde_json::to_value(&settings).ok()
            };
            (settings, record)
        }
        Err(e) => {
            log::warn!("Export settings are unreadable, using defaults: {}", e);
            (ExportSettings::default(), None)
        }
    }
}

pub fn save<R: Runtime>(app: &AppHandle<R>, settings: &ExportSettings) -> Result<(), String> {
    settings.validate()?;
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open export settings: {}", e))?;
    let value = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    let previous = store.get(STORE_KEY);
    store.set(STORE_KEY, value);
    if let Err(e) = store.save() {
        match previous {
            Some(previous) => store.set(STORE_KEY, previous),
            None => {
                store.delete(STORE_KEY);
            }
        }
        return Err(format!("Could not save export settings: {}", e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_spec() {
        let s = ExportSettings::default();
        assert!(s.enabled && s.export_summary && s.export_transcript && s.export_metadata);
        assert!(s.re_export_on_edit);
        assert!(!s.run_after_enabled);
        assert_eq!(s.structure, FolderStructure::Flat);
        assert!(s.root.ends_with("Documents/Meetings"), "{}", s.root);
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn missing_fields_in_a_saved_file_fall_back_to_defaults() {
        let s: ExportSettings =
            serde_json::from_str(r#"{"root":"/Volumes/Big/Meetings","structure":"year_month","separate_folders":true,"export_audio":true}"#)
                .unwrap();
        assert_eq!(s.root, "/Volumes/Big/Meetings");
        assert_eq!(s.structure, FolderStructure::YearMonth);
        assert!(
            s.enabled && s.export_metadata,
            "old removed fields are ignored"
        );
    }

    // FORK: F11
    #[test]
    fn settings_saved_before_quick_actions_export_outputs() {
        let s: ExportSettings = serde_json::from_str(
            r#"{"enabled":true,"root":"/Volumes/Big/Meetings","export_notes":false}"#,
        )
        .unwrap();
        assert!(s.export_outputs, "default on");
        assert!(!s.export_notes);
        assert!(ExportSettings::default().export_outputs);
    }

    #[test]
    fn validation_catches_bad_folders_and_empty_command() {
        let mut s = ExportSettings {
            root: "  ".into(),
            ..Default::default()
        };
        assert!(s
            .validate()
            .unwrap_err()
            .contains("Meetings folder is not set"));
        s.root = "relative/folder".into();
        assert!(s.validate().unwrap_err().contains("full path"));
        s.root = "~/Meetings".into();
        assert_eq!(s.validate(), Ok(()));
        s.run_after_enabled = true;
        assert!(s.validate().unwrap_err().contains("Run after export"));
    }

    // FORK: F13 - `load` writes the folder in use into the file, for the
    // MCP server. These tests run the decision without an app, so nothing
    // is written anywhere.
    #[test]
    fn nothing_stored_records_the_default_folder() {
        let (settings, record) = settings_in_use(None);
        assert_eq!(settings, ExportSettings::default());
        let record = record.expect("the default folder is recorded");
        assert_eq!(
            record["root"].as_str().map(PathBuf::from),
            Some(default_root())
        );
        assert_eq!(
            serde_json::from_value::<ExportSettings>(record).unwrap(),
            settings,
            "what is recorded reads back as the settings in use"
        );
    }

    #[test]
    fn a_file_without_a_folder_gets_the_folder_in_use_and_keeps_the_rest() {
        let stored = serde_json::json!({"structure": "year", "export_notes": false});
        let (settings, record) = settings_in_use(Some(stored));
        assert_eq!(settings.root_path(), default_root());
        assert_eq!(settings.structure, FolderStructure::Year);
        let record = record.expect("the folder is recorded");
        assert_eq!(record["root"].as_str(), Some(settings.root.as_str()));
        assert_eq!(record["structure"], "year");
        assert_eq!(record["export_notes"], false);
        // Recorded once: reading it back asks for no second write and
        // changes nothing about where meetings are exported.
        let (again, second) = settings_in_use(Some(record));
        assert_eq!(again, settings);
        assert_eq!(second, None);
    }

    #[test]
    fn a_folder_already_named_is_never_rewritten() {
        for root in ["/Volumes/Big/Meetings", "~/Meetings", ""] {
            let stored = serde_json::json!({"root": root, "structure": "year_month"});
            let (settings, record) = settings_in_use(Some(stored));
            assert_eq!(settings.root, root);
            assert_eq!(record, None, "{:?} is left as it is", root);
        }
    }

    #[test]
    fn an_unreadable_entry_is_left_alone() {
        for stored in [
            serde_json::json!({"structure": "sideways"}),
            serde_json::json!({"root": 5}),
            serde_json::json!("not an object"),
        ] {
            let (settings, record) = settings_in_use(Some(stored.clone()));
            assert_eq!(settings, ExportSettings::default(), "{}", stored);
            assert_eq!(record, None, "{} is not overwritten", stored);
        }
    }

    #[test]
    fn tilde_expands_to_home() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand("~/Meetings"), home.join("Meetings"));
        assert_eq!(expand(" /a/b "), PathBuf::from("/a/b"));
    }
}

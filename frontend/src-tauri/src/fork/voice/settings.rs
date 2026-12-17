//! FORK: RD-6 - the voice-action shortcut (Settings -> Actions), stored with
//! the Tauri store.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "voice_settings.json";
const STORE_KEY: &str = "settings";

pub const DEFAULT_SHORTCUT: &str = "Control+Alt+Space";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    /// The global shortcut is on. On by default.
    pub shortcut_enabled: bool,
    /// Modifiers and a key joined by "+", as the shortcut plugin reads them
    /// ("Control+Alt+Space").
    pub shortcut: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            shortcut_enabled: true,
            shortcut: DEFAULT_SHORTCUT.to_string(),
        }
    }
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> VoiceSettings {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub fn save<R: Runtime>(app: &AppHandle<R>, settings: &VoiceSettings) -> Result<(), String> {
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open the voice settings: {}", e))?;
    store.set(
        STORE_KEY,
        serde_json::to_value(settings).map_err(|e| e.to_string())?,
    );
    store
        .save()
        .map_err(|e| format!("Could not save the voice settings: {}", e))
}

/// The shortcut as a Mac shows it: "⌃⌥Space".
pub fn label(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|part| match part.trim().to_lowercase().as_str() {
            "control" | "ctrl" => "⌃".to_string(),
            "alt" | "option" => "⌥".to_string(),
            "shift" => "⇧".to_string(),
            "super" | "cmd" | "command" | "meta" => "⌘".to_string(),
            _ => {
                let key = part.trim();
                key.strip_prefix("Key")
                    .or_else(|| key.strip_prefix("Digit"))
                    .filter(|rest| rest.len() == 1)
                    .unwrap_or(key)
                    .to_string()
            }
        })
        .collect()
}

/// True when the shortcut has a modifier and exactly one key: a bare key
/// would fire while typing.
pub fn is_usable(shortcut: &str) -> bool {
    let parts: Vec<String> = shortcut
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .collect();
    let is_modifier = |p: &String| {
        matches!(
            p.as_str(),
            "control" | "ctrl" | "alt" | "option" | "shift" | "super" | "cmd" | "command" | "meta"
        )
    };
    let modifiers = parts.iter().filter(|p| is_modifier(p)).count();
    let keys = parts.len() - modifiers;
    // Shift alone with a key types a capital letter.
    let only_shift = modifiers == 1 && parts.iter().any(|p| p == "shift");
    modifiers >= 1 && keys == 1 && !only_shift && parts.iter().all(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_reads_as_a_mac_shows_it() {
        assert_eq!(label(DEFAULT_SHORTCUT), "⌃⌥Space");
        assert_eq!(label("Super+Shift+KeyA"), "⌘⇧A");
        assert_eq!(label("Control+Digit1"), "⌃1");
        assert_eq!(label("Alt+F5"), "⌥F5");
    }

    #[test]
    fn a_shortcut_needs_a_modifier_and_one_key() {
        assert!(is_usable(DEFAULT_SHORTCUT));
        assert!(is_usable("Super+Shift+KeyA"));
        assert!(!is_usable("Space"));
        assert!(!is_usable("Shift+KeyA"));
        assert!(!is_usable("Control+Alt"));
        assert!(!is_usable("Control+KeyA+KeyB"));
        assert!(!is_usable(""));
        assert!(!is_usable("Control+"));
    }

    #[test]
    fn defaults_are_on_with_control_option_space() {
        let settings = VoiceSettings::default();
        assert!(settings.shortcut_enabled);
        assert_eq!(settings.shortcut, "Control+Alt+Space");
        let from_empty: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, settings);
    }
}

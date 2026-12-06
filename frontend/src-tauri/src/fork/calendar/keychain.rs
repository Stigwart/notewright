//! FORK: secrets for the calendar feature live in the macOS Keychain (login
//! keychain), never in files or logs.

use std::sync::OnceLock;

/// FORK (X-2): the released app's identifier. Only it may take over secrets
/// left by the app's previous name.
#[cfg(any(target_os = "macos", test))]
const RELEASED_IDENTIFIER: &str = "com.stigwart.notewright";

/// This app's identifier, set once at launch.
static IDENTIFIER: OnceLock<String> = OnceLock::new();

/// The Keychain service for an app identifier: the released app keeps
/// `com.stigwart.notewright.calendar`; Notewright Dev
/// (`com.stigwart.notewright.dev`) gets `com.stigwart.notewright.dev.calendar`,
/// so the two never share calendar secrets.
pub fn service_for(identifier: &str) -> String {
    format!("{}.calendar", identifier)
}

/// The previous name's Keychain service whose separate entries this identity
/// may move into its own entry: only the released app's.
#[cfg(any(target_os = "macos", test))]
fn legacy_service_for(identifier: &str) -> Option<&'static str> {
    (identifier == RELEASED_IDENTIFIER)
        .then_some(crate::fork::previous_name::PREVIOUS_CALENDAR_SERVICE)
}

/// Must run once at launch, before anything uses the calendar.
pub fn init(identifier: &str) {
    let _ = IDENTIFIER.set(identifier.to_string());
}

/// This app's identifier as given to `init`. Until then every Keychain call
/// fails rather than guess which app's entry to use.
#[cfg(target_os = "macos")]
fn identifier() -> Result<&'static str, String> {
    IDENTIFIER
        .get()
        .map(String::as_str)
        .ok_or_else(|| "The calendar is not ready yet.".to_string())
}

/// Keychain entry holding the Google client ID and secret (JSON).
pub const KEY_CLIENT: &str = "google-client";

/// Keychain entry holding one account's refresh token.
pub fn account_key(email: &str) -> String {
    format!("google-account:{}", email.to_ascii_lowercase())
}

/// FORK (decision P7-6): every calendar secret is kept in this one Keychain
/// entry, as a JSON object of key to value. macOS asks for the login password
/// once per entry after each app update, so one entry means one prompt.
const COMBINED_ACCOUNT: &str = "calendar-secrets";

type Secrets = std::collections::BTreeMap<String, String>;

fn parse_secrets(bytes: &[u8]) -> Result<Secrets, String> {
    serde_json::from_slice(bytes)
        .map_err(|_| "The calendar entry in the Keychain could not be read".to_string())
}

fn serialize_secrets(secrets: &Secrets) -> Result<Vec<u8>, String> {
    serde_json::to_vec(secrets).map_err(|e| format!("Could not prepare the Keychain entry: {}", e))
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{
        identifier, legacy_service_for, parse_secrets, serialize_secrets, service_for, Secrets,
        COMBINED_ACCOUNT,
    };
    use security_framework::passwords;
    use std::collections::HashSet;
    use std::sync::Mutex;

    /// "The specified item could not be found in the keychain."
    const ERR_NOT_FOUND: i32 = -25300;

    /// The combined entry, read from the Keychain once per launch.
    struct Loaded {
        service: String,
        legacy_service: Option<&'static str>,
        secrets: Secrets,
        /// Keys already looked for in the older one-entry-per-secret layout.
        legacy_checked: HashSet<String>,
    }

    static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

    fn with_loaded<T>(f: impl FnOnce(&mut Loaded) -> Result<T, String>) -> Result<T, String> {
        let mut guard = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            let identifier = identifier()?;
            let service = service_for(identifier);
            let secrets = match passwords::get_generic_password(&service, COMBINED_ACCOUNT) {
                Ok(bytes) => parse_secrets(&bytes)?,
                Err(e) if e.code() == ERR_NOT_FOUND => Secrets::new(),
                Err(e) => return Err(format!("Could not read from the Keychain: {}", e)),
            };
            *guard = Some(Loaded {
                service,
                legacy_service: legacy_service_for(identifier),
                secrets,
                legacy_checked: HashSet::new(),
            });
        }
        f(guard.as_mut().expect("loaded above"))
    }

    fn save(service: &str, secrets: &Secrets) -> Result<(), String> {
        if secrets.is_empty() {
            return match passwords::delete_generic_password(service, COMBINED_ACCOUNT) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == ERR_NOT_FOUND => Ok(()),
                Err(e) => Err(format!("Could not remove from the Keychain: {}", e)),
            };
        }
        passwords::set_generic_password(service, COMBINED_ACCOUNT, &serialize_secrets(secrets)?)
            .map_err(|e| format!("Could not save to the Keychain: {}", e))
    }

    pub fn set(key: &str, value: &str) -> Result<(), String> {
        with_loaded(|loaded| {
            let mut next = loaded.secrets.clone();
            next.insert(key.to_string(), value.to_string());
            save(&loaded.service, &next)?;
            loaded.secrets = next;
            // The combined entry now holds the current value.
            loaded.legacy_checked.insert(key.to_string());
            let _ = passwords::delete_generic_password(&loaded.service, key);
            Ok(())
        })
    }

    pub fn get(key: &str) -> Result<Option<String>, String> {
        with_loaded(|loaded| {
            if let Some(value) = loaded.secrets.get(key) {
                return Ok(Some(value.clone()));
            }
            if !loaded.legacy_checked.insert(key.to_string()) {
                return Ok(None);
            }
            let Some(value) = from_separate_entry(&loaded.service, loaded.legacy_service, key)
            else {
                return Ok(None);
            };
            let mut next = loaded.secrets.clone();
            next.insert(key.to_string(), value.clone());
            match save(&loaded.service, &next) {
                Ok(()) => {
                    loaded.secrets = next;
                    let _ = passwords::delete_generic_password(&loaded.service, key);
                }
                Err(e) => log::warn!("Could not combine the calendar Keychain entries: {}", e),
            }
            Ok(Some(value))
        })
    }

    /// Earlier builds kept each secret in its own entry, first under the
    /// app's previous name (Meetnote). Either is moved into the combined
    /// entry the first time it is needed. FORK (X-2): only the released app
    /// looks at the previous name's entries.
    fn from_separate_entry(
        service: &str,
        legacy_service: Option<&str>,
        key: &str,
    ) -> Option<String> {
        let bytes = passwords::get_generic_password(service, key)
            .or_else(|e| match legacy_service {
                Some(old) => passwords::get_generic_password(old, key),
                None => Err(e),
            })
            .ok()?;
        Some(String::from_utf8_lossy(&bytes).to_string())
    }

    pub fn delete(key: &str) -> Result<(), String> {
        with_loaded(|loaded| {
            if loaded.secrets.contains_key(key) {
                let mut next = loaded.secrets.clone();
                next.remove(key);
                save(&loaded.service, &next)?;
                loaded.secrets = next;
            }
            loaded.legacy_checked.insert(key.to_string());
            match passwords::delete_generic_password(&loaded.service, key) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == ERR_NOT_FOUND => Ok(()),
                Err(e) => Err(format!("Could not remove from the Keychain: {}", e)),
            }
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    const UNSUPPORTED: &str = "The calendar feature needs macOS";
    pub fn set(_key: &str, _value: &str) -> Result<(), String> {
        Err(UNSUPPORTED.to_string())
    }
    pub fn get(_key: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn delete(_key: &str) -> Result<(), String> {
        Ok(())
    }
}

pub use imp::{delete, get, set};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_released_app_keeps_its_keychain_service_and_dev_gets_its_own() {
        assert_eq!(
            service_for("com.stigwart.notewright"),
            "com.stigwart.notewright.calendar"
        );
        assert_eq!(
            service_for("com.stigwart.notewright.dev"),
            "com.stigwart.notewright.dev.calendar"
        );
    }

    #[test]
    fn only_the_released_app_takes_over_the_previous_name_s_entries() {
        assert_eq!(
            legacy_service_for("com.stigwart.notewright"),
            Some(crate::fork::previous_name::PREVIOUS_CALENDAR_SERVICE)
        );
        assert_eq!(legacy_service_for("com.stigwart.notewright.dev"), None);
    }

    #[test]
    fn account_keys_ignore_case() {
        assert_eq!(
            account_key("Me@Example.com"),
            "google-account:me@example.com"
        );
    }

    #[test]
    fn combined_entry_round_trips() {
        let mut secrets = Secrets::new();
        secrets.insert(KEY_CLIENT.to_string(), "{\"id\":\"x\"}".to_string());
        secrets.insert(account_key("a@example.com"), "token".to_string());
        let bytes = serialize_secrets(&secrets).unwrap();
        assert_eq!(parse_secrets(&bytes).unwrap(), secrets);
    }

    #[test]
    fn unreadable_combined_entry_is_an_error_without_its_content() {
        let err = parse_secrets(b"not json secret").unwrap_err();
        assert!(!err.contains("not json secret"));
    }
}

//! FORK: F11 - my saved prompts, persisted in `quick_action_settings.json`
//! in the app data folder, and their validation, import and export. The
//! built-ins are not stored: they come from `builtin.rs`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

use super::{builtin, QuickAction, INPUTS, OUTPUTS};
use crate::fork::export::naming;

const STORE_FILE: &str = "quick_action_settings.json";
const STORE_KEY: &str = "settings";

/// Longest name, in characters after trimming.
pub const NAME_MAX: usize = 60;
/// Longest prompt, in characters.
pub const PROMPT_MAX: usize = 8_000;
/// Most saved prompts (built-ins not counted).
pub const MAX_PROMPTS: usize = 50;
/// Largest file Import reads.
pub const IMPORT_MAX_BYTES: u64 = 1_000_000;
/// The version written in, and accepted from, an exported file.
pub const FILE_VERSION: u32 = 1;
/// Id prefix of a saved prompt.
pub const PROMPT_ID_PREFIX: &str = "prompt-";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickActionSettings {
    /// My saved prompts, in the order I made them.
    pub prompts: Vec<QuickAction>,
}

/// What Import did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped: usize,
    /// "Imported N, skipped M (name already used)", for the screen.
    pub message: String,
}

/// Checks a name on its own: length, and that the export's file-name
/// sanitiser would keep it as it is (apart from trimming), so the output file
/// `outputs/<name>.md` is named exactly like the action.
pub fn validate_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the quick action a name.".to_string());
    }
    if name.chars().count() > NAME_MAX {
        return Err(format!("The name can be at most {} characters.", NAME_MAX));
    }
    if naming::sanitize_title(name) == name {
        return Ok(());
    }
    // Each character the sanitiser would drop or change, found by asking it.
    let changed = |c: char| {
        let probe = format!("a{}b", c);
        naming::sanitize_title(&probe) != probe
    };
    let mut visible: Vec<char> = Vec::new();
    let mut invisible = false;
    for c in name.chars().filter(|c| changed(*c)) {
        if c.is_whitespace() || c.is_control() {
            invisible = true;
        } else if !visible.contains(&c) {
            visible.push(c);
        }
    }
    if !visible.is_empty() {
        let list: Vec<String> = visible.iter().map(char::to_string).collect();
        return Err(format!(
            "The name cannot contain these characters: {}",
            list.join(" ")
        ));
    }
    if invisible {
        return Err(
            "The name cannot contain line breaks, tabs or other invisible characters.".to_string(),
        );
    }
    Err("The name cannot start or end with a dot or have several spaces in a row.".to_string())
}

/// Checks everything except whether the name is already used.
pub fn validate_fields(action: &QuickAction) -> Result<(), String> {
    validate_name(&action.name)?;
    let prompt_chars = action.prompt.trim().chars().count();
    if prompt_chars == 0 {
        return Err("Write a prompt.".to_string());
    }
    if prompt_chars > PROMPT_MAX {
        return Err("The prompt can be at most 8,000 characters.".to_string());
    }
    if !INPUTS.contains(&action.input.as_str()) {
        return Err(
            "Choose what the quick action reads: summary, transcript, my notes or everything."
                .to_string(),
        );
    }
    if !OUTPUTS.contains(&action.output.as_str()) {
        return Err(
            "Choose what the quick action makes: a new document or a replaced summary.".to_string(),
        );
    }
    Ok(())
}

/// Names are the same ignoring case (any script, not only ASCII) and
/// surrounding spaces. Used for actions and for saved outputs, whose names
/// are also file names on a case-insensitive disk.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// True if another action (built-in or saved) already has this name, ignoring case.
pub fn name_taken(name: &str, others: &[QuickAction]) -> bool {
    others.iter().any(|other| same_name(&other.name, name))
}

/// Full validation of one action against all the others (built-ins and
/// saved prompts, not itself).
pub fn validate(action: &QuickAction, others: &[QuickAction]) -> Result<(), String> {
    validate_fields(action)?;
    if name_taken(&action.name, others) {
        return Err(format!(
            "The name \u{201c}{}\u{201d} is already used. Choose another name.",
            action.name.trim()
        ));
    }
    Ok(())
}

impl QuickActionSettings {
    /// Every saved prompt is valid and the names are unique (with the built-ins).
    pub fn validate(&self) -> Result<(), String> {
        if self.prompts.len() > MAX_PROMPTS {
            return Err(too_many());
        }
        for (i, prompt) in self.prompts.iter().enumerate() {
            let others: Vec<QuickAction> = builtin::all()
                .into_iter()
                .chain(
                    self.prompts
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, p)| p.clone()),
                )
                .collect();
            validate(prompt, &others)?;
        }
        Ok(())
    }

    /// Built-ins first, then my saved prompts.
    pub fn list(&self) -> Vec<QuickAction> {
        builtin::all()
            .into_iter()
            .chain(self.prompts.iter().cloned())
            .collect()
    }

    /// Adds a new prompt (empty or unknown `id`) or changes a saved one.
    /// Built-ins cannot be changed. The name and prompt are trimmed.
    pub fn upsert(&self, prompt: &QuickAction) -> Result<QuickActionSettings, String> {
        if builtin::is_builtin_id(&prompt.id) {
            return Err(
                "Built-in quick actions cannot be changed. Duplicate it to make your own copy."
                    .to_string(),
            );
        }
        let mut cleaned = QuickAction {
            id: prompt.id.clone(),
            name: prompt.name.trim().to_string(),
            prompt: prompt.prompt.trim().to_string(),
            input: prompt.input.clone(),
            output: prompt.output.clone(),
            builtin: false,
        };
        let mut next = self.clone();
        match next.prompts.iter().position(|p| p.id == cleaned.id) {
            Some(i) if !cleaned.id.is_empty() => next.prompts[i] = cleaned,
            _ => {
                if next.prompts.len() >= MAX_PROMPTS {
                    return Err(too_many());
                }
                cleaned.id = new_id();
                next.prompts.push(cleaned);
            }
        }
        next.validate()?;
        Ok(next)
    }

    /// Removes a saved prompt. Outputs saved with it stay.
    pub fn remove(&self, id: &str) -> Result<QuickActionSettings, String> {
        if builtin::is_builtin_id(id) {
            return Err("Built-in quick actions cannot be deleted.".to_string());
        }
        let mut next = self.clone();
        let before = next.prompts.len();
        next.prompts.retain(|p| p.id != id);
        if next.prompts.len() == before {
            return Err("This quick action no longer exists.".to_string());
        }
        Ok(next)
    }

    /// Adds the prompts in an exported file. Every entry is checked first; a
    /// file that is not the right shape, or holds an invalid entry, changes
    /// nothing. Entries whose name is already used are skipped.
    pub fn import(&self, text: &str) -> Result<(QuickActionSettings, ImportReport), String> {
        let file = parse_file(text)?;
        for (i, entry) in file.prompts.iter().enumerate() {
            if let Err(e) = validate_fields(&entry.to_action()) {
                return Err(format!(
                    "Quick action {} in the file (\u{201c}{}\u{201d}) cannot be imported: {} Nothing was imported.",
                    i + 1,
                    entry.name.trim(),
                    e
                ));
            }
        }
        let mut next = self.clone();
        let mut imported = 0;
        let mut skipped = 0;
        for entry in &file.prompts {
            let mut action = entry.to_action();
            if name_taken(&action.name, &next.list()) {
                skipped += 1;
                continue;
            }
            action.id = new_id();
            next.prompts.push(action);
            imported += 1;
        }
        if next.prompts.len() > MAX_PROMPTS {
            return Err(format!(
                "Importing these would make more than {} quick actions. Delete some first. Nothing was imported.",
                MAX_PROMPTS
            ));
        }
        next.validate()?;
        let message = if skipped == 0 {
            format!("Imported {}.", imported)
        } else {
            format!(
                "Imported {}, skipped {} (name already used)",
                imported, skipped
            )
        };
        Ok((
            next,
            ImportReport {
                imported,
                skipped,
                message,
            },
        ))
    }

    /// The saved prompts as an export file (built-ins are not included).
    pub fn export(&self) -> Result<String, String> {
        if self.prompts.is_empty() {
            return Err("There are no saved quick actions to export yet.".to_string());
        }
        let file = File {
            notewright_quick_actions: FILE_VERSION,
            prompts: self
                .prompts
                .iter()
                .map(|p| FileEntry {
                    name: p.name.clone(),
                    prompt: p.prompt.clone(),
                    input: p.input.clone(),
                    output: p.output.clone(),
                })
                .collect(),
        };
        let mut text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        text.push('\n');
        Ok(text)
    }
}

fn too_many() -> String {
    format!(
        "You can save at most {} quick actions. Delete one first.",
        MAX_PROMPTS
    )
}

fn new_id() -> String {
    format!("{}{}", PROMPT_ID_PREFIX, uuid::Uuid::new_v4())
}

/// The export file: `{ "notewright_quick_actions": 1, "prompts": [...] }`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    notewright_quick_actions: u32,
    prompts: Vec<FileEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileEntry {
    name: String,
    prompt: String,
    input: String,
    output: String,
}

impl FileEntry {
    fn to_action(&self) -> QuickAction {
        QuickAction {
            id: String::new(),
            name: self.name.trim().to_string(),
            prompt: self.prompt.trim().to_string(),
            input: self.input.clone(),
            output: self.output.clone(),
            builtin: false,
        }
    }
}

fn parse_file(text: &str) -> Result<File, String> {
    const NOT_OURS: &str = "This is not a Notewright quick actions file. Nothing was imported.";
    let value: Value = serde_json::from_str(text).map_err(|_| NOT_OURS.to_string())?;
    match value
        .get("notewright_quick_actions")
        .and_then(Value::as_u64)
    {
        Some(v) if v == FILE_VERSION as u64 => {}
        Some(v) if v > FILE_VERSION as u64 => return Err(
            "This quick actions file is from a newer version of Notewright. Nothing was imported."
                .to_string(),
        ),
        _ => return Err(NOT_OURS.to_string()),
    }
    serde_json::from_value(value).map_err(|_| NOT_OURS.to_string())
}

/// Reads stored settings leniently: a missing or unreadable file gives no
/// prompts. Each stored prompt that could not be saved as it is (unreadable,
/// no id, a built-in's or an earlier prompt's id, invalid, a name already
/// used, or past the fiftieth) is left out, so one bad entry never blocks
/// saving the others; the next save writes the file without it. Returns the
/// prompts kept and how many were left out.
pub fn from_value(value: Option<Value>) -> (QuickActionSettings, usize) {
    let entries = value
        .as_ref()
        .and_then(|v| v.get("prompts"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut kept: Vec<QuickAction> = Vec::new();
    let mut skipped = 0;
    for entry in entries {
        let usable = serde_json::from_value::<QuickAction>(entry)
            .ok()
            .map(|p| QuickAction {
                builtin: false,
                ..p
            })
            .filter(|p| {
                let others: Vec<QuickAction> = builtin::all()
                    .into_iter()
                    .chain(kept.iter().cloned())
                    .collect();
                !p.id.trim().is_empty()
                    && !builtin::is_builtin_id(&p.id)
                    && !kept.iter().any(|k| k.id == p.id)
                    && kept.len() < MAX_PROMPTS
                    && validate(p, &others).is_ok()
            });
        match usable {
            Some(p) => kept.push(p),
            None => skipped += 1,
        }
    }
    (QuickActionSettings { prompts: kept }, skipped)
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> QuickActionSettings {
    match app.store(STORE_FILE) {
        Ok(store) => {
            let (settings, skipped) = from_value(store.get(STORE_KEY));
            if skipped > 0 {
                log::warn!(
                    "Left out {} stored quick action(s) that could not be used",
                    skipped
                );
            }
            settings
        }
        Err(e) => {
            log::warn!(
                "Could not open quick action settings, using none: {}",
                store_error_kind(&e)
            );
            QuickActionSettings::default()
        }
    }
}

pub fn save<R: Runtime>(app: &AppHandle<R>, settings: &QuickActionSettings) -> Result<(), String> {
    settings.validate()?;
    let store = app.store(STORE_FILE).map_err(|e| {
        log::error!(
            "Could not open quick action settings: {}",
            store_error_kind(&e)
        );
        NOT_SAVED.to_string()
    })?;
    let value = serde_json::to_value(settings).map_err(|_| NOT_SAVED.to_string())?;
    let previous = store.get(STORE_KEY);
    store.set(STORE_KEY, value);
    if let Err(e) = store.save() {
        match previous {
            Some(previous) => store.set(STORE_KEY, previous),
            None => {
                store.delete(STORE_KEY);
            }
        }
        log::error!(
            "Could not save quick action settings: {}",
            store_error_kind(&e)
        );
        return Err(NOT_SAVED.to_string());
    }
    Ok(())
}

const NOT_SAVED: &str = "Your quick actions could not be saved.";

/// What went wrong with the settings file, for the log. Never the error's
/// own text: a parse error can quote the file, and the file holds my prompts.
fn store_error_kind(error: &tauri_plugin_store::Error) -> String {
    match error {
        tauri_plugin_store::Error::Io(e) => format!("file error {:?}", e.kind()),
        tauri_plugin_store::Error::Json(_) | tauri_plugin_store::Error::Deserialize(_) => {
            "the file could not be read as settings".to_string()
        }
        tauri_plugin_store::Error::Serialize(_) => "the settings could not be written".to_string(),
        _ => "the settings store failed".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::quick_actions::{
        INPUT_ALL, INPUT_NOTES, INPUT_SUMMARY, INPUT_TRANSCRIPT, OUTPUT_DOCUMENT,
        OUTPUT_REPLACE_SUMMARY,
    };
    use serde_json::json;

    fn prompt(name: &str) -> QuickAction {
        QuickAction {
            id: String::new(),
            name: name.to_string(),
            prompt: "Write a haiku about the meeting.".to_string(),
            input: INPUT_SUMMARY.to_string(),
            output: OUTPUT_DOCUMENT.to_string(),
            builtin: false,
        }
    }

    fn with(names: &[&str]) -> QuickActionSettings {
        let mut s = QuickActionSettings::default();
        for name in names {
            s = s.upsert(&prompt(name)).unwrap();
        }
        s
    }

    #[test]
    fn settings_file_errors_are_logged_without_the_file_s_text() {
        let parse = serde_json::from_str::<u32>("\"Secretword prompt\"").unwrap_err();
        assert!(
            parse.to_string().contains("Secretword"),
            "the raw error quotes it"
        );
        for error in [
            tauri_plugin_store::Error::Json(parse),
            tauri_plugin_store::Error::Deserialize("Secretword prompt".into()),
            tauri_plugin_store::Error::Serialize("Secretword prompt".into()),
            tauri_plugin_store::Error::Io(std::io::Error::other("Secretword prompt")),
        ] {
            let line = store_error_kind(&error);
            assert!(!line.contains("Secretword"), "{}", line);
        }
    }

    #[test]
    fn names_must_be_one_to_sixty_characters_after_trimming() {
        assert_eq!(
            validate_name("   "),
            Err("Give the quick action a name.".to_string())
        );
        assert_eq!(validate_name(&"é".repeat(60)), Ok(()));
        assert_eq!(validate_name(&format!("  {}  ", "x".repeat(60))), Ok(()));
        assert!(validate_name(&"x".repeat(61))
            .unwrap_err()
            .contains("at most 60 characters"));
    }

    #[test]
    fn names_the_file_name_sanitiser_would_change_are_rejected_saying_why() {
        assert_eq!(
            validate_name("Q4: plan/review"),
            Err("The name cannot contain these characters: : /".to_string())
        );
        assert_eq!(
            validate_name("a*b?c*"),
            Err("The name cannot contain these characters: * ?".to_string())
        );
        assert!(validate_name("two\tparts")
            .unwrap_err()
            .contains("invisible characters"));
        assert!(validate_name("line\nbreak")
            .unwrap_err()
            .contains("invisible characters"));
        assert!(validate_name(".hidden").unwrap_err().contains("dot"));
        assert!(validate_name("ends with a dot.")
            .unwrap_err()
            .contains("dot"));
        assert!(validate_name("two  spaces").unwrap_err().contains("spaces"));
        for fine in [
            "Follow-up email (copy)",
            "Café ☕ Über-sync 日本",
            "Board pack, v2 – draft",
        ] {
            assert_eq!(validate_name(fine), Ok(()), "{}", fine);
        }
    }

    #[test]
    fn no_path_separator_or_parent_reference_can_pass_validation() {
        for bad in ["../evil", "a/b", "a\\b", "..", "/abs"] {
            assert!(validate_name(bad).is_err(), "{}", bad);
        }
    }

    #[test]
    fn prompt_input_and_output_are_checked() {
        let mut p = prompt("Haiku");
        p.prompt = "  ".into();
        assert_eq!(validate_fields(&p), Err("Write a prompt.".to_string()));
        p.prompt = "x".repeat(PROMPT_MAX);
        assert_eq!(validate_fields(&p), Ok(()));
        p.prompt = "x".repeat(PROMPT_MAX + 1);
        assert!(validate_fields(&p).unwrap_err().contains("8,000"));
        p.prompt = "ok".into();
        for input in [INPUT_SUMMARY, INPUT_TRANSCRIPT, INPUT_NOTES, INPUT_ALL] {
            p.input = input.into();
            assert_eq!(validate_fields(&p), Ok(()));
        }
        p.input = "audio".into();
        assert!(validate_fields(&p)
            .unwrap_err()
            .starts_with("Choose what the quick action reads"));
        p.input = INPUT_ALL.into();
        p.output = OUTPUT_REPLACE_SUMMARY.into();
        assert_eq!(validate_fields(&p), Ok(()));
        p.output = "email".into();
        assert!(validate_fields(&p)
            .unwrap_err()
            .starts_with("Choose what the quick action makes"));
    }

    #[test]
    fn duplicate_names_are_rejected_ignoring_case_including_built_ins() {
        let s = with(&["Haiku"]);
        assert!(s
            .upsert(&prompt("  haiku "))
            .unwrap_err()
            .contains("already used"));
        assert_eq!(
            s.upsert(&prompt("FOLLOW-UP EMAIL")).unwrap_err(),
            "The name \u{201c}FOLLOW-UP EMAIL\u{201d} is already used. Choose another name."
        );
        // Renaming a prompt to its own name in other case is fine.
        let mut own = s.prompts[0].clone();
        own.name = "HAIKU".into();
        assert_eq!(s.upsert(&own).unwrap().prompts[0].name, "HAIKU");
    }

    #[test]
    fn saving_assigns_ids_trims_and_edits_in_place() {
        let s = with(&["One", "Two"]);
        assert_eq!(s.prompts.len(), 2);
        for p in &s.prompts {
            assert!(p.id.starts_with("prompt-") && p.id.len() > 20, "{}", p.id);
            assert!(!p.builtin);
        }
        assert_ne!(s.prompts[0].id, s.prompts[1].id);
        let mut edited = s.prompts[1].clone();
        edited.name = "  Two, renamed  ".into();
        edited.prompt = " New prompt ".into();
        let s2 = s.upsert(&edited).unwrap();
        assert_eq!(s2.prompts.len(), 2);
        assert_eq!(s2.prompts[1].id, edited.id);
        assert_eq!(s2.prompts[1].name, "Two, renamed");
        assert_eq!(s2.prompts[1].prompt, "New prompt");
        let list = s2.list();
        assert_eq!(list.len(), 6);
        assert!(list[..4].iter().all(|a| a.builtin));
    }

    #[test]
    fn built_ins_cannot_be_edited_or_deleted() {
        let s = QuickActionSettings::default();
        let mut email = builtin::all()[0].clone();
        email.prompt = "Changed".into();
        assert!(s.upsert(&email).unwrap_err().contains("Duplicate"));
        assert!(s.remove(builtin::FOLLOW_UP_EMAIL).is_err());
    }

    #[test]
    fn deleting_removes_only_that_prompt() {
        let s = with(&["One", "Two"]);
        let id = s.prompts[0].id.clone();
        let s2 = s.remove(&id).unwrap();
        assert_eq!(s2.prompts.len(), 1);
        assert_eq!(s2.prompts[0].name, "Two");
        assert!(s2.remove(&id).is_err());
    }

    #[test]
    fn at_most_fifty_prompts() {
        let names: Vec<String> = (1..=MAX_PROMPTS).map(|i| format!("P{}", i)).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let s = with(&refs);
        assert_eq!(s.prompts.len(), MAX_PROMPTS);
        assert!(s
            .upsert(&prompt("One more"))
            .unwrap_err()
            .contains("at most 50"));
        // Editing one of the fifty still works.
        let mut first = s.prompts[0].clone();
        first.prompt = "changed".into();
        assert!(s.upsert(&first).is_ok());
    }

    #[test]
    fn old_and_partial_files_load_leniently() {
        let empty = (QuickActionSettings::default(), 0);
        assert_eq!(from_value(None), empty);
        assert_eq!(from_value(Some(json!({}))), empty);
        assert_eq!(from_value(Some(json!({"prompts": "nonsense"}))), empty);
        let (s, skipped) = from_value(Some(json!({
            "prompts": [
                {"id": "prompt-1", "name": "Good", "prompt": "p", "input": "summary", "output": "document", "builtin": true},
                {"id": "prompt-2", "name": "No prompt field"},
                {"id": "builtin-follow-up-email", "name": "Fake", "prompt": "p", "input": "all", "output": "document"}
            ],
            "unknown_future_field": 1
        })));
        assert_eq!(skipped, 2);
        assert_eq!(s.prompts.len(), 1);
        assert_eq!(s.prompts[0].id, "prompt-1");
        assert!(!s.prompts[0].builtin, "a stored entry is never a built-in");
    }

    #[test]
    fn a_stored_prompt_without_an_id_is_left_out() {
        // Its id would change at every load, so the menu and the run would disagree.
        let (s, skipped) = from_value(Some(json!({
            "prompts": [
                {"name": "No id", "prompt": "p", "input": "all", "output": "document"},
                {"id": "  ", "name": "Blank id", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-1", "name": "Good", "prompt": "p", "input": "all", "output": "document"}
            ]
        })));
        assert_eq!(skipped, 2);
        let names: Vec<&str> = s.prompts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Good"]);
        assert_eq!(from_value(Some(json!({"prompts": [{"name": "No id", "prompt": "p", "input": "all", "output": "document"}]}))).0, QuickActionSettings::default());
    }

    #[test]
    fn invalid_stored_prompts_are_left_out_and_never_block_saving_the_others() {
        let (s, skipped) = from_value(Some(json!({
            "prompts": [
                {"id": "prompt-1", "name": "Good", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-2", "name": "Bad/name", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-3", "name": "Empty prompt", "prompt": " ", "input": "all", "output": "document"},
                {"id": "prompt-4", "name": "Odd input", "prompt": "p", "input": "audio", "output": "document"},
                {"id": "prompt-5", "name": "GOOD", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-6", "name": "Slack update", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-1", "name": "Same id", "prompt": "p", "input": "all", "output": "document"},
                {"id": "prompt-7", "name": "Also good", "prompt": "p", "input": "all", "output": "document"}
            ]
        })));
        assert_eq!(skipped, 6);
        let ids: Vec<&str> = s.prompts.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["prompt-1", "prompt-7"]);
        assert_eq!(s.validate(), Ok(()));
        // Saving another prompt works.
        let next = s.upsert(&prompt("New one")).unwrap();
        assert_eq!(next.prompts.len(), 3);
    }

    #[test]
    fn stored_prompts_past_the_fiftieth_are_left_out() {
        let entries: Vec<Value> = (1..=MAX_PROMPTS + 2)
            .map(|i| json!({"id": format!("prompt-{}", i), "name": format!("P{}", i), "prompt": "p", "input": "all", "output": "document"}))
            .collect();
        let (s, skipped) = from_value(Some(json!({ "prompts": entries })));
        assert_eq!(s.prompts.len(), MAX_PROMPTS);
        assert_eq!(skipped, 2);
        assert_eq!(s.prompts.last().unwrap().name, "P50");
    }

    #[test]
    fn import_adds_valid_entries_with_new_ids_and_reports_counts() {
        let s = with(&["Haiku"]);
        let text = json!({
            "notewright_quick_actions": 1,
            "prompts": [
                {"name": "Board update", "prompt": "Write it.", "input": "all", "output": "document"},
                {"name": "haiku", "prompt": "Other.", "input": "summary", "output": "document"},
                {"name": "Slack update", "prompt": "Other.", "input": "summary", "output": "document"},
                {"name": "Tighten", "prompt": "Shorter.", "input": "summary", "output": "replace_summary"}
            ]
        })
        .to_string();
        let (next, report) = s.import(&text).unwrap();
        assert_eq!(
            report,
            ImportReport {
                imported: 2,
                skipped: 2,
                message: "Imported 2, skipped 2 (name already used)".into()
            }
        );
        let names: Vec<&str> = next.prompts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Haiku", "Board update", "Tighten"]);
        assert!(next.prompts[1].id.starts_with("prompt-"));
        assert_ne!(next.prompts[1].id, next.prompts[2].id);
        let (_, again) = next.import(&text).unwrap();
        assert_eq!(again.imported, 0);
        assert_eq!(again.message, "Imported 0, skipped 4 (name already used)");
    }

    #[test]
    fn a_file_of_the_wrong_shape_is_rejected_and_changes_nothing() {
        let s = with(&["Haiku"]);
        for bad in [
            "not json".to_string(),
            "[]".to_string(),
            json!({"prompts": []}).to_string(),
            json!({"notewright_quick_actions": "1", "prompts": []}).to_string(),
            json!({"notewright_quick_actions": 1}).to_string(),
            json!({"notewright_quick_actions": 1, "prompts": [{"name": "x", "prompt": "y", "input": "all"}]}).to_string(),
            json!({"notewright_quick_actions": 1, "prompts": [{"name": "x", "prompt": "y", "input": "all", "output": "document", "path": "/etc"}]}).to_string(),
            json!({"notewright_quick_actions": 1, "prompts": [], "extra": true}).to_string(),
        ] {
            assert_eq!(
                s.import(&bad).unwrap_err(),
                "This is not a Notewright quick actions file. Nothing was imported.",
                "{}",
                bad
            );
        }
        let newer = json!({"notewright_quick_actions": 2, "prompts": []}).to_string();
        assert!(s.import(&newer).unwrap_err().contains("newer version"));
    }

    #[test]
    fn an_invalid_entry_rejects_the_whole_file() {
        let s = QuickActionSettings::default();
        let text = json!({
            "notewright_quick_actions": 1,
            "prompts": [
                {"name": "Fine", "prompt": "p", "input": "all", "output": "document"},
                {"name": "Bad/name", "prompt": "p", "input": "all", "output": "document"}
            ]
        })
        .to_string();
        let error = s.import(&text).unwrap_err();
        assert!(error.starts_with("Quick action 2 in the file"), "{}", error);
        assert!(error.contains("these characters: /"), "{}", error);
        assert!(error.ends_with("Nothing was imported."), "{}", error);
    }

    #[test]
    fn import_never_goes_over_fifty() {
        let names: Vec<String> = (1..=49).map(|i| format!("P{}", i)).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let s = with(&refs);
        let text = json!({
            "notewright_quick_actions": 1,
            "prompts": [
                {"name": "A", "prompt": "p", "input": "all", "output": "document"},
                {"name": "B", "prompt": "p", "input": "all", "output": "document"}
            ]
        })
        .to_string();
        assert!(s.import(&text).unwrap_err().contains("more than 50"));
    }

    #[test]
    fn export_then_import_round_trips() {
        let mut s = with(&["Haiku", "Board update"]);
        s.prompts[1].input = INPUT_TRANSCRIPT.into();
        s.prompts[1].output = OUTPUT_REPLACE_SUMMARY.into();
        let text = s.export().unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["notewright_quick_actions"], 1);
        assert_eq!(
            value["prompts"][1],
            json!({"name": "Board update", "prompt": "Write a haiku about the meeting.", "input": "transcript", "output": "replace_summary"})
        );
        assert!(
            value["prompts"][0].get("id").is_none(),
            "ids are not exported"
        );
        let (fresh, report) = QuickActionSettings::default().import(&text).unwrap();
        assert_eq!(report.imported, 2);
        let strip = |s: &QuickActionSettings| -> Vec<(String, String, String, String)> {
            s.prompts
                .iter()
                .map(|p| {
                    (
                        p.name.clone(),
                        p.prompt.clone(),
                        p.input.clone(),
                        p.output.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(strip(&fresh), strip(&s));
        assert!(QuickActionSettings::default().export().is_err());
    }
}

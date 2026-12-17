//! FORK: puts a meeting's files into its own folder (`<root>/<ddmmyy hhmm
//! Title>/`), safely. Every file is written as `.<name>.tmp` and renamed into
//! place, so tools watching the folder never see half-written files.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use super::document::{self, FileRefs, MeetingDoc};
use super::naming;
use super::settings::ExportSettings;

pub const INDEX_FILE: &str = "meetings.jsonl";

#[derive(Debug, Clone, PartialEq)]
pub enum ExportError {
    /// A destination folder is missing or cannot be written to (unplugged
    /// drive, cloud drive not mounted, no permission). Queue and retry.
    Unavailable(Unavailable),
    /// Anything else. Not retried automatically until the next launch.
    Failed(String),
}

/// Why a destination could not be used.
#[derive(Debug, Clone, PartialEq)]
pub struct Unavailable {
    /// For the user: may name the folder, which is named after the meeting.
    pub message: String,
    /// What went wrong, with no path: safe to log (final review N2).
    pub kind: String,
}

fn unavailable(message: String, kind: impl Into<String>) -> ExportError {
    ExportError::Unavailable(Unavailable {
        message,
        kind: kind.into(),
    })
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Unavailable(u) => write!(f, "{}", u.message),
            ExportError::Failed(m) => write!(f, "{}", m),
        }
    }
}

/// Sub-folder of a meeting folder holding the recording's own files.
pub const RAW_DIR: &str = "raw";
/// FORK: F11 - sub-folder of a meeting folder holding saved quick-action results.
pub const OUTPUTS_DIR: &str = "outputs";

#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub base_name: String,
    /// The meeting's own folder.
    pub meeting_dir: PathBuf,
    /// `<meeting folder>/raw`: audio, the app's recording files, `meeting.json`.
    pub raw_dir: PathBuf,
    pub summary: Option<PathBuf>,
    pub transcript: Option<PathBuf>,
    pub metadata: Option<PathBuf>,
    pub audio: Option<PathBuf>,
    /// F9: `notes.md`.
    pub notes: Option<PathBuf>,
    /// The line appended to `meetings.jsonl`.
    pub index_line: Value,
}

/// Where a meeting's files are before this export.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Existing {
    /// The meeting's folder from its last export, if it had one. Renamed when
    /// the title has changed since.
    pub previous_dir: Option<PathBuf>,
    /// Notewright's working folder. A recording inside it is moved into the
    /// meeting folder; a recording anywhere else (older versions' folders) is
    /// copied and the original is left alone.
    pub working_dir: Option<PathBuf>,
}

/// The folder one meeting lives in: `<root>/[<year>/[<month>/]]<base name>`.
pub fn meeting_dir(doc: &MeetingDoc, settings: &ExportSettings, base_name: &str) -> PathBuf {
    settings
        .root_path()
        .join(naming::structure_subdir(
            settings.structure,
            doc.start.naive_local(),
        ))
        .join(base_name)
}

/// A destination folder is usable if it exists, or if its parent exists and it
/// can be created. Requiring the parent stops us from silently re-creating a
/// whole path on the internal disk when a drive or cloud mount is missing.
fn ensure_destination(dir: &Path, label: &str) -> Result<(), ExportError> {
    if dir.is_dir() {
        return Ok(());
    }
    if dir.exists() {
        return Err(unavailable(
            format!("{} is not a folder: {}", label, dir.display()),
            "not a folder",
        ));
    }
    let parent_ok = dir.parent().map(Path::is_dir).unwrap_or(false);
    if !parent_ok {
        return Err(unavailable(
            format!("{} is not available: {}", label, dir.display()),
            "not available",
        ));
    }
    std::fs::create_dir(dir).map_err(|e| {
        unavailable(
            format!("{} could not be created: {} ({})", label, dir.display(), e),
            e.kind().to_string(),
        )
    })
}

/// Checks that the meetings folder can be used.
pub fn check_destinations(settings: &ExportSettings) -> Result<(), ExportError> {
    ensure_destination(&settings.root_path(), "The meetings folder")
}

fn io_unavailable(what: &Path, e: std::io::Error) -> ExportError {
    unavailable(
        format!("Could not write {}: {}", what.display(), e),
        e.kind().to_string(),
    )
}

/// Picks the folder name for a meeting: the plain name, or ` (2)`, ` (3)`...
/// if another meeting already uses it. A folder already holding this same
/// meeting is reused.
pub fn choose_base_name(
    doc: &MeetingDoc,
    settings: &ExportSettings,
    previous_dir: Option<&Path>,
) -> String {
    let base = naming::base_name(doc.start.naive_local(), &doc.title);
    for attempt in 1..=999 {
        let candidate = naming::with_suffix(&base, attempt);
        let dir = meeting_dir(doc, settings, &candidate);
        let ours = previous_dir == Some(dir.as_path()) || folder_belongs_to(&dir, &doc.meeting_id);
        if !dir.exists() || ours {
            return candidate;
        }
    }
    format!("{} ({})", base, doc.meeting_id)
}

fn metadata_belongs_to(metadata: &Path, meeting_id: &str) -> bool {
    std::fs::read_to_string(metadata)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|v| {
            v.get("meeting_id")
                .and_then(Value::as_str)
                .map(|id| id == meeting_id)
        })
        .unwrap_or(false)
}

/// True if `dir` holds this meeting: its `meeting.json` (in `raw/`, or
/// beside the summary for older versions) names the meeting's id. The same
/// test [`choose_base_name`] uses to reuse a folder.
pub fn folder_belongs_to(dir: &Path, meeting_id: &str) -> bool {
    metadata_belongs_to(&dir.join(RAW_DIR).join("meeting.json"), meeting_id)
        || metadata_belongs_to(&dir.join("meeting.json"), meeting_id)
}

/// What a folder's `meeting.json` files say about whose it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FolderOwner {
    /// No `meeting.json` at all ("Export metadata" was switched off).
    NoMetadata,
    /// Every `meeting.json` there names this meeting.
    This,
    /// A `meeting.json` there names another meeting, or cannot be read.
    Other,
}

/// Whose `dir` is, by its `meeting.json` (in `raw/`, or beside the summary
/// for older versions). Stricter than [`folder_belongs_to`]: any
/// `meeting.json` that does not name this meeting makes it another's.
pub fn folder_owner(dir: &Path, meeting_id: &str) -> FolderOwner {
    let files = [
        dir.join(RAW_DIR).join("meeting.json"),
        dir.join("meeting.json"),
    ];
    let present: Vec<&PathBuf> = files.iter().filter(|f| f.exists()).collect();
    if present.is_empty() {
        FolderOwner::NoMetadata
    } else if present.iter().all(|f| metadata_belongs_to(f, meeting_id)) {
        FolderOwner::This
    } else {
        FolderOwner::Other
    }
}

/// Path of `to` as it should be written inside a file living in `from_dir`.
pub fn relative_ref(from_dir: &Path, to: &Path) -> String {
    let from: Vec<Component> = from_dir.components().collect();
    let target: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&target).take_while(|(a, b)| a == b).count();
    // Only the root in common: an absolute path is clearer than a long ../ chain.
    if common <= 1 && from.len() > 1 {
        return to.to_string_lossy().to_string();
    }
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for part in &target[common..] {
        out.push(part.as_os_str());
    }
    out.to_string_lossy().to_string()
}

fn same_size(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.len() == b.len(),
        _ => false,
    }
}

fn tmp_name(dest: &Path) -> PathBuf {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    dest.with_file_name(format!(".{}.tmp", name))
}

/// Writes `bytes` to `dest` via a hidden temporary file in the same folder,
/// so tools watching the folder never see a half-written file.
pub(crate) fn write_file_atomically(dest: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let tmp = tmp_name(dest);
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_unavailable(dest, e)
    })?;
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_unavailable(dest, e)
    })
}

fn copy_file_atomically(source: &Path, dest: &Path) -> Result<(), ExportError> {
    let tmp = tmp_name(dest);
    std::fs::copy(source, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_unavailable(dest, e)
    })?;
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_unavailable(dest, e)
    })
}

/// Moves one file. A plain rename when both are on the same disk; otherwise
/// copy, check the size, then remove the original.
fn move_file(source: &Path, dest: &Path) -> Result<(), ExportError> {
    if std::fs::rename(source, dest).is_ok() {
        return Ok(());
    }
    copy_file_atomically(source, dest)?;
    if !same_size(source, dest) {
        return Err(unavailable(
            format!(
                "Could not move {}: the copy is incomplete",
                source.display()
            ),
            "incomplete copy",
        ));
    }
    std::fs::remove_file(source).map_err(|e| io_unavailable(source, e))
}

fn move_dir(source: &Path, dest: &Path) -> Result<(), ExportError> {
    if std::fs::rename(source, dest).is_ok() {
        return Ok(());
    }
    std::fs::create_dir_all(dest).map_err(|e| io_unavailable(dest, e))?;
    for entry in std::fs::read_dir(source).map_err(|e| io_unavailable(source, e))? {
        let entry = entry.map_err(|e| io_unavailable(source, e))?;
        let to = dest.join(entry.file_name());
        if entry.path().is_dir() {
            move_dir(&entry.path(), &to)?;
        } else {
            move_file(&entry.path(), &to)?;
        }
    }
    std::fs::remove_dir(source).map_err(|e| io_unavailable(source, e))
}

/// True if the recording in `source` belongs to Notewright's current layout and
/// should be moved rather than copied.
fn should_move(source: &Path, working_dir: Option<&Path>) -> bool {
    working_dir.map(|w| source.starts_with(w)).unwrap_or(false)
        || source.file_name().map(|n| n == RAW_DIR).unwrap_or(false)
}

/// Brings the recording's own files (audio, `metadata.json`,
/// `transcripts.json`...) into `raw`.
fn transfer_recording(source: &Path, raw: &Path, moving: bool) -> Result<(), ExportError> {
    if source == raw || !source.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(source).map_err(|e| io_unavailable(source, e))? {
        let entry = entry.map_err(|e| io_unavailable(source, e))?;
        let from = entry.path();
        let to = raw.join(entry.file_name());
        if entry.file_name().to_string_lossy().ends_with(".tmp") {
            continue;
        }
        match (moving, from.is_dir()) {
            (true, true) => move_dir(&from, &to)?,
            (true, false) => move_file(&from, &to)?,
            (false, true) => {}
            (false, false) => {
                if !same_size(&from, &to) {
                    copy_file_atomically(&from, &to)?;
                }
            }
        }
    }
    if moving {
        let _ = std::fs::remove_dir(source);
        // A recording that came out of another meeting folder (the meetings
        // folder was changed): clear what is left of the old folder.
        if let Some(old) = source.parent().filter(|_| should_move(source, None)) {
            if Some(old) != raw.parent() {
                let _ = std::fs::remove_file(old.join("summary.md"));
                let _ = std::fs::remove_file(old.join("transcript.md"));
                let _ = std::fs::remove_dir(old);
            }
        }
    }
    Ok(())
}

/// The recording's audio file inside `raw`: any `audio.*`.
pub(crate) fn find_audio(raw: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(raw)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_stem().map(|s| s == "audio").unwrap_or(false))
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// Puts one meeting into its folder and returns what is there.
///
/// ```text
/// <root>/<ddmmyy hhmm Title>/
///     raw/            audio.mp4, metadata.json, transcripts.json, meeting.json
///     transcript.md
///     summary.md
///     notes.md        (F9, when I wrote notes)
/// ```
///
/// Does not touch `meetings.jsonl`; call [`append_index`] with the result.
pub fn write_export(
    doc: &MeetingDoc,
    settings: &ExportSettings,
    base_name: &str,
    existing: &Existing,
) -> Result<Written, ExportError> {
    check_destinations(settings)?;
    let root = settings.root_path();
    let dir = meeting_dir(doc, settings, base_name);
    let raw = dir.join(RAW_DIR);
    let parent = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::create_dir_all(&parent).map_err(|e| io_unavailable(&parent, e))?;

    // The title changed since the last export: the folder follows it.
    let mut recording_dir = doc.recording_dir.clone();
    if let Some(previous) = existing.previous_dir.as_deref() {
        if previous != dir && previous.is_dir() && !dir.exists() {
            std::fs::rename(previous, &dir).map_err(|e| io_unavailable(&dir, e))?;
            recording_dir = recording_dir.map(|r| match r.strip_prefix(previous) {
                Ok(rest) => dir.join(rest),
                Err(_) => r,
            });
        }
    }
    if !dir.is_dir() {
        std::fs::create_dir(&dir).map_err(|e| io_unavailable(&dir, e))?;
    }
    if !raw.is_dir() {
        std::fs::create_dir(&raw).map_err(|e| io_unavailable(&raw, e))?;
    }
    if let Some(source) = recording_dir.as_deref() {
        let moving = should_move(source, existing.working_dir.as_deref());
        transfer_recording(source, &raw, moving)?;
    }

    let summary = dir.join("summary.md");
    let transcript = dir.join("transcript.md");
    let notes = dir.join("notes.md");
    let metadata = raw.join("meeting.json");
    let audio = find_audio(&raw);

    let has_summary = doc
        .summary_markdown
        .as_deref()
        .map(|m| !m.trim().is_empty())
        .unwrap_or(false);
    // A file that is not (re)written this time may still exist from an earlier
    // export; keep pointing at it rather than reporting it as absent.
    let want_summary = settings.export_summary && has_summary;
    let want_transcript = settings.export_transcript;
    let want_metadata = settings.export_metadata;
    let has_notes = doc.notes.as_ref().map(|n| !n.is_blank()).unwrap_or(false);
    let want_notes = settings.export_notes && has_notes;
    let summary_path = (want_summary || summary.is_file()).then(|| summary.clone());
    let transcript_path = (want_transcript || transcript.is_file()).then(|| transcript.clone());
    let metadata_path = (want_metadata || metadata.is_file()).then(|| metadata.clone());
    let notes_path = (want_notes || notes.is_file()).then(|| notes.clone());
    // FORK: F11 - one file per saved quick-action result, in `outputs/`.
    let outputs_dir = dir.join(OUTPUTS_DIR);
    let want_outputs = settings.export_outputs;
    let output_paths: Vec<Option<PathBuf>> = doc
        .outputs
        .iter()
        .map(|o| {
            let path = outputs_dir.join(output_file_name(&o.name));
            (want_outputs || path.is_file()).then_some(path)
        })
        .collect();

    let refs_for = |from_dir: &Path| FileRefs {
        summary: summary_path.as_deref().map(|p| relative_ref(from_dir, p)),
        transcript: transcript_path
            .as_deref()
            .map(|p| relative_ref(from_dir, p)),
        audio: audio.as_deref().map(|p| relative_ref(from_dir, p)),
        notes: notes_path.as_deref().map(|p| relative_ref(from_dir, p)),
        outputs: output_paths
            .iter()
            .map(|p| p.as_deref().map(|p| relative_ref(from_dir, p)))
            .collect(),
    };

    if want_summary {
        if let Some(text) = document::summary_md(doc, &refs_for(&dir)) {
            write_file_atomically(&summary, text.as_bytes())?;
        }
    }
    if want_transcript {
        let text = document::transcript_md(doc, &refs_for(&dir));
        write_file_atomically(&transcript, text.as_bytes())?;
    }
    if want_notes {
        if let Some(text) = document::notes_md(doc, &refs_for(&dir)) {
            write_file_atomically(&notes, text.as_bytes())?;
        }
    }
    if want_outputs {
        write_outputs(doc, &outputs_dir, &refs_for(&outputs_dir))?;
    }
    if want_metadata {
        let value = document::meeting_json(doc, &refs_for(&raw));
        let mut text = serde_json::to_string_pretty(&value)
            .map_err(|e| ExportError::Failed(format!("Could not build meeting.json: {}", e)))?;
        text.push('\n');
        write_file_atomically(&metadata, text.as_bytes())?;
        // Older versions kept meeting.json next to the summary.
        let old = dir.join("meeting.json");
        if metadata_belongs_to(&old, &doc.meeting_id) {
            let _ = std::fs::remove_file(old);
        }
    }

    let rel = |p: Option<&Path>| -> Value {
        match p {
            Some(p) => json!(relative_to_root(&root, p)),
            None => Value::Null,
        }
    };
    let index_line = json!({
        "id": doc.meeting_id,
        "title": doc.title,
        "start": doc.start.format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        "end": doc.end.map(|e| e.format("%Y-%m-%dT%H:%M:%S%:z").to_string()),
        "source": doc.source,
        "summary_status": doc.summary_status.as_str(),
        "open_actions": doc.actions.iter().filter(|a| !a.done).count(), // FORK: F10
        "paths": {
            "dir": rel(Some(&dir)),
            "raw": rel(Some(&raw)),
            "summary": rel(summary_path.as_deref()),
            "transcript": rel(transcript_path.as_deref()),
            "metadata": rel(metadata_path.as_deref()),
            "notes": rel(notes_path.as_deref()),
            "audio": rel(audio.as_deref()),
        },
        "updated": doc.updated.format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
    });

    Ok(Written {
        base_name: base_name.to_string(),
        meeting_dir: dir,
        raw_dir: raw,
        summary: summary_path,
        transcript: transcript_path,
        metadata: metadata_path,
        audio,
        notes: notes_path,
        index_line,
    })
}

/// FORK: F11 - `<name>.md`, the name passed through the export's sanitiser so
/// no path separator or `..` can reach the file system (saved names are
/// already validated to come through unchanged).
pub fn output_file_name(name: &str) -> String {
    format!("{}.md", naming::sanitize_title(name))
}

/// FORK: F11 - writes `outputs/<name>.md` for every saved result, then puts
/// in the Trash any `.md` file directly in `outputs/` that no saved result
/// names any more (deleted, or saved under another name), and removes the
/// folder when it is left empty. Nothing else in the folder is touched.
fn write_outputs(doc: &MeetingDoc, outputs_dir: &Path, refs: &FileRefs) -> Result<(), ExportError> {
    if !doc.outputs.is_empty() && !outputs_dir.is_dir() {
        std::fs::create_dir(outputs_dir).map_err(|e| io_unavailable(outputs_dir, e))?;
    }
    let mut current = Vec::new();
    for output in &doc.outputs {
        let file = output_file_name(&output.name);
        let text = document::output_md(doc, output, refs);
        write_file_atomically(&outputs_dir.join(&file), text.as_bytes())?;
        current.push(file.to_lowercase());
    }
    let Ok(entries) = std::fs::read_dir(outputs_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        // Compared ignoring case: macOS folders usually are, and saved names are unique that way.
        let stale = path.is_file()
            && name.ends_with(".md")
            && !name.starts_with('.')
            && !current.contains(&name.to_lowercase());
        if stale {
            if let Err(e) = trash_file(&path) {
                // The file is named after the output and sits in the
                // meeting's folder, named after its title: no path logged.
                log::warn!(
                    "Could not move an old output file of meeting {} to the Trash: {}",
                    doc.meeting_id,
                    e
                );
            }
        }
    }
    if std::fs::read_dir(outputs_dir)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false)
    {
        let _ = std::fs::remove_dir(outputs_dir);
    }
    Ok(())
}

/// FORK: F11 - an output file no longer saved goes to the Trash, not away for good.
#[cfg(not(test))]
fn trash_file(path: &Path) -> Result<(), String> {
    super::service::move_to_trash(path)
}

/// Tests must not fill the real Trash.
#[cfg(test)]
fn trash_file(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Paths inside the export root are stored relative to it, so the index stays
/// valid if the whole folder is moved; anything outside is stored in full.
fn relative_to_root(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string_lossy().to_string())
}

/// Appends one line to `<root>/meetings.jsonl`. Readers take the latest line
/// per `id`.
pub fn append_index(root: &Path, line: &Value) -> Result<(), ExportError> {
    write_index_line(root, line, true)
}

/// Like [`append_index`], but never creates the index: with no
/// `meetings.jsonl` in `root` there is nothing to add to, and the error kind
/// is "entity not found" (final review N4).
pub fn append_to_existing_index(root: &Path, line: &Value) -> Result<(), ExportError> {
    write_index_lines(root, std::slice::from_ref(line), false)
}

/// Like [`append_to_existing_index`], for several lines in one write.
pub fn append_lines_to_existing_index(root: &Path, lines: &[Value]) -> Result<(), ExportError> {
    write_index_lines(root, lines, false)
}

fn write_index_line(root: &Path, line: &Value, create: bool) -> Result<(), ExportError> {
    write_index_lines(root, std::slice::from_ref(line), create)
}

fn write_index_lines(root: &Path, lines: &[Value], create: bool) -> Result<(), ExportError> {
    let path = root.join(INDEX_FILE);
    let mut text = String::new();
    for line in lines {
        text.push_str(
            &serde_json::to_string(line)
                .map_err(|e| ExportError::Failed(format!("Could not build index line: {}", e)))?,
        );
        text.push('\n');
    }
    let mut file = std::fs::OpenOptions::new()
        .create(create)
        .append(true)
        .open(&path)
        .map_err(|e| io_unavailable(&path, e))?;
    // One write call, so concurrent readers never see a partial line.
    file.write_all(text.as_bytes())
        .map_err(|e| io_unavailable(&path, e))
}

#[cfg(test)]
mod tests {
    use super::super::document::test_support::*;
    use super::super::document::SummaryStatus;
    use super::super::settings::FolderStructure;
    use super::*;

    fn settings(root: &Path) -> ExportSettings {
        ExportSettings {
            root: root.to_string_lossy().to_string(),
            ..Default::default()
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        out.sort();
        out
    }

    fn export(doc: &MeetingDoc, s: &ExportSettings, base: &str) -> Written {
        write_export(doc, s, base, &Existing::default()).unwrap()
    }

    /// A finished recording as the recorder leaves it.
    fn recording(parent: &Path, name: &str) -> PathBuf {
        let dir = parent.join(name);
        std::fs::create_dir_all(dir.join(".checkpoints")).unwrap();
        std::fs::write(dir.join("audio.mp4"), b"fake audio bytes").unwrap();
        std::fs::write(dir.join("metadata.json"), b"{}").unwrap();
        std::fs::write(dir.join("transcripts.json"), b"[]").unwrap();
        dir
    }

    const BASE: &str = "031226 1405 Hustle Badger weekly sync";

    #[test]
    fn a_meeting_gets_one_folder_with_raw_inside_and_no_temp_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let s = settings(&root);
        let doc = sample_doc();

        let base = choose_base_name(&doc, &s, None);
        assert_eq!(base, BASE);
        let written = export(&doc, &s, &base);

        assert_eq!(written.meeting_dir, root.join(BASE));
        assert_eq!(written.raw_dir, root.join(BASE).join("raw"));
        assert_eq!(names(&root), vec![BASE]);
        assert_eq!(
            names(&root.join(BASE)),
            vec!["raw", "summary.md", "transcript.md"]
        );
        assert_eq!(names(&written.raw_dir), vec!["meeting.json"]);
        let summary = std::fs::read_to_string(root.join(BASE).join("summary.md")).unwrap();
        assert!(summary.contains("transcript_file: \"transcript.md\""));
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(written.metadata.unwrap()).unwrap())
                .unwrap();
        assert_eq!(json["meeting_id"], "meeting-1234");
        assert_eq!(json["audio_file"], Value::Null);
        assert_eq!(json["summary_file"], "../summary.md");
        assert_eq!(written.index_line["paths"]["dir"], BASE);
        assert_eq!(
            written.index_line["paths"]["summary"],
            format!("{}/summary.md", BASE)
        );
        assert_eq!(
            written.index_line["paths"]["metadata"],
            format!("{}/raw/meeting.json", BASE)
        );
    }

    #[test]
    fn a_new_recording_is_moved_out_of_the_working_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let working = tmp.path().join("working");
        let source = recording(&working, "Meeting 1");
        let mut s = settings(&root);
        s.structure = FolderStructure::YearMonth;
        let mut doc = sample_doc();
        doc.recording_dir = Some(source.clone());
        let existing = Existing {
            previous_dir: None,
            working_dir: Some(working.clone()),
        };

        let written = write_export(&doc, &s, BASE, &existing).unwrap();

        let dir = root.join("2026").join("12").join(BASE);
        assert_eq!(written.meeting_dir, dir);
        assert_eq!(
            names(&dir.join("raw")),
            vec![
                ".checkpoints",
                "audio.mp4",
                "meeting.json",
                "metadata.json",
                "transcripts.json"
            ]
        );
        assert_eq!(
            std::fs::read(dir.join("raw").join("audio.mp4")).unwrap(),
            b"fake audio bytes"
        );
        assert!(!source.exists(), "nothing is left in the working folder");
        assert_eq!(written.audio, Some(dir.join("raw").join("audio.mp4")));
        assert_eq!(
            written.index_line["paths"]["audio"],
            format!("2026/12/{}/raw/audio.mp4", BASE)
        );
        let json: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("raw").join("meeting.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(json["audio_file"], "audio.mp4");
    }

    #[test]
    fn a_recording_from_an_older_version_is_copied_and_the_original_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let movies = tmp.path().join("Movies").join("Notewright");
        let source = recording(&movies, "Meeting 03_12_26");
        let mut doc = sample_doc();
        doc.recording_dir = Some(source.clone());
        let existing = Existing {
            previous_dir: None,
            working_dir: Some(tmp.path().join("working")),
        };

        let written = write_export(&doc, &settings(&root), BASE, &existing).unwrap();

        assert_eq!(
            names(&written.raw_dir),
            vec![
                "audio.mp4",
                "meeting.json",
                "metadata.json",
                "transcripts.json"
            ]
        );
        assert_eq!(
            std::fs::read(source.join("audio.mp4")).unwrap(),
            b"fake audio bytes",
            "the original is left alone"
        );
        // Doing it again changes nothing.
        write_export(&doc, &settings(&root), BASE, &existing).unwrap();
        assert_eq!(names(&written.raw_dir).len(), 4);
    }

    #[test]
    fn a_changed_title_renames_the_folder_and_keeps_everything_in_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let working = tmp.path().join("working");
        let s = settings(&root);
        let mut doc = sample_doc();
        doc.recording_dir = Some(recording(&working, "Meeting 1"));
        let mut existing = Existing {
            previous_dir: None,
            working_dir: Some(working),
        };
        let first = write_export(&doc, &s, BASE, &existing).unwrap();
        // A file another tool put in the folder must survive.
        std::fs::write(first.meeting_dir.join("my-notes.txt"), "mine").unwrap();

        doc.title = "Renamed meeting".into();
        doc.summary_markdown = Some("New summary".into());
        doc.recording_dir = Some(first.raw_dir.clone());
        existing.previous_dir = Some(first.meeting_dir.clone());
        let name = choose_base_name(&doc, &s, existing.previous_dir.as_deref());
        assert_eq!(name, "031226 1405 Renamed meeting");
        let written = write_export(&doc, &s, &name, &existing).unwrap();

        assert_eq!(names(&root), vec![name.clone()], "one folder, renamed");
        let dir = root.join(&name);
        assert_eq!(
            names(&dir),
            vec!["my-notes.txt", "raw", "summary.md", "transcript.md"]
        );
        assert!(dir.join("raw").join("audio.mp4").is_file());
        let summary = std::fs::read_to_string(dir.join("summary.md")).unwrap();
        assert!(summary.contains("title: \"Renamed meeting\""));
        assert!(summary.contains("# Renamed meeting\n\nNew summary\n"));
        assert!(!summary.contains("Ship on Friday"));
        assert_eq!(written.index_line["title"], "Renamed meeting");
        assert_eq!(written.index_line["paths"]["dir"], name);
    }

    #[test]
    fn an_export_from_an_older_version_is_brought_into_the_new_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let old = root.join("2026-12-03 1405 - Hustle Badger weekly sync");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("meeting.json"), r#"{"meeting_id":"meeting-1234"}"#).unwrap();
        std::fs::write(old.join("transcript.md"), "old").unwrap();
        let movies = tmp.path().join("Movies");
        let mut doc = sample_doc();
        doc.recording_dir = Some(recording(&movies, "Meeting 03_12_26"));
        let existing = Existing {
            previous_dir: Some(old.clone()),
            working_dir: Some(tmp.path().join("working")),
        };
        let s = settings(&root);

        let name = choose_base_name(&doc, &s, existing.previous_dir.as_deref());
        let written = write_export(&doc, &s, &name, &existing).unwrap();

        assert_eq!(names(&root), vec![BASE]);
        assert_eq!(
            names(&written.meeting_dir),
            vec!["raw", "summary.md", "transcript.md"]
        );
        assert!(written.raw_dir.join("audio.mp4").is_file());
        assert!(written.raw_dir.join("meeting.json").is_file());
        assert!(movies.join("Meeting 03_12_26").join("audio.mp4").is_file());
    }

    #[test]
    fn missing_summary_writes_the_transcript_and_gains_the_summary_later() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let mut doc = sample_doc();
        doc.summary_markdown = None;
        doc.summary_status = SummaryStatus::Missing;

        let written = export(&doc, &settings(&root), BASE);

        assert_eq!(names(&root.join(BASE)), vec!["raw", "transcript.md"]);
        assert_eq!(written.summary, None);
        assert_eq!(written.index_line["summary_status"], "missing");
        assert_eq!(written.index_line["paths"]["summary"], Value::Null);

        doc.summary_markdown = Some("Late summary".into());
        doc.summary_status = SummaryStatus::Generated;
        let written = export(&doc, &settings(&root), BASE);
        assert_eq!(
            names(&root.join(BASE)),
            vec!["raw", "summary.md", "transcript.md"]
        );
        assert_eq!(written.index_line["summary_status"], "generated");
    }

    #[test]
    fn notes_get_their_own_file_and_are_linked_from_the_others() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let mut s = settings(&root);
        let mut doc = sample_doc();
        let written = export(&doc, &s, BASE);
        assert_eq!(written.notes, None);
        assert_eq!(
            names(&root.join(BASE)),
            vec!["raw", "summary.md", "transcript.md"]
        );

        doc.notes = Some(crate::fork::notes::Notes {
            markdown: "- pricing: Ed".into(),
            line_times: vec![Some(61.0)],
        });
        let written = export(&doc, &s, BASE);
        assert_eq!(written.notes, Some(root.join(BASE).join("notes.md")));
        assert_eq!(
            names(&root.join(BASE)),
            vec!["notes.md", "raw", "summary.md", "transcript.md"]
        );
        let notes = std::fs::read_to_string(root.join(BASE).join("notes.md")).unwrap();
        assert!(notes.starts_with("---\ntype: meeting-notes\n"));
        assert!(notes.ends_with("- pricing: Ed [00:01:01]\n"), "{}", notes);
        let summary = std::fs::read_to_string(root.join(BASE).join("summary.md")).unwrap();
        assert!(summary.contains("notes_file: \"notes.md\"\n"));
        let json =
            std::fs::read_to_string(root.join(BASE).join("raw").join("meeting.json")).unwrap();
        assert!(json.contains("\"notes_file\": \"../notes.md\""), "{}", json);
        assert_eq!(
            written.index_line["paths"]["notes"],
            format!("{}/notes.md", BASE)
        );

        s.export_notes = false;
        doc.notes.as_mut().unwrap().markdown = "- changed".into();
        export(&doc, &s, BASE);
        let notes = std::fs::read_to_string(root.join(BASE).join("notes.md")).unwrap();
        assert!(
            notes.contains("- pricing: Ed"),
            "switched off: the earlier file is left alone"
        );
    }

    #[test]
    fn unticked_file_types_are_not_written() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let mut s = settings(&root);
        s.export_transcript = false;
        s.export_metadata = false;
        let written = export(&sample_doc(), &s, BASE);
        assert_eq!(names(&root.join(BASE)), vec!["raw", "summary.md"]);
        assert_eq!((written.transcript, written.metadata), (None, None));
        let summary = std::fs::read_to_string(root.join(BASE).join("summary.md")).unwrap();
        assert!(summary.contains("transcript_file: null"));
    }

    #[test]
    fn a_name_taken_by_another_meeting_gets_a_suffix_but_the_same_meeting_reuses_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let s = settings(&root);
        let doc = sample_doc();
        export(&doc, &s, &choose_base_name(&doc, &s, None));

        let mut other = sample_doc();
        other.meeting_id = "meeting-other".into();
        assert_eq!(choose_base_name(&other, &s, None), format!("{} (2)", BASE));
        assert_eq!(
            choose_base_name(&doc, &s, None),
            BASE,
            "same meeting id reuses its folder"
        );

        // A foreign folder with no meeting.json also counts as taken...
        let third = root.join(format!("{} (2)", BASE));
        std::fs::create_dir_all(&third).unwrap();
        assert_eq!(choose_base_name(&other, &s, None), format!("{} (3)", BASE));
        // ...unless it is the folder this meeting was in last time.
        assert_eq!(
            choose_base_name(&other, &s, Some(&third)),
            format!("{} (2)", BASE)
        );
    }

    #[test]
    fn missing_drive_is_unavailable_and_nothing_is_created_or_moved() {
        let tmp = tempfile::tempdir().unwrap();
        // Parent ("Volumes/Unplugged") does not exist, like an unplugged drive.
        let root = tmp
            .path()
            .join("Volumes")
            .join("Unplugged")
            .join("Meetings");
        let working = tmp.path().join("working");
        let mut doc = sample_doc();
        doc.recording_dir = Some(recording(&working, "Meeting 1"));
        let existing = Existing {
            previous_dir: None,
            working_dir: Some(working.clone()),
        };
        let err = write_export(&doc, &settings(&root), BASE, &existing).unwrap_err();
        assert!(matches!(err, ExportError::Unavailable(_)), "{:?}", err);
        assert!(!tmp.path().join("Volumes").exists(), "no phantom folders");
        assert!(working.join("Meeting 1").join("audio.mp4").is_file());
    }

    #[test]
    fn root_is_created_when_only_the_last_folder_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        assert!(!root.exists());
        export(&sample_doc(), &settings(&root), BASE);
        assert!(root.join(BASE).is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn read_only_folder_is_unavailable_and_leaves_no_partial_files() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();

        let err =
            write_export(&sample_doc(), &settings(&root), BASE, &Existing::default()).unwrap_err();
        let listing = names(&root);
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(matches!(err, ExportError::Unavailable(_)), "{:?}", err);
        assert_eq!(listing, Vec::<String>::new());
    }

    #[cfg(unix)]
    #[test]
    fn an_unwritable_index_is_unavailable_with_a_kind_and_no_path() {
        // Final review N2: the kind is what is logged, so it names no path.
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
        let err = append_index(&root, &json!({"id": "m1"})).unwrap_err();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        match err {
            ExportError::Unavailable(u) => {
                assert_eq!(u.kind, "permission denied");
                assert!(u.message.contains("Meetings"), "{}", u.message);
            }
            other => panic!("expected unavailable, got {:?}", other),
        }
    }

    #[test]
    fn a_line_for_an_existing_index_never_creates_one() {
        // Final review N4.
        let tmp = tempfile::tempdir().unwrap();
        let err = append_to_existing_index(tmp.path(), &json!({"id": "m1"})).unwrap_err();
        assert!(matches!(err, ExportError::Unavailable(_)), "{:?}", err);
        assert!(!tmp.path().join(INDEX_FILE).exists());
        append_index(tmp.path(), &json!({"id": "m1"})).unwrap();
        append_to_existing_index(tmp.path(), &json!({"id": "m1", "deleted": true})).unwrap();
        let text = std::fs::read_to_string(tmp.path().join(INDEX_FILE)).unwrap();
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn index_appends_one_json_line_per_export() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let s = settings(&root);
        let mut doc = sample_doc();
        let first = export(&doc, &s, BASE);
        append_index(&root, &first.index_line).unwrap();
        doc.title = "Renamed".into();
        doc.updated = time("2026-12-03T16:00:00+00:00");
        let second = export(&doc, &s, BASE);
        append_index(&root, &second.index_line).unwrap();

        let text = std::fs::read_to_string(root.join(INDEX_FILE)).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(text.ends_with('\n'));
        assert_eq!(lines[0]["id"], lines[1]["id"]);
        assert_eq!(lines[0]["title"], "Hustle Badger weekly sync");
        assert_eq!(lines[1]["title"], "Renamed");
        assert!(lines[1]["updated"].as_str().unwrap() > lines[0]["updated"].as_str().unwrap());
        for key in ["id", "title", "start", "end", "source", "paths", "updated"] {
            assert!(lines[0].get(key).is_some(), "missing {}", key);
        }
    }

    // FORK: F11
    fn with_outputs(names: &[&str]) -> MeetingDoc {
        let mut doc = sample_doc();
        doc.outputs = names
            .iter()
            .map(|name| super::super::document::OutputDoc {
                name: name.to_string(),
                markdown: format!("Text of {}", name),
                model: Some("ollama:llama3.1".into()),
                updated: time("2026-12-03T15:30:00+00:00"),
            })
            .collect();
        doc
    }

    fn meeting_json_at(written: &Written) -> Value {
        serde_json::from_str(&std::fs::read_to_string(written.metadata.as_ref().unwrap()).unwrap())
            .unwrap()
    }

    #[test]
    fn saved_outputs_are_written_to_the_outputs_folder_and_listed_in_meeting_json() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let written = export(
            &with_outputs(&["Follow-up email", "Slack update"]),
            &settings(&root),
            BASE,
        );
        let outputs = root.join(BASE).join("outputs");
        assert_eq!(
            names(&root.join(BASE)),
            vec!["outputs", "raw", "summary.md", "transcript.md"]
        );
        assert_eq!(
            names(&outputs),
            vec!["Follow-up email.md", "Slack update.md"]
        );
        let email = std::fs::read_to_string(outputs.join("Follow-up email.md")).unwrap();
        assert!(
            email.starts_with("---\ntype: meeting-output\n"),
            "{}",
            email
        );
        assert!(
            email.contains("summary_file: \"../summary.md\"\n"),
            "{}",
            email
        );
        assert!(email.contains("action: \"Follow-up email\"\noutput_model: \"ollama:llama3.1\"\n"));
        assert!(email.ends_with("# Follow-up email\n\nText of Follow-up email\n"));
        let json = meeting_json_at(&written);
        assert_eq!(json["outputs"][0]["name"], "Follow-up email");
        assert_eq!(json["outputs"][0]["file"], "../outputs/Follow-up email.md");
        assert_eq!(json["outputs"][1]["file"], "../outputs/Slack update.md");
        assert_eq!(json["outputs"][1]["model"], "ollama:llama3.1");
    }

    #[test]
    fn no_outputs_means_no_outputs_folder_and_an_empty_list() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let written = export(&sample_doc(), &settings(&root), BASE);
        assert!(!root.join(BASE).join("outputs").exists());
        assert_eq!(meeting_json_at(&written)["outputs"], serde_json::json!([]));
    }

    #[test]
    fn with_the_switch_off_no_output_file_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let mut s = settings(&root);
        s.export_outputs = false;
        let written = export(&with_outputs(&["Follow-up email"]), &s, BASE);
        assert!(!root.join(BASE).join("outputs").exists());
        let json = meeting_json_at(&written);
        assert_eq!(json["outputs"][0]["name"], "Follow-up email");
        assert!(json["outputs"][0]["file"].is_null());
    }

    #[test]
    fn a_deleted_output_s_file_goes_at_the_next_export_and_nothing_else_does() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let s = settings(&root);
        export(
            &with_outputs(&["Follow-up email", "Slack update"]),
            &s,
            BASE,
        );
        let outputs = root.join(BASE).join("outputs");
        std::fs::write(outputs.join("my own notes.txt"), b"mine").unwrap();
        std::fs::write(outputs.join(".hidden.md"), b"mine").unwrap();
        std::fs::create_dir(outputs.join("drafts")).unwrap();
        std::fs::write(outputs.join("drafts").join("Old.md"), b"mine").unwrap();
        std::fs::write(root.join(BASE).join("Elsewhere.md"), b"mine").unwrap();

        export(&with_outputs(&["SLACK UPDATE"]), &s, BASE);

        let mut left = names(&outputs);
        left.retain(|n| n != "SLACK UPDATE.md" && n != "Slack update.md");
        assert_eq!(left, vec![".hidden.md", "drafts", "my own notes.txt"]);
        assert!(
            outputs.join("SLACK UPDATE.md").is_file(),
            "the output saved again under another case keeps its file"
        );
        assert!(outputs.join("drafts").join("Old.md").is_file());
        assert!(root.join(BASE).join("Elsewhere.md").is_file());
        assert!(root.join(BASE).join("summary.md").is_file());
    }

    #[test]
    fn the_outputs_folder_goes_when_its_last_file_does() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let s = settings(&root);
        export(&with_outputs(&["Follow-up email"]), &s, BASE);
        assert!(root.join(BASE).join("outputs").is_dir());
        export(&sample_doc(), &s, BASE);
        assert!(!root.join(BASE).join("outputs").exists());
        assert_eq!(
            names(&root.join(BASE)),
            vec!["raw", "summary.md", "transcript.md"]
        );
    }

    #[test]
    fn output_names_can_never_leave_the_outputs_folder() {
        assert_eq!(output_file_name("Follow-up email"), "Follow-up email.md");
        assert_eq!(output_file_name("../evil"), "evil.md");
        assert_eq!(output_file_name("a/b\\c"), "abc.md");
        assert_eq!(output_file_name(".."), "Untitled meeting.md");
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        export(&with_outputs(&["../../evil"]), &settings(&root), BASE);
        assert_eq!(names(&root.join(BASE).join("outputs")), vec!["evil.md"]);
        assert_eq!(names(&root), vec![BASE]);
        assert_eq!(names(tmp.path()), vec!["Meetings"]);
    }

    #[test]
    fn the_index_line_counts_open_actions() {
        use crate::fork::actions::model::test_support::sample_action;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let mut doc = sample_doc();
        assert_eq!(
            export(&doc, &settings(&root), BASE).index_line["open_actions"],
            0
        );
        let mut done = sample_action("meeting-1234", "Done", "model");
        done.done = true;
        doc.actions = vec![
            sample_action("meeting-1234", "Open one", "model"),
            done,
            sample_action("meeting-1234", "Open two", "manual"),
        ];
        let written = export(&doc, &settings(&root), BASE);
        assert_eq!(written.index_line["open_actions"], 2);
        let summary = std::fs::read_to_string(written.summary.unwrap()).unwrap();
        assert!(summary.contains("    task: \"Open two\"\n"), "{}", summary);
        let transcript = std::fs::read_to_string(written.transcript.unwrap()).unwrap();
        assert!(
            !transcript.contains("actions:"),
            "transcript.md front matter unchanged"
        );
    }

    #[test]
    fn relative_refs() {
        assert_eq!(
            relative_ref(Path::new("/r/m"), Path::new("/r/m/transcript.md")),
            "transcript.md"
        );
        assert_eq!(
            relative_ref(Path::new("/r/a"), Path::new("/r/b/t.md")),
            "../b/t.md"
        );
        assert_eq!(
            relative_ref(Path::new("/Volumes/A/x"), Path::new("/Users/me/t.md")),
            "/Users/me/t.md"
        );
    }
}

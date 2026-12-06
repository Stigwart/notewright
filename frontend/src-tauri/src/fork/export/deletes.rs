//! FORK: P-15 - finishing a meeting's delete in the meetings folder.
//!
//! Deleting a meeting moves its folder to the Trash and adds a `"deleted":
//! true` line to `meetings.jsonl` (P-14, S4). When the meetings folder is
//! unavailable at that moment (an unplugged drive), neither can be done. The
//! row in `fork_meeting_meta` is then marked as a pending delete (its
//! `export_status`; no new column) and this module finishes the job when the
//! folder is back: at launch, at the next export and while the app watches
//! for the folder. It does exactly what the delete would have done, nothing
//! more, and only inside the app's own meetings folder.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;
use sqlx::SqlitePool;

use super::settings::ExportSettings;
use super::store::{self, STATUS_DELETE_PENDING, STATUS_DELETE_PENDING_FOLDER};
use super::writer::{self, ExportError, FolderOwner, INDEX_FILE};

/// Moves a folder to the Trash; the error names no path.
pub(crate) type Trash = fn(&Path) -> Result<(), String>;

/// What is at a path that a delete would move to the Trash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FolderState {
    /// It is there.
    Present,
    /// It is not there, but the folder it lived in is: it is gone already.
    Gone,
    /// It is not there and neither is the meetings folder (or, for a folder
    /// outside it, the folder that held it): an unplugged drive, not a
    /// removed folder.
    Unavailable,
}

/// Tells "already gone" from "meetings folder unavailable" (`root`), so an
/// unavailable folder is never taken as moved to the Trash.
pub(crate) fn folder_state(path: &Path, root: &Path) -> FolderState {
    if path.exists() {
        return FolderState::Present;
    }
    let holder_there = if path.starts_with(root) && path != root {
        root.is_dir()
    } else {
        path.parent().map(Path::is_dir).unwrap_or(false)
    };
    if holder_there {
        FolderState::Gone
    } else {
        FolderState::Unavailable
    }
}

/// The meeting folder named by an index line (`paths.dir`), relative to the
/// meetings folder. `None` unless it is a plain relative path that stays
/// inside the meetings folder.
pub(crate) fn export_dir(index_line: &str) -> Option<PathBuf> {
    let line = serde_json::from_str::<Value>(index_line).ok()?;
    let dir = PathBuf::from(line["paths"]["dir"].as_str()?);
    let plain =
        dir.components().count() > 0 && dir.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then_some(dir)
}

/// The index's lines, or `None` when the folder has no index.
fn read_index(root: &Path) -> Result<Option<Vec<Value>>, String> {
    match std::fs::read_to_string(root.join(INDEX_FILE)) {
        Ok(text) => Ok(Some(
            text.lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .collect(),
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.kind().to_string()),
    }
}

/// What [`mark_in_index`] did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Marked {
    Written,
    /// The index's last line for the meeting already says it is deleted.
    AlreadyDeleted,
    /// The folder has no index, or no line for the meeting: nothing to mark,
    /// and nothing is created (final review N4).
    NothingToMark,
}

/// Appends the meeting's `"deleted": true` line (from `last_line`, its last
/// exported line) to the index in `root`, if that index lists the meeting
/// and its last line there is not already marked deleted. The error is a
/// kind with no path, for the log.
pub(crate) fn mark_in_index(
    root: &Path,
    meeting_id: &str,
    last_line: &str,
) -> Result<Marked, String> {
    if !root.is_dir() {
        return Err("the meetings folder is not available".to_string());
    }
    let Some(lines) = read_index(root)? else {
        return Ok(Marked::NothingToMark);
    };
    let Some(last) = lines.iter().rev().find(|l| l["id"] == meeting_id) else {
        return Ok(Marked::NothingToMark);
    };
    if last["deleted"] == true {
        return Ok(Marked::AlreadyDeleted);
    }
    let line = super::service::deleted_line(last_line)
        .ok_or_else(|| "its last index line could not be read".to_string())?;
    writer::append_to_existing_index(root, &line).map_err(|e| match e {
        ExportError::Unavailable(u) => u.kind,
        ExportError::Failed(_) => "the line could not be built".to_string(),
    })?;
    Ok(Marked::Written)
}

/// A deleted meeting whose delete may still need finishing.
#[derive(Debug, Clone)]
pub(crate) struct Pending {
    pub meeting_id: String,
    /// Its last exported index line.
    pub index_line: String,
    /// Its meeting folder is still to go to the Trash.
    pub folder: bool,
}

/// What [`finish_one`] did.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Finished {
    /// Nothing is left to do.
    Done,
    /// The index is done, but the meeting's folder was left in place, and
    /// why (no path): the user is told.
    Left(PathBuf, &'static str),
    /// Something failed (the kind, no path); try again later.
    Retry(String),
    /// The meetings folder is still not available.
    RootUnavailable,
}

/// Why a pending delete left a meeting's folder in place. Shown to the
/// user; never a path or meeting content.
pub(crate) const LEFT_OTHER_MEETING: &str = "it now holds another meeting's files";
pub(crate) const LEFT_IN_USE: &str = "a meeting in Notewright uses it";
pub(crate) const LEFT_INDEX_OTHER: &str =
    "the meetings index says it now belongs to another meeting";
pub(crate) const LEFT_UNCONFIRMED: &str =
    "Notewright could not confirm that it holds only this meeting";

/// Whether `dir` can go to the Trash as this meeting's folder, or why not.
/// Always: no `meeting.json` there names another meeting, and no meeting
/// that still exists uses it. Then either its `meeting.json` names this
/// meeting and the index's last line for the folder (if any) is this
/// meeting's, or, with no `meeting.json` ("Export metadata" off), the
/// index's last line for the folder must exist and be this meeting's.
/// This meeting's own `"deleted": true` lines are not counted.
fn may_trash(
    root: &Path,
    rel: &Path,
    meeting_id: &str,
    live_dirs: &[String],
    live_folders: &[String],
) -> Result<(), &'static str> {
    let dir = root.join(rel);
    let owner = writer::folder_owner(&dir, meeting_id);
    if owner == FolderOwner::Other {
        return Err(LEFT_OTHER_MEETING);
    }
    if live_dirs.iter().any(|d| root.join(d) == dir)
        || live_folders.iter().any(|f| Path::new(f).starts_with(&dir))
    {
        return Err(LEFT_IN_USE);
    }
    let lines = read_index(root).ok().flatten().unwrap_or_default();
    // This meeting's own "deleted" lines (written by this delete) prove
    // nothing about whose the folder is.
    let last_for_dir = lines.iter().rev().find(|l| {
        l["paths"]["dir"].as_str().map(Path::new) == Some(rel)
            && !(l["id"] == meeting_id && l["deleted"] == true)
    });
    match (owner, last_for_dir) {
        (_, Some(line)) if line["id"] != meeting_id => Err(LEFT_INDEX_OTHER),
        (FolderOwner::NoMetadata, None) => Err(LEFT_UNCONFIRMED),
        _ => Ok(()),
    }
}

/// Finishes one delete in `root`: writes the `"deleted": true` line if still
/// owed and, when `pending.folder`, moves the meeting's folder to the Trash
/// after checking it is still this meeting's. Running it again does nothing
/// more. Blocking: call off the UI thread.
pub(crate) fn finish_one(
    root: &Path,
    pending: &Pending,
    live_dirs: &[String],
    live_folders: &[String],
    trash: Trash,
) -> Finished {
    let id = &pending.meeting_id;
    if !root.is_dir() {
        return Finished::RootUnavailable;
    }
    if let Err(kind) = mark_in_index(root, id, &pending.index_line) {
        return Finished::Retry(kind);
    }
    if !pending.folder {
        return Finished::Done;
    }
    let Some(rel) = export_dir(&pending.index_line) else {
        log::warn!(
            "Delete of meeting {}: its folder is not named plainly in the index; left alone",
            id
        );
        return Finished::Done;
    };
    let dir = root.join(&rel);
    match folder_state(&dir, root) {
        FolderState::Gone => Finished::Done,
        FolderState::Unavailable => Finished::RootUnavailable,
        FolderState::Present => {
            if let Err(why) = may_trash(root, &rel, id, live_dirs, live_folders) {
                log::warn!(
                    "Delete of meeting {}: its folder was left in place ({})",
                    id,
                    why
                );
                return Finished::Left(dir, why);
            }
            match trash(&dir) {
                Ok(()) => {
                    log::info!("Moved the folder of meeting {} to the Trash", id);
                    Finished::Done
                }
                Err(kind) => Finished::Retry(kind),
            }
        }
    }
}

/// Something a pass of [`finish_pending`] must tell the user, once.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Notice {
    /// A meeting's folder was left in place, and why (no path).
    FolderLeft { folder: PathBuf, why: &'static str },
}

/// What a pass of [`finish_pending`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Report {
    /// Pending deletes that were ended.
    pub finished: usize,
    pub notices: Vec<Notice>,
}

/// Finishes the pending deletes (P-15) in `settings`' meetings folder, or
/// with `all` also writes any `"deleted": true` line still owed for an
/// exported meeting deleted earlier (P-14). Runs whether or not exporting is
/// switched on. Failures stay pending and are logged by meeting id and error
/// kind only. Says how many pending deletes were ended and what to tell the
/// user.
pub(crate) async fn finish_pending(
    pool: &SqlitePool,
    settings: &ExportSettings,
    all: bool,
    trash: Trash,
) -> Report {
    let mut report = Report::default();
    let rows = match store::deleted_exported(pool, all).await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("Could not read the pending deletes: {}", e);
            return report;
        }
    };
    if rows.is_empty() {
        return report;
    }
    let (live_dirs, live_folders) = match store::live_folders(pool).await {
        Ok(found) => found,
        Err(e) => {
            log::error!("Could not read where meetings live: {}", e);
            return report;
        }
    };
    let root = settings.root_path();
    for meta in rows {
        let id = meta.meeting_id.clone();
        let was_pending = meta.export_status == STATUS_DELETE_PENDING
            || meta.export_status == STATUS_DELETE_PENDING_FOLDER;
        match store::meeting_exists(pool, &id).await {
            Ok(false) => {}
            Ok(true) => {
                // Imported again: neither marked deleted nor trashed.
                log::warn!(
                    "Delete of meeting {} not finished: the meeting exists again",
                    id
                );
                if was_pending && store::set_delete_pending(pool, &id, None).await.is_ok() {
                    report.finished += 1;
                }
                continue;
            }
            Err(e) => {
                log::error!("Could not check meeting {}: {}", id, e);
                continue;
            }
        }
        let pending = Pending {
            meeting_id: id.clone(),
            index_line: meta.export_index_line.clone().unwrap_or_default(),
            folder: meta.export_status == STATUS_DELETE_PENDING_FOLDER,
        };
        let (task_root, dirs, folders) = (root.clone(), live_dirs.clone(), live_folders.clone());
        let task = pending.clone();
        let result = tokio::task::spawn_blocking(move || {
            finish_one(&task_root, &task, &dirs, &folders, trash)
        })
        .await
        .unwrap_or_else(|_| Finished::Retry("the task stopped".to_string()));
        match result {
            Finished::Done | Finished::Left(..) => {
                if was_pending {
                    match store::set_delete_pending(pool, &id, None).await {
                        Ok(()) => {
                            log::info!("Finished the delete of meeting {}", id);
                            report.finished += 1;
                        }
                        Err(e) => log::error!("Could not record meeting {}: {}", id, e),
                    }
                }
                if let Finished::Left(folder, why) = result {
                    report.notices.push(Notice::FolderLeft { folder, why });
                }
            }
            Finished::Retry(kind) => {
                log::warn!(
                    "Delete of meeting {} not finished yet ({}); tried again later",
                    id,
                    kind
                );
                if !was_pending {
                    let _ = store::set_delete_pending(pool, &id, Some(false)).await;
                }
            }
            // Nothing else can be done until the folder is back.
            Finished::RootUnavailable => break,
        }
    }
    report
}

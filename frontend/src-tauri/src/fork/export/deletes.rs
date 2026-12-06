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

/// Why [`mark_in_index`] could not write the line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MarkError {
    /// The meetings folder is not there (an unplugged drive): the only
    /// failure a delete waits out (P-15).
    Unavailable,
    /// Anything else, as a kind with no path (a read-only index, an
    /// unreadable stored line). Told once; not retried.
    Failed(String),
}

/// Unreadable stored index line: the deleted line cannot be built from it.
pub(crate) const LINE_UNREADABLE: &str = "its last index line could not be read";

/// An error with the meetings folder there is a real failure; with it gone,
/// the folder is unavailable.
fn mark_error(root: &Path, kind: String) -> MarkError {
    if root.is_dir() {
        MarkError::Failed(kind)
    } else {
        MarkError::Unavailable
    }
}

/// Appends the meeting's `"deleted": true` line (from `last_line`, its last
/// exported line) to the index in `root`, if that index lists the meeting
/// and its last line there is not already marked deleted.
pub(crate) fn mark_in_index(
    root: &Path,
    meeting_id: &str,
    last_line: &str,
) -> Result<Marked, MarkError> {
    if !root.is_dir() {
        return Err(MarkError::Unavailable);
    }
    let Some(lines) = read_index(root).map_err(|kind| mark_error(root, kind))? else {
        return Ok(Marked::NothingToMark);
    };
    let Some(last) = lines.iter().rev().find(|l| l["id"] == meeting_id) else {
        return Ok(Marked::NothingToMark);
    };
    if last["deleted"] == true {
        return Ok(Marked::AlreadyDeleted);
    }
    let line = super::service::deleted_line(last_line)
        .ok_or_else(|| MarkError::Failed(LINE_UNREADABLE.to_string()))?;
    writer::append_to_existing_index(root, &line).map_err(|e| match e {
        ExportError::Unavailable(u) => mark_error(root, u.kind),
        ExportError::Failed(_) => MarkError::Failed("the line could not be built".to_string()),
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
    /// The delete has ended, with what to tell the user (nothing if all
    /// was done). Nothing is tried again.
    Ended(Vec<Notice>),
    /// The meetings folder is still not available: stays pending.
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
    let mut notices = Vec::new();
    match mark_in_index(root, id, &pending.index_line) {
        Ok(_) => {}
        Err(MarkError::Unavailable) => return Finished::RootUnavailable,
        Err(MarkError::Failed(kind)) => {
            log::warn!(
                "Could not note the deletion of meeting {} in the index ({})",
                id,
                kind
            );
            notices.push(Notice::IndexNotUpdated { kind });
        }
    }
    if !pending.folder {
        return Finished::Ended(notices);
    }
    let Some(rel) = export_dir(&pending.index_line) else {
        log::warn!(
            "Delete of meeting {}: its folder is not named plainly in the index; left alone",
            id
        );
        return Finished::Ended(notices);
    };
    let dir = root.join(&rel);
    match folder_state(&dir, root) {
        FolderState::Gone => {}
        FolderState::Unavailable => return Finished::RootUnavailable,
        FolderState::Present => {
            if let Err(why) = may_trash(root, &rel, id, live_dirs, live_folders) {
                log::warn!(
                    "Delete of meeting {}: its folder was left in place ({})",
                    id,
                    why
                );
                notices.push(Notice::FolderLeft { folder: dir, why });
                return Finished::Ended(notices);
            }
            match trash(&dir) {
                Ok(()) => log::info!("Moved the folder of meeting {} to the Trash", id),
                // Unplugged while trying: wait for it again.
                Err(_) if !root.is_dir() => return Finished::RootUnavailable,
                Err(kind) => {
                    log::error!(
                        "Could not move the folder of meeting {} to the Trash: {}",
                        id,
                        kind
                    );
                    notices.push(Notice::TrashFailed { folder: dir, kind });
                }
            }
        }
    }
    Finished::Ended(notices)
}

/// Something a pass of [`finish_pending`] must tell the user, once.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Notice {
    /// A meeting's folder was left in place, and why (no path).
    FolderLeft { folder: PathBuf, why: &'static str },
    /// The Trash refused the meeting's folder (the kind, no path), as a
    /// normal delete whose Trash fails.
    TrashFailed { folder: PathBuf, kind: String },
    /// The `"deleted": true` line could not be written (the kind, no path).
    IndexNotUpdated { kind: String },
}

impl Notice {
    /// The failure to record with the meeting (no path).
    fn kind(&self) -> &str {
        match self {
            Notice::FolderLeft { why, .. } => why,
            Notice::TrashFailed { kind, .. } | Notice::IndexNotUpdated { kind } => kind,
        }
    }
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
/// switched on. Only an unavailable meetings folder keeps a delete pending;
/// any other failure ends it, is recorded with the meeting and is told once
/// (final review 2, SF-2). Logs name the meeting id and error kind only.
/// Says how many pending deletes were ended and what to tell the user.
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
                if was_pending && store::end_delete(pool, &id, None).await.is_ok() {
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
        .unwrap_or_else(|_| {
            log::error!("The delete of meeting {} stopped unexpectedly", id);
            Finished::RootUnavailable
        });
        match result {
            // A launch-pass row (P-16) is not pending: a failure was logged
            // and is tried again only at the next launch.
            Finished::Ended(_) if !was_pending => {}
            Finished::Ended(notices) => {
                let error = notices.first().map(Notice::kind);
                match store::end_delete(pool, &id, error).await {
                    Ok(()) => {
                        log::info!("Finished the delete of meeting {}", id);
                        report.finished += 1;
                    }
                    Err(e) => log::error!("Could not record meeting {}: {}", id, e),
                }
                report.notices.extend(notices);
            }
            // Nothing else can be done until the folder is back.
            Finished::RootUnavailable => break,
        }
    }
    report
}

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

use std::collections::HashMap;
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
    #[cfg(test)]
    INDEX_READS.lock().unwrap().push(root.to_path_buf());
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
    /// The user was told it is pending (P-15); false for a launch-pass row
    /// (P-16).
    pub was_pending: bool,
    /// The meeting is in the app again (imported again): neither marked
    /// deleted nor trashed.
    pub exists_again: bool,
}

/// What [`finish_all`] did for one meeting.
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
pub(crate) const LEFT_OUTSIDE: &str = "it leads outside the meetings folder";
pub(crate) const LEFT_BACK: &str = "the meeting is in Notewright again";

/// Whether `dir` can go to the Trash as this meeting's folder, or why not.
/// Always: no `meeting.json` there names another meeting, and no meeting
/// that still exists uses it. Then either its `meeting.json` names this
/// meeting and the index's last line for the folder (if any) is this
/// meeting's, or, with no `meeting.json` ("Export metadata" off), the
/// index's last line for the folder must exist and be this meeting's.
/// This meeting's own `"deleted": true` lines are not counted. `lines` is
/// the index as read at the start of the pass. First of all, with symlinks
/// resolved, the folder must lie inside the meetings folder (N-C).
fn may_trash(
    root: &Path,
    rel: &Path,
    meeting_id: &str,
    lines: &[Value],
    live_dirs: &[String],
    live_folders: &[String],
) -> Result<(), &'static str> {
    let dir = root.join(rel);
    if !resolves_inside(root, &dir) {
        return Err(LEFT_OUTSIDE);
    }
    let owner = writer::folder_owner(&dir, meeting_id);
    if owner == FolderOwner::Other {
        return Err(LEFT_OTHER_MEETING);
    }
    if live_dirs.iter().any(|d| root.join(d) == dir)
        || live_folders.iter().any(|f| Path::new(f).starts_with(&dir))
    {
        return Err(LEFT_IN_USE);
    }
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

/// True if `dir`, with every symlink resolved, is inside `root` (resolved
/// too) and is not `root` itself. Anything that cannot be resolved is not.
fn resolves_inside(root: &Path, dir: &Path) -> bool {
    match (std::fs::canonicalize(root), std::fs::canonicalize(dir)) {
        (Ok(root), Ok(dir)) => dir.starts_with(&root) && dir != root,
        _ => false,
    }
}

/// Moves a pending meeting folder to the Trash after checking it is still
/// this meeting's. `Err(())`: the meetings folder went away meanwhile.
fn finish_folder(
    root: &Path,
    pending: &Pending,
    lines: &[Value],
    live_dirs: &[String],
    live_folders: &[String],
    trash: Trash,
    notices: &mut Vec<Notice>,
) -> Result<(), ()> {
    let id = &pending.meeting_id;
    let Some(rel) = export_dir(&pending.index_line) else {
        log::warn!(
            "Delete of meeting {}: its folder is not named plainly in the index; left alone",
            id
        );
        return Ok(());
    };
    let dir = root.join(&rel);
    match folder_state(&dir, root) {
        FolderState::Gone => Ok(()),
        FolderState::Unavailable => Err(()),
        FolderState::Present => {
            if let Err(why) = may_trash(root, &rel, id, lines, live_dirs, live_folders) {
                log::warn!(
                    "Delete of meeting {}: its folder was left in place ({})",
                    id,
                    why
                );
                notices.push(Notice::FolderLeft { folder: dir, why });
                return Ok(());
            }
            match trash(&dir) {
                Ok(()) => log::info!("Moved the folder of meeting {} to the Trash", id),
                // Unplugged while trying: wait for it again.
                Err(_) if !root.is_dir() => return Err(()),
                Err(kind) => {
                    log::error!(
                        "Could not move the folder of meeting {} to the Trash: {}",
                        id,
                        kind
                    );
                    notices.push(Notice::TrashFailed { folder: dir, kind });
                }
            }
            Ok(())
        }
    }
}

/// Finishes these deletes in `root` with one read of the index: writes each
/// `"deleted": true` line still owed (all in one write) and, for those with
/// `folder`, moves the meeting's folder to the Trash after checking it is
/// still that meeting's. Running it again does nothing more. One result per
/// pending delete, in order. Blocking: call off the UI thread.
pub(crate) fn finish_all(
    root: &Path,
    pendings: &[Pending],
    live_dirs: &[String],
    live_folders: &[String],
    trash: Trash,
) -> Vec<Finished> {
    let unavailable = || vec![Finished::RootUnavailable; pendings.len()];
    if !root.is_dir() {
        return unavailable();
    }
    let index = match read_index(root) {
        Ok(lines) => Ok(lines.unwrap_or_default()),
        Err(_) if !root.is_dir() => return unavailable(),
        Err(kind) => Err(kind),
    };
    let lines: &[Value] = index.as_deref().unwrap_or(&[]);
    let mut last: HashMap<&str, &Value> = HashMap::new();
    for line in lines {
        if let Some(id) = line["id"].as_str() {
            last.insert(id, line);
        }
    }

    // The index lines still owed, written together.
    let mut notices: Vec<Vec<Notice>> = vec![Vec::new(); pendings.len()];
    let mut elsewhere = vec![false; pendings.len()];
    let mut owed = Vec::new();
    let mut failed_lines = 0;
    for (i, pending) in pendings.iter().enumerate() {
        if pending.exists_again {
            continue;
        }
        if let Err(kind) = &index {
            notices[i].push(Notice::IndexNotUpdated { kind: kind.clone() });
            failed_lines += 1;
            continue;
        }
        let Some(line) = last.get(pending.meeting_id.as_str()) else {
            if pending.was_pending {
                // N-A: this meetings folder never listed it: the setting
                // changed after the delete. The earlier folder is not
                // looked at; the user is told and the delete ends.
                log::warn!(
                    "Delete of meeting {}: the meetings folder no longer lists it; ended",
                    pending.meeting_id
                );
                notices[i].push(Notice::FolderChanged);
                elsewhere[i] = true;
            }
            continue;
        };
        if line["deleted"] == true {
            continue;
        }
        match super::service::deleted_line(&pending.index_line) {
            Some(deleted) => owed.push((i, deleted)),
            None => {
                notices[i].push(Notice::IndexNotUpdated {
                    kind: LINE_UNREADABLE.to_string(),
                });
                failed_lines += 1;
            }
        }
    }
    if !owed.is_empty() {
        let new_lines: Vec<Value> = owed.iter().map(|(_, l)| l.clone()).collect();
        match writer::append_lines_to_existing_index(root, &new_lines) {
            Ok(()) => log::info!("Noted {} meeting deletion(s) in the index", new_lines.len()),
            Err(_) if !root.is_dir() => return unavailable(),
            Err(e) => {
                let kind = match e {
                    ExportError::Unavailable(u) => u.kind,
                    ExportError::Failed(_) => "the line could not be built".to_string(),
                };
                for (i, _) in &owed {
                    notices[*i].push(Notice::IndexNotUpdated { kind: kind.clone() });
                }
                failed_lines += owed.len();
            }
        }
    }
    if failed_lines > 0 {
        // One line per pass, never one per meeting.
        log::warn!(
            "Could not note {} meeting deletion(s) in the index",
            failed_lines
        );
    }

    let mut results = Vec::with_capacity(pendings.len());
    for (i, pending) in pendings.iter().enumerate() {
        let mut told = std::mem::take(&mut notices[i]);
        if pending.exists_again {
            // Its folder stays; the user is told if it is still there.
            if let (true, Some(rel)) = (pending.folder, export_dir(&pending.index_line)) {
                let dir = root.join(rel);
                if dir.exists() {
                    told.push(Notice::FolderLeft {
                        folder: dir,
                        why: LEFT_BACK,
                    });
                }
            }
            results.push(Finished::Ended(told));
            continue;
        }
        if pending.folder
            && !elsewhere[i]
            && finish_folder(
                root,
                pending,
                lines,
                live_dirs,
                live_folders,
                trash,
                &mut told,
            )
            .is_err()
        {
            // Gone meanwhile: this and every folder after it wait.
            for (j, rest) in pendings.iter().enumerate().skip(i) {
                results.push(if rest.folder {
                    Finished::RootUnavailable
                } else {
                    Finished::Ended(std::mem::take(&mut notices[j]))
                });
            }
            break;
        }
        results.push(Finished::Ended(told));
    }
    results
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
    /// The current meetings folder does not list the meeting: the setting
    /// was changed while its delete was pending (final review 2, N-A).
    /// Nothing in the earlier meetings folder is touched.
    FolderChanged,
}

impl Notice {
    /// The failure to record with the meeting (no path).
    fn kind(&self) -> &str {
        match self {
            Notice::FolderLeft { why, .. } => why,
            Notice::TrashFailed { kind, .. } | Notice::IndexNotUpdated { kind } => kind,
            Notice::FolderChanged => "the meetings folder no longer lists it",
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
/// exported meeting deleted earlier (P-16). Runs whether or not exporting is
/// switched on. Only an unavailable meetings folder keeps a delete pending;
/// any other failure ends it, is recorded with the meeting and is told once
/// (final review 2, SF-2). Logs name the meeting id and error kind only.
///
/// Cheap when there is nothing to do: one database query, and no file is
/// touched; with the meetings folder unavailable, one check of it. `lock`
/// (the export lock) is taken only after that, and the index is read once
/// per pass whatever the number of meetings (SF-3). Says how many pending
/// deletes were ended and what to tell the user.
pub(crate) async fn finish_pending(
    pool: &SqlitePool,
    settings: &ExportSettings,
    all: bool,
    trash: Trash,
    lock: &tokio::sync::Mutex<()>,
) -> Report {
    let mut report = Report::default();
    match store::deleted_exported(pool, all).await {
        Ok(rows) if rows.is_empty() => return report,
        Ok(_) => {}
        Err(e) => {
            log::error!("Could not read the pending deletes: {}", e);
            return report;
        }
    }
    let root = settings.root_path();
    let check = root.clone();
    if !tokio::task::spawn_blocking(move || check.is_dir())
        .await
        .unwrap_or(false)
    {
        // Pending deletes wait for the folder; nothing else can be done.
        return report;
    }

    let _guard = lock.lock().await;
    // Read again under the lock: another pass may have ended some.
    let rows = match store::deleted_exported(pool, all).await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("Could not read the pending deletes: {}", e);
            return report;
        }
    };
    let (live_dirs, live_folders) = match store::live_folders(pool).await {
        Ok(found) => found,
        Err(e) => {
            log::error!("Could not read where meetings live: {}", e);
            return report;
        }
    };
    let mut todo = Vec::new();
    for meta in rows {
        let id = meta.meeting_id.clone();
        let was_pending = meta.export_status == STATUS_DELETE_PENDING
            || meta.export_status == STATUS_DELETE_PENDING_FOLDER;
        let exists_again = match store::meeting_exists(pool, &id).await {
            Ok(false) => false,
            // Imported again: neither marked deleted nor trashed. A launch-
            // pass row (P-16) has nothing more to do.
            Ok(true) if !was_pending => continue,
            Ok(true) => {
                log::warn!(
                    "Delete of meeting {} not finished: the meeting exists again",
                    id
                );
                true
            }
            Err(e) => {
                log::error!("Could not check meeting {}: {}", id, e);
                continue;
            }
        };
        todo.push(Pending {
            meeting_id: id,
            index_line: meta.export_index_line.clone().unwrap_or_default(),
            folder: meta.export_status == STATUS_DELETE_PENDING_FOLDER,
            was_pending,
            exists_again,
        });
    }
    if todo.is_empty() {
        return report;
    }
    let pendings = todo.clone();
    let count = pendings.len();
    let results = tokio::task::spawn_blocking(move || {
        finish_all(&root, &pendings, &live_dirs, &live_folders, trash)
    })
    .await
    .unwrap_or_else(|_| {
        log::error!("Finishing the meeting deletes stopped unexpectedly");
        vec![Finished::RootUnavailable; count]
    });
    for (pending, result) in todo.into_iter().zip(results) {
        let id = pending.meeting_id;
        match result {
            // A launch-pass row (P-16) is not pending: a failure was logged
            // for this pass and is tried again only at the next launch.
            Finished::Ended(_) if !pending.was_pending => {}
            Finished::Ended(notices) => {
                let error = notices.first().map(Notice::kind);
                match store::end_delete(pool, &id, error).await {
                    // N-D: one imported again was not finished.
                    Ok(()) if pending.exists_again => {}
                    Ok(()) => {
                        log::info!("Finished the delete of meeting {}", id);
                        report.finished += 1;
                    }
                    Err(e) => log::error!("Could not record meeting {}: {}", id, e),
                }
                report.notices.extend(notices);
            }
            // Waits for the meetings folder to be back.
            Finished::RootUnavailable => {}
        }
    }
    report
}

#[cfg(test)]
static INDEX_READS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// How many times the index in `root` has been read (tests).
#[cfg(test)]
pub(crate) fn index_reads(root: &Path) -> usize {
    INDEX_READS
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.as_path() == root)
        .count()
}

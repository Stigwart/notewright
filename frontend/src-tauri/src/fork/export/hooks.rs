//! FORK: the one-line calls placed in upstream code. They return immediately
//! and can never fail the upstream operation they are attached to.

use tauri::{AppHandle, Manager, Runtime};

use super::service;

/// An audio file was imported.
pub fn meeting_saved<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    service::meeting_saved(app, meeting_id, false, |_, _| async {});
}

/// A recording (not an import) was saved. If auto-record started it, the
/// meeting is labelled with the call it came from, then matched to a calendar
/// event, and only then put into its folder.
pub fn recording_saved<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    let call = crate::fork::autorecord::service::take_recorded_call();
    let meet_code = call.as_ref().and_then(|call| call.meet_code.clone());
    // F8: who said what, taken now so the next recording cannot overwrite it.
    let heard = crate::fork::speakers::live::take_heard();
    let split = crate::fork::speakers::live::split_active();
    service::meeting_saved(app, meeting_id, true, move |app, meeting_id| async move {
        // F9: notes typed during the recording join the meeting before its
        // folder moves or its summary starts.
        if let Some(state) = app.try_state::<crate::state::AppState>() {
            if let Err(e) =
                crate::fork::notes::store::adopt_live(state.db_manager.pool(), &meeting_id).await
            {
                log::error!(
                    "Could not attach the live notes to meeting {}: {}",
                    meeting_id,
                    e
                );
            }
        }
        crate::fork::speakers::commands::recording_saved(&app, &meeting_id, heard, split).await;
        if let Some(call) = call {
            service::label_auto_recorded(&app, &meeting_id, call.source).await;
        }
        // F3: find the calendar event, now that the label above is stored.
        crate::fork::calendar::service::match_meeting(&app, &meeting_id, meet_code, false).await;
    });
}

/// A summary finished generating.
pub fn summary_completed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    // F11: a new summary ends "Undo replace" for this meeting first
    // (`service::summary_completion`). AM-1: the actions are then read from
    // the summary, and exported by the same rule as the summary.
    service::summary_completed(app, meeting_id, |app, meeting_id, exports| {
        crate::fork::actions::service::summary_completed(app, meeting_id, exports);
    });
}

/// A meeting was transcribed again: apply the vocabulary's corrections, then
/// update its files.
pub fn retranscribed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    // The automatic final transcript does these steps itself, in order.
    if crate::fork::final_transcript::service::owns(meeting_id) {
        return;
    }
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        crate::fork::vocabulary::service::transcript_written(&app, &meeting_id).await;
        service::meeting_edited(&app, &meeting_id);
    });
}

/// The title, summary or transcript was changed by the user.
pub fn meeting_edited<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    service::meeting_edited(app, meeting_id);
}

/// The meeting's recording folder, read just before the meeting is deleted.
pub async fn folder_before_delete(pool: &sqlx::SqlitePool, meeting_id: &str) -> Option<String> {
    sqlx::query_as::<_, (Option<String>,)>("SELECT folder_path FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .and_then(|row| row.0)
}

/// A meeting was deleted. `folder_path` comes from [`folder_before_delete`].
pub fn meeting_deleted<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    folder_path: Option<String>,
) {
    service::meeting_deleted(app, meeting_id, folder_path);
    crate::fork::calendar::service::meeting_deleted(app, meeting_id);
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use serde_json::json;

    use super::*;
    use crate::database::repositories::summary::SummaryProcessesRepository;
    use crate::fork::export::store::test_support::*;
    use crate::fork::quick_actions::store as quick;

    /// The upstream summary service, read as source: the only place that
    /// calls [`summary_completed`].
    const SUMMARY_SERVICE: &str = include_str!("../../summary/service.rs");

    #[test]
    fn only_a_summary_saved_as_completed_calls_the_hook() {
        // F10 AC1: a cancelled or stale summary is never read for actions. The
        // hook is called once, in the `Ok(true)` arm of
        // `update_process_completed`, which a cancelled or stale run never
        // reaches (see the test below).
        let call = "crate::fork::export::hooks::summary_completed(";
        assert_eq!(SUMMARY_SERVICE.matches(call).count(), 1);
        let at = SUMMARY_SERVICE.find(call).unwrap();
        let before = &SUMMARY_SERVICE[..at];
        let saved = before
            .rfind("SummaryProcessesRepository::update_process_completed(")
            .expect("the hook follows the completed write");
        let arm = &before[saved..];
        assert!(arm.contains("Ok(true) =>"), "{}", arm);
        assert!(!arm.contains("Ok(false)"), "{}", arm);
        assert_eq!(arm.matches("Ok(true) =>").count(), 1, "{}", arm);
        let cancelled = SUMMARY_SERVICE
            .find("update_process_cancelled(")
            .expect("the cancelled write");
        assert!(cancelled > at, "the cancelled path comes after, apart");
    }

    #[tokio::test]
    async fn a_cancelled_or_stale_summary_is_never_saved_as_completed() {
        // F10 AC1, on the app's own tables: the write the hook depends on
        // refuses a cancelled run and a run that a newer one replaced.
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-03T10:00:00+00:00", None).await;
        let complete = |started| {
            let pool = pool.clone();
            async move {
                SummaryProcessesRepository::update_process_completed(
                    &pool,
                    "m1",
                    started,
                    json!({"markdown": "Summary"}),
                    1,
                    1.0,
                )
                .await
                .unwrap()
            }
        };

        let cancelled = Utc::now();
        SummaryProcessesRepository::create_or_reset_process(&pool, "m1", cancelled)
            .await
            .unwrap();
        assert!(
            SummaryProcessesRepository::update_process_cancelled(&pool, "m1", cancelled)
                .await
                .unwrap()
        );
        assert!(!complete(cancelled).await, "cancelled");

        let stale = cancelled + Duration::seconds(1);
        let newer = stale + Duration::seconds(1);
        for started in [stale, newer] {
            SummaryProcessesRepository::create_or_reset_process(&pool, "m1", started)
                .await
                .unwrap();
        }
        assert!(!complete(stale).await, "replaced by a newer run");
        assert!(complete(newer).await, "the current run completes");
    }

    #[tokio::test]
    async fn a_completed_summary_ends_undo_replace_before_its_files_are_decided() {
        // F11 AC6: never "Undo replace" after a newly generated summary. The
        // completion step clears it, and decides the export as F10 does.
        let pool = pool().await;
        for id in ["m1", "fork-preview-1"] {
            insert_meeting(&pool, id, "Sync", "2026-12-03T10:00:00+00:00", None).await;
            insert_summary(
                &pool,
                id,
                "completed",
                Some(r###"{"markdown":"## Long"}"###),
            )
            .await;
            quick::replace_summary(&pool, id, "Short")
                .await
                .unwrap()
                .unwrap();
            assert!(quick::can_undo(&pool, id).await.unwrap());
        }
        for update_on_edit in [false, true] {
            assert_eq!(
                service::summary_completion(&pool, "m1", update_on_edit).await,
                service::summary_completion_exports(&pool, "m1", update_on_edit).await,
            );
        }
        assert!(!quick::can_undo(&pool, "m1").await.unwrap());
        service::summary_completion(&pool, "fork-preview-1", false).await;
        assert!(
            quick::can_undo(&pool, "fork-preview-1").await.unwrap(),
            "template previews are left alone"
        );
    }
}

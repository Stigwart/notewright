//! FORK: a recording under two seconds, or with no speech in it, is not kept:
//! no meeting is created and its files go to the Trash.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Runtime};

/// Recordings shorter than this are never kept.
pub const MIN_SECONDS: f64 = 2.0;
/// Same pause-bridging as the live recorder's speech detection.
const VAD_REDEMPTION_MS: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Speech {
    Found,
    Absent,
    /// The folder has no audio file at all.
    NoAudio,
    /// The audio could not be read: keep the recording to be safe.
    Unknown,
}

/// `speech` is only asked when the answer depends on it (it reads the audio).
fn should_discard(duration: Option<f64>, has_text: bool, speech: impl FnOnce() -> Speech) -> bool {
    if duration.map(|d| d < MIN_SECONDS).unwrap_or(false) {
        return true;
    }
    if has_text {
        return false;
    }
    // No words were transcribed. Only discard if the audio agrees, so that a
    // transcription fault can never throw a real meeting away.
    matches!(speech(), Speech::Absent | Speech::NoAudio)
}

fn recorded_seconds(folder: &Path) -> Option<f64> {
    let text = std::fs::read_to_string(folder.join("metadata.json")).ok()?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()?
        .get("duration_seconds")?
        .as_f64()
}

fn listen(folder: &Path) -> Speech {
    let Some(audio) = crate::fork::export::writer::find_audio(folder) else {
        return Speech::NoAudio;
    };
    let decoded = match crate::audio::decoder::decode_audio_file(&audio) {
        Ok(decoded) => decoded,
        Err(e) => {
            log::warn!("Could not read a recording to check it for speech: {}", e);
            return Speech::Unknown;
        }
    };
    let samples = decoded.to_whisper_format();
    match crate::audio::vad::get_speech_chunks_with_progress(&samples, VAD_REDEMPTION_MS, |_, _| {
        true
    }) {
        Ok(chunks) if chunks.is_empty() => Speech::Absent,
        Ok(_) => Speech::Found,
        Err(e) => {
            log::warn!("Could not check a recording for speech: {}", e);
            Speech::Unknown
        }
    }
}

/// Only a recording's own folder inside the working folder is ever removed.
fn removable(folder: &Path, working: Option<&Path>) -> bool {
    working
        .map(|w| folder.starts_with(w) && folder != w && folder.is_dir())
        .unwrap_or(false)
}

/// Called when a recording stops, before it is saved as a meeting. Returns
/// true if the recording was thrown away and must not be saved.
pub async fn discard_if_empty<R: Runtime>(
    _app: &AppHandle<R>,
    folder_path: Option<String>,
    has_text: bool,
) -> bool {
    let folder = folder_path
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);
    let working = crate::fork::recordings::working_folder();
    let Some(folder) = folder.filter(|f| removable(f, working.as_deref())) else {
        // Nothing on disk to judge by or to remove: keep whatever has words.
        return false;
    };
    // F9: a recording I wrote notes in is always kept, however short.
    if let Some(state) = tauri::Manager::try_state::<crate::state::AppState>(_app) {
        let folder_text = folder.to_string_lossy();
        if crate::fork::notes::store::live_has_text(state.db_manager.pool(), &folder_text).await {
            return false;
        }
    }
    let duration = recorded_seconds(&folder);
    let for_check = folder.clone();
    let discard = tokio::task::spawn_blocking(move || {
        should_discard(duration, has_text, || listen(&for_check))
    })
    .await
    .unwrap_or(false);
    if !discard {
        return false;
    }
    log::info!(
        "Recording not kept (under {} seconds or no speech); duration={:?}",
        MIN_SECONDS,
        duration
    );
    if let Err(e) = crate::fork::export::service::move_to_trash(&folder) {
        log::warn!("Could not remove the empty recording's folder: {}", e);
    }
    // What was noted for this recording must not attach to the next one.
    let _ = crate::fork::autorecord::service::take_recorded_call();
    let _ = crate::fork::speakers::live::take_heard();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never() -> Speech {
        panic!("the audio should not be read for this decision")
    }

    #[test]
    fn under_two_seconds_is_always_discarded() {
        assert!(should_discard(Some(1.9), true, never));
        assert!(should_discard(Some(0.0), false, never));
        assert!(!should_discard(Some(2.0), true, never));
    }

    #[test]
    fn a_recording_with_words_is_kept_without_reading_the_audio() {
        assert!(!should_discard(Some(600.0), true, never));
        assert!(!should_discard(None, true, never));
    }

    #[test]
    fn no_words_is_discarded_only_when_the_audio_has_no_speech_either() {
        assert!(should_discard(Some(600.0), false, || Speech::Absent));
        assert!(should_discard(None, false, || Speech::NoAudio));
        assert!(!should_discard(Some(600.0), false, || Speech::Found));
        assert!(!should_discard(Some(600.0), false, || Speech::Unknown));
    }

    #[test]
    fn only_a_folder_inside_the_working_folder_can_be_removed() {
        let working = tempfile::tempdir().unwrap();
        let recording = working.path().join("New Meeting");
        std::fs::create_dir(&recording).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(removable(&recording, Some(working.path())));
        assert!(!removable(working.path(), Some(working.path())));
        assert!(!removable(elsewhere.path(), Some(working.path())));
        assert!(!removable(
            &working.path().join("missing"),
            Some(working.path())
        ));
        assert!(!removable(&recording, None));
    }

    #[test]
    fn the_length_comes_from_the_recording_s_own_metadata() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(recorded_seconds(dir.path()), None);
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"duration_seconds": 1.4}"#,
        )
        .unwrap();
        assert_eq!(recorded_seconds(dir.path()), Some(1.4));
        assert_eq!(listen(dir.path()), Speech::NoAudio);
    }
}

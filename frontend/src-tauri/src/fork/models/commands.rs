//! Tauri commands behind Settings → Transcription's model list and pickers.

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::catalog::{self, Entry, PARAKEET, WHISPER};
use super::choice::{self, ModelRef};
use crate::database::repositories::setting::SettingsRepository;
use crate::fork::cohere;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct ModelView {
    #[serde(flatten)]
    pub entry: Entry,
    pub installed: bool,
    /// Only Cohere downloads are tracked here; Whisper and Parakeet report
    /// theirs through their own events.
    pub download_progress: Option<u8>,
    /// False when this Mac has less memory than the model is meant for.
    pub fits: bool,
    pub recommended_live: bool,
    pub recommended_after: bool,
}

#[derive(Debug, Serialize)]
pub struct OtherModel {
    pub provider: &'static str,
    pub model: String,
    pub size_mb: u32,
}

#[derive(Debug, Serialize)]
pub struct InUse {
    pub model: ModelRef,
    pub label: String,
    /// Set when the chosen model is not downloaded and this one stands in.
    pub instead_of: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ModelsView {
    pub ram_gb: u32,
    pub models: Vec<ModelView>,
    /// Installed models that are no longer offered (decision CT-11).
    pub other_installed: Vec<OtherModel>,
    pub live: Option<ModelRef>,
    pub after: Option<ModelRef>,
    pub live_in_use: Option<InUse>,
    pub after_in_use: Option<InUse>,
    pub two_passes: bool,
    /// A model for the live transcript is installed, so a recording can start.
    pub live_ready: bool,
    /// Show the one-time offer to switch to the recommended models.
    pub switch_offer: bool,
}

/// By name: the list is a constant, so two references to one entry need not
/// share an address.
fn same(a: &Entry, b: &Entry) -> bool {
    a.provider == b.provider && a.model == b.model
}

fn ram_gb() -> f64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    system.total_memory() as f64 / 1_073_741_824.0
}

fn in_use(resolved: Option<choice::Resolved>) -> Option<InUse> {
    resolved.map(|resolved| InUse {
        label: choice::label(&resolved.model),
        instead_of: resolved.instead_of.as_ref().map(choice::label),
        model: resolved.model,
    })
}

/// The offer is for installs whose choices differ from the recommendation and
/// who have not answered it. A new install is set up with the recommended
/// models during onboarding and never sees it.
fn offer_due(
    answered: bool,
    live: Option<&ModelRef>,
    after: Option<&ModelRef>,
    recommended: (&Entry, &Entry),
) -> bool {
    let is = |model: Option<&ModelRef>, entry: &Entry| {
        model.is_some_and(|m| m.provider == entry.provider && m.model == entry.model)
    };
    !answered && !(is(live, recommended.0) && is(after, recommended.1))
}

async fn view<R: Runtime>(app: &AppHandle<R>) -> Result<ModelsView, String> {
    let dir = choice::models_dir(app).ok_or("The app's data folder is not available")?;
    let ram = ram_gb();
    let recommended = catalog::recommended(ram);
    let stored = choice::load(app);
    let after = choice::saved_after(app).await;
    let two_passes = crate::fork::final_transcript::settings::load(app).enabled;
    let live_in_use = choice::live(app).await;
    // What the picker shows: the saved choice, or what an older install uses.
    let live = stored.live.clone().or_else(|| {
        live_in_use
            .as_ref()
            .map(|r| r.instead_of.clone().unwrap_or_else(|| r.model.clone()))
    });

    let engine = cohere::engine::engine().ok();
    let models = catalog::ENTRIES
        .iter()
        .map(|entry| {
            let model = ModelRef::new(entry.provider, entry.model);
            let download_progress = engine.and_then(|engine| match engine.status(entry.model) {
                cohere::engine::Status::Downloading { progress }
                    if entry.provider == cohere::PROVIDER =>
                {
                    Some(progress)
                }
                _ => None,
            });
            ModelView {
                entry: *entry,
                installed: choice::is_installed(&dir, &model),
                download_progress,
                fits: ram + 0.5 >= f64::from(entry.min_ram_gb),
                recommended_live: same(entry, recommended.0),
                recommended_after: same(entry, recommended.1),
            }
        })
        .collect();

    let mut other_installed: Vec<OtherModel> = crate::config::WHISPER_MODEL_CATALOG
        .iter()
        .filter(|(name, ..)| catalog::find(WHISPER, name).is_none())
        .filter(|(name, ..)| choice::is_installed(&dir, &ModelRef::new(WHISPER, name)))
        .map(|(name, _, size_mb, ..)| OtherModel {
            provider: WHISPER,
            model: name.to_string(),
            size_mb: *size_mb,
        })
        .collect();
    let old_parakeet = ModelRef::new(PARAKEET, "parakeet-tdt-0.6b-v2-int8");
    if choice::is_installed(&dir, &old_parakeet) {
        other_installed.push(OtherModel {
            provider: PARAKEET,
            model: old_parakeet.model,
            size_mb: 661,
        });
    }

    Ok(ModelsView {
        ram_gb: ram.round() as u32,
        models,
        other_installed,
        switch_offer: offer_due(
            stored.switch_offer_answered,
            live.as_ref(),
            after.as_ref(),
            recommended,
        ),
        live,
        after_in_use: in_use(choice::after(app).await),
        after,
        live_ready: live_in_use
            .as_ref()
            .is_some_and(|resolved| choice::is_installed(&dir, &resolved.model)),
        live_in_use: in_use(live_in_use),
        two_passes,
    })
}

#[tauri::command]
pub async fn fork_models_list<R: Runtime>(app: AppHandle<R>) -> Result<ModelsView, String> {
    view(&app).await
}

fn known(provider: &str, model: &str) -> Result<ModelRef, String> {
    let listed = catalog::find(provider, model).is_some();
    let older = (provider == WHISPER
        && crate::config::WHISPER_MODEL_CATALOG
            .iter()
            .any(|(name, ..)| *name == model))
        || (provider == PARAKEET && model == "parakeet-tdt-0.6b-v2-int8");
    if listed || older {
        Ok(ModelRef::new(provider, model))
    } else {
        Err(format!("'{}' is not a model Notewright knows.", model))
    }
}

/// The model for the live transcript ("During the meeting").
#[tauri::command]
pub async fn fork_models_set_live<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
    model: String,
) -> Result<ModelsView, String> {
    let mut stored = choice::load(&app);
    stored.live = Some(known(&provider, &model)?);
    choice::save(&app, &stored)?;
    view(&app).await
}

async fn save_after<R: Runtime>(app: &AppHandle<R>, model: &ModelRef) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or("The database is not ready")?;
    SettingsRepository::save_transcript_config(
        state.db_manager.pool(),
        &model.provider,
        &model.model,
    )
    .await
    .map_err(|e| format!("Could not save the model: {}", e))
}

/// The model for the final transcript, imports and "Retranscribe".
#[tauri::command]
pub async fn fork_models_set_after<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
    model: String,
) -> Result<ModelsView, String> {
    save_after(&app, &known(&provider, &model)?).await?;
    view(&app).await
}

/// Sets both choices to the ones recommended for this Mac and starts any
/// download they need. Until a download finishes the models already installed
/// keep working (decision CT-12).
pub async fn use_recommended<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let (live, after) = catalog::recommended(ram_gb());
    let mut stored = choice::load(app);
    stored.live = Some(ModelRef::new(live.provider, live.model));
    stored.switch_offer_answered = true;
    choice::save(app, &stored)?;
    save_after(app, &ModelRef::new(after.provider, after.model)).await?;
    let engine = cohere::engine::engine()?;
    for entry in [live, after] {
        engine.start_download(app.clone(), entry.model)?;
    }
    // CT-14: speaker separation is on unless switched off; fetch its models too.
    if crate::fork::speakers::live::current().separate {
        crate::fork::voices::models::ensure(app);
    }
    Ok(())
}

/// The one-time offer (decision CT-11): yes switches, no keeps things as they are.
#[tauri::command]
pub async fn fork_models_answer_switch_offer<R: Runtime>(
    app: AppHandle<R>,
    accept: bool,
) -> Result<ModelsView, String> {
    if accept {
        use_recommended(&app).await?;
    } else {
        let mut stored = choice::load(&app);
        stored.switch_offer_answered = true;
        choice::save(&app, &stored)?;
    }
    view(&app).await
}

/// Removes a model's files. Refused while it could be in use.
#[tauri::command]
pub async fn fork_models_delete<R: Runtime>(
    app: AppHandle<R>,
    provider: String,
    model: String,
) -> Result<ModelsView, String> {
    let target = known(&provider, &model)?;
    if crate::audio::recording_commands::is_recording().await {
        return Err("A recording is in progress. Delete the model when it has finished.".into());
    }
    if crate::audio::retranscription::is_retranscription_in_progress() {
        return Err("A transcript is being written. Delete the model when it has finished.".into());
    }
    if crate::fork::voice::engines_in_use() {
        return Err(
            "A voice action is being written. Delete the model when it has finished.".into(),
        );
    }
    let dir = choice::models_dir(&app).ok_or("The app's data folder is not available")?;
    match target.provider.as_str() {
        cohere::PROVIDER => cohere::engine::engine()?.delete(&target.model).await?,
        WHISPER => {
            let engine = crate::whisper_engine::commands::WHISPER_ENGINE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .cloned();
            if let Some(engine) = engine {
                if engine.get_current_model().await.as_deref() == Some(target.model.as_str()) {
                    engine.unload_model().await;
                }
            }
            if let Some((_, filename, ..)) = crate::config::WHISPER_MODEL_CATALOG
                .iter()
                .find(|(name, ..)| *name == target.model)
            {
                remove(std::fs::remove_file(dir.join(filename)))?;
            }
        }
        PARAKEET => {
            let engine = crate::parakeet_engine::commands::PARAKEET_ENGINE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .cloned();
            if let Some(engine) = engine {
                if engine.get_current_model().await.as_deref() == Some(target.model.as_str()) {
                    engine.unload_model().await;
                }
            }
            remove(std::fs::remove_dir_all(
                dir.join("parakeet").join(&target.model),
            ))?;
        }
        _ => {}
    }
    view(&app).await
}

fn remove(result: std::io::Result<()>) -> Result<(), String> {
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Could not delete the model: {}", e))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::cohere::catalog::{FULL, NANO};

    #[test]
    fn the_offer_is_made_once_and_only_when_the_choices_differ() {
        let recommended = catalog::recommended(16.0);
        let nano = ModelRef::new(cohere::PROVIDER, NANO);
        let full = ModelRef::new(cohere::PROVIDER, FULL);
        let parakeet = ModelRef::new(PARAKEET, crate::config::DEFAULT_PARAKEET_MODEL);
        let turbo = ModelRef::new(WHISPER, "large-v3-turbo");
        assert!(offer_due(false, Some(&parakeet), Some(&turbo), recommended));
        assert!(offer_due(false, Some(&nano), Some(&turbo), recommended));
        assert!(offer_due(false, None, None, recommended));
        assert!(!offer_due(true, Some(&parakeet), Some(&turbo), recommended));
        assert!(!offer_due(false, Some(&nano), Some(&full), recommended));
    }

    #[test]
    fn exactly_the_recommended_entries_are_marked() {
        for ram in [8.0, 16.0, 64.0] {
            let recommended = catalog::recommended(ram);
            let live: Vec<_> = catalog::ENTRIES
                .iter()
                .filter(|e| same(e, recommended.0))
                .collect();
            let after: Vec<_> = catalog::ENTRIES
                .iter()
                .filter(|e| same(e, recommended.1))
                .collect();
            assert_eq!(live.len(), 1);
            assert_eq!(after.len(), 1);
            assert_eq!(live[0].model, NANO);
            assert_ne!(after[0].model, NANO);
        }
    }

    #[test]
    fn only_known_models_can_be_chosen_or_deleted() {
        assert!(known(cohere::PROVIDER, NANO).is_ok());
        assert!(known(WHISPER, "large-v3-turbo").is_ok());
        assert!(known(WHISPER, "small").is_ok(), "an older install's model");
        assert!(known(PARAKEET, "parakeet-tdt-0.6b-v2-int8").is_ok());
        assert!(known(WHISPER, "../../etc").is_err());
        assert!(known(PARAKEET, "..").is_err());
        assert!(known("cohere", "large-v3-turbo").is_err());
        assert!(known("deepgram", "nova").is_err());
    }
}

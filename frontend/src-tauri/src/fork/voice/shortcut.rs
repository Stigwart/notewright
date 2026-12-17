//! FORK: RD-6 - the global shortcut for a voice action: hold to talk,
//! release to finish. It works with the window closed. macOS asks for no
//! permission for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use super::session::{self, Origin, LISTENING};
use super::settings::{self, VoiceSettings};

static KEY_DOWN: AtomicBool = AtomicBool::new(false);
/// The shortcut macOS has given us, as saved.
static REGISTERED: Mutex<Option<String>> = Mutex::new(None);

const NOT_USABLE: &str = "A shortcut needs Control, Option or Command and one other key.";

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new().build()
}

/// The shortcut keys are down right now.
pub fn key_down() -> bool {
    KEY_DOWN.load(Ordering::SeqCst)
}

pub fn registered() -> bool {
    REGISTERED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

fn pressed<R: Runtime>(app: &AppHandle<R>) {
    // Holding a key repeats it.
    if KEY_DOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = session::state();
        if state.phase == LISTENING && !state.held {
            // Started with a click: the shortcut stops it.
            session::stop(&app).await;
        } else {
            session::start(&app, Origin::Shortcut).await;
        }
    });
}

fn released<R: Runtime>(app: &AppHandle<R>) {
    KEY_DOWN.store(false, Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = session::state();
        if state.phase == LISTENING && state.held {
            session::stop(&app).await;
        }
    });
}

/// Gives up the old shortcut and takes the one in `settings`, if it is on.
/// The error is a sentence for Settings: macOS refuses a shortcut another
/// app already holds.
pub fn apply<R: Runtime>(app: &AppHandle<R>, settings: &VoiceSettings) -> Result<(), String> {
    let manager = app.global_shortcut();
    let old = REGISTERED.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(old) = old.and_then(|old| old.parse::<Shortcut>().ok()) {
        if let Err(e) = manager.unregister(old) {
            log::warn!("The old voice shortcut could not be given up: {}", e);
        }
    }
    KEY_DOWN.store(false, Ordering::SeqCst);
    if !settings.shortcut_enabled {
        return Ok(());
    }
    if !settings::is_usable(&settings.shortcut) {
        return Err(NOT_USABLE.to_string());
    }
    let shortcut: Shortcut = settings
        .shortcut
        .parse()
        .map_err(|_| NOT_USABLE.to_string())?;
    manager
        .on_shortcut(shortcut, |app, _shortcut, event| match event.state {
            ShortcutState::Pressed => pressed(app),
            ShortcutState::Released => released(app),
        })
        .map_err(|e| {
            log::warn!("The voice shortcut could not be registered: {}", e);
            format!(
                "{} could not be set. Another app may be using it: choose a different shortcut.",
                settings::label(&settings.shortcut)
            )
        })?;
    *REGISTERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings.shortcut.clone());
    log::info!("Voice shortcut registered");
    Ok(())
}

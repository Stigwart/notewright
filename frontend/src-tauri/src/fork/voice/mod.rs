//! FORK: redesign phase 4 - voice actions (S08). I speak, the same two
//! models as a meeting write it down, and the actions are picked out into a
//! preview I edit and save. They are standalone actions with source Voice
//! (RD-1). Started from a mic button, the menu-bar menu, or a global
//! shortcut that works with the window closed (RD-6, RD-28).

pub mod commands;
pub mod extract;
pub mod session;
pub mod settings;
pub mod shortcut;
pub mod transcribe;
pub mod window;

pub use session::{capturing, engines_in_use, yield_to_meeting};

use tauri::{AppHandle, Runtime};

/// Menu-bar menu items.
pub const MENU_START: &str = "fork_voice_start";
pub const MENU_STOP: &str = "fork_voice_stop";

/// Takes the shortcut saved in Settings. Called once at startup.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let saved = settings::load(app);
    if let Err(e) = shortcut::apply(app, &saved) {
        log::warn!("Voice shortcut not available: {}", e);
    }
}

/// The menu-bar menu's line for voice actions, when one can be shown:
/// its id and text.
pub fn tray_line() -> Option<(&'static str, &'static str)> {
    match session::state().phase.as_str() {
        session::IDLE => Some((MENU_START, "Add action by voice")),
        session::LISTENING => Some((MENU_STOP, "Stop listening")),
        _ => None,
    }
}

/// A click on one of the menu-bar lines.
pub fn tray_click<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let app = app.clone();
    let start = id == MENU_START;
    tauri::async_runtime::spawn(async move {
        if start {
            session::start(&app, session::Origin::Menu).await;
        } else {
            session::stop(&app).await;
        }
    });
}

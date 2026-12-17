//! FORK: RD-28 - the floating panel a voice action shows in when the main
//! window is closed or behind other apps. It floats above them without
//! bringing Notewright forward.

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "voice";
const WIDTH: f64 = 600.0;
const HEIGHT: f64 = 220.0;
/// Down from the top of the screen, as in the design.
const TOP: f64 = 150.0;

/// The main window is the one I am looking at.
pub fn main_in_front<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window("main").is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && window.is_focused().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
    })
}

fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<tauri::WebviewWindow<R>> {
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("voice".into()))
        .title("Add action by voice")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .focused(false)
        .visible(false);
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let left = monitor.position().x as f64 / scale;
        let top = monitor.position().y as f64 / scale;
        let width = monitor.size().width as f64 / scale;
        builder = builder.position(left + (width - WIDTH) / 2.0, top + TOP);
    }
    builder.build()
}

/// Shows the panel. `focus` gives it the keyboard (Return and Esc in the
/// preview); while I am only speaking it stays out of the way.
pub fn show<R: Runtime>(app: &AppHandle<R>, focus: bool) {
    let handle = app.clone();
    let shown = app.run_on_main_thread(move || {
        let window = match handle.get_webview_window(LABEL) {
            Some(window) => window,
            None => match build(&handle) {
                Ok(window) => window,
                Err(e) => {
                    log::error!("The voice panel could not be opened: {}", e);
                    return;
                }
            },
        };
        if let Err(e) = window.show() {
            log::error!("The voice panel could not be shown: {}", e);
        }
        if focus {
            let _ = window.set_focus();
        }
    });
    if let Err(e) = shown {
        log::error!("The voice panel could not be shown: {}", e);
    }
}

pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

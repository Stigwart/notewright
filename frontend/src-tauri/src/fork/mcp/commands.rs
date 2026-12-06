//! FORK: F13 - Settings → Integrations: what to paste into an AI tool, and
//! a test run of the bundled server.

use tauri::{AppHandle, Manager, Runtime};

use super::{McpInfo, McpTest};
use crate::fork::export::settings as export_settings;

fn current_info<R: Runtime>(app: &AppHandle<R>) -> Result<McpInfo, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| {
        log::error!(
            "Could not find the app data folder for the MCP server: {}",
            e
        );
        "Notewright's data folder could not be found.".to_string()
    })?;
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()));
    let env_override = super::override_for_build(
        std::env::var_os(super::ENV_OVERRIDE),
        cfg!(debug_assertions),
    );
    let binary = super::find_binary(env_override, exe_dir.as_deref());
    // Loading the export settings also records the folder in use in
    // `export_settings.json`, which is where the server reads it.
    let meetings_folder = export_settings::load(app).root_path();
    Ok(super::info(
        &app.config().identifier,
        binary,
        &data_dir,
        &meetings_folder,
    ))
}

#[tauri::command]
pub async fn fork_mcp_info<R: Runtime>(app: AppHandle<R>) -> Result<McpInfo, String> {
    current_info(&app)
}

#[tauri::command]
pub async fn fork_mcp_test<R: Runtime>(app: AppHandle<R>) -> Result<McpTest, String> {
    let info = current_info(&app)?;
    if !info.available {
        return Ok(McpTest {
            ok: false,
            meetings: None,
            message: info.message.unwrap_or_default(),
        });
    }
    Ok(super::run_test(
        std::path::Path::new(&info.command),
        &info.args,
        super::TEST_TIMEOUT,
    )
    .await)
}

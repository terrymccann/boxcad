//! The Tauri shell. It owns the window and the running app, and carries each
//! request from the interface to boxcad-core. What a request means, and whether
//! it is allowed, is decided entirely in the core.

use boxcad_core::{App, AppSnapshot, Request};
use std::sync::Mutex;
use tauri::State;

/// Do what the interface asked and answer with how things now stand, or with
/// the reason it was refused.
#[tauri::command]
fn request(state: State<'_, Mutex<App>>, call: Request) -> Result<AppSnapshot, String> {
    // A panic elsewhere must not lock the user out of their design.
    let mut app = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    app.request(call)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Restarts the app after an update has been installed.
        .plugin(tauri_plugin_process::init())
        .manage(Mutex::new(App::start()))
        .setup(|app| {
            // Checks for, downloads and installs updates. Desktop only.
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![request])
        .run(tauri::generate_context!())
        .expect("Box CAD could not start");
}

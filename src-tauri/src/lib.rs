//! The Tauri shell. It owns the window and the open design, and carries each
//! request from the interface to boxcad-core. What a request means, and whether
//! it is allowed, is decided entirely in the core.

use boxcad_core::{History, Request, Snapshot, session};
use std::sync::Mutex;
use tauri::State;

/// The design that is open, with its undo history.
type Open = Mutex<History>;

/// Do what the interface asked and answer with how the design now looks, or
/// with the reason it was refused.
#[tauri::command]
fn request(state: State<'_, Open>, call: Request) -> Result<Snapshot, String> {
    // A panic elsewhere must not lock the user out of their design.
    let mut design = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    design.request(call)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(session::new_design()))
        .invoke_handler(tauri::generate_handler![request])
        .run(tauri::generate_context!())
        .expect("Box CAD could not start");
}

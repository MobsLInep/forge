//! forge desktop shell.
//!
//! Phase 0: a thin Tauri 2 wrapper that loads the `apps/web` build in a native
//! window. No native commands yet — the UI is entirely the shared web app.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running forge desktop application");
}

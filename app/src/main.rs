//! Prevod desktop editor: two-column segment view, read-only (T-031).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn load_segments(path: String) -> Result<Vec<prevod_app::Row>, String> {
    prevod_app::load_segments(std::path::Path::new(&path))
}

#[tauri::command]
fn start_path() -> Option<String> {
    std::env::args().nth(1)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![load_segments, start_path])
        .run(tauri::generate_context!())
        .expect("prevod desktop failed to start");
}

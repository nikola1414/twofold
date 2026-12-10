//! Prevod desktop editor (T-031, T-033, T-034). Every command calls prevod_app::Session.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use prevod_app::{Panels, Row, Session};

#[derive(Default)]
struct Open(Mutex<Option<Session>>);

fn with<T>(st: &Open, f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
    let mut g = st.0.lock().map_err(|e| e.to_string())?;
    f(g.as_mut().ok_or("no file open")?)
}

#[tauri::command]
fn open(path: String, st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    let s = Session::open(std::path::Path::new(&path))?;
    let rows = s.rows();
    *st.0.lock().map_err(|e| e.to_string())? = Some(s);
    Ok(rows)
}

#[tauri::command]
fn set_target(
    id: String,
    text: String,
    confirm: bool,
    st: tauri::State<Open>,
) -> Result<Row, String> {
    with(&st, |s| s.set_target(&id, &text, confirm))
}

#[tauri::command]
fn undo(st: tauri::State<Open>) -> Result<Option<Row>, String> {
    with(&st, |s| s.undo())
}

#[tauri::command]
fn save(st: tauri::State<Open>) -> Result<String, String> {
    with(&st, |s| {
        let r = s.save()?;
        Ok(format!(
            "Saved {} changed segment(s) to {}{}",
            r.changed_segments,
            s.save_path().display(),
            r.backup
                .map(|b| format!(" (backup: {})", b.display()))
                .unwrap_or_default()
        ))
    })
}

#[tauri::command]
fn panels(id: String, st: tauri::State<Open>) -> Result<Panels, String> {
    with(&st, |s| s.panels(&id))
}

#[tauri::command]
fn next_issue(id: String, st: tauri::State<Open>) -> Result<Option<String>, String> {
    with(&st, |s| Ok(s.next_issue(&id)))
}

#[tauri::command]
fn start_path() -> Option<String> {
    std::env::args().nth(1)
}

fn main() {
    tauri::Builder::default()
        .manage(Open::default())
        .invoke_handler(tauri::generate_handler![
            open, set_target, undo, save, panels, next_issue, start_path
        ])
        .run(tauri::generate_context!())
        .expect("prevod desktop failed to start");
}

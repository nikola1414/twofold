//! Twofold desktop editor (T-031, T-033, T-034, T-035, T-036). Every command calls twofold_app::Session.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use twofold_app::{AgentEstimate, Panels, Recent, Row, Session};
use tauri::Emitter;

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
    remember(&s);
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
fn undo(st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    with(&st, |s| s.undo())
}

#[tauri::command]
fn save(st: tauri::State<Open>) -> Result<String, String> {
    with(&st, |s| {
        let r = s.save()?;
        remember(s);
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
fn agent_estimate(st: tauri::State<Open>) -> Result<AgentEstimate, String> {
    with(&st, |s| s.agent_estimate(s.provider()?.as_ref()))
}

/// Async so the window stays responsive; progress goes out as "agent-progress" [done, total].
#[tauri::command(async)]
fn agent_run(app: tauri::AppHandle, st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    with(&st, |s| {
        let p = s.provider()?;
        s.agent_run(p.as_ref(), &|d, t| {
            let _ = app.emit("agent-progress", (d, t));
        })
    })
}

#[tauri::command]
fn agent_drafts(st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    with(&st, |s| Ok(s.agent_drafts()))
}

#[tauri::command]
fn accept(ids: Vec<String>, confirm: bool, st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    with(&st, |s| s.accept(&ids, confirm))
}

#[tauri::command]
fn reject(ids: Vec<String>, st: tauri::State<Open>) -> Result<Vec<Row>, String> {
    with(&st, |s| s.reject(&ids))
}

/// Best effort: a recent list that cannot be written must not block open or save.
fn remember(s: &Session) {
    if let Ok(f) = twofold_app::recent_file() {
        let _ = twofold_app::recent_add(&f, s.recent());
    }
}

#[tauri::command]
fn recent_list() -> Result<Vec<Recent>, String> {
    twofold_app::recent_list(&twofold_app::recent_file()?)
}

#[tauri::command]
fn recent_remove(path: String) -> Result<Vec<Recent>, String> {
    twofold_app::recent_remove(&twofold_app::recent_file()?, std::path::Path::new(&path))
}

#[tauri::command]
fn privacy(st: tauri::State<Open>) -> Result<String, String> {
    with(&st, |s| Ok(s.privacy()))
}

#[tauri::command]
fn start_path() -> Option<String> {
    std::env::args().nth(1)
}

fn main() {
    tauri::Builder::default()
        .manage(Open::default())
        .invoke_handler(tauri::generate_handler![
            open,
            set_target,
            undo,
            save,
            panels,
            next_issue,
            agent_estimate,
            agent_run,
            agent_drafts,
            accept,
            reject,
            recent_list,
            recent_remove,
            privacy,
            start_path
        ])
        .run(tauri::generate_context!())
        .expect("twofold desktop failed to start");
}

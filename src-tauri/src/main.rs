#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browse;
mod save;
mod workspace;

use std::sync::Mutex;
use tauri::{Manager, State};
use workspace::{Workspace, Workspaces};

type Session = Mutex<Workspaces>;

#[tauri::command]
fn restore_workspace(state: State<'_, Session>) -> Result<Option<Workspace>, String> {
    state.lock().map_err(|_| "Workspace unavailable")?.restore()
}

#[tauri::command]
fn check_workspace(state: State<'_, Session>) -> Result<Option<Workspace>, String> {
    state.lock().map_err(|_| "Workspace unavailable")?.check()
}

#[tauri::command]
async fn choose_workspace(
    window: tauri::WebviewWindow,
    state: State<'_, Session>,
) -> Result<Option<Workspace>, String> {
    let folder = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("Choose a workspace")
            .pick_folder()
    })
    .await
    .map_err(|_| "Could not open the folder picker")?;
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .choose(folder)
}

#[tauri::command]
async fn list_tree(
    state: State<'_, Session>,
    handle: String,
) -> Result<Vec<browse::Entry>, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .list_tree(&handle)
}

#[tauri::command]
async fn open_checklist(
    state: State<'_, Session>,
    handle: String,
    path: String,
) -> Result<zendu2::Document, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .open_checklist(&handle, &path)
}

#[tauri::command]
async fn apply_edit(
    state: State<'_, Session>,
    handle: String,
    path: String,
    revision: String,
    toggles: Vec<save::Toggle>,
    as_copy: bool,
) -> Result<(String, zendu2::Document), save::Failure> {
    state
        .lock()
        .map_err(|_| save::Failure::Io("Workspace unavailable".into()))?
        .save_toggles(&handle, &path, &revision, &toggles, as_copy)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Mutex::new(Workspaces::new(app.path().app_config_dir()?)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            restore_workspace,
            check_workspace,
            choose_workspace,
            list_tree,
            open_checklist,
            apply_edit
        ])
        .run(tauri::generate_context!())
        .expect("Failed to run Zendu2");
}

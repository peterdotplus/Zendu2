#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browse;
mod create;
mod save;
mod watch;
mod workspace;

use std::sync::Mutex;
use tauri::{Emitter, Manager, State};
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
fn watch_workspace(
    app: tauri::AppHandle,
    state: State<'_, Session>,
    handle: String,
) -> Result<(), String> {
    let key = handle.clone();
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .watch(&handle, move |failed| {
            let _ = app.emit("workspace-change", (&key, failed));
        })
}

#[tauri::command]
async fn checklist_changed(
    state: State<'_, Session>,
    handle: String,
    path: String,
    revision: String,
) -> Result<bool, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .changed(&handle, &path, &revision)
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
    operations: Vec<save::Operation>,
    as_copy: bool,
) -> Result<(String, zendu2::Document), save::Failure> {
    state
        .lock()
        .map_err(|_| save::Failure::Io("Workspace unavailable".into()))?
        .save_edits(&handle, &path, &revision, &operations, as_copy)
}

#[tauri::command]
async fn create_folder(
    state: State<'_, Session>,
    handle: String,
    parent: String,
    name: String,
) -> Result<String, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .create(&handle, &parent, &name, true)
}

#[tauri::command]
async fn create_checklist(
    state: State<'_, Session>,
    handle: String,
    parent: String,
    name: String,
) -> Result<String, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .create(&handle, &parent, &name, false)
}

#[tauri::command]
fn deletion_preview(
    state: State<'_, Session>,
    handle: String,
    path: String,
    id: String,
) -> Result<Option<usize>, String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .deletion_preview(&handle, &path, &id)
}

#[tauri::command]
fn open_external(state: State<'_, Session>, handle: String, path: String) -> Result<(), String> {
    state
        .lock()
        .map_err(|_| "Workspace unavailable")?
        .open_external(&handle, &path)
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
            watch_workspace,
            checklist_changed,
            choose_workspace,
            list_tree,
            open_checklist,
            apply_edit,
            create_folder,
            create_checklist,
            deletion_preview,
            open_external
        ])
        .run(tauri::generate_context!())
        .expect("Failed to run Zendu2");
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn sample_checklist() -> Result<zendu2::Document, &'static str> {
    zendu2::parse(include_bytes!("../Marketing.md").to_vec(), "Marketing")
        .map_err(|_| "The sample contains invalid UTF-8 or unresolved conflict markers.")
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![sample_checklist])
        .run(tauri::generate_context!())
        .expect("Failed to run Zendu2");
}

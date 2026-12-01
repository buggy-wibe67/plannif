//! Coquille Tauri : expose le service applicatif `edt-app` à l'interface via une
//! commande unique `api(method, params)`. Aucune logique métier ici.

use edt_app::{ApiError, AppService};
use tauri::Manager;

#[tauri::command]
async fn api(state: tauri::State<'_, AppService>, method: String, params: serde_json::Value) -> Result<serde_json::Value, ApiError> {
    state.dispatch(&method, params)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let db = dir.join("edt-college.sqlite");
            let service = AppService::open(&db).map_err(|e| format!("Ouverture de la base {} impossible : {e}", db.display()))?;
            app.manage(service);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![api])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de l'application");
}

//! Serveur HTTP local exposant le même service que l'application Tauri.
//!
//! Usage : `cargo run -p edt-devserver` puis `npm run dev:web` (interface sur
//! http://localhost:1420, appels relayés vers http://127.0.0.1:1421/api/…).
//!
//! - `POST /api/<commande>` avec des paramètres JSON → réponse JSON (200) ou
//!   `ApiError` JSON (400).
//! - Les autres chemins servent l'interface compilée (`dist/`) si elle existe.
//!
//! Il n'écoute que sur 127.0.0.1. Il sert au développement et aux tests de
//! l'interface dans un navigateur ; il préfigure la future version web.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use edt_app::AppService;
use tiny_http::{Header, Method, Response, Server};

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("en-tête valide")
}

fn main() {
    let port: u16 = std::env::var("EDT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(1421);
    let data_dir = std::env::var("EDT_DATA_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("data"));
    let db = data_dir.join("edt-college.sqlite");
    let dist = std::env::var("EDT_DIST").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("dist"));
    let service = Arc::new(AppService::open(&db).unwrap_or_else(|e| panic!("Ouverture de la base {} impossible : {e}", db.display())));
    let server = Server::http(("127.0.0.1", port)).unwrap_or_else(|e| panic!("Port {port} indisponible : {e}"));
    println!("Serveur de développement : http://127.0.0.1:{port} (base : {})", db.display());

    for mut request in server.incoming_requests() {
        let service = service.clone();
        let dist = dist.clone();
        std::thread::spawn(move || {
            let url = request.url().split('?').next().unwrap_or("/").to_string();
            if let Some(method) = url.strip_prefix("/api/") {
                if request.method() != &Method::Post {
                    let _ = request.respond(Response::from_string("POST attendu").with_status_code(405));
                    return;
                }
                let mut body = String::new();
                let _ = request.as_reader().read_to_string(&mut body);
                let params = if body.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null)
                };
                let (status, payload) = match service.dispatch(method, params) {
                    Ok(v) => (200, v),
                    Err(e) => (400, serde_json::to_value(&e).unwrap_or_default()),
                };
                let resp = Response::from_string(payload.to_string())
                    .with_status_code(status)
                    .with_header(header("Content-Type", "application/json; charset=utf-8"));
                let _ = request.respond(resp);
                return;
            }
            // Fichiers statiques de l'interface compilée.
            let rel = url.trim_start_matches('/');
            let mut path = dist.join(if rel.is_empty() { "index.html" } else { rel });
            if rel.contains("..") || !path.is_file() {
                path = dist.join("index.html");
            }
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let _ = request.respond(Response::from_data(bytes).with_header(header("Content-Type", content_type(&path))));
                }
                Err(_) => {
                    let _ = request.respond(
                        Response::from_string("Interface non compilée : lancez `npm run build` ou `npm run dev:web`.")
                            .with_status_code(404),
                    );
                }
            }
        });
    }
}

pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod external_packs;
pub mod modpacks;
pub mod rooms;
pub mod yggdrasil;

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Json;
use axum::Router;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

use crate::db::Db;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<config::ServerConfig>,
    pub db: Arc<Db>,
    pub rsa: Arc<db::RsaKeys>,
    pub http: reqwest::Client,
    pub rooms: Arc<rooms::RoomManager>,
    pub sessions: Arc<parking_lot::Mutex<std::collections::HashMap<String, yggdrasil::JoinSession>>>,
    pub data_dir: PathBuf,
    pub textures_dir: PathBuf,
    pub modpacks_dir: PathBuf,
    pub admin_ui_dir: Option<PathBuf>,
}

impl AppState {
    pub fn init() -> anyhow::Result<Self> {
        let cfg = config::load_config();
        let data_dir = config::get_data_dir();
        Self::init_with_data_dir(cfg, data_dir, resolve_admin_ui_dir())
    }

    pub fn init_with_data_dir(
        cfg: config::ServerConfig,
        data_dir: PathBuf,
        admin_ui_dir: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        let textures_dir = data_dir.join("textures");
        let modpacks_dir = data_dir.join("modpacks");
        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&textures_dir)?;
        std::fs::create_dir_all(&modpacks_dir)?;
        let db = Arc::new(Db(parking_lot::Mutex::new(db::open_connection(&data_dir)?)));
        db::init_db(&db, &cfg)?;
        let rsa = Arc::new(db::load_or_create_rsa_keys(&data_dir)?);
        let http = reqwest::Client::builder()
            .user_agent("StellariaBackend/2.0")
            .build()?;
        Ok(Self {
            cfg: Arc::new(cfg),
            db,
            rsa,
            http,
            rooms: Arc::new(rooms::RoomManager::default()),
            sessions: Arc::new(parking_lot::Mutex::new(std::collections::HashMap::new())),
            data_dir,
            textures_dir,
            modpacks_dir,
            admin_ui_dir,
        })
    }
}

/// Ищем каталог админ-UI (`backend-rs/admin_ui` или `admin_ui`).
fn resolve_admin_ui_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("STELLARIA_ADMIN_UI_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("backend-rs").join("admin_ui"));
        candidates.push(cwd.join("admin_ui"));
        candidates.push(cwd.join("..").join("backend-rs").join("admin_ui"));
        candidates.push(cwd.join("..").join("admin_ui"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("admin_ui"));
            candidates.push(exe_dir.join("backend-rs").join("admin_ui"));
            if let Some(up1) = exe_dir.parent() {
                candidates.push(up1.join("backend-rs").join("admin_ui"));
                if let Some(up2) = up1.parent() {
                    candidates.push(up2.join("backend-rs").join("admin_ui"));
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_dir())
}

pub fn build_router(state: AppState) -> Router {
    let mut app = Router::new()
        .route("/api/health", get(health))
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/", get(root_redirect))
        .merge(yggdrasil::router())
        .merge(auth::router())
        .merge(modpacks::router())
        .merge(rooms::router())
        .layer(axum::extract::DefaultBodyLimit::max(256 * 1024 * 1024))
        .layer(CorsLayer::very_permissive());

    if let Some(dir) = state.admin_ui_dir.clone() {
        app = app
            .route("/admin", get(admin_index))
            .route("/admin/", get(admin_index))
            .nest_service("/admin/static", ServeDir::new(dir));
    }
    app.with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "server_name": db::get_setting(&state.db, "server_name", "Stellaria"),
        "require_invite": db::get_setting(&state.db, "require_invite", "1") == "1",
    }))
}

async fn root_redirect() -> Response {
    (
        StatusCode::TEMPORARY_REDIRECT,
        [(header::LOCATION, "/admin")],
    )
        .into_response()
}

async fn admin_index(State(state): State<AppState>) -> Response {
    match &state.admin_ui_dir {
        Some(dir) => {
            let index = dir.join("index.html");
            match std::fs::read(&index) {
                Ok(bytes) => (
                    [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                    axum::body::Body::from(bytes),
                )
                    .into_response(),
                Err(_) => error::ApiError::not_found("Admin UI not found").into_response(),
            }
        }
        None => error::ApiError::not_found("Admin UI not found").into_response(),
    }
}
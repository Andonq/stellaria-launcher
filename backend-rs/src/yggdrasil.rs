pub mod auth_routes;
pub mod profiles;
pub mod session_routes;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rsa::pkcs1v15::SigningKey;
use serde_json::{json, Value};
use sha1::Sha1;
use signature::{SignatureEncoding, Signer};

use crate::error::ApiError;
use crate::AppState;

/// Сессия join->hasJoined (TTL 60 секунд), аналог _JOIN_SESSIONS из yggdrasil.py.
#[derive(Clone)]
pub struct JoinSession {
    pub uuid: String,
    pub username: String,
    pub ts: f64,
}

pub const SESSION_TTL_SECONDS: f64 = 60.0;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/yggdrasil", get(yggdrasil_root))
        .route("/api/yggdrasil/", get(yggdrasil_root))
        .merge(auth_routes::router())
        .merge(session_routes::router())
        .merge(profiles::router())
        .route("/textures/{texture_hash}", get(get_texture))
}

/// Аналог _ygg_error: {"error": ..., "errorMessage": ...}.
pub fn ygg_error(status: StatusCode, error: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": error, "errorMessage": message })),
    )
        .into_response()
}

pub fn forbidden(message: &str) -> Response {
    ygg_error(
        StatusCode::FORBIDDEN,
        "ForbiddenOperationException",
        message,
    )
}

/// Исход ошибки yggdrasil-роута: либо 403 с сообщением, либо обычная ApiError.
pub enum YggFail {
    Msg(&'static str),
    Api(ApiError),
}

impl From<rusqlite::Error> for YggFail {
    fn from(e: rusqlite::Error) -> Self {
        YggFail::Api(e.into())
    }
}

impl From<ApiError> for YggFail {
    fn from(e: ApiError) -> Self {
        YggFail::Api(e)
    }
}

pub fn finish<T>(
    res: Result<T, YggFail>,
    ok: impl FnOnce(T) -> Response,
) -> Response {
    match res {
        Ok(v) => ok(v),
        Err(YggFail::Msg(m)) => forbidden(m),
        Err(YggFail::Api(e)) => e.into_response(),
    }
}

pub fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

/// Аналог _resolve_base_url: настройка public_url либо Host-заголовок запроса.
pub fn resolve_base_url(state: &AppState, headers: &HeaderMap, uri: &Uri) -> String {
    let configured = crate::db::get_setting(&state.db, "public_url", "")
        .trim()
        .trim_end_matches('/')
        .to_string();
    if !configured.is_empty() {
        return configured;
    }
    let scheme = uri.scheme_str().unwrap_or("http");
    if let Some(auth) = uri.authority() {
        return format!("{scheme}://{}", auth.as_str());
    }
    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        return format!("{scheme}://{host}").trim_end_matches('/').to_string();
    }
    String::from("http://127.0.0.1:8765")
}

/// Аналог _skin_domains: {127.0.0.1, localhost} + hostname из public_url + Host запроса.
pub fn skin_domains(state: &AppState, headers: &HeaderMap, uri: &Uri) -> Vec<String> {
    let mut domains = std::collections::BTreeSet::new();
    domains.insert("127.0.0.1".to_string());
    domains.insert("localhost".to_string());
    let pub_url = crate::db::get_setting(&state.db, "public_url", "");
    let pub_trimmed = pub_url.trim();
    if !pub_trimmed.is_empty() {
        if let Ok(parsed) = pub_trimmed.parse::<Uri>() {
            if let Some(host) = parsed.host() {
                domains.insert(host.to_string());
            }
        }
    }
    if let Some(host) = uri.host() {
        domains.insert(host.to_string());
    } else if let Some(host_hdr) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        let host_only = host_hdr.split(':').next().unwrap_or(host_hdr).trim();
        if !host_only.is_empty() {
            domains.insert(host_only.to_string());
        }
    }
    domains.into_iter().collect()
}

/// Аналог build_signed_profile: textures JSON + подпись PKCS#1 v1.5 / SHA-1.
pub fn build_signed_profile(
    state: &AppState,
    u: &crate::db::UserRow,
    base_url: &str,
    signed: bool,
) -> Result<Value, ApiError> {
    let uid = u.uuid.replace('-', "").to_lowercase();
    let mut textures_map = serde_json::Map::new();
    if let Some(skin_hash) = &u.skin_hash {
        let mut entry = json!({ "url": format!("{base_url}/textures/{skin_hash}.png") });
        if u.skin_model == "slim" {
            entry["metadata"] = json!({ "model": "slim" });
        }
        textures_map.insert("SKIN".to_string(), entry);
    }
    if let Some(cape_hash) = &u.cape_hash {
        textures_map.insert(
            "CAPE".to_string(),
            json!({ "url": format!("{base_url}/textures/{cape_hash}.png") }),
        );
    }
    let payload = json!({
        "timestamp": chrono::Utc::now().timestamp_millis(),
        "profileId": uid,
        "profileName": u.username,
        "textures": textures_map,
    });
    let payload_str = serde_json::to_string(&payload)
        .map_err(|_| ApiError::internal("Ошибка сборки профиля"))?;
    let value_b64 = STANDARD.encode(payload_str.as_bytes());

    let mut prop = json!({ "name": "textures", "value": value_b64 });
    if signed {
        let signing_key = SigningKey::<Sha1>::new(state.rsa.private.clone());
        let sig = signing_key.sign(value_b64.as_bytes());
        prop["signature"] = json!(STANDARD.encode(sig.to_bytes()));
    }
    Ok(json!({ "id": uid, "name": u.username, "properties": [prop] }))
}

/// Аналог _profile_summary.
pub fn profile_summary(u: &crate::db::UserRow) -> Value {
    json!({
        "id": u.uuid.replace('-', "").to_lowercase(),
        "name": u.username,
    })
}

async fn yggdrasil_root(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Json<Value> {
    Json(json!({
        "meta": {
            "serverName": crate::db::get_setting(&state.db, "server_name", "Stellaria"),
            "implementationName": "stellaria",
            "implementationVersion": "1.0.0",
            "feature.non_email_login": true,
        },
        "skinDomains": skin_domains(&state, &headers, &uri),
        "signaturePublickey": state.rsa.public_pem,
    }))
}

async fn get_texture(State(state): State<AppState>, Path(texture_hash): Path<String>) -> Response {
    let hash = texture_hash
        .strip_suffix(".png")
        .unwrap_or(&texture_hash)
        .to_lowercase();
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return ApiError::not_found("Texture not found").into_response();
    }
    let path = state.textures_dir.join(format!("{hash}.png"));
    if !path.is_file() {
        return ApiError::not_found("Texture not found").into_response();
    }
    match std::fs::read(&path) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "image/png")],
            axum::body::Body::from(bytes),
        )
            .into_response(),
        Err(_) => ApiError::not_found("Texture not found").into_response(),
    }
}
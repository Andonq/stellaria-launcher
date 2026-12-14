pub mod accounts;
pub mod admin;
pub mod invites_settings;
pub mod news;
pub mod profile_session;
pub mod shared;
pub mod skin;

use axum::response::Response;
use axum::Router;

use crate::db::UserRow;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(accounts::router())
        .merge(profile_session::router())
        .merge(skin::router())
        .merge(admin::router())
        .merge(invites_settings::router())
        .merge(news::router())
}

/// Аналог get_bearer_token: заголовок Authorization: Bearer ... .
pub fn bearer_token(headers: &axum::http::HeaderMap) -> Option<String> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let value = value.strip_prefix("Bearer ")?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Аналог get_current_user из Python: токен из Authorization или ?token=.
pub fn current_user(
    state: &AppState,
    headers: &axum::http::HeaderMap,
    query_token: Option<String>,
) -> Result<UserRow, ApiError> {
    let token = bearer_token(headers)
        .or(query_token)
        .ok_or_else(|| ApiError::unauthorized("Не авторизован"))?;
    state.db.with(|conn| {
        conn.query_row(
            "SELECT u.* FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.access_token = ?1",
            rusqlite::params![token],
            UserRow::from_row,
        )
        .map_err(|_| ApiError::unauthorized("Недействительная сессия"))
    })
}

pub fn require_admin(user: &UserRow) -> Result<(), ApiError> {
    if user.is_admin {
        Ok(())
    } else {
        Err(ApiError::forbidden("Требуются права администратора"))
    }
}

pub fn user_public(u: &UserRow) -> serde_json::Value {
    serde_json::json!({
        "id": u.id,
        "uuid": u.uuid,
        "username": u.username,
        "is_admin": u.is_admin,
        "is_banned": u.is_banned,
        "skin_hash": u.skin_hash,
        "skin_model": if u.skin_model.is_empty() { "classic".to_string() } else { u.skin_model.clone() },
        "skin_url": u.skin_hash.as_ref().map(|h| format!("/textures/{h}.png")),
        "cape_hash": u.cape_hash,
        "cape_url": u.cape_hash.as_ref().map(|h| format!("/textures/{h}.png")),
        "provider": u.provider,
        "created_at": u.created_at,
    })
}

pub type ApiResult = Result<Response, ApiError>;
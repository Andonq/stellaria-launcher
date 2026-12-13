use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::params;
use serde_json::json;

use crate::auth::{bearer_token, current_user, user_public, ApiResult};
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/auth/me", get(me)).route("/api/auth/logout", get(logout))
}

async fn me(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult {
    let user = current_user(&state, &headers, q.get("token").cloned())?;
    Ok(Json(json!({ "user": user_public(&user) })).into_response())
}

async fn logout(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult {
    let token = bearer_token(&headers)
        .or(q.get("token").cloned())
        .ok_or(ApiError::unauthorized("Не авторизован"))?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute("DELETE FROM tokens WHERE access_token = ?1", params![token])?;
        Ok(())
    })?;
    Ok(Json(json!({ "ok": true })).into_response())
}
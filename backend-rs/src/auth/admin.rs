use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;

use crate::auth::{current_user, shared, user_public, ApiResult};
use crate::db;
use crate::db::UserRow;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/users", get(list_users))
        .route("/api/admin/users/{id}/ban", post(ban_user))
        .route("/api/admin/users/{id}/reset-password", post(reset_password))
        .route("/api/admin/users/{id}", delete(delete_user))
}

async fn admin_login(State(state): State<AppState>, Json(body): Json<crate::auth::accounts::LoginRequest>) -> ApiResult {
    match shared::login_user(&state, &body.username, &body.password, true) {
        Ok((user, at, ct)) => shared::auth_response(&user, &at, &ct),
        Err(e) => Err(e),
    }
}

async fn list_users(State(state): State<AppState>, headers: axum::http::HeaderMap) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let users = state.db.with(|conn| -> Result<Vec<serde_json::Value>, ApiError> {
        let mut stmt = conn.prepare("SELECT * FROM users ORDER BY is_admin DESC, id ASC")?;
        let rows = stmt
            .query_map([], UserRow::from_row)?
            .filter_map(Result::ok)
            .map(|u| user_public(&u))
            .collect();
        Ok(rows)
    })?;
    Ok(Json(json!({ "users": users })).into_response())
}

#[derive(Deserialize)]
struct BanBody {
    banned: bool,
}

async fn ban_user(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(user_id): Path<i64>,
    Json(body): Json<BanBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    if user_id == admin.id {
        return Err(ApiError::bad_request("Нельзя заблокировать самого себя"));
    }
    let res = state.db.with(|conn| -> Result<UserRow, ApiError> {
        let exists: bool = conn
            .query_row("SELECT 1 FROM users WHERE id = ?1", params![user_id], |_| Ok(()))
            .is_ok();
        if !exists {
            return Err(ApiError::not_found("Пользователь не найден"));
        }
        conn.execute(
            "UPDATE users SET is_banned = ?1 WHERE id = ?2",
            params![if body.banned { 1i64 } else { 0 }, user_id],
        )?;
        if body.banned {
            conn.execute("DELETE FROM tokens WHERE user_id = ?1", params![user_id])?;
        }
        conn.query_row("SELECT * FROM users WHERE id = ?1", params![user_id], UserRow::from_row)
            .map_err(|_| ApiError::not_found("Пользователь не найден"))
    })?;
    Ok(Json(json!({ "user": user_public(&res) })).into_response())
}

#[derive(Deserialize)]
struct ResetPasswordBody {
    new_password: String,
}

async fn reset_password(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(user_id): Path<i64>,
    Json(body): Json<ResetPasswordBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    if body.new_password.len() < 4 {
        return Err(ApiError::bad_request("Пароль должен быть не короче 4 символов"));
    }
    let hash = db::hash_password(&body.new_password)?;
    let ok = state.db.with(|conn| -> bool {
        let exists: bool = conn
            .query_row("SELECT 1 FROM users WHERE id = ?1", params![user_id], |_| Ok(()))
            .is_ok();
        if !exists {
            return false;
        }
        if conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![hash, user_id]).is_err() {
            return false;
        }
        conn.execute("DELETE FROM tokens WHERE user_id = ?1", params![user_id]).is_ok()
    });
    if !ok {
        return Err(ApiError::not_found("Пользователь не найден"));
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn delete_user(State(state): State<AppState>, headers: axum::http::HeaderMap, Path(user_id): Path<i64>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    if user_id == admin.id {
        return Err(ApiError::bad_request("Нельзя удалить самого себя"));
    }
    let changed = state.db.with(|conn| {
        conn.execute("DELETE FROM users WHERE id = ?1", params![user_id]).unwrap_or(0)
    });
    if changed == 0 {
        return Err(ApiError::not_found("Пользователь не найден"));
    }
    Ok(Json(json!({ "ok": true })).into_response())
}
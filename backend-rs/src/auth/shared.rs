use axum::response::IntoResponse;
use rusqlite::params;
use serde_json::json;
use uuid::Uuid;

use crate::auth::ApiResult;
use crate::db::{self, UserRow};
use crate::error::ApiError;

pub fn issue_session(conn: &rusqlite::Connection, user_id: i64, is_admin_session: bool) -> rusqlite::Result<(String, String)> {
    let access_token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let client_token = Uuid::new_v4().simple().to_string();
    conn.execute(
        "INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![access_token, client_token, user_id, if is_admin_session { 1i64 } else { 0 }, db::utc_now_iso()],
    )?;
    Ok((access_token, client_token))
}

pub fn validate_username(username: &str) -> Result<(), ApiError> {
    if username.chars().count() < 3 || username.chars().count() > 16 {
        return Err(ApiError::bad_request("Ник должен содержать 3–16 символов (латиница, цифры, _)"));
    }
    if !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(ApiError::bad_request("Ник должен содержать 3–16 символов (латиница, цифры, _)"));
    }
    Ok(())
}

pub fn login_user(
    state: &crate::AppState,
    username: &str,
    password: &str,
    is_admin_session: bool,
) -> Result<(UserRow, String, String), ApiError> {
    let username = username.trim().to_string();
    let admin_required = is_admin_session;
    state.db.with(|conn| -> Result<_, ApiError> {
        let user = conn
            .query_row("SELECT * FROM users WHERE username = ?1", params![username], UserRow::from_row)
            .map_err(|_| ApiError::unauthorized("Неверный логин или пароль"))?;
        if !db::verify_password(password, &user.password_hash) {
            return Err(ApiError::unauthorized("Неверный логин или пароль"));
        }
        if admin_required && !user.is_admin {
            return Err(ApiError::forbidden("У этого аккаунта нет прав администратора"));
        }
        if user.is_banned {
            return Err(ApiError::forbidden("Аккаунт заблокирован"));
        }
        let (access_token, client_token) = issue_session(conn, user.id, admin_required)?;
        Ok((user, access_token, client_token))
    })
}

pub fn auth_response(user: &UserRow, access_token: &str, client_token: &str) -> ApiResult {
    Ok(axum::Json(json!({
        "access_token": access_token,
        "client_token": client_token,
        "user": crate::auth::user_public(user),
    })).into_response())
}
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::{shared, ApiResult};
use crate::db;
use crate::db::UserRow;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub invite_code: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

async fn register(State(state): State<AppState>, Json(body): Json<RegisterRequest>) -> ApiResult {
    let username = body.username.trim().to_string();
    shared::validate_username(&username)?;
    if body.password.len() < 4 {
        return Err(ApiError::bad_request("Пароль должен быть не короче 4 символов"));
    }

    let require_invite = db::get_setting(&state.db, "require_invite", "1") == "1";
    let code = body
        .invite_code
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_uppercase);
    if require_invite && code.is_none() {
        return Err(ApiError::bad_request("Требуется инвайт-код"));
    }

    let res = state.db.with(|conn| -> Result<_, ApiError> {
        let taken: bool = conn
            .query_row("SELECT 1 FROM users WHERE username = ?1", params![username], |_| Ok(()))
            .is_ok();
        if taken {
            return Err(ApiError::conflict("Этот ник уже занят"));
        }

        if let Some(code) = &code {
            let (max_uses, used_count): (i64, i64) = conn
                .query_row(
                    "SELECT max_uses, used_count FROM invites WHERE code = ?1",
                    params![code],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(|_| ApiError::bad_request("Неверный инвайт-код"))?;
            if used_count >= max_uses {
                return Err(ApiError::bad_request("Лимит использований инвайт-кода исчерпан"));
            }
            conn.execute(
                "UPDATE invites SET used_count = used_count + 1 WHERE code = ?1",
                params![code],
            )?;
        }

        let hash = db::hash_password(&body.password)?;
        let uuid = Uuid::new_v4().simple().to_string();
        conn.execute(
            "INSERT INTO users (uuid, username, password_hash, is_admin, is_banned, skin_model, created_at) VALUES (?1, ?2, ?3, 0, 0, 'classic', ?4)",
            params![uuid, username, hash, db::utc_now_iso()],
        )?;
        let user_id: i64 = conn.last_insert_rowid();
        let (access_token, client_token) = shared::issue_session(conn, user_id, false)?;
        let user: UserRow = conn.query_row("SELECT * FROM users WHERE id = ?1", params![user_id], UserRow::from_row)?;
        Ok((user, access_token, client_token))
    });
    match res {
        Ok((user, at, ct)) => shared::auth_response(&user, &at, &ct),
        Err(e) => Err(e),
    }
}

async fn login(State(state): State<AppState>, Json(body): Json<LoginRequest>) -> ApiResult {
    match shared::login_user(&state, &body.username, &body.password, false) {
        Ok((user, at, ct)) => shared::auth_response(&user, &at, &ct),
        Err(e) => Err(e),
    }
}
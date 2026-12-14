use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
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
        .route("/api/auth/ely-sync", post(ely_sync))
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

#[derive(Deserialize)]
pub struct ElySyncRequest {
    pub username: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub provider: Option<String>,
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

/// Зеркалирование аккаунта Ely.by в таблицу `users` (видимость в админ-панели).
/// Пароль задаётся рандомным (вход выполняется только через Ely.by/Yggdrasil),
/// поэтому endpoint не выдаёт сессию и не принимает пароль.
async fn ely_sync(State(state): State<AppState>, Json(body): Json<ElySyncRequest>) -> ApiResult {
    let username = body.username.trim().to_string();
    if username.is_empty() {
        return Err(ApiError::bad_request("Не передан username Ely.by"));
    }
    let uuid = if body.uuid.trim().is_empty() {
        Uuid::new_v4().simple().to_string()
    } else {
        body.uuid.trim().replace('-', "")
    };
    let res = state.db.with(|conn| -> Result<_, ApiError> {
        // Схлопываем повторный вход под тем же ником (регистронезависимо).
        let existing: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, uuid FROM users WHERE username = ?1",
                params![username],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, _)) = existing {
            conn.execute(
                "UPDATE users SET provider = 'ely', uuid = ?1 WHERE id = ?2",
                params![uuid, id],
            )?;
        } else {
            let hash = db::hash_password(&Uuid::new_v4().to_string())?;
            conn.execute(
                "INSERT INTO users (uuid, username, password_hash, is_admin, is_banned, skin_model, provider, created_at) VALUES (?1, ?2, ?3, 0, 0, 'classic', 'ely', ?4)",
                params![uuid, username, hash, db::utc_now_iso()],
            )?;
        }
        let user: UserRow = conn.query_row(
            "SELECT * FROM users WHERE username = ?1 COLLATE NOCASE",
            params![username],
            UserRow::from_row,
        )?;
        Ok(user)
    })?;
    Ok(Json(json!({ "ok": true, "user": crate::auth::user_public(&res) })).into_response())
}
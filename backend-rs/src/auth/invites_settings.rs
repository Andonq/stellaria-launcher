use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::{delete, get};
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;

use crate::auth::{current_user, ApiResult};
use crate::db;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/admin/invites", get(list_invites).post(create_invite))
        .route("/api/admin/invites/{code}", delete(delete_invite))
        .route("/api/admin/settings", get(get_settings).put(update_settings))
}

async fn list_invites(State(state): State<AppState>, headers: axum::http::HeaderMap) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let invites = state.db.with(|conn| -> Result<Vec<serde_json::Value>, ApiError> {
        let mut stmt = conn.prepare("SELECT * FROM invites ORDER BY created_at DESC")?;
        let rows = stmt
            .query_map([], |r| Ok(db::row_to_json(r)))?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    })?;
    Ok(Json(json!({ "invites": invites })).into_response())
}

#[derive(Deserialize)]
struct InviteCreateBody {
    #[serde(default)]
    code: Option<String>,
    #[serde(default = "default_max_uses")]
    max_uses: i64,
    #[serde(default)]
    note: Option<String>,
}

fn default_max_uses() -> i64 {
    10
}

async fn create_invite(State(state): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<InviteCreateBody>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    if body.max_uses < 1 {
        return Err(ApiError::bad_request("max_uses должен быть >= 1"));
    }
    let code = body
        .code
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_uppercase)
        .unwrap_or_else(|| {
            let id = uuid::Uuid::new_v4();
            format!("STL-{}", hex::encode_upper(&id.as_bytes()[..4]))
        });
    let res = state.db.with(|conn| -> Result<serde_json::Value, ApiError> {
        let exists: bool = conn
            .query_row("SELECT 1 FROM invites WHERE code = ?1", params![code], |_| Ok(()))
            .is_ok();
        if exists {
            return Err(ApiError::conflict("Такой инвайт-код уже существует"));
        }
        conn.execute(
            "INSERT INTO invites (code, max_uses, used_count, created_by, created_at, note) VALUES (?1, ?2, 0, ?3, ?4, ?5)",
            params![code, body.max_uses, admin.username, db::utc_now_iso(), body.note.as_deref().map(str::trim).unwrap_or("")],
        )?;
        let mut stmt = conn.prepare("SELECT * FROM invites WHERE code = ?1")?;
        let row = stmt
            .query_map(params![code], |r| Ok(db::row_to_json(r)))?
            .next()
            .transpose()?
            .ok_or_else(|| ApiError::internal("Ошибка создания инвайта"))?;
        Ok(row)
    });
    match res {
        Ok(invite) => Ok(Json(json!({ "invite": invite })).into_response()),
        Err(e) => Err(e),
    }
}

async fn delete_invite(State(state): State<AppState>, headers: axum::http::HeaderMap, Path(code): Path<String>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let changed = state.db.with(|conn| {
        conn.execute("DELETE FROM invites WHERE code = ?1", params![code]).unwrap_or(0)
    });
    if changed == 0 {
        return Err(ApiError::not_found("Инвайт-код не найден"));
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn get_settings(State(state): State<AppState>, headers: axum::http::HeaderMap) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    Ok(Json(settings_json(&state)).into_response())
}

#[derive(Deserialize)]
struct SettingsUpdateBody {
    #[serde(default)]
    require_invite: Option<bool>,
    #[serde(default)]
    public_url: Option<String>,
    #[serde(default)]
    server_name: Option<String>,
    #[serde(default)]
    curseforge_api_key: Option<String>,
}

async fn update_settings(State(state): State<AppState>, headers: axum::http::HeaderMap, Json(body): Json<SettingsUpdateBody>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    if let Some(v) = body.require_invite {
        db::set_setting(&state.db, "require_invite", if v { "1" } else { "0" })?;
    }
    if let Some(v) = &body.public_url {
        db::set_setting(&state.db, "public_url", v.trim().trim_end_matches('/'))?;
    }
    if let Some(v) = &body.server_name {
        if !v.trim().is_empty() {
            db::set_setting(&state.db, "server_name", v.trim())?;
        }
    }
    if let Some(v) = &body.curseforge_api_key {
        db::set_setting(&state.db, "curseforge_api_key", v.trim())?;
    }
    Ok(Json(settings_json(&state)).into_response())
}

fn settings_json(state: &AppState) -> serde_json::Value {
    json!({
        "require_invite": db::get_setting(&state.db, "require_invite", "1") == "1",
        "public_url": db::get_setting(&state.db, "public_url", "http://127.0.0.1:8765"),
        "server_name": db::get_setting(&state.db, "server_name", "Stellaria"),
        "curseforge_api_key": db::get_curseforge_api_key(&state.db),
    })
}
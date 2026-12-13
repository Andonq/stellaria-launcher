use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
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
        .route("/api/news", get(list_news))
        .route("/api/admin/news", post(create_news))
        .route("/api/admin/news/{id}", put(update_news).delete(delete_news))
}

async fn list_news(State(state): State<AppState>) -> ApiResult {
    let items = state.db.with(|conn| -> Result<Vec<serde_json::Value>, ApiError> {
        let mut stmt = conn.prepare("SELECT * FROM news ORDER BY pinned DESC, id DESC LIMIT 30")?;
        let rows = stmt
            .query_map([], |r| Ok(db::row_to_json(r)))?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    })?;
    Ok(Json(json!({ "news": items })).into_response())
}

#[derive(Deserialize)]
struct NewsWriteBody {
    #[serde(default = "default_tag")]
    tag: Option<String>,
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    pinned: bool,
}

fn default_tag() -> Option<String> {
    Some("ОБНОВЛЕНИЕ".to_string())
}

async fn create_news(State(state): State<AppState>, headers: axum::http::HeaderMap, Json(payload): Json<NewsWriteBody>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(ApiError::bad_request("Введите заголовок новости"));
    }
    let tag: String = payload.tag.as_deref().unwrap_or("ОБНОВЛЕНИЕ").trim().chars().take(24).collect::<String>().to_uppercase();
    let res = state.db.with(|conn| -> Result<serde_json::Value, ApiError> {
        conn.execute(
            "INSERT INTO news (tag, title, body, pinned, author, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![tag, title, payload.body.as_deref().map(str::trim).unwrap_or(""), if payload.pinned { 1i64 } else { 0 }, admin.username, db::utc_now_iso()],
        )?;
        let id = conn.last_insert_rowid();
        let mut stmt = conn.prepare("SELECT * FROM news WHERE id = ?1")?;
        let row = stmt
            .query_map(params![id], |r| Ok(db::row_to_json(r)))?
            .next()
            .transpose()?
            .ok_or_else(|| ApiError::internal("Ошибка чтения новости"))?;
        Ok(row)
    });
    match res {
        Ok(item) => Ok(Json(json!({ "item": item })).into_response()),
        Err(e) => Err(e),
    }
}

async fn update_news(State(state): State<AppState>, headers: axum::http::HeaderMap, Path(news_id): Path<i64>, Json(payload): Json<NewsWriteBody>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(ApiError::bad_request("Введите заголовок новости"));
    }
    let tag: String = payload.tag.as_deref().unwrap_or("ОБНОВЛЕНИЕ").trim().chars().take(24).collect::<String>().to_uppercase();
    let res = state.db.with(|conn| -> Result<serde_json::Value, ApiError> {
        let changed = conn.execute(
            "UPDATE news SET tag = ?1, title = ?2, body = ?3, pinned = ?4 WHERE id = ?5",
            params![tag, title, payload.body.as_deref().map(str::trim).unwrap_or(""), if payload.pinned { 1i64 } else { 0 }, news_id],
        ).unwrap_or(0);
        if changed == 0 {
            return Err(ApiError::not_found("Новость не найдена"));
        }
        let mut stmt = conn.prepare("SELECT * FROM news WHERE id = ?1")?;
        let row = stmt
            .query_map(params![news_id], |r| Ok(db::row_to_json(r)))?
            .next()
            .transpose()?
            .ok_or_else(|| ApiError::not_found("Новость не найдена"))?;
        Ok(row)
    });
    match res {
        Ok(item) => Ok(Json(json!({ "item": item })).into_response()),
        Err(e) => Err(e),
    }
}

async fn delete_news(State(state): State<AppState>, headers: axum::http::HeaderMap, Path(news_id): Path<i64>) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    crate::auth::require_admin(&admin)?;
    let changed = state.db.with(|conn| {
        conn.execute("DELETE FROM news WHERE id = ?1", params![news_id]).unwrap_or(0)
    });
    if changed == 0 {
        return Err(ApiError::not_found("Новость не найдена"));
    }
    Ok(Json(json!({ "ok": true })).into_response())
}
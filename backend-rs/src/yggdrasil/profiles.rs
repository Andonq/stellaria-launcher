use axum::extract::{Query, State};
use axum::http::{HeaderMap, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{params_from_iter, Row};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::db::UserRow;
use crate::error::ApiError;
use crate::yggdrasil::{
    build_signed_profile, no_content, resolve_base_url, YggFail, SESSION_TTL_SECONDS,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/yggdrasil/sessionserver/session/minecraft/hasJoined",
            get(ygg_has_joined),
        )
        .route(
            "/api/yggdrasil/sessionserver/session/minecraft/profile/{profile_uuid}",
            get(ygg_profile),
        )
        .route("/api/yggdrasil/api/profiles/minecraft", post(ygg_batch_profiles))
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub struct HasJoinedQuery {
    pub username: String,
    pub serverId: String,
}

#[derive(Deserialize)]
pub struct ProfileQuery {
    #[serde(default = "default_unsigned")]
    pub unsigned: bool,
}

fn default_unsigned() -> bool {
    true
}

async fn ygg_has_joined(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Query(q): Query<HasJoinedQuery>,
) -> Response {
    let entry = {
        let mut sessions = state.sessions.lock();
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
        sessions
            .remove(&q.serverId)
            .filter(|e| now - e.ts <= SESSION_TTL_SECONDS)
    };
    let Some(entry) = entry else {
        return no_content();
    };
    if entry.username.to_lowercase() != q.username.trim().to_lowercase() {
        return no_content();
    }
    let result = state.db.with(|conn| -> Result<Option<UserRow>, YggFail> {
        let user = conn
            .query_row(
                "SELECT * FROM users WHERE uuid = ?1 AND is_banned = 0",
                params_from_iter([entry.uuid.as_str()]),
                UserRow::from_row,
            )
            .ok();
        Ok(user)
    });
    match result {
        Ok(Some(user)) => {
            let base_url = resolve_base_url(&state, &headers, &uri);
            match build_signed_profile(&state, &user, &base_url, true) {
                Ok(v) => Json(v).into_response(),
                Err(e) => e.into_response(),
            }
        }
        Ok(None) => no_content(),
        Err(YggFail::Msg(m)) => crate::yggdrasil::forbidden(m),
        Err(YggFail::Api(e)) => e.into_response(),
    }
}

async fn ygg_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    axum::extract::Path(profile_uuid): axum::extract::Path<String>,
    Query(q): Query<ProfileQuery>,
) -> Response {
    let clean_uuid = profile_uuid.replace('-', "").to_lowercase();
    let result = state.db.with(|conn| -> Result<Option<UserRow>, YggFail> {
        let user = conn
            .query_row(
                "SELECT * FROM users WHERE uuid = ?1",
                params_from_iter([clean_uuid.as_str()]),
                UserRow::from_row,
            )
            .ok();
        Ok(user)
    });
    match result {
        Ok(Some(user)) => {
            let base_url = resolve_base_url(&state, &headers, &uri);
            match build_signed_profile(&state, &user, &base_url, !q.unsigned) {
                Ok(v) => Json(v).into_response(),
                Err(e) => e.into_response(),
            }
        }
        Ok(None) => no_content(),
        Err(YggFail::Msg(m)) => crate::yggdrasil::forbidden(m),
        Err(YggFail::Api(e)) => e.into_response(),
    }
}

async fn ygg_batch_profiles(
    State(state): State<AppState>,
    Json(usernames): Json<Vec<String>>,
) -> Response {
    let clean: Vec<String> = usernames
        .iter()
        .take(10)
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .collect();
    if clean.is_empty() {
        return Json(json!([])).into_response();
    }
    let ph = clean.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let result = state.db.with(|conn| -> Result<Vec<Value>, rusqlite::Error> {
        let sql = format!(
            "SELECT uuid, username FROM users WHERE username IN ({ph}) AND is_banned = 0"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(clean.iter()), |r: &Row| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?.replace('-', "").to_lowercase(),
                    "name": r.get::<_, String>(1)?,
                }))
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    });
    match result {
        Ok(v) => Json(json!(v)).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}
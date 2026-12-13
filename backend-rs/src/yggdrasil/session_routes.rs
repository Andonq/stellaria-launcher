use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use rusqlite::params;
use serde::Deserialize;

use crate::db;
use crate::yggdrasil::auth_routes::{SignoutRequest, TokenPairRequest};
use crate::yggdrasil::{finish, forbidden, no_content, JoinSession, YggFail, SESSION_TTL_SECONDS};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/yggdrasil/authserver/validate", post(ygg_validate))
        .route("/api/yggdrasil/authserver/invalidate", post(ygg_invalidate))
        .route("/api/yggdrasil/authserver/signout", post(ygg_signout))
        .route(
            "/api/yggdrasil/sessionserver/session/minecraft/join",
            post(ygg_join),
        )
}

async fn ygg_validate(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<TokenPairRequest>,
) -> Response {
    let ok = state.db.with(|conn| -> bool {
        let row: Option<(String, bool)> = conn
            .query_row(
                "SELECT t.client_token, u.is_banned FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.access_token = ?1",
                params![body.accessToken],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)),
            )
            .ok();
        match row {
            Some((ct, banned)) => {
                !banned && body.clientToken.as_ref().map(|c| *c == ct).unwrap_or(true)
            }
            None => false,
        }
    });
    if ok {
        no_content()
    } else {
        forbidden("Invalid token.")
    }
}

async fn ygg_invalidate(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<TokenPairRequest>,
) -> Response {
    let result = state.db.with(|conn| -> Result<(), YggFail> {
        conn.execute(
            "DELETE FROM tokens WHERE access_token = ?1",
            params![body.accessToken],
        )?;
        Ok(())
    });
    finish(result, |_| no_content())
}

async fn ygg_signout(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<SignoutRequest>,
) -> Response {
    let username = body.username.trim().to_string();
    let result = state.db.with(|conn| -> Result<(), YggFail> {
        let row: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, password_hash FROM users WHERE username = ?1",
                params![username],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        match row {
            Some((id, hash)) if db::verify_password(&body.password, &hash) => {
                conn.execute("DELETE FROM tokens WHERE user_id = ?1", params![id])?;
                Ok(())
            }
            _ => Err(YggFail::Msg("Invalid credentials.")),
        }
    });
    finish(result, |_| no_content())
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub struct JoinRequest {
    pub accessToken: String,
    pub selectedProfile: String,
    pub serverId: String,
}

async fn ygg_join(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<JoinRequest>,
) -> Response {
    let req_uuid = body.selectedProfile.replace('-', "").to_lowercase();
    let result = state.db.with(|conn| -> Result<(), YggFail> {
        let row: Option<(String, String, bool)> = conn
            .query_row(
                "SELECT u.uuid, u.username, u.is_banned FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.access_token = ?1",
                params![body.accessToken],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? != 0)),
            )
            .ok();
        let Some((uuid, username, is_banned)) = row else {
            return Err(YggFail::Msg("Invalid token or profile."));
        };
        let clean = uuid.replace('-', "").to_lowercase();
        if is_banned || clean != req_uuid {
            return Err(YggFail::Msg("Invalid token or profile."));
        }
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
        let mut sessions = state.sessions.lock();
        sessions.retain(|_, v| now - v.ts <= SESSION_TTL_SECONDS);
        sessions.insert(
            body.serverId.clone(),
            JoinSession {
                uuid: clean,
                username,
                ts: now,
            },
        );
        Ok(())
    });
    finish(result, |_| no_content())
}
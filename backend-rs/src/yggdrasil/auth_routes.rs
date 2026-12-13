use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::db::{self, UserRow};
use crate::yggdrasil::{finish, profile_summary, YggFail};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/yggdrasil/authserver/authenticate", post(ygg_authenticate))
        .route("/api/yggdrasil/authserver/refresh", post(ygg_refresh))
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub struct AuthRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub clientToken: Option<String>,
    #[serde(default)]
    pub requestUser: bool,
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub struct TokenPairRequest {
    pub accessToken: String,
    #[serde(default)]
    pub clientToken: Option<String>,
    #[serde(default)]
    pub requestUser: bool,
}

#[derive(Deserialize)]
pub struct SignoutRequest {
    pub username: String,
    pub password: String,
}

async fn ygg_authenticate(
    State(state): State<AppState>,
    Json(body): Json<AuthRequest>,
) -> Response {
    let username = body.username.trim().to_string();
    let result = state.db.with(|conn| -> Result<_, YggFail> {
        let user = conn
            .query_row(
                "SELECT * FROM users WHERE username = ?1",
                params![username],
                UserRow::from_row,
            )
            .ok();
        let Some(user) = user.filter(|u| db::verify_password(&body.password, &u.password_hash))
        else {
            return Err(YggFail::Msg("Invalid credentials. Invalid username or password."));
        };
        if user.is_banned {
            return Err(YggFail::Msg("User account is banned."));
        }
        let client_token = body
            .clientToken
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        let access_token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        conn.execute(
            "INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
            params![access_token, client_token, user.id, db::utc_now_iso()],
        )?;
        Ok((user, access_token, client_token))
    });
    let request_user = body.requestUser;
    finish(result, move |(user, access_token, client_token)| {
        let prof = profile_summary(&user);
        let mut resp = json!({
            "accessToken": access_token,
            "clientToken": client_token,
            "availableProfiles": [prof],
            "selectedProfile": prof,
        });
        if request_user {
            resp["user"] = json!({ "id": prof["id"], "properties": [] });
        }
        Json(resp).into_response()
    })
}

async fn ygg_refresh(
    State(state): State<AppState>,
    Json(body): Json<TokenPairRequest>,
) -> Response {
    let result = state.db.with(|conn| -> Result<_, YggFail> {
        let row = conn
            .query_row(
                "SELECT t.client_token, u.* FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.access_token = ?1",
                params![body.accessToken],
                |r| Ok((UserRow::from_row(r)?, r.get::<_, String>("client_token")?)),
            )
            .ok();
        let Some((user, stored_ct)) = row else {
            return Err(YggFail::Msg("Invalid token."));
        };
        if let Some(ct) = &body.clientToken {
            if *ct != stored_ct {
                return Err(YggFail::Msg("Invalid token."));
            }
        }
        if user.is_banned {
            return Err(YggFail::Msg("User account is banned."));
        }
        let new_access = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let client_token = body.clientToken.clone().unwrap_or(stored_ct);
        conn.execute(
            "DELETE FROM tokens WHERE access_token = ?1",
            params![body.accessToken],
        )?;
        conn.execute(
            "INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
            params![new_access, client_token, user.id, db::utc_now_iso()],
        )?;
        Ok((profile_summary(&user), new_access, client_token))
    });
    let request_user = body.requestUser;
    finish(result, move |(prof, new_access, client_token)| {
        let mut resp = json!({
            "accessToken": new_access,
            "clientToken": client_token,
            "selectedProfile": prof,
        });
        if request_user {
            resp["user"] = json!({ "id": prof["id"], "properties": [] });
        }
        Json(resp).into_response()
    })
}
//! Интеграция авторизации Ely.by (OAuth 2.0) и загрузки скинов через Skinsystem.
//!
//! - Авторизация: `https://account.ely.by/oauth2/v1` (скоупы `account_info minecraft_server_session`)
//! - Обмен кода на токен: `POST https://account.ely.by/api/oauth2/v1/token`
//! - Информация о профиле: `GET https://account.ely.by/api/account/v1/info`
//! - Текстуры игрока: `GET https://skinsystem.ely.by/textures/<username>`
//! - Проксирование PNG: скачивание на бэкенде и кодирование в `data:image/png;base64,...`
//!   для обхода CORS в Three.js / WebGL (`SkinStage.tsx`).

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::errors::{Error, Result};

const DEFAULT_OAUTH_AUTHORIZE_URL: &str = "https://account.ely.by/oauth2/v1";
const DEFAULT_OAUTH_TOKEN_URL: &str = "https://account.ely.by/api/oauth2/v1/token";
const DEFAULT_ACCOUNT_INFO_URL: &str = "https://account.ely.by/api/account/v1/info";
const DEFAULT_SKINSYSTEM_BASE_URL: &str = "https://skinsystem.ely.by";
const MAX_TEXTURE_BYTES: usize = 4 * 1024 * 1024;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone)]
pub struct ElyEndpoints {
    pub oauth_authorize_url: String,
    pub oauth_token_url: String,
    pub account_info_url: String,
    pub skinsystem_base_url: String,
}

impl Default for ElyEndpoints {
    fn default() -> Self {
        Self {
            oauth_authorize_url: DEFAULT_OAUTH_AUTHORIZE_URL.to_string(),
            oauth_token_url: DEFAULT_OAUTH_TOKEN_URL.to_string(),
            account_info_url: DEFAULT_ACCOUNT_INFO_URL.to_string(),
            skinsystem_base_url: DEFAULT_SKINSYSTEM_BASE_URL.to_string(),
        }
    }
}

impl ElyEndpoints {
    pub fn from_env() -> Self {
        let env_or = |key: &str, def: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| def.to_string())
        };
        Self {
            oauth_authorize_url: env_or("ELY_OAUTH_AUTHORIZE_URL", DEFAULT_OAUTH_AUTHORIZE_URL),
            oauth_token_url: env_or("ELY_OAUTH_TOKEN_URL", DEFAULT_OAUTH_TOKEN_URL),
            account_info_url: env_or("ELY_ACCOUNT_INFO_URL", DEFAULT_ACCOUNT_INFO_URL),
            skinsystem_base_url: env_or("ELY_SKINSYSTEM_BASE_URL", DEFAULT_SKINSYSTEM_BASE_URL),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ElyTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ElyAccountInfo {
    pub id: Value,
    pub uuid: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ElyTexturesPayload {
    #[serde(rename = "skinUrl")]
    pub skin_url: Option<String>,
    #[serde(rename = "capeUrl")]
    pub cape_url: Option<String>,
    pub slim: bool,
}

impl Default for ElyTexturesPayload {
    fn default() -> Self {
        Self {
            skin_url: None,
            cape_url: None,
            slim: false,
        }
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("StellariaLauncher/2.0")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Строит URL OAuth 2.0 авторизации Ely.by со скоупами `account_info minecraft_server_session`.
pub fn build_authorize_url(
    endpoints: &ElyEndpoints,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
) -> Result<String> {
    let mut url = Url::parse(&endpoints.oauth_authorize_url)
        .map_err(|e| Error::msg(format!("Некорректный Ely.by OAuth URL: {e}")))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id.trim())
        .append_pair("redirect_uri", redirect_uri.trim())
        .append_pair("response_type", "code")
        .append_pair("scope", "account_info minecraft_server_session")
        .append_pair("state", state.trim());
    Ok(url.to_string())
}

/// Обменивает `code` авторизации на OAuth `access_token`.
pub async fn exchange_code_for_token(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
) -> Result<ElyTokenResponse> {
    let resp = client
        .post(&endpoints.oauth_token_url)
        .form(&[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("redirect_uri", redirect_uri.trim()),
            ("code", code.trim()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| Error::Api {
            message: format!("Ошибка подключения к Ely.by OAuth: {e}"),
            status_code: 502,
        })?;

    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error_description")
                    .or_else(|| v.get("message"))
                    .or_else(|| v.get("error"))
                    .and_then(|x| x.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| format!("Ely.by OAuth HTTP {}", status.as_u16()));
        return Err(Error::Api {
            message: detail,
            status_code: status.as_u16(),
        });
    }

    resp.json::<ElyTokenResponse>().await.map_err(|e| Error::Api {
        message: format!("Некорректный ответ Ely.by token API: {e}"),
        status_code: 502,
    })
}

/// Запрашивает профиль пользователя (`username`, `uuid`) с `GET /api/account/v1/info`.
pub async fn fetch_account_info(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    access_token: &str,
) -> Result<ElyAccountInfo> {
    let resp = client
        .get(&endpoints.account_info_url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| Error::Api {
            message: format!("Ошибка подключения к Ely.by Account API: {e}"),
            status_code: 502,
        })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Api {
            message: if status == reqwest::StatusCode::UNAUTHORIZED {
                "Сессия Ely.by истекла или отозвана".to_string()
            } else {
                format!("Ely.by Account API вернул HTTP {}", status.as_u16())
            },
            status_code: status.as_u16(),
        });
    }

    let raw: Value = resp.json().await.map_err(|e| Error::Api {
        message: format!("Некорректный ответ Ely.by account info: {e}"),
        status_code: 502,
    })?;

    let username = raw
        .get("username")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Api {
            message: "В ответе Ely.by отсутствует username".to_string(),
            status_code: 502,
        })?
        .to_string();
    let uuid = raw
        .get("uuid")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let id = raw.get("id").cloned().unwrap_or(Value::Null);

    Ok(ElyAccountInfo { id, uuid, username })
}

async fn download_png_data_url(client: &reqwest::Client, raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return None;
    }
    let resp = client.get(parsed).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_TEXTURE_BYTES || !bytes.starts_with(PNG_MAGIC) {
        return None;
    }
    Some(format!("data:image/png;base64,{}", B64.encode(&bytes)))
}

/// Загружает текстуры игрока с `GET /textures/<username>` и проксирует PNG
/// в формате `data:image/png;base64,...` (без CORS-ошибок в Three.js/WebGL).
///
/// При `204 No Content` или любой ошибке возвращает `{ skinUrl: null, capeUrl: null, slim: false }`.
pub async fn fetch_textures_as_data_urls(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    username: &str,
) -> ElyTexturesPayload {
    let clean_name = username.trim();
    if clean_name.is_empty() {
        return ElyTexturesPayload::default();
    }

    let Ok(mut url) = Url::parse(&format!(
        "{}/textures/",
        endpoints.skinsystem_base_url.trim_end_matches('/')
    )) else {
        return ElyTexturesPayload::default();
    };
    if let Ok(mut segs) = url.path_segments_mut() {
        segs.pop_if_empty();
        segs.push(clean_name);
    }

    let Ok(resp) = client.get(url).send().await else {
        return ElyTexturesPayload::default();
    };
    if resp.status() == reqwest::StatusCode::NO_CONTENT || !resp.status().is_success() {
        return ElyTexturesPayload::default();
    }

    let Ok(data) = resp.json::<Value>().await else {
        return ElyTexturesPayload::default();
    };

    let raw_skin_url = data
        .get("SKIN")
        .and_then(|s| s.get("url"))
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let raw_cape_url = data
        .get("CAPE")
        .and_then(|c| c.get("url"))
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let slim = data
        .get("SKIN")
        .and_then(|s| s.get("metadata"))
        .and_then(|m| m.get("model"))
        .and_then(|v| v.as_str())
        == Some("slim");

    let (skin_url, cape_url) = tokio::join!(
        async {
            match raw_skin_url {
                Some(ref u) => download_png_data_url(client, u).await,
                None => None,
            }
        },
        async {
            match raw_cape_url {
                Some(ref u) => download_png_data_url(client, u).await,
                None => None,
            }
        }
    );

    ElyTexturesPayload {
        slim: if skin_url.is_some() { slim } else { false },
        skin_url,
        cape_url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::json;
    use tokio::net::TcpListener;

    fn sample_png() -> Vec<u8> {
        let mut raw = vec![0u8; 64 * 64 * 4];
        for i in (0..raw.len()).step_by(4) {
            raw[i] = 0x3b;
            raw[i + 1] = 0xe2;
            raw[i + 2] = 0xf5;
            raw[i + 3] = 0xff;
        }
        let mut out = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut out);
        image::ImageEncoder::write_image(
            encoder,
            &raw,
            64,
            64,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
        out
    }

    #[test]
    fn authorize_url_contains_required_scopes() {
        let ep = ElyEndpoints::default();
        let u = build_authorize_url(
            &ep,
            "my-cid",
            "http://127.0.0.1:18765/api/auth/ely/callback",
            "st123",
        )
        .unwrap();
        let parsed = Url::parse(&u).unwrap();
        assert_eq!(parsed.origin().ascii_serialization(), "https://account.ely.by");
        let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().collect();
        assert_eq!(pairs.get("client_id").map(|s| s.as_ref()), Some("my-cid"));
        assert_eq!(pairs.get("response_type").map(|s| s.as_ref()), Some("code"));
        assert_eq!(
            pairs.get("scope").map(|s| s.as_ref()),
            Some("account_info minecraft_server_session")
        );
        assert_eq!(pairs.get("state").map(|s| s.as_ref()), Some("st123"));
    }

    #[tokio::test]
    async fn oauth_and_skinsystem_proxy_flow() {
        let skin_png = sample_png();
        let cape_png = sample_png();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let base_cdn = base.clone();
        let skin_clone = skin_png.clone();
        let cape_clone = cape_png.clone();
        let app = Router::new()
            .route(
                "/api/oauth2/v1/token",
                post(|| async {
                    Json(json!({
                        "access_token": "ely_tok_999",
                        "token_type": "Bearer",
                        "expires_in": 86400
                    }))
                }),
            )
            .route(
                "/api/account/v1/info",
                get(|| async {
                    Json(json!({
                        "id": 77,
                        "uuid": "01234567-89ab-cdef-0123-456789abcdef",
                        "username": "ElyPilot"
                    }))
                }),
            )
            .route(
                "/textures/ElyPilot",
                get(move || {
                    let b = base_cdn.clone();
                    async move {
                        Json(json!({
                            "SKIN": {
                                "url": format!("{b}/storage/skin.png"),
                                "metadata": { "model": "slim" }
                            },
                            "CAPE": {
                                "url": format!("{b}/storage/cape.png")
                            }
                        }))
                    }
                }),
            )
            .route("/textures/EmptyUser", get(|| async { StatusCode::NO_CONTENT }))
            .route("/storage/skin.png", get(move || async move { skin_clone }))
            .route("/storage/cape.png", get(move || async move { cape_clone }));

        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let ep = ElyEndpoints {
            oauth_authorize_url: format!("{base}/oauth2/v1"),
            oauth_token_url: format!("{base}/api/oauth2/v1/token"),
            account_info_url: format!("{base}/api/account/v1/info"),
            skinsystem_base_url: base.clone(),
        };
        let client = http_client();

        let tok = exchange_code_for_token(
            &client,
            &ep,
            "cid",
            "csec",
            "http://127.0.0.1:18765/api/auth/ely/callback",
            "code123",
        )
        .await
        .unwrap();
        assert_eq!(tok.access_token, "ely_tok_999");

        let info = fetch_account_info(&client, &ep, &tok.access_token)
            .await
            .unwrap();
        assert_eq!(info.username, "ElyPilot");
        assert_eq!(info.uuid, "01234567-89ab-cdef-0123-456789abcdef");

        let tex = fetch_textures_as_data_urls(&client, &ep, &info.username).await;
        assert!(tex.slim);
        assert_eq!(
            tex.skin_url.as_deref(),
            Some(format!("data:image/png;base64,{}", B64.encode(&skin_png)).as_str())
        );
        assert_eq!(
            tex.cape_url.as_deref(),
            Some(format!("data:image/png;base64,{}", B64.encode(&cape_png)).as_str())
        );

        let empty = fetch_textures_as_data_urls(&client, &ep, "EmptyUser").await;
        assert_eq!(empty, ElyTexturesPayload::default());

        srv.abort();
    }
}

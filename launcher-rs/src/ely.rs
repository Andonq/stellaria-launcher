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
const DEFAULT_AUTHSERVER_BASE_URL: &str = "https://authserver.ely.by";
const MAX_TEXTURE_BYTES: usize = 4 * 1024 * 1024;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone)]
pub struct ElyEndpoints {
    pub oauth_authorize_url: String,
    pub oauth_token_url: String,
    pub account_info_url: String,
    pub skinsystem_base_url: String,
    pub authserver_base_url: String,
}

impl Default for ElyEndpoints {
    fn default() -> Self {
        Self {
            oauth_authorize_url: DEFAULT_OAUTH_AUTHORIZE_URL.to_string(),
            oauth_token_url: DEFAULT_OAUTH_TOKEN_URL.to_string(),
            account_info_url: DEFAULT_ACCOUNT_INFO_URL.to_string(),
            skinsystem_base_url: DEFAULT_SKINSYSTEM_BASE_URL.to_string(),
            authserver_base_url: DEFAULT_AUTHSERVER_BASE_URL.to_string(),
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
            authserver_base_url: env_or("ELY_AUTHSERVER_URL", DEFAULT_AUTHSERVER_BASE_URL),
        }
    }
}

pub fn normalize_uuid(raw: &str) -> String {
    let trimmed = raw.trim();
    let hex: String = trimmed
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElyYggdrasilSession {
    pub access_token: String,
    pub client_token: String,
    pub username: String,
    pub uuid: String,
}

#[derive(Debug)]
pub enum ElyDirectLoginError {
    TotpRequired(String),
    Api(Error),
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

/// Строит URL OAuth 2.0 авторизации Ely.by со скоупами `account_info offline_access minecraft_server_session`.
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
        .append_pair("scope", "account_info offline_access minecraft_server_session")
        .append_pair("prompt", "select_account")
        .append_pair("state", state.trim());
    Ok(url.to_string())
}

/// Обменивает `code` авторизации на OAuth `access_token`.
/// Для Desktop-приложений Ely.by `client_secret` не обязателен.
pub async fn exchange_code_for_token(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
) -> Result<ElyTokenResponse> {
    let cid = client_id.trim();
    let sec = client_secret.trim();
    let redir = redirect_uri.trim();
    let c = code.trim();
    let mut form: Vec<(&str, &str)> = vec![
        ("client_id", cid),
        ("redirect_uri", redir),
        ("code", c),
        ("grant_type", "authorization_code"),
    ];
    if !sec.is_empty() && sec != crate::config::DEFAULT_ELY_CLIENT_SECRET {
        form.push(("client_secret", sec));
    }

    let resp = client
        .post(&endpoints.oauth_token_url)
        .form(&form)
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

/// Обновляет OAuth2 `access_token` через `refresh_token`.
pub async fn refresh_oauth_token(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<ElyTokenResponse> {
    let cid = client_id.trim();
    let sec = client_secret.trim();
    let rt = refresh_token.trim();
    let mut form: Vec<(&str, &str)> = vec![
        ("client_id", cid),
        ("refresh_token", rt),
        ("grant_type", "refresh_token"),
    ];
    if !sec.is_empty() && sec != crate::config::DEFAULT_ELY_CLIENT_SECRET {
        form.push(("client_secret", sec));
    }

    let resp = client
        .post(&endpoints.oauth_token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| Error::Api {
            message: format!("Ошибка обновления токена Ely.by OAuth: {e}"),
            status_code: 502,
        })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Api {
            message: format!("Сессия Ely.by OAuth истекла (HTTP {})", status.as_u16()),
            status_code: status.as_u16(),
        });
    }

    resp.json::<ElyTokenResponse>().await.map_err(|e| Error::Api {
        message: format!("Некорректный ответ Ely.by refresh token API: {e}"),
        status_code: 502,
    })
}

/// Прямая авторизация в лаунчере через Yggdrasil API Ely.by (`POST /auth/authenticate`).
/// Поддерживает 2FA (`password:totp`) согласно https://docs.ely.by/ru/minecraft-auth.html.
pub async fn authenticate_yggdrasil(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    login: &str,
    password: &str,
    totp_code: Option<&str>,
    client_token: &str,
) -> std::result::Result<ElyYggdrasilSession, ElyDirectLoginError> {
    let url = format!(
        "{}/auth/authenticate",
        endpoints.authserver_base_url.trim_end_matches('/')
    );
    let combined_password = match totp_code.map(str::trim).filter(|s| !s.is_empty()) {
        Some(code) => format!("{password}:{code}"),
        None => password.to_string(),
    };
    let payload = serde_json::json!({
        "username": login.trim(),
        "password": combined_password,
        "clientToken": client_token.trim(),
        "requestUser": true,
    });

    let resp = client.post(&url).json(&payload).send().await.map_err(|e| {
        ElyDirectLoginError::Api(Error::Api {
            message: format!("Не удалось подключиться к authserver.ely.by: {e}"),
            status_code: 502,
        })
    })?;

    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let err_msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("errorMessage")
                    .or_else(|| v.get("message"))
                    .or_else(|| v.get("error"))
                    .and_then(|x| x.as_str())
                    .map(String::from)
            })
            .unwrap_or_default();
        let lower = err_msg.to_ascii_lowercase();
        if lower.contains("two factor") {
            return Err(ElyDirectLoginError::TotpRequired(
                "Аккаунт защищён двухфакторной аутентификацией (2FA). Введите 6-значный код."
                    .to_string(),
            ));
        }
        let message = if lower.contains("invalid credentials") {
            "Неверный E-mail/ник, пароль или код 2FA Ely.by".to_string()
        } else if !err_msg.is_empty() {
            err_msg
        } else {
            format!("Ely.by вернул ошибку HTTP {}", status.as_u16())
        };
        return Err(ElyDirectLoginError::Api(Error::Api {
            message,
            status_code: status.as_u16(),
        }));
    }

    let raw: Value = resp.json().await.map_err(|e| {
        ElyDirectLoginError::Api(Error::Api {
            message: format!("Некорректный ответ authserver.ely.by: {e}"),
            status_code: 502,
        })
    })?;

    let access_token = raw
        .get("accessToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ElyDirectLoginError::Api(Error::Api {
                message: "Ely.by не вернул accessToken".to_string(),
                status_code: 502,
            })
        })?
        .to_string();

    let resp_client_token = raw
        .get("clientToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| client_token.trim())
        .to_string();

    let profile = raw
        .get("selectedProfile")
        .or_else(|| raw.get("availableProfiles").and_then(|a| a.get(0)))
        .ok_or_else(|| {
            ElyDirectLoginError::Api(Error::Api {
                message: "Ely.by не вернул игровой профиль (selectedProfile)".to_string(),
                status_code: 502,
            })
        })?;

    let username = profile
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ElyDirectLoginError::Api(Error::Api {
                message: "В профиле Ely.by отсутствует ник игрока".to_string(),
                status_code: 502,
            })
        })?
        .to_string();

    let uuid = profile
        .get("id")
        .and_then(|v| v.as_str())
        .map(normalize_uuid)
        .unwrap_or_default();

    Ok(ElyYggdrasilSession {
        access_token,
        client_token: resp_client_token,
        username,
        uuid,
    })
}

/// Проверяет валидность Yggdrasil `accessToken` (`POST /auth/validate`).
pub async fn validate_yggdrasil(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    access_token: &str,
) -> bool {
    let url = format!(
        "{}/auth/validate",
        endpoints.authserver_base_url.trim_end_matches('/')
    );
    match client
        .post(&url)
        .json(&serde_json::json!({ "accessToken": access_token.trim() }))
        .send()
        .await
    {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// Обновляет Yggdrasil-сессию (`POST /auth/refresh`).
pub async fn refresh_yggdrasil(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    access_token: &str,
    client_token: &str,
) -> Result<ElyYggdrasilSession> {
    let url = format!(
        "{}/auth/refresh",
        endpoints.authserver_base_url.trim_end_matches('/')
    );
    let resp = client
        .post(&url)
        .json(&serde_json::json!({
            "accessToken": access_token.trim(),
            "clientToken": client_token.trim(),
            "requestUser": true,
        }))
        .send()
        .await
        .map_err(|e| Error::Api {
            message: format!("Ошибка подключения к authserver.ely.by: {e}"),
            status_code: 502,
        })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Api {
            message: "Сессия Ely.by истекла, войдите заново".to_string(),
            status_code: if status == reqwest::StatusCode::FORBIDDEN {
                401
            } else {
                status.as_u16()
            },
        });
    }

    let raw: Value = resp.json().await.map_err(|e| Error::Api {
        message: format!("Некорректный ответ authserver.ely.by /auth/refresh: {e}"),
        status_code: 502,
    })?;
    let new_token = raw
        .get("accessToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Api {
            message: "Ely.by /auth/refresh не вернул accessToken".to_string(),
            status_code: 502,
        })?
        .to_string();
    let new_client = raw
        .get("clientToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| client_token.trim())
        .to_string();
    let profile = raw.get("selectedProfile").ok_or_else(|| Error::Api {
        message: "Ely.by /auth/refresh не вернул selectedProfile".to_string(),
        status_code: 502,
    })?;
    let username = profile
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let uuid = profile
        .get("id")
        .and_then(|v| v.as_str())
        .map(normalize_uuid)
        .unwrap_or_default();

    Ok(ElyYggdrasilSession {
        access_token: new_token,
        client_token: new_client,
        username,
        uuid,
    })
}

/// Инвалидирует Yggdrasil-токен при выходе из аккаунта (best-effort).
pub async fn invalidate_yggdrasil(
    client: &reqwest::Client,
    endpoints: &ElyEndpoints,
    access_token: &str,
    client_token: &str,
) {
    let url = format!(
        "{}/auth/invalidate",
        endpoints.authserver_base_url.trim_end_matches('/')
    );
    let _ = client
        .post(&url)
        .json(&serde_json::json!({
            "accessToken": access_token.trim(),
            "clientToken": client_token.trim(),
        }))
        .send()
        .await;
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
            Some("account_info offline_access minecraft_server_session")
        );
        assert_eq!(pairs.get("prompt").map(|s| s.as_ref()), Some("select_account"));
        assert_eq!(pairs.get("state").map(|s| s.as_ref()), Some("st123"));
    }

    #[test]
    fn normalize_uuid_formats_32_hex() {
        assert_eq!(
            normalize_uuid("550E8400e29b41d4a716446655440000"),
            "550e8400-e29b-41d4-a716-446655440000"
        );
        assert_eq!(
            normalize_uuid("550e8400-e29b-41d4-a716-446655440000"),
            "550e8400-e29b-41d4-a716-446655440000"
        );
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
                post(|axum::extract::Form(params): axum::extract::Form<std::collections::HashMap<String, String>>| async move {
                    // Verify optional client_secret works when omitted (Desktop app)
                    if params.get("grant_type").map(String::as_str) == Some("refresh_token") {
                        return (
                            StatusCode::OK,
                            Json(json!({
                                "access_token": "ely_tok_refreshed",
                                "refresh_token": "ely_ref_2",
                                "token_type": "Bearer",
                                "expires_in": 86400
                            })),
                        );
                    }
                    if params.contains_key("client_secret") {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(json!({ "error": "unexpected_secret" })),
                        );
                    }
                    (
                        StatusCode::OK,
                        Json(json!({
                            "access_token": "ely_tok_999",
                            "refresh_token": "ely_ref_1",
                            "token_type": "Bearer",
                            "expires_in": 86400
                        })),
                    )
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
            authserver_base_url: base.clone(),
        };
        let client = http_client();

        // Desktop OAuth without secret succeeds
        let tok = exchange_code_for_token(
            &client,
            &ep,
            "cid",
            "",
            "http://127.0.0.1:18765/api/auth/ely/callback",
            "code123",
        )
        .await
        .unwrap();
        assert_eq!(tok.access_token, "ely_tok_999");

        let refreshed = refresh_oauth_token(&client, &ep, "cid", "", &tok.refresh_token)
            .await
            .unwrap();
        assert_eq!(refreshed.access_token, "ely_tok_refreshed");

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

    #[tokio::test]
    async fn yggdrasil_login_2fa_validate_and_refresh_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let app = Router::new()
            .route(
                "/auth/authenticate",
                post(|Json(body): Json<Value>| async move {
                    let user = body.get("username").and_then(|v| v.as_str()).unwrap_or("");
                    let pass = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
                    if user != "pilot@ely.by" {
                        return (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({
                                "error": "ForbiddenOperationException",
                                "errorMessage": "Invalid credentials. Invalid email or password."
                            })),
                        );
                    }
                    if pass == "secret" {
                        return (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({
                                "error": "ForbiddenOperationException",
                                "errorMessage": "Account protected with two factor auth."
                            })),
                        );
                    }
                    if pass == "secret:123456" {
                        return (
                            StatusCode::OK,
                            Json(json!({
                                "accessToken": "ygg_tok_1",
                                "clientToken": body.get("clientToken").and_then(|v| v.as_str()).unwrap_or("ct"),
                                "selectedProfile": {
                                    "id": "550e8400e29b41d4a716446655440000",
                                    "name": "ElyPilot"
                                }
                            })),
                        );
                    }
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({
                            "error": "ForbiddenOperationException",
                            "errorMessage": "Invalid credentials. Invalid email or password."
                        })),
                    )
                }),
            )
            .route(
                "/auth/validate",
                post(|Json(body): Json<Value>| async move {
                    if body.get("accessToken").and_then(|v| v.as_str()) == Some("ygg_tok_1") {
                        StatusCode::NO_CONTENT
                    } else {
                        StatusCode::FORBIDDEN
                    }
                }),
            )
            .route(
                "/auth/refresh",
                post(|Json(body): Json<Value>| async move {
                    Json(json!({
                        "accessToken": "ygg_tok_2",
                        "clientToken": body.get("clientToken").and_then(|v| v.as_str()).unwrap_or("ct"),
                        "selectedProfile": {
                            "id": "550e8400e29b41d4a716446655440000",
                            "name": "ElyPilot"
                        }
                    }))
                }),
            );

        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let ep = ElyEndpoints {
            authserver_base_url: base,
            ..Default::default()
        };
        let client = http_client();

        // 1. Wrong user -> Api 401
        let bad = authenticate_yggdrasil(&client, &ep, "wrong@ely.by", "secret", None, "ct1").await;
        assert!(matches!(bad, Err(ElyDirectLoginError::Api(_))));

        // 2. Valid user+pass with 2FA -> TotpRequired
        let twofa = authenticate_yggdrasil(&client, &ep, "pilot@ely.by", "secret", None, "ct1").await;
        assert!(matches!(twofa, Err(ElyDirectLoginError::TotpRequired(_))));

        // 3. Valid user+pass+2FA -> Ok with normalized UUID
        let ok = authenticate_yggdrasil(&client, &ep, "pilot@ely.by", "secret", Some("123456"), "ct1")
            .await
            .unwrap();
        assert_eq!(ok.username, "ElyPilot");
        assert_eq!(ok.uuid, "550e8400-e29b-41d4-a716-446655440000");
        assert_eq!(ok.access_token, "ygg_tok_1");

        assert!(validate_yggdrasil(&client, &ep, &ok.access_token).await);
        assert!(!validate_yggdrasil(&client, &ep, "expired").await);

        let ref_sess = refresh_yggdrasil(&client, &ep, "expired", "ct1").await.unwrap();
        assert_eq!(ref_sess.access_token, "ygg_tok_2");
        assert_eq!(ref_sess.username, "ElyPilot");

        srv.abort();
    }
}

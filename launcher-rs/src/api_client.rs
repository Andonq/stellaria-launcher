//! HTTP-клиент к серверу Stellaria (зеркало `launcher/api_client.py`).
//!
//! Тонкая обёртка над [`reqwest::Client`]: все методы возвращают
//! `serde_json::Value`, а сетевые/HTTP-ошибки преобразуются в
//! [`crate::errors::Error::Api`] с тем же сообщением и статус-кодом, что и
//! `ApiError` в Python.

use std::path::Path;
use std::time::Duration;

use reqwest::multipart;

use crate::errors::{Error, Result};

/// Таймаут по умолчанию для обычных запросов (зеркало `timeout=30.0`).
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// HTTP-клиент лаунчера (зеркало `StellariaApiClient`).
pub struct StellariaApiClient {
    base_url: String,
    token: String,
    client: reqwest::Client,
    download_client: reqwest::Client,
}

impl StellariaApiClient {
    /// Создать клиент. `base_url` с хвостовыми `/` нормализуется
    /// (зеркало `rstrip("/")`).
    pub fn new(base_url: &str, token: &str) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(DEFAULT_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let download_client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
            client,
            download_client,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Заголовок `Authorization: Bearer <token>` при непустом токене
    /// (зеркало `_headers`).
    fn apply_auth(&self, mut req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if !self.token.is_empty() {
            req = req.bearer_auth(&self.token);
        }
        req
    }

    /// Сообщение о недоступности сервера (зеркало `RequestError`-ветки).
    fn conn_error(&self) -> Error {
        Error::Api {
            message: format!(
                "Не удалось подключиться к серверу Stellaria ({}). Проверьте, запущен ли сервер.",
                self.base_url
            ),
            status_code: 502,
        }
    }

    /// Разобрать тело ошибки сервера в человекочитаемое сообщение
    /// (зеркало ветки `resp.status_code >= 400` в `_request`).
    async fn error_from(resp: reqwest::Response) -> Error {
        let status = resp.status().as_u16();
        let detail = resp
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|body| {
                body.get("detail")
                    .and_then(|v| v.as_str())
                    .or_else(|| body.get("errorMessage").and_then(|v| v.as_str()))
                    .map(String::from)
            })
            .unwrap_or_else(|| format!("HTTP {status}"));
        Error::Api {
            message: detail,
            status_code: status,
        }
    }

    /// Базовый запрос с приведением ответа к JSON-объекту
    /// (зеркало `_request`). Пустое тело → `{}`.
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let url = format!("{}{}", self.base_url, path);
        let req = self.client.request(method, &url);
        let req = self.apply_auth(req);
        let req = match body {
            Some(json) => req.json(&json),
            None => req,
        };
        let resp = req.send().await.map_err(|_| self.conn_error())?;
        let status = resp.status();
        if status.as_u16() >= 400 {
            return Err(Self::error_from(resp).await);
        }
        let bytes = resp.bytes().await?;
        if bytes.is_empty() {
            return Ok(serde_json::Value::Object(serde_json::Map::new()));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// `GET /api/health` (зеркало `health`).
    pub async fn health(&self) -> Result<serde_json::Value> {
        self.request(reqwest::Method::GET, "/api/health", None).await
    }

    /// `POST /api/auth/login` (зеркало `login`).
    pub async fn login(&self, username: &str, password: &str) -> Result<serde_json::Value> {
        self.request(
            reqwest::Method::POST,
            "/api/auth/login",
            Some(serde_json::json!({ "username": username, "password": password })),
        )
        .await
    }

    /// `POST /api/auth/register` (зеркало `register`).
    pub async fn register(&self, username: &str, password: &str, invite_code: &str) -> Result<serde_json::Value> {
        self.request(
            reqwest::Method::POST,
            "/api/auth/register",
            Some(serde_json::json!({
                "username": username, "password": password, "invite_code": invite_code,
            })),
        )
        .await
    }

    /// `GET /api/auth/me` (зеркало `get_me`).
    pub async fn get_me(&self) -> Result<serde_json::Value> {
        self.request(reqwest::Method::GET, "/api/auth/me", None).await
    }

    /// `POST /api/auth/ely-sync` — зеркалирование Ely-аккаунта в базу Stellaria
    /// (видимость в админ-панели). Ошибка синхронизации не должна ломать вход.
    pub async fn ely_sync(&self, username: &str, uuid: &str) -> Result<serde_json::Value> {
        self.request(
            reqwest::Method::POST,
            "/api/auth/ely-sync",
            Some(serde_json::json!({
                "username": username, "uuid": uuid, "provider": "ely",
            })),
        )
        .await
    }

    /// multipart-загрузка файла скина (зеркало `upload_skin`).
    pub async fn upload_skin(
        &self,
        file_bytes: &[u8],
        filename: &str,
        model: &str,
    ) -> Result<serde_json::Value> {
        let part = multipart::Part::bytes(file_bytes.to_vec())
            .file_name(filename.to_string())
            .mime_str("image/png")?;
        let form = multipart::Form::new()
            .text("model", model.to_string())
            .part("file", part);
        let url = format!("{}/api/skins/upload", self.base_url);
        let req = self.apply_auth(self.client.post(&url)).multipart(form);
        self.send_multipart(req).await
    }

    /// `DELETE /api/skins` (зеркало `delete_skin`).
    pub async fn delete_skin(&self) -> Result<serde_json::Value> {
        self.request(reqwest::Method::DELETE, "/api/skins", None).await
    }

    /// multipart-загрузка плаща (зеркало `upload_cape`).
    pub async fn upload_cape(&self, file_bytes: &[u8], filename: &str) -> Result<serde_json::Value> {
        let part = multipart::Part::bytes(file_bytes.to_vec())
            .file_name(filename.to_string())
            .mime_str("image/png")?;
        let form = multipart::Form::new().part("file", part);
        let url = format!("{}/api/capes/upload", self.base_url);
        let req = self.apply_auth(self.client.post(&url)).multipart(form);
        self.send_multipart(req).await
    }

    /// `DELETE /api/capes` (зеркало `delete_cape`).
    pub async fn delete_cape(&self) -> Result<serde_json::Value> {
        self.request(reqwest::Method::DELETE, "/api/capes", None).await
    }

    /// Отправка multipart-запроса с приведением JSON-ответа
    /// (общая логика `upload_skin`/`upload_cape`).
    async fn send_multipart(&self, req: reqwest::RequestBuilder) -> Result<serde_json::Value> {
        let resp = req.send().await.map_err(|_| self.conn_error())?;
        if resp.status().as_u16() >= 400 {
            return Err(Self::error_from(resp).await);
        }
        Ok(resp.json().await?)
    }

    /// `GET /api/modpacks` → массив сборок (зеркало `list_modpacks`).
    pub async fn list_modpacks(&self) -> Result<Vec<serde_json::Value>> {
        let data = self.request(reqwest::Method::GET, "/api/modpacks", None).await?;
        Ok(data.get("modpacks").and_then(|v| v.as_array()).cloned().unwrap_or_default())
    }

    /// `GET /api/modpacks/{id}/manifest` (зеркало `get_manifest`).
    pub async fn get_manifest(&self, pack_id: &str) -> Result<serde_json::Value> {
        self.request(
            reqwest::Method::GET,
            &format!("/api/modpacks/{}/manifest", pack_id),
            None,
        )
        .await
    }

    /// Потоковое скачивание файла сборки в `dest` через `.part`
    /// (с пулом соединений и 3 попытками при сетевом сбое).
    pub async fn download_modpack_file(
        &self,
        pack_id: &str,
        rel_path: &str,
        dest: &Path,
        mut on_chunk: impl FnMut(usize),
    ) -> Result<()> {
        let url = format!("{}/api/modpacks/{}/files/{}", self.base_url, pack_id, rel_path);
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = part_path(dest);
        let backoffs = [300u64, 800, 1500];
        let mut last_err: Option<Error> = None;

        for (attempt, delay_ms) in std::iter::once(0u64)
            .chain(backoffs.iter().copied())
            .enumerate()
        {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            let req = self.apply_auth(self.download_client.get(&url));
            let mut resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("download_modpack_file {rel_path} attempt {}: {e}", attempt + 1);
                    last_err = Some(self.conn_error());
                    continue;
                }
            };
            let code = resp.status().as_u16();
            if code >= 500 || code == 429 {
                tracing::warn!("download_modpack_file {rel_path} HTTP {code} attempt {}", attempt + 1);
                last_err = Some(Error::Api {
                    message: format!("Ошибка скачивания {rel_path}: HTTP {code}"),
                    status_code: code,
                });
                continue;
            }
            if code >= 400 {
                return Err(Error::Api {
                    message: format!("Ошибка скачивания {rel_path}: HTTP {code}"),
                    status_code: code,
                });
            }

            let mut file = std::fs::File::create(&tmp)?;
            use std::io::Write;
            let mut stream_err: Option<Error> = None;
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        file.write_all(&chunk)?;
                        on_chunk(chunk.len());
                    }
                    Ok(None) => break,
                    Err(e) => {
                        tracing::warn!("download_modpack_file stream {rel_path} attempt {}: {e}", attempt + 1);
                        stream_err = Some(self.conn_error());
                        break;
                    }
                }
            }
            drop(file);
            if let Some(err) = stream_err {
                let _ = std::fs::remove_file(&tmp);
                last_err = Some(err);
                continue;
            }
            std::fs::rename(&tmp, dest)?;
            return Ok(());
        }

        Err(last_err.unwrap_or_else(|| self.conn_error()))
    }

    /// `GET /api/rooms` → массив комнат (зеркало `list_rooms`).
    pub async fn list_rooms(&self) -> Result<Vec<serde_json::Value>> {
        let data = self.request(reqwest::Method::GET, "/api/rooms", None).await?;
        Ok(data.get("rooms").and_then(|v| v.as_array()).cloned().unwrap_or_default())
    }

    /// `POST /api/rooms` — создать LAN-комнату (зеркало `create_room`).
    pub async fn create_room(
        &self,
        name: &str,
        modpack_id: &str,
        modpack_name: &str,
        mc_version: &str,
        max_players: i64,
    ) -> Result<serde_json::Value> {
        self.request(
            reqwest::Method::POST,
            "/api/rooms",
            Some(serde_json::json!({
                "name": name,
                "modpack_id": modpack_id,
                "modpack_name": modpack_name,
                "mc_version": mc_version,
                "max_players": max_players,
            })),
        )
        .await
    }

    /// `DELETE /api/rooms/{id}` (зеркало `close_room`).
    pub async fn close_room(&self, room_id: &str) -> Result<serde_json::Value> {
        self.request(reqwest::Method::DELETE, &format!("/api/rooms/{}", room_id), None).await
    }

    /// `GET /api/news` → массив новостей (зеркало `list_news`).
    pub async fn list_news(&self) -> Result<Vec<serde_json::Value>> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let url = format!("{}/api/news", self.base_url);
        let req = self.apply_auth(client.get(&url));
        let resp = req.send().await?;
        if resp.status().as_u16() >= 400 {
            return Err(Self::error_from(resp).await);
        }
        let data: serde_json::Value = resp.json().await?;
        Ok(data.get("news").and_then(|v| v.as_array()).cloned().unwrap_or_default())
    }
}

/// Путь временного файла загрузки (`dest` + `.part`).
fn part_path(dest: &Path) -> std::path::PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    std::path::PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_trimmed() {
        let c = StellariaApiClient::new("http://localhost:8765/", "");
        assert_eq!(c.base_url, "http://localhost:8765");
    }

    #[test]
    fn new_with_base_and_token_sets_fields() {
        let c = StellariaApiClient::new("http://127.0.0.1:8765", "tok123");
        assert_eq!(c.base_url, "http://127.0.0.1:8765");
        assert_eq!(c.token, "tok123");
    }

    #[test]
    fn part_path_appends_suffix() {
        assert_eq!(
            part_path(Path::new("mods/a.jar")),
            std::path::PathBuf::from("mods/a.jar.part")
        );
    }

    #[tokio::test]
    async fn connection_error_maps_to_502() {
        let c = StellariaApiClient::new("http://127.0.0.1:1", "");
        let err = c.health().await.unwrap_err();
        match err {
            Error::Api { status_code, .. } => assert_eq!(status_code, 502),
            other => panic!("expected Api error, got {other:?}"),
        }
    }
}
use axum::extract::{Multipart, State};
use axum::response::IntoResponse;
use axum::routing::{delete, post};
use axum::{Json, Router};
use rusqlite::params;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::auth::{current_user, user_public, ApiResult};
use crate::db::UserRow;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/skins/upload", post(upload_skin))
        .route("/api/skins", delete(delete_skin))
        .route("/api/capes/upload", post(upload_cape))
        .route("/api/capes", delete(delete_cape))
}

/// Аналог _validate_and_save_texture: проверяет PNG, размеры, приводит к RGBA и кладёт по sha256.
fn validate_and_save_texture(state: &AppState, raw: &[u8], kind: &str) -> Result<String, ApiError> {
    if raw.len() > 4 * 1024 * 1024 {
        return Err(ApiError::bad_request("Файл слишком большой (максимум 4 МБ)"));
    }
    let img = image::load_from_memory(raw)
        .map_err(|_| ApiError::bad_request("Некорректный PNG-файл"))?;
    let (w, h) = (img.width(), img.height());
    let ok_w = [64u32, 128, 256, 512, 1024].contains(&w);
    let valid = if kind == "skin" {
        ok_w && (h == w || h * 2 == w)
    } else {
        ok_w && h * 2 == w
    };
    if !valid {
        let expect = if kind == "skin" {
            format!("Неверный размер скина ({w}x{h}). Ожидается 64x64, 64x32 или HD 1:1 / 2:1")
        } else {
            format!("Неверный размер плаща ({w}x{h}). Ожидается 64x32 или пропорциональный HD")
        };
        return Err(ApiError::bad_request(expect));
    }

    let rgba = img.to_rgba8();
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    image::ImageEncoder::write_image(encoder, rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .map_err(|_| ApiError::bad_request("Некорректный PNG-файл"))?;

    let tex_hash = hex::encode(Sha256::digest(&png_bytes));
    let tex_path = state.textures_dir.join(format!("{tex_hash}.png"));
    std::fs::create_dir_all(state.textures_dir.clone())?;
    if !tex_path.exists() {
        std::fs::write(&tex_path, &png_bytes)?;
    }
    Ok(tex_hash)
}

async fn read_single_file(mut multipart: Multipart, field_name: &str) -> Result<Vec<u8>, ApiError> {
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
    {
        if field.name() == Some(field_name) {
            let bytes = field
                .bytes()
                .await
                .map_err(|_| ApiError::bad_request("Не удалось прочитать файл"))?;
            return Ok(bytes.to_vec());
        }
    }
    Err(ApiError::bad_request("Файл не передан"))
}

async fn upload_skin(State(state): State<AppState>, headers: axum::http::HeaderMap, multipart: Multipart) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    let mut mp = multipart;
    // model comes as a form field alongside the file
    let mut raw: Vec<u8> = Vec::new();
    let mut model = String::from("classic");
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
    {
        match field.name() {
            Some("file") => raw = field.bytes().await.map_err(|_| ApiError::bad_request("Не удалось прочитать файл"))?.to_vec(),
            Some("model") => model = field.text().await.unwrap_or_default(),
            _ => {}
        }
    }
    if raw.is_empty() {
        return Err(ApiError::bad_request("Файл не передан"));
    }
    let skin_model = if model.trim().eq_ignore_ascii_case("slim") { "slim" } else { "classic" };
    let tex_hash = validate_and_save_texture(&state, &raw, "skin")?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute(
            "UPDATE users SET skin_hash = ?1, skin_model = ?2 WHERE id = ?3",
            params![tex_hash, skin_model, user.id],
        )?;
        Ok(())
    })?;
    let updated = fetch_user(&state, user.id)?;
    Ok(Json(json!({ "user": user_public(&updated) })).into_response())
}

async fn delete_skin(State(state): State<AppState>, headers: axum::http::HeaderMap) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute(
            "UPDATE users SET skin_hash = NULL, skin_model = 'classic' WHERE id = ?1",
            params![user.id],
        )?;
        Ok(())
    })?;
    let updated = fetch_user(&state, user.id)?;
    Ok(Json(json!({ "user": user_public(&updated) })).into_response())
}

async fn upload_cape(State(state): State<AppState>, headers: axum::http::HeaderMap, multipart: Multipart) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    let raw = read_single_file(multipart, "file").await?;
    let tex_hash = validate_and_save_texture(&state, &raw, "cape")?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute("UPDATE users SET cape_hash = ?1 WHERE id = ?2", params![tex_hash, user.id])?;
        Ok(())
    })?;
    let updated = fetch_user(&state, user.id)?;
    Ok(Json(json!({ "user": user_public(&updated) })).into_response())
}

async fn delete_cape(State(state): State<AppState>, headers: axum::http::HeaderMap) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute("UPDATE users SET cape_hash = NULL WHERE id = ?1", params![user.id])?;
        Ok(())
    })?;
    let updated = fetch_user(&state, user.id)?;
    Ok(Json(json!({ "user": user_public(&updated) })).into_response())
}

fn fetch_user(state: &AppState, id: i64) -> Result<UserRow, ApiError> {
    state.db.with(|conn| {
        conn.query_row(
            "SELECT * FROM users WHERE id = ?1",
            params![id],
            UserRow::from_row,
        )
        .map_err(|_| ApiError::internal("Ошибка чтения пользователя"))
    })
}
use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use regex::Regex;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::auth::{current_user, require_admin, ApiResult};
use crate::db::{self, ModpackRow};
use crate::error::ApiError;
use crate::external_packs::{
    download_bytes, lookup_curseforge_pack, lookup_modrinth_pack, make_slug,
    parse_curseforge_zip_bytes, parse_mrpack_bytes, sanitize_pack_rel_path,
    ALLOWED_ROOT_PREFIXES, ExternalFileEntry,
};
use crate::AppState;

const ALLOWED_LOADERS: &[&str] = &["vanilla", "fabric", "forge", "neoforge"];
const ALLOWED_LAN_MODS: &[&str] = &["none", "e4mc", "world-host"];

#[derive(Clone, Debug, serde::Serialize)]
pub struct LocalFileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

fn pack_root(state: &AppState, pack_id: &str) -> PathBuf {
    state.modpacks_dir.join(pack_id)
}

fn pack_files_dir(state: &AppState, pack_id: &str) -> PathBuf {
    pack_root(state, pack_id).join("files")
}

fn external_manifest_path(state: &AppState, pack_id: &str) -> PathBuf {
    pack_root(state, pack_id).join("external_files.json")
}

fn read_external_files(state: &AppState, pack_id: &str) -> Vec<ExternalFileEntry> {
    let path = external_manifest_path(state, pack_id);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn write_external_files(
    state: &AppState,
    pack_id: &str,
    entries: &[ExternalFileEntry],
) -> Result<(), ApiError> {
    let dir = pack_root(state, pack_id);
    std::fs::create_dir_all(&dir)?;
    let path = external_manifest_path(state, pack_id);
    if entries.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|_| ApiError::internal("Ошибка записи external_files.json"))?;
    std::fs::write(&path, json)?;
    Ok(())
}

pub fn compute_manifest(
    state: &AppState,
    pack_id: &str,
) -> (Vec<LocalFileEntry>, Vec<ExternalFileEntry>, u64) {
    let files_dir = pack_files_dir(state, pack_id);
    let mut local_files = Vec::new();
    let mut total_size = 0u64;
    let mut local_paths = HashSet::new();

    if files_dir.is_dir() {
        let mut collected: Vec<(String, PathBuf)> = WalkDir::new(&files_dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| {
                let rel = e
                    .path()
                    .strip_prefix(&files_dir)
                    .ok()?
                    .to_string_lossy()
                    .replace('\\', "/");
                Some((rel, e.path().to_path_buf()))
            })
            .collect();
        collected.sort_by(|a, b| a.0.cmp(&b.0));

        for (rel, full_path) in collected {
            let Ok(data) = std::fs::read(&full_path) else {
                continue;
            };
            let size = data.len() as u64;
            let sha = hex::encode(Sha256::digest(&data));
            local_paths.insert(rel.clone());
            local_files.push(LocalFileEntry {
                path: rel,
                size,
                sha256: sha,
            });
            total_size += size;
        }
    }

    let mut ext_files = Vec::new();
    for item in read_external_files(state, pack_id) {
        if local_paths.contains(&item.path) {
            continue;
        }
        total_size += item.size;
        ext_files.push(item);
    }
    (local_files, ext_files, total_size)
}

fn pack_to_json(state: &AppState, row: &ModpackRow) -> Value {
    let (local_files, ext_files, total_size) = compute_manifest(state, &row.id);
    let icon_url = row
        .icon_filename
        .as_ref()
        .map(|_| format!("/api/modpacks/{}/icon", row.id));
    json!({
        "id": row.id,
        "slug": row.slug,
        "name": row.name,
        "description": row.description,
        "mc_version": row.mc_version,
        "loader": row.loader,
        "loader_version": row.loader_version,
        "lan_mod": row.lan_mod,
        "recommended_ram_mb": row.recommended_ram_mb,
        "revision": row.revision,
        "is_published": row.is_published,
        "icon_url": icon_url,
        "source_type": if row.source_type.is_empty() { "custom" } else { row.source_type.as_str() },
        "source_id": row.source_id,
        "source_version_id": row.source_version_id,
        "source_url": row.source_url,
        "file_count": local_files.len() + ext_files.len(),
        "local_file_count": local_files.len(),
        "external_file_count": ext_files.len(),
        "total_size": total_size,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

fn get_pack_or_404(state: &AppState, pack_id: &str) -> Result<ModpackRow, ApiError> {
    state.db.with(|conn| {
        conn.query_row(
            "SELECT * FROM modpacks WHERE id = ?1 OR slug = ?1",
            params![pack_id],
            ModpackRow::from_row,
        )
        .map_err(|_| ApiError::not_found("Сборка не найдена"))
    })
}

fn save_pack_icon_bytes(state: &AppState, pack: &ModpackRow, raw: &[u8]) -> Result<ModpackRow, ApiError> {
    if raw.len() > 8 * 1024 * 1024 {
        return Err(ApiError::bad_request("Изображение слишком большое (максимум 8 МБ)"));
    }
    let img = image::load_from_memory(raw)
        .map_err(|_| ApiError::bad_request("Некорректный файл изображения"))?;
    let rgba = img.to_rgba8();
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    image::ImageEncoder::write_image(
        encoder,
        rgba.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|_| ApiError::bad_request("Ошибка сохранения PNG"))?;

    let p_dir = pack_root(state, &pack.id);
    std::fs::create_dir_all(&p_dir)?;
    if let Some(old) = &pack.icon_filename {
        let old_p = p_dir.join(old);
        if old_p.exists() {
            let _ = std::fs::remove_file(&old_p);
        }
    }
    let fname = "icon.png";
    std::fs::write(p_dir.join(fname), &png_bytes)?;
    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute(
            "UPDATE modpacks SET icon_filename = ?1, updated_at = ?2 WHERE id = ?3",
            params![fname, db::utc_now_iso(), pack.id],
        )?;
        Ok(())
    })?;
    get_pack_or_404(state, &pack.id)
}

fn bump_revision(state: &AppState, pack_id: &str) -> Result<(), ApiError> {
    state.db.with(|conn| {
        conn.execute(
            "UPDATE modpacks SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
            params![db::utc_now_iso(), pack_id],
        )?;
        Ok(())
    })
}

fn should_strip_root_prefix(names: &[String]) -> Option<String> {
    let mut tops: HashSet<&str> = HashSet::new();
    let mut has_root_file = false;
    for name in names {
        let parts: Vec<&str> = name.split('/').filter(|x| !x.is_empty()).collect();
        if parts.len() <= 1 {
            has_root_file = true;
            break;
        }
        tops.insert(parts[0]);
    }
    if !has_root_file && tops.len() == 1 {
        let only = *tops.iter().next()?;
        if !ALLOWED_ROOT_PREFIXES.contains(&only) {
            return Some(format!("{only}/"));
        }
    }
    None
}

fn apply_archive_bytes(
    state: &AppState,
    pack_id: &str,
    raw: &[u8],
    replace: bool,
) -> Result<(usize, usize), ApiError> {
    let files_dir = pack_files_dir(state, pack_id);
    if replace && files_dir.exists() {
        let _ = std::fs::remove_dir_all(&files_dir);
    }
    std::fs::create_dir_all(&files_dir)?;

    let (is_mrpack, is_curseforge, names) = {
        let cursor = Cursor::new(raw);
        let mut zf = ZipArchive::new(cursor)
            .map_err(|_| ApiError::bad_request("Повреждённый ZIP-архив"))?;
        let mut names = Vec::with_capacity(zf.len());
        let mut mr = false;
        let mut cf = false;
        for i in 0..zf.len() {
            if let Ok(entry) = zf.by_index(i) {
                if !entry.is_dir() {
                    let n = entry.name().replace('\\', "/");
                    if n == "modrinth.index.json" {
                        mr = true;
                    } else if n == "manifest.json" {
                        cf = true;
                    }
                    names.push(n);
                }
            }
        }
        (mr, cf, names)
    };

    if is_mrpack {
        let parsed = parse_mrpack_bytes(raw)?;
        for (rel, data) in &parsed.overrides {
            let target = files_dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, data)?;
        }
        write_external_files(state, pack_id, &parsed.external_files)?;
        return Ok((parsed.overrides.len(), parsed.external_files.len()));
    }

    if is_curseforge {
        let cf_key = db::get_curseforge_api_key(&state.db);
        // Run async future on tokio via helper caller? Actually `apply_archive_bytes` will be called from async fn!
        // Handled in async caller below.
        let _ = cf_key;
        unreachable!("CurseForge handled by async branch");
    }

    let strip_prefix = should_strip_root_prefix(&names);
    let cursor = Cursor::new(raw);
    let mut zf = ZipArchive::new(cursor)
        .map_err(|_| ApiError::bad_request("Повреждённый ZIP-архив"))?;

    let mut extracted = 0usize;
    for i in 0..zf.len() {
        let mut entry = match zf.by_index(i) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if entry.is_dir() {
            continue;
        }
        let mut norm = entry.name().replace('\\', "/");
        if let Some(ref pfx) = strip_prefix {
            if let Some(stripped) = norm.strip_prefix(pfx) {
                norm = stripped.to_string();
            }
        }
        let Ok(rel) = sanitize_pack_rel_path(&norm) else {
            continue;
        };
        let target = files_dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        std::fs::write(target, data)?;
        extracted += 1;
    }

    if extracted == 0 {
        return Err(ApiError::bad_request(
            "В ZIP-архиве не найдено допустимых папок Minecraft (mods/, config/, resourcepacks/, shaderpacks/, options.txt и т.д.).",
        ));
    }
    if replace {
        write_external_files(state, pack_id, &[])?;
    }
    Ok((extracted, 0))
}

async fn apply_archive_async(
    state: &AppState,
    pack_id: &str,
    raw: &[u8],
    replace: bool,
) -> Result<(usize, usize), ApiError> {
    let is_cf = {
        let cursor = Cursor::new(raw);
        let mut zf = ZipArchive::new(cursor)
            .map_err(|_| ApiError::bad_request("Повреждённый ZIP-архив"))?;
        let has_mr = zf.by_name("modrinth.index.json").is_ok();
        let has_cf = zf.by_name("manifest.json").is_ok();
        !has_mr && has_cf
    };
    if is_cf {
        let files_dir = pack_files_dir(state, pack_id);
        if replace && files_dir.exists() {
            let _ = std::fs::remove_dir_all(&files_dir);
        }
        std::fs::create_dir_all(&files_dir)?;
        let cf_key = db::get_curseforge_api_key(&state.db);
        let parsed = parse_curseforge_zip_bytes(&state.http, raw, &cf_key).await?;
        for (rel, data) in &parsed.overrides {
            let target = files_dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, data)?;
        }
        write_external_files(state, pack_id, &parsed.external_files)?;
        return Ok((parsed.overrides.len(), parsed.external_files.len()));
    }
    apply_archive_bytes(state, pack_id, raw, replace)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/modpacks", get(list_public_modpacks))
        .route("/api/modpacks/{pack_id}/manifest", get(get_manifest_public))
        .route("/api/modpacks/{pack_id}/files/{*file_path}", get(download_pack_file))
        .route("/api/modpacks/{pack_id}/icon", get(get_pack_icon))
        .route("/api/admin/modpacks", get(list_admin_modpacks).post(create_modpack))
        .route(
            "/api/admin/modpacks/{pack_id}",
            put(update_modpack).delete(delete_modpack),
        )
        .route("/api/admin/modpacks/{pack_id}/manifest", get(get_manifest_admin))
        .route("/api/admin/modpacks/{pack_id}/icon", post(upload_pack_icon).delete(delete_pack_icon))
        .route("/api/admin/modpacks/{pack_id}/icon-url", post(upload_pack_icon_url))
        .route("/api/admin/modpacks/{pack_id}/upload-zip", post(upload_pack_zip))
        .route(
            "/api/admin/modpacks/{pack_id}/files",
            post(upload_pack_files).delete(delete_pack_file),
        )
        .route("/api/admin/modpacks/external/lookup", post(external_lookup))
        .route("/api/admin/modpacks/external/import", post(external_import))
}

async fn list_public_modpacks(State(state): State<AppState>, headers: HeaderMap) -> ApiResult {
    let _user = current_user(&state, &headers, None)?;
    let rows = state.db.with(|conn| -> Result<Vec<ModpackRow>, ApiError> {
        let mut stmt = conn
            .prepare("SELECT * FROM modpacks WHERE is_published = 1 ORDER BY updated_at DESC")?;
        let out = stmt
            .query_map([], ModpackRow::from_row)?
            .filter_map(Result::ok)
            .collect();
        Ok(out)
    })?;
    let packs: Vec<Value> = rows.iter().map(|r| pack_to_json(&state, r)).collect();
    Ok(Json(json!({ "modpacks": packs })).into_response())
}

async fn get_manifest_public(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    if !row.is_published && !user.is_admin {
        return Err(ApiError::not_found("Сборка не найдена"));
    }
    let (files, external_files, _) = compute_manifest(&state, &row.id);
    Ok(Json(json!({
        "modpack": pack_to_json(&state, &row),
        "files": files,
        "external_files": external_files,
    }))
    .into_response())
}

async fn download_pack_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((pack_id, file_path)): AxumPath<(String, String)>,
) -> Response {
    let user = match current_user(&state, &headers, None) {
        Ok(u) => u,
        Err(e) => return e.into_response(),
    };
    let row = match get_pack_or_404(&state, &pack_id) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    if !row.is_published && !user.is_admin {
        return ApiError::not_found("Сборка не найдена").into_response();
    }
    let rel = match sanitize_pack_rel_path(&file_path) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    let base_dir = pack_files_dir(&state, &row.id);
    let target = base_dir.join(&rel);
    let Ok(base_canon) = std::fs::canonicalize(&base_dir) else {
        return ApiError::not_found("Файл не найден в сборке").into_response();
    };
    let Ok(target_canon) = std::fs::canonicalize(&target) else {
        return ApiError::not_found("Файл не найден в сборке").into_response();
    };
    if !target_canon.starts_with(&base_canon) || !target_canon.is_file() {
        return ApiError::not_found("Файл не найден в сборке").into_response();
    }
    match std::fs::read(&target_canon) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            axum::body::Body::from(bytes),
        )
            .into_response(),
        Err(_) => ApiError::not_found("Файл не найден в сборке").into_response(),
    }
}

async fn get_pack_icon(
    State(state): State<AppState>,
    AxumPath(pack_id): AxumPath<String>,
) -> Response {
    let Ok(row) = get_pack_or_404(&state, &pack_id) else {
        return ApiError::not_found("Icon not found").into_response();
    };
    let Some(fname) = row.icon_filename else {
        return ApiError::not_found("Icon not found").into_response();
    };
    let icon_path = pack_root(&state, &row.id).join(&fname);
    if !icon_path.is_file() {
        return ApiError::not_found("Icon not found").into_response();
    }
    let mime = match Path::new(&fname)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    match std::fs::read(&icon_path) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, mime)],
            axum::body::Body::from(bytes),
        )
            .into_response(),
        Err(_) => ApiError::not_found("Icon not found").into_response(),
    }
}

async fn list_admin_modpacks(State(state): State<AppState>, headers: HeaderMap) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let rows = state.db.with(|conn| -> Result<Vec<ModpackRow>, ApiError> {
        let mut stmt = conn.prepare("SELECT * FROM modpacks ORDER BY updated_at DESC")?;
        let out = stmt
            .query_map([], ModpackRow::from_row)?
            .filter_map(Result::ok)
            .collect();
        Ok(out)
    })?;
    let packs: Vec<Value> = rows.iter().map(|r| pack_to_json(&state, r)).collect();
    Ok(Json(json!({ "modpacks": packs })).into_response())
}

#[derive(Deserialize)]
struct CreateModpackBody {
    slug: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_mc_ver")]
    mc_version: String,
    #[serde(default = "default_loader")]
    loader: String,
    #[serde(default)]
    loader_version: String,
    #[serde(default = "default_lan_mod")]
    lan_mod: String,
    #[serde(default = "default_ram")]
    recommended_ram_mb: i64,
    #[serde(default = "default_true")]
    is_published: bool,
}

fn default_mc_ver() -> String {
    "1.20.1".to_string()
}
fn default_loader() -> String {
    "vanilla".to_string()
}
fn default_lan_mod() -> String {
    "e4mc".to_string()
}
fn default_ram() -> i64 {
    4096
}
fn default_true() -> bool {
    true
}

async fn create_modpack(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateModpackBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;

    let slug = body.slug.trim().to_lowercase();
    let slug_re = Regex::new(r"^[a-z0-9][a-z0-9_-]{1,48}$").expect("regex");
    if !slug_re.is_match(&slug) {
        return Err(ApiError::bad_request(
            "Slug: 2–49 символов латиницы, цифр, '-' или '_'",
        ));
    }
    let loader = body.loader.to_lowercase();
    if !ALLOWED_LOADERS.contains(&loader.as_str()) {
        return Err(ApiError::bad_request("Недопустимый загрузчик"));
    }
    let lan_mod = body.lan_mod.to_lowercase();
    if !ALLOWED_LAN_MODS.contains(&lan_mod.as_str()) {
        return Err(ApiError::bad_request("Недопустимый LAN-мод"));
    }
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::bad_request("Укажите название сборки"));
    }

    let pack_id = Uuid::new_v4().simple().to_string()[..12].to_string();
    let now = db::utc_now_iso();
    let ram = body.recommended_ram_mb.clamp(1024, 32768);
    let pub_i = if body.is_published { 1i64 } else { 0 };

    state.db.with(|conn| -> Result<(), ApiError> {
        let taken: bool = conn
            .query_row("SELECT 1 FROM modpacks WHERE slug = ?1", params![slug], |_| Ok(()))
            .is_ok();
        if taken {
            return Err(ApiError::conflict("Сборка с таким slug уже существует"));
        }
        conn.execute(
            "INSERT INTO modpacks (id, slug, name, description, mc_version, loader, loader_version, lan_mod, recommended_ram_mb, revision, is_published, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?12)",
            params![
                pack_id,
                slug,
                name,
                body.description.trim(),
                body.mc_version.trim(),
                loader,
                body.loader_version.trim(),
                lan_mod,
                ram,
                pub_i,
                now,
                now,
            ],
        )?;
        Ok(())
    })?;
    std::fs::create_dir_all(pack_files_dir(&state, &pack_id))?;
    let row = get_pack_or_404(&state, &pack_id)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &row) })).into_response())
}

#[derive(Deserialize)]
struct UpdateModpackBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    mc_version: Option<String>,
    #[serde(default)]
    loader: Option<String>,
    #[serde(default)]
    loader_version: Option<String>,
    #[serde(default)]
    lan_mod: Option<String>,
    #[serde(default)]
    recommended_ram_mb: Option<i64>,
    #[serde(default)]
    is_published: Option<bool>,
}

async fn update_modpack(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Json(body): Json<UpdateModpackBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let cur = get_pack_or_404(&state, &pack_id)?;

    let name = body
        .name
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(cur.name);
    let description = body
        .description
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or(cur.description);
    let mc_version = body
        .mc_version
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(cur.mc_version);
    let loader = match body.loader {
        Some(l) => {
            let lo = l.to_lowercase();
            if !ALLOWED_LOADERS.contains(&lo.as_str()) {
                return Err(ApiError::bad_request("Недопустимый загрузчик"));
            }
            lo
        }
        None => cur.loader,
    };
    let loader_version = body
        .loader_version
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or(cur.loader_version);
    let lan_mod = match body.lan_mod {
        Some(m) => {
            let mo = m.to_lowercase();
            if !ALLOWED_LAN_MODS.contains(&mo.as_str()) {
                return Err(ApiError::bad_request("Недопустимый LAN-мод"));
            }
            mo
        }
        None => cur.lan_mod,
    };
    let ram = body
        .recommended_ram_mb
        .map(|r| r.clamp(1024, 32768))
        .unwrap_or(cur.recommended_ram_mb);
    let pub_i = if body.is_published.unwrap_or(cur.is_published) {
        1i64
    } else {
        0
    };

    state.db.with(|conn| -> Result<(), ApiError> {
        conn.execute(
            "UPDATE modpacks SET name = ?1, description = ?2, mc_version = ?3, loader = ?4, loader_version = ?5, lan_mod = ?6, recommended_ram_mb = ?7, is_published = ?8, updated_at = ?9 WHERE id = ?10",
            params![name, description, mc_version, loader, loader_version, lan_mod, ram, pub_i, db::utc_now_iso(), cur.id],
        )?;
        Ok(())
    })?;
    let updated = get_pack_or_404(&state, &cur.id)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &updated) })).into_response())
}

async fn delete_modpack(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    state.db.with(|conn| {
        conn.execute("DELETE FROM modpacks WHERE id = ?1", params![row.id])
    })?;
    let p_dir = pack_root(&state, &row.id);
    if p_dir.exists() {
        let _ = std::fs::remove_dir_all(&p_dir);
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn get_manifest_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    let (files, external_files, _) = compute_manifest(&state, &row.id);
    Ok(Json(json!({
        "modpack": pack_to_json(&state, &row),
        "files": files,
        "external_files": external_files,
    }))
    .into_response())
}

async fn upload_pack_icon(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    mut multipart: Multipart,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let mut raw = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
    {
        if field.name() == Some("file") {
            raw = field
                .bytes()
                .await
                .map_err(|_| ApiError::bad_request("Не удалось прочитать файл"))?
                .to_vec();
            break;
        }
    }
    if raw.is_empty() {
        return Err(ApiError::bad_request("Файл не передан"));
    }
    let updated = save_pack_icon_bytes(&state, &row, &raw)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &updated) })).into_response())
}

#[derive(Deserialize)]
struct IconUrlBody {
    url: String,
}

async fn upload_pack_icon_url(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Json(body): Json<IconUrlBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    let url = body.url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(ApiError::bad_request(
            "Укажите корректную http:// или https:// ссылку на картинку",
        ));
    }
    let raw = download_bytes(&state.http, url, None).await?;
    let updated = save_pack_icon_bytes(&state, &row, &raw)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &updated) })).into_response())
}

async fn delete_pack_icon(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    if let Some(fname) = &row.icon_filename {
        let p = pack_root(&state, &row.id).join(fname);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
    state.db.with(|conn| {
        conn.execute(
            "UPDATE modpacks SET icon_filename = NULL, updated_at = ?1 WHERE id = ?2",
            params![db::utc_now_iso(), row.id],
        )
    })?;
    let updated = get_pack_or_404(&state, &row.id)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &updated) })).into_response())
}

async fn upload_pack_zip(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    mut multipart: Multipart,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let mut raw = Vec::new();
    let mut replace = false;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
    {
        match field.name() {
            Some("file") => {
                raw = field
                    .bytes()
                    .await
                    .map_err(|_| ApiError::bad_request("Ошибка чтения архива"))?
                    .to_vec();
            }
            Some("replace") => {
                let text = field.text().await.unwrap_or_default();
                replace = text.trim().eq_ignore_ascii_case("true") || text.trim() == "1";
            }
            _ => {}
        }
    }
    if raw.is_empty() {
        return Err(ApiError::bad_request("ZIP-файл не передан"));
    }

    let (extracted, ext_count) = apply_archive_async(&state, &row.id, &raw, replace).await?;
    bump_revision(&state, &row.id)?;
    let updated = get_pack_or_404(&state, &row.id)?;
    Ok(Json(json!({
        "extracted_count": extracted,
        "external_count": ext_count,
        "modpack": pack_to_json(&state, &updated),
    }))
    .into_response())
}

async fn upload_pack_files(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    mut multipart: Multipart,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let mut subdir = String::from("mods");
    let mut uploaded: Vec<(String, Vec<u8>)> = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
    {
        match field.name() {
            Some("subdir") => {
                let s = field.text().await.unwrap_or_default();
                let clean = s.trim().trim_matches('/');
                if !clean.is_empty() {
                    subdir = clean.to_string();
                } else {
                    subdir.clear();
                }
            }
            Some("files") | Some("file") => {
                let fname = field
                    .file_name()
                    .map(String::from)
                    .unwrap_or_else(|| "file.bin".to_string());
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| ApiError::bad_request("Ошибка чтения файла"))?
                    .to_vec();
                if !bytes.is_empty() {
                    uploaded.push((fname, bytes));
                }
            }
            _ => {}
        }
    }
    if uploaded.is_empty() {
        return Err(ApiError::bad_request("Файлы не переданы"));
    }

    let files_dir = pack_files_dir(&state, &row.id);
    std::fs::create_dir_all(&files_dir)?;
    let mut saved = 0usize;
    for (fname, data) in uploaded {
        let base_name = Path::new(&fname)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&fname);
        let rel_raw = if subdir.is_empty() {
            base_name.to_string()
        } else {
            format!("{subdir}/{base_name}")
        };
        let rel = sanitize_pack_rel_path(&rel_raw)?;
        let target = files_dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, data)?;
        saved += 1;
    }

    bump_revision(&state, &row.id)?;
    let updated = get_pack_or_404(&state, &row.id)?;
    Ok(Json(json!({
        "uploaded_count": saved,
        "modpack": pack_to_json(&state, &updated),
    }))
    .into_response())
}

#[derive(Deserialize)]
struct DeleteFileQuery {
    path: String,
}

async fn delete_pack_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Query(q): Query<DeleteFileQuery>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    let rel = sanitize_pack_rel_path(&q.path)?;
    let files_dir = pack_files_dir(&state, &row.id);
    let target = files_dir.join(&rel);
    if !target.is_file() {
        return Err(ApiError::not_found("Файл не найден"));
    }
    std::fs::remove_file(&target)?;

    // Prune empty intermediate folders up to files/
    let mut parent = target.parent();
    while let Some(dir) = parent {
        if dir == files_dir {
            break;
        }
        if std::fs::read_dir(dir).map(|mut it| it.next().is_none()).unwrap_or(false) {
            let _ = std::fs::remove_dir(dir);
            parent = dir.parent();
        } else {
            break;
        }
    }

    bump_revision(&state, &row.id)?;
    let updated = get_pack_or_404(&state, &row.id)?;
    Ok(Json(json!({ "modpack": pack_to_json(&state, &updated) })).into_response())
}

#[derive(Deserialize)]
struct ExternalLookupBody {
    provider: String,
    query: String,
}

async fn external_lookup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ExternalLookupBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let provider = body.provider.trim().to_lowercase();
    let res = match provider.as_str() {
        "modrinth" => lookup_modrinth_pack(&state.http, &body.query).await?,
        "curseforge" => {
            let key = db::get_curseforge_api_key(&state.db);
            lookup_curseforge_pack(&state.http, &body.query, &key).await?
        }
        _ => return Err(ApiError::bad_request("Поддерживаются modrinth или curseforge")),
    };
    Ok(Json(res).into_response())
}

#[derive(Deserialize)]
struct ExternalImportBody {
    provider: String,
    project_id: Value,
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    pack_id: Option<String>,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default = "default_lan_mod")]
    lan_mod: String,
    #[serde(default = "default_ram")]
    recommended_ram_mb: i64,
    #[serde(default = "default_true")]
    is_published: bool,
}

async fn external_import(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ExternalImportBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;

    let provider = body.provider.trim().to_lowercase();
    if provider != "modrinth" && provider != "curseforge" {
        return Err(ApiError::bad_request("Неверный провайдер"));
    }
    let lan_mod = body.lan_mod.to_lowercase();
    if !ALLOWED_LAN_MODS.contains(&lan_mod.as_str()) {
        return Err(ApiError::bad_request("Недопустимый LAN-мод"));
    }

    let project_id_str = match &body.project_id {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    if project_id_str.is_empty() {
        return Err(ApiError::bad_request("Не указан project_id"));
    }

    let cf_key = db::get_curseforge_api_key(&state.db);
    let info = if provider == "modrinth" {
        lookup_modrinth_pack(&state.http, &project_id_str).await?
    } else {
        lookup_curseforge_pack(&state.http, &project_id_str, &cf_key).await?
    };

    let versions = info
        .get("versions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let target_ver_id = body
        .version_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| info.get("preferred_version_id").and_then(|v| v.as_str()))
        .unwrap_or("");
    let chosen_ver = versions
        .iter()
        .find(|v| v.get("id").and_then(|x| x.as_str()) == Some(target_ver_id))
        .or_else(|| versions.first())
        .ok_or_else(|| ApiError::bad_request("Не удалось найти файл выбранной версии"))?;

    let dl_url = chosen_ver
        .get("download_url")
        .and_then(|u| u.as_str())
        .ok_or_else(|| ApiError::bad_request("Отсутствует ссылка на скачивание архива"))?;

    let archive_bytes = download_bytes(
        &state.http,
        dl_url,
        if provider == "curseforge" {
            Some(cf_key.as_str())
        } else {
            None
        },
    )
    .await?;

    let parsed = if provider == "modrinth" {
        parse_mrpack_bytes(&archive_bytes)?
    } else {
        parse_curseforge_zip_bytes(&state.http, &archive_bytes, &cf_key).await?
    };

    let now = db::utc_now_iso();
    let chosen_vid = chosen_ver
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let info_pid = info
        .get("project_id")
        .and_then(|v| v.as_str())
        .unwrap_or(&project_id_str);
    let info_src_url = info.get("source_url").and_then(|v| v.as_str()).unwrap_or("");
    let final_name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| info.get("name").and_then(|v| v.as_str()))
        .unwrap_or(&parsed.name)
        .to_string();
    let final_desc = body
        .description
        .as_deref()
        .map(str::trim)
        .or_else(|| info.get("description").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let ram = body.recommended_ram_mb.clamp(1024, 32768);
    let pub_i = if body.is_published { 1i64 } else { 0 };

    let target_id = if let Some(pid) = body.pack_id.as_deref().filter(|s| !s.is_empty()) {
        let cur = get_pack_or_404(&state, pid)?;
        let tid = cur.id.clone();
        state.db.with(|conn| -> Result<(), ApiError> {
            conn.execute(
                "UPDATE modpacks SET name = ?1, description = ?2, mc_version = ?3, loader = ?4, loader_version = ?5, lan_mod = ?6, recommended_ram_mb = ?7, is_published = ?8, source_type = ?9, source_id = ?10, source_version_id = ?11, source_url = ?12, revision = revision + 1, updated_at = ?13 WHERE id = ?14",
                params![
                    final_name,
                    final_desc,
                    parsed.mc_version,
                    parsed.loader,
                    parsed.loader_version,
                    lan_mod,
                    ram,
                    pub_i,
                    provider,
                    info_pid,
                    chosen_vid,
                    info_src_url,
                    now,
                    tid,
                ],
            )?;
            Ok(())
        })?;
        tid
    } else {
        let tid = Uuid::new_v4().simple().to_string()[..12].to_string();
        let slug_base = body
            .slug
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| info.get("slug").and_then(|v| v.as_str()))
            .unwrap_or(&final_name);
        let mut slug = make_slug(slug_base);
        state.db.with(|conn| -> Result<(), ApiError> {
            let taken: bool = conn
                .query_row("SELECT 1 FROM modpacks WHERE slug = ?1", params![slug], |_| Ok(()))
                .is_ok();
            if taken {
                slug = format!(
                    "{}-{}",
                    &slug[..slug.len().min(38)],
                    &tid[..4]
                );
            }
            conn.execute(
                "INSERT INTO modpacks (id, slug, name, description, mc_version, loader, loader_version, lan_mod, recommended_ram_mb, revision, is_published, source_type, source_id, source_version_id, source_url, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    tid,
                    slug,
                    final_name,
                    final_desc,
                    parsed.mc_version,
                    parsed.loader,
                    parsed.loader_version,
                    lan_mod,
                    ram,
                    pub_i,
                    provider,
                    info_pid,
                    chosen_vid,
                    info_src_url,
                    now,
                    now,
                ],
            )?;
            Ok(())
        })?;
        tid
    };

    let files_dir = pack_files_dir(&state, &target_id);
    if files_dir.exists() {
        let _ = std::fs::remove_dir_all(&files_dir);
    }
    std::fs::create_dir_all(&files_dir)?;
    for (rel, data) in &parsed.overrides {
        let target = files_dir.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, data)?;
    }
    write_external_files(&state, &target_id, &parsed.external_files)?;

    // Fetch icon from Modrinth/CurseForge if pack doesn't already have one
    let cur = get_pack_or_404(&state, &target_id)?;
    if cur.icon_filename.is_none() {
        if let Some(icon_url) = info.get("icon_url").and_then(|v| v.as_str()) {
            if let Ok(icon_raw) = download_bytes(&state.http, icon_url, None).await {
                let _ = save_pack_icon_bytes(&state, &cur, &icon_raw);
            }
        }
    }

    let final_row = get_pack_or_404(&state, &target_id)?;
    let (_, ext_files, _) = compute_manifest(&state, &target_id);
    Ok(Json(json!({
        "modpack": pack_to_json(&state, &final_row),
        "external_files": ext_files,
        "overrides_count": parsed.overrides.len(),
    }))
    .into_response())
}

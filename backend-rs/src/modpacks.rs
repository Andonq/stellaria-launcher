use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::auth::{current_user, require_admin, ApiResult};
use crate::db::{self, ModpackRow};
use crate::error::ApiError;
use crate::external_packs::{
    download_bytes, extract_curseforge_overrides_file_to_dir, extract_mrpack_file_to_dir,
    lookup_curseforge_pack, lookup_modrinth_pack, make_slug, parse_curseforge_zip_bytes,
    parse_mrpack_bytes, read_curseforge_manifest_from_file, resolve_curseforge_manifest,
    sanitize_pack_rel_path, ALLOWED_ROOT_FILES, ALLOWED_ROOT_PREFIXES, ExternalFileEntry,
};
use crate::AppState;

const CHUNK_SIZE_BYTES: u64 = 8 * 1024 * 1024;
const UPLOAD_TTL: Duration = Duration::from_secs(2 * 3600);

#[derive(Clone, Debug)]
pub struct UploadSession {
    pub pack_id: String,
    pub filename: String,
    pub total_size: u64,
    pub received_bytes: u64,
    pub replace: bool,
    pub temp_path: PathBuf,
    pub updated_at: Instant,
}

#[derive(Clone, Debug, Serialize)]
pub struct UploadJobStatus {
    pub pack_id: String,
    pub status: String,
    pub stage: String,
    pub extracted_count: usize,
    pub external_count: usize,
    pub detail: Option<String>,
    pub modpack: Option<Value>,
    #[serde(skip)]
    pub updated_at: Instant,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedLocalFile {
    path: String,
    size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    sha256: String,
}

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

fn local_manifest_cache_path(state: &AppState, pack_id: &str) -> PathBuf {
    pack_root(state, pack_id).join("local_manifest_cache.json")
}

fn uploads_tmp_dir(state: &AppState) -> PathBuf {
    state.modpacks_dir.join(".uploads")
}

fn file_mtime_parts(meta: &std::fs::Metadata) -> (i64, u32) {
    match meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()) {
        Some(d) => (d.as_secs() as i64, d.subsec_nanos()),
        None => (0, 0),
    }
}

fn sha256_file_streaming(path: &Path) -> std::io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

pub fn compute_manifest(
    state: &AppState,
    pack_id: &str,
) -> (Vec<LocalFileEntry>, Vec<ExternalFileEntry>, u64) {
    let files_dir = pack_files_dir(state, pack_id);
    let cache_path = local_manifest_cache_path(state, pack_id);
    let cached_vec: Vec<CachedLocalFile> = std::fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let cache_map: HashMap<String, CachedLocalFile> = cached_vec
        .into_iter()
        .map(|c| (c.path.clone(), c))
        .collect();

    let mut local_files = Vec::new();
    let mut new_cache = Vec::new();
    let mut total_size = 0u64;
    let mut local_paths = HashSet::new();
    let mut dirty = false;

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
            let Ok(meta) = std::fs::metadata(&full_path) else {
                continue;
            };
            let size = meta.len();
            let (mtime_secs, mtime_nanos) = file_mtime_parts(&meta);
            let sha = if let Some(c) = cache_map.get(&rel) {
                if c.size == size
                    && c.mtime_secs == mtime_secs
                    && c.mtime_nanos == mtime_nanos
                    && mtime_secs > 0
                {
                    c.sha256.clone()
                } else {
                    let Ok((_, digest)) = sha256_file_streaming(&full_path) else {
                        continue;
                    };
                    dirty = true;
                    digest
                }
            } else {
                let Ok((_, digest)) = sha256_file_streaming(&full_path) else {
                    continue;
                };
                dirty = true;
                digest
            };

            local_paths.insert(rel.clone());
            local_files.push(LocalFileEntry {
                path: rel.clone(),
                size,
                sha256: sha.clone(),
            });
            new_cache.push(CachedLocalFile {
                path: rel,
                size,
                mtime_secs,
                mtime_nanos,
                sha256: sha,
            });
            total_size += size;
        }
    }

    if dirty || new_cache.len() != cache_map.len() {
        if new_cache.is_empty() {
            if cache_path.exists() {
                let _ = std::fs::remove_file(&cache_path);
            }
        } else if let Ok(json) = serde_json::to_string(&new_cache) {
            let _ = std::fs::create_dir_all(pack_root(state, pack_id));
            let _ = std::fs::write(&cache_path, json);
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

fn normalize_zip_entry_name(raw: &str) -> String {
    let mut s = raw.replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    s.trim_start_matches('/').to_string()
}

fn is_os_junk_entry(norm: &str) -> bool {
    if norm.is_empty() || norm == "__MACOSX" || norm.starts_with("__MACOSX/") {
        return true;
    }
    let fname = norm.rsplit('/').next().unwrap_or(norm);
    matches!(fname, ".DS_Store" | "Thumbs.db" | "desktop.ini") || fname.starts_with("._")
}

/// Ищет префикс обёртки (0..=4 вложенных каталогов, напр. `LOTA/.minecraft/`),
/// дающий наибольшее число валидных Minecraft-файлов (`mods/`, `config/`, `options.txt` и т.п.).
fn detect_best_strip_prefix(entries: &[(usize, String, String)]) -> Option<String> {
    let mut candidates: HashSet<String> = HashSet::new();
    candidates.insert(String::new());

    for (_, _, norm) in entries {
        let segs: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
        for (idx, seg) in segs.iter().enumerate().take(5) {
            let is_root_prefix = ALLOWED_ROOT_PREFIXES.contains(seg) && idx + 1 < segs.len();
            let is_root_file = idx + 1 == segs.len() && ALLOWED_ROOT_FILES.contains(seg);
            if is_root_prefix || is_root_file {
                if idx == 0 {
                    candidates.insert(String::new());
                } else {
                    candidates.insert(format!("{}/", segs[..idx].join("/")));
                }
            }
        }
    }

    let mut best: Option<(usize, usize, String)> = None;
    for prefix in candidates {
        let mut count = 0usize;
        for (_, _, norm) in entries {
            let stripped = if prefix.is_empty() {
                norm.as_str()
            } else if let Some(rest) = norm.strip_prefix(&prefix) {
                rest
            } else {
                continue;
            };
            if sanitize_pack_rel_path(stripped).is_ok() {
                count += 1;
            }
        }
        if count == 0 {
            continue;
        }
        let depth = prefix.matches('/').count();
        let replace_best = match &best {
            None => true,
            Some((best_count, best_depth, best_pfx)) => {
                count > *best_count
                    || (count == *best_count && depth < *best_depth)
                    || (count == *best_count && depth == *best_depth && prefix < *best_pfx)
            }
        };
        if replace_best {
            best = Some((count, depth, prefix));
        }
    }
    best.map(|(_, _, pfx)| pfx)
}

fn build_standard_extract_plan(entries: &[(usize, String, String)]) -> Vec<(usize, String)> {
    if let Some(prefix) = detect_best_strip_prefix(entries) {
        let mut plan = Vec::new();
        for (idx, _, norm) in entries {
            let stripped = if prefix.is_empty() {
                norm.as_str()
            } else if let Some(rest) = norm.strip_prefix(&prefix) {
                rest
            } else {
                continue;
            };
            if let Ok(rel) = sanitize_pack_rel_path(stripped) {
                plan.push((*idx, rel));
            }
        }
        if !plan.is_empty() {
            return plan;
        }
    }

    // Фоллбэк для архивов «просто папка с .jar модами» (LOTA/*.jar или *.jar в корне),
    // если внутри нет серверных/лаунчерных каталогов `libraries/` или `versions/`.
    let has_runtime_dirs = entries.iter().any(|(_, _, norm)| {
        norm.split('/')
            .any(|seg| seg.eq_ignore_ascii_case("libraries") || seg.eq_ignore_ascii_case("versions"))
    });
    if has_runtime_dirs {
        return Vec::new();
    }

    let jar_entries: Vec<(usize, &str)> = entries
        .iter()
        .filter_map(|(idx, _, norm)| {
            if norm.to_ascii_lowercase().ends_with(".jar") {
                Some((*idx, norm.as_str()))
            } else {
                None
            }
        })
        .collect();
    if jar_entries.is_empty() {
        return Vec::new();
    }

    let root_jars: Vec<(usize, &str)> = jar_entries
        .iter()
        .filter(|(_, norm)| !norm.contains('/'))
        .copied()
        .collect();
    if !root_jars.is_empty() {
        return root_jars
            .into_iter()
            .filter_map(|(idx, norm)| {
                sanitize_pack_rel_path(&format!("mods/{norm}"))
                    .ok()
                    .map(|rel| (idx, rel))
            })
            .collect();
    }

    let mut wrapper_dirs: HashSet<&str> = HashSet::new();
    let mut all_depth1 = true;
    for (_, norm) in &jar_entries {
        let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() != 2 {
            all_depth1 = false;
            break;
        }
        wrapper_dirs.insert(parts[0]);
    }
    if all_depth1 && wrapper_dirs.len() == 1 {
        return jar_entries
            .into_iter()
            .filter_map(|(idx, norm)| {
                let fname = norm.rsplit('/').next().unwrap_or(norm);
                sanitize_pack_rel_path(&format!("mods/{fname}"))
                    .ok()
                    .map(|rel| (idx, rel))
            })
            .collect();
    }

    Vec::new()
}

enum DetectedArchiveKind {
    Mrpack {
        index_raw_name: String,
        wrapper_prefix: String,
    },
    CurseForge {
        manifest: Value,
        wrapper_prefix: String,
    },
    Standard {
        plan: Vec<(usize, String)>,
    },
}

fn inspect_archive_file(archive_path: &Path) -> Result<DetectedArchiveKind, ApiError> {
    let file = File::open(archive_path)?;
    let mut zf = ZipArchive::new(BufReader::with_capacity(65536, file))
        .map_err(|_| ApiError::bad_request("Повреждённый ZIP-архив"))?;

    let mut entries: Vec<(usize, String, String)> = Vec::with_capacity(zf.len());
    for i in 0..zf.len() {
        if let Ok(entry) = zf.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let raw = entry.name().to_string();
            let norm = normalize_zip_entry_name(&raw);
            if !is_os_junk_entry(&norm) {
                entries.push((i, raw, norm));
            }
        }
    }

    if let Some((_, raw_idx, norm_idx)) = entries
        .iter()
        .find(|(_, _, n)| n == "modrinth.index.json")
        .or_else(|| {
            entries
                .iter()
                .find(|(_, _, n)| n.matches('/').count() == 1 && n.ends_with("/modrinth.index.json"))
        })
    {
        let wrapper_prefix = norm_idx[..norm_idx.len() - "modrinth.index.json".len()].to_string();
        return Ok(DetectedArchiveKind::Mrpack {
            index_raw_name: raw_idx.clone(),
            wrapper_prefix,
        });
    }

    if let Some((_, raw_cf, norm_cf)) = entries
        .iter()
        .find(|(_, _, n)| n == "manifest.json")
        .or_else(|| {
            entries
                .iter()
                .find(|(_, _, n)| n.matches('/').count() == 1 && n.ends_with("/manifest.json"))
        })
    {
        drop(zf);
        if let Ok(manifest) = read_curseforge_manifest_from_file(archive_path, raw_cf) {
            if manifest.get("minecraft").is_some() {
                let wrapper_prefix = norm_cf[..norm_cf.len() - "manifest.json".len()].to_string();
                return Ok(DetectedArchiveKind::CurseForge {
                    manifest,
                    wrapper_prefix,
                });
            }
        }
    }

    let plan = build_standard_extract_plan(&entries);
    if plan.is_empty() {
        return Err(ApiError::bad_request(
            "В ZIP-архиве не найдено допустимых папок Minecraft (mods/, config/, resourcepacks/, shaderpacks/, options.txt и т.д.).",
        ));
    }
    Ok(DetectedArchiveKind::Standard { plan })
}

async fn apply_archive_file_async<F>(
    state: &AppState,
    pack_id: &str,
    archive_path: &Path,
    replace: bool,
    on_progress: F,
) -> Result<(usize, usize), ApiError>
where
    F: Fn(String) + Send + Sync + 'static,
{
    let on_progress = std::sync::Arc::new(on_progress);
    on_progress("Анализ структуры архива...".to_string());

    let archive_buf = archive_path.to_path_buf();
    let detected = tokio::task::spawn_blocking(move || inspect_archive_file(&archive_buf))
        .await
        .map_err(|e| ApiError::internal(format!("Ошибка анализа архива: {e}")))??;

    let files_dir = pack_files_dir(state, pack_id);
    let cache_path = local_manifest_cache_path(state, pack_id);

    let (extracted, ext_count) = match detected {
        DetectedArchiveKind::Mrpack {
            index_raw_name,
            wrapper_prefix,
        } => {
            on_progress("Распаковка .mrpack архива...".to_string());
            let state_c = state.clone();
            let pack_id_s = pack_id.to_string();
            let archive_buf = archive_path.to_path_buf();
            tokio::task::spawn_blocking(move || -> Result<(usize, usize), ApiError> {
                let (ext_cnt, ext_files) = extract_mrpack_file_to_dir(
                    &archive_buf,
                    &index_raw_name,
                    &wrapper_prefix,
                    &files_dir,
                    replace,
                )?;
                if replace && cache_path.exists() {
                    let _ = std::fs::remove_file(&cache_path);
                }
                write_external_files(&state_c, &pack_id_s, &ext_files)?;
                Ok((ext_cnt, ext_files.len()))
            })
            .await
            .map_err(|e| ApiError::internal(format!("Ошибка распаковки .mrpack: {e}")))??
        }
        DetectedArchiveKind::CurseForge {
            manifest,
            wrapper_prefix,
        } => {
            on_progress("Получение списка модов CurseForge...".to_string());
            let cf_key = db::get_curseforge_api_key(&state.db);
            let ext_files = resolve_curseforge_manifest(&state.http, &manifest, &cf_key).await?;

            on_progress("Распаковка overrides CurseForge...".to_string());
            let state_c = state.clone();
            let pack_id_s = pack_id.to_string();
            let archive_buf = archive_path.to_path_buf();
            tokio::task::spawn_blocking(move || -> Result<(usize, usize), ApiError> {
                let ext_cnt = extract_curseforge_overrides_file_to_dir(
                    &archive_buf,
                    &wrapper_prefix,
                    &manifest,
                    &files_dir,
                    replace,
                )?;
                if replace && cache_path.exists() {
                    let _ = std::fs::remove_file(&cache_path);
                }
                write_external_files(&state_c, &pack_id_s, &ext_files)?;
                Ok((ext_cnt, ext_files.len()))
            })
            .await
            .map_err(|e| ApiError::internal(format!("Ошибка распаковки CurseForge: {e}")))??
        }
        DetectedArchiveKind::Standard { plan } => {
            let total = plan.len();
            on_progress(format!("Распаковка архива: 0 / {total} файлов..."));
            let state_c = state.clone();
            let pack_id_s = pack_id.to_string();
            let archive_buf = archive_path.to_path_buf();
            let prog_cb = on_progress.clone();
            tokio::task::spawn_blocking(move || -> Result<(usize, usize), ApiError> {
                if replace {
                    if files_dir.exists() {
                        let _ = std::fs::remove_dir_all(&files_dir);
                    }
                    if cache_path.exists() {
                        let _ = std::fs::remove_file(&cache_path);
                    }
                    write_external_files(&state_c, &pack_id_s, &[])?;
                }
                std::fs::create_dir_all(&files_dir)?;

                let file = File::open(&archive_buf)?;
                let mut zf = ZipArchive::new(BufReader::with_capacity(65536, file))
                    .map_err(|_| ApiError::bad_request("Повреждённый ZIP-архив"))?;

                let mut done = 0usize;
                for (idx, rel) in plan {
                    let mut entry = zf
                        .by_index(idx)
                        .map_err(|_| ApiError::bad_request("Ошибка чтения записи ZIP"))?;
                    let target = files_dir.join(&rel);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let out_file = File::create(&target)?;
                    let mut writer = BufWriter::with_capacity(65536, out_file);
                    std::io::copy(&mut entry, &mut writer)?;
                    done += 1;
                    if done % 15 == 0 || done == total {
                        prog_cb(format!("Распаковка архива: {done} / {total} файлов..."));
                    }
                }
                Ok((done, 0))
            })
            .await
            .map_err(|e| ApiError::internal(format!("Ошибка распаковки ZIP: {e}")))??
        }
    };

    on_progress("Индексация файлов сборки...".to_string());
    let state_idx = state.clone();
    let pack_id_idx = pack_id.to_string();
    tokio::task::spawn_blocking(move || {
        let _ = compute_manifest(&state_idx, &pack_id_idx);
    })
    .await
    .map_err(|e| ApiError::internal(format!("Ошибка индексации файлов: {e}")))?;

    Ok((extracted, ext_count))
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
            "/api/admin/modpacks/{pack_id}/upload-zip/init",
            post(upload_pack_zip_init),
        )
        .route(
            "/api/admin/modpacks/{pack_id}/upload-zip/{upload_id}/chunk",
            put(upload_pack_zip_chunk),
        )
        .route(
            "/api/admin/modpacks/{pack_id}/upload-zip/{upload_id}/complete",
            post(upload_pack_zip_complete),
        )
        .route(
            "/api/admin/modpacks/{pack_id}/upload-zip/{upload_id}",
            delete(upload_pack_zip_abort),
        )
        .route(
            "/api/admin/modpacks/{pack_id}/upload-zip/jobs/{job_id}",
            get(upload_pack_zip_job_status),
        )
        .route(
            "/api/admin/modpacks/{pack_id}/files",
            post(upload_pack_files).delete(delete_pack_file),
        )
        .route("/api/admin/modpacks/external/lookup", post(external_lookup))
        .route("/api/admin/modpacks/external/import", post(external_import))
}

async fn list_public_modpacks(State(state): State<AppState>) -> ApiResult {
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
    let row = get_pack_or_404(&state, &pack_id)?;
    if !row.is_published {
        let user = current_user(&state, &headers, None)?;
        if !user.is_admin {
            return Err(ApiError::not_found("Сборка не найдена"));
        }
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
    let row = match get_pack_or_404(&state, &pack_id) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    if !row.is_published {
        let user = match current_user(&state, &headers, None) {
            Ok(u) => u,
            Err(e) => return e.into_response(),
        };
        if !user.is_admin {
            return ApiError::not_found("Сборка не найдена").into_response();
        }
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
    match tokio::fs::File::open(&target_canon).await {
        Ok(file) => {
            let len = file.metadata().await.map(|m| m.len()).ok();
            let stream = futures_util::stream::unfold(Some(file), |opt_file| async move {
                let mut f = opt_file?;
                let mut buf = vec![0u8; 65536];
                match f.read(&mut buf).await {
                    Ok(0) => None,
                    Ok(n) => {
                        buf.truncate(n);
                        Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), Some(f)))
                    }
                    Err(e) => Some((Err(e), None)),
                }
            });
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/octet-stream");
            if let Some(l) = len {
                builder = builder.header(header::CONTENT_LENGTH, l.to_string());
            }
            builder
                .body(axum::body::Body::from_stream(stream))
                .unwrap_or_else(|_| ApiError::internal("Ошибка чтения файла").into_response())
        }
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

fn cleanup_stale_uploads(state: &AppState) {
    let now = Instant::now();
    let mut active_paths: HashSet<PathBuf> = HashSet::new();
    {
        let mut sessions = state.upload_sessions.lock();
        sessions.retain(|_, s| {
            if now.duration_since(s.updated_at) > UPLOAD_TTL {
                let _ = std::fs::remove_file(&s.temp_path);
                false
            } else {
                active_paths.insert(s.temp_path.clone());
                true
            }
        });
    }
    {
        let mut jobs = state.upload_jobs.lock();
        jobs.retain(|_, j| j.status == "running" || now.duration_since(j.updated_at) <= UPLOAD_TTL);
    }
    let dir = uploads_tmp_dir(state);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if active_paths.contains(&path) {
                continue;
            }
            let is_stale = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|mt| mt.elapsed().ok())
                .map(|age| age > UPLOAD_TTL)
                .unwrap_or(false);
            if is_stale {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[derive(Deserialize)]
struct UploadZipInitBody {
    filename: String,
    total_size: u64,
    #[serde(default)]
    replace: bool,
}

async fn upload_pack_zip_init(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Json(body): Json<UploadZipInitBody>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;
    if body.total_size == 0 {
        return Err(ApiError::bad_request("Архив пустой"));
    }

    cleanup_stale_uploads(&state);
    let tmp_dir = uploads_tmp_dir(&state);
    std::fs::create_dir_all(&tmp_dir)?;

    let upload_id = Uuid::new_v4().simple().to_string();
    let temp_path = tmp_dir.join(format!("{upload_id}.zip.part"));
    File::create(&temp_path)?;

    state.upload_sessions.lock().insert(
        upload_id.clone(),
        UploadSession {
            pack_id: row.id,
            filename: body.filename,
            total_size: body.total_size,
            received_bytes: 0,
            replace: body.replace,
            temp_path,
            updated_at: Instant::now(),
        },
    );

    Ok(Json(json!({
        "upload_id": upload_id,
        "chunk_size": CHUNK_SIZE_BYTES,
    }))
    .into_response())
}

#[derive(Deserialize)]
struct UploadChunkQuery {
    offset: u64,
}

async fn upload_pack_zip_chunk(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((pack_id, upload_id)): AxumPath<(String, String)>,
    Query(q): Query<UploadChunkQuery>,
    body: Bytes,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let temp_path = {
        let sessions = state.upload_sessions.lock();
        let session = sessions
            .get(&upload_id)
            .filter(|s| s.pack_id == row.id)
            .ok_or_else(|| ApiError::not_found("Сессия загрузки не найдена или истекла"))?;
        if q.offset > session.received_bytes {
            return Err(ApiError::bad_request("Некорректное смещение чанка"));
        }
        let end = q
            .offset
            .checked_add(body.len() as u64)
            .ok_or_else(|| ApiError::bad_request("Переполнение размера чанка"))?;
        if end > session.total_size {
            return Err(ApiError::bad_request("Превышен заявленный размер архива"));
        }
        session.temp_path.clone()
    };

    let chunk_len = body.len() as u64;
    let offset = q.offset;
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).open(&temp_path)?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(&body)?;
        f.flush()?;
        Ok(())
    })
    .await
    .map_err(|e| ApiError::internal(format!("Ошибка записи чанка: {e}")))?
    .map_err(ApiError::from)?;

    let received_bytes = {
        let mut sessions = state.upload_sessions.lock();
        let session = sessions
            .get_mut(&upload_id)
            .filter(|s| s.pack_id == row.id)
            .ok_or_else(|| ApiError::not_found("Сессия загрузки не найдена или истекла"))?;
        session.received_bytes = session.received_bytes.max(offset + chunk_len);
        session.updated_at = Instant::now();
        session.received_bytes
    };

    Ok(Json(json!({ "received_bytes": received_bytes })).into_response())
}

async fn upload_pack_zip_abort(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((pack_id, upload_id)): AxumPath<(String, String)>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let removed = {
        let mut sessions = state.upload_sessions.lock();
        if sessions.get(&upload_id).map(|s| s.pack_id == row.id).unwrap_or(false) {
            sessions.remove(&upload_id)
        } else {
            None
        }
    };
    if let Some(session) = removed {
        let _ = std::fs::remove_file(&session.temp_path);
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn upload_pack_zip_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((pack_id, upload_id)): AxumPath<(String, String)>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let session = {
        let mut sessions = state.upload_sessions.lock();
        let valid = sessions
            .get(&upload_id)
            .filter(|s| s.pack_id == row.id)
            .ok_or_else(|| ApiError::not_found("Сессия загрузки не найдена или истекла"))?;
        if valid.received_bytes != valid.total_size || valid.total_size == 0 {
            return Err(ApiError::bad_request(format!(
                "Архив загружен не полностью ({} из {} байт)",
                valid.received_bytes, valid.total_size
            )));
        }
        sessions.remove(&upload_id).expect("checked above")
    };

    let job_id = Uuid::new_v4().simple().to_string();
    state.upload_jobs.lock().insert(
        job_id.clone(),
        UploadJobStatus {
            pack_id: row.id.clone(),
            status: "running".to_string(),
            stage: "Подготовка к распаковке...".to_string(),
            extracted_count: 0,
            external_count: 0,
            detail: None,
            modpack: None,
            updated_at: Instant::now(),
        },
    );

    let state_bg = state.clone();
    let job_id_bg = job_id.clone();
    let pack_id_bg = row.id.clone();
    let temp_path_bg = session.temp_path;
    let replace = session.replace;
    let _filename = session.filename;

    tokio::spawn(async move {
        let state_prog = state_bg.clone();
        let jid_prog = job_id_bg.clone();
        let res = apply_archive_file_async(&state_bg, &pack_id_bg, &temp_path_bg, replace, move |stage| {
            if let Some(job) = state_prog.upload_jobs.lock().get_mut(&jid_prog) {
                job.stage = stage;
                job.updated_at = Instant::now();
            }
        })
        .await;

        let _ = std::fs::remove_file(&temp_path_bg);

        match res {
            Ok((extracted, ext_count)) => {
                if let Err(e) = bump_revision(&state_bg, &pack_id_bg) {
                    if let Some(job) = state_bg.upload_jobs.lock().get_mut(&job_id_bg) {
                        job.status = "error".to_string();
                        job.stage = "Ошибка обновления ревизии".to_string();
                        job.detail = Some(e.detail);
                        job.updated_at = Instant::now();
                    }
                    return;
                }
                let state_json = state_bg.clone();
                let pid_json = pack_id_bg.clone();
                let pack_res = tokio::task::spawn_blocking(move || {
                    let updated = get_pack_or_404(&state_json, &pid_json)?;
                    Ok::<Value, ApiError>(pack_to_json(&state_json, &updated))
                })
                .await;
                match pack_res {
                    Ok(Ok(pack_val)) => {
                        if let Some(job) = state_bg.upload_jobs.lock().get_mut(&job_id_bg) {
                            job.status = "done".to_string();
                            job.stage = "Готово!".to_string();
                            job.extracted_count = extracted;
                            job.external_count = ext_count;
                            job.modpack = Some(pack_val);
                            job.updated_at = Instant::now();
                        }
                    }
                    Ok(Err(e)) => {
                        if let Some(job) = state_bg.upload_jobs.lock().get_mut(&job_id_bg) {
                            job.status = "error".to_string();
                            job.stage = "Ошибка чтения сборки".to_string();
                            job.detail = Some(e.detail);
                            job.updated_at = Instant::now();
                        }
                    }
                    Err(e) => {
                        if let Some(job) = state_bg.upload_jobs.lock().get_mut(&job_id_bg) {
                            job.status = "error".to_string();
                            job.stage = "Внутренняя ошибка".to_string();
                            job.detail = Some(e.to_string());
                            job.updated_at = Instant::now();
                        }
                    }
                }
            }
            Err(e) => {
                if let Some(job) = state_bg.upload_jobs.lock().get_mut(&job_id_bg) {
                    job.status = "error".to_string();
                    job.stage = "Ошибка распаковки".to_string();
                    job.detail = Some(e.detail);
                    job.updated_at = Instant::now();
                }
            }
        }
    });

    Ok(Json(json!({ "job_id": job_id })).into_response())
}

async fn upload_pack_zip_job_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath((pack_id, job_id)): AxumPath<(String, String)>,
) -> ApiResult {
    let admin = current_user(&state, &headers, None)?;
    require_admin(&admin)?;
    let row = get_pack_or_404(&state, &pack_id)?;

    let job = state
        .upload_jobs
        .lock()
        .get(&job_id)
        .filter(|j| j.pack_id == row.id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("Задача распаковки не найдена"))?;

    Ok(Json(job).into_response())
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
    cleanup_stale_uploads(&state);

    let tmp_dir = uploads_tmp_dir(&state);
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let temp_path = tmp_dir.join(format!("legacy_{}.zip.part", Uuid::new_v4().simple()));

    let mut has_file = false;
    let mut replace = false;
    let stream_res: Result<(), ApiError> = async {
        while let Some(mut field) = multipart
            .next_field()
            .await
            .map_err(|_| ApiError::bad_request("Некорректный multipart-запрос"))?
        {
            match field.name() {
                Some("file") => {
                    let mut out = tokio::fs::File::create(&temp_path).await?;
                    let mut written = 0u64;
                    while let Some(chunk) = field
                        .chunk()
                        .await
                        .map_err(|_| ApiError::bad_request("Ошибка чтения архива"))?
                    {
                        out.write_all(&chunk).await?;
                        written += chunk.len() as u64;
                    }
                    out.flush().await?;
                    if written > 0 {
                        has_file = true;
                    }
                }
                Some("replace") => {
                    let text = field.text().await.unwrap_or_default();
                    replace = text.trim().eq_ignore_ascii_case("true") || text.trim() == "1";
                }
                _ => {}
            }
        }
        Ok(())
    }
    .await;

    if let Err(e) = stream_res {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(e);
    }
    if !has_file {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(ApiError::bad_request("ZIP-файл не передан"));
    }

    let apply_res = apply_archive_file_async(&state, &row.id, &temp_path, replace, |_| {}).await;
    let _ = tokio::fs::remove_file(&temp_path).await;
    let (extracted, ext_count) = apply_res?;

    bump_revision(&state, &row.id)?;
    let state_json = state.clone();
    let pid_json = row.id.clone();
    let pack_val = tokio::task::spawn_blocking(move || {
        let updated = get_pack_or_404(&state_json, &pid_json)?;
        Ok::<Value, ApiError>(pack_to_json(&state_json, &updated))
    })
    .await
    .map_err(|e| ApiError::internal(format!("Ошибка сборки манифеста: {e}")))??;

    Ok(Json(json!({
        "extracted_count": extracted,
        "external_count": ext_count,
        "modpack": pack_val,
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

    let tmp_dir = uploads_tmp_dir(&state);
    tokio::fs::create_dir_all(&tmp_dir).await?;

    let mut subdir = String::from("mods");
    let mut staged: Vec<(String, PathBuf)> = Vec::new();
    let stream_res: Result<(), ApiError> = async {
        while let Some(mut field) = multipart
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
                    let part_path = tmp_dir.join(format!("file_{}.part", Uuid::new_v4().simple()));
                    let mut out = tokio::fs::File::create(&part_path).await?;
                    let mut written = 0u64;
                    while let Some(chunk) = field
                        .chunk()
                        .await
                        .map_err(|_| ApiError::bad_request("Ошибка чтения файла"))?
                    {
                        out.write_all(&chunk).await?;
                        written += chunk.len() as u64;
                    }
                    out.flush().await?;
                    drop(out);
                    if written > 0 {
                        staged.push((fname, part_path));
                    } else {
                        let _ = tokio::fs::remove_file(&part_path).await;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    .await;

    if let Err(e) = stream_res {
        for (_, p) in staged {
            let _ = tokio::fs::remove_file(p).await;
        }
        return Err(e);
    }
    if staged.is_empty() {
        return Err(ApiError::bad_request("Файлы не переданы"));
    }

    let files_dir = pack_files_dir(&state, &row.id);
    std::fs::create_dir_all(&files_dir)?;
    let mut saved = 0usize;
    let mut staged_iter = staged.into_iter();
    while let Some((fname, part_path)) = staged_iter.next() {
        let base_name = Path::new(&fname)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&fname);
        let rel_raw = if subdir.is_empty() {
            base_name.to_string()
        } else {
            format!("{subdir}/{base_name}")
        };
        let rel = match sanitize_pack_rel_path(&rel_raw) {
            Ok(r) => r,
            Err(e) => {
                let _ = std::fs::remove_file(&part_path);
                for (_, rest_p) in staged_iter {
                    let _ = std::fs::remove_file(rest_p);
                }
                return Err(e);
            }
        };
        let target = files_dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::rename(&part_path, &target).is_err() {
            if let Err(e) = std::fs::copy(&part_path, &target) {
                let _ = std::fs::remove_file(&part_path);
                for (_, rest_p) in staged_iter {
                    let _ = std::fs::remove_file(rest_p);
                }
                return Err(e.into());
            }
            let _ = std::fs::remove_file(&part_path);
        }
        saved += 1;
    }

    bump_revision(&state, &row.id)?;
    let state_json = state.clone();
    let pid_json = row.id.clone();
    let pack_val = tokio::task::spawn_blocking(move || {
        let updated = get_pack_or_404(&state_json, &pid_json)?;
        Ok::<Value, ApiError>(pack_to_json(&state_json, &updated))
    })
    .await
    .map_err(|e| ApiError::internal(format!("Ошибка сборки манифеста: {e}")))??;

    Ok(Json(json!({
        "uploaded_count": saved,
        "modpack": pack_val,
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

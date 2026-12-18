use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Cursor, Read};
use std::path::Path;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zip::ZipArchive;

use crate::error::ApiError;

pub const MODRINTH_API: &str = "https://api.modrinth.com/v2";
pub const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";

pub const ALLOWED_ROOT_PREFIXES: &[&str] = &[
    "mods",
    "config",
    "defaultconfigs",
    "kubejs",
    "scripts",
    "resourcepacks",
    "shaderpacks",
    "schematics",
    "journeymap",
    "xaero",
];
pub const ALLOWED_ROOT_FILES: &[&str] = &["options.txt", "servers.dat"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalFileEntry {
    pub path: String,
    pub url: String,
    #[serde(default)]
    pub fallback_urls: Vec<String>,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct ParsedPackArchive {
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
    pub external_files: Vec<ExternalFileEntry>,
    pub overrides: BTreeMap<String, Vec<u8>>,
}

/// Нормализует и проверяет относительный путь файла внутри сборки Minecraft.
pub fn sanitize_pack_rel_path(rel_path: &str) -> Result<String, ApiError> {
    let cleaned = rel_path.replace('\\', "/").trim().trim_start_matches('/').to_string();
    if cleaned.is_empty() {
        return Err(ApiError::bad_request("Пустой путь файла"));
    }
    let parts: Vec<&str> = cleaned
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty()
        || parts.iter().any(|p| *p == ".." || p.contains(':') || p.contains('\0'))
    {
        return Err(ApiError::bad_request(format!(
            "Недопустимый путь: {rel_path}"
        )));
    }
    let top = parts[0];
    if !ALLOWED_ROOT_PREFIXES.contains(&top) && !ALLOWED_ROOT_FILES.contains(&cleaned.as_str()) {
        return Err(ApiError::bad_request(format!(
            "Запрещённый каталог или файл в сборке: {cleaned}"
        )));
    }
    Ok(parts.join("/"))
}

pub fn parse_modrinth_ref(raw: &str) -> Result<(String, Option<String>), ApiError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(ApiError::bad_request("Укажите ссылку, slug или ID сборки Modrinth"));
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        let parsed = reqwest::Url::parse(s)
            .map_err(|_| ApiError::bad_request("Не удалось распознать ссылку Modrinth"))?;
        let parts: Vec<&str> = parsed
            .path()
            .trim_matches('/')
            .split('/')
            .filter(|x| !x.is_empty())
            .collect();
        for kind in ["modpack", "project", "mod"] {
            if let Some(idx) = parts.iter().position(|x| *x == kind) {
                if idx + 1 < parts.len() {
                    let slug = parts[idx + 1].to_string();
                    let mut version_id = None;
                    if idx + 3 < parts.len() && parts[idx + 2] == "version" {
                        version_id = Some(parts[idx + 3].to_string());
                    }
                    return Ok((slug, version_id));
                }
            }
        }
        return Err(ApiError::bad_request("Не удалось распознать ссылку Modrinth"));
    }
    Ok((s.to_string(), None))
}

pub fn parse_curseforge_ref(raw: &str) -> Result<(Option<u64>, Option<String>, Option<u64>), ApiError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(ApiError::bad_request(
            "Укажите ссылку, slug или ID проекта CurseForge",
        ));
    }
    if let Ok(num) = s.parse::<u64>() {
        return Ok((Some(num), None, None));
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        let parsed = reqwest::Url::parse(s)
            .map_err(|_| ApiError::bad_request("Не удалось распознать ссылку CurseForge"))?;
        let parts: Vec<&str> = parsed
            .path()
            .trim_matches('/')
            .split('/')
            .filter(|x| !x.is_empty())
            .collect();
        if let Some(idx) = parts.iter().position(|x| *x == "modpacks") {
            if idx + 1 < parts.len() {
                let slug = parts[idx + 1].to_string();
                let mut file_id = None;
                if let Some(fidx) = parts.iter().position(|x| *x == "files" || *x == "download") {
                    if fidx + 1 < parts.len() {
                        if let Ok(fid) = parts[fidx + 1].parse::<u64>() {
                            file_id = Some(fid);
                        }
                    }
                }
                return Ok((None, Some(slug), file_id));
            }
        }
        return Err(ApiError::bad_request(
            "Не удалось распознать ссылку CurseForge",
        ));
    }
    let slug = s.to_lowercase().trim_matches('/').to_string();
    Ok((None, Some(slug), None))
}

pub async fn lookup_modrinth_pack(http: &Client, query: &str) -> Result<Value, ApiError> {
    let (slug_or_id, requested_ver) = parse_modrinth_ref(query)?;

    let proj_url = format!("{MODRINTH_API}/project/{slug_or_id}");
    let r = http
        .get(&proj_url)
        .send()
        .await
        .map_err(|e| ApiError::gateway(format!("Ошибка запроса к Modrinth API: {e}")))?;

    let project: Value = if r.status() == reqwest::StatusCode::NOT_FOUND {
        let sr = http
            .get(format!("{MODRINTH_API}/search"))
            .query(&[
                ("query", slug_or_id.as_str()),
                ("facets", "[[\"project_type:modpack\"]]"),
                ("limit", "1"),
            ])
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка поиска Modrinth API: {e}")))?;
        let status = sr.status();
        let data: Value = sr
            .json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный ответ Modrinth: {e}")))?;
        if !status.is_success() {
            return Err(ApiError::gateway(format!("Modrinth API вернул {status}")));
        }
        let hits = data
            .get("hits")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let first = hits
            .first()
            .ok_or_else(|| ApiError::not_found(format!("Сборка «{slug_or_id}» не найдена на Modrinth")))?;
        let pid = first
            .get("project_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let r2 = http
            .get(format!("{MODRINTH_API}/project/{pid}"))
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка запроса проекта Modrinth: {e}")))?;
        if !r2.status().is_success() {
            return Err(ApiError::gateway("Ошибка чтения проекта Modrinth"));
        }
        r2.json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный JSON проекта Modrinth: {e}")))?
    } else if !r.status().is_success() {
        return Err(ApiError::gateway(format!(
            "Modrinth API вернул {}",
            r.status()
        )));
    } else {
        r.json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный JSON проекта Modrinth: {e}")))?
    };

    if project.get("project_type").and_then(|v| v.as_str()) != Some("modpack") {
        let title = project.get("title").and_then(|v| v.as_str()).unwrap_or(&slug_or_id);
        return Err(ApiError::bad_request(format!(
            "Проект «{title}» на Modrinth не является сборкой (modpack)"
        )));
    }

    let project_id = project
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or(&slug_or_id)
        .to_string();
    let vr = http
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .send()
        .await
        .map_err(|e| ApiError::gateway(format!("Ошибка запроса версий Modrinth: {e}")))?;
    if !vr.status().is_success() {
        return Err(ApiError::gateway(format!(
            "Modrinth versions вернул {}",
            vr.status()
        )));
    }
    let raw_versions: Vec<Value> = vr
        .json()
        .await
        .map_err(|e| ApiError::gateway(format!("Некорректный JSON версий Modrinth: {e}")))?;

    let mut versions: Vec<Value> = Vec::new();
    for v in raw_versions.into_iter().take(40) {
        let files = v
            .get("files")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        let chosen = files
            .iter()
            .find(|f| {
                f.get("primary").and_then(|p| p.as_bool()).unwrap_or(false)
                    && f.get("filename")
                        .and_then(|n| n.as_str())
                        .map(|n| n.ends_with(".mrpack"))
                        .unwrap_or(false)
            })
            .or_else(|| {
                files.iter().find(|f| {
                    f.get("filename")
                        .and_then(|n| n.as_str())
                        .map(|n| n.ends_with(".mrpack"))
                        .unwrap_or(false)
                })
            })
            .or_else(|| files.first());
        let Some(primary) = chosen else { continue };
        let Some(dl_url) = primary.get("url").and_then(|u| u.as_str()) else {
            continue;
        };
        let vid = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
        let vnum = v.get("version_number").and_then(|x| x.as_str()).unwrap_or(vid);
        let vname = v.get("name").and_then(|x| x.as_str()).unwrap_or(vnum);
        versions.push(json!({
            "id": vid,
            "name": vname,
            "version_number": vnum,
            "game_versions": v.get("game_versions").cloned().unwrap_or_else(|| json!([])),
            "loaders": v.get("loaders").cloned().unwrap_or_else(|| json!([])),
            "published": v.get("date_published").cloned().unwrap_or(Value::Null),
            "download_url": dl_url,
            "filename": primary.get("filename").and_then(|x| x.as_str()).unwrap_or("pack.mrpack"),
        }));
    }

    if versions.is_empty() {
        return Err(ApiError::bad_request(
            "У этой сборки Modrinth нет доступных версий (.mrpack)",
        ));
    }

    let mut preferred = versions[0]
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(req) = &requested_ver {
        for v in &versions {
            let vid = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let vnum = v.get("version_number").and_then(|x| x.as_str()).unwrap_or("");
            if vid == req || vnum == req {
                preferred = vid.to_string();
                break;
            }
        }
    }

    let proj_slug = project
        .get("slug")
        .and_then(|v| v.as_str())
        .unwrap_or(&project_id);
    Ok(json!({
        "provider": "modrinth",
        "project_id": project_id,
        "slug": proj_slug,
        "name": project.get("title").and_then(|v| v.as_str()).unwrap_or(proj_slug),
        "description": project.get("description").and_then(|v| v.as_str()).unwrap_or(""),
        "icon_url": project.get("icon_url").cloned().unwrap_or(Value::Null),
        "source_url": format!("https://modrinth.com/modpack/{proj_slug}"),
        "preferred_version_id": preferred,
        "versions": versions,
    }))
}

pub async fn lookup_curseforge_pack(
    http: &Client,
    query: &str,
    api_key: &str,
) -> Result<Value, ApiError> {
    if api_key.trim().is_empty() {
        return Err(ApiError::bad_request(
            "Для поиска на CurseForge требуется API-ключ (укажите его в Настройках или загрузите .zip с CurseForge вручную)",
        ));
    }
    let (project_id, slug, requested_file_id) = parse_curseforge_ref(query)?;

    let mod_obj: Value = if let Some(pid) = project_id {
        let r = http
            .get(format!("{CURSEFORGE_API}/mods/{pid}"))
            .header("x-api-key", api_key)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка запроса к CurseForge API: {e}")))?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(ApiError::not_found(format!(
                "Сборка #{pid} не найдена на CurseForge"
            )));
        }
        if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ApiError::bad_request("Неверный API-ключ CurseForge"));
        }
        if !r.status().is_success() {
            return Err(ApiError::gateway(format!(
                "CurseForge API вернул {}",
                r.status()
            )));
        }
        let v: Value = r
            .json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный JSON CurseForge: {e}")))?;
        v.get("data").cloned().unwrap_or(Value::Null)
    } else {
        let slug_str = slug.unwrap_or_default();
        let r = http
            .get(format!("{CURSEFORGE_API}/mods/search"))
            .query(&[
                ("gameId", "432"),
                ("classId", "4471"),
                ("slug", slug_str.as_str()),
            ])
            .header("x-api-key", api_key)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка поиска CurseForge API: {e}")))?;
        if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ApiError::bad_request("Неверный API-ключ CurseForge"));
        }
        let data: Value = r
            .json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный JSON поиска CurseForge: {e}")))?;
        let hits = data
            .get("data")
            .and_then(|d| d.as_array())
            .cloned()
            .unwrap_or_default();
        let chosen = if !hits.is_empty() {
            hits.into_iter().next()
        } else {
            let r2 = http
                .get(format!("{CURSEFORGE_API}/mods/search"))
                .query(&[
                    ("gameId", "432"),
                    ("classId", "4471"),
                    ("searchFilter", slug_str.as_str()),
                ])
                .header("x-api-key", api_key)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| ApiError::gateway(format!("Ошибка поиска CurseForge API: {e}")))?;
            let d2: Value = r2
                .json()
                .await
                .map_err(|e| ApiError::gateway(format!("Некорректный JSON поиска CurseForge: {e}")))?;
            d2.get("data")
                .and_then(|d| d.as_array())
                .and_then(|a| a.first().cloned())
        };
        chosen.ok_or_else(|| {
            ApiError::not_found(format!("Сборка «{slug_str}» не найдена на CurseForge"))
        })?
    };

    let cf_id = mod_obj
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| ApiError::gateway("Некорректный ID проекта CurseForge"))?;
    let fr = http
        .get(format!("{CURSEFORGE_API}/mods/{cf_id}/files"))
        .query(&[("pageSize", "50")])
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| ApiError::gateway(format!("Ошибка получения файлов CurseForge: {e}")))?;
    if !fr.status().is_success() {
        return Err(ApiError::gateway(format!(
            "CurseForge files вернул {}",
            fr.status()
        )));
    }
    let files_resp: Value = fr
        .json()
        .await
        .map_err(|e| ApiError::gateway(format!("Некорректный JSON файлов CurseForge: {e}")))?;
    let raw_files = files_resp
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();

    let mut versions: Vec<Value> = Vec::new();
    for f in raw_files.into_iter().take(40) {
        let Some(fid) = f.get("id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let fname = f
            .get("fileName")
            .and_then(|v| v.as_str())
            .unwrap_or("pack.zip");
        let dl = f
            .get("downloadUrl")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                let p1 = fid / 1000;
                let p2 = fid % 1000;
                format!("https://edge.forgecdn.net/files/{p1}/{p2}/{fname}")
            });
        let gvs: Vec<Value> = f
            .get("gameVersions")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let loaders: Vec<Value> = gvs
            .iter()
            .filter(|g| {
                matches!(
                    g.as_str().map(|s| s.to_lowercase()).as_deref(),
                    Some("fabric" | "forge" | "neoforge" | "quilt")
                )
            })
            .cloned()
            .collect();
        let mc_vers: Vec<Value> = gvs
            .iter()
            .filter(|g| {
                g.as_str()
                    .map(|s| s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        let dname = f
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or(fname);
        versions.push(json!({
            "id": fid.to_string(),
            "name": dname,
            "version_number": dname,
            "game_versions": mc_vers,
            "loaders": loaders,
            "published": f.get("fileDate").cloned().unwrap_or(Value::Null),
            "download_url": dl,
            "filename": fname,
        }));
    }

    if versions.is_empty() {
        return Err(ApiError::bad_request(
            "У этой сборки CurseForge нет доступных файлов для скачивания",
        ));
    }

    let mut preferred = versions[0]
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(rfid) = requested_file_id {
        let target = rfid.to_string();
        if versions
            .iter()
            .any(|v| v.get("id").and_then(|x| x.as_str()) == Some(target.as_str()))
        {
            preferred = target;
        }
    }

    let slug_out = mod_obj
        .get("slug")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| cf_id.to_string());
    let icon_url = mod_obj
        .get("logo")
        .and_then(|l| l.get("thumbnailUrl").or_else(|| l.get("url")))
        .cloned()
        .unwrap_or(Value::Null);
    let source_url = mod_obj
        .get("links")
        .and_then(|l| l.get("websiteUrl"))
        .and_then(|u| u.as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/modpacks/{slug_out}"));

    Ok(json!({
        "provider": "curseforge",
        "project_id": cf_id.to_string(),
        "slug": slug_out,
        "name": mod_obj.get("name").and_then(|v| v.as_str()).unwrap_or(&slug_out),
        "description": mod_obj.get("summary").and_then(|v| v.as_str()).unwrap_or(""),
        "icon_url": icon_url,
        "source_url": source_url,
        "preferred_version_id": preferred,
        "versions": versions,
    }))
}

fn parse_mrpack_external_files(index_json: &Value) -> Vec<ExternalFileEntry> {
    let mut external_files = Vec::new();
    let files_arr = index_json
        .get("files")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    for entry in files_arr {
        let env = entry.get("env");
        let client_env = env
            .and_then(|e| e.get("client"))
            .and_then(|c| c.as_str())
            .unwrap_or("required");
        if client_env == "unsupported" {
            continue;
        }
        let downloads: Vec<String> = entry
            .get("downloads")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let raw_path = entry.get("path").and_then(|p| p.as_str()).unwrap_or("");
        if downloads.is_empty() || raw_path.is_empty() {
            continue;
        }
        let rel_path = match sanitize_pack_rel_path(raw_path) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let hashes = entry.get("hashes");
        let sha1 = hashes
            .and_then(|h| h.get("sha1"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let sha512 = hashes
            .and_then(|h| h.get("sha512"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let size = entry
            .get("fileSize")
            .and_then(|s| s.as_u64())
            .unwrap_or(0);
        external_files.push(ExternalFileEntry {
            path: rel_path,
            url: downloads[0].clone(),
            fallback_urls: downloads[1..].to_vec(),
            sha1,
            sha512,
            size,
        });
    }
    external_files
}

pub fn parse_mrpack_bytes(raw_bytes: &[u8]) -> Result<ParsedPackArchive, ApiError> {
    let cursor = Cursor::new(raw_bytes);
    let mut zf = ZipArchive::new(cursor)
        .map_err(|_| ApiError::bad_request("Повреждённый .mrpack архив"))?;

    let index_json: Value = {
        let mut idx_file = zf.by_name("modrinth.index.json").map_err(|_| {
            ApiError::bad_request("В архиве не найден modrinth.index.json")
        })?;
        let mut text = String::new();
        idx_file
            .read_to_string(&mut text)
            .map_err(|_| ApiError::bad_request("Ошибка чтения modrinth.index.json"))?;
        serde_json::from_str(&text)
            .map_err(|_| ApiError::bad_request("Некорректный JSON в modrinth.index.json"))?
    };

    let deps = index_json
        .get("dependencies")
        .and_then(|d| d.as_object())
        .cloned()
        .unwrap_or_default();
    let mc_version = deps
        .get("minecraft")
        .and_then(|v| v.as_str())
        .unwrap_or("1.20.1")
        .to_string();

    let (loader, loader_version) = if let Some(v) = deps.get("neoforge").and_then(|x| x.as_str()) {
        ("neoforge".to_string(), v.to_string())
    } else if let Some(v) = deps.get("forge").and_then(|x| x.as_str()) {
        ("forge".to_string(), v.to_string())
    } else if let Some(v) = deps.get("fabric-loader").and_then(|x| x.as_str()) {
        ("fabric".to_string(), v.to_string())
    } else if let Some(v) = deps.get("quilt-loader").and_then(|x| x.as_str()) {
        ("fabric".to_string(), v.to_string())
    } else {
        ("vanilla".to_string(), String::new())
    };

    let external_files = parse_mrpack_external_files(&index_json);

    let mut overrides = BTreeMap::new();
    for prefix in ["overrides/", "client-overrides/"] {
        for idx in 0..zf.len() {
            let mut item = match zf.by_index(idx) {
                Ok(f) => f,
                Err(_) => continue,
            };
            if item.is_dir() {
                continue;
            }
            let name = item.name().replace('\\', "/");
            if !name.starts_with(prefix) {
                continue;
            }
            let raw_rel = name.trim_start_matches(prefix).trim_start_matches('/');
            if raw_rel.is_empty() {
                continue;
            }
            if let Ok(rel_path) = sanitize_pack_rel_path(raw_rel) {
                let mut data = Vec::new();
                if item.read_to_end(&mut data).is_ok() {
                    overrides.insert(rel_path, data);
                }
            }
        }
    }

    Ok(ParsedPackArchive {
        name: index_json
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("Modrinth Pack")
            .to_string(),
        mc_version,
        loader,
        loader_version,
        external_files,
        overrides,
    })
}

/// Распаковывает `.mrpack` напрямую с диска в `files_dir` без загрузки архива в RAM.
pub fn extract_mrpack_file_to_dir(
    archive_path: &Path,
    index_entry_name: &str,
    wrapper_prefix: &str,
    files_dir: &Path,
    replace: bool,
) -> Result<(usize, Vec<ExternalFileEntry>), ApiError> {
    let file = File::open(archive_path)?;
    let mut zf = ZipArchive::new(BufReader::with_capacity(65536, file))
        .map_err(|_| ApiError::bad_request("Повреждённый .mrpack архив"))?;

    let index_json: Value = {
        let mut idx_file = zf.by_name(index_entry_name).map_err(|_| {
            ApiError::bad_request("В архиве не найден modrinth.index.json")
        })?;
        let mut text = String::new();
        idx_file
            .read_to_string(&mut text)
            .map_err(|_| ApiError::bad_request("Ошибка чтения modrinth.index.json"))?;
        serde_json::from_str(&text)
            .map_err(|_| ApiError::bad_request("Некорректный JSON в modrinth.index.json"))?
    };

    let external_files = parse_mrpack_external_files(&index_json);

    if replace && files_dir.exists() {
        let _ = std::fs::remove_dir_all(files_dir);
    }
    std::fs::create_dir_all(files_dir)?;

    let mut extracted = 0usize;
    for sub in ["overrides/", "client-overrides/"] {
        let full_prefix = format!("{wrapper_prefix}{sub}");
        for idx in 0..zf.len() {
            let mut item = match zf.by_index(idx) {
                Ok(f) => f,
                Err(_) => continue,
            };
            if item.is_dir() {
                continue;
            }
            let name = item.name().replace('\\', "/");
            let Some(rest) = name.strip_prefix(&full_prefix) else {
                continue;
            };
            let raw_rel = rest.trim_start_matches('/');
            if raw_rel.is_empty() {
                continue;
            }
            if let Ok(rel_path) = sanitize_pack_rel_path(raw_rel) {
                let target = files_dir.join(&rel_path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let out_file = File::create(&target)?;
                let mut writer = BufWriter::with_capacity(65536, out_file);
                std::io::copy(&mut item, &mut writer)?;
                extracted += 1;
            }
        }
    }

    Ok((extracted, external_files))
}

fn target_subdir_for_cf_class(class_id: Option<u64>) -> &'static str {
    match class_id {
        Some(12) => "resourcepacks",
        Some(6552) => "shaderpacks",
        _ => "mods",
    }
}

pub async fn resolve_curseforge_manifest(
    http: &Client,
    manifest: &Value,
    api_key: &str,
) -> Result<Vec<ExternalFileEntry>, ApiError> {
    let entries = manifest
        .get("files")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    if api_key.trim().is_empty() {
        return Err(ApiError::bad_request(
            "Этот CurseForge-архив содержит ссылки на моды без вшитых .jar. Укажите API-ключ CurseForge в Настройках для автоматического разрешения файлов.",
        ));
    }

    let file_ids: Vec<u64> = entries
        .iter()
        .filter_map(|e| e.get("fileID").and_then(|x| x.as_u64()))
        .collect();
    if file_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut file_meta_by_id: HashMap<u64, Value> = HashMap::new();
    for chunk in file_ids.chunks(200) {
        let r = http
            .post(format!("{CURSEFORGE_API}/mods/files"))
            .header("x-api-key", api_key)
            .header("Accept", "application/json")
            .json(&json!({ "fileIds": chunk }))
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка CurseForge /mods/files: {e}")))?;
        if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ApiError::bad_request("Неверный API-ключ CurseForge"));
        }
        if !r.status().is_success() {
            return Err(ApiError::gateway(format!(
                "CurseForge /mods/files вернул {}",
                r.status()
            )));
        }
        let body: Value = r
            .json()
            .await
            .map_err(|e| ApiError::gateway(format!("Некорректный JSON CurseForge files: {e}")))?;
        for f in body
            .get("data")
            .and_then(|d| d.as_array())
            .cloned()
            .unwrap_or_default()
        {
            if let Some(fid) = f.get("id").and_then(|v| v.as_u64()) {
                file_meta_by_id.insert(fid, f);
            }
        }
    }

    let mod_ids: Vec<u64> = file_meta_by_id
        .values()
        .filter_map(|f| f.get("modId").and_then(|v| v.as_u64()))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut mod_class_by_id: HashMap<u64, u64> = HashMap::new();
    for chunk in mod_ids.chunks(200) {
        let r = http
            .post(format!("{CURSEFORGE_API}/mods"))
            .header("x-api-key", api_key)
            .header("Accept", "application/json")
            .json(&json!({ "modIds": chunk }))
            .send()
            .await
            .map_err(|e| ApiError::gateway(format!("Ошибка CurseForge /mods: {e}")))?;
        if r.status().is_success() {
            if let Ok(body) = r.json::<Value>().await {
                for m in body
                    .get("data")
                    .and_then(|d| d.as_array())
                    .cloned()
                    .unwrap_or_default()
                {
                    if let (Some(mid), Some(cid)) = (
                        m.get("id").and_then(|v| v.as_u64()),
                        m.get("classId").and_then(|v| v.as_u64()),
                    ) {
                        mod_class_by_id.insert(mid, cid);
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for entry in entries {
        let Some(fid) = entry.get("fileID").and_then(|v| v.as_u64()) else {
            continue;
        };
        let Some(meta) = file_meta_by_id.get(&fid) else {
            continue;
        };
        let Some(fname) = meta.get("fileName").and_then(|v| v.as_str()) else {
            continue;
        };
        let mod_id = meta.get("modId").and_then(|v| v.as_u64());
        let subdir = target_subdir_for_cf_class(mod_id.and_then(|m| mod_class_by_id.get(&m).copied()));
        let Ok(rel_path) = sanitize_pack_rel_path(&format!("{subdir}/{fname}")) else {
            continue;
        };

        let mut sha1 = String::new();
        if let Some(hashes) = meta.get("hashes").and_then(|h| h.as_array()) {
            for h in hashes {
                if h.get("algo").and_then(|a| a.as_u64()) == Some(1) {
                    sha1 = h
                        .get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
        }

        let p1 = fid / 1000;
        let p2 = fid % 1000;
        let cdn_edge = format!("https://edge.forgecdn.net/files/{p1}/{p2}/{fname}");
        let cdn_media = format!("https://mediafilez.forgecdn.net/files/{p1}/{p2}/{fname}");
        let dl_url = meta
            .get("downloadUrl")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| cdn_edge.clone());

        let mut fallbacks = Vec::new();
        for fb in [cdn_edge, cdn_media] {
            if fb != dl_url {
                fallbacks.push(fb);
            }
        }
        out.push(ExternalFileEntry {
            path: rel_path,
            url: dl_url,
            fallback_urls: fallbacks,
            sha1,
            sha512: String::new(),
            size: meta
                .get("fileLength")
                .and_then(|v| v.as_u64())
                .unwrap_or(0),
        });
    }
    Ok(out)
}

pub async fn parse_curseforge_zip_bytes(
    http: &Client,
    raw_bytes: &[u8],
    api_key: &str,
) -> Result<ParsedPackArchive, ApiError> {
    let manifest: Value = {
        let cursor = Cursor::new(raw_bytes);
        let mut zf = ZipArchive::new(cursor)
            .map_err(|_| ApiError::bad_request("Повреждённый CurseForge ZIP-архив"))?;
        let mut mf = zf.by_name("manifest.json").map_err(|_| {
            ApiError::bad_request("В архиве CurseForge не найден manifest.json")
        })?;
        let mut text = String::new();
        mf.read_to_string(&mut text)
            .map_err(|_| ApiError::bad_request("Ошибка чтения manifest.json"))?;
        serde_json::from_str(&text)
            .map_err(|_| ApiError::bad_request("Некорректный JSON в manifest.json"))?
    };

    let mc = manifest.get("minecraft");
    let mc_version = mc
        .and_then(|m| m.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("1.20.1")
        .to_string();

    let mut loader = String::from("vanilla");
    let mut loader_version = String::new();
    let loaders = mc
        .and_then(|m| m.get("modLoaders"))
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default();
    let chosen_loader = loaders
        .iter()
        .find(|x| x.get("primary").and_then(|p| p.as_bool()).unwrap_or(false))
        .or_else(|| loaders.first());
    if let Some(lid_val) = chosen_loader.and_then(|x| x.get("id")).and_then(|s| s.as_str()) {
        if let Some((kind, ver)) = lid_val.split_once('-') {
            let k = kind.to_lowercase();
            loader = match k.as_str() {
                "fabric" | "neoforge" | "forge" => k,
                "quilt" => "fabric".to_string(),
                _ => "vanilla".to_string(),
            };
            loader_version = ver.to_string();
        }
    }

    let external_files = resolve_curseforge_manifest(http, &manifest, api_key).await?;

    let ov_prefix = {
        let raw_ov = manifest
            .get("overrides")
            .and_then(|v| v.as_str())
            .unwrap_or("overrides")
            .trim_matches('/');
        if raw_ov.is_empty() {
            "overrides/".to_string()
        } else {
            format!("{raw_ov}/")
        }
    };

    let mut overrides = BTreeMap::new();
    let cursor = Cursor::new(raw_bytes);
    let mut zf = ZipArchive::new(cursor)
        .map_err(|_| ApiError::bad_request("Повреждённый CurseForge ZIP-архив"))?;
    for idx in 0..zf.len() {
        let mut item = match zf.by_index(idx) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if item.is_dir() {
            continue;
        }
        let name = item.name().replace('\\', "/");
        if !name.starts_with(&ov_prefix) {
            continue;
        }
        let raw_rel = name.trim_start_matches(&ov_prefix).trim_start_matches('/');
        if raw_rel.is_empty() {
            continue;
        }
        if let Ok(rel_path) = sanitize_pack_rel_path(raw_rel) {
            let mut data = Vec::new();
            if item.read_to_end(&mut data).is_ok() {
                overrides.insert(rel_path, data);
            }
        }
    }

    Ok(ParsedPackArchive {
        name: manifest
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("CurseForge Pack")
            .to_string(),
        mc_version,
        loader,
        loader_version,
        external_files,
        overrides,
    })
}

/// Читает `manifest.json` из CurseForge ZIP-архива на диске без загрузки всего файла в RAM.
pub fn read_curseforge_manifest_from_file(
    archive_path: &Path,
    manifest_entry_name: &str,
) -> Result<Value, ApiError> {
    let file = File::open(archive_path)?;
    let mut zf = ZipArchive::new(BufReader::with_capacity(65536, file))
        .map_err(|_| ApiError::bad_request("Повреждённый CurseForge ZIP-архив"))?;
    let mut mf = zf.by_name(manifest_entry_name).map_err(|_| {
        ApiError::bad_request("В архиве CurseForge не найден manifest.json")
    })?;
    let mut text = String::new();
    mf.read_to_string(&mut text)
        .map_err(|_| ApiError::bad_request("Ошибка чтения manifest.json"))?;
    serde_json::from_str(&text)
        .map_err(|_| ApiError::bad_request("Некорректный JSON в manifest.json"))
}

/// Потоково распаковывает overrides из CurseForge ZIP на диске в `files_dir`.
pub fn extract_curseforge_overrides_file_to_dir(
    archive_path: &Path,
    wrapper_prefix: &str,
    manifest: &Value,
    files_dir: &Path,
    replace: bool,
) -> Result<usize, ApiError> {
    let ov_rel = {
        let raw_ov = manifest
            .get("overrides")
            .and_then(|v| v.as_str())
            .unwrap_or("overrides")
            .trim_matches('/');
        if raw_ov.is_empty() {
            "overrides/".to_string()
        } else {
            format!("{raw_ov}/")
        }
    };
    let full_prefix = format!("{wrapper_prefix}{ov_rel}");

    let file = File::open(archive_path)?;
    let mut zf = ZipArchive::new(BufReader::with_capacity(65536, file))
        .map_err(|_| ApiError::bad_request("Повреждённый CurseForge ZIP-архив"))?;

    if replace && files_dir.exists() {
        let _ = std::fs::remove_dir_all(files_dir);
    }
    std::fs::create_dir_all(files_dir)?;

    let mut extracted = 0usize;
    for idx in 0..zf.len() {
        let mut item = match zf.by_index(idx) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if item.is_dir() {
            continue;
        }
        let name = item.name().replace('\\', "/");
        let Some(rest) = name.strip_prefix(&full_prefix) else {
            continue;
        };
        let raw_rel = rest.trim_start_matches('/');
        if raw_rel.is_empty() {
            continue;
        }
        if let Ok(rel_path) = sanitize_pack_rel_path(raw_rel) {
            let target = files_dir.join(&rel_path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let out_file = File::create(&target)?;
            let mut writer = BufWriter::with_capacity(65536, out_file);
            std::io::copy(&mut item, &mut writer)?;
            extracted += 1;
        }
    }
    Ok(extracted)
}

pub async fn download_bytes(
    http: &Client,
    url: &str,
    cf_api_key: Option<&str>,
) -> Result<Vec<u8>, ApiError> {
    let mut req = http.get(url);
    if let Some(k) = cf_api_key.filter(|k| !k.is_empty()) {
        req = req.header("x-api-key", k);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| ApiError::gateway(format!("Ошибка скачивания {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(ApiError::gateway(format!(
            "Ошибка скачивания файла: HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ApiError::gateway(format!("Ошибка чтения потока {url}: {e}")))?;
    Ok(bytes.to_vec())
}

pub fn make_slug(raw: &str) -> String {
    let re = Regex::new(r"[^a-z0-9]+").expect("regex");
    let lower = raw.to_lowercase();
    let cleaned = re.replace_all(&lower, "-");
    let trimmed = cleaned.trim_matches('-');
    let mut base = if trimmed.len() >= 2 {
        trimmed.chars().take(48).collect::<String>()
    } else {
        format!("pack-{}", uuid::Uuid::new_v4().simple().to_string()[..6].to_string())
    };
    base = base.trim_matches('-').to_string();
    if base.len() < 2 {
        base = format!("pack-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    }
    base
}

//! Порт `launcher/mc_engine.py` — оркестрация запуска modpack'ов.
//!
//! Зеркало:
//! - `sync_modpack` (манифест сервера → инстанс, `.stellaria_managed.json`,
//!   удаление устаревших файлов, protected roots);
//! - `ensure_authlib_injector` (GitHub latest release → `tools/`);
//! - `ensure_lan_mod` (Modrinth API → `cache/lan_mods` + `mods/`);
//! - `install_minecraft_and_loader` (`_install_sync`: vanilla или загрузчик);
//! - `build_launch_command` (JVM-аргументы + authlib-injector + quick join);
//! - `prepare_modpack` (файлы → Java → authlib → LAN-мод → Minecraft с
//!   загрузчиком и ассетами — полная подготовка к запуску);
//! - `launch_modpack` (полный цикл: подготовка → запуск → watch stdout).
//!
//! Отличия от Python (задокументированы):
//! - колбэки прогресса — `Option<Arc<dyn Fn(&str, u64) + Send + Sync>>`;
//!   блокирующие части (`reqwest::blocking`) выполняются в
//!   `tokio::task::spawn_blocking`;
//! - `.part`-суффикс: `dest.with_suffix(suffix + ".part")` → просто `dest`
//!   + `".part"` в конце (единый суффикс без учёта точки в имени);
//! - игровой процесс — `std::process::Child` с `CREATE_NO_WINDOW` (Windows);
//!   чтение stdout вынесено в `tokio::task::spawn_blocking`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::api_client::StellariaApiClient;
use crate::config::{get_cache_dir, get_instances_dir, get_tools_dir};
use crate::errors::{Error, Result};
use crate::mc_engine::command::get_minecraft_command;
use crate::mc_engine::files::{sha1_file, sha256_file};
use crate::mc_engine::lan_port::parse_lan_port_from_line;
use crate::mc_engine::loaders::{self, LoaderProgress};
use crate::mc_engine::types::MinecraftOptions;

/// Колбэк прогресса: `(сообщение, процент)`.
pub type ProgressCb = Arc<dyn Fn(&str, u64) + Send + Sync>;

/// Колбэк логирования: строка вывода игры.
pub type LogCb = Arc<dyn Fn(&str) + Send + Sync>;

/// Колбэк LAN-порта: обнаруженный порт.
pub type LanPortCb = Arc<dyn Fn(u16) + Send + Sync>;

/// Колбэк завершения игры: код возврата процесса.
pub type OnExitCb = Arc<dyn Fn(i32) + Send + Sync>;

/// Корни, которые никогда не удаляются при синхронизации (зеркало
/// `PROTECTED_PLAYER_ROOTS`).
const PROTECTED_PLAYER_ROOTS: &[&str] = &[
    "saves",
    "options.txt",
    "servers.dat",
    "screenshots",
    "logs",
];

fn report(progress: &Option<ProgressCb>, msg: &str, pct: u64) {
    if let Some(cb) = progress {
        cb(msg, pct);
    }
}

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

/// SHA-256 файла (зеркало `_sha256_file`); пустая строка при ошибке.
fn sha256_of(path: &Path) -> String {
    sha256_file(path).unwrap_or_default()
}

/// SHA-1 файла (зеркало `_sha1_file`); пустая строка при ошибке.
fn sha1_of(path: &Path) -> String {
    sha1_file(path).unwrap_or_default()
}

/// `_file_matches_entry`: файл существует и совпадает по sha256/sha1/size.
fn file_matches_entry(path: &Path, entry: &Value) -> bool {
    if !path.is_file() {
        return false;
    }
    if let Some(hash) = entry.get("sha256").and_then(|v| v.as_str()) {
        if !hash.is_empty() {
            return sha256_of(path) == hash;
        }
    }
    if let Some(hash) = entry.get("sha1").and_then(|v| v.as_str()) {
        if !hash.is_empty() {
            return sha1_of(path) == hash;
        }
    }
    let expected_size = entry.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
    expected_size > 0
        && fs::metadata(path)
            .map(|m| m.len() as i64 == expected_size)
            .unwrap_or(false)
}

/// `_safe_instance_path`: нормализовать относительный путь из манифеста и
/// убедиться, что он не выходит за пределы `instance_dir`.
fn safe_instance_path(instance_dir: &Path, rel_path: &str) -> Result<PathBuf> {
    let norm = rel_path
        .replace('\\', "/")
        .trim()
        .trim_start_matches('/')
        .to_string();
    if norm.is_empty() || Path::new(&norm).is_absolute() || norm.split('/').any(|p| p == "..") {
        return Err(Error::msg(format!(
            "Небезопасный путь в манифесте: {rel_path}"
        )));
    }
    let base = instance_dir
        .canonicalize()
        .unwrap_or_else(|_| instance_dir.to_path_buf());
    let mut target = base.clone();
    for part in norm.split('/') {
        target.push(part);
    }
    let target = target.canonicalize().unwrap_or(target);
    if !target.starts_with(&base) {
        return Err(Error::msg(format!(
            "Небезопасный путь в манифесте: {rel_path}"
        )));
    }
    Ok(target)
}
// ---------------------------------------------------------------------------
// ensure_authlib_injector (зеркало `ensure_authlib_injector`).
// ---------------------------------------------------------------------------

/// Скачать authlib-injector (latest GitHub release) в `tools/`, если его нет.
///
/// Блокирующий HTTP — вызывать из `tokio::task::spawn_blocking`.
pub fn ensure_authlib_injector_sync(progress: &Option<ProgressCb>) -> Result<PathBuf> {
    let jar_path = get_tools_dir().join("authlib-injector.jar");
    if jar_path.is_file() && fs::metadata(&jar_path).map(|m| m.len() > 10_000).unwrap_or(false) {
        return Ok(jar_path);
    }

    report(progress, "Загрузка authlib-injector для системы скинов...", 5);

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| Error::msg(format!("HTTP-клиент: {e}")))?;
    let resp = client
        .get("https://api.github.com/repos/yushijinhun/authlib-injector/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "StellariaLauncher/1.0")
        .send()
        .map_err(|e| Error::msg(format!("authlib-injector: {e}")))?;
    if !resp.status().is_success() {
        return Err(Error::msg(format!(
            "authlib-injector: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let release: Value = resp
        .json()
        .map_err(|e| Error::msg(format!("authlib-injector JSON: {e}")))?;
    let dl_url = release
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|a| {
                let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let ok = name.ends_with(".jar") && !name.contains("javadoc") && !name.contains("sources");
                ok.then(|| {
                    a.get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                })
            })
        })
        .filter(|u| !u.is_empty())
        .ok_or_else(|| Error::msg("Не найден .jar в релизе authlib-injector".to_string()))?;

    let tmp_path = PathBuf::from(format!("{}.part", jar_path.to_string_lossy()));
    let mut dl = client
        .get(&dl_url)
        .send()
        .map_err(|e| Error::msg(format!("authlib-injector download: {e}")))?;
    if !dl.status().is_success() {
        return Err(Error::msg(format!(
            "authlib-injector download: HTTP {}",
            dl.status().as_u16()
        )));
    }
    {
        let mut file = fs::File::create(&tmp_path)?;
        let mut buf = vec![0u8; 65536];
        loop {
            let n = dl.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
        }
    }
    fs::rename(&tmp_path, &jar_path)?;

    report(progress, "authlib-injector готов", 10);
    Ok(jar_path)
}

fn encode_rel_path_for_url(rel_path: &str) -> String {
    rel_path
        .split('/')
        .map(|seg| {
            let mut out = String::with_capacity(seg.len());
            for b in seg.as_bytes() {
                if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
                    out.push(*b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/")
}

async fn download_server_file_with_retry<F>(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    pack_id: &str,
    rel_path: &str,
    dest: &Path,
    expected_size: u64,
    done_bytes: Arc<std::sync::atomic::AtomicI64>,
    on_progress: F,
) -> Result<()>
where
    F: Fn(),
{
    use tokio::io::AsyncWriteExt;

    let encoded_rel = encode_rel_path_for_url(rel_path);
    let url = format!(
        "{}/api/modpacks/{}/files/{}",
        base_url.trim_end_matches('/'),
        pack_id,
        encoded_rel
    );
    let tmp_path = PathBuf::from(format!("{}.part", path_str(dest)));
    let backoffs = [0u64, 300, 800, 1500];
    let mut last_err: Option<Error> = None;

    for (attempt, delay_ms) in backoffs.iter().copied().enumerate() {
        if delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        }
        let mut req = client.get(&url);
        if !token.is_empty() {
            req = req.bearer_auth(token);
        }
        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("download_server_file {rel_path} attempt {}: {e}", attempt + 1);
                last_err = Some(Error::Api {
                    message: format!(
                        "Не удалось подключиться к серверу Stellaria ({base_url}). Проверьте, запущен ли сервер."
                    ),
                    status_code: 502,
                });
                continue;
            }
        };
        let code = resp.status().as_u16();
        if code >= 500 || code == 429 {
            tracing::warn!("download_server_file {rel_path} HTTP {code} attempt {}", attempt + 1);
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

        if expected_size > 0 && expected_size <= 512 * 1024 {
            match resp.bytes().await {
                Ok(bytes) => {
                    tokio::fs::write(dest, &bytes).await?;
                    done_bytes.fetch_add(bytes.len() as i64, Ordering::Relaxed);
                    on_progress();
                    return Ok(());
                }
                Err(e) => {
                    tracing::warn!("download_server_file small {rel_path} attempt {}: {e}", attempt + 1);
                    last_err = Some(Error::Api {
                        message: format!(
                            "Сбой при скачивании {rel_path} с {base_url}. Проверьте соединение."
                        ),
                        status_code: 502,
                    });
                    continue;
                }
            }
        }

        let mut file = tokio::fs::File::create(&tmp_path).await?;
        let mut attempt_bytes: i64 = 0;
        let mut stream_err: Option<Error> = None;
        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if chunk.is_empty() {
                        break;
                    }
                    file.write_all(&chunk).await?;
                    let n = chunk.len() as i64;
                    attempt_bytes += n;
                    done_bytes.fetch_add(n, Ordering::Relaxed);
                    on_progress();
                }
                Ok(None) => break,
                Err(e) => {
                    tracing::warn!("download_server_file stream {rel_path} attempt {}: {e}", attempt + 1);
                    stream_err = Some(Error::Api {
                        message: format!(
                            "Сбой при скачивании {rel_path} с {base_url}. Проверьте соединение."
                        ),
                        status_code: 502,
                    });
                    break;
                }
            }
        }
        file.flush().await?;
        drop(file);
        if let Some(err) = stream_err {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            if attempt_bytes > 0 {
                done_bytes.fetch_sub(attempt_bytes, Ordering::Relaxed);
            }
            last_err = Some(err);
            continue;
        }
        tokio::fs::rename(&tmp_path, dest).await?;
        return Ok(());
    }

    Err(last_err.unwrap_or_else(|| Error::Api {
        message: format!(
            "Не удалось подключиться к серверу Stellaria ({base_url}). Проверьте, запущен ли сервер."
        ),
        status_code: 502,
    }))
}

/// Асинхронная обёртка [`ensure_authlib_injector_sync`].
pub async fn ensure_authlib_injector(progress: Option<ProgressCb>) -> Result<PathBuf> {
    tokio::task::spawn_blocking(move || ensure_authlib_injector_sync(&progress))
        .await
        .map_err(|e| Error::msg(format!("spawn_blocking: {e}")))?
}

/// Строковое представление пути (для суффиксов `.part`).
fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `_download_external_entry`: потоковое скачивание с fallback-URL'ами в
/// `.part`-файл и переименованием. Возвращает число скачанных байт.
async fn download_external_entry_async(
    client: &reqwest::Client,
    entry: &Value,
    dest: &Path,
    done_bytes: Arc<std::sync::atomic::AtomicI64>,
) -> std::result::Result<u64, String> {
    let mut urls: Vec<String> = vec![
        entry
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    ];
    if let Some(fb) = entry.get("fallback_urls").and_then(|v| v.as_array()) {
        for u in fb {
            if let Some(s) = u.as_str() {
                urls.push(s.to_string());
            }
        }
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all: {e}"))?;
    }
    let tmp_path = PathBuf::from(format!("{}.part", path_str(dest)));
    let mut last_err: Option<String> = None;
    for url in urls {
        if url.is_empty() {
            continue;
        }
        match client
            .get(&url)
            .header("User-Agent", "StellariaLauncher/1.0")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let mut stream = resp;
                let ok = async {
                    let mut file = fs::File::create(&tmp_path)
                        .map_err(|e| format!("create tmp: {e}"))?;
                    let mut total = 0u64;
                    while let Some(chunk) = stream.chunk().await.map_err(|e| e.to_string())? {
                        if chunk.is_empty() {
                            break;
                        }
                        let n = chunk.len();
                        file.write_all(&chunk)
                            .map_err(|e| format!("write: {e}"))?;
                        total += n as u64;
                        done_bytes.fetch_add(n as i64, std::sync::atomic::Ordering::Relaxed);
                    }
                    Ok::<u64, String>(total)
                }
                .await;
                match ok {
                    Ok(total) => {
                        fs::rename(&tmp_path, dest)
                            .map_err(|e| format!("rename: {e}"))?;
                        return Ok(total);
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&tmp_path);
                        last_err = Some(e);
                    }
                }
            }
            Ok(resp) => {
                last_err = Some(format!("HTTP {}", resp.status().as_u16()));
            }
            Err(e) => {
                last_err = Some(e.to_string());
            }
        }
    }
    Err(format!(
        "Не удалось скачать {}: {}",
        entry.get("path").and_then(|v| v.as_str()).unwrap_or("?"),
        last_err.unwrap_or_else(|| "нет доступных URL".into())
    ))
}
// ---------------------------------------------------------------------------
// sync_modpack (зеркало `sync_modpack`).
// ---------------------------------------------------------------------------

/// Результат [`sync_modpack`] (зеркало возвращаемого словаря).
#[derive(Debug, Clone)]
pub struct SyncResult {
    /// Блок `modpack` из манифеста.
    pub pack: Value,
    /// Каталог инстанса.
    pub instance_dir: PathBuf,
    /// Сколько файлов скачано.
    pub downloaded_count: usize,
    /// Всего файлов в манифесте.
    pub total_files: usize,
}

/// Собирает список скачиваемых файлов: путь + entry + относительный путь, если
/// локальная копия не совпадает с манифестом.
fn collect_todo(instance_dir: &Path, entries: &[Value]) -> Result<Vec<(PathBuf, Value, String)>> {
    let mut out = Vec::new();
    for entry in entries {
        let rel = entry.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let dest = safe_instance_path(instance_dir, rel)?;
        if !file_matches_entry(&dest, entry) {
            out.push((dest, entry.clone(), rel.to_string()));
        }
    }
    Ok(out)
}

/// Синхронизировать файлы modpack'а с сервером (зеркало `sync_modpack`).
///
/// Порядок: манифест → `.stellaria_managed.json` (удаление устаревших,
/// protected roots не трогаем) → файлы с сервера (последовательно) →
/// внешние файлы (параллельно, до 6 потоков) → запись маркера.
pub async fn sync_modpack(
    api: &StellariaApiClient,
    pack_id: &str,
    progress: Option<ProgressCb>,
) -> Result<SyncResult> {
    report(&progress, "Получение списка файлов сборки...", 12);

    let manifest = api.get_manifest(pack_id).await?;
    let pack = manifest
        .get("modpack")
        .cloned()
        .ok_or_else(|| Error::msg("Манифест не содержит блок modpack".to_string()))?;
    let files: Vec<Value> = manifest
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let ext_files: Vec<Value> = manifest
        .get("external_files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let slug = pack
        .get("slug")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::msg("Манифест: modpack.slug отсутствует".to_string()))?
        .to_string();
    let pack_name = pack
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let instance_dir = get_instances_dir().join(&slug);
    fs::create_dir_all(&instance_dir)?;

    // Маркер управления: какие пути были скачаны в прошлый раз.
    let managed_marker = instance_dir.join(".stellaria_managed.json");
    let mut previous_paths: std::collections::HashSet<String> = Default::default();
    if managed_marker.is_file() {
        if let Ok(raw) = fs::read_to_string(&managed_marker) {
            if let Ok(prev) = serde_json::from_str::<Value>(&raw) {
                if let Some(paths) = prev.get("paths").and_then(|v| v.as_array()) {
                    for p in paths {
                        if let Some(s) = p.as_str() {
                            previous_paths.insert(s.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut new_paths: std::collections::HashSet<String> = Default::default();
    for entry in files.iter().chain(ext_files.iter()) {
        if let Some(p) = entry.get("path").and_then(|v| v.as_str()) {
            new_paths.insert(p.to_string());
        }
    }

    // Удалить ранее управляемые файлы, исчезнувшие из манифеста
    // (никогда не трогаем saves/options и прочие protected roots).
    for old_rel in previous_paths.difference(&new_paths) {
        let top_part = old_rel.split('/').next().unwrap_or(old_rel);
        if PROTECTED_PLAYER_ROOTS.contains(&top_part) {
            continue;
        }
        if let Ok(old_file) = safe_instance_path(&instance_dir, old_rel) {
            if old_file.is_file() {
                let _ = fs::remove_file(&old_file);
            }
        }
    }

    let server_todo = collect_todo(&instance_dir, &files)?;
    let ext_todo = collect_todo(&instance_dir, &ext_files)?;

    let total_count = server_todo.len() + ext_todo.len();
    let entry_size = |t: &(PathBuf, Value, String)| -> i64 {
        t.1.get("size").and_then(|v| v.as_i64()).unwrap_or(0)
    };
    let total_bytes: i64 = server_todo
        .iter()
        .chain(ext_todo.iter())
        .map(entry_size)
        .sum::<i64>()
        .max(1);
    let done_bytes = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let done_files = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let last_report_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let started_at = std::time::Instant::now();

    let emit_dl_progress = {
        let progress = progress.clone();
        let done_bytes = done_bytes.clone();
        let done_files = done_files.clone();
        let last_report_ms = last_report_ms.clone();
        let total_files = total_count.max(1);
        Arc::new(move |force: bool| {
            let now_ms = started_at.elapsed().as_millis() as u64;
            if !force {
                let prev = last_report_ms.load(Ordering::Relaxed);
                if now_ms.saturating_sub(prev) < 100 {
                    return;
                }
                if last_report_ms
                    .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                    .is_err()
                {
                    return;
                }
            } else {
                last_report_ms.store(now_ms, Ordering::Relaxed);
            }
            let files_done = done_files.load(Ordering::Relaxed).min(total_files);
            let bytes_done = done_bytes.load(Ordering::Relaxed).max(0).min(total_bytes);
            let file_ratio = files_done as f64 / total_files as f64;
            let byte_ratio = bytes_done as f64 / total_bytes as f64;
            let pct = (15.0 + (file_ratio * 0.35 + byte_ratio * 0.65) * 40.0)
                .round()
                .clamp(15.0, 55.0) as u64;
            report(
                &progress,
                &format!("Загрузка файлов сборки ({files_done} / {total_count})..."),
                pct,
            );
        })
    };

    if !server_todo.is_empty() || !ext_todo.is_empty() {
        let mut dirs: std::collections::HashSet<PathBuf> = Default::default();
        for (dest, _, _) in server_todo.iter().chain(ext_todo.iter()) {
            if let Some(parent) = dest.parent() {
                dirs.insert(parent.to_path_buf());
            }
        }
        for dir in dirs {
            let _ = fs::create_dir_all(dir);
        }
    }

    if !server_todo.is_empty() {
        let sem = Arc::new(tokio::sync::Semaphore::new(40));
        let mut handles = Vec::with_capacity(server_todo.len());
        let base_url = api.base_url().to_string();
        let token = api.token().to_string();
        let dl_client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(300))
            .pool_max_idle_per_host(48)
            .tcp_nodelay(true)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        for (dest, entry, rel) in server_todo {
            let expected_size = entry.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            let permit = sem
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| Error::msg(format!("semaphore: {e}")))?;
            let client = dl_client.clone();
            let base_url = base_url.clone();
            let token = token.clone();
            let pack_id = pack_id.to_string();
            let d = done_bytes.clone();
            let df = done_files.clone();
            let emit = emit_dl_progress.clone();
            handles.push(tokio::spawn(async move {
                let _permit = permit;
                let emit_chunk = emit.clone();
                download_server_file_with_retry(
                    &client,
                    &base_url,
                    &token,
                    &pack_id,
                    &rel,
                    &dest,
                    expected_size,
                    d,
                    move || emit_chunk(false),
                )
                .await?;
                df.fetch_add(1, Ordering::Relaxed);
                emit(false);
                Ok::<(), Error>(())
            }));
        }
        for h in handles {
            if let Ok(Err(e)) = h.await {
                return Err(e);
            }
        }
    }

    // Внешние файлы (CDN) — параллельно, семафор на 6 (зеркало `Semaphore(6)`).
    let mut download_errors: Vec<String> = Vec::new();
    if !ext_todo.is_empty() {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| Error::msg(format!("HTTP-клиент: {e}")))?;
        let sem = Arc::new(tokio::sync::Semaphore::new(6));
        let mut handles = Vec::new();
        for (dest, entry, _rel) in ext_todo {
            let permit = sem
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| Error::msg(format!("semaphore: {e}")))?;
            let client = client.clone();
            let d = done_bytes.clone();
            let df = done_files.clone();
            let emit = emit_dl_progress.clone();
            handles.push(tokio::spawn(async move {
                let _permit = permit;
                download_external_entry_async(&client, &entry, &dest, d).await?;
                df.fetch_add(1, Ordering::Relaxed);
                emit(false);
                Ok(())
            }));
        }
        for h in handles {
            if let Ok(Err(e)) = h.await {
                download_errors.push(e);
            }
        }
        if !download_errors.is_empty() {
            return Err(Error::msg(format!(
                "Не удалось скачать внешние файлы: {}",
                download_errors.join("; ")
            )));
        }
    }
    if total_count > 0 {
        emit_dl_progress(true);
    }

    // Маркер управления.
    let mut sorted_paths: Vec<&String> = new_paths.iter().collect();
    sorted_paths.sort();
    let revision = pack.get("revision").and_then(|v| v.as_i64()).unwrap_or(1);
    let marker = json!({
        "pack_id": pack_id,
        "revision": revision,
        "paths": sorted_paths,
    });
    fs::write(&managed_marker, serde_json::to_string_pretty(&marker)?)?;

    // Регистрация в «Приложения и возможности» Windows: сборку можно удалить
    // как обычную программу (Параметры Windows → Приложения → Удалить).
    let mc_version_for_reg = pack
        .get("mc_version")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    crate::uninstall::register_instance(
        &pack_name,
        &slug,
        mc_version_for_reg,
        &instance_dir,
    );

    report(
        &progress,
        &format!("Файлы сборки «{pack_name}» синхронизированы"),
        55,
    );

    Ok(SyncResult {
        pack,
        instance_dir,
        downloaded_count: total_count,
        total_files: new_paths.len(),
    })
}
// ---------------------------------------------------------------------------
// ensure_lan_mod (зеркало `ensure_lan_mod`).
// ---------------------------------------------------------------------------

/// Обеспечить LAN-мод (`e4mc`/`world-host`) в `mods/` инстанса.
///
/// Возвращает путь к jar либо `None` (при ошибке сети, отсутствующем
/// подходящем файле и т.п.) — первый уровень туннеля Stellaria
/// всегда остаётся запасным.
pub fn ensure_lan_mod_sync(
    instance_dir: &Path,
    mc_version: &str,
    loader: &str,
    lan_mod: &str,
    progress: &Option<ProgressCb>,
) -> Option<PathBuf> {
    let mods_dir = instance_dir.join("mods");
    let _ = fs::create_dir_all(&mods_dir);

    // Очистка устаревших `stellaria-lan-*.jar`.
    let target_filename = format!("stellaria-lan-{lan_mod}.jar");
    if let Ok(entries) = fs::read_dir(&mods_dir) {
        for existing in entries.flatten() {
            let name = existing.file_name();
            let name_str = name.to_string_lossy();
            if lan_mod == "none" || name_str != target_filename {
                if name_str.starts_with("stellaria-lan-") && name_str.ends_with(".jar") {
                    let _ = fs::remove_file(existing.path());
                }
            }
        }
    }

    if lan_mod != "e4mc"
        && lan_mod != "world-host"
        || !matches!(loader, "fabric" | "forge" | "neoforge" | "quilt")
    {
        return None;
    }

    let dest_jar = mods_dir.join(&target_filename);
    if dest_jar.is_file() {
        return Some(dest_jar);
    }

    let cache_dir = get_cache_dir().join("lan_mods");
    let _ = fs::create_dir_all(&cache_dir);
    let cached_jar = cache_dir.join(format!("{lan_mod}-{mc_version}-{loader}.jar"));
    if cached_jar.is_file()
        && fs::metadata(&cached_jar).map(|m| m.len() > 1000).unwrap_or(false)
    {
        let _ = fs::copy(&cached_jar, &dest_jar);
        return Some(dest_jar);
    }

    report(
        progress,
        &format!("Подбор встроенного LAN-мода ({lan_mod}) для {mc_version}..."),
        // Фаза LAN-мода в глобальной шкале 64% (после authlib 62–64%).
        64,
    );

    let url = format!(
        "https://api.modrinth.com/v2/project/{lan_mod}/version?loaders=[\"{loader}\"]&game_versions=[\"{mc_version}\"]"
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .ok()?;
    let resp = client
        .get(&url)
        .header("User-Agent", "StellariaLauncher/1.0")
        .send()
        .ok()?;
    if resp.status() != reqwest::StatusCode::OK {
        return None;
    }
    let versions: Vec<Value> = resp.json().ok()?;
    let first = versions.first()?;
    let files = first.get("files").and_then(|v| v.as_array())?;
    let primary = files
        .iter()
        .find(|f| f.get("primary").and_then(|v| v.as_bool()) == Some(true))
        .or_else(|| files.first())?;
    let dl_url = primary.get("url").and_then(|v| v.as_str())?;

    let tmp_cache = PathBuf::from(format!("{}.part", path_str(&cached_jar)));
    let mut dl = client.get(dl_url).send().ok()?;
    if !dl.status().is_success() {
        return None;
    }
    {
        let mut out = fs::File::create(&tmp_cache).ok()?;
        let mut buf = vec![0u8; 65536];
        loop {
            let n = dl.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).ok()?;
        }
    }
    let _ = fs::rename(&tmp_cache, &cached_jar);
    let _ = fs::copy(&cached_jar, &dest_jar);
    Some(dest_jar)
}
/// `_is_mc_120_or_newer`: версия `1.<minor>` с `minor >= 20` или не-парсимая.
fn is_mc_120_or_newer(mc_version: &str) -> bool {
    // `re.search(r"1\.(\d+)", mc_version)`
    let idx = mc_version.find("1.");
    match idx {
        Some(i) => {
            let rest = &mc_version[i + 2..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            match digits.parse::<i64>() {
                Ok(v) => v >= 20,
                Err(_) => true,
            }
        }
        None => true,
    }
}

/// Разбор `extra_jvm_args` (зеркало `shlex.split`).
fn shlex_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escape = false;
    for ch in s.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '\\' => escape = true,
            '"' | '\'' => in_quote = Some(ch),
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ---------------------------------------------------------------------------
// install_minecraft_and_loader (зеркало `_install_sync` + обёртка).
// ---------------------------------------------------------------------------

/// Блокирующая часть: vanilla-установка или установка загрузчика.
fn install_sync(
    instance_dir: &Path,
    mc_version: &str,
    loader: &str,
    loader_version: &str,
    java_path: &Path,
    progress: &Option<ProgressCb>,
) -> Result<String> {
    if loader == "vanilla" {
        let p = progress.clone();
        crate::mc_engine::install::ensure_version_installed_in(
            instance_dir,
            mc_version,
            move |msg: &str, pct: u64| {
                if let Some(cb) = &p {
                    // Фаза vanilla в глобальной шкале 66–77%.
                    cb(msg, 66 + pct.min(100) * 11 / 100);
                }
            },
        )?;
        return Ok(mc_version.to_string());
    }

    // Ванильная версия обязана быть установлена до запуска инсталлятора
    // загрузчика (контракт `loaders::install_mod_loader`).
    let p_vanilla = progress.clone();
    crate::mc_engine::install::ensure_version_installed_in(
        instance_dir,
        mc_version,
        move |msg: &str, pct: u64| {
            if let Some(cb) = &p_vanilla {
                // Фаза vanilla в глобальной шкале 66–77%.
                cb(msg, 66 + pct.min(100) * 11 / 100);
            }
        },
    )?;

    let progress_cb: Option<LoaderProgress> = {
        let p = progress.clone();
        Some(Arc::new(move |msg: &str, pct: u64| {
            if let Some(cb) = &p {
                // Фаза загрузчика в глобальной шкале 78–85%.
                cb(msg, 78 + pct.min(100) * 7 / 100);
            }
        }))
    };
    let version_id = loaders::install_mod_loader(
        mc_version,
        instance_dir,
        java_path,
        loader,
        loader_version,
        &progress_cb,
    )?;

    // После записи загрузчиком `versions/<id>/<id>.json` ставим библиотеки,
    // ассеты и нативы из СЛИТОГО манифеста (родитель + загрузчик) — зеркало
    // ветки `do_version_install` при `is_version_valid == True`
    // (`install_local_version`). Без этого шага библиотеки родителя (LWJGL
    // и др.) никогда не скачиваются: игра падает ещё до старта с
    // `NoClassDefFoundError: org/lwjgl/Version` (pre-launch проверки Sodium).
    let p_libs = progress.clone();
    crate::mc_engine::install::install_local_version(
        instance_dir,
        &version_id,
        move |msg: &str, pct: u64| {
            if let Some(cb) = &p_libs {
                // Фаза библиотек/ассетов в глобальной шкале 86–91%.
                cb(msg, 86 + pct.min(100) * 5 / 100);
            }
        },
    )?;
    Ok(version_id)
}

/// Установить (или проверить) Minecraft и загрузчик (зеркало
/// `install_minecraft_and_loader`). Возвращает id установленной версии.
pub async fn install_minecraft_and_loader(
    instance_dir: &Path,
    mc_version: &str,
    loader: &str,
    loader_version: &str,
    java_path: PathBuf,
    progress: Option<ProgressCb>,
) -> Result<String> {
    report(
        &progress,
        &format!("Установка/проверка Minecraft {mc_version} ({loader})..."),
        65,
    );

    let dir = instance_dir.to_path_buf();
    let mc = mc_version.to_string();
    let ld = loader.to_string();
    let lv = loader_version.to_string();
    let jp = java_path.clone();
    let progress2 = progress.clone();
    let version_id = tokio::task::spawn_blocking(move || {
        install_sync(&dir, &mc, &ld, &lv, &jp, &progress2)
    })
    .await
    .map_err(|e| Error::msg(format!("spawn_blocking: {e}")))??;

    report(
        &progress,
        &format!("Minecraft {mc_version} готов ({version_id})"),
        92,
    );
    Ok(version_id)
}
// ---------------------------------------------------------------------------
// build_launch_command (зеркало `build_launch_command`).
// ---------------------------------------------------------------------------

/// Параметры [`build_launch_command`].
#[derive(Debug, Clone)]
pub struct LaunchCommandOpts {
    pub version_id: String,
    pub instance_dir: PathBuf,
    pub mc_version: String,
    pub java_path: PathBuf,
    pub authlib_jar: Option<PathBuf>,
    pub server_url: String,
    pub yggdrasil_url: String,
    pub username: String,
    pub user_uuid: String,
    pub access_token: String,
    pub ram_mb: i64,
    pub extra_jvm_args: String,
    pub quick_join_address: String,
}

/// Собрать полную команду запуска (зеркало `build_launch_command`).
pub fn build_launch_command(opts: &LaunchCommandOpts) -> Result<Vec<String>> {
    let ram = opts.ram_mb.max(1024);
    let mut jvm_args = vec![
        format!("-Xmx{ram}M"),
        "-Xms512M".to_string(),
    ];
    if let Some(authlib_jar) = &opts.authlib_jar {
        let ygg_url = if opts.yggdrasil_url.trim().is_empty() {
            format!("{}/api/yggdrasil", opts.server_url.trim_end_matches('/'))
        } else {
            opts.yggdrasil_url.trim().trim_end_matches('/').to_string()
        };
        jvm_args.push(format!("-javaagent:{}={}", authlib_jar.to_string_lossy(), ygg_url));
        jvm_args.push("-Dauthlibinjector.side=client".to_string());
    }
    if !opts.extra_jvm_args.trim().is_empty() {
        jvm_args.extend(shlex_split(opts.extra_jvm_args.trim()));
    }

    let options = MinecraftOptions {
        username: opts.username.clone(),
        uuid: opts.user_uuid.replace('-', "").to_lowercase(),
        token: opts.access_token.clone(),
        executable_path: Some(opts.java_path.clone()),
        jvm_arguments: jvm_args,
        launcher_name: Some("Stellaria".to_string()),
        launcher_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        ..Default::default()
    };

    let mut cmd = get_minecraft_command(&opts.version_id, &opts.instance_dir, &options)?;

    if !opts.quick_join_address.is_empty() {
        if is_mc_120_or_newer(&opts.mc_version) {
            cmd.extend([
                "--quickPlayMultiplayer".to_string(),
                opts.quick_join_address.clone(),
            ]);
        } else {
            // `host, _, port = quick_join_address.partition(":")`
            let (host, port) = match opts.quick_join_address.split_once(':') {
                Some((h, p)) => (h, p),
                None => (opts.quick_join_address.as_str(), ""),
            };
            cmd.push("--server".to_string());
            cmd.push(host.to_string());
            if !port.is_empty() {
                cmd.push("--port".to_string());
                cmd.push(port.to_string());
            }
        }
    }
    Ok(cmd)
}
// ---------------------------------------------------------------------------
// launch_modpack (зеркало `launch_modpack`).
// ---------------------------------------------------------------------------

/// Параметры [`launch_modpack`].
#[derive(Clone)]
pub struct LaunchOpts {
    pub pack_id: String,
    pub server_url: String,
    pub yggdrasil_url: String,
    pub username: String,
    pub user_uuid: String,
    pub access_token: String,
    pub ram_mb: i64,
    pub extra_jvm_args: String,
    pub java_override: String,
    pub quick_join_address: String,
}

/// Сентинел в [`LaunchResult::exit_code`]: игра ещё выполняется.
pub const GAME_RUNNING: i32 = i32::MIN;

/// Результат [`launch_modpack`]: блок `modpack` манифеста + PID запущенного
/// процесса + общий код завершения + watcher-задача построчного лога
/// (зеркало `tuple[Popen, dict]`).
///
/// Watcher владеет `Child`: вычитывает пайпы stdout/stderr (Python сливает
/// stderr в stdout через `stderr=STDOUT` — здесь оба пайпа читаются и
/// склеиваются), затем делает `child.wait()` и пишет реальный код возврата
/// в [`LaunchResult::exit_code`] перед вызовом `on_exit_cb`.
pub struct LaunchResult {
    pub pid: u32,
    pub pack: Value,
    /// Код возврата игрового процесса ([`GAME_RUNNING`], пока игра работает).
    pub exit_code: Arc<AtomicI32>,
    pub watcher: tokio::task::JoinHandle<()>,
}

impl LaunchResult {
    /// Игра ещё выполняется (аналог `Popen.poll() is None`).
    pub fn is_running(&self) -> bool {
        self.exit_code.load(Ordering::SeqCst) == GAME_RUNNING
    }
}

/// Дожидается завершения watcher-а (построчного `_watch_output` + `wait()`)
/// и возвращается код возврата игры.
pub async fn wait_for_exit(watcher: tokio::task::JoinHandle<()>, exit_code: Arc<AtomicI32>) -> i32 {
    let _ = watcher.await;
    exit_code.load(Ordering::SeqCst)
}

/// Запускает watcher-задачу: построчное чтение stdout/stderr в blocking-пуле
/// (зеркало `_watch_output`), затем ожидание процесса и запись реального кода
/// возврата в `exit_code` + вызов `on_exit_cb`.
fn spawn_output_watcher(
    mut child: std::process::Child,
    log_cb: Option<LogCb>,
    lan_port_cb: Option<LanPortCb>,
    on_exit_cb: Option<OnExitCb>,
    exit_code: Arc<AtomicI32>,
    game_log: Option<PathBuf>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // Один и тот же обработчик для строк двух пайпов (stdout + stderr),
        // как при `stderr=STDOUT` в Python.
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let log_out = log_cb.clone();
        let lan_out = lan_port_cb.clone();
        let game_log_out = game_log.clone();
        let game_log_err = game_log.clone();
        let read_out = tokio::task::spawn_blocking(move || {
            if let Some(out) = stdout {
                // Дублируем вывод игры в файл — диагностика тихих крашей JVM.
                let mut file = game_log_out
                    .as_ref()
                    .and_then(|p| fs::OpenOptions::new().append(true).create(true).open(p).ok());
                let reader = BufReader::new(out);
                for line in reader.lines() {
                    match line {
                        Ok(l) => {
                            feed_line(l.as_str(), log_out.as_ref(), lan_out.as_ref());
                            if let Some(f) = file.as_mut() {
                                let _ = writeln!(f, "{l}");
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        });
        let read_err = tokio::task::spawn_blocking(move || {
            if let Some(err) = stderr {
                let mut file = game_log_err
                    .as_ref()
                    .and_then(|p| fs::OpenOptions::new().append(true).create(true).open(p).ok());
                let reader = BufReader::new(err);
                for line in reader.lines() {
                    match line {
                        Ok(l) => {
                            feed_line(l.as_str(), log_cb.as_ref(), lan_port_cb.as_ref());
                            if let Some(f) = file.as_mut() {
                                let _ = writeln!(f, "{l}");
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        });
        let _ = futures_util::try_join!(read_out, read_err);
        // Пайпы закрыты — процесс завершился; берём реальный код возврата.
        let code = tokio::task::spawn_blocking(move || child.wait())
            .await
            .ok()
            .and_then(|r| r.ok())
            .and_then(|s| s.code())
            .unwrap_or(-1);
        exit_code.store(code, Ordering::SeqCst);
        if let Some(p) = game_log {
            if let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(p) {
                let _ = writeln!(f, "[launcher] game exited with code {code}");
            }
        }
        if let Some(cb) = on_exit_cb {
            cb(code);
        }
    })
}

/// Обработка одной строки вывода игры: `log_cb` + детект LAN-порта.
fn feed_line(line: &str, log_cb: Option<&LogCb>, lan_port_cb: Option<&LanPortCb>) {
    let clean = line.trim_end_matches(['\r', '\n']);
    if let Some(cb) = log_cb {
        cb(clean);
    }
    if let Some(port) = parse_lan_port_from_line(clean) {
        if let Some(cb) = lan_port_cb {
            cb(port);
        }
    }
}

/// Принудительно завершает игровой процесс по PID (аналог
/// `Popen.terminate()`: на Windows — `TerminateProcess`).
pub fn terminate_game(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, TerminateProcess, PROCESS_TERMINATE,
        };
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if handle.is_null() {
                return false;
            }
            let ok = TerminateProcess(handle, 1) != 0;
            CloseHandle(handle);
            ok
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Параметры [`prepare_modpack`] — подготовительной фазы перед запуском.
pub struct PrepareOpts {
    pub pack_id: String,
    /// Путь к Java из настроек (пустая строка — авто-скачивание).
    pub java_override: String,
    /// Офлайн-режим: authlib-injector не нужен.
    pub offline_mode: bool,
}

/// Результат полной [`prepare_modpack`]: всё необходимое для старта
/// игрового процесса.
pub struct PrepareResult {
    /// Блок `modpack` из манифеста.
    pub pack: Value,
    /// Каталог инстанса.
    pub instance_dir: PathBuf,
    /// Сколько файлов скачано.
    pub downloaded_count: usize,
    /// Всего файлов в манифесте.
    pub total_files: usize,
    /// Версия Minecraft из манифеста.
    pub mc_version: String,
    /// Id установленной версии (vanilla или с загрузчиком).
    pub version_id: String,
    /// Путь к Java.
    pub java_path: PathBuf,
    /// Путь к authlib-injector (`None` в офлайн-режиме).
    pub authlib_jar: Option<PathBuf>,
}

/// Полная подготовка modpack'а к запуску без старта процесса:
/// `sync_modpack` → `ensure_java` → `ensure_authlib_injector` →
/// `ensure_lan_mod` → `install_minecraft_and_loader`.
///
/// Глобальная шкала прогресса: файлы сборки 0–55%, Java 56–62%,
/// authlib 62–64%, LAN-мод 64–65%, Minecraft/загрузчик/ассеты 65–92%.
/// Используется и эндпоинтом `/sync` (кнопка «Установить» — сразу
/// грузит всё, чтобы «Играть» стартовал без дозагрузок), и
/// [`launch_modpack`].
pub async fn prepare_modpack(
    api: &StellariaApiClient,
    opts: PrepareOpts,
    progress: Option<ProgressCb>,
) -> Result<PrepareResult> {
    let sync = sync_modpack(api, &opts.pack_id, progress.clone()).await?;
    let pack = sync.pack.clone();
    let instance_dir = sync.instance_dir;

    let mc_version = pack
        .get("mc_version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::msg("Манифест: modpack.mc_version отсутствует".to_string()))?
        .to_string();
    let loader = pack
        .get("loader")
        .and_then(|v| v.as_str())
        .unwrap_or("vanilla")
        .to_string();
    let loader_version = pack
        .get("loader_version")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let lan_mod = pack
        .get("lan_mod")
        .and_then(|v| v.as_str())
        .unwrap_or("e4mc")
        .to_string();

    // Java (блокирующий download — через spawn_blocking).
    let mc_for_java = mc_version.clone();
    let override_for_java = opts.java_override.clone();
    let progress_java = progress.clone();
    let java_path = tokio::task::spawn_blocking(move || {
        let cb = move |msg: &str, pct: u64| {
            if let Some(c) = &progress_java {
                // Фаза Java в глобальной шкале 56–62%.
                c(msg, 56 + pct.min(100) * 6 / 100);
            }
        };
        crate::java_manager::ensure_java(&mc_for_java, &override_for_java, Some(cb))
    })
    .await
    .map_err(|e| Error::msg(format!("spawn_blocking: {e}")))??;

    let authlib_jar = if opts.offline_mode {
        None
    } else {
        // Фаза authlib в глобальной шкале 62–64%.
        let p_auth = progress.clone();
        let auth_progress: ProgressCb = Arc::new(move |msg: &str, pct: u64| {
            if let Some(p) = &p_auth {
                p(msg, 62 + pct.min(100) * 2 / 100);
            }
        });
        Some(ensure_authlib_injector(Some(auth_progress)).await?)
    };

    // LAN-мод (блокирующий Modrinth-запрос).
    let dir_lan = instance_dir.clone();
    let mc_lan = mc_version.clone();
    let loader_lan = loader.clone();
    let lan_lan = lan_mod.clone();
    let progress_lan = progress.clone();
    tokio::task::spawn_blocking(move || {
        ensure_lan_mod_sync(&dir_lan, &mc_lan, &loader_lan, &lan_lan, &progress_lan)
    })
    .await
    .map_err(|e| Error::msg(format!("spawn_blocking: {e}")))?;

    let version_id = install_minecraft_and_loader(
        &instance_dir,
        &mc_version,
        &loader,
        &loader_version,
        java_path.clone(),
        progress.clone(),
    )
    .await?;

    Ok(PrepareResult {
        pack,
        instance_dir,
        downloaded_count: sync.downloaded_count,
        total_files: sync.total_files,
        mc_version,
        version_id,
        java_path,
        authlib_jar,
    })
}

/// Полный цикл запуска modpack'а (зеркало `launch_modpack`).
///
/// [`prepare_modpack`] (файлы → Java → authlib → LAN-мод → Minecraft с
/// загрузчиком и ассетами) → запуск процесса с `CREATE_NO_WINDOW`;
/// stdout играется построчно в `spawn_blocking` (зеркало `_watch_output`):
/// каждая строка уходит в `log_cb`, при обнаружении LAN-порта — в
/// `lan_port_cb`, по завершении процесса — `on_exit_cb`.
pub async fn launch_modpack(
    api: &StellariaApiClient,
    opts: LaunchOpts,
    progress: Option<ProgressCb>,
    log_cb: Option<LogCb>,
    lan_port_cb: Option<LanPortCb>,
    on_exit_cb: Option<OnExitCb>,
) -> Result<LaunchResult> {
    let offline_mode = opts.yggdrasil_url.trim().eq_ignore_ascii_case("offline");
    let prepared = prepare_modpack(
        api,
        PrepareOpts {
            pack_id: opts.pack_id.clone(),
            java_override: opts.java_override.clone(),
            offline_mode,
        },
        progress.clone(),
    )
    .await?;

    let pack = prepared.pack;
    let instance_dir = prepared.instance_dir;
    let mc_version = prepared.mc_version;
    let java_path = prepared.java_path;
    let authlib_jar = prepared.authlib_jar;
    let version_id = prepared.version_id;

    let pack_name = pack.get("name").and_then(|v| v.as_str()).unwrap_or("");
    report(
        &progress,
        &format!("Запуск Minecraft ({pack_name})..."),
        98,
    );

    let effective_ram = if opts.ram_mb > 0 {
        opts.ram_mb
    } else {
        pack.get("recommended_ram_mb")
            .and_then(|v| v.as_i64())
            .unwrap_or(4096)
    };
    let cmd = build_launch_command(&LaunchCommandOpts {
        version_id,
        instance_dir: instance_dir.clone(),
        mc_version: mc_version.clone(),
        java_path: java_path.clone(),
        authlib_jar,
        server_url: opts.server_url.clone(),
        yggdrasil_url: opts.yggdrasil_url.clone(),
        username: opts.username.clone(),
        user_uuid: opts.user_uuid.clone(),
        access_token: opts.access_token.clone(),
        ram_mb: effective_ram,
        extra_jvm_args: opts.extra_jvm_args.clone(),
        quick_join_address: opts.quick_join_address.clone(),
    })?;

    // Персистим вывод игры в `logs/game_output.log` инстанса: полная командная
    // строка + stdout/stderr + код возврата (диагностика тихих крашей JVM).
    let game_log_path = instance_dir.join("logs").join("game_output.log");
    if let Some(parent) = game_log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::File::create(&game_log_path) {
        let _ = writeln!(f, "=== launch command ===");
        let quoted: Vec<String> = cmd.iter().map(|a| format!("\"{a}\"")).collect();
        let _ = writeln!(f, "{}", quoted.join(" "));
    }

    let mut proc = Command::new(&cmd[0]);
    proc.args(&cmd[1..])
        .current_dir(&instance_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut proc);
    let child = proc
        .spawn()
        .map_err(|e| Error::msg(format!("Не удалось запустить игру: {e}")))?;

    report(&progress, "Игра запущена!", 100);

    // Зеркало `_watch_output`: watcher владеет `Child`, вычитывает пайпы
    // stdout/stderr, затем `wait()` и пишет реальный код возврата в общий
    // [`LaunchResult::exit_code`] перед вызовом `on_exit_cb`.
    let pid = child.id();
    let exit_code = Arc::new(AtomicI32::new(GAME_RUNNING));
    let watcher = spawn_output_watcher(
        child,
        log_cb,
        lan_port_cb,
        on_exit_cb,
        exit_code.clone(),
        Some(game_log_path),
    );

    Ok(LaunchResult {
        pid,
        pack,
        exit_code,
        watcher,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Watcher обязан сообщить реальный код возврата процесса (ранее
    /// передавался `-1`, так как watcher не владел `Child`).
    #[cfg(windows)]
    #[tokio::test]
    async fn watcher_reports_real_exit_code() {
        let child = Command::new("cmd")
            .args(["/C", "echo hello-from-test & exit 3"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn cmd");

        let exit_code = Arc::new(AtomicI32::new(GAME_RUNNING));
        let got = Arc::new(std::sync::Mutex::new(Vec::new()));
        let got_cb = got.clone();
        let exit_cb = exit_code.clone();
        let watcher = spawn_output_watcher(
            child,
            Some(Arc::new(move |line: &str| {
                got_cb.lock().unwrap().push(line.to_string());
            })),
            None,
            Some(Arc::new(move |_code: i32| {
                // On-exit колбэк срабатывает после записи кода в exit_code.
                assert_ne!(exit_cb.load(Ordering::SeqCst), GAME_RUNNING);
            })),
            exit_code.clone(),
            None,
        );

        let code = wait_for_exit(watcher, exit_code.clone()).await;
        assert_eq!(code, 3);
        assert_eq!(exit_code.load(Ordering::SeqCst), 3);
        let lines = got.lock().unwrap().clone();
        assert!(
            lines
                .iter()
                .any(|l| l.trim_end_matches('\r').trim_end() == "hello-from-test"),
            "ожидалась строка вывода, lines: {lines:?}"
        );
    }

    #[test]
    fn is_mc_120_or_newer_basics() {
        assert!(is_mc_120_or_newer("1.20"));
        assert!(is_mc_120_or_newer("1.21.4"));
        assert!(is_mc_120_or_newer("1.20.1"));
        assert!(!is_mc_120_or_newer("1.19.4"));
        assert!(!is_mc_120_or_newer("1.16.5"));
        // Не-парсимая версия (нет "1.") — как в Python: true.
        assert!(is_mc_120_or_newer("snapshot"));
    }

    #[test]
    fn shlex_split_basics() {
        assert!(shlex_split("").is_empty());
        assert_eq!(
            shlex_split("-Xmx4G -XX:+UseG1GC"),
            vec!["-Xmx4G".to_string(), "-XX:+UseG1GC".to_string()]
        );
        // Двойные кавычки снимаются, содержимое сохраняется.
        assert_eq!(
            shlex_split(r#"-Dfoo="bar baz""#),
            vec!["-Dfoo=bar baz".to_string()]
        );
        // Одиночные кавычки.
        assert_eq!(shlex_split("'a b'"), vec!["a b".to_string()]);
        // Лишние пробелы игнорируются.
        assert_eq!(shlex_split("  a    b  "), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn safe_instance_path_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();

        // Обычный путь — ок.
        let ok = safe_instance_path(base, "mods/optifine.jar").unwrap();
        assert!(ok.ends_with("optifine.jar"));

        // Выход за пределы — ошибка.
        assert!(safe_instance_path(base, "../evil.txt").is_err());
        assert!(safe_instance_path(base, "mods/../../evil.txt").is_err());
        // Пустой путь — ошибка.
        assert!(safe_instance_path(base, "").is_err());
        assert!(safe_instance_path(base, "   ").is_err());
    }

    #[test]
    fn file_matches_entry_by_size_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.jar");
        std::fs::write(&path, b"hello").unwrap();

        // По размеру.
        assert!(file_matches_entry(
            &path,
            &json!({"size": 5})
        ));
        assert!(!file_matches_entry(
            &path,
            &json!({"size": 6})
        ));
        // Отсутствующий файл.
        assert!(!file_matches_entry(
            &dir.path().join("nope.jar"),
            &json!({"size": 5})
        ));
        // По sha256 ("hello" -> 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824).
        assert!(file_matches_entry(
            &path,
            &json!({"sha256": "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"})
        ));
        assert!(!file_matches_entry(
            &path,
            &json!({"sha256": "0000"})
        ));
    }
}


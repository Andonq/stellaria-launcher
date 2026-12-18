//! Логика автообновления StellariaLoader:
//! проверка последнего релиза на GitHub, скачивание `StellariaLauncher-win64.zip`,
//! проверка SHA-256 и установка в `%LOCALAPPDATA%\Programs\Stellaria` (как стандартные
//! пользовательские программы Windows без упаковки JS-блобов в секцию `.rdata`).

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const DEFAULT_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Andonq/stellaria-launcher/releases/latest";
pub const DEFAULT_DIRECT_DOWNLOAD_URL: &str =
    "https://github.com/Andonq/stellaria-launcher/releases/latest/download/StellariaLauncher-win64.zip";
pub const PACKAGE_ASSET_NAME: &str = "StellariaLauncher-win64.zip";
pub const LAUNCHER_EXE_NAME: &str = "StellariaLauncher.exe";
const OLD_BACKUP_NAME: &str = "StellariaLauncher.old.exe";
const ZIP_PART_NAME: &str = "update.zip.part";
const STATE_FILE_NAME: &str = "loader_state.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoaderState {
    pub tag_name: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: Option<String>,
    /// Текст релиза (changelog) — показывается в экране force update.
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoaderConfig {
    pub install_dir: String,
    /// Выбор пользователя: создавать ярлык на рабочем столе.
    #[serde(default = "default_true")]
    pub desktop_shortcut: bool,
    /// Выбор пользователя: копировать ярлык в папку закреплённых панели задач.
    #[serde(default = "default_true")]
    pub taskbar_shortcut: bool,
}

fn default_true() -> bool {
    true
}

pub fn default_install_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        if !local_app.trim().is_empty() {
            return PathBuf::from(local_app).join("Programs").join("Stellaria");
        }
    }
    dirs::home_dir()
        .map(|h| h.join(".stellaria").join("app"))
        .unwrap_or_else(|| PathBuf::from(".stellaria"))
}

pub fn loader_config_path() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        if !local_app.trim().is_empty() {
            return PathBuf::from(local_app)
                .join("Stellaria")
                .join("loader_config.json");
        }
    }
    dirs::home_dir()
        .map(|h| h.join(".stellaria").join("loader_config.json"))
        .unwrap_or_else(|| PathBuf::from("loader_config.json"))
}

pub fn load_saved_install_dir_from(cfg_path: &Path) -> PathBuf {
    if let Ok(env_dir) = std::env::var("STELLARIA_INSTALL_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(env_dir) = std::env::var("STELLARIA_LAUNCHER_DATA_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(txt) = fs::read_to_string(cfg_path) {
        if let Ok(cfg) = serde_json::from_str::<LoaderConfig>(&txt) {
            let trimmed = cfg.install_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    default_install_dir()
}

pub fn save_install_dir_to(cfg_path: &Path, dir: &Path, desktop: bool, taskbar: bool) -> std::io::Result<()> {
    if let Some(parent) = cfg_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let cfg = LoaderConfig {
        install_dir: dir.display().to_string(),
        desktop_shortcut: desktop,
        taskbar_shortcut: taskbar,
    };
    fs::write(cfg_path, serde_json::to_string_pretty(&cfg).unwrap_or_default())
}

/// Прочитать сохранённый выбор ярлыков (по умолчанию оба включены).
pub fn read_shortcut_opts(cfg_path: &Path) -> (bool, bool) {
    fs::read_to_string(cfg_path)
        .ok()
        .and_then(|t| serde_json::from_str::<LoaderConfig>(&t).ok())
        .map(|c| (c.desktop_shortcut, c.taskbar_shortcut))
        .unwrap_or((true, true))
}

/// Каталог установки лаунчера: сохранённый пользователем путь или `%LOCALAPPDATA%\Programs\Stellaria`.
pub fn get_data_dir() -> PathBuf {
    load_saved_install_dir_from(&loader_config_path())
}

pub fn save_install_dir(dir: &Path, desktop: bool, taskbar: bool) -> std::io::Result<()> {
    save_install_dir_to(&loader_config_path(), dir, desktop, taskbar)
}

pub fn get_install_dir(base_dir: &Path) -> PathBuf {
    let _ = fs::create_dir_all(base_dir);
    let old_exe = base_dir.join(OLD_BACKUP_NAME);
    if old_exe.exists() {
        let _ = fs::remove_file(old_exe);
    }
    base_dir.to_path_buf()
}

/// Остановить запущенный лаунчер перед распаковкой обновления: иначе
/// `StellariaLauncher.exe` держится процессом и обновление превращается в
/// «новый ui + старый exe» (сервер без /api/update/* отвечает HTML с кодом 200).
fn kill_running_launcher() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", "StellariaLauncher.exe"])
            .output();
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Создать ярлык «Stellaria Launcher» на рабочем столе и/или скопировать его
/// в папку закреплённых ярлыков панели задач (`User Pinned\TaskBar`).
/// Примечание: на Windows 11 Microsoft не даёт программно закреплять значки на
/// панели задач, поэтому `.lnk` кладётся в папку закреплённых; если система не
/// подхватит его автоматически, ярлык можно закрепить вручную (ПКМ по значку
/// лаунчера на панели задач → «Закрепить на панели задач»).
pub fn create_shortcuts(exe_path: &Path, desktop: bool, taskbar: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if !desktop && !taskbar {
            return Ok(());
        }
        let exe = exe_path.to_string_lossy().replace('\'', "''");
        let desk_flag = if desktop { "$true" } else { "$false" };
        let task_flag = if taskbar { "$true" } else { "$false" };
        let script = format!(
            "$ErrorActionPreference='Stop';\
$ws=New-Object -ComObject WScript.Shell;\
$exe='{exe}';\
$lnks=@();\
if ({desk_flag}) {{ $lnks += Join-Path ([Environment]::GetFolderPath('Desktop')) 'Stellaria Launcher.lnk' }};\
if ({task_flag}) {{\
$tp=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar';\
if (-not (Test-Path $tp)) {{ New-Item -ItemType Directory -Path $tp -Force | Out-Null }};\
$lnks += Join-Path $tp 'Stellaria Launcher.lnk'\
}};\
foreach ($l in $lnks) {{\
$sc=$ws.CreateShortcut($l);\
$sc.TargetPath=$exe;\
$sc.WorkingDirectory=[IO.Path]::GetDirectoryName($exe);\
$sc.IconLocation=$exe+',0';\
$sc.Description='Stellaria Launcher';\
$sc.Save()\
}}"
        );
        run_powershell_silent(&script)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe_path, desktop, taskbar);
        Ok(())
    }
}

#[cfg(windows)]
fn run_powershell_silent(script: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| format!("не удалось запустить PowerShell: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "PowerShell вернул код {}: {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn read_loader_state(state_path: &Path) -> Option<LoaderState> {
    let txt = fs::read_to_string(state_path).ok()?;
    serde_json::from_str(&txt).ok()
}

pub fn write_loader_state(state_path: &Path, state: &LoaderState) -> std::io::Result<()> {
    if let Some(parent) = state_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state).unwrap_or_default();
    fs::write(state_path, json)
}

pub fn parse_release_json(v: &Value) -> Result<ReleaseInfo, String> {
    let tag_name = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "GitHub API не вернул tag_name".to_string())?
        .to_string();

    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| "В релизе отсутствуют файлы (assets)".to_string())?;

    let asset = assets
        .iter()
        .find(|item| {
            item.get("name")
                .and_then(|n| n.as_str())
                .map(|n| n.eq_ignore_ascii_case(PACKAGE_ASSET_NAME))
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("В релизе {tag_name} не найден архив {PACKAGE_ASSET_NAME}"))?;

    let download_url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "В релизе отсутствует ссылка на скачивание".to_string())?
        .to_string();

    let size = asset.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
    let sha256 = asset
        .get("digest")
        .and_then(|d| d.as_str())
        .and_then(|s| s.trim().strip_prefix("sha256:"))
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));

    let body = v
        .get("body")
        .and_then(|b| b.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    Ok(ReleaseInfo {
        tag_name,
        download_url,
        size,
        sha256,
        body,
    })
}

pub fn is_up_to_date(install_dir: &Path, state_path: &Path, rel: &ReleaseInfo) -> bool {
    let exe_path = install_dir.join(LAUNCHER_EXE_NAME);
    let ui_index = install_dir.join("ui").join("index.html");
    if !exe_path.is_file() || !ui_index.is_file() {
        return false;
    }
    let Some(state) = read_loader_state(state_path) else {
        return false;
    };
    if let Some(expected_sha) = &rel.sha256 {
        if !expected_sha.is_empty() {
            return state.sha256.eq_ignore_ascii_case(expected_sha);
        }
    }
    state.tag_name == rel.tag_name && (rel.size == 0 || state.size == rel.size)
}

fn build_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("StellariaLoader/1.0.3")
        .build()
        .map_err(|e| format!("Ошибка инициализации HTTP-клиента: {e}"))
}

fn fetch_latest_release_via_web_redirect(
    client: &reqwest::blocking::Client,
    api_url: &str,
) -> Option<ReleaseInfo> {
    let owner_repo = api_url
        .strip_prefix("https://api.github.com/repos/")?
        .strip_suffix("/releases/latest")?
        .trim_matches('/');
    if owner_repo.is_empty() {
        return None;
    }
    let web_url = format!("https://github.com/{owner_repo}/releases/latest");
    let resp = client.head(&web_url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let path = resp.url().path();
    let tag_name = path
        .split_once("/releases/tag/")
        .map(|(_, tag)| tag.trim_matches('/'))
        .filter(|s| !s.is_empty())?
        .to_string();
    let download_url = format!(
        "https://github.com/{owner_repo}/releases/download/{tag_name}/{PACKAGE_ASSET_NAME}"
    );
    Some(ReleaseInfo {
        tag_name,
        download_url,
        size: 0,
        sha256: None,
        body: None,
    })
}

pub fn fetch_latest_release(
    client: &reqwest::blocking::Client,
    api_url: &str,
) -> Result<ReleaseInfo, String> {
    let resp = client
        .get(api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Не удалось проверить обновления на GitHub: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        if let Some(rel) = fetch_latest_release_via_web_redirect(client, api_url) {
            return Ok(rel);
        }
        return Err(format!("GitHub API вернул HTTP {}", status.as_u16()));
    }

    let raw: Value = resp
        .json()
        .map_err(|e| format!("Некорректный JSON от GitHub Releases: {e}"))?;
    parse_release_json(&raw)
}

fn safe_rel_path(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(s) => clean.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn replace_file_safely(tmp_src: &Path, dest: &Path) -> Result<(), String> {
    if fs::rename(tmp_src, dest).is_ok() {
        return Ok(());
    }
    if dest.exists() {
        if let Some(parent) = dest.parent() {
            if dest.file_name().and_then(|n| n.to_str()) == Some(LAUNCHER_EXE_NAME) {
                let backup = parent.join(OLD_BACKUP_NAME);
                let _ = fs::remove_file(&backup);
                let _ = fs::rename(dest, &backup);
            } else {
                let _ = fs::remove_file(dest);
            }
        }
    }
    fs::rename(tmp_src, dest).map_err(|e| format!("Не удалось обновить {}: {e}", dest.display()))
}

fn extract_zip_package(zip_path: &Path, install_dir: &Path) -> Result<(), String> {
    let f = fs::File::open(zip_path).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(f).map_err(|e| format!("Повреждённый ZIP-архив обновления: {e}"))?;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Ошибка чтения архива: {e}"))?;
        let raw_name = entry.name().replace('\\', "/");
        let Some(rel) = safe_rel_path(&raw_name) else {
            continue;
        };
        let dest = install_dir.join(&rel);
        if entry.is_dir() || raw_name.ends_with('/') {
            fs::create_dir_all(&dest)
                .map_err(|e| format!("Не удалось создать папку {}: {e}", dest.display()))?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не удалось создать папку {}: {e}", parent.display()))?;
        }
        let tmp_dest = PathBuf::from(format!("{}.tmp", dest.display()));
        {
            let mut out = fs::File::create(&tmp_dest)
                .map_err(|e| format!("Ошибка записи {}: {e}", dest.display()))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Ошибка распаковки {}: {e}", dest.display()))?;
            out.flush()
                .map_err(|e| format!("Ошибка сохранения {}: {e}", dest.display()))?;
        }
        replace_file_safely(&tmp_dest, &dest)?;
    }
    Ok(())
}

pub fn download_and_install_zip<F>(
    client: &reqwest::blocking::Client,
    url: &str,
    expected_size: u64,
    expected_sha256: Option<&str>,
    install_dir: &Path,
    mut progress_cb: F,
) -> Result<(String, u64), String>
where
    F: FnMut(u64, u64),
{
    fs::create_dir_all(install_dir)
        .map_err(|e| format!("Не удалось создать папку установки: {e}"))?;

    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Ошибка загрузки архива: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Сервер загрузки вернул HTTP {}", status.as_u16()));
    }

    let total = if expected_size > 0 {
        expected_size
    } else {
        resp.content_length().unwrap_or(0)
    };

    let part_path = install_dir.join(ZIP_PART_NAME);
    let result = (|| -> Result<(String, u64), String> {
        let mut out = fs::File::create(&part_path)
            .map_err(|e| format!("Не удалось создать временный архив: {e}"))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut downloaded: u64 = 0;

        loop {
            let n = resp
                .read(&mut buf)
                .map_err(|e| format!("Сбой при скачивании обновления: {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
            hasher.update(&buf[..n]);
            downloaded += n as u64;
            progress_cb(downloaded, total);
        }
        out.flush().map_err(|e| format!("Ошибка сброса буфера: {e}"))?;
        drop(out);

        if downloaded == 0 {
            return Err("Скачан пустой архив обновления".to_string());
        }
        if expected_size > 0 && downloaded != expected_size {
            return Err(format!(
                "Размер архива не совпал (ожидалось {expected_size} Б, получено {downloaded} Б)"
            ));
        }

        let actual_sha = hex::encode(hasher.finalize());
        if let Some(exp) = expected_sha256.filter(|s| !s.is_empty()) {
            if !actual_sha.eq_ignore_ascii_case(exp) {
                return Err(format!(
                    "Проверка SHA-256 не пройдена (ожидалось {exp}, получено {actual_sha})"
                ));
            }
        }

        extract_zip_package(&part_path, install_dir)?;
        let exe_path = install_dir.join(LAUNCHER_EXE_NAME);
        if !exe_path.is_file() {
            return Err(format!(
                "В скачанном архиве не найден {LAUNCHER_EXE_NAME}"
            ));
        }
        let _ = fs::remove_file(&part_path);
        Ok((actual_sha, downloaded))
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

pub fn ensure_latest_launcher<F>(
    base_dir: &Path,
    api_url: &str,
    fallback_direct_url: &str,
    mut progress_cb: F,
) -> Result<PathBuf, String>
where
    F: FnMut(&str, u8),
{
    let install_dir = get_install_dir(base_dir);
    let exe_path = install_dir.join(LAUNCHER_EXE_NAME);
    let state_path = install_dir.join(STATE_FILE_NAME);

    progress_cb("Проверка обновлений Stellaria...", 8);
    let meta_client = build_client(15)?;
    let dl_client = build_client(300)?;

    match fetch_latest_release(&meta_client, api_url) {
        Ok(rel) => {
            if is_up_to_date(&install_dir, &state_path, &rel) {
                progress_cb(
                    &format!("Установлена актуальная версия {} · Запуск...", rel.tag_name),
                    100,
                );
                return Ok(exe_path);
            }

            kill_running_launcher();
            progress_cb(&format!("Загрузка обновления {}...", rel.tag_name), 15);
            let tag_label = rel.tag_name.clone();
            let (sha, size) = download_and_install_zip(
                &dl_client,
                &rel.download_url,
                rel.size,
                rel.sha256.as_deref(),
                &install_dir,
                |done, total| {
                    let pct = if total > 0 {
                        (15 + (done * 80 / total)).min(95) as u8
                    } else {
                        50
                    };
                    let mb_done = done as f64 / (1024.0 * 1024.0);
                    let status = if total > 0 {
                        let mb_total = total as f64 / (1024.0 * 1024.0);
                        format!("Скачивание {tag_label}: {mb_done:.1} / {mb_total:.1} МБ")
                    } else {
                        format!("Скачивание {tag_label}: {mb_done:.1} МБ")
                    };
                    progress_cb(&status, pct);
                },
            )?;

            let _ = write_loader_state(
                &state_path,
                &LoaderState {
                    tag_name: rel.tag_name,
                    sha256: sha,
                    size,
                },
            );
            progress_cb("Готово! Запуск Stellaria Launcher...", 100);
            Ok(exe_path)
        }
        Err(api_err) => {
            if exe_path.is_file() && install_dir.join("ui").join("index.html").is_file() {
                progress_cb("Оффлайн-режим: запуск установленного лаунчера...", 100);
                return Ok(exe_path);
            }
            progress_cb("Резервная загрузка с GitHub Releases...", 18);
            kill_running_launcher();
            let (sha, size) = download_and_install_zip(
                &dl_client,
                fallback_direct_url,
                0,
                None,
                &install_dir,
                |done, total| {
                    let pct = if total > 0 {
                        (18 + (done * 77 / total)).min(95) as u8
                    } else {
                        55
                    };
                    let mb_done = done as f64 / (1024.0 * 1024.0);
                    progress_cb(&format!("Загрузка лаунчера: {mb_done:.1} МБ"), pct);
                },
            )
            .map_err(|dl_err| format!("{api_err}; резервная загрузка не удалась: {dl_err}"))?;

            let _ = write_loader_state(
                &state_path,
                &LoaderState {
                    tag_name: "latest".to_string(),
                    sha256: sha,
                    size,
                },
            );
            progress_cb("Готово! Запуск Stellaria Launcher...", 100);
            Ok(exe_path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use zip::write::SimpleFileOptions;

    struct MockRelease {
        tag: String,
        zip_bytes: Vec<u8>,
    }

    fn make_mock_zip(exe_bytes: &[u8], html_bytes: &[u8]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zw.start_file("StellariaLauncher.exe", opts).unwrap();
            zw.write_all(exe_bytes).unwrap();
            zw.start_file("ui/index.html", opts).unwrap();
            zw.write_all(html_bytes).unwrap();
            zw.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn spawn_mock_github(state: Arc<Mutex<MockRelease>>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let dl_hits = hits.clone();

        std::thread::spawn(move || {
            for stream_res in listener.incoming() {
                let Ok(mut stream) = stream_res else {
                    break;
                };
                let state = state.clone();
                let dl_hits = dl_hits.clone();
                std::thread::spawn(move || {
                    let mut req_buf = [0u8; 4096];
                    let n = stream.read(&mut req_buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&req_buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");

                    let snap = state.lock().unwrap();
                    let cur_tag = snap.tag.clone();
                    let cur_body = snap.zip_bytes.clone();
                    drop(snap);

                    if cur_tag == "ERROR" {
                        let msg = b"{\"message\":\"rate limited\"}";
                        let hdr = format!(
                            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            msg.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(msg);
                        return;
                    }

                    if path == "/releases/latest" {
                        let sha = hex::encode(Sha256::digest(&cur_body));
                        let json_body = serde_json::json!({
                            "tag_name": cur_tag,
                            "assets": [{
                                "name": "StellariaLauncher-win64.zip",
                                "size": cur_body.len(),
                                "digest": format!("sha256:{sha}"),
                                "browser_download_url": format!("http://{addr}/download/{cur_tag}")
                            }]
                        })
                        .to_string();
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            json_body.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(json_body.as_bytes());
                    } else if path.starts_with("/download/") {
                        dl_hits.fetch_add(1, Ordering::SeqCst);
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            cur_body.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(&cur_body);
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                });
            }
        });

        (format!("http://{addr}"), hits)
    }

    #[test]
    fn loader_extracts_zip_skips_when_current_updates_and_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let install_dir = tmp.path();

        let state = Arc::new(Mutex::new(MockRelease {
            tag: "v1.0.3".to_string(),
            zip_bytes: make_mock_zip(b"EXE-V1.0.3", b"<html>v1.0.3</html>"),
        }));
        let (base_url, dl_hits) = spawn_mock_github(state.clone());
        let api_url = format!("{base_url}/releases/latest");
        let direct_url = format!("{base_url}/download/direct");

        let mut last_pct = 0u8;
        let exe1 = ensure_latest_launcher(install_dir, &api_url, &direct_url, |_, pct| {
            last_pct = pct;
        })
        .unwrap();
        assert_eq!(last_pct, 100);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 1);
        assert_eq!(fs::read(&exe1).unwrap(), b"EXE-V1.0.3");
        assert_eq!(
            fs::read(install_dir.join("ui").join("index.html")).unwrap(),
            b"<html>v1.0.3</html>"
        );

        let exe2 = ensure_latest_launcher(install_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(exe2, exe1);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 1);

        {
            let mut s = state.lock().unwrap();
            s.tag = "v1.0.4".to_string();
            s.zip_bytes = make_mock_zip(b"EXE-V1.0.4", b"<html>v1.0.4</html>");
        }
        let exe3 = ensure_latest_launcher(install_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(dl_hits.load(Ordering::SeqCst), 2);
        assert_eq!(fs::read(&exe3).unwrap(), b"EXE-V1.0.4");
        assert_eq!(
            fs::read(install_dir.join("ui").join("index.html")).unwrap(),
            b"<html>v1.0.4</html>"
        );

        {
            let mut s = state.lock().unwrap();
            s.tag = "ERROR".to_string();
        }
        let exe4 = ensure_latest_launcher(install_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(exe4, exe3);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn save_and_load_install_dir_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("loader_config.json");
        let chosen = tmp.path().join("Games").join("StellariaCustom");
        save_install_dir_to(&cfg_path, &chosen, true, true).unwrap();
        let loaded = load_saved_install_dir_from(&cfg_path);
        assert_eq!(loaded, chosen);
    }
}

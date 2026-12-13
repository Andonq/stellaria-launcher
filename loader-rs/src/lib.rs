//! Логика автообновления StellariaLoader:
//! проверка последнего релиза на GitHub, проверка SHA-256 / версии,
//! потоковая докачка с прогрессом и безопасная замена `StellariaLauncher.exe`.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const DEFAULT_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Andonq/stellaria-launcher/releases/latest";
pub const DEFAULT_DIRECT_DOWNLOAD_URL: &str =
    "https://github.com/Andonq/stellaria-launcher/releases/latest/download/StellariaLauncher.exe";
pub const LAUNCHER_ASSET_NAME: &str = "StellariaLauncher.exe";
const OLD_BACKUP_NAME: &str = "StellariaLauncher.old.exe";
const PART_SUFFIX: &str = ".part";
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
}

pub fn get_data_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("STELLARIA_LAUNCHER_DATA_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(env_dir) = std::env::var("STELLARIA_DATA_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("Stellaria");
    }
    dirs::home_dir()
        .map(|h| h.join(".stellaria"))
        .unwrap_or_else(|| PathBuf::from(".stellaria"))
}

pub fn get_bin_dir(data_dir: &Path) -> PathBuf {
    let bin = data_dir.join("bin");
    let _ = fs::create_dir_all(&bin);
    let old_exe = bin.join(OLD_BACKUP_NAME);
    if old_exe.exists() {
        let _ = fs::remove_file(old_exe);
    }
    bin
}

pub fn compute_file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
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
                .map(|n| n.eq_ignore_ascii_case(LAUNCHER_ASSET_NAME))
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("В релизе {tag_name} не найден файл {LAUNCHER_ASSET_NAME}"))?;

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

    Ok(ReleaseInfo {
        tag_name,
        download_url,
        size,
        sha256,
    })
}

pub fn is_up_to_date(exe_path: &Path, state_path: &Path, rel: &ReleaseInfo) -> bool {
    if !exe_path.is_file() {
        return false;
    }
    if let Some(expected_sha) = &rel.sha256 {
        if !expected_sha.is_empty() {
            return compute_file_sha256(exe_path)
                .map(|actual| actual.eq_ignore_ascii_case(expected_sha))
                .unwrap_or(false);
        }
    }
    let Some(state) = read_loader_state(state_path) else {
        return false;
    };
    if state.tag_name != rel.tag_name {
        return false;
    }
    if rel.size > 0 {
        let len = exe_path.metadata().map(|m| m.len()).unwrap_or(0);
        return len == rel.size;
    }
    true
}

fn build_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("StellariaLoader/1.0")
        .build()
        .map_err(|e| format!("Ошибка инициализации HTTP-клиента: {e}"))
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
        return Err(format!("GitHub API вернул HTTP {}", status.as_u16()));
    }

    let raw: Value = resp
        .json()
        .map_err(|e| format!("Некорректный JSON от GitHub Releases: {e}"))?;
    parse_release_json(&raw)
}

pub fn download_with_progress<F>(
    client: &reqwest::blocking::Client,
    url: &str,
    expected_size: u64,
    expected_sha256: Option<&str>,
    dest_exe: &Path,
    mut progress_cb: F,
) -> Result<(String, u64), String>
where
    F: FnMut(u64, u64),
{
    if let Some(parent) = dest_exe.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Не удалось создать папку bin: {e}"))?;
    }

    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Ошибка загрузки лаунчера: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!(
            "Сервер загрузки вернул HTTP {}",
            status.as_u16()
        ));
    }

    let total = if expected_size > 0 {
        expected_size
    } else {
        resp.content_length().unwrap_or(0)
    };

    let part_path = PathBuf::from(format!("{}{}", dest_exe.display(), PART_SUFFIX));
    let result = (|| -> Result<(String, u64), String> {
        let mut out = fs::File::create(&part_path)
            .map_err(|e| format!("Не удалось создать временный файл обновления: {e}"))?;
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
        out.flush()
            .map_err(|e| format!("Ошибка сброса буфера файла: {e}"))?;
        drop(out);

        if downloaded == 0 {
            return Err("Скачан пустой файл обновления".to_string());
        }
        if expected_size > 0 && downloaded != expected_size {
            return Err(format!(
                "Размер файла не совпал (ожидалось {expected_size} Б, получено {downloaded} Б)"
            ));
        }

        let actual_sha = hex::encode(hasher.finalize());
        if let Some(exp) = expected_sha256.filter(|s| !s.is_empty()) {
            if !actual_sha.eq_ignore_ascii_case(exp) {
                return Err(format!(
                    "Проверка целостности SHA-256 не пройдена (ожидалось {exp}, получено {actual_sha})"
                ));
            }
        }

        if let Err(_rename_err) = fs::rename(&part_path, dest_exe) {
            // На Windows работающий exe нельзя перезаписать напрямую, но можно переименовать в .old
            if let Some(parent) = dest_exe.parent() {
                let backup = parent.join(OLD_BACKUP_NAME);
                let _ = fs::remove_file(&backup);
                let _ = fs::rename(dest_exe, &backup);
            }
            fs::rename(&part_path, dest_exe)
                .map_err(|e| format!("Не удалось заменить файл лаунчера: {e}"))?;
        }

        Ok((actual_sha, downloaded))
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

pub fn ensure_latest_launcher<F>(
    data_dir: &Path,
    api_url: &str,
    fallback_direct_url: &str,
    mut progress_cb: F,
) -> Result<PathBuf, String>
where
    F: FnMut(&str, u8),
{
    let bin_dir = get_bin_dir(data_dir);
    let exe_path = bin_dir.join(LAUNCHER_ASSET_NAME);
    let state_path = bin_dir.join(STATE_FILE_NAME);

    progress_cb("Проверка обновлений Stellaria...", 8);
    let meta_client = build_client(15)?;
    let dl_client = build_client(300)?;

    match fetch_latest_release(&meta_client, api_url) {
        Ok(rel) => {
            if is_up_to_date(&exe_path, &state_path, &rel) {
                progress_cb(
                    &format!("Установлена актуальная версия {} · Запуск...", rel.tag_name),
                    100,
                );
                return Ok(exe_path);
            }

            progress_cb(&format!("Загрузка обновления {}...", rel.tag_name), 15);
            let tag_label = rel.tag_name.clone();
            let (sha, size) = download_with_progress(
                &dl_client,
                &rel.download_url,
                rel.size,
                rel.sha256.as_deref(),
                &exe_path,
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
            if exe_path.is_file() {
                progress_cb("Оффлайн-режим: запуск установленного лаунчера...", 100);
                return Ok(exe_path);
            }
            progress_cb("Резервная загрузка последней версии с GitHub...", 18);
            let (sha, size) = download_with_progress(
                &dl_client,
                fallback_direct_url,
                0,
                None,
                &exe_path,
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
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    struct MockRelease {
        tag: String,
        body: Vec<u8>,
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
                    let cur_body = snap.body.clone();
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
                                "name": "StellariaLauncher.exe",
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
                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            cur_body.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(&cur_body);
                    } else {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                });
            }
        });

        (format!("http://{addr}"), hits)
    }

    #[test]
    fn loader_installs_skips_when_current_updates_and_supports_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        let state = Arc::new(Mutex::new(MockRelease {
            tag: "v1.0.2".to_string(),
            body: b"MOCK-STELLARIA-EXE-V1.0.2-PAYLOAD".to_vec(),
        }));
        let (base_url, dl_hits) = spawn_mock_github(state.clone());
        let api_url = format!("{base_url}/releases/latest");
        let direct_url = format!("{base_url}/download/direct");

        // 1. Fresh install downloads v1.0.2
        let mut last_pct = 0u8;
        let exe1 = ensure_latest_launcher(data_dir, &api_url, &direct_url, |_, pct| {
            last_pct = pct;
        })
        .unwrap();
        assert_eq!(last_pct, 100);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 1);
        assert_eq!(
            fs::read(&exe1).unwrap(),
            b"MOCK-STELLARIA-EXE-V1.0.2-PAYLOAD"
        );

        // 2. Second launch skips download when SHA-256 matches
        let exe2 = ensure_latest_launcher(data_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(exe2, exe1);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 1);

        // 3. New release v1.0.3 triggers download and atomic replacement
        {
            let mut s = state.lock().unwrap();
            s.tag = "v1.0.3".to_string();
            s.body = b"MOCK-STELLARIA-EXE-V1.0.3-UPDATED-PAYLOAD".to_vec();
        }
        let exe3 = ensure_latest_launcher(data_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(dl_hits.load(Ordering::SeqCst), 2);
        assert_eq!(
            fs::read(&exe3).unwrap(),
            b"MOCK-STELLARIA-EXE-V1.0.3-UPDATED-PAYLOAD"
        );

        // 4. Offline / 503 API falls back cleanly to cached executable
        {
            let mut s = state.lock().unwrap();
            s.tag = "ERROR".to_string();
        }
        let exe4 = ensure_latest_launcher(data_dir, &api_url, &direct_url, |_, _| {}).unwrap();
        assert_eq!(exe4, exe3);
        assert_eq!(dl_hits.load(Ordering::SeqCst), 2);
    }
}

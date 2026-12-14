//! Автообновление лаунчера внутри него же (force update).
//!
//! Модель — тот же GitHub Releases, что и у `StellariaLoader`:
//! 1. `/api/update/check` — последний релиз vs [`CURRENT_VERSION`];
//! 2. `/api/update/download` — скачивание `StellariaLauncher-win64.zip`
//!    в каталог исполняемого файла лаунчера с проверкой SHA-256 и распаковкой;
//! 3. `/api/update/relaunch` — перезапуск исполняемого файла и выход;
//! 4. `/api/update/events` — SSE-поток событий хода обновления
//!    (`started` / `progress` / `finished` / `failed`) для UI.
//!
//! Тяжёлые блокирующие операции (reqwest::blocking, распаковка) уезжают в
//! отдельные потоки, чтобы не блокировать async-рантайм axum.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::broadcast;

use stellaria_loader::{
    download_and_install_zip, fetch_latest_release, write_loader_state, LoaderState, ReleaseInfo,
    DEFAULT_RELEASES_API_URL,
};

/// Текущая версия лаунчера (из `Cargo.toml`).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Период отправки события `progress` в SSE (throttling, чтобы не flooding-ить).
const PROGRESS_EMIT_INTERVAL_MS: u64 = 120;

/// Событие хода обновления для UI (серилиализуется как `{ "type": ..., ... }`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UpdateEvent {
    Started { total: u64 },
    Progress { downloaded: u64, total: u64 },
    Finished,
    Failed { message: String },
}

/// Ответ `/api/update/check`.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub up_to_date: bool,
    pub latest: Option<LatestInfo>,
    pub error: Option<String>,
}

/// Краткая информация о последнем релизе для UI.
#[derive(Debug, Clone, Serialize)]
pub struct LatestInfo {
    pub version: String,
    pub body: Option<String>,
    pub size: u64,
}

static EVENTS_TX: OnceLock<broadcast::Sender<UpdateEvent>> = OnceLock::new();
/// Последний успешно проверенный релиз (для `/update/download`).
static LATEST_CACHE: Mutex<Option<ReleaseInfo>> = Mutex::new(None);

fn events_tx() -> &'static broadcast::Sender<UpdateEvent> {
    EVENTS_TX.get_or_init(|| broadcast::channel(256).0)
}

/// Подписаться на события обновления (для SSE-хендлера).
pub fn subscribe() -> broadcast::Receiver<UpdateEvent> {
    events_tx().subscribe()
}

fn emit(event: UpdateEvent) {
    // Ошибка отправки допустима: подписчиков может не быть.
    let _ = events_tx().send(event);
}

/// Разобрать тег версии (`v1.2.3` / `1.2.3`) в числовой вектор для сравнения.
pub fn parse_version(tag: &str) -> Vec<u64> {
    tag.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        // Сегменты без ведущих цифр ("beta", "rc1") отбрасываем: "1.2.3-beta" → [1, 2, 3].
        .filter(|part| part.starts_with(|c: char| c.is_ascii_digit()))
        .map(|part| {
            part.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

/// `true`, если тег `latest_tag` строго новее версии `current`.
pub fn is_newer(latest_tag: &str, current: &str) -> bool {
    let latest = parse_version(latest_tag);
    let current = parse_version(current);
    if latest.is_empty() || current.is_empty() {
        return false;
    }
    for i in 0..latest.len().max(current.len()) {
        let a = latest.get(i).copied().unwrap_or(0);
        let b = current.get(i).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

/// Проверить обновления: последний релиз GitHub vs [`CURRENT_VERSION`].
pub async fn check_update() -> UpdateCheckResult {
    let api_url = DEFAULT_RELEASES_API_URL.to_string();
    let fetch_res = tokio::task::spawn_blocking(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("StellariaLauncher/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("HTTP-клиент: {e}"))?;
        fetch_latest_release(&client, &api_url)
    })
    .await;

    let release = match fetch_res {
        Ok(Ok(release)) => release,
        Ok(Err(err)) => {
            return UpdateCheckResult {
                current_version: CURRENT_VERSION.to_string(),
                up_to_date: false,
                latest: None,
                error: Some(err),
            };
        }
        Err(e) => {
            return UpdateCheckResult {
                current_version: CURRENT_VERSION.to_string(),
                up_to_date: false,
                latest: None,
                error: Some(format!("Задача проверки обновления: {e}")),
            };
        }
    };

    {
        let mut cache = LATEST_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *cache = Some(release.clone());
    }

    if is_newer(&release.tag_name, CURRENT_VERSION) {
        UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            up_to_date: false,
            latest: Some(LatestInfo {
                version: release.tag_name,
                body: release.body,
                size: release.size,
            }),
            error: None,
        }
    } else {
        UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            up_to_date: true,
            latest: None,
            error: None,
        }
    }
}

/// Каталог установки: папка исполняемого файла лаунчера (там же лежит `ui/`).
fn install_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить папку лаунчера: {e}"))?;
    exe.parent()
        .map(|dir| dir.to_path_buf())
        .ok_or_else(|| "Не удалось определить папку лаунчера".to_string())
}

/// Запустить скачивание/установку последнего проверенного обновления в фоне.
/// События хода — через [`subscribe`] / SSE `/api/update/events`.
pub fn start_download() -> Result<(), String> {
    let release = LATEST_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| {
            "Нет результатов проверки обновления. Повторите проверку.".to_string()
        })?;
    let dir = install_dir()?;

    std::thread::spawn(move || {
        emit(UpdateEvent::Started { total: release.size });
        let client = match reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(300))
            .user_agent(concat!("StellariaLauncher/", env!("CARGO_PKG_VERSION")))
            .build()
        {
            Ok(client) => client,
            Err(e) => {
                emit(UpdateEvent::Failed {
                    message: format!("HTTP-клиент: {e}"),
                });
                return;
            }
        };
        let mut last_emit = Instant::now();
        let result = download_and_install_zip(
            &client,
            &release.download_url,
            release.size,
            release.sha256.as_deref(),
            &dir,
            |done, total| {
                if last_emit.elapsed() >= Duration::from_millis(PROGRESS_EMIT_INTERVAL_MS)
                    || done >= total
                {
                    last_emit = Instant::now();
                    emit(UpdateEvent::Progress {
                        downloaded: done,
                        total,
                    });
                }
            },
        );
        match result {
            Ok((sha256, size)) => {
                // Держим state StellariaLoader актуальным (тот же формат).
                let _ = write_loader_state(
                    &dir.join("loader_state.json"),
                    &LoaderState {
                        tag_name: release.tag_name.clone(),
                        sha256,
                        size,
                    },
                );
                emit(UpdateEvent::Finished);
            }
            Err(message) => emit(UpdateEvent::Failed { message }),
        }
    });

    Ok(())
}

/// Перезапустить исполняемый файл лаунчера и выйти из текущего процесса.
/// Вызывается отложенно (после отправки HTTP-ответа).
pub fn relaunch_and_exit() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_strips_prefix_and_suffixes() {
        assert_eq!(parse_version("v1.2.3"), vec![1, 2, 3]);
        assert_eq!(parse_version("1.2.3-beta"), vec![1, 2, 3]);
        assert_eq!(parse_version("V2.0"), vec![2, 0]);
    }

    #[test]
    fn newer_detection() {
        assert!(is_newer("v1.2.2", "1.2.1"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("v1.2.1", "1.2.1"));
        assert!(!is_newer("v1.2.0", "1.2.1"));
        assert!(!is_newer("bad", "1.2.1"));
    }
}
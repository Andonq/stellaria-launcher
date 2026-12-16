// Mirrors `minecraft_launcher_lib/_helper.py` download logic:
// retry loop, optional SHA1 check, atomic via temp file + rename.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use crate::errors::Result;
use sha1::{Digest, Sha1};

/// Общий blocking-клиент для всех загрузок.
///
/// ВАЖНО: `reqwest::blocking` нельзя вызывать из async-контекста — код,
/// запускающий загрузки, обязан выполняться в отдельном потоке
/// (например, через `tokio::task::spawn_blocking`).
fn blocking_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .user_agent("Stellaria-Launcher (rust)")
            // Защита от «мёртвых» соединений: без этих опций зависший
            // коннект (прокси, VPN, потеря пакета) вешает установку навсегда —
            // прогресс замирает и остаётся только перезапускать лаунчер.
            // `tcp_keepalive` заставляет ядро detect'ить умершее TCP-соединение
            // (keepalive-после-простоя + ретраи), а не ждать вечно; общий
            // `timeout` сознательно не ставим — он ограничил бы и крупные файлы.
            .connect_timeout(Duration::from_secs(15))
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .build()
            .expect("build shared reqwest blocking client")
    })
}

/// Sleep that does not block the async runtime (used inside blocking contexts).
fn retry_sleep(attempt: u32) {
    // Экспоненциальный backoff (0.1, 0.2, 0.4, 0.8 с): при сетевых сбоях
    // мгновенные повторные попытки обычно тоже падают.
    std::thread::sleep(Duration::from_millis(100u64.saturating_mul(1u64 << attempt.min(3))));
}

/// Download `url` to `path`. Mirrors `_helper.download_file`.
///
/// - Retries up to 5 times with a small backoff.
/// - When `sha1` is `Some`, the file content is hashed after download and
///   the download is retried (eventually erroring) if it does not match.
/// - Writes via a temporary `.part` file and renames into place so a failed
///   download never leaves a half-written file at the target path.
pub fn download_file(url: &str, path: &Path, sha1: Option<&str>) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut last_err: Option<crate::errors::StellariaError> = None;
    for attempt in 1u32..=5 {
        match try_download_once(url, path) {
            Ok(()) => {
                // SHA1 verification (best-effort; matches Python behaviour where
                // a mismatch is treated as a failed attempt).
                if let Some(expected) = sha1 {
                    match hash_file_sha1(path) {
                        Ok(actual) if actual == expected => return Ok(()),
                        Ok(actual) => {
                            last_err = Some(crate::errors::StellariaError::Download(format!(
                                "SHA1 mismatch for {}: expected {expected}, got {actual}",
                                path.display()
                            )));
                        }
                        Err(e) => {
                            last_err = Some(e);
                        }
                    }
                } else {
                    return Ok(());
                }
            }
            Err(e) => last_err = Some(e),
        }
        retry_sleep(attempt);
    }

    Err(last_err.unwrap_or_else(|| {
        crate::errors::StellariaError::Download(format!("download failed for {url}"))
    }))
}

fn try_download_once(url: &str, path: &Path) -> Result<()> {
    let resp = blocking_client().get(url).send()?;
    if !resp.status().is_success() {
        return Err(crate::errors::StellariaError::Download(format!(
            "HTTP {} for {url}",
            resp.status()
        )));
    }
    let bytes = resp.bytes()?;

    // Write to a temp file, then rename (atomic-ish on the same volume).
    let tmp = path.with_extension("part");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.flush()?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Compute the SHA1 hex digest of a file (mirrors `_helper._compute_sha1`).
pub fn hash_file_sha1(path: &Path) -> Result<String> {
    let bytes = fs::read(path)?;
    let mut hasher = Sha1::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}
//! Файловые утилиты движка Minecraft.
//!
//! Зеркало приватных хелперов `launcher/mc_engine.py`:
//! `_sha256_file`, `_sha1_file`, `_file_matches_entry`, `_safe_instance_path`
//! и константы `PROTECTED_PLAYER_ROOTS`.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha1::Sha1;
use sha2::{Digest as _, Sha256};

/// Размер блока чтения при хэшировании (зеркало `65536` в Python).
const CHUNK_SIZE: usize = 64 * 1024;

/// Корни инстанса, которые лаунчер никогда не удаляет при синхронизации
/// (зеркало `PROTECTED_PLAYER_ROOTS` в `mc_engine.py`).
pub const PROTECTED_PLAYER_ROOTS: &[&str] =
    &["saves", "options.txt", "servers.dat", "screenshots", "logs"];

/// Контрольные суммы записи файла из манифеста сборки
/// (поля `files` / `external_files` в ответе `get_manifest`).
#[derive(Debug, Clone, Default)]
pub struct FileChecksum {
    pub sha256: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

/// SHA-256 файла потоковым чтением (зеркало `_sha256_file`).
pub fn sha256_file(path: &Path) -> anyhow::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// SHA-1 файла потоковым чтением (зеркало `_sha1_file`).
pub fn sha1_file(path: &Path) -> anyhow::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Проверка соответствия файла записи манифеста (зеркало `_file_matches_entry`).
///
/// Приоритет как в Python: `sha256` → `sha1` → `size`. Файл отсутствует или
/// не является regular-файлом — `false` (ошибки чтения тоже `false`).
pub fn file_matches_entry(path: &Path, entry: &FileChecksum) -> bool {
    if !path.is_file() {
        return false;
    }
    if let Some(expected) = entry.sha256.as_deref().filter(|s| !s.is_empty()) {
        return sha256_file(path).map(|h| h == expected).unwrap_or(false);
    }
    if let Some(expected) = entry.sha1.as_deref().filter(|s| !s.is_empty()) {
        return sha1_file(path).map(|h| h == expected).unwrap_or(false);
    }
    match entry.size {
        Some(size) if size > 0 => path.metadata().map(|m| m.len() == size).unwrap_or(false),
        _ => false,
    }
}

/// Безопасное разрешение относительного пути манифеста внутри инстанса
/// (зеркало `_safe_instance_path`).
///
/// Отклоняет пустые, абсолютные и выходящие за пределы (`..`) пути; финальная
/// цель обязана оставаться внутри `instance_dir` (защита от symlink-выходов).
pub fn safe_instance_path(instance_dir: &Path, rel_path: &str) -> anyhow::Result<PathBuf> {
    let normalized = rel_path.replace('\\', "/");
    let norm = normalized.trim().trim_start_matches('/');
    let pure = Path::new(norm);
    if norm.is_empty() || pure.is_absolute() {
        anyhow::bail!("Unsafe manifest path: {rel_path}");
    }
    for component in pure.components() {
        if !matches!(component, Component::Normal(_) | Component::CurDir) {
            anyhow::bail!("Unsafe manifest path: {rel_path}");
        }
    }
    let base = instance_dir
        .canonicalize()
        .unwrap_or_else(|_| instance_dir.to_path_buf());
    let target = base.join(pure);
    // Если путь существует — проверяем реальное положение после resolve.
    let resolved = target.canonicalize().unwrap_or(target);
    if !resolved.starts_with(&base) {
        anyhow::bail!("Unsafe manifest path: {rel_path}");
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha1_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha1_file(&path).unwrap(),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn file_matches_entry_priorities() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.jar");
        std::fs::write(&path, b"abc").unwrap();

        // sha256 совпадает.
        let entry = FileChecksum {
            sha256: Some(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                    .to_string(),
            ),
            ..Default::default()
        };
        assert!(file_matches_entry(&path, &entry));

        // sha1 как fallback.
        let entry = FileChecksum {
            sha1: Some("a9993e364706816aba3e25717850c26c9cd0d89d".to_string()),
            ..Default::default()
        };
        assert!(file_matches_entry(&path, &entry));

        // size как последний fallback.
        let entry = FileChecksum { size: Some(3), ..Default::default() };
        assert!(file_matches_entry(&path, &entry));

        // Неверный размер / нулевой размер / пустая запись — false.
        let entry = FileChecksum { size: Some(4), ..Default::default() };
        assert!(!file_matches_entry(&path, &entry));
        let entry = FileChecksum { size: Some(0), ..Default::default() };
        assert!(!file_matches_entry(&path, &entry));
        assert!(!file_matches_entry(&path, &FileChecksum::default()));

        // Нет файла — false.
        let missing = dir.path().join("nope.jar");
        let entry = FileChecksum { size: Some(3), ..Default::default() };
        assert!(!file_matches_entry(&missing, &entry));
    }

    #[test]
    fn safe_path_accepts_and_rejects() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();

        // Обычный путь и путь с обратными слешами.
        let p = safe_instance_path(base, "mods/fabric-api.jar").unwrap();
        assert!(p.ends_with(Path::new("mods/fabric-api.jar")));
        let p = safe_instance_path(base, r"config\mod.toml").unwrap();
        assert!(p.ends_with(Path::new("config/mod.toml")));

        // Отклоняются: пустой, абсолютный, `..`, выходящий за пределы.
        assert!(safe_instance_path(base, "").is_err());
        assert!(safe_instance_path(base, "   ").is_err());
        assert!(safe_instance_path(base, "../evil.txt").is_err());
        assert!(safe_instance_path(base, "mods/../../evil.txt").is_err());
        #[cfg(windows)]
        assert!(safe_instance_path(base, r"C:\Windows\evil.txt").is_err());

        // Ведущий `/` отбрасывается (как `lstrip("/")` в Python), поэтому
        // `/etc/passwd` становится безопасным относительным `etc/passwd`
        // внутри инстанса и принимается.
        let p = safe_instance_path(base, "/etc/passwd").unwrap();
        assert!(p.starts_with(base.canonicalize().unwrap_or_else(|_| base.to_path_buf())));
        assert!(p.ends_with(Path::new("etc/passwd")));
        // Ведущие слеши в середине тоже отбрасываются.
        let p = safe_instance_path(base, "//mods/x.jar").unwrap();
        assert!(p.ends_with(Path::new("mods/x.jar")));
    }
}
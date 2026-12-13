//! Менеджер Java-рантаймов (зеркало `launcher/java_manager.py`).
//!
//! Поиск уже установленной Java в `runtimes/java-<major>` и скачивание
//! Temurin JRE с Adoptium API при её отсутствии.
//!
//! ВАЖНО: функции используют `reqwest::blocking` и должны вызываться из
//! отдельного потока (например, `tokio::task::spawn_blocking`), а не из
//! async-контекста напрямую.

use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::config::get_runtimes_dir;
use crate::errors::{Error, Result};

/// Имя бинарника Java для текущей ОС (зеркало проверки `os.name == "nt"`).
fn java_binary_name() -> &'static str {
    if cfg!(windows) {
        "javaw.exe"
    } else {
        "java"
    }
}

/// Требуемая мажорная версия Java (8, 17 или 21) для версии Minecraft
/// (зеркало `required_java_version`).
///
/// - до 1.16 включительно — Java 8;
/// - 1.17 .. 1.20.4 — Java 17;
/// - 1.20.5 и новее (а также всё, что не распознано) — Java 21.
pub fn required_java_version(mc_version: &str) -> u32 {
    let re = regex::Regex::new(r"1\.(\d+)(?:\.(\d+))?").expect("valid regex");
    let Some(caps) = re.captures(mc_version.trim()) else {
        return 21;
    };
    let minor: u32 = caps
        .get(1)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0);
    let patch: u32 = caps
        .get(2)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0);
    if minor <= 16 {
        return 8;
    }
    if minor < 20 || (minor == 20 && patch < 5) {
        return 17;
    }
    21
}

/// Найти бинарник Java внутри каталога рантайма (зеркало `_find_java_binary`):
/// сначала `bin/<exe>` напрямую, иначе обход всего дерева в поисках
/// `<что-то>/bin/<exe>`.
pub fn find_java_binary(runtime_root: &Path) -> Option<PathBuf> {
    let exe_name = java_binary_name();

    let direct = runtime_root.join("bin").join(exe_name);
    if direct.exists() {
        return Some(direct);
    }

    for entry in walkdir::WalkDir::new(runtime_root) {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() || entry.file_name() != OsStr::new(exe_name) {
            continue;
        }
        let in_bin = entry
            .path()
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n == OsStr::new("bin"))
            .unwrap_or(false);
        if in_bin {
            return Some(entry.path().to_path_buf());
        }
    }
    None
}

/// Относительный путь без `..` и абсолютных префиксов (защита от zip-slip).
fn safe_rel_path(name: &str) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for comp in Path::new(name).components() {
        match comp {
            Component::Normal(c) => rel.push(c),
            _ => return None,
        }
    }
    if rel.as_os_str().is_empty() {
        None
    } else {
        Some(rel)
    }
}
/// Гарантировать наличие подходящей Java и вернуть путь к бинарнику
/// (зеркало `ensure_java`).
///
/// Порядок: явный переопределитель -> уже установленный рантайм ->
/// скачивание Temurin JRE с Adoptium API в `runtimes/java-<ver>.zip`,
/// распаковка во временный каталог и «выпрямление» единственного
/// верхнеуровневого каталога архива.
pub fn ensure_java<F>(
    mc_version: &str,
    java_override: &str,
    progress_cb: Option<F>,
) -> Result<PathBuf>
where
    F: Fn(&str, u64),
{
    let report = |msg: &str, pct: u64| {
        if let Some(cb) = &progress_cb {
            cb(msg, pct);
        }
    };

    // 1. Явный переопределитель из конфига.
    if !java_override.is_empty() {
        let p = PathBuf::from(java_override);
        if p.exists() {
            return Ok(p);
        }
    }

    // 2. Уже установленный рантайм.
    let java_ver = required_java_version(mc_version);
    let runtimes = get_runtimes_dir();
    let runtime_dir = runtimes.join(format!("java-{java_ver}"));
    if let Some(existing) = find_java_binary(&runtime_dir) {
        return Ok(existing);
    }

    // 3. Скачивание архива с прогрессом (зеркало `client.stream` + `aiter_bytes`).
    report(
        &format!("Скачивание Java {java_ver} (Adoptium Temurin)..."),
        0,
    );

    let os_name = if cfg!(windows) {
        "windows"
    } else {
        "linux"
    };
    let url = format!(
        "https://api.adoptium.net/v3/binary/latest/{java_ver}/ga/{os_name}/x64/jre/hotspot/normal/eclipse"
    );
    let archive_path = runtimes.join(format!("java-{java_ver}.zip"));

    {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Stellaria-Launcher (rust)")
            .build()
            .map_err(Error::Http)?;
        let resp = client.get(&url).send().map_err(Error::Http)?;
        if !resp.status().is_success() {
            return Err(Error::msg(format!(
                "HTTP {} при скачивании Java {java_ver}",
                resp.status()
            )));
        }
        let total = resp.content_length().unwrap_or(0);
        let mut downloaded: u64 = 0;
        let mut reader = resp;
        let mut file = fs::File::create(&archive_path)?;
        let mut buf = [0u8; 131072];
        loop {
            let read = reader.read(&mut buf).map_err(Error::Io)?;
            if read == 0 {
                break;
            }
            file.write_all(&buf[..read]).map_err(Error::Io)?;
            downloaded += read as u64;
            if total > 0 {
                let pct = downloaded.saturating_mul(90) / total;
                report(
                    &format!("Скачивание Java {java_ver} ({pct}%)..."),
                    pct.min(90),
                );
            }
        }
        file.flush().map_err(Error::Io)?;
    }

    // 4. Распаковка во временный каталог.
    report(&format!("Распаковка Java {java_ver}..."), 92);

    let extract_tmp = runtimes.join(format!("java-{java_ver}-tmp"));
    if extract_tmp.exists() {
        let _ = fs::remove_dir_all(&extract_tmp);
    }
    fs::create_dir_all(&extract_tmp)?;

    {
        let file = fs::File::open(&archive_path)?;
        let mut archive = zip::ZipArchive::new(file).map_err(Error::Zip)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(Error::Zip)?;
            let name = entry.name().to_string();
            if entry.is_dir() {
                continue;
            }
            let Some(rel) = safe_rel_path(&name) else {
                continue;
            };
            let out = extract_tmp.join(rel);
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut dst = fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut dst)?;
        }
    }

    let _ = fs::remove_file(&archive_path);

    // 5. «Выпрямить» единственный верхнеуровневый каталог архива Adoptium.
    let mut children: Vec<PathBuf> = fs::read_dir(&extract_tmp)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    children.sort();

    if runtime_dir.exists() {
        let _ = fs::remove_dir_all(&runtime_dir);
    }
    if children.len() == 1 && children[0].is_dir() {
        fs::rename(&children[0], &runtime_dir)?;
        let _ = fs::remove_dir_all(&extract_tmp);
    } else {
        fs::rename(&extract_tmp, &runtime_dir)?;
    }

    let binary = find_java_binary(&runtime_dir).ok_or_else(|| {
        Error::msg(format!(
            "Не удалось найти {} после распаковки в {}",
            java_binary_name(),
            runtime_dir.display()
        ))
    })?;

    report(&format!("Java {java_ver} готова"), 100);
    Ok(binary)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_java_version_table() {
        assert_eq!(required_java_version("1.0"), 8);
        assert_eq!(required_java_version("1.8"), 8);
        assert_eq!(required_java_version("1.16.5"), 8);
        assert_eq!(required_java_version("1.17"), 17);
        assert_eq!(required_java_version("1.18.2"), 17);
        assert_eq!(required_java_version("1.19.4"), 17);
        assert_eq!(required_java_version("1.20"), 17);
        assert_eq!(required_java_version("1.20.1"), 17);
        assert_eq!(required_java_version("1.20.4"), 17);
        assert_eq!(required_java_version("1.20.5"), 21);
        assert_eq!(required_java_version("1.21"), 21);
        assert_eq!(required_java_version("1.21.4"), 21);
        // Нераспознанный формат (снапшоты/пре-релизы) — newest default.
        assert_eq!(required_java_version("snapshot"), 21);
        assert_eq!(required_java_version("24w01a"), 21);
        assert_eq!(required_java_version("1.21.4-pre1"), 21);
    }

    #[test]
    fn find_java_binary_direct_then_nested() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // Прямой путь `bin/<exe>`.
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(java_binary_name());
        fs::write(&exe, b"").unwrap();
        assert_eq!(find_java_binary(root), Some(exe));

        // Вложенный путь через обход дерева.
        let dir2 = tempfile::tempdir().unwrap();
        let root2 = dir2.path();
        let nested = root2.join("jdk-17").join("bin");
        fs::create_dir_all(&nested).unwrap();
        let exe2 = nested.join(java_binary_name());
        fs::write(&exe2, b"").unwrap();
        // Файл вне `bin/` игнорируется.
        fs::write(root2.join(java_binary_name()), b"").unwrap();
        assert_eq!(find_java_binary(root2), Some(exe2));

        // Пустой каталог — None.
        let dir3 = tempfile::tempdir().unwrap();
        assert_eq!(find_java_binary(dir3.path()), None);
    }

    #[test]
    fn safe_rel_path_rejects_traversal() {
        assert!(safe_rel_path("a/b/c.txt").is_some());
        assert!(safe_rel_path("../evil.txt").is_none());
        assert!(safe_rel_path("a/../../evil.txt").is_none());
        assert!(safe_rel_path("/abs/path").is_none());
    }
}

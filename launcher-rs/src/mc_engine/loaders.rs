//! Установка мод-загрузчиков (порт `minecraft_launcher_lib/mod_loader/*`).
//!
//! Зеркало:
//! - `mod_loader/__init__.py` (обёртка `ModLoader`: списки версий, `install`);
//! - `mod_loader/_fabric_quilt_base.py` + `_fabric.py` + `_quilt.py`;
//! - `mod_loader/_forge.py` (+ `_helper.py`: `parse_maven_metadata`,
//!   `get_library_path`, `get_jar_mainclass`; `install.install_libraries`
//!   для библиотек `install_profile.json`);
//! - `mod_loader/_neoforge.py` (+ `vanilla_launcher.py`:
//!   `do_vanilla_launcher_profiles_exists`,
//!   `create_empty_vanilla_launcher_profiles_file`).
//!
//! ВАЖНО: функции используют `reqwest::blocking` и должны вызываться из
//! отдельного потока (например, `tokio::task::spawn_blocking`).
//!
//! Отличия от Python (задокументированы):
//! - ответы HTTP не кэшируются на час (`get_requests_response_cache`) —
//!   запросы выполняются напрямую;
//! - `parse_maven_metadata` использует группы захвата вместо lookbehind
//!   (crate `regex` не поддерживает lookbehind);
//! - `version.json` записывается через `serde_json::to_string_pretty`
//!   (отступ 2 пробела) вместо `indent=4` — семантика JSON идентична;
//! - дочерние процессы скрываются флагом `CREATE_NO_WINDOW` на Windows
//!   (Python: `STARTUPINFO`/`SW_HIDE`);
//! - прогресс передаётся `Option<Arc<dyn Fn(&str, u64) + Send + Sync>>`
//!   вместо `CallbackDict`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::errors::{Error, Result};
use crate::mc_engine::command::classpath_separator;
use crate::mc_engine::download::download_file;
use crate::mc_engine::install::{install_single_library, maven_name_to_path};

/// Колбэк прогресса установки загрузчика: `(сообщение, процент)`.
pub type LoaderProgress = Arc<dyn Fn(&str, u64) + Send + Sync>;

fn report(progress: &Option<LoaderProgress>, msg: &str, pct: u64) {
    if let Some(cb) = progress {
        cb(msg, pct);
    }
}

/// Путь строкой (для classpath и подстановок).
fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Скрыть окно дочернего процесса (зеркало `SUBPROCESS_STARTUP_INFO`
/// c `SW_HIDE` в Python).
fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW.
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Запустить дочерний процесс с «живым» прогрессом этапа (вместо молчаливого
/// `cmd.output()` и вместо стриминга сырого вывода инсталлятора в UI).
///
/// Сырые строки NeoForge/Forge-инсталлятора больше НЕ показываются в интерфейсе
/// (там имена файлов и служебный лог — пользователь видит только этап и
/// проценты). Вывод по-прежнему копится (до 50 строк) и используется
/// исключительно для диагностики при ненулевом коде возврата.
///
/// Пока процесс работает, тикер плавно двигает процент этапа по
/// асимптотической кривой (`stage_msg`, 0→90%), чтобы полоса прогресса шла
/// ровно, а не зависала на статичном значении.
fn run_checked_streamed(
    cmd: &mut Command,
    command_desc: &str,
    stage_msg: &str,
    progress: &Option<LoaderProgress>,
) -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::sync::atomic::{AtomicBool, Ordering};

    hide_window(cmd);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;

    let child_out = child.stdout.take();
    let child_err = child.stderr.take();

    // Колбэк прогресса переносим в 'static-обёртки для фоновых потоков.
    let progress_cb: Option<LoaderProgress> = progress.as_ref().map(Arc::clone);

    let out_handle = std::thread::spawn(move || {
        let mut lines: Vec<String> = Vec::new();
        if let Some(out) = child_out {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                let trimmed = line.trim();
                if !trimmed.is_empty() && lines.len() < 50 {
                    lines.push(trimmed.to_string());
                }
            }
        }
        lines
    });
    let err_lines = std::thread::spawn(move || {
        let mut lines: Vec<String> = Vec::new();
        if let Some(err) = child_err {
            for line in BufReader::new(err).lines() {
                let Ok(line) = line else { break };
                let trimmed = line.trim();
                if !trimmed.is_empty() && lines.len() < 50 {
                    lines.push(trimmed.to_string());
                }
            }
        }
        lines
    });

    // Тикер: плавный рост процента этапа (асимптота к 90%), пока процесс жив.
    let stop = Arc::new(AtomicBool::new(false));
    let ticker_stop = Arc::clone(&stop);
    let ticker_cb = progress_cb.clone();
    let stage = stage_msg.to_string();
    let ticker = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while !ticker_stop.load(Ordering::Relaxed) {
            let secs = start.elapsed().as_secs_f64();
            let pct = (90.0 * (1.0 - (-secs / 25.0).exp())).round() as u64;
            if let Some(cb) = &ticker_cb {
                cb(&stage, pct);
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    });

    let status = child.wait()?;
    stop.store(true, Ordering::Relaxed);
    let _ = ticker.join();
    let out_lines = out_handle.join().unwrap_or_default();
    let err_join = err_lines.join();

    if !status.success() {
        // Diagnostics: stderr в приоритете, иначе stdout (как в `run_checked`).
        let err_lines = err_join.unwrap_or_default();
        let details = if !err_lines.is_empty() {
            err_lines.join("\n")
        } else if !out_lines.is_empty() {
            out_lines.join("\n")
        } else {
            String::new()
        };
        return Err(Error::Process {
            command: command_desc.to_string(),
            details: if details.is_empty() {
                format!(" (exit code: {:?})", status.code())
            } else {
                format!(": {details}")
            },
        });
    }
    Ok(())
}

/// Список всех ID мод-загрузчиков (зеркало `list_mod_loader()`).
pub fn list_mod_loader() -> Vec<&'static str> {
    // Порядок как в `_MOD_LOADER_LIST`: Forge, Neoforge, Fabric, Quilt.
    vec!["forge", "neoforge", "fabric", "quilt"]
}

/// Человекочитаемое имя загрузчика (зеркало `get_name()`).
pub fn get_loader_name(loader_id: &str) -> Option<&'static str> {
    match loader_id {
        "forge" => Some("Forge"),
        "neoforge" => Some("NeoForge"),
        "fabric" => Some("Fabric"),
        "quilt" => Some("Quilt"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// HTTP-хелперы (замена `get_requests_response_cache` + `requests.get`).
// ---------------------------------------------------------------------------

fn http_get_text(url: &str) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("Stellaria-Launcher (rust)")
        // Тайм-ауты от зависших соединений (см. `download.rs::blocking_client`).
        .connect_timeout(Duration::from_secs(15))
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .build()
        .map_err(Error::Http)?;
    let resp = client.get(url).send().map_err(Error::Http)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::msg(format!("HTTP {status} для {url}")));
    }
    Ok(resp.text()?)
}

fn http_get_json(url: &str) -> Result<Value> {
    let text = http_get_text(url)?;
    serde_json::from_str(&text).map_err(|e| Error::JsonParse(format!("{url}: {e}")))
}

/// Разобранный `maven-metadata.xml` (зеркало `_helper.parse_maven_metadata`).
pub struct MavenMetadata {
    pub release: String,
    pub latest: String,
    pub versions: Vec<String>,
}

/// Разбор maven-metadata.xml (зеркало `_helper.parse_maven_metadata`).
///
/// Отличие: группы захвата `<tag>(.*?)</tag>` вместо lookbehind
/// `(?<=<tag>).*?(?=</tag>)` — результат эквивалентен (regex-first-match).
pub fn parse_maven_metadata(url: &str) -> Result<MavenMetadata> {
    let text = http_get_text(url)?;
    let capture = |tag: &str| -> Result<Option<String>> {
        let re = Regex::new(&format!(r"<{tag}>(.*?)</{tag}>"))
            .map_err(|e| Error::msg(format!("regex <{tag}>: {e}")))?;
        Ok(re
            .captures(&text)
            .and_then(|c| c.get(1).map(|m| m.as_str().to_string())))
    };
    let versions_re = Regex::new(r"<version>(.*?)</version>")
        .map_err(|e| Error::msg(format!("regex <version>: {e}")))?;
    let versions: Vec<String> = versions_re
        .captures_iter(&text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let require = |tag: &str, v: Option<String>| -> Result<String> {
        v.ok_or_else(|| Error::msg(format!("<{tag}> не найден в {url}")))
    };
    Ok(MavenMetadata {
        release: require("release", capture("release")?)?,
        latest: require("latest", capture("latest")?)?,
        versions,
    })
}

/// `versions/<id>/<id>.json` существует (зеркало `utils.is_version_valid`).
///
/// Отличие: Python дополнительно проверяет манифест Mojang (локально
/// нескачанные официальные версии тоже считаются валидными); здесь только
/// локальная проверка — вызывающий код гарантирует предварительную установку
/// ванильной версии через [`crate::mc_engine::install::ensure_version_installed_in`].
pub fn is_version_valid(base: &Path, version: &str) -> bool {
    base.join("versions")
        .join(version)
        .join(format!("{version}.json"))
        .exists()
}

// ---------------------------------------------------------------------------
// Fabric / Quilt (общая база `_fabric_quilt_base.py`).
// ---------------------------------------------------------------------------

struct FabricQuiltSpec {
    loader_name: &'static str,
    maven_url: &'static str,
    game_url: &'static str,
    loader_url: &'static str,
}

const FABRIC_SPEC: FabricQuiltSpec = FabricQuiltSpec {
    loader_name: "fabric",
    maven_url: "https://maven.fabricmc.net/net/fabricmc/fabric-installer",
    game_url: "https://meta.fabricmc.net/v2/versions/game",
    loader_url: "https://meta.fabricmc.net/v2/versions/loader",
};

const QUILT_SPEC: FabricQuiltSpec = FabricQuiltSpec {
    loader_name: "quilt",
    maven_url: "https://maven.quiltmc.org/repository/release/org/quiltmc/quilt-installer",
    game_url: "https://meta.quiltmc.org/v3/versions/game",
    loader_url: "https://meta.quiltmc.org/v3/versions/loader",
};

/// Зеркало `FabricQuiltBase.get_minecraft_versions`.
fn fq_get_minecraft_versions(spec: &FabricQuiltSpec, stable_only: bool) -> Result<Vec<String>> {
    let data = http_get_json(spec.game_url)?;
    let arr = data
        .as_array()
        .ok_or_else(|| Error::JsonParse(format!("{}: ожидается массив", spec.game_url)))?;
    let mut out = Vec::new();
    for version in arr {
        let stable = version.get("stable").and_then(|v| v.as_bool()).unwrap_or(false);
        if !stable && stable_only {
            continue;
        }
        if let Some(v) = version.get("version").and_then(|v| v.as_str()) {
            out.push(v.to_string());
        }
    }
    Ok(out)
}

/// Зеркало `FabricQuiltBase.get_loader_versions`.
///
/// Примечание: Python не фильтрует список по `minecraft_version`
/// (эндпоинт `/versions/loader` отдаёт все версии загрузчика) — зеркалируется точно.
fn fq_get_loader_versions(spec: &FabricQuiltSpec, stable_only: bool) -> Result<Vec<String>> {
    let data = http_get_json(spec.loader_url)?;
    let arr = data
        .as_array()
        .ok_or_else(|| Error::JsonParse(format!("{}: ожидается массив", spec.loader_url)))?;
    let mut out = Vec::new();
    for current in arr {
        let version = current
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        // Python: `current_version.get("stable", True)`.
        let stable = current.get("stable").and_then(|v| v.as_bool()).unwrap_or(true);
        if (!stable || version.contains("beta")) && stable_only {
            continue;
        }
        out.push(version);
    }
    Ok(out)
}

/// Зеркало `FabricQuiltBase.get_installer_url`.
fn fq_get_installer_url(spec: &FabricQuiltSpec) -> Result<String> {
    let meta = parse_maven_metadata(&format!("{}/maven-metadata.xml", spec.maven_url))?;
    Ok(format!(
        "{}/{}/{}-installer-{}.jar",
        spec.maven_url, meta.latest, spec.loader_name, meta.latest
    ))
}

/// Зеркало `Fabric.install` / `Quilt.install`.
fn fq_install(
    spec: &FabricQuiltSpec,
    mc_version: &str,
    mc_dir: &Path,
    java: &Path,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<()> {
    let installer_url = fq_get_installer_url(spec)?;
    let temp = tempfile::tempdir().map_err(Error::Io)?;
    let installer_path = temp.path().join(format!("{}-installer.jar", spec.loader_name));

    // Скачивание инсталлятора (Python: `download_file(..., overwrite=True)`;
    // наш `download_file` всегда перезаписывает целевой путь).
    report(progress, "Скачиваю загрузчик...", 0);
    download_file(&installer_url, &installer_path, None)?;

    // Запуск инсталлятора:
    // - Fabric: https://fabricmc.net/wiki/install#cli_installation
    // - Quilt: `quilt-installer install client <mc> <loader> --install-dir=... --no-profile`
    let mc_dir_str = path_str(mc_dir);
    let installer_str = path_str(&installer_path);
    let java_str = path_str(java);
    let mut args: Vec<String> = vec!["-jar".into(), installer_str.clone()];
    if spec.loader_name == "fabric" {
        args.extend([
            "client".into(),
            "-dir".into(),
            mc_dir_str,
            "-mcversion".into(),
            mc_version.into(),
            "-loader".into(),
            loader_version.into(),
            "-noprofile".into(),
            "-snapshot".into(),
        ]);
    } else {
        args.extend([
            "install".into(),
            "client".into(),
            mc_version.into(),
            loader_version.into(),
            format!("--install-dir={mc_dir_str}"),
            "--no-profile".into(),
        ]);
    }
    let mut cmd = Command::new(&java_str);
    cmd.args(&args).current_dir(temp.path());
    let desc = format!("{java_str} -jar {installer_str} ({mc_version})");
    run_checked_streamed(&mut cmd, &desc, "Устанавливаю загрузчик...", progress)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Forge (`_forge.py`).
// ---------------------------------------------------------------------------

const FORGE_MAVEN_URL: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";

/// Зеркало `Forge.get_minecraft_versions`.
pub fn forge_get_minecraft_versions(_stable_only: bool) -> Result<Vec<String>> {
    // Python не использует `stable_only` для Forge.
    let meta = parse_maven_metadata(FORGE_MAVEN_URL)?;
    let mut unique: Vec<String> = Vec::new();
    for current in &meta.versions {
        // `current_version.split("-", 1)[0]`
        let mc = current.split('-').next().unwrap_or(current).to_string();
        if !unique.contains(&mc) {
            unique.push(mc);
        }
    }
    Ok(unique)
}

/// Зеркало `Forge.get_loader_versions`.
pub fn forge_get_loader_versions(minecraft_version: &str, _stable_only: bool) -> Result<Vec<String>> {
    let meta = parse_maven_metadata(FORGE_MAVEN_URL)?;
    let mut out = Vec::new();
    for current in &meta.versions {
        // `current_version.split("-", 1)`
        if let Some((mc, forge)) = current.split_once('-') {
            if mc == minecraft_version {
                out.push(forge.to_string());
            }
        }
    }
    Ok(out)
}

/// Зеркало `Forge.get_installer_url`.
pub fn forge_get_installer_url(minecraft_version: &str, loader_version: &str) -> String {
    let forge_version = format!("{minecraft_version}-{loader_version}");
    format!(
        "https://maven.minecraftforge.net/net/minecraftforge/forge/{forge_version}/forge-{forge_version}-installer.jar"
    )
}

/// Зеркало `Forge.get_installed_version`.
pub fn forge_get_installed_version(minecraft_version: &str, loader_version: &str) -> String {
    format!("{minecraft_version}-forge-{loader_version}")
}

/// Main-Class из `META-INF/MANIFEST.MF` jar (зеркало `_helper.get_jar_mainclass`).
fn get_jar_mainclass(path: &Path) -> Result<String> {
    let file = fs::File::open(path).map_err(|e| {
        Error::msg(format!(
            "не удалось открыть jar процессора Forge {}: {e}",
            path.display()
        ))
    })?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut manifest = Vec::new();
    if let Ok(mut entry) = archive.by_name("META-INF/MANIFEST.MF") {
        entry.read_to_end(&mut manifest)?;
    }
    // Python: `value[1:]` после `key: value` (пробел после двоеточия срезается).
    for line in String::from_utf8_lossy(&manifest).lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key == "Main-Class" {
                return Ok(value.trim_start().to_string());
            }
        }
    }
    Err(Error::msg(format!(
        "Main-Class не найден в MANIFEST.MF {}",
        path.display()
    )))
}

/// Извлечь запись zip в файл (зеркало `_helper.extract_file_from_zip`).
///
/// Возвращает `false`, если записи в архиве нет (в Python — `KeyError`):
/// вызывающий код сам решает, ошибка это или штатный пропуск.
fn extract_from_zip(
    archive: &mut zip::ZipArchive<fs::File>,
    zip_path: &str,
    dest: &Path,
) -> Result<bool> {
    let mut entry = match archive.by_name(zip_path) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = fs::File::create(dest)?;
    std::io::copy(&mut entry, &mut out)?;
    Ok(true)
}

/// Прочитать запись zip целиком; `None`, если записи нет.
fn read_zip_entry(
    archive: &mut zip::ZipArchive<fs::File>,
    zip_path: &str,
) -> Result<Option<Vec<u8>>> {
    let mut entry = match archive.by_name(zip_path) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    Ok(Some(buf))
}

/// Относительный путь только из обычных компонентов (без `..`, корня и
/// буквы диска) — для путей, пришедших из инсталлятора (`data`, `maven/`).
fn safe_relative_path(raw: &str) -> Option<PathBuf> {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in Path::new(raw.trim_start_matches(['/', '\\'])).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// `maven_name_to_path` в loaders: alias к `install::maven_name_to_path`.
fn lib_path(libraries: &Path, name: &str) -> Option<PathBuf> {
    maven_name_to_path(libraries, name)
}

/// Записать переменную подстановки, перекрывая прежнее значение того же
/// ключа (семантика `dict` из Python: последнее присваивание побеждает).
fn set_argument_var(vars: &mut Vec<(String, String)>, key: &str, value: String) {
    let key = format!("{{{key}}}");
    match vars.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => vars.push((key, value)),
    }
}

/// Разрешить значение секции `data` из `install_profile.json` так же, как
/// официальный инсталлятор Forge (`PostProcessors.process`):
/// - `[group:artifact:version]` — путь библиотеки в `libraries/`;
/// - `'текст'` — литерал без кавычек;
/// - `/путь/в/инсталляторе` — файл, который нужно ИЗВЛЕЧЬ из jar инсталлятора
///   во временный каталог; процессору передаётся путь к извлечённому файлу.
///
/// Третий случай — это `BINPATCH = /data/client.lzma`. Раньше значение
/// уходило процессору как есть, и binarypatcher искал `\data\client.lzma`
/// в корне диска («Loading patches file: \data\client.lzma»).
fn resolve_forge_data_value(
    raw: &str,
    libs_root: &Path,
    tempdir: &Path,
    archive: &mut zip::ZipArchive<fs::File>,
) -> Result<String> {
    if raw.len() >= 2 && raw.starts_with('[') && raw.ends_with(']') {
        return Ok(lib_path(libs_root, &raw[1..raw.len() - 1])
            .map(|p| path_str(&p))
            .unwrap_or_else(|| raw.to_string()));
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return Ok(raw[1..raw.len() - 1].to_string());
    }
    if raw.starts_with('/') {
        let rel = safe_relative_path(raw).ok_or_else(|| {
            Error::msg(format!("недопустимый путь в install_profile.json Forge: {raw}"))
        })?;
        let dest = tempdir.join(&rel);
        if !extract_from_zip(archive, raw.trim_start_matches('/'), &dest)? {
            return Err(Error::msg(format!(
                "файл {raw} не найден в инсталляторе Forge"
            )));
        }
        return Ok(path_str(&dest));
    }
    Ok(raw.to_string())
}

/// Переменные подстановки для аргументов процессоров (сторона client).
fn forge_argument_vars(
    data: &Value,
    minecraft_directory: &Path,
    tempdir: &Path,
    root_path: &Path,
    installer_path: &Path,
    archive: &mut zip::ZipArchive<fs::File>,
) -> Result<Vec<(String, String)>> {
    let libs_root = minecraft_directory.join("libraries");
    let mut vars: Vec<(String, String)> = Vec::new();

    if let Some(map) = data.get("data").and_then(|v| v.as_object()) {
        for (key, value) in map {
            let Some(client) = value.get("client").and_then(|v| v.as_str()) else {
                continue;
            };
            let resolved = resolve_forge_data_value(client, &libs_root, tempdir, archive)?;
            set_argument_var(&mut vars, key, resolved);
        }
    }

    // Встроенные переменные задаются после `data` и перекрывают одноимённые.
    let mc_id = data.get("minecraft").and_then(|v| v.as_str()).unwrap_or("");
    set_argument_var(
        &mut vars,
        "MINECRAFT_JAR",
        path_str(
            &minecraft_directory
                .join("versions")
                .join(mc_id)
                .join(format!("{mc_id}.jar")),
        ),
    );
    set_argument_var(&mut vars, "MINECRAFT_VERSION", mc_id.to_string());
    set_argument_var(&mut vars, "LIBRARY_DIR", path_str(&libs_root));
    set_argument_var(&mut vars, "INSTALLER", path_str(installer_path));
    set_argument_var(&mut vars, "ROOT", path_str(root_path));
    set_argument_var(&mut vars, "SIDE", "client".into());
    Ok(vars)
}

/// Запустить процессоры `install_profile.json` (зеркало `Forge._forge_processors`).
///
/// Отличия от Python: подстановка `{SIDE}` и переменных одним проходом
/// (результат эквивалентен); `data` — `serde_json::Value`; файлы из секции
/// `data` извлекаются из инсталлятора по общему правилу
/// ([`resolve_forge_data_value`]), а не только `data/client.lzma`.
fn forge_run_processors(
    data: &Value,
    minecraft_directory: &Path,
    tempdir: &Path,
    archive: &mut zip::ZipArchive<fs::File>,
    installer_path: &Path,
    java: &Path,
    progress: &Option<LoaderProgress>,
) -> Result<()> {
    let processors = data
        .get("processors")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let root_path = tempdir.join("root");
    fs::create_dir_all(&root_path)?;
    let argument_vars = forge_argument_vars(
        data,
        minecraft_directory,
        tempdir,
        &root_path,
        installer_path,
        archive,
    )?;

    let sep = classpath_separator();
    let libs_root = minecraft_directory.join("libraries");
    let replace_all = |s: &str| -> String {
        let mut out = s.to_string();
        for (key, value) in &argument_vars {
            out = out.replace(key.as_str(), value.as_str());
        }
        out
    };

    report(progress, "Настраиваю загрузчик...", 0);
    for processor in &processors {
        // Пропуск server-only процессоров (зеркало `"client" not in sides`).
        let sides_ok = processor
            .get("sides")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().any(|s| s.as_str() == Some("client")))
            .unwrap_or(true);
        if !sides_ok {
            continue;
        }

        let jar_name = processor.get("jar").and_then(|v| v.as_str()).unwrap_or("");
        report(progress, "Настраиваю загрузчик...", 0);

        // Classpath: classpath-библиотеки + сам jar.
        let mut classpath_parts: Vec<String> = Vec::new();
        if let Some(cp) = processor.get("classpath").and_then(|v| v.as_array()) {
            for item in cp {
                if let Some(name) = item.as_str() {
                    if let Some(p) = lib_path(&libs_root, name) {
                        classpath_parts.push(path_str(&p));
                    }
                }
            }
        }
        let Some(jar_path) = lib_path(&libs_root, jar_name) else {
            continue;
        };
        classpath_parts.push(path_str(&jar_path));
        // jar уже является последним элементом `classpath_parts`, поэтому
        // `join(sep)` даёт ровно Python-схему (`deps + sep + jar`). Прежний
        // `push_str(jar)` приклеивал путь jar к последней записи classpath без
        // разделителя: процессорный jar не попадал в `-cp`, и запуск падал с
        // `Could not find or load main class net.minecraftforge.installer.tools.ConsoleTool`.
        let classpath = classpath_parts.join(sep);
        let mainclass = get_jar_mainclass(&jar_path)?;

        let mut command: Vec<String> = vec![path_str(java), "-cp".into(), classpath, mainclass];
        if let Some(args) = processor.get("args").and_then(|v| v.as_array()) {
            for arg in args {
                let Some(raw) = arg.as_str() else { continue };
                let var = argument_vars
                    .iter()
                    .find(|(k, _)| k == raw)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_else(|| raw.to_string());
                let mut value = var;
                if value.starts_with('[') && value.ends_with(']') {
                    if let Some(p) = lib_path(&libs_root, &value[1..value.len() - 1]) {
                        value = path_str(&p);
                    }
                }
                command.push(value);
            }
        }

        // Финальная подстановка плейсхолдеров (кроме процесса и -cp).
        for element in command.iter_mut().skip(3) {
            *element = replace_all(element);
        }

        let mut cmd = Command::new(&command[0]);
        cmd.args(&command[1..]).current_dir(&root_path);
        let desc = command.join(" ");
        run_checked_streamed(&mut cmd, &desc, "Настраиваю загрузчик...", progress)?;
    }
    Ok(())
}

/// Распаковать встроенный в инсталлятор maven-репозиторий (`maven/**`) в
/// `libraries/`. Оттуда берутся артефакты Forge без URL для скачивания
/// (обобщение точечных `extract_file_from_zip(zf, "maven/...")` из Python).
fn extract_installer_maven(
    archive: &mut zip::ZipArchive<fs::File>,
    libs_root: &Path,
) -> Result<()> {
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry
            .name()
            .strip_prefix("maven/")
            .and_then(safe_relative_path)
        else {
            continue;
        };
        let dest = libs_root.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Зеркало `Forge.install`. Возвращает id установленного профиля версии
/// (поле `id` из `version.json` инсталлятора, например `1.20.1-forge-47.4.5`).
pub fn forge_install(
    mc_version: &str,
    mc_dir: &Path,
    java: &Path,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<String> {
    let forge_version = format!("{mc_version}-{loader_version}");
    let url = forge_get_installer_url(mc_version, loader_version);
    report(progress, "Скачиваю загрузчик...", 0);
    let temp = tempfile::tempdir().map_err(Error::Io)?;
    let installer_path = temp.path().join("forge-installer.jar");
    download_file(&url, &installer_path, None)?;

    report(progress, "Устанавливаю библиотеки загрузчика...", 0);
    let mut archive = zip::ZipArchive::new(fs::File::open(&installer_path)?)?;
    let profile_raw = read_zip_entry(&mut archive, "install_profile.json")?
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| Error::msg("install_profile.json отсутствует в инсталляторе Forge"))?;
    let install_profile: Value = serde_json::from_slice(&profile_raw)?;

    // Профиль версии: `version.json` из инсталлятора, у старых инсталляторов
    // (<= 1.12.2) — секция `versionInfo` в `install_profile.json`.
    let version_raw = match read_zip_entry(&mut archive, "version.json")? {
        Some(raw) => raw,
        None => {
            let info = install_profile.get("versionInfo").ok_or_else(|| {
                Error::msg("в инсталляторе Forge нет ни version.json, ни versionInfo")
            })?;
            serde_json::to_vec_pretty(info)?
        }
    };
    let version_json: Value = serde_json::from_slice(&version_raw)?;
    let version_id = version_json
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| forge_get_installed_version(mc_version, loader_version));
    if safe_relative_path(&version_id).map(|p| p.components().count()) != Some(1) {
        return Err(Error::msg(format!(
            "недопустимый id версии в инсталляторе Forge: {version_id}"
        )));
    }

    // Артефакты, встроенные в инсталлятор, — до скачивания библиотек:
    // совпавшие по sha1 файлы повторно не качаются.
    let libs_root = mc_dir.join("libraries");
    extract_installer_maven(&mut archive, &libs_root)?;
    // Старые инсталляторы: universal-jar лежит в корне архива.
    extract_from_zip(
        &mut archive,
        &format!("forge-{forge_version}-universal.jar"),
        &libs_root
            .join("net")
            .join("minecraftforge")
            .join("forge")
            .join(&forge_version)
            .join(format!("forge-{forge_version}.jar")),
    )?;

    // Библиотеки из `install_profile.json` (jar-ы процессоров и их classpath).
    if let Some(libs) = install_profile.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            // База для `install_single_library` — корень инстанса: функция сама
            // добавляет `libraries/` (`libraries_dir(base)`). Передававшийся
            // ранее `mc_dir.join("libraries")` складывал библиотеки инсталлятора
            // в `libraries/libraries/...`, из-за чего процессоры Forge позже
            // открывали jar по maven-пути без родительских каталогов и падали
            // с os error 3 («не удается найти указанный путь»).
            install_single_library(mc_dir, mc_version, lib)?;
        }
    }

    // Процессоры: файлы из секции `data` (в т.ч. `data/client.lzma` для
    // binarypatcher) извлекаются из инсталлятора в tempdir по мере разбора.
    forge_run_processors(
        &install_profile,
        mc_dir,
        temp.path(),
        &mut archive,
        &installer_path,
        java,
        progress,
    )?;

    // Профиль версии пишется ПОСЛЕДНИМ: `versions/<id>/<id>.json` — признак
    // «загрузчик установлен» для fast-path (`find_installed_loader_version`).
    // Если записать его до процессоров и они упадут, следующий запуск
    // пропустит установку и игра стартует без пропатченного клиента.
    let version_dir = mc_dir.join("versions").join(&version_id);
    fs::create_dir_all(&version_dir)?;
    fs::write(version_dir.join(format!("{version_id}.json")), &version_raw)?;
    Ok(version_id)
}

// ---------------------------------------------------------------------------
// NeoForge (`_neoforge.py`).
// ---------------------------------------------------------------------------

const NEOFORGE_API_URL: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";

/// `^\d+\.\d+` — версия Minecraft в начале строки NeoForge (зеркало `_VERSION_REG_EX`).
fn neoforge_mc_version_prefix(version: &str) -> Option<String> {
    let bytes = version.as_bytes();
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    // Ожидаем форму `X.Y...`
    if end >= 2 && bytes[end] == b'.' && end + 1 < bytes.len() && bytes[end + 1].is_ascii_digit() {
        let mut j = end + 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        Some(version[..j].to_string())
    } else {
        None
    }
}

/// Зеркало `Neoforge._normalize_minecraft_version`.
fn neoforge_normalize_mc_version(v: &str) -> String {
    let trimmed = v.strip_suffix(".0").unwrap_or(v);
    format!("1.{trimmed}")
}

/// Вернуть `"versions"` из NeoForge API (зеркало `get_requests_response_cache(_API_URL).json()`).
fn neoforge_api_versions() -> Result<Vec<String>> {
    let data = http_get_json(NEOFORGE_API_URL)?;
    let arr = data
        .get("versions")
        .and_then(|v| v.as_array())
        .ok_or_else(|| Error::JsonParse(format!("{NEOFORGE_API_URL}: нет 'versions'")))?
        .clone();
    Ok(arr
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect())
}

/// Зеркало `Neoforge.get_minecraft_versions`.
pub fn neoforge_get_minecraft_versions(_stable_only: bool) -> Result<Vec<String>> {
    let mut unique: Vec<String> = Vec::new();
    for current in neoforge_api_versions()? {
        if !current.starts_with("0.") {
            if let Some(prefix) = neoforge_mc_version_prefix(&current) {
                let normalized = neoforge_normalize_mc_version(&prefix);
                if !unique.contains(&normalized) {
                    unique.push(normalized);
                }
            }
        }
    }
    Ok(unique)
}

/// Зеркало `Neoforge.get_loader_versions` (список от новых к старым).
pub fn neoforge_get_loader_versions(minecraft_version: &str, stable_only: bool) -> Result<Vec<String>> {
    let mut version_list: Vec<String> = Vec::new();
    for current in neoforge_api_versions()? {
        if current.contains("beta") && stable_only {
            continue;
        }
        if let Some(prefix) = neoforge_mc_version_prefix(&current) {
            if neoforge_normalize_mc_version(&prefix) == minecraft_version {
                version_list.push(current);
            }
        }
    }
    // Python сортирует от старых к новым, затем reverse — зеркалим: разворачиваем.
    version_list.reverse();
    Ok(version_list)
}

/// Зеркало `Neoforge.get_installer_url`.
pub fn neoforge_get_installer_url(_minecraft_version: &str, loader_version: &str) -> String {
    format!(
        "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
    )
}

/// Зеркало `Neoforge.get_installed_version`.
pub fn neoforge_get_installed_version(_minecraft_version: &str, loader_version: &str) -> String {
    format!("neoforge-{loader_version}")
}
/// Скачивание инсталлятора NeoForge и его запуск (зеркало
/// `Neoforge.install`).
///
/// NeoForge-инсталлятор сам создаёт профиль версии `neoforge-<loader>` в
/// `versions/`, поэтому предварительная установка ванильной версии здесь не
/// требуется.
///
/// Отличие от Python: profiles-файл Mojang лаунчер не читает, но
/// `ensure_vanilla_launcher_profiles_exists` эмулируется — инсталлятор
/// NeoForge требует наличия `launcher_profiles.json` в папке игры.
pub fn neoforge_install(
    mc_version: &str,
    mc_dir: &Path,
    java: &Path,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<()> {
    let url = neoforge_get_installer_url(mc_version, loader_version);
    report(progress, "Скачиваю загрузчик...", 0);
    let temp = tempfile::tempdir().map_err(Error::Io)?;
    let installer_path = temp.path().join("neoforge-installer.jar");
    download_file(&url, &installer_path, None)?;

    // Аналог `ensure_vanilla_launcher_profiles_exists` (`vanilla_launcher.py`):
    // инсталлятор NeoForge проверяет наличие `launcher_profiles.json` в папке
    // игры и падает с "There is no Minecraft launcher profile", если его нет.
    let profiles_path = mc_dir.join("launcher_profiles.json");
    if !profiles_path.exists() {
        std::fs::create_dir_all(mc_dir).map_err(Error::Io)?;
        std::fs::write(
            &profiles_path,
            "{\n    \"profiles\": {},\n    \"settings\": {},\n    \"version\": 3\n}",
        )
        .map_err(Error::Io)?;
    }

    report(progress, "Устанавливаю загрузчик...", 0);
    let mut cmd = Command::new(java);
    cmd.args([
        "-jar",
        &path_str(&installer_path),
        "--install-client",
        &path_str(mc_dir),
    ])
    .current_dir(temp.path());
    let desc = format!(
        "{} -jar {} --install-client {} ({mc_version})",
        path_str(java),
        path_str(&installer_path),
        path_str(mc_dir)
    );
    run_checked_streamed(&mut cmd, &desc, "Устанавливаю загрузчик...", progress)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Публичный диспетчер (зеркало `mod_loader/__init__.py::ModLoader.install`).
// ---------------------------------------------------------------------------

/// Проверить, что версия Minecraft существует у загрузчика и у неё есть
/// сборки загрузчика (зеркало `ModLoader.install`:
/// `is_minecraft_version_supported` + `get_loader_versions`).
fn validate_loader(loader_type: &str, mc_version: &str, loader_version: &str) -> Result<()> {
    // `is_minecraft_version_supported`: `mc_version in get_minecraft_versions(False)`.
    let mc_supported: bool = match loader_type {
        "fabric" => fq_get_minecraft_versions(&FABRIC_SPEC, false)?.iter().any(|v| v == mc_version),
        "quilt" => fq_get_minecraft_versions(&QUILT_SPEC, false)?.iter().any(|v| v == mc_version),
        "forge" => forge_get_minecraft_versions(false)?.iter().any(|v| v == mc_version),
        "neoforge" => neoforge_get_minecraft_versions(false)?.iter().any(|v| v == mc_version),
        other => return Err(Error::msg(format!("Неизвестный мод-загрузчик: {other}"))),
    };
    if !mc_supported {
        return Err(Error::UnsupportedVersion(mc_version.to_string()));
    }

    let loaders: Vec<String> = match loader_type {
        "fabric" => fq_get_loader_versions(&FABRIC_SPEC, false)?,
        "quilt" => fq_get_loader_versions(&QUILT_SPEC, false)?,
        "forge" => forge_get_loader_versions(mc_version, false)?,
        _ => neoforge_get_loader_versions(mc_version, false)?,
    };
    if !loaders.iter().any(|v| v == loader_version) {
        return Err(Error::UnsupportedVersion(mc_version.to_string()));
    }
    Ok(())
}

/// `get_installed_version` для Fabric/Quilt: профиль версии называется
/// `<loader>-loader-<loader_version>-<minecraft_version>`.
fn fq_get_installed_version(spec: &FabricQuiltSpec, mc_version: &str, loader_version: &str) -> String {
    format!("{}-loader-{loader_version}-{mc_version}", spec.loader_name)
}

/// Публичное имя установленной версии (зеркало `ModLoader.get_installed_version`).
pub fn get_installed_version(loader_type: &str, mc_version: &str, loader_version: &str) -> String {
    match loader_type {
        "fabric" => fq_get_installed_version(&FABRIC_SPEC, mc_version, loader_version),
        "quilt" => fq_get_installed_version(&QUILT_SPEC, mc_version, loader_version),
        "forge" => forge_get_installed_version(mc_version, loader_version),
        // NeoForge-инсталлятор пишет профиль `neoforge-<loader>`.
        _ => neoforge_get_installed_version(mc_version, loader_version),
    }
}

/// Fast-path: проверка, не установлен ли уже загрузчик в инстансе.
///
/// Раньше `install_mod_loader` вызывался при КАЖДОМ нажатии «Играть»:
/// заново запрашивал список версий загрузчика по сети, заново скачивал и
/// заново запускал инсталлятор — UI вис на 78% (фаза загрузчика 78–85%),
/// а файлы «скачивались заново». Если профиль `versions/<id>/<id>.json`
/// уже существует, установка полностью пропускается.
fn find_installed_loader_version(
    mc_dir: &Path,
    loader_type: &str,
    mc_version: &str,
    loader_version: &str,
) -> Option<String> {
    // Точная версия известна — проверяем её профиль напрямую.
    if !loader_version.is_empty() {
        let id = get_installed_version(loader_type, mc_version, loader_version);
        return is_version_valid(mc_dir, &id).then_some(id);
    }
    // Версия не задана (latest) — ищем любой установленный профиль этого
    // загрузчика: в каталоге инстанса хранится ровно одна его установка.
    let versions_dir = mc_dir.join("versions");
    let entries = fs::read_dir(&versions_dir).ok()?;
    let mut candidates: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let matches = match loader_type {
            "fabric" => {
                name.starts_with("fabric-loader-") && name.ends_with(&format!("-{mc_version}"))
            }
            "quilt" => {
                name.starts_with("quilt-loader-") && name.ends_with(&format!("-{mc_version}"))
            }
            "forge" => name.starts_with(&format!("{mc_version}-forge-")),
            _ => name.starts_with("neoforge-"),
        };
        if matches && is_version_valid(mc_dir, &name) {
            candidates.push(name);
        }
    }
    candidates.sort();
    candidates.pop()
}

/// Установить мод-загрузчик в инстанс (зеркало `ModLoader.install`).
///
/// Ванильная версия обязана быть уже установлена вызывающим кодом
/// (`install::ensure_version_installed_in`): Python дополнительно проверяет
/// манифест Mojang (`is_version_valid`), что здесь не эмулируется.
///
/// `loader_version` может быть пустой — тогда берётся последняя стабильная
/// (зеркало `get_latest_loader_version`: сначала `stable_only=True`, затем
/// `False`). Возвращает id установленной версии (`get_installed_version`).
pub fn install_mod_loader(
    minecraft_version: &str,
    minecraft_directory: &Path,
    java: &Path,
    mod_loader_type: &str,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<String> {
    // Fast-path: загрузчик уже установлен — пропускаем сетевые запросы и
    // повторный запуск инсталлятора (см. `find_installed_loader_version`).
    if let Some(id) = find_installed_loader_version(
        minecraft_directory,
        mod_loader_type,
        minecraft_version,
        loader_version,
    ) {
        report(progress, &format!("Загрузчик уже установлен: {id}"), 100);
        return Ok(id);
    }

    // `get_latest_loader_version(minecraft_version)`.
    let loader_version = if loader_version.is_empty() {
        let mut list = match mod_loader_type {
            "fabric" => fq_get_loader_versions(&FABRIC_SPEC, true)?,
            "quilt" => fq_get_loader_versions(&QUILT_SPEC, true)?,
            "forge" => forge_get_loader_versions(minecraft_version, true)?,
            _ => neoforge_get_loader_versions(minecraft_version, true)?,
        };
        if list.is_empty() {
            list = match mod_loader_type {
                "fabric" => fq_get_loader_versions(&FABRIC_SPEC, false)?,
                "quilt" => fq_get_loader_versions(&QUILT_SPEC, false)?,
                "forge" => forge_get_loader_versions(minecraft_version, false)?,
                _ => neoforge_get_loader_versions(minecraft_version, false)?,
            };
        }
        list.into_iter()
            .next()
            .ok_or_else(|| Error::UnsupportedVersion(minecraft_version.to_string()))?
    } else {
        loader_version.to_string()
    };

    validate_loader(mod_loader_type, minecraft_version, &loader_version)?;
    // Forge сам сообщает id записанного профиля (из `version.json`
    // инсталлятора); остальные загрузчики пишут профиль с предсказуемым именем.
    let forge_id = match mod_loader_type {
        "fabric" => {
            fq_install(
                &FABRIC_SPEC,
                minecraft_version,
                minecraft_directory,
                java,
                &loader_version,
                progress,
            )?;
            None
        }
        "quilt" => {
            fq_install(
                &QUILT_SPEC,
                minecraft_version,
                minecraft_directory,
                java,
                &loader_version,
                progress,
            )?;
            None
        }
        "forge" => Some(forge_install(
            minecraft_version,
            minecraft_directory,
            java,
            &loader_version,
            progress,
        )?),
        "neoforge" => {
            neoforge_install(minecraft_version, minecraft_directory, java, &loader_version, progress)?;
            None
        }
        _ => unreachable!("валидировано в validate_loader"),
    };

    Ok(forge_id.unwrap_or_else(|| {
        get_installed_version(mod_loader_type, minecraft_version, &loader_version)
    }))
}

/// Установить Fabric (зеркало `Fabric().install`).
pub fn fabric_install(
    minecraft_version: &str,
    minecraft_directory: &Path,
    java: &Path,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<String> {
    install_mod_loader(
        minecraft_version,
        minecraft_directory,
        java,
        "fabric",
        loader_version,
        progress,
    )
}


/// Установить Quilt (зеркало `Quilt().install`).
pub fn quilt_install(
    minecraft_version: &str,
    minecraft_directory: &Path,
    java: &Path,
    loader_version: &str,
    progress: &Option<LoaderProgress>,
) -> Result<String> {
    install_mod_loader(
        minecraft_version,
        minecraft_directory,
        java,
        "quilt",
        loader_version,
        progress,
    )
}

/// Список версий Minecraft для Fabric (зеркало `Fabric.get_minecraft_versions`).
pub fn fabric_get_minecraft_versions(stable_only: bool) -> Result<Vec<String>> {
    fq_get_minecraft_versions(&FABRIC_SPEC, stable_only)
}

/// Список версий загрузчика Fabric (зеркало `Fabric.get_loader_versions`).
///
/// Примечание: `minecraft_version` не используется — эндпоинт отдаёт все
/// версии загрузчика (зеркало Python-quirk).
pub fn fabric_get_loader_versions(_minecraft_version: &str, stable_only: bool) -> Result<Vec<String>> {
    fq_get_loader_versions(&FABRIC_SPEC, stable_only)
}

/// Список версий Minecraft для Quilt (зеркало `Quilt.get_minecraft_versions`).
pub fn quilt_get_minecraft_versions(stable_only: bool) -> Result<Vec<String>> {
    fq_get_minecraft_versions(&QUILT_SPEC, stable_only)
}

/// Список версий загрузчика Quilt (зеркало `Quilt.get_loader_versions`).
pub fn quilt_get_loader_versions(_minecraft_version: &str, stable_only: bool) -> Result<Vec<String>> {
    fq_get_loader_versions(&QUILT_SPEC, stable_only)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Мини-инсталлятор: zip с `data/client.lzma` внутри.
    fn fake_installer(dir: &Path) -> PathBuf {
        let path = dir.join("installer.jar");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("data/client.lzma", opts).unwrap();
        writer.write_all(b"patches").unwrap();
        writer.finish().unwrap();
        path
    }

    fn var<'a>(vars: &'a [(String, String)], key: &str) -> &'a str {
        let hits: Vec<&(String, String)> = vars.iter().filter(|(k, _)| k == key).collect();
        assert_eq!(hits.len(), 1, "ключ {key} должен встречаться ровно один раз");
        &hits[0].1
    }

    /// Регрессия: `BINPATCH = /data/client.lzma` уходил в binarypatcher как
    /// есть («Loading patches file: \data\client.lzma»), а не как путь к
    /// файлу, извлечённому из инсталлятора.
    #[test]
    fn forge_data_values_are_resolved_like_official_installer() {
        let temp = tempfile::tempdir().unwrap();
        let installer = fake_installer(temp.path());
        let mut archive = zip::ZipArchive::new(fs::File::open(&installer).unwrap()).unwrap();
        let mc_dir = temp.path().join("mc");
        let work = temp.path().join("work");
        let profile = serde_json::json!({
            "minecraft": "1.20.1",
            "data": {
                "BINPATCH": {"client": "/data/client.lzma", "server": "/data/server.lzma"},
                "MC_SRG": {"client": "[net.minecraft:client:1.20.1-20230612.114412:srg]"},
                "MCP_VERSION": {"client": "'20230612.114412'"},
                "SERVER_ONLY": {"server": "/data/server.lzma"}
            }
        });

        let vars = forge_argument_vars(
            &profile,
            &mc_dir,
            &work,
            &work.join("root"),
            &installer,
            &mut archive,
        )
        .unwrap();

        let binpatch = PathBuf::from(var(&vars, "{BINPATCH}"));
        assert_eq!(binpatch, work.join("data").join("client.lzma"));
        assert_eq!(fs::read(&binpatch).unwrap(), b"patches");
        assert_eq!(var(&vars, "{MCP_VERSION}"), "20230612.114412");
        assert_eq!(
            PathBuf::from(var(&vars, "{MC_SRG}")),
            mc_dir
                .join("libraries")
                .join("net")
                .join("minecraft")
                .join("client")
                .join("1.20.1-20230612.114412")
                .join("client-1.20.1-20230612.114412-srg.jar")
        );
        assert_eq!(var(&vars, "{SIDE}"), "client");
        assert_eq!(var(&vars, "{MINECRAFT_VERSION}"), "1.20.1");
        assert!(!vars.iter().any(|(k, _)| k == "{SERVER_ONLY}"));
    }

    #[test]
    fn forge_data_file_missing_in_installer_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let installer = fake_installer(temp.path());
        let mut archive = zip::ZipArchive::new(fs::File::open(&installer).unwrap()).unwrap();
        let err = resolve_forge_data_value(
            "/data/absent.lzma",
            &temp.path().join("libraries"),
            &temp.path().join("work"),
            &mut archive,
        );
        assert!(err.is_err());
    }

    #[test]
    fn safe_relative_path_rejects_traversal() {
        assert_eq!(
            safe_relative_path("/data/client.lzma"),
            Some(PathBuf::from("data").join("client.lzma"))
        );
        assert_eq!(safe_relative_path("/../evil"), None);
        assert_eq!(safe_relative_path("data/../../evil"), None);
        assert_eq!(safe_relative_path("/"), None);
    }

    /// Сквозная установка Forge 1.20.1-47.4.5 во временный каталог (сеть + Java).
    ///
    /// Запуск: задать `STELLARIA_TEST_JAVA` (java 17) и `STELLARIA_TEST_MC_JAR`
    /// (ванильный `1.20.1.jar`), затем
    /// `cargo test -p stellaria-launcher --lib forge_install_live -- --ignored`.
    #[test]
    #[ignore = "нужны сеть, Java 17 и ванильный 1.20.1.jar"]
    fn forge_install_live() {
        let java = std::env::var("STELLARIA_TEST_JAVA").expect("STELLARIA_TEST_JAVA");
        let mc_jar = std::env::var("STELLARIA_TEST_MC_JAR").expect("STELLARIA_TEST_MC_JAR");
        let temp = tempfile::tempdir().unwrap();
        let vanilla_dir = temp.path().join("versions").join("1.20.1");
        fs::create_dir_all(&vanilla_dir).unwrap();
        fs::copy(&mc_jar, vanilla_dir.join("1.20.1.jar")).unwrap();

        let id = forge_install("1.20.1", temp.path(), Path::new(&java), "47.4.5", &None)
            .expect("установка Forge");

        assert_eq!(id, "1.20.1-forge-47.4.5");
        assert!(is_version_valid(temp.path(), &id));
        let patched = temp
            .path()
            .join("libraries")
            .join("net")
            .join("minecraftforge")
            .join("forge")
            .join("1.20.1-47.4.5")
            .join("forge-1.20.1-47.4.5-client.jar");
        assert!(patched.is_file(), "нет пропатченного клиента {}", patched.display());
    }
}

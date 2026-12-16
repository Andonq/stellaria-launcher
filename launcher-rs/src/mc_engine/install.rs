// Mirrors `launcher/vanilla_launcher.py`:
//   - ensure_version_installed(version)
//   - _install_libraries(version, manifest)
//   - _download_assets(base, index_json)
//   - _extract_natives(base, version, manifest)
//   - _get_asset_index(manifest)

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::config::get_data_dir;
use crate::errors::{Result, StellariaError};
use crate::mc_engine::command::inherit_json;
use crate::mc_engine::download::{download_file, hash_file_sha1};
use crate::mc_engine::rules::{current_os_arch, parse_rule_list, Rule};
use crate::mc_engine::version_manifest::get_version_manifest;

pub type ProgressCb<'a> = Box<dyn Fn(&str, u64) + Send + 'a>;

/// The current OS/arch rule keys, matching Python `_helper.get_current_os_arch`.
fn arch_key() -> &'static str {
    "x64"
}

fn os_key() -> &'static str {
    let (os, _) = current_os_arch();
    os
}

pub(crate) fn natives_dir(base: &Path, version: &str) -> PathBuf {
    base.join("versions").join(version).join("natives")
}

pub(crate) fn libraries_dir(base: &Path) -> PathBuf {
    base.join("libraries")
}

fn version_json_path(base: &Path, version: &str) -> PathBuf {
    base.join("versions").join(version).join(format!("{version}.json"))
}

fn is_version_valid(base: &Path, version: &str) -> bool {
    base.join("versions")
        .join(version)
        .join(format!("{version}.json"))
        .exists()
}

fn sha1_matches(path: &Path, expected: Option<&str>) -> bool {
    match expected {
        Some(exp) => hash_file_sha1(path).map(|h| h == exp).unwrap_or(false),
        None => true,
    }
}

/// Mirrors `vanilla_launcher.ensure_version_installed(version)` — установка
/// в дата-директорию лаунчера.
pub fn ensure_version_installed<F>(version: &str, progress_cb: F) -> Result<()>
where
    F: Fn(&str, u64) + Send + Sync + 'static,
{
    ensure_version_installed_in(&get_data_dir(), version, progress_cb)
}

/// Установка зависимостей для ЛОКАЛЬНОГО (форкнутого) version.json — путь,
/// который используют загрузчики после записи `versions/<id>/<id>.json`.
///
/// Зеркало ветки `install.do_version_install` при `is_version_valid == True`:
/// читает локальный json, при наличии `inheritsFrom` сначала ставит родителя
/// (игнорируя `VersionNotFound`) и сливает json, затем ставит библиотеки,
/// ассеты, конфиг логирования и распаковывает нативы. В отличие от
/// [`ensure_version_installed_in`] не качает client.json из манифеста Mojang.
pub fn install_local_version<F>(base: &Path, version: &str, progress_cb: F) -> Result<()>
where
    F: Fn(&str, u64) + Send + Sync + 'static,
{
    install_local_version_inner(base, version, &progress_cb)
}

/// Негенеричное тело [`install_local_version`]: выделено, чтобы
/// `ensure_version_installed_in` мог звать его без цикла generic-инстанциаций
/// (`ensure_version_installed_in` → `install_local_version` →
/// `ensure_version_installed_in` — rustc упирается в recursion limit).
fn install_local_version_inner(
    base: &Path,
    version: &str,
    progress_cb: &(dyn Fn(&str, u64) + Sync),
) -> Result<()> {
    let json_path = version_json_path(base, version);
    let raw: Value = match fs::read_to_string(&json_path) {
        Ok(s) => serde_json::from_str(&s)?,
        Err(_) => return Ok(()),
    };

    let manifest = if raw.get("inheritsFrom").is_some() {
        // Родитель может быть ещё не установлен — ставим по имени из манифеста
        // Mojang (как `do_version_install`), игнорируя отсутствие версии.
        if let Some(parent) = raw.get("inheritsFrom").and_then(|v| v.as_str()) {
            let _ = ensure_version_installed_in(base, parent, |_, _| {});
        }
        inherit_json(&raw, base)?
    } else {
        raw
    };

    let id = manifest
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or(version)
        .to_string();

    progress_cb("Устанавливаю библиотеки...", 0);
    _install_libraries(base, &id, &manifest, progress_cb)?;

    if manifest.get("assetIndex").is_some() {
        progress_cb("Загружаю ассеты...", 0);
        let index_json = _get_asset_index(base, &manifest)?;
        _download_assets(base, &index_json, progress_cb)?;
    }

    if let Some(file) = manifest
        .get("logging")
        .and_then(|l| l.get("client"))
        .and_then(|c| c.get("file"))
    {
        let fid = file.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let url = file.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let sha1 = file.get("sha1").and_then(|v| v.as_str());
        if !fid.is_empty() && !url.is_empty() {
            let dest = base.join("assets").join("log_configs").join(fid);
            if !(dest.is_file() && sha1_matches(&dest, sha1)) {
                download_file(url, &dest, sha1)?;
            }
        }
    }

    progress_cb("Распаковываю нативные библиотеки...", 0);
    _extract_natives(base, &id, &manifest)?;

    Ok(())
}

/// Установка версии в произвольную Minecraft-директорию (`base`).
///
/// Modpack-поток (`mc_engine.install_minecraft_and_loader`) ставит всё в
/// каталог инстанса (`instances/<slug>`), а не в дата-директорию лаунчера.
pub fn ensure_version_installed_in<F>(base: &Path, version: &str, progress_cb: F) -> Result<()>
where
    F: Fn(&str, u64) + Send + Sync + 'static,
{
    if is_version_valid(&base, version) {
        // Зеркало ветки `do_version_install` при `is_version_valid == True`:
        // json версии уже локален, но библиотеки, ассеты и нативы должны быть
        // проверены/установлены по нему (идемпотентно, с sha1-проверками) —
        // иначе прерванная установка (json/jar есть, библиотек нет) никогда
        // не завершится и игра упадёт с `NoClassDefFoundError` (см. LWJGL).
        return install_local_version_inner(base, version, &progress_cb);
    }

    progress_cb(&format!("Загружаю метаданные версии {version}..."), 0);
    let manifest = get_version_manifest(version)?;

    fs::create_dir_all(base.join("versions").join(version))?;

    // Write the client.json into versions/<id>/<id>.json
    let json_str = serde_json::to_string_pretty(&manifest)?;
    fs::write(version_json_path(&base, version), json_str)?;

    // Download the client jar.
    if let Some(client) = manifest.get("downloads").and_then(|d| d.get("client")) {
        let url = client.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let sha1 = client.get("sha1").and_then(|v| v.as_str());
        let size = client.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let jar_path = base
            .join("versions")
            .join(version)
            .join(format!("{version}.jar"));
        if !jar_path.exists() || !sha1_matches(&jar_path, sha1) {
            progress_cb(&format!("Скачиваю клиент Minecraft {version}..."), size);
            download_file(url, &jar_path, sha1)?;
        }
    }

    progress_cb("Устанавливаю библиотеки...", 0);
    _install_libraries(&base, version, &manifest, &progress_cb)?;

    // Старые версии без `assetIndex` ассетов не имеют (зеркало раннего
    // возврата в `install.install_assets`).
    if manifest.get("assetIndex").is_some() {
        progress_cb("Загружаю ассеты...", 0);
        let index_json = _get_asset_index(&base, &manifest)?;
        _download_assets(&base, &index_json, &progress_cb)?;
    }

    // Конфиг логирования (зеркало ветки `logging` в `do_version_install`).
    if let Some(file) = manifest
        .get("logging")
        .and_then(|l| l.get("client"))
        .and_then(|c| c.get("file"))
    {
        let id = file.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let url = file.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let sha1 = file.get("sha1").and_then(|v| v.as_str());
        if !id.is_empty() && !url.is_empty() {
            let dest = base.join("assets").join("log_configs").join(id);
            if !(dest.is_file() && sha1_matches(&dest, sha1)) {
                download_file(url, &dest, sha1)?;
            }
        }
    }

    progress_cb("Распаковываю нативные библиотеки...", 0);
    _extract_natives(&base, version, &manifest)?;

    Ok(())
}

/// Mirrors `vanilla_launcher._get_asset_index(manifest)`.
fn _get_asset_index(base: &Path, manifest: &Value) -> Result<Value> {
    let index = manifest
        .get("assetIndex")
        .ok_or_else(|| StellariaError::Config("assetIndex missing in version manifest".into()))?;

    let url = index
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| StellariaError::Config("assetIndex.url missing".into()))?;
    let id = index
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| StellariaError::Config("assetIndex.id missing".into()))?;
    let sha1 = index.get("sha1").and_then(|v| v.as_str());

    let cache = base.join("assets").join("indexes").join(format!("{id}.json"));
    if cache.exists() && sha1_matches(&cache, sha1) {
        let data = fs::read_to_string(&cache)?;
        return serde_json::from_str::<Value>(&data)
            .map_err(|e| StellariaError::JsonParse(format!("asset index {id}: {e}")));
    }

    download_file(url, &cache, sha1)?;
    let data = fs::read_to_string(&cache)?;
    serde_json::from_str::<Value>(&data)
        .map_err(|e| StellariaError::JsonParse(format!("asset index {id}: {e}")))
}

/// Ключ natives-классификатора библиотеки для текущей ОС/архитектуры
/// (зеркало `natives.get_natives`).
fn native_classifier_key(lib: &Value) -> String {
    let Some(natives) = lib.get("natives").and_then(|v| v.as_object()) else {
        return String::new();
    };
    let key = match os_key() {
        "windows" => "windows",
        "osx" => "osx",
        _ => "linux",
    };
    let arch_digit = if arch_key() == "x86" { "32" } else { "64" };
    natives
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.replace("${arch}", arch_digit))
        .unwrap_or_default()
}

/// Правила библиотеки как `Vec<Rule>` (пустой список, если правил нет).
fn lib_rules(lib: &Value) -> Vec<Rule> {
    lib.get("rules")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|r| serde_json::from_value::<Rule>(r.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Допустима ли библиотека на текущей платформе (зеркало проверки `rules`
/// в `install.install_libraries`).
fn lib_allowed(lib: &Value) -> bool {
    parse_rule_list(&lib_rules(lib), os_key(), arch_key())
}

/// maven-путь библиотеки внутри `libraries/` (зеркало
/// `_helper.get_library_path`):
///
/// `group:artifact:version[:classifier[@suffix]]` ->
/// `libraries/<group с . заменёнными на />/<artifact>/<version>/<artifact>-<version>[-classifier].<suffix>`
pub(crate) fn maven_name_to_path(libraries: &Path, name: &str) -> Option<PathBuf> {
    let (name_part, suffix) = match name.split_once('@') {
        Some((n, s)) => (n, s),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = name_part.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0];
    let artifact = parts[1];
    let version = parts[2];

    let mut dir = libraries.to_path_buf();
    for part in group.split('.') {
        dir.push(part);
    }
    dir.push(artifact);
    dir.push(version);

    let mut filename = format!("{artifact}-{version}");
    for p in &parts[3..] {
        filename.push('-');
        filename.push_str(p);
    }
    filename.push('.');
    filename.push_str(suffix);

    dir.push(filename);
    Some(dir)
}

/// Путь natives-jar: тот же путь, что и у `jar_path`, но с `-<classifier>`
/// перед расширением.
fn native_jar_path(jar_path: &Path, native: &str) -> PathBuf {
    let stem = jar_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = jar_path
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let new_name = if ext.is_empty() {
        format!("{stem}-{native}")
    } else {
        format!("{stem}-{native}.{ext}")
    };
    jar_path.with_file_name(new_name)
}

/// URL с тем же каталогом, но другим именем файла.
fn url_with_filename(url: &str, filename: &str) -> String {
    match url.rfind('/') {
        Some(idx) => format!("{}/{}", &url[..idx], filename),
        None => format!("{url}/{filename}"),
    }
}

/// Скачать и установить одну библиотеку (зеркало поэлементной логики
/// `install.install_libraries`).
pub fn install_single_library(base: &Path, version: &str, lib: &Value) -> Result<()> {
    if !lib_allowed(lib) {
        return Ok(());
    }
    let Some(name) = lib.get("name").and_then(|v| v.as_str()) else {
        return Ok(());
    };
    let libs = libraries_dir(base);
    let native = native_classifier_key(lib);

    // Новый формат: `downloads.artifact` + `downloads.classifiers.<key>`.
    if let Some(downloads) = lib.get("downloads").and_then(|v| v.as_object()) {
        if let Some(artifact) = downloads.get("artifact").and_then(|v| v.as_object()) {
            let url = artifact.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let path = artifact.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let sha1 = artifact.get("sha1").and_then(|v| v.as_str());
            if !url.is_empty() && !path.is_empty() {
                let dest = libs.join(path);
                if !(dest.is_file() && sha1_matches(&dest, sha1)) {
                    download_file(url, &dest, sha1)?;
                }
            }
        }
        if !native.is_empty() {
            if let Some(classifiers) = downloads.get("classifiers").and_then(|v| v.as_object()) {
                if let Some(class) = classifiers.get(&native).and_then(|v| v.as_object()) {
                    let url = class.get("url").and_then(|v| v.as_str()).unwrap_or("");
                    let sha1 = class.get("sha1").and_then(|v| v.as_str());
                    if !url.is_empty() {
                        if let Some(dest) = maven_name_to_path(&libs, &format!("{name}:{native}")) {
                            if !(dest.is_file() && sha1_matches(&dest, sha1)) {
                                download_file(url, &dest, sha1)?;
                            }
                            extract_jar_to(&dest, &natives_dir(base, version), lib.get("extract"))?;
                        }
                    }
                }
            }
        }
        return Ok(());
    }

    // Старый формат: `url` библиотеки (или дефолтный Mojang) + maven-путь из `name`.
    let base_url = lib
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://libraries.minecraft.net")
        .trim_end_matches('/');
    let Some(dest) = maven_name_to_path(&libs, name) else {
        return Ok(());
    };
    let rel = dest
        .strip_prefix(&libs)
        .unwrap_or(dest.as_path())
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    let url = format!("{base_url}/{rel}");
    if !(dest.is_file() && sha1_matches(&dest, None)) {
        download_file(&url, &dest, None)?;
    }

    // Legacy-нативы: тот же URL, но с `-<classifier>` в имени файла.
    if !native.is_empty() {
        let nat_jar = native_jar_path(&dest, &native);
        if let Some(fname) = nat_jar.file_name().map(|f| f.to_string_lossy().into_owned()) {
            let nat_url = url_with_filename(&url, &fname);
            download_file(&nat_url, &nat_jar, None)?;
            extract_jar_to(&nat_jar, &natives_dir(base, version), lib.get("extract"))?;
        }
    }
    Ok(())
}

/// Установить все библиотеки манифеста в пуле потоков фиксированного размера
/// (зеркало `install.install_libraries`, использующего `ThreadPoolExecutor`).
fn _install_libraries(
    base: &Path,
    version: &str,
    manifest: &Value,
    progress_cb: &(dyn Fn(&str, u64) + Sync),
) -> Result<()> {
    let Some(libs) = manifest.get("libraries").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    if libs.is_empty() {
        return Ok(());
    }

    let total = libs.len();
    let done = Arc::new(AtomicUsize::new(0));
    let errors: Arc<Mutex<Vec<StellariaError>>> = Arc::new(Mutex::new(Vec::new()));

    std::thread::scope(|scope| {
        let chunk_size = (total + 7) / 8;
        // Шаг чаще прежнего (каждые ~2.5% вместо ~5%), чтобы UI не «застывал»
        // на длительных фазах установки.
        let step = (total / 40).max(1);
        for chunk in libs.chunks(chunk_size) {
            let chunk: Vec<Value> = chunk.to_vec();
            let base = base.to_path_buf();
            let version = version.to_string();
            let done = Arc::clone(&done);
            let errors = Arc::clone(&errors);
            scope.spawn(move || {
                for lib in &chunk {
                    if let Err(e) = install_single_library(&base, &version, lib) {
                        errors.lock().unwrap().push(e);
                    }
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n % step == 0 || n == total {
                        progress_cb("Устанавливаю библиотеки...", (n * 100 / total) as u64);
                    }
                }
            });
        }
    });

    first_error(&errors)
}

/// Вернуть первую ошибку пула, если есть (чтобы пользователь увидел реальный текст).
fn first_error(errors: &Mutex<Vec<StellariaError>>) -> Result<()> {
    let mut errs = errors.lock().unwrap();
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.remove(0))
    }
}
/// Скачать все ассеты из индекса (зеркало `install.install_assets`;
/// раскладка объектов: `assets/objects/<2-символьный префикс>/<hash>`).
fn _download_assets(
    base: &Path,
    index_json: &Value,
    progress_cb: &(dyn Fn(&str, u64) + Sync),
) -> Result<()> {
    let Some(objects) = index_json.get("objects").and_then(|v| v.as_object()) else {
        return Ok(());
    };

    // Уникальные хэши (зеркало `set(val["hash"] for val in assets_data["objects"].values())`).
    let mut seen = HashSet::new();
    let mut hashes: Vec<String> = Vec::new();
    for val in objects.values() {
        if let Some(h) = val.get("hash").and_then(|v| v.as_str()) {
            if seen.insert(h.to_string()) {
                hashes.push(h.to_string());
            }
        }
    }
    hashes.sort();
    if hashes.is_empty() {
        return Ok(());
    }

    let total = hashes.len();
    let done = Arc::new(AtomicUsize::new(0));
    let errors: Arc<Mutex<Vec<StellariaError>>> = Arc::new(Mutex::new(Vec::new()));

    std::thread::scope(|scope| {
        let chunk_size = (total + 7) / 8;
        // Шаг чаще прежнего (каждые ~2.5% вместо ~5%), чтобы UI не «застывал»
        // на длительной фазе загрузки ассетов.
        let step = (total / 40).max(1);
        for chunk in hashes.chunks(chunk_size) {
            let chunk: Vec<String> = chunk.to_vec();
            let base = base.to_path_buf();
            let done = Arc::clone(&done);
            let errors = Arc::clone(&errors);
            scope.spawn(move || {
                for hash in &chunk {
                    if hash.len() < 2 {
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if n % step == 0 || n == total {
                            progress_cb("Загружаю ассеты...", (n * 100 / total) as u64);
                        }
                        continue;
                    }
                    let prefix = &hash[..2];
                    let dest = base
                        .join("assets")
                        .join("objects")
                        .join(prefix)
                        .join(hash);
                    // Уже скачанный валидный файл пропускаем (зеркало раннего
                    // возврата `_helper.download_file` при совпадении sha1).
                    if dest.is_file() && sha1_matches(&dest, Some(hash.as_str())) {
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if n % step == 0 || n == total {
                            progress_cb("Загружаю ассеты...", (n * 100 / total) as u64);
                        }
                        continue;
                    }
                    let url = format!("https://resources.download.minecraft.net/{prefix}/{hash}");
                    if let Err(e) = download_file(&url, &dest, Some(hash.as_str())) {
                        errors.lock().unwrap().push(e);
                    }
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n % step == 0 || n == total {
                        progress_cb("Загружаю ассеты...", (n * 100 / total) as u64);
                    }
                }
            });
        }
    });

    first_error(&errors)
}

/// Распаковать нативы всех допустимых библиотек из уже скачанных jar
/// (зеркало `natives.extract_natives`).
fn _extract_natives(base: &Path, version: &str, manifest: &Value) -> Result<()> {
    let Some(libs) = manifest.get("libraries").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    let extract_path = natives_dir(base, version);
    let libs_root = libraries_dir(base);

    for lib in libs {
        if !lib_allowed(lib) {
            continue;
        }
        let Some(name) = lib.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let native = native_classifier_key(lib);
        if native.is_empty() {
            continue;
        }
        let Some(jar) = maven_name_to_path(&libs_root, name) else {
            continue;
        };
        let native_jar = native_jar_path(&jar, &native);
        if native_jar.is_file() {
            extract_jar_to(&native_jar, &extract_path, lib.get("extract"))?;
        }
    }
    Ok(())
}

/// Распаковать jar в целевую папку, пропуская записи-директории, обход
/// `..` и префиксы из `extract.exclude` (зеркало `natives.extract_natives_file`).
fn extract_jar_to(jar: &Path, dest: &Path, extract: Option<&Value>) -> Result<()> {
    let file = fs::File::open(jar)?;
    let mut archive = zip::ZipArchive::new(file)?;

    let excludes: Vec<String> = extract
        .and_then(|e| e.get("exclude"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();

    fs::create_dir_all(dest)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if entry.is_dir() {
            continue;
        }
        if excludes.iter().any(|e| name.starts_with(e.as_str())) {
            continue;
        }
        // Защита от zip-slip: оставляем только Normal-компоненты пути.
        let mut rel = PathBuf::new();
        let mut safe = true;
        for comp in Path::new(&name).components() {
            match comp {
                Component::Normal(c) => rel.push(c),
                _ => {
                    safe = false;
                    break;
                }
            }
        }
        if !safe || rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(&rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut dst = fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut dst)?;
    }
    Ok(())
}
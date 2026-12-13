//! Порт `minecraft_launcher_lib/command.py` — построение команды запуска Minecraft.
//!
//! Помимо самого `command.py` портируются хелперы `_helper.py`
//! (`inherit_json`, `get_classpath_separator`, `parse_single_rule`/`parse_rule_list`
//! с учётом `options`) и `natives.py` (`get_natives`); maven-путь из `name`
//! переиспользуется из [`maven_name_to_path`](crate::mc_engine::install::maven_name_to_path).
//!
//! Отличия от Python (задокументированы):
//! - правило `os.version` на Windows считается через `"10.0"` — что
//!   `sys.getwindowsversion()` возвращает на Win10/11 (манифест совместимости);
//! - при пустом/отсутствующем `arguments.jvm` добавляется `-Djava.library.path`
//!   + `-cp` (Python проверяет наличие ключа; в реальных client.json `jvm`
//!   всегда непустой, а fallback безопаснее);
//! - `runtime.get_executable_path` (авто-поиск рантайма) не портируется:
//!   лаунчер всегда передаёт явный путь через [`crate::java_manager::ensure_java`].

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::errors::{Error, Result};
use crate::mc_engine::client_json::{
    ClientJson, ClientJsonArgument, ClientJsonArgumentValue, ClientJsonLibrary, ClientJsonRule,
};
use crate::mc_engine::install::{libraries_dir, maven_name_to_path, natives_dir};
use crate::mc_engine::rules::current_os_arch;
use crate::mc_engine::types::MinecraftOptions;

/// Путь строкой (для classpath и подстановок `${...}`).
fn path_to_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Разделитель classpath для текущей ОС (зеркало `_helper.get_classpath_separator`).
pub fn classpath_separator() -> &'static str {
    if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    }
}

/// Цифра "32"/"64" для `${arch}` в natives-классификаторах
/// (зеркало `platform.architecture()[0]` в `natives.get_natives`).
fn arch_digit() -> &'static str {
    match current_os_arch().1 {
        "x86" | "x32" | "arm32" => "32",
        _ => "64",
    }
}

/// Версия ОС для правил `os.version` (зеркало `_helper.get_os_version`).
///
/// На Windows зашито `"10.0"`: `sys.getwindowsversion().major.minor` на Win10/11
/// всегда возвращает 10.0 из-за манифеста совместимости приложений.
fn current_os_version() -> String {
    #[cfg(target_os = "windows")]
    {
        "10.0".to_string()
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Python на Linux возвращает `platform.uname().release`; для этого
        // лаунчера (Windows-only) несущественно.
        String::new()
    }
}

/// Python-шный `re.match(pattern, value)` — совпадение regex с начала строки.
fn regex_prefix_match(pattern: &str, value: &str) -> bool {
    match regex::Regex::new(&format!("^{pattern}")) {
        Ok(re) => re.is_match(value),
        // Некорректный regex не блокирует правило (Python бы упал с ошибкой).
        Err(_) => true,
    }
}
/// Часть `MinecraftOptions`, значимая для `parse_single_rule`
/// (зеркало параметра `options` в `_helper.parse_single_rule`).
#[derive(Debug, Clone, Default)]
pub struct RuleContext {
    pub custom_resolution: bool,
    pub demo: bool,
    pub quick_play_path: Option<String>,
    pub quick_play_singleplayer: Option<String>,
    pub quick_play_multiplayer: Option<String>,
    pub quick_play_realms: Option<String>,
}

impl RuleContext {
    pub fn from_options(o: &MinecraftOptions) -> Self {
        Self {
            custom_resolution: o.custom_resolution,
            demo: o.demo,
            quick_play_path: o.quick_play_path.clone(),
            quick_play_singleplayer: o.quick_play_singleplayer.clone(),
            quick_play_multiplayer: o.quick_play_multiplayer.clone(),
            quick_play_realms: o.quick_play_realms.clone(),
        }
    }
}

/// Одно правило из version.json (зеркало `_helper.parse_single_rule`).
///
/// Возвращает `true`, если правило «проходит» (не блокирует). Значения
/// feature-ключей в JSON игнорируются — Python проверяет только наличие ключа.
pub fn parse_single_rule(rule: &ClientJsonRule, ctx: &RuleContext) -> bool {
    let return_value: bool = match rule.action.as_str() {
        "allow" => false,
        "disallow" => true,
        // Неизвестный action в Python дал бы UnboundLocalError;
        // считаем правило непрошедшим.
        _ => return false,
    };

    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            let (cur_os, _) = current_os_arch();
            if (name == "windows" && cur_os != "windows")
                || (name == "osx" && cur_os != "osx")
                || (name == "linux" && cur_os != "linux")
            {
                return return_value;
            }
        }
        if let Some(arch) = &os.arch {
            // Python проверяет только `x86` против 32-bit; прочие значения проходят.
            if arch == "x86" && arch_digit() != "32" {
                return return_value;
            }
        }
        if let Some(version) = &os.version {
            if !regex_prefix_match(version, &current_os_version()) {
                return return_value;
            }
        }
    }

    if let Some(features) = &rule.features {
        for key in features.keys() {
            match key.as_str() {
                "has_custom_resolution" => {
                    if !ctx.custom_resolution {
                        return return_value;
                    }
                }
                "is_demo_user" => {
                    if !ctx.demo {
                        return return_value;
                    }
                }
                "is_quick_play_support" => {
                    if ctx.quick_play_path.is_none() {
                        return return_value;
                    }
                }
                "is_quick_play_singleplayer" => {
                    if ctx.quick_play_singleplayer.is_none() {
                        return return_value;
                    }
                }
                "is_quick_play_multiplayer" => {
                    if ctx.quick_play_multiplayer.is_none() {
                        return return_value;
                    }
                }
                "is_quick_play_realms" => {
                    if ctx.quick_play_realms.is_none() {
                        return return_value;
                    }
                }
                _ => {}
            }
        }
    }

    !return_value
}

/// Список правил (зеркало `_helper.parse_rule_list`): проходит, если
/// проходят ВСЕ правила; пустой список — «проходит» (Python-дефолт).
pub fn parse_rule_list_opts(rules: &[ClientJsonRule], ctx: &RuleContext) -> bool {
    rules.iter().all(|r| parse_single_rule(r, ctx))
}

/// Классификатор natives библиотеки для текущей ОС (зеркало `natives.get_natives`).
fn get_natives(lib: &ClientJsonLibrary) -> String {
    let Some(natives) = lib.natives.as_ref() else {
        return String::new();
    };
    let digit = arch_digit();
    let key = match current_os_arch().0 {
        "windows" => "windows",
        "osx" => "osx",
        _ => "linux",
    };
    natives
        .get(key)
        .map(|s| s.replace("${arch}", digit))
        .unwrap_or_default()
}
/// Имя библиотеки без версии: `org.ow2.asm:asm:9.7.1` -> `org.ow2.asm:asm`
/// (зеркало `_helper._get_lib_name_without_version`).
pub fn lib_name_without_version(lib: &Value) -> Option<String> {
    let name = lib.get("name")?.as_str()?;
    let parts: Vec<&str> = name.split(':').collect();
    // Maven-имя `group:artifact:version` — версия только третья часть;
    // для имени из двух частей срезать нечего.
    if parts.len() >= 3 {
        Some(format!("{}:{}", parts[0], parts[1]))
    } else {
        Some(name.to_string())
    }
}

/// Наследование `inheritsFrom` (зеркало `_helper.inherit_json`).
///
/// Семантика слияния точно как в Python:
/// - `libraries`: список ребёнка + библиотеки родителя, которых нет у ребёнка
///   (сравнение по имени без версии; дубликаты внутри родителя не отсеиваются);
/// - верхний уровень: массивы — `ребёнок + родитель`;
/// - dict+dict: вложенные списки — `родитель[a] + ребёнок[a]` (порядок обратный!);
/// - прочие ключи — значение ребёнка перекрывает родительское.
pub fn inherit_json(original: &Value, path: &Path) -> Result<Value> {
    let inherit_version = original
        .get("inheritsFrom")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::msg("inheritsFrom missing in version json"))?;
    let parent_path = path
        .join("versions")
        .join(inherit_version)
        .join(format!("{inherit_version}.json"));
    let parent_text = fs::read_to_string(&parent_path).map_err(|e| {
        Error::msg(format!(
            "cannot read parent version json {}: {e}",
            parent_path.display()
        ))
    })?;
    let mut new_data: Value = serde_json::from_str(&parent_text)?;

    // Библиотеки: ребёнок + родительские без повторов имени (без версии).
    let child_libs = original
        .get("libraries")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let parent_libs = new_data
        .get("libraries")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut present: HashSet<String> = HashSet::new();
    for lib in &child_libs {
        if let Some(n) = lib_name_without_version(lib) {
            present.insert(n);
        }
    }
    let mut lib_list = child_libs;
    for lib in &parent_libs {
        let n = lib_name_without_version(lib).unwrap_or_default();
        if !present.contains(&n) {
            lib_list.push(lib.clone());
        }
    }
    if let Some(obj) = new_data.as_object_mut() {
        obj.insert("libraries".into(), Value::Array(lib_list));
    }

    // Остальные ключи ребёнка.
    if let (Some(child_obj), Some(new_obj)) = (original.as_object(), new_data.as_object_mut()) {
        for (key, value) in child_obj {
            if key == "libraries" {
                continue;
            }
            let existing = new_obj.get(key).cloned();
            match (value, existing.as_ref()) {
                (Value::Array(cv), Some(Value::Array(nv))) => {
                    let mut merged = cv.clone();
                    merged.extend(nv.clone());
                    new_obj.insert(key.clone(), Value::Array(merged));
                }
                (Value::Object(_), Some(Value::Object(_))) => {
                    let mut parent_dict = existing.unwrap();
                    if let Some(pd) = parent_dict.as_object_mut() {
                        for (a, b) in value.as_object().unwrap_or(&Default::default()) {
                            if let Some(b_list) = b.as_array() {
                                // Python: new_data[key][a] + b (родитель первым).
                                // Отсутствующий `a` в Python дал бы KeyError —
                                // здесь берём пустой список (мягче).
                                let base = pd
                                    .get(a)
                                    .and_then(|v| v.as_array().cloned())
                                    .unwrap_or_default();
                                let mut merged = base;
                                merged.extend(b_list.clone());
                                pd.insert(a.clone(), Value::Array(merged));
                            }
                        }
                    }
                    new_obj.insert(key.clone(), parent_dict);
                }
                _ => {
                    new_obj.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(new_data)
}
/// Classpath: все допустимые библиотеки + jar версии (зеркало
/// `command.get_libraries`). Пути — maven-раскладка из `name`; natives —
/// из `downloads.classifiers.<key>.path` либо maven-путь с `-<classifier>`.
fn get_libraries(data: &ClientJson, base: &Path) -> String {
    let sep = classpath_separator();
    let libs_root = libraries_dir(base);
    let mut parts: Vec<String> = Vec::new();
    let empty_ctx = RuleContext::default();

    for lib in &data.libraries {
        if let Some(rules) = &lib.rules {
            if !parse_rule_list_opts(rules, &empty_ctx) {
                continue;
            }
        }
        // Некорректное maven-имя в Python уронило бы построение; здесь пропускаем.
        if let Some(p) = maven_name_to_path(&libs_root, &lib.name) {
            parts.push(path_to_str(&p));
        }
        let native = get_natives(lib);
        if native.is_empty() {
            continue;
        }
        let classifier_path = lib
            .downloads
            .as_ref()
            .and_then(|d| d.classifiers.as_ref())
            .and_then(|c| c.get(&native))
            .and_then(|a| a.path.as_deref())
            .filter(|p| !p.is_empty());
        if let Some(rel) = classifier_path {
            parts.push(path_to_str(&libs_root.join(rel)));
        } else if let Some(p) = maven_name_to_path(&libs_root, &format!("{}-{}", lib.name, native)) {
            parts.push(path_to_str(&p));
        }
    }

    let jar_name = data.jar.as_deref().unwrap_or(&data.id);
    parts.push(path_to_str(
        &base.join("versions").join(jar_name).join(format!("{jar_name}.jar")),
    ));
    parts.join(sep)
}
/// Подстановки `${...}` в строке аргумента (зеркало `command.replace_arguments`).
///
/// Отличия от Python: неизвестный плейсхолдер заменяется на пустую строку
/// (Python кинул бы KeyError); отсутствующий natives-каталог → `"."`.
fn replace_arguments(
    input: &str,
    data: &ClientJson,
    base: &Path,
    options: &MinecraftOptions,
    classpath: &str,
    natives_directory: &str,
) -> String {
    let mut output = input.to_string();
    // Зеркало `command.replace_arguments` (строки 49-72 command.py).
    let replacements: Vec<(&str, String)> = vec![
        (
            "natives_directory",
            if natives_directory.is_empty() {
                ".".to_string()
            } else {
                natives_directory.to_string()
            },
        ),
        (
            "launcher_name",
            options
                .launcher_name
                .clone()
                .unwrap_or_else(|| "minecraft-launcher-lib".to_string()),
        ),
        (
            "launcher_version",
            options
                .launcher_version
                .clone()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
        ),
        ("classpath", classpath.to_string()),
        ("auth_player_name", options.username.clone()),
        ("version_name", data.id.clone()),
        (
            "game_directory",
            options
                .game_directory
                .as_ref()
                .map(|p| path_to_str(p))
                .unwrap_or_else(|| path_to_str(base)),
        ),
        ("assets_root", path_to_str(&base.join("assets"))),
        (
            "assets_index_name",
            data.assets.clone().unwrap_or_else(|| data.id.clone()),
        ),
        ("auth_uuid", options.uuid.clone()),
        ("auth_access_token", options.token.clone()),
        ("user_type", "msa".to_string()),
        (
            "version_type",
            data.version_type.clone().unwrap_or_default(),
        ),
        ("user_properties", "{}".to_string()),
        (
            "resolution_width",
            options.resolution_width.clone().unwrap_or_else(|| "854".into()),
        ),
        (
            "resolution_height",
            options.resolution_height.clone().unwrap_or_else(|| "480".into()),
        ),
        (
            "game_assets",
            path_to_str(&base.join("assets").join("virtual").join("legacy")),
        ),
        ("auth_session", options.token.clone()),
        ("library_directory", path_to_str(&libraries_dir(base))),
        ("classpath_separator", classpath_separator().to_string()),
        (
            "quickPlayPath",
            options
                .quick_play_path
                .clone()
                .unwrap_or_else(|| "{quickPlayPath}".to_string()),
        ),
        (
            "quickPlaySingleplayer",
            options
                .quick_play_singleplayer
                .clone()
                .unwrap_or_else(|| "{quickPlaySingleplayer}".to_string()),
        ),
        (
            "quickPlayMultiplayer",
            options
                .quick_play_multiplayer
                .clone()
                .unwrap_or_else(|| "{quickPlayMultiplayer}".to_string()),
        ),
        (
            "quickPlayRealms",
            options
                .quick_play_realms
                .clone()
                .unwrap_or_else(|| "{quickPlayRealms}".to_string()),
        ),
    ];
    for (placeholder, value) in replacements {
        output = output.replace(&format!("${{{placeholder}}}"), &value);
    }
    // Python заменил бы весь остаток `${...}` на `"".join(...)`, игнорируя
    // содержимое; для детерминированности подставляем пустую строку.
    while let Some(start) = output.find("${") {
        if let Some(end) = output[start..].find('}') {
            let whole = &output[start..start + end + 1];
            output = output.replace(whole, "");
        } else {
            break;
        }
    }
    output
}
/// Аргументы нового формата `arguments.game`/`arguments.jvm` (зеркало
/// `command.get_arguments`): строковые элементы и элементы с правилами
/// (`rules` и/или `compatibilityRules` — проверяются независимо).
fn get_arguments(
    args: &[ClientJsonArgument],
    data: &ClientJson,
    base: &Path,
    options: &MinecraftOptions,
    classpath: &str,
    natives_directory: &str,
    ctx: &RuleContext,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for arg in args {
        match arg {
            ClientJsonArgument::Plain(s) => out.push(replace_arguments(
                s, data, base, options, classpath, natives_directory,
            )),
            ClientJsonArgument::WithRules(r) => {
                if let Some(cr) = &r.compatibility_rules {
                    if !parse_rule_list_opts(cr, ctx) {
                        continue;
                    }
                }
                if let Some(rs) = &r.rules {
                    if !parse_rule_list_opts(rs, ctx) {
                        continue;
                    }
                }
                match &r.value {
                    ClientJsonArgumentValue::Single(s) => out.push(replace_arguments(
                        s, data, base, options, classpath, natives_directory,
                    )),
                    ClientJsonArgumentValue::Multiple(v) => {
                        for s in v {
                            out.push(replace_arguments(
                                s, data, base, options, classpath, natives_directory,
                            ));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Аргументы старого формата `minecraftArguments` (зеркало
/// `command.get_arguments_string`): split по пробелу + подстановки,
/// затем флаги custom resolution / demo.
fn get_arguments_string(
    data: &ClientJson,
    base: &Path,
    options: &MinecraftOptions,
    classpath: &str,
    natives_directory: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(ma) = &data.minecraft_arguments {
        for v in ma.split(' ') {
            out.push(replace_arguments(
                v, data, base, options, classpath, natives_directory,
            ));
        }
    }
    if options.custom_resolution {
        out.push("--width".to_string());
        out.push(options.resolution_width.as_deref().unwrap_or("854").to_string());
        out.push("--height".to_string());
        out.push(options.resolution_height.as_deref().unwrap_or("480").to_string());
    }
    if options.demo {
        out.push("--demo".to_string());
    }
    out
}
/// Команда запуска Minecraft (зеркало `command.get_minecraft_command`).
///
/// `minecraft_directory` — корень Minecraft (в modpack-потоке это каталог
/// инстанса): внутри лежат `versions/<id>/<id>.json`, `libraries/`, `assets/`.
/// Порядок элементов: java-исполняемый файл → `jvmArguments` из options →
/// JVM-аргументы из client.json (или `-Djava.library.path` + `-cp` + classpath)
/// → log4j-конфиг (опционально) → main class → игровые аргументы →
/// `--server`/`--port`/`--disableMultiplayer`/`--disableChat`.
pub fn get_minecraft_command(
    version: &str,
    minecraft_directory: &Path,
    options: &MinecraftOptions,
) -> Result<Vec<String>> {
    let version_dir = minecraft_directory.join("versions").join(version);
    if !version_dir.is_dir() {
        return Err(Error::VersionNotFound(version.to_string()));
    }
    let json_path = version_dir.join(format!("{version}.json"));
    let raw: Value = serde_json::from_str(&fs::read_to_string(&json_path)?)?;
    let merged = if raw.get("inheritsFrom").is_some() {
        inherit_json(&raw, minecraft_directory)?
    } else {
        raw
    };
    let data: ClientJson = serde_json::from_value(merged)?;

    let natives_directory = options
        .natives_directory
        .as_ref()
        .map(|p| path_to_str(p))
        .unwrap_or_else(|| path_to_str(&natives_dir(minecraft_directory, &data.id)));
    let classpath = get_libraries(&data, minecraft_directory);
    let ctx = RuleContext::from_options(options);

    let mut command: Vec<String> = Vec::new();

    // Java-исполняемый файл.
    if let Some(p) = &options.executable_path {
        command.push(path_to_str(p));
    } else if data.java_version.is_some() {
        // Python ищет рантайм через `runtime.get_executable_path`; наш
        // поток всегда задаёт executable_path, поэтому — дефолтный `java`.
        command.push("java".to_string());
    } else {
        command.push(
            options
                .default_executable_path
                .as_ref()
                .map(|p| path_to_str(p))
                .unwrap_or_else(|| "java".to_string()),
        );
    }

    // JVM-аргументы из options.
    command.extend(options.jvm_arguments.clone());

    // JVM-аргументы из client.json (или fallback на -cp).
    let jvm_args = data.arguments.as_ref().map(|a| &a.jvm);
    match jvm_args {
        Some(jvm) if !jvm.is_empty() => {
            command.extend(get_arguments(
                jvm,
                &data,
                minecraft_directory,
                options,
                &classpath,
                &natives_directory,
                &ctx,
            ));
        }
        _ => {
            command.push(format!("-Djava.library.path={natives_directory}"));
            command.push("-cp".to_string());
            command.push(classpath.clone());
        }
    }

    // Конфиг логирования (зеркало `enableLoggingConfig`).
    if options.enable_logging_config {
        if let Some(logging) = &data.logging {
            if let Some(arg) = &logging.client.argument {
                let logger_file = minecraft_directory
                    .join("assets")
                    .join("log_configs")
                    .join(&logging.client.file.id);
                command.push(arg.replace("${path}", &path_to_str(&logger_file)));
            }
        }
    }

    // Main class.
    command.push(data.main_class.clone().unwrap_or_default());

    // Игровые аргументы: старый формат или новый.
    if data.minecraft_arguments.is_some() {
        command.extend(get_arguments_string(
            &data,
            minecraft_directory,
            options,
            &classpath,
            &natives_directory,
        ));
    } else if let Some(args) = &data.arguments {
        command.extend(get_arguments(
            &args.game,
            &data,
            minecraft_directory,
            options,
            &classpath,
            &natives_directory,
            &ctx,
        ));
    }

    // Быстрое подключение к серверу и флаги отключения.
    if let Some(server) = &options.server {
        command.push("--server".to_string());
        command.push(server.clone());
        if let Some(port) = &options.port {
            command.push("--port".to_string());
            command.push(port.clone());
        }
    }
    if options.disable_multiplayer {
        command.push("--disableMultiplayer".to_string());
    }
    if options.disable_chat {
        command.push("--disableChat".to_string());
    }

    Ok(command)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc_engine::types::MinecraftOptions;

    fn rule(os: Option<crate::mc_engine::client_json::ClientJsonRuleOS>) -> ClientJsonRule {
        ClientJsonRule {
            action: "allow".to_string(),
            os,
            features: None,
        }
    }

    #[test]
    fn classpath_separator_is_platform_specific() {
        let expected = if cfg!(target_os = "windows") {
            ";"
        } else {
            ":"
        };
        assert_eq!(classpath_separator(), expected);
    }

    #[test]
    fn arch_digit_matches_current_arch() {
        assert_eq!(arch_digit(), "64");
    }

    #[test]
    fn allow_rule_passes_on_matching_os() {
        let r = rule(Some(crate::mc_engine::client_json::ClientJsonRuleOS {
            name: Some("windows".to_string()),
            ..Default::default()
        }));
        let expected = cfg!(target_os = "windows");
        assert_eq!(parse_single_rule(&r, &RuleContext::default()), expected);
    }

    #[test]
    fn disallow_rule_flips_result() {
        let mut r = rule(None);
        r.action = "disallow".to_string();
        assert!(!parse_single_rule(&r, &RuleContext::default()));
    }

    #[test]
    fn unknown_action_is_not_passing() {
        let mut r = rule(None);
        r.action = "weird".to_string();
        assert!(!parse_single_rule(&r, &RuleContext::default()));
    }

    #[test]
    fn empty_rule_list_passes() {
        assert!(parse_rule_list_opts(&[], &RuleContext::default()));
    }

    #[test]
    fn feature_key_presence_drives_rule() {
        let mut features = std::collections::HashMap::new();
        features.insert("is_demo_user".to_string(), true);
        let r = ClientJsonRule {
            action: "allow".to_string(),
            os: None,
            features: Some(features),
        };
        let mut ctx = RuleContext::default();
        ctx.demo = false;
        assert!(!parse_single_rule(&r, &ctx));
        ctx.demo = true;
        assert!(parse_single_rule(&r, &ctx));
    }

    #[test]
    fn lib_name_without_version_strips_trailing_part() {
        let v = serde_json::json!({"name": "org.ow2.asm:asm:9.7.1"});
        assert_eq!(
            lib_name_without_version(&v).as_deref(),
            Some("org.ow2.asm:asm")
        );
        let v2 = serde_json::json!({"name": "a:b"});
        assert_eq!(lib_name_without_version(&v2).as_deref(), Some("a:b"));
    }

    #[test]
    fn options_convert_to_rule_context() {
        let mut o = MinecraftOptions::default();
        o.demo = true;
        o.quick_play_multiplayer = Some("play.example".to_string());
        let ctx = RuleContext::from_options(&o);
        assert!(ctx.demo);
        assert_eq!(ctx.quick_play_multiplayer.as_deref(), Some("play.example"));
    }
}

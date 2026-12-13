//! Типы `version.json` Minecraft.
//!
//! Зеркало `minecraft_launcher_lib/_internal_types/shared_types.py`.
//! Все поля сделаны терпимыми к неизвестным ключам и пропущенным значениям
//! (`Option` + `#[serde(default)]`), как в динамическом Python-коде.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Секция `os` правила (зеркало `ClientJsonRuleOS`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientJsonRuleOS {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

/// Правило доступа (зеркало `ClientJsonRule`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonRule {
    /// `"allow"` или `"disallow"`.
    pub action: String,
    #[serde(default)]
    pub os: Option<ClientJsonRuleOS>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

/// Артефакт библиотеки (зеркало `ClientJsonLibraryDownloadsArtifact` /
/// элемента `classifiers`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonLibraryArtifact {
    #[serde(default)]
    pub path: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

/// Секция `downloads` библиотеки (зеркало `ClientJsonLibraryDownloads`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientJsonLibraryDownloads {
    #[serde(default)]
    pub artifact: Option<ClientJsonLibraryArtifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, ClientJsonLibraryArtifact>>,
}

/// Секция `extract` библиотеки (зеркало `ClientJsonLibraryExtract`).
///
/// `exclude` — префиксы имён файлов внутри natives-архива, которые
/// исключаются при распаковке (`natives.extract_natives_file`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientJsonLibraryExtract {
    #[serde(default)]
    pub exclude: Option<Vec<String>>,
    #[serde(default)]
    pub include: Option<Vec<String>>,
}

/// Библиотека (зеркало `ClientJsonLibrary`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonLibrary {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<ClientJsonLibraryDownloads>,
    #[serde(default)]
    pub rules: Option<Vec<ClientJsonRule>>,
    /// Маппинг platform-key -> путь внутри natives-артефакта.
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub extract: Option<ClientJsonLibraryExtract>,
    /// Устаревший способ: URL для скачивания по `name`.
    #[serde(default)]
    pub url: Option<String>,
}

/// Индекс ассетов (зеркало `ClientJsonAssetIndex`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonAssetIndex {
    #[serde(default)]
    pub id: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

/// Файл лога (зеркало `ClientJsonLoggingFile`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonLoggingFile {
    pub id: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

/// Клиентская секция лога (зеркало `ClientJsonLoggingClient`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonLoggingClient {
    #[serde(default)]
    pub argument: Option<String>,
    pub file: ClientJsonLoggingFile,
}

/// Секция `logging` (зеркало `ClientJsonLogging`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonLogging {
    pub client: ClientJsonLoggingClient,
}

/// Скачиваемый объект (зеркало элемента `downloads`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonDownloadObject {
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

/// Секция `downloads` (зеркало `ClientJsonDownloads`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientJsonDownloads {
    #[serde(default)]
    pub client: Option<ClientJsonDownloadObject>,
    #[serde(default)]
    pub server: Option<ClientJsonDownloadObject>,
    #[serde(default)]
    pub windows: Option<ClientJsonDownloadObject>,
}

/// Значение аргумента: либо одна строка, либо список строк
/// (зеркало `ClientJsonArgument["value"]`, который в client.json бывает
/// обоими — см. `command.py::get_arguments`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClientJsonArgumentValue {
    /// Одиночный аргумент, например `"--username"`.
    Single(String),
    /// Список аргументов, например `["--width", "${resolution_width}"]`.
    Multiple(Vec<String>),
}

/// Элемент списка `arguments` (`value` с правилами или обычная строка).
///
/// Зеркало типа `str | ClientJsonArgumentRule` из `shared_types.py`.
/// В Rust это untagged-enum: JSON-строка даёт `Plain`, JSON-объект — `WithRules`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClientJsonArgument {
    /// Обычная строка-аргумент.
    Plain(String),
    /// Аргумент с правилами доступа.
    WithRules(ClientJsonArgumentRule),
}

/// Аргумент с правилами (зеркало `ClientJsonArgumentRule`).
///
/// Правила могут называться `rules` или `compatibilityRules` — в разных
/// client.json используется то или другое (см. `command.py::get_arguments`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonArgumentRule {
    #[serde(default)]
    pub rules: Option<Vec<ClientJsonRule>>,
    #[serde(rename = "compatibilityRules", default)]
    pub compatibility_rules: Option<Vec<ClientJsonRule>>,
    pub value: ClientJsonArgumentValue,
}

/// Секция `arguments` нового формата (зеркало `ClientJsonArguments`
/// / `arguments` из `shared_types.py`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientJsonArguments {
    #[serde(default)]
    pub game: Vec<ClientJsonArgument>,
    #[serde(default)]
    pub jvm: Vec<ClientJsonArgument>,
}

/// Требуемая версия Java (зеркало `ClientJsonJavaVersion`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJsonJavaVersion {
    pub component: String,
    #[serde(rename = "majorVersion", default)]
    pub major_version: Option<i64>,
}

/// `version.json` игры (зеркало `ClientJson`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientJson {
    pub id: String,
    #[serde(rename = "inheritsFrom", default)]
    pub inherits_from: Option<String>,
    #[serde(rename = "type", default)]
    pub version_type: Option<String>,
    #[serde(rename = "releaseTime", default)]
    pub release_time: Option<String>,
    #[serde(rename = "complianceLevel", default)]
    pub compliance_level: Option<i64>,
    #[serde(default)]
    pub libraries: Vec<ClientJsonLibrary>,
    #[serde(rename = "assetIndex", default)]
    pub asset_index: Option<ClientJsonAssetIndex>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub logging: Option<ClientJsonLogging>,
    #[serde(default)]
    pub downloads: Option<ClientJsonDownloads>,
    #[serde(rename = "javaVersion", default)]
    pub java_version: Option<ClientJsonJavaVersion>,
    #[serde(rename = "mainClass", default)]
    pub main_class: Option<String>,
    /// Имя jar-файла внутри `versions/<jar>/<jar>.jar`.
    ///
    /// Присутствует у форкнутых версий (Forge и т.п.); если отсутствует,
    /// используется `id` (см. `command.py::get_libraries`).
    #[serde(default)]
    pub jar: Option<String>,
    /// Аргументы нового формата (`arguments.game` / `arguments.jvm`).
    ///
    /// Отсутствует у старых версий — у них вместо этого `minecraftArguments`.
    #[serde(default)]
    pub arguments: Option<ClientJsonArguments>,
    /// Строка аргументов старого формата (версии до 1.13).
    #[serde(rename = "minecraftArguments", default)]
    pub minecraft_arguments: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Реалистичный фрагмент `version.json` нового формата (1.20.x-style):
    /// `inheritsFrom`, библиотеки с `downloads`/`rules`/`natives`/`extract`,
    /// `arguments.game` со смешанными строками и объектами, `compatibilityRules`,
    /// `javaVersion`, `logging`, `assetIndex`.
    const MODERN_VERSION_JSON: &str = r#"{
        "id": "1.20.1-fabric-0.15.0",
        "inheritsFrom": "1.20.1",
        "type": "release",
        "releaseTime": "2023-12-08T00:00:00Z",
        "complianceLevel": 1,
        "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "javaVersion": { "component": "java-runtime-gamma", "majorVersion": 17 },
        "libraries": [
            {
                "name": "org.lwjgl:lwjgl:3.3.2",
                "downloads": {
                    "artifact": {
                        "path": "org/lwjgl/lwjgl/3.3.2/lwjgl-3.3.2.jar",
                        "sha1": "676d3d3d",
                        "size": 317034,
                        "url": "https://libraries.minecraft.net/org/lwjgl/lwjgl/3.3.2/lwjgl-3.3.2.jar"
                    }
                },
                "rules": [
                    { "action": "allow" },
                    { "action": "disallow", "os": { "name": "osx" } }
                ]
            },
            {
                "name": "org.lwjgl:lwjgl:3.3.2:natives-windows",
                "downloads": {
                    "artifact": {
                        "path": "org/lwjgl/lwjgl/3.3.2/lwjgl-3.3.2-natives-windows.jar",
                        "sha1": "20a4b912",
                        "size": 81073,
                        "url": "https://libraries.minecraft.net/org/lwjgl/lwjgl/3.3.2/lwjgl-3.3.2-natives-windows.jar"
                    }
                },
                "extract": { "exclude": ["META-INF/"] },
                "natives": { "windows": "natives-windows" }
            }
        ],
        "assetIndex": {
            "id": "8",
            "sha1": "cfb9c108",
            "size": 310514,
            "url": "https://piston-meta.mojang.com/v1/packages/cfb9c108/index.json"
        },
        "assets": "8",
        "logging": {
            "client": {
                "argument": "-Dlog4j.configurationFile=${path}",
                "file": {
                    "id": "client-1.12.xml",
                    "sha1": "bd65e715",
                    "size": 886,
                    "url": "https://piston-meta.mojang.com/v1/packages/bd65e715/log4j.xml"
                }
            }
        },
        "arguments": {
            "game": [
                "--username",
                { "value": "--width" },
                "--width",
                {
                    "rules": [ { "action": "allow", "features": { "has_custom_resolution": true } } ],
                    "value": ["--width", "${resolution_width}", "--height", "${resolution_height}"]
                }
            ],
            "jvm": [
                {
                    "compatibilityRules": [ { "action": "allow", "os": { "name": "windows" } } ],
                    "value": "-XX:+UnlockExperimentalVMOptions"
                }
            ]
        }
    }"#;

    /// Фрагмент `version.json` старого формата (до 1.13): без `arguments`,
    /// вместо них строка `minecraftArguments`; библиотека со старым `url`.
    const LEGACY_VERSION_JSON: &str = r#"{
        "id": "1.12.2",
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "minecraftArguments": "--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory} --assetsDir ${assets_root}",
        "assets": "legacy",
        "libraries": [
            {
                "name": "net.minecraft:launchwrapper:1.12",
                "url": "https://libraries.minecraft.net/net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar",
                "rules": [ { "action": "allow" } ]
            }
        ]
    }"#;

    #[test]
    fn parse_modern_version_json() {
        let cj: ClientJson = serde_json::from_str(MODERN_VERSION_JSON).expect("parse modern");
        assert_eq!(cj.id, "1.20.1-fabric-0.15.0");
        assert_eq!(cj.inherits_from.as_deref(), Some("1.20.1"));
        assert_eq!(cj.version_type.as_deref(), Some("release"));
        assert_eq!(cj.compliance_level, Some(1));
        assert_eq!(
            cj.main_class.as_deref(),
            Some("net.fabricmc.loader.impl.launch.knot.KnotClient")
        );
        assert_eq!(cj.jar, None);

        // javaVersion
        let jv = cj.java_version.as_ref().expect("javaVersion");
        assert_eq!(jv.component, "java-runtime-gamma");
        assert_eq!(jv.major_version, Some(17));

        // libraries
        assert_eq!(cj.libraries.len(), 2);
        let lwjgl = &cj.libraries[0];
        let art = lwjgl
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .expect("artifact");
        assert_eq!(art.size, 317034);
        assert_eq!(lwjgl.rules.as_ref().map(|r| r.len()), Some(2));
        let natives = &cj.libraries[1];
        assert_eq!(
            natives.natives.as_ref().and_then(|n| n.get("windows")).map(String::as_str),
            Some("natives-windows")
        );
        assert_eq!(
            natives.extract.as_ref().and_then(|e| e.exclude.as_ref()).map(|v| v.len()),
            Some(1)
        );

        // assetIndex / assets
        assert_eq!(
            cj.asset_index.as_ref().and_then(|a| a.id.as_deref()),
            Some("8")
        );
        assert_eq!(cj.assets.as_deref(), Some("8"));

        // logging
        let log = cj.logging.as_ref().expect("logging");
        assert_eq!(log.client.file.id, "client-1.12.xml");
    }

    #[test]
    fn parse_legacy_version_json() {
        let cj: ClientJson = serde_json::from_str(LEGACY_VERSION_JSON).expect("parse legacy");
        assert_eq!(cj.id, "1.12.2");
        assert!(cj.arguments.is_none());
        let ma = cj.minecraft_arguments.as_ref().expect("minecraftArguments");
        assert!(ma.contains("${auth_player_name}"));

        assert_eq!(cj.libraries.len(), 1);
        // Устаревший способ скачивания по `name` через `url`.
        assert!(cj.libraries[0].downloads.is_none());
        assert!(cj.libraries[0].url.is_some());
        assert!(cj.java_version.is_none());
        assert!(cj.logging.is_none());
    }

    #[test]
    fn parse_modern_arguments() {
        let cj: ClientJson = serde_json::from_str(MODERN_VERSION_JSON).expect("parse modern");
        // arguments: смешанные строки и объекты
        let args = cj.arguments.as_ref().expect("arguments");
        assert_eq!(args.game.len(), 4);
        match &args.game[0] {
            ClientJsonArgument::Plain(s) => assert_eq!(s, "--username"),
            other => panic!("expected Plain, got {other:?}"),
        }
        match &args.game[1] {
            ClientJsonArgument::WithRules(r) => match &r.value {
                ClientJsonArgumentValue::Single(s) => assert_eq!(s, "--width"),
                other => panic!("expected Single, got {other:?}"),
            },
            other => panic!("expected WithRules, got {other:?}"),
        }
        // объект с rules + value-списком
        match &args.game[3] {
            ClientJsonArgument::WithRules(r) => {
                assert_eq!(r.rules.as_ref().map(|v| v.len()), Some(1));
                assert!(r.compatibility_rules.is_none());
                match &r.value {
                    ClientJsonArgumentValue::Multiple(v) => {
                        assert_eq!(v.len(), 4);
                        assert_eq!(v[0], "--width");
                        assert_eq!(v[1], "${resolution_width}");
                    }
                    other => panic!("expected Multiple, got {other:?}"),
                }
            }
            other => panic!("expected WithRules, got {other:?}"),
        }
        // jvm: compatibilityRules + Single value
        match &args.jvm[0] {
            ClientJsonArgument::WithRules(r) => {
                assert_eq!(r.compatibility_rules.as_ref().map(|v| v.len()), Some(1));
                match &r.value {
                    ClientJsonArgumentValue::Single(s) => {
                        assert_eq!(s, "-XX:+UnlockExperimentalVMOptions");
                    }
                    other => panic!("expected Single, got {other:?}"),
                }
            }
            other => panic!("expected WithRules, got {other:?}"),
        }
        // старые поля отсутствуют
        assert!(cj.minecraft_arguments.is_none());
    }

    #[test]
    fn tolerant_to_missing_optional_fields() {
        // Минимальный client.json: только `id` и `libraries`.
        let cj: ClientJson =
            serde_json::from_str(r#"{"id": "test", "libraries": []}"#).expect("parse minimal");
        assert_eq!(cj.id, "test");
        assert!(cj.libraries.is_empty());
        assert!(cj.arguments.is_none());
        assert!(cj.downloads.is_none());

        // Неизвестные ключи не ломают десериализацию.
        let cj: ClientJson = serde_json::from_str(
            r#"{"id": "test", "libraries": [], "unknownField": {"a": 1}}"#,
        )
        .expect("parse with unknown key");
        assert_eq!(cj.id, "test");
    }

    #[test]
    fn roundtrip_modern_version_json() {
        let cj: ClientJson = serde_json::from_str(MODERN_VERSION_JSON).expect("parse");
        let json = serde_json::to_value(&cj).expect("serialize");
        // camelCase-ключи восстановлены
        assert_eq!(json["inheritsFrom"], serde_json::json!("1.20.1"));
        assert_eq!(json["javaVersion"]["majorVersion"], serde_json::json!(17));
        assert_eq!(json["assetIndex"]["id"], serde_json::json!("8"));
        assert_eq!(
            json["mainClass"],
            serde_json::json!("net.fabricmc.loader.impl.launch.knot.KnotClient")
        );
        // arguments.jvm[0].compatibilityRules сохранены
        assert!(json["arguments"]["jvm"][0]["compatibilityRules"].is_array());
        // Обратная десериализация совпадает по ключевым полям.
        let cj2: ClientJson = serde_json::from_value(json).expect("re-parse");
        assert_eq!(cj2.inherits_from, cj.inherits_from);
        assert_eq!(cj2.libraries.len(), cj.libraries.len());
        assert_eq!(cj2.arguments.map(|a| a.game.len()), Some(4));
    }

    #[test]
    fn argument_value_untagged() {
        // Строка -> Single
        let v: ClientJsonArgumentValue = serde_json::from_str(r#""--flag""#).unwrap();
        assert!(matches!(v, ClientJsonArgumentValue::Single(s) if s == "--flag"));
        // Список -> Multiple
        let v: ClientJsonArgumentValue = serde_json::from_str(r#"["--width", "800"]"#).unwrap();
        assert!(matches!(v, ClientJsonArgumentValue::Multiple(_)));
    }
}
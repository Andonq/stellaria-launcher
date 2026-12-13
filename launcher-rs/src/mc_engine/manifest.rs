//! Модели манифеста сборки (modpack) и маркера управления инстансом.
//!
//! Зеркало данных из `launcher/mc_engine.py::sync_modpack`:
//! ответ `api.get_manifest()` (`modpack` / `files` / `external_files`) и
//! файл `.stellaria_managed.json` в каталоге инстанса.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::files::PROTECTED_PLAYER_ROOTS;

/// Запись файла сборки: серверная (`files`) или внешняя/CDN (`external_files`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFileEntry {
    /// Относительный путь внутри инстанса (разделитель — `/` или `\`).
    pub path: String,
    /// Размер в байтах (используется для проверки без хэша).
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    /// Прямой URL — только для `external_files`.
    #[serde(default)]
    pub url: Option<String>,
    /// Резервные URL для `external_files` (перебираются по порядку).
    #[serde(default)]
    pub fallback_urls: Option<Vec<String>>,
}

impl ManifestFileEntry {
    /// Список URL для загрузки: основной + резервные (зеркало `urls` в
    /// `_download_external_entry`), пустые строки отбрасываются.
    pub fn download_urls(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.url.as_deref())
            .flatten()
            .chain(
                self.fallback_urls
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.as_str()),
            )
            .filter(|u| !u.is_empty())
    }
}

/// Информация о сборке из манифеста (поле `modpack`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModpackInfo {
    pub slug: String,
    pub name: String,
    #[serde(rename = "mc_version")]
    pub mc_version: String,
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub lan_mod: Option<String>,
    #[serde(default = "default_revision")]
    pub revision: i64,
    #[serde(default)]
    pub recommended_ram_mb: Option<u32>,
}

fn default_revision() -> i64 {
    1
}

/// Ответ `api.get_manifest()` целиком.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModpackManifest {
    pub modpack: ModpackInfo,
    #[serde(default)]
    pub files: Vec<ManifestFileEntry>,
    #[serde(default)]
    pub external_files: Vec<ManifestFileEntry>,
}

/// Маркер `.stellaria_managed.json` — какие файлы инстанса находятся под
/// управлением лаунчера (зеркало записи в `sync_modpack`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedMarker {
    pub pack_id: String,
    pub revision: i64,
    pub paths: Vec<String>,
}

impl ManagedMarker {
    /// Создать маркер (сортировка путей как в Python: `sorted(new_paths)`).
    pub fn new(pack_id: &str, revision: i64, paths: &BTreeSet<String>) -> Self {
        Self {
            pack_id: pack_id.to_string(),
            revision,
            paths: paths.iter().cloned().collect(),
        }
    }
}

/// Все пути манифеста (серверные + внешние), отсортированные
/// (зеркало `new_paths` + `sorted` в `sync_modpack`).
pub fn manifest_paths(manifest: &ModpackManifest) -> BTreeSet<String> {
    manifest
        .files
        .iter()
        .chain(manifest.external_files.iter())
        .map(|e| e.path.clone())
        .collect()
}

/// Пути, удалённые из манифеста, которые нужно вычистить из инстанса:
/// есть в старом маркере, нет в новом, и не относятся к защищённым корням
/// (зеркало цикла `previous_paths - new_paths`).
pub fn stale_paths(previous: &BTreeSet<String>, manifest: &ModpackManifest) -> Vec<String> {
    let new_paths = manifest_paths(manifest);
    previous
        .difference(&new_paths)
        .filter(|old_rel| {
            let top_part = old_rel.split('/').next().unwrap_or(old_rel);
            !PROTECTED_PLAYER_ROOTS.contains(&top_part)
        })
        .cloned()
        .collect()
}

/// Нормализация пути для сравнения: обратные слеши → `/`, без ведущих `/`.
/// (зеркало нормализации в `_safe_instance_path`).
pub fn normalize_rel_path(rel_path: &str) -> String {
    rel_path.replace('\\', "/").trim().trim_start_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST_JSON: &str = r#"{
        "modpack": {
            "slug": "test-pack",
            "name": "Test Pack",
            "mc_version": "1.20.1",
            "loader": "fabric",
            "loader_version": "0.15.11",
            "lan_mod": "e4mc",
            "revision": 7,
            "recommended_ram_mb": 6144
        },
        "files": [
            {"path": "mods/fabric-api.jar", "size": 2000000, "sha256": "aa"},
            {"path": "config/mod.toml", "size": 100}
        ],
        "external_files": [
            {
                "path": "resourcepacks/shaders.zip",
                "url": "https://cdn.example/a.zip",
                "fallback_urls": ["", "https://mirror.example/a.zip"],
                "size": 5000
            }
        ]
    }"#;

    #[test]
    fn parse_manifest_and_defaults() {
        let m: ModpackManifest = serde_json::from_str(MANIFEST_JSON).unwrap();
        assert_eq!(m.modpack.slug, "test-pack");
        assert_eq!(m.modpack.loader_version.as_deref(), Some("0.15.11"));
        assert_eq!(m.modpack.recommended_ram_mb, Some(6144));
        assert_eq!(m.files.len(), 2);
        assert_eq!(m.external_files.len(), 1);

        // Минимальный манифест: опциональные поля отсутствуют.
        let minimal = r#"{"modpack": {"slug": "s", "name": "n",
            "mc_version": "1.12.2", "loader": "vanilla"}}"#;
        let m: ModpackManifest = serde_json::from_str(minimal).unwrap();
        assert_eq!(m.modpack.revision, 1);
        assert!(m.files.is_empty());
        assert!(m.external_files.is_empty());
        assert_eq!(m.modpack.lan_mod, None);
    }

    #[test]
    fn download_urls_order_and_filtering() {
        let m: ModpackManifest = serde_json::from_str(MANIFEST_JSON).unwrap();
        let entry = &m.external_files[0];
        let urls: Vec<&str> = entry.download_urls().collect();
        assert_eq!(
            urls,
            vec!["https://cdn.example/a.zip", "https://mirror.example/a.zip"]
        );
    }

    #[test]
    fn manifest_paths_and_stale_paths() {
        let m: ModpackManifest = serde_json::from_str(MANIFEST_JSON).unwrap();
        let new_paths = manifest_paths(&m);
        assert!(new_paths.contains("mods/fabric-api.jar"));
        assert!(new_paths.contains("resourcepacks/shaders.zip"));

        // Старый маркер: один файл исчез, два — защищённые корни.
        let previous: BTreeSet<String> = [
            "mods/fabric-api.jar".to_string(),
            "mods/removed-mod.jar".to_string(),
            "saves/world/DIM-1/data.dat".to_string(),
            "options.txt".to_string(),
        ]
        .into_iter()
        .collect();
        let stale = stale_paths(&previous, &m);
        assert_eq!(stale, vec!["mods/removed-mod.jar".to_string()]);
    }

    #[test]
    fn marker_serialization_roundtrip() {
        let m: ModpackManifest = serde_json::from_str(MANIFEST_JSON).unwrap();
        let paths = manifest_paths(&m);
        let marker = ManagedMarker::new("pack-1", m.modpack.revision, &paths);
        let json = serde_json::to_string(&marker).unwrap();
        let back: ManagedMarker = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pack_id, "pack-1");
        assert_eq!(back.revision, 7);
        assert_eq!(back.paths.len(), 3);
    }

    #[test]
    fn normalize_rel_path_variants() {
        assert_eq!(normalize_rel_path(r"config\mod.toml"), "config/mod.toml");
        assert_eq!(normalize_rel_path("/mods/a.jar"), "mods/a.jar");
        assert_eq!(normalize_rel_path("  mods/a.jar  "), "mods/a.jar");
    }
}
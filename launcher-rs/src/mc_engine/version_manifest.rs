// Mirrors `launcher/vanilla_launcher.py`:
//   - get_version_manifest(version)
//   - get_forced_mirrors(version)

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::get_data_dir;
use crate::errors::{Result, StellariaError};
use crate::mc_engine::download::download_file;

const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const PISTON_MC_URL: &str = "https://piston-meta.mojang.com";
const LEGACY_MC_URL: &str = "https://s3.amazonaws.com/Minecraft.Download";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifestEntry {
    pub id: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    #[serde(default)]
    pub latest: LatestVersions,
    #[serde(default)]
    pub versions: Vec<VersionManifestEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LatestVersions {
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub snapshot: String,
}

fn manifest_cache_path() -> PathBuf {
    get_data_dir().join("version_manifest_v2.json")
}

/// Mirrors `vanilla_launcher.get_version_manifest(version)`.
///
/// Returns the full version JSON for `version` (the object pointed to by the
/// version manifest entry), downloading + caching the manifest if needed.
pub fn get_version_manifest(version: &str) -> Result<Value> {
    let manifest = get_version_manifest_list()?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == version)
        .ok_or_else(|| StellariaError::VersionNotFound(version.to_string()))?;

    if entry.url.is_empty() {
        return Err(StellariaError::VersionNotFound(version.to_string()));
    }

    let cache = get_data_dir()
        .join("versions")
        .join(version)
        .join("version_meta.json");
    if cache.exists() {
        let data = fs::read_to_string(&cache)?;
        if let Ok(v) = serde_json::from_str::<Value>(&data) {
            return Ok(v);
        }
    }

    download_file(&entry.url, &cache, None)?;
    let data = fs::read_to_string(&cache)?;
    serde_json::from_str::<Value>(&data).map_err(|e| {
        StellariaError::JsonParse(format!("version manifest {version}: {e}"))
    })
}

/// Fetch + cache the version_manifest_v2.json list.
fn get_version_manifest_list() -> Result<VersionManifest> {
    let cache = manifest_cache_path();
    if cache.exists() {
        if let Ok(data) = fs::read_to_string(&cache) {
            if let Ok(m) = serde_json::from_str::<VersionManifest>(&data) {
                if !m.versions.is_empty() {
                    return Ok(m);
                }
            }
        }
    }

    download_file(VERSION_MANIFEST_URL, &cache, None)?;
    let data = fs::read_to_string(&cache)?;
    serde_json::from_str::<VersionManifest>(&data).map_err(|e| {
        StellariaError::JsonParse(format!("version_manifest_v2: {e}"))
    })
}

/// Mirrors `vanilla_launcher.get_forced_mirrors(version)`.
///
/// Replaces Mojang hostnames in download URLs with a forced mirror so the
/// download survives Mojang outages. Returns `(url, sha1)` pairs for every
/// library artifact / native classifier in the version manifest.
pub fn get_forced_mirrors(version: &str) -> Result<Vec<(String, String)>> {
    let manifest = get_version_manifest(version)?;
    let mirrors = forced_mirror_urls();

    let mut out: Vec<(String, String)> = Vec::new();
    if let Some(libs) = manifest.get("libraries").and_then(|v| v.as_array()) {
        for lib in libs {
            collect_library_urls(lib, &mirrors, &mut out);
        }
    }
    Ok(out)
}

fn forced_mirror_urls() -> Vec<String> {
    // Mirrors Python: PISTON_MC_URL then LEGACY_MC_URL.
    vec![
        PISTON_MC_URL.to_string(),
        LEGACY_MC_URL.to_string(),
    ]
}

/// Recursively collect (url, sha1) pairs for a library's artifact + natives,
/// rewriting Mojang hosts to the configured mirrors.
fn collect_library_urls(lib: &Value, mirrors: &[String], out: &mut Vec<(String, String)>) {
    let Some(downloads) = lib.get("downloads").filter(|v| v.is_object()) else {
        return;
    };

    if let Some(artifact) = downloads.get("artifact").filter(|v| v.is_object()) {
        push_rewritten(artifact, mirrors, out);
    }
    if let Some(classifiers) = downloads.get("classifiers").filter(|v| v.is_object()) {
        if let Some(obj) = classifiers.as_object() {
            for (_, class) in obj {
                if class.is_object() {
                    push_rewritten(class, mirrors, out);
                }
            }
        }
    }
}

fn push_rewritten(entry: &Value, mirrors: &[String], out: &mut Vec<(String, String)>) {
    let Some(url) = entry.get("url").and_then(|v| v.as_str()) else {
        return;
    };
    let sha1 = entry.get("sha1").and_then(|v| v.as_str()).unwrap_or("");

    // Only rewrite URLs that point at a known Mojang host.
    for m in mirrors {
        if url.starts_with(m.as_str()) {
            let rewritten = format!("{}{}", m, &url[m.len()..]);
            out.push((rewritten, sha1.to_string()));
            return;
        }
    }
    // If no mirror host matches, keep the original URL.
    out.push((url.to_string(), sha1.to_string()));
}

/// Path where a vanilla client jar is stored for a given version id.
pub fn version_client_jar_path(base: &Path, version: &str) -> PathBuf {
    base.join("versions").join(version).join(format!("{version}.jar"))
}
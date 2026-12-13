// Mirrors `minecraft_launcher_lib/_helper.py` rule parsing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A single rule entry from a client.json / modloader profile.
///
/// The `os` field uses Mojang's own key names (`name`, `arch`, `version`);
/// unknown fields are ignored, matching the loose Python `dict` typing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<RuleOs>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleOs {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(rename = "version", default)]
    pub version: Option<String>,
}

/// Mirrors `_helper.parse_rule_list(rules, options)`.
///
/// `os_name` is `"windows" | "linux" | "osx"`, `arch` is `"x32" | "x64" | "arm32" | "arm64"`.
pub fn parse_rule_list(rules: &[Rule], os_name: &str, arch: &str) -> bool {
    // No rules -> allow (Python default).
    if rules.is_empty() {
        return true;
    }

    let mut allow = false;
    for rule in rules {
        if let Some(os) = &rule.os {
            if let Some(name) = &os.name {
                if name != os_name {
                    continue;
                }
            }
            if let Some(a) = &os.arch {
                if a != arch {
                    continue;
                }
            }
            // Mojang `version` field is parsed for compatibility but not
            // evaluated here (mirrors Python, which only checks name/arch).
        }
        allow = rule.action == "allow";
    }
    allow
}

/// Convenience: evaluate rules for the *current* platform, mirroring how the
/// command builder calls `parse_rule_list` with no options (default OS/arch).
pub fn parse_rule_list_current(rules: &[Rule]) -> bool {
    let (os_name, arch) = current_os_arch();
    parse_rule_list(rules, os_name, arch)
}

/// The (os_name, arch) pair used across the engine for rule evaluation.
pub fn current_os_arch() -> (&'static str, &'static str) {
    #[cfg(target_os = "windows")]
    {
        ("windows", "x64")
    }
    #[cfg(target_os = "macos")]
    {
        ("osx", "x64")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        ("linux", "x64")
    }
}
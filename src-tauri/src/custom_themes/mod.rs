// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

pub mod watcher;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

pub struct CustomThemesWatcher(#[allow(dead_code)] pub std::sync::Mutex<notify::RecommendedWatcher>);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_theme: Option<String>,
    pub variables: HashMap<String, String>,
}

pub fn themes_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let app_data_dir = crate::app_dirs::app_data_dir(app_handle)
        .map_err(|e| format!("Failed to resolve app data directory: {e}"))?;
    Ok(app_data_dir.join("themes"))
}

pub fn parse_custom_theme(stem: &str, raw_json: &str) -> Option<CustomTheme> {
    let value: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| stem.to_string());

    let name = value
        .get("name")
        .or_else(|| value.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| stem.to_string());

    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let base_theme = value
        .get("baseTheme")
        .or_else(|| value.get("base_theme"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut variables = HashMap::new();
    let vars_obj = value
        .get("variables")
        .or_else(|| value.get("colors"))
        .and_then(|v| v.as_object());

    if let Some(obj) = vars_obj {
        for (k, v) in obj {
            if let Some(val_str) = v.as_str() {
                let key = if k.starts_with("--") {
                    k.clone()
                } else {
                    format!("--{k}")
                };
                variables.insert(key, val_str.to_string());
            }
        }
    }

    Some(CustomTheme {
        id,
        name,
        description,
        base_theme,
        variables,
    })
}

pub fn load_custom_themes(themes_dir: &Path) -> Vec<CustomTheme> {
    let Ok(entries) = std::fs::read_dir(themes_dir) else {
        return Vec::new();
    };

    let mut themes = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }

        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("theme");

        let raw = match std::fs::read_to_string(&path) {
            Ok(r) => r,
            Err(e) => {
                log::warn!("[custom-themes] Failed to read {path:?}: {e}");
                continue;
            }
        };

        match parse_custom_theme(stem, &raw) {
            Some(t) => {
                log::debug!("[custom-themes] Loaded custom theme: {}", t.name);
                themes.push(t);
            }
            None => log::warn!("[custom-themes] Failed to parse custom theme at {path:?}"),
        }
    }

    themes.sort_by(|a, b| a.name.cmp(&b.name));
    themes
}

#[tauri::command]
pub fn get_custom_themes(app_handle: AppHandle) -> Result<Vec<CustomTheme>, String> {
    let dir = themes_dir(&app_handle)?;
    Ok(load_custom_themes(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_theme_with_variables() {
        let json = r##"{
            "name": "Noctalia",
            "baseTheme": "dark",
            "variables": {
                "--background": "#010409",
                "--foreground": "#c9d1d9"
            }
        }"##;

        let theme = parse_custom_theme("Noctalia", json).expect("Failed to parse theme");
        assert_eq!(theme.id, "Noctalia");
        assert_eq!(theme.name, "Noctalia");
        assert_eq!(theme.base_theme.as_deref(), Some("dark"));
        assert_eq!(theme.variables.get("--background").unwrap(), "#010409");
        assert_eq!(theme.variables.get("--foreground").unwrap(), "#c9d1d9");
    }

    #[test]
    fn parses_custom_theme_with_colors_and_prepends_hyphens() {
        let json = r##"{
            "colors": {
                "background": "#000000",
                "primary": "#58a6ff"
            }
        }"##;

        let theme = parse_custom_theme("test-theme", json).expect("Failed to parse theme");
        assert_eq!(theme.id, "test-theme");
        assert_eq!(theme.name, "test-theme");
        assert_eq!(theme.variables.get("--background").unwrap(), "#000000");
        assert_eq!(theme.variables.get("--primary").unwrap(), "#58a6ff");
    }
}

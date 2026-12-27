//! AI provider settings, persisted as JSON in the per-user app config folder
//! (`%APPDATA%\com.gabrielrd.tinkerset\settings.json` on Windows).

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AiSettings {
    /// `offline`, `groq`, `openai`, `ollama` or `custom` (any OpenAI-compatible API).
    pub provider: String,
    pub api_key: String,
    /// Empty means the provider default.
    pub model: String,
    /// Empty means the provider default. Required for `custom`.
    pub base_url: String,
    /// Send up to a few dozen file names with the prompt so the model can infer patterns.
    pub share_file_names: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: "offline".into(),
            api_key: String::new(),
            model: String::new(),
            base_url: String::new(),
            share_file_names: true,
        }
    }
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| format!("Cannot resolve the settings folder: {e}"))?;
    Ok(dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> AiSettings {
    settings_path(app)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &AiSettings) -> Result<(), String> {
    let path = settings_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create the settings folder: {e}"))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("Cannot save settings: {e}"))
}

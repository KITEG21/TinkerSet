mod engine;
mod llm;
mod models;
mod settings;

use std::path::Path;

use tauri::async_runtime::spawn_blocking;
use tauri::AppHandle;

use engine::Engine;
use llm::Interpretation;
use models::{DirectoryInfo, Job, Report};
use settings::AiSettings;

/// How many item names are shared with the AI provider for context.
const SAMPLE_NAMES: usize = 40;

async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn preview_job(job: Job) -> Result<Report, String> {
    blocking(move || Engine::new(&job)?.run(false)).await
}

#[tauri::command]
async fn execute_job(job: Job) -> Result<Report, String> {
    blocking(move || Engine::new(&job)?.run(true)).await
}

#[tauri::command]
async fn scan_directory(path: String) -> Result<DirectoryInfo, String> {
    blocking(move || engine::scan_directory(&path)).await
}

#[tauri::command]
async fn interpret_prompt(app: AppHandle, prompt: String, path: String) -> Result<Interpretation, String> {
    let settings = settings::load(&app);
    let folder = path.clone();
    let names = blocking(move || Ok(sample_names(&folder))).await?;
    llm::interpret(&prompt, &path, &names, &settings).await
}

#[tauri::command]
fn get_settings(app: AppHandle) -> AiSettings {
    settings::load(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: AiSettings) -> Result<(), String> {
    settings::save(&app, &settings)
}

fn sample_names(folder: &str) -> Vec<String> {
    let base = Path::new(folder);
    walkdir::WalkDir::new(base)
        .min_depth(1)
        .max_depth(2)
        .into_iter()
        .flatten()
        .filter_map(|e| e.path().strip_prefix(base).ok().map(|p| p.to_string_lossy().into_owned()))
        .take(SAMPLE_NAMES)
        .collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            preview_job,
            execute_job,
            scan_directory,
            interpret_prompt,
            get_settings,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running TinkerSet");
}

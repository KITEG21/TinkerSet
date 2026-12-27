//! Turns a natural-language request into a [`Job`].
//!
//! Uses any OpenAI-compatible chat API (Groq, OpenAI, Ollama, ...) when configured and
//! falls back to an offline, rule-based interpreter (English and Spanish) otherwise.

use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::engine::parse_size;
use crate::models::{value_list, value_str, Action, Filter, Job};
use crate::settings::AiSettings;

#[derive(Debug, Clone, Serialize)]
pub struct Interpretation {
    pub job: Job,
    /// `ai` when the model answered, `offline` when the rule-based interpreter was used.
    pub source: String,
    pub notice: Option<String>,
}

struct Provider {
    base_url: String,
    model: String,
    api_key: String,
}

fn provider(settings: &AiSettings) -> Result<Provider, String> {
    let (default_url, default_model, needs_key) = match settings.provider.as_str() {
        "groq" => ("https://api.groq.com/openai/v1", "llama-3.3-70b-versatile", true),
        "openai" => ("https://api.openai.com/v1", "gpt-4o-mini", true),
        "ollama" => ("http://127.0.0.1:11434/v1", "llama3.2", false),
        "custom" => ("", "", false),
        other => return Err(format!("Unknown AI provider \"{other}\".")),
    };
    let pick = |value: &str, default: &str| {
        let value = value.trim();
        if value.is_empty() { default.to_string() } else { value.to_string() }
    };
    let p = Provider {
        base_url: pick(&settings.base_url, default_url).trim_end_matches('/').to_string(),
        model: pick(&settings.model, default_model),
        api_key: settings.api_key.trim().to_string(),
    };
    if p.base_url.is_empty() || p.model.is_empty() {
        return Err("Set a base URL and model for the custom provider in AI settings.".into());
    }
    if needs_key && p.api_key.is_empty() {
        return Err("Add an API key in AI settings.".into());
    }
    Ok(p)
}

pub async fn interpret(prompt: &str, path: &str, sample_names: &[String], settings: &AiSettings) -> Result<Interpretation, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("Describe what you want to do first.".into());
    }

    if settings.provider == "offline" {
        return offline(prompt, path, None);
    }

    let names: &[String] = if settings.share_file_names { sample_names } else { &[] };
    match ask_model(prompt, path, names, settings).await.and_then(|raw| validate(raw, path)) {
        Ok(job) => Ok(Interpretation { job, source: "ai".into(), notice: None }),
        Err(err) => offline(prompt, path, Some(format!("AI unavailable ({err}). Used offline rules instead."))),
    }
}

fn offline(prompt: &str, path: &str, notice: Option<String>) -> Result<Interpretation, String> {
    let job = validate(heuristic(prompt, path), path)?;
    if job.filters.is_empty() && job.actions.is_empty() {
        let hint = notice.map(|n| format!("{n} ")).unwrap_or_default();
        return Err(format!(
            "{hint}Could not understand the request offline. Try something like \"move .jpg files to photos\" or configure an AI provider."
        ));
    }
    Ok(Interpretation { job, source: "offline".into(), notice })
}

async fn ask_model(prompt: &str, path: &str, names: &[String], settings: &AiSettings) -> Result<Value, String> {
    let p = provider(settings)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let mut user = format!("Base path: {path}\nUser request: {prompt}\n");
    if !names.is_empty() {
        user.push_str(&format!("Sample of items in the folder:\n- {}\n", names.join("\n- ")));
    }
    user.push_str("Return JSON only with keys: path, filters, actions.");

    let body = json!({
        "model": p.model,
        "temperature": 0.1,
        "messages": [
            { "role": "system", "content": system_prompt() },
            { "role": "user", "content": user },
        ],
    });

    let mut request = client.post(format!("{}/chat/completions", p.base_url)).json(&body);
    if !p.api_key.is_empty() {
        request = request.bearer_auth(&p.api_key);
    }
    let response = request.send().await.map_err(|e| {
        if e.is_connect() {
            format!("cannot reach {}", p.base_url)
        } else if e.is_timeout() {
            "request timed out".into()
        } else {
            e.to_string()
        }
    })?;

    let status = response.status();
    let payload: Value = response.json().await.map_err(|e| format!("invalid response: {e}"))?;
    if !status.is_success() {
        let message = payload.pointer("/error/message").and_then(Value::as_str).unwrap_or("request failed");
        return Err(format!("HTTP {}: {message}", status.as_u16()));
    }

    let content = payload
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or("empty response")?;
    let json_text = extract_json(content).ok_or("the model did not return JSON")?;
    serde_json::from_str(json_text).map_err(|e| format!("invalid JSON from model: {e}"))
}

fn extract_json(content: &str) -> Option<&str> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    (end > start).then(|| &content[start..=end])
}

fn system_prompt() -> &'static str {
    r#"You translate natural language into JSON for a file workflow engine.
Return ONLY valid JSON, no markdown, no explanations.

SCHEMA: {"path": "<base path>", "filters": [...], "actions": [...]}

FILTERS (all must match):
- {"type": "extension", "value": [".mp4", ".mkv"]}
- {"type": "name_contains", "value": "text"}
- {"type": "name_equals", "value": "exact name.ext"}
- {"type": "name_regex", "value": "Season (\\d+)"}   (capture groups can be used in rename templates)
- {"type": "size_gt" | "size_lt", "value": <bytes as integer>}
- {"type": "date_gt" | "date_lt", "value": "YYYY-MM-DD"}   (last modified date)
- {"type": "file_type", "value": "files" | "folders" | "both"}   (default is files only)

ACTIONS (applied in order to each matched item):
- {"type": "rename", "renameMode": "template", "value": "ep_{1}_{name}"}
  placeholders: {1}, {2}... regex captures; {name} current name without extension; {ext} extension.
  The original extension is kept automatically.
- {"type": "rename", "renameMode": "replace", "find": "old", "replace": "new"}
- {"type": "rename", "renameMode": "number_sequential", "value": "1", "padding": 2, "prefix": "ep_", "suffix": ""}
- {"type": "move", "value": "./folder"}
- {"type": "copy", "value": "./folder"}
- {"type": "delete"}   (sends to the recycle bin)

RULES:
- Infer the minimum filters needed. Use the sample file names to build accurate regexes.
- Keep an explicit order given by the user; otherwise rename first, then move/copy, delete last.
- Only use delete when the user clearly asks to delete/remove files.
- Use relative destination folders like "./photos".
- The user may write in Spanish or English.

EXAMPLES:
"rename One Piece episodes to just the number" ->
{"path": ".", "filters": [{"type": "name_regex", "value": "One Piece\\D*(\\d+)"}], "actions": [{"type": "rename", "renameMode": "template", "value": "{1}"}]}
"numera las carpetas de Dragon Ball con 2 dígitos" ->
{"path": ".", "filters": [{"type": "name_contains", "value": "Dragon Ball"}, {"type": "file_type", "value": "folders"}], "actions": [{"type": "rename", "renameMode": "number_sequential", "value": "1", "padding": 2}]}
"copy jpg and png files to backup" ->
{"path": ".", "filters": [{"type": "extension", "value": [".jpg", ".png"]}], "actions": [{"type": "copy", "value": "./backup"}]}
"delete files older than 2023-01-01" ->
{"path": ".", "filters": [{"type": "date_lt", "value": "2023-01-01"}], "actions": [{"type": "delete"}]}
"#
}

// ---------------------------------------------------------------------------
// Validation: whatever the source, only well-formed, supported jobs get through.
// ---------------------------------------------------------------------------

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn get_str(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key).map(value_str).unwrap_or_default()
}

fn validate(raw: Value, path: &str) -> Result<Job, String> {
    let obj = raw.as_object().ok_or("expected a JSON object")?;
    let filters = obj.get("filters").and_then(Value::as_array).cloned().unwrap_or_default();
    let actions = obj.get("actions").and_then(Value::as_array).cloned().unwrap_or_default();

    let mut job = Job { path: path.to_string(), filters: Vec::new(), actions: Vec::new() };

    for item in &filters {
        let item = item.as_object().ok_or("each filter must be an object")?;
        let kind = get_str(item, "type");
        let raw_value = item.get("value").cloned().unwrap_or(Value::Null);
        let value = match kind.as_str() {
            "extension" => json!(value_list(&raw_value)
                .iter()
                .map(|e| format!(".{}", e.trim_start_matches(['*', '.']).to_lowercase()))
                .collect::<Vec<_>>()),
            "name_contains" | "name_equals" | "name_regex" | "date_gt" | "date_lt" => json!(value_str(&raw_value)),
            "size_gt" | "size_lt" => {
                let bytes = parse_size(&value_str(&raw_value)).ok_or_else(|| format!("invalid size for {kind}"))?;
                json!(format_size(bytes))
            }
            "file_type" => {
                let v = value_str(&raw_value).to_lowercase();
                json!(if ["files", "folders", "both"].contains(&v.as_str()) { v } else { "files".into() })
            }
            other => return Err(format!("unsupported filter type \"{other}\"")),
        };
        if kind == "name_regex" {
            Regex::new(&value_str(&value)).map_err(|_| "invalid regex in filter")?;
        }
        job.filters.push(Filter { kind, value });
    }

    for item in &actions {
        let item = item.as_object().ok_or("each action must be an object")?;
        let kind = get_str(item, "type");
        let action = match kind.as_str() {
            "rename" => validate_rename(item)?,
            "move" | "copy" => {
                let dest = get_str(item, "value");
                if dest.is_empty() {
                    return Err(format!("{kind} needs a destination"));
                }
                Action { kind, value: json!(dest), ..Default::default() }
            }
            "delete" => Action { kind, ..Default::default() },
            other => return Err(format!("unsupported action type \"{other}\"")),
        };
        job.actions.push(action);
    }

    Ok(job)
}

fn validate_rename(item: &Map<String, Value>) -> Result<Action, String> {
    let mode = get_str(item, "renameMode");
    let find = get_str(item, "find");
    let mode = if mode.is_empty() { if find.is_empty() { "template".to_string() } else { "replace".to_string() } } else { mode };

    match mode.as_str() {
        "number_sequential" => {
            let start = get_str(item, "value");
            let start = if start.is_empty() { "1".to_string() } else { start };
            start.parse::<i64>().map_err(|_| "sequential start must be a number")?;
            let padding = item.get("padding").and_then(Value::as_u64).map(|p| p.min(10) as u32).filter(|p| *p > 0);
            let opt = |key: &str| Some(get_str(item, key)).filter(|s| !s.is_empty());
            Ok(Action {
                kind: "rename".into(),
                rename_mode: Some(mode),
                value: json!(start),
                padding,
                prefix: opt("prefix"),
                suffix: opt("suffix"),
                ..Default::default()
            })
        }
        "replace" => {
            if find.is_empty() {
                return Err("replace rename needs text to find".into());
            }
            Ok(Action {
                kind: "rename".into(),
                rename_mode: Some(mode),
                find: Some(find),
                replace: Some(get_str(item, "replace")),
                ..Default::default()
            })
        }
        "template" => {
            static DOUBLE: OnceLock<Regex> = OnceLock::new();
            static PLACEHOLDER: OnceLock<Regex> = OnceLock::new();
            static DESCRIPTIVE: OnceLock<Regex> = OnceLock::new();
            let value = get_str(item, "value");
            // Models sometimes echo the escaped braces from the prompt: {{1}} -> {1}.
            let value = re(&DOUBLE, r"\{\{(\w+)\}\}").replace_all(&value, "{$1}").to_string();
            if !re(&PLACEHOLDER, r"(?i)\{(\d+|name|stem|ext|suffix)\}").is_match(&value) {
                return Err("rename template has no placeholder".into());
            }
            if re(&DESCRIPTIVE, r"(?i)\b(being|their|numbers|rename|renaming|should|instead)\b").is_match(&value) {
                return Err("rename template looks like a description, not a pattern".into());
            }
            Ok(Action { kind: "rename".into(), rename_mode: Some(mode), value: json!(value), ..Default::default() })
        }
        other => Err(format!("unsupported rename mode \"{other}\"")),
    }
}

/// Formats bytes using the largest exact unit, e.g. `10485760` -> `10 MB`.
fn format_size(bytes: u64) -> String {
    const UNITS: [(&str, u64); 3] = [("GB", 1 << 30), ("MB", 1 << 20), ("KB", 1 << 10)];
    UNITS
        .iter()
        .find(|(_, size)| bytes >= *size && bytes % size == 0)
        .map(|(unit, size)| format!("{} {unit}", bytes / size))
        .unwrap_or_else(|| bytes.to_string())
}

// ---------------------------------------------------------------------------
// Offline, rule-based interpreter.
// ---------------------------------------------------------------------------

const QUOTED_OR_WORD: &str = r#"(?:["'“”]([^"'“”]+)["'“”]|([^\s,;"']+))"#;

fn capture_value(caps: &regex::Captures, first: usize) -> Option<String> {
    caps.get(first)
        .or_else(|| caps.get(first + 1))
        .map(|m| m.as_str().trim().trim_end_matches(['.', ',', ';']).to_string())
        .filter(|s| !s.is_empty())
}

fn as_destination(folder: String) -> String {
    let p = std::path::Path::new(&folder);
    if p.is_absolute() || folder.starts_with('.') {
        folder
    } else {
        format!("./{folder}")
    }
}

fn heuristic(prompt: &str, path: &str) -> Value {
    static EPISODE: OnceLock<Regex> = OnceLock::new();
    static EXT_DOT: OnceLock<Regex> = OnceLock::new();
    static EXT_WORD: OnceLock<Regex> = OnceLock::new();
    static NAME_REGEX: OnceLock<Regex> = OnceLock::new();
    static NAME_CONTAINS: OnceLock<Regex> = OnceLock::new();
    static SIZE_GT: OnceLock<Regex> = OnceLock::new();
    static SIZE_LT: OnceLock<Regex> = OnceLock::new();
    static DATE: OnceLock<Regex> = OnceLock::new();
    static SEQUENTIAL: OnceLock<Regex> = OnceLock::new();
    static PADDING: OnceLock<Regex> = OnceLock::new();
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static TEMPLATE: OnceLock<Regex> = OnceLock::new();
    static REPLACE: OnceLock<Regex> = OnceLock::new();
    static STRIP: OnceLock<Regex> = OnceLock::new();
    static MOVE: OnceLock<Regex> = OnceLock::new();
    static COPY: OnceLock<Regex> = OnceLock::new();
    static DELETE: OnceLock<Regex> = OnceLock::new();
    static RENAME_VERB: OnceLock<Regex> = OnceLock::new();

    let lower = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let mut filters: Vec<Value> = Vec::new();
    let mut actions: Vec<Value> = Vec::new();

    // "keep only the episode number" / "quita el texto después del número del episodio"
    if re(&EPISODE, r"(?i)(episode|episodio|cap[ií]tulo).*(remove|quita|elimina|borra|keep only|deja solo)").is_match(prompt)
        && has(&["number", "número", "numero"])
    {
        return json!({
            "path": path,
            "filters": [{ "type": "name_regex", "value": r"^\D*(\d+)" }],
            "actions": [{ "type": "rename", "renameMode": "template", "value": "{1}" }],
        });
    }

    // --- Extensions -------------------------------------------------------
    let mut exts: Vec<String> = Vec::new();
    let groups: [(&[&str], &[&str]); 5] = [
        (&["image", "photo", "picture", "imagen", "foto"], &[".jpg", ".jpeg", ".png", ".gif", ".webp", ".heic"]),
        (&["video", "vídeo", "movie", "película", "pelicula"], &[".mp4", ".mkv", ".avi", ".mov", ".webm"]),
        (&["music", "audio", "song", "música", "musica", "canci"], &[".mp3", ".wav", ".flac", ".m4a", ".ogg"]),
        (&["document", "documento", "text file", "archivos de texto"], &[".pdf", ".doc", ".docx", ".txt", ".md"]),
        (&["compressed", "archive", "comprimido"], &[".zip", ".rar", ".7z"]),
    ];
    for caps in re(&EXT_DOT, r"(?:^|[\s,(])\*?\.([a-z0-9]*[a-z][a-z0-9]{0,4})\b").captures_iter(&lower) {
        exts.push(format!(".{}", &caps[1]));
    }
    for caps in re(&EXT_WORD, r"\b(mp4|mkv|avi|mov|jpe?g|png|gif|webp|pdf|docx?|txt|md|mp3|wav|flac|zip|rar|csv|xlsx?|pptx?|srt)\b").captures_iter(&lower) {
        exts.push(format!(".{}", &caps[1]));
    }
    // Categories ("photos", "videos"...) only when no explicit extension was given,
    // so a destination like "./photos" doesn't widen the filter.
    if exts.is_empty() {
        for (words, list) in groups {
            if has(words) {
                exts.extend(list.iter().map(|s| s.to_string()));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    exts.retain(|e| seen.insert(e.clone()));
    if !exts.is_empty() {
        filters.push(json!({ "type": "extension", "value": exts }));
    }

    // --- Name -------------------------------------------------------------
    let name_regex = format!(r"(?i)(?:regex|regular expression|expresi[oó]n regular|match(?:es|ing)?|coincid\w*)\s+{QUOTED_OR_WORD}");
    let name_contains = format!(r"(?i)(?:contain(?:s|ing)?|includ(?:es|ing)|contiene[n]?|que contengan?|incluyan?|named|llamad[oa]s?)\s+{QUOTED_OR_WORD}");
    if let Some(v) = re(&NAME_REGEX, &name_regex).captures(prompt).and_then(|c| capture_value(&c, 1)) {
        filters.push(json!({ "type": "name_regex", "value": v }));
    } else if let Some(v) = re(&NAME_CONTAINS, &name_contains).captures(prompt).and_then(|c| capture_value(&c, 1)) {
        filters.push(json!({ "type": "name_contains", "value": v }));
    }

    // --- Size -------------------------------------------------------------
    let size = r"\s+(\d+(?:[.,]\d+)?\s*(?:kb|mb|gb|b)?)\b";
    let gt = format!(r"(?i)(?:at least|more than|greater than|bigger than|larger than|over|above|m[aá]s de|mayor(?:es)? (?:de|a)|superior(?:es)? a){size}");
    let lt = format!(r"(?i)(?:at most|less than|smaller than|under|below|menos de|menor(?:es)? (?:de|a)|inferior(?:es)? a){size}");
    if let Some(c) = re(&SIZE_GT, &gt).captures(prompt) {
        filters.push(json!({ "type": "size_gt", "value": c[1].to_string() }));
    } else if let Some(c) = re(&SIZE_LT, &lt).captures(prompt) {
        filters.push(json!({ "type": "size_lt", "value": c[1].to_string() }));
    }

    // --- Date -------------------------------------------------------------
    if let Some(c) = re(&DATE, r"(?i)(before|older than|antes del?|anteriores a|after|newer than|despu[eé]s del?|posteriores a|since|desde)\s+(\d{4}-\d{2}-\d{2})").captures(prompt) {
        let before = ["before", "older", "antes", "anterior"].iter().any(|w| c[1].to_lowercase().starts_with(w));
        filters.push(json!({ "type": if before { "date_lt" } else { "date_gt" }, "value": c[2].to_string() }));
    }

    // --- Files / folders --------------------------------------------------
    if has(&["only folders", "folders only", "just folders", "solo carpetas", "sólo carpetas", "only directories"]) || (has(&["folder", "carpeta"]) && has(&["rename", "renombra", "numera", "number"]) && !has(&["file", "archivo"])) {
        filters.push(json!({ "type": "file_type", "value": "folders" }));
    } else if has(&["files and folders", "folders and files", "archivos y carpetas", "carpetas y archivos"]) {
        filters.push(json!({ "type": "file_type", "value": "both" }));
    }

    // --- Rename -----------------------------------------------------------
    let replace = format!(r#"(?i)(?:replace|reemplaza\w*|sustituye|cambia)\s+{QUOTED_OR_WORD}\s+(?:with|by|por|con)\s+["'“”]?([^"'“”]*)["'“”]?"#);
    let strip = format!(r"(?i)(?:remove|strip|quita\w*|elimina\w*|borra\w*)\s+{QUOTED_OR_WORD}\s+(?:from|de|del)\s+(?:the\s+|los\s+|las\s+)?(?:names?|nombres?|file ?names?)");
    let renaming = re(&RENAME_VERB, r"(?i)\b(rename|renombr\w*|cambia\w* (?:el )?nombre)").is_match(prompt);
    let mut stripped = false;

    if let Some(c) = re(&STRIP, &strip).captures(prompt) {
        if let Some(find) = capture_value(&c, 1) {
            actions.push(json!({ "type": "rename", "renameMode": "replace", "find": find, "replace": "" }));
            stripped = true;
        }
    } else if let Some(c) = re(&REPLACE, &replace).captures(prompt) {
        if let Some(find) = capture_value(&c, 1) {
            let with = c.get(3).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            actions.push(json!({ "type": "rename", "renameMode": "replace", "find": find, "replace": with }));
        }
    } else if re(&SEQUENTIAL, r"(?i)\b(number(?:ed)?|numbers|numera\w*|sequential(?:ly)?|secuencial\w*|consecutiv\w*)\b").is_match(prompt)
        && (renaming || has(&["numera", "number the", "number them"]))
    {
        let padding = re(&PADDING, r"(?i)(\d+)\s*(?:digits?|d[ií]gitos?|cifras?)")
            .captures(prompt)
            .and_then(|c| c[1].parse::<u64>().ok())
            .unwrap_or(0);
        let mut action = json!({ "type": "rename", "renameMode": "number_sequential", "value": "1" });
        if padding > 0 {
            action["padding"] = json!(padding);
        }
        if let Some(prefix) = re(&PREFIX, &format!(r"(?i)(?:prefix|prefijo)\s+{QUOTED_OR_WORD}")).captures(prompt).and_then(|c| capture_value(&c, 1)) {
            action["prefix"] = json!(prefix);
        }
        actions.push(action);
    } else if renaming {
        let template = r#"(?i)\b(?:to|as|a|como)\s+(?:["'“”]([^"'“”]+)["'“”]|(\S*\{[^}\s]+\}\S*))"#;
        if let Some(value) = re(&TEMPLATE, template).captures(prompt).and_then(|c| capture_value(&c, 1)) {
            let value = if value.contains('{') { value } else { format!("{value} {{name}}") };
            actions.push(json!({ "type": "rename", "renameMode": "template", "value": value }));
        }
    }

    // --- Move / copy ------------------------------------------------------
    let target = format!(r"\b(?:into|to|hacia|dentro de|a)\s+(?:the\s+|la\s+|el\s+|una?\s+)?(?:folder\s+|carpeta\s+|directory\s+|directorio\s+)?{QUOTED_OR_WORD}");
    let move_re = format!(r"(?i)\b(?:move|organi[sz]e|sort|put|mueve|mover|organiza\w*|ordena\w*|pon|lleva)\b.*?{target}");
    let copy_re = format!(r"(?i)\b(?:copy|duplicate|back ?up|copia\w*|duplica\w*|respalda\w*)\b.*?{target}");
    if let Some(dest) = re(&COPY, &copy_re).captures(prompt).and_then(|c| capture_value(&c, 1)) {
        actions.push(json!({ "type": "copy", "value": as_destination(dest) }));
    }
    if let Some(dest) = re(&MOVE, &move_re).captures(prompt).and_then(|c| capture_value(&c, 1)) {
        actions.push(json!({ "type": "move", "value": as_destination(dest) }));
    }

    // --- Delete (only when explicit) ----------------------------------------
    if !stripped && re(&DELETE, r"(?i)\b(delete|remove|trash|erase|elimina\w*|borra\w*|suprime\w*|tira\w*)\b").is_match(prompt) {
        actions.push(json!({ "type": "delete" }));
    }

    json!({ "path": path, "filters": filters, "actions": actions })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(prompt: &str) -> Job {
        validate(heuristic(prompt, "C:/data"), "C:/data").unwrap()
    }

    fn kinds(job: &Job) -> (Vec<&str>, Vec<&str>) {
        (
            job.filters.iter().map(|f| f.kind.as_str()).collect(),
            job.actions.iter().map(|a| a.kind.as_str()).collect(),
        )
    }

    #[test]
    fn moves_images_by_extension() {
        let job = run("move all .jpg and png files to photos");
        assert_eq!(kinds(&job), (vec!["extension"], vec!["move"]));
        assert_eq!(job.filters[0].value, json!([".jpg", ".png"]));
        assert_eq!(job.actions[0].value, json!("./photos"));
    }

    #[test]
    fn spanish_copy_with_size() {
        let job = run("copia los videos de más de 100 MB a respaldo");
        assert_eq!(kinds(&job), (vec!["extension", "size_gt"], vec!["copy"]));
        assert_eq!(job.filters[1].value, json!("100 MB"));
        assert_eq!(job.actions[0].value, json!("./respaldo"));
    }

    #[test]
    fn delete_old_files() {
        let job = run("delete pdf files older than 2023-01-01");
        assert_eq!(kinds(&job), (vec!["extension", "date_lt"], vec!["delete"]));
    }

    #[test]
    fn sequential_numbering_with_padding() {
        let job = run("numera las carpetas con 3 dígitos");
        assert_eq!(kinds(&job), (vec!["file_type"], vec!["rename"]));
        assert_eq!(job.actions[0].padding, Some(3));
    }

    #[test]
    fn replace_text_in_names() {
        let job = run(r#"replace "One Piece" with "OP""#);
        assert_eq!(job.actions[0].find.as_deref(), Some("One Piece"));
        assert_eq!(job.actions[0].replace.as_deref(), Some("OP"));
    }

    #[test]
    fn strip_text_does_not_delete() {
        let job = run(r#"remove "[1080p]" from the names"#);
        assert_eq!(kinds(&job).1, vec!["rename"]);
    }

    #[test]
    fn model_output_is_normalized() {
        let raw = json!({
            "path": "elsewhere",
            "filters": [{ "type": "extension", "value": "MP4, mkv" }, { "type": "size_gt", "value": 1048576 }],
            "actions": [{ "type": "rename", "value": "ep_{{1}}" }]
        });
        let job = validate(raw, "C:/data").unwrap();
        assert_eq!(job.path, "C:/data");
        assert_eq!(job.filters[0].value, json!([".mp4", ".mkv"]));
        assert_eq!(job.filters[1].value, json!("1 MB"));
        assert_eq!(job.actions[0].value, json!("ep_{1}"));
    }

    #[test]
    fn unsupported_output_is_rejected() {
        assert!(validate(json!({ "filters": [{ "type": "owner" }], "actions": [] }), ".").is_err());
        assert!(validate(json!({ "filters": [], "actions": [{ "type": "rename", "value": "rename the files" }] }), ".").is_err());
    }

    #[test]
    fn json_is_extracted_from_chatty_output() {
        assert_eq!(extract_json("Sure! ```json\n{\"a\": 1}\n```"), Some("{\"a\": 1}"));
        assert_eq!(extract_json("no json"), None);
    }
}

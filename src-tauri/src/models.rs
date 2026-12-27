//! Data types shared between the frontend (via Tauri IPC) and the engine.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single filter condition. `kind` is one of:
/// `extension`, `name_equals`, `name_contains`, `name_regex`,
/// `size_gt`, `size_lt`, `date_gt`, `date_lt`, `file_type`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Filter {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub value: Value,
}

/// A single action applied, in order, to every matched item.
/// `kind` is one of `rename`, `move`, `copy`, `delete`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub value: Value,
    /// `template`, `replace` or `number_sequential` (rename only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub path: String,
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    /// Matched by the filters (preview).
    Matched,
    /// Not matched by the filters.
    Ignored,
    /// Actions applied successfully (execution).
    Done,
    /// Something went wrong for this item.
    Error,
}

/// One row of a preview or execution report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Path of the item relative to the job folder.
    pub original: String,
    pub status: EntryStatus,
    pub is_dir: bool,
    /// Final location of the item (relative to the job folder when inside it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// Copies created along the way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<String>,
    /// The item ends up in the recycle bin.
    #[serde(default)]
    pub deleted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub entries: Vec<Entry>,
    pub matched: usize,
    pub total: usize,
    pub errors: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryInfo {
    pub path: String,
    pub file_count: usize,
    pub folder_count: usize,
}

/// Reads a JSON value as a trimmed string (numbers are stringified).
pub fn value_str(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Array(items) => items.iter().map(value_str).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

/// Reads a JSON value as a list of strings, splitting comma separated text.
pub fn value_list(value: &Value) -> Vec<String> {
    let raw: Vec<String> = match value {
        Value::Array(items) => items.iter().map(value_str).collect(),
        other => value_str(other).split(',').map(str::to_string).collect(),
    };
    raw.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

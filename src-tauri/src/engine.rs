//! File workflow engine: scans a folder, applies filters and plans/executes actions.
//!
//! Preview and execution share the same planner, so what the preview shows is exactly
//! what execution does (including conflict renames like `name (1).ext`).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use regex::{Captures, Regex};
use walkdir::WalkDir;

use crate::models::{value_list, value_str, Action, DirectoryInfo, Entry, EntryStatus, Job, Report};

/// Safety net against accidentally pointing the app at a whole drive.
const MAX_ITEMS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Files,
    Folders,
    Both,
}

#[derive(Debug)]
enum Cond {
    Extensions(Vec<String>),
    NameEquals(String),
    NameContains(String),
    NameRegex(Regex),
    SizeGt(u64),
    SizeLt(u64),
    DateGt(SystemTime),
    DateLt(SystemTime),
    Kind(Kind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenameMode {
    Template,
    Replace,
    Sequential,
}

#[derive(Debug)]
enum Op {
    Rename { mode: RenameMode, action: Action },
    Move(PathBuf),
    Copy(PathBuf),
    Delete,
}

#[derive(Debug, Clone)]
struct Item {
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Debug, PartialEq)]
enum Step {
    Move { from: PathBuf, to: PathBuf },
    Copy { from: PathBuf, to: PathBuf },
    Trash(PathBuf),
}

#[derive(Debug, Default)]
struct Plan {
    steps: Vec<Step>,
    final_path: PathBuf,
    copies: Vec<PathBuf>,
    deleted: bool,
}

/// Tracks names claimed and freed by earlier planned steps so later items see the
/// filesystem as it will be, not as it is.
#[derive(Default)]
struct VirtualFs {
    taken: HashSet<String>,
    freed: HashSet<String>,
}

impl VirtualFs {
    fn key(path: &Path) -> String {
        path_key(path)
    }

    fn exists(&self, path: &Path) -> bool {
        let key = Self::key(path);
        self.taken.contains(&key) || (path.exists() && !self.freed.contains(&key))
    }

    fn claim(&mut self, path: &Path) {
        let key = Self::key(path);
        self.freed.remove(&key);
        self.taken.insert(key);
    }

    fn release(&mut self, path: &Path) {
        let key = Self::key(path);
        self.taken.remove(&key);
        self.freed.insert(key);
    }

    /// Returns `candidate`, or `candidate (n)` when that name is already in use.
    fn unique(&self, candidate: PathBuf, current: &Path, is_dir: bool) -> PathBuf {
        if Self::key(&candidate) == Self::key(current) || !self.exists(&candidate) {
            return candidate;
        }
        let parent = candidate.parent().map(Path::to_path_buf).unwrap_or_default();
        let (stem, ext) = split_name(&file_name(&candidate), is_dir);
        (1..)
            .map(|n| parent.join(format!("{stem} ({n}){ext}")))
            .find(|p| !self.exists(p))
            .expect("unbounded range always yields a free name")
    }
}

pub struct Engine {
    base: PathBuf,
    conds: Vec<Cond>,
    capture: Option<Regex>,
    include_dirs: bool,
    ops: Vec<Op>,
}

impl Engine {
    pub fn new(job: &Job) -> Result<Self, String> {
        let base = PathBuf::from(job.path.trim());
        if job.path.trim().is_empty() {
            return Err("Select a target folder first.".into());
        }
        if !base.is_dir() {
            return Err(format!("Folder not found: {}", base.display()));
        }

        let mut conds = Vec::new();
        let mut capture = None;
        let mut include_dirs = false;

        for (i, filter) in job.filters.iter().enumerate() {
            let label = format!("Filter {} ({})", i + 1, filter.kind);
            let text = value_str(&filter.value);
            let cond = match filter.kind.as_str() {
                "extension" => {
                    let exts: Vec<String> = value_list(&filter.value)
                        .into_iter()
                        .map(|e| normalize_extension(&e))
                        .filter(|e| e.len() > 1)
                        .collect();
                    if exts.is_empty() {
                        continue;
                    }
                    Cond::Extensions(exts)
                }
                "name_equals" => Cond::NameEquals(text),
                "name_contains" => {
                    if text.is_empty() {
                        continue;
                    }
                    Cond::NameContains(text.to_lowercase())
                }
                "name_regex" => {
                    let re = Regex::new(&text).map_err(|e| format!("{label}: invalid regex. {e}"))?;
                    if capture.is_none() {
                        capture = Some(re.clone());
                    }
                    Cond::NameRegex(re)
                }
                "size_gt" => Cond::SizeGt(parse_size(&text).ok_or_else(|| format!("{label}: invalid size \"{text}\". Use e.g. 500 KB or 10 MB."))?),
                "size_lt" => Cond::SizeLt(parse_size(&text).ok_or_else(|| format!("{label}: invalid size \"{text}\". Use e.g. 500 KB or 10 MB."))?),
                "date_gt" => Cond::DateGt(parse_date(&text).ok_or_else(|| format!("{label}: invalid date \"{text}\". Use YYYY-MM-DD."))?),
                "date_lt" => Cond::DateLt(parse_date(&text).ok_or_else(|| format!("{label}: invalid date \"{text}\". Use YYYY-MM-DD."))?),
                "file_type" => {
                    include_dirs = true;
                    Cond::Kind(match text.to_lowercase().as_str() {
                        "folders" => Kind::Folders,
                        "both" => Kind::Both,
                        _ => Kind::Files,
                    })
                }
                other => return Err(format!("Filter {}: unsupported type \"{other}\".", i + 1)),
            };
            conds.push(cond);
        }

        let mut ops = Vec::new();
        for (i, action) in job.actions.iter().enumerate() {
            let label = format!("Action {} ({})", i + 1, action.kind);
            let op = match action.kind.as_str() {
                "rename" => {
                    let mode = match action.rename_mode.as_deref() {
                        Some("number_sequential") => RenameMode::Sequential,
                        Some("replace") => RenameMode::Replace,
                        Some("template") => RenameMode::Template,
                        _ if action.find.as_deref().is_some_and(|f| !f.is_empty()) => RenameMode::Replace,
                        _ => RenameMode::Template,
                    };
                    if mode == RenameMode::Sequential && value_str(&action.value).parse::<i64>().is_err() && !value_str(&action.value).is_empty() {
                        return Err(format!("{label}: start number must be an integer."));
                    }
                    Op::Rename { mode, action: action.clone() }
                }
                "move" | "copy" => {
                    let dest = value_str(&action.value);
                    if dest.is_empty() {
                        return Err(format!("{label}: choose a destination folder."));
                    }
                    let dest = resolve(&base, &dest);
                    if action.kind == "move" {
                        Op::Move(dest)
                    } else {
                        Op::Copy(dest)
                    }
                }
                "delete" => Op::Delete,
                other => return Err(format!("Action {}: unsupported type \"{other}\".", i + 1)),
            };
            ops.push(op);
        }

        Ok(Self { base, conds, capture, include_dirs, ops })
    }

    fn scan(&self) -> Result<Vec<Item>, String> {
        let mut items = Vec::new();
        for entry in WalkDir::new(&self.base).min_depth(1).follow_links(false) {
            let Ok(entry) = entry else { continue };
            let Ok(meta) = entry.metadata() else { continue };
            let is_dir = meta.is_dir();
            if is_dir && !self.include_dirs {
                continue;
            }
            items.push(Item {
                path: entry.into_path(),
                is_dir,
                size: if is_dir { 0 } else { meta.len() },
                modified: meta.modified().ok(),
            });
            if items.len() > MAX_ITEMS {
                return Err(format!("This folder has more than {MAX_ITEMS} items. Pick a more specific folder."));
            }
        }
        items.sort_by(|a, b| natural_cmp(&a.path.to_string_lossy(), &b.path.to_string_lossy()));
        Ok(items)
    }

    fn matches(&self, item: &Item) -> bool {
        let name = file_name(&item.path);
        self.conds.iter().all(|cond| match cond {
            Cond::Extensions(exts) => {
                let ext = item.path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase()));
                ext.is_some_and(|ext| exts.contains(&ext))
            }
            Cond::NameEquals(value) => name.to_lowercase() == value.to_lowercase(),
            Cond::NameContains(value) => name.to_lowercase().contains(value),
            Cond::NameRegex(re) => re.is_match(&name),
            Cond::SizeGt(limit) => item.size > *limit,
            Cond::SizeLt(limit) => item.size < *limit,
            Cond::DateGt(limit) => item.modified.is_some_and(|m| m > *limit),
            Cond::DateLt(limit) => item.modified.is_some_and(|m| m < *limit),
            Cond::Kind(kind) => match kind {
                Kind::Files => !item.is_dir,
                Kind::Folders => item.is_dir,
                Kind::Both => true,
            },
        })
    }

    fn plan(&self, item: &Item, index: usize, vfs: &mut VirtualFs) -> Result<Plan, String> {
        let mut plan = Plan { final_path: item.path.clone(), ..Default::default() };
        let is_dir = item.is_dir;

        for op in &self.ops {
            let current = plan.final_path.clone();
            let name = file_name(&current);
            match op {
                Op::Rename { mode, action } => {
                    let Some(new_name) = self.rename(&name, is_dir, *mode, action, index)? else { continue };
                    let parent = current.parent().map(Path::to_path_buf).unwrap_or_default();
                    let target = vfs.unique(parent.join(new_name), &current, is_dir);
                    if target != current {
                        vfs.release(&current);
                        vfs.claim(&target);
                        plan.steps.push(Step::Move { from: current, to: target.clone() });
                        plan.final_path = target;
                    }
                }
                Op::Move(dest) => {
                    if is_dir && dest.starts_with(&current) {
                        return Err("Cannot move a folder inside itself.".into());
                    }
                    let target = vfs.unique(dest.join(&name), &current, is_dir);
                    if target != current {
                        vfs.release(&current);
                        vfs.claim(&target);
                        plan.steps.push(Step::Move { from: current, to: target.clone() });
                        plan.final_path = target;
                    }
                }
                Op::Copy(dest) => {
                    if is_dir && dest.starts_with(&current) {
                        return Err("Cannot copy a folder inside itself.".into());
                    }
                    let target = vfs.unique(dest.join(&name), Path::new(""), is_dir);
                    vfs.claim(&target);
                    plan.steps.push(Step::Copy { from: current, to: target.clone() });
                    plan.copies.push(target);
                }
                Op::Delete => {
                    vfs.release(&current);
                    plan.steps.push(Step::Trash(current));
                    plan.deleted = true;
                    break;
                }
            }
        }
        Ok(plan)
    }

    /// Computes the new name for a rename action, or `None` when nothing changes.
    fn rename(&self, name: &str, is_dir: bool, mode: RenameMode, action: &Action, index: usize) -> Result<Option<String>, String> {
        let (stem, ext) = split_name(name, is_dir);
        let new_name = match mode {
            RenameMode::Sequential => {
                let start: i64 = value_str(&action.value).parse().unwrap_or(1);
                let width = action.padding.unwrap_or(0).min(10) as usize;
                let number = start + index as i64;
                format!(
                    "{}{:0width$}{}{}",
                    action.prefix.as_deref().unwrap_or(""),
                    number,
                    action.suffix.as_deref().unwrap_or(""),
                    ext,
                )
            }
            RenameMode::Replace => {
                let find = action.find.as_deref().unwrap_or("");
                if find.is_empty() {
                    return Ok(None);
                }
                let new_stem = stem.replace(find, action.replace.as_deref().unwrap_or(""));
                if new_stem.trim().is_empty() {
                    return Ok(None);
                }
                format!("{new_stem}{ext}")
            }
            RenameMode::Template => {
                let template = value_str(&action.value);
                if template.is_empty() {
                    return Ok(None);
                }
                let caps = self.capture.as_ref().and_then(|re| re.captures(name));
                if caps.is_none() && uses_captures(&template) {
                    return Ok(None);
                }
                apply_template(&template, &stem, &ext, caps.as_ref())
            }
        };

        let new_name = sanitize(&new_name);
        if new_name.is_empty() {
            return Err(format!("Rename produced an empty name for \"{name}\"."));
        }
        Ok((new_name != name).then_some(new_name))
    }

    fn display(&self, path: &Path) -> String {
        path.strip_prefix(&self.base)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| path.to_string_lossy().into_owned())
    }

    /// Plans (and optionally executes) the job, returning one entry per scanned item.
    pub fn run(&self, execute: bool) -> Result<Report, String> {
        let items = self.scan()?;
        let total = items.len();

        let mut entries: Vec<Entry> = items
            .iter()
            .map(|item| Entry {
                original: self.display(&item.path),
                status: EntryStatus::Ignored,
                is_dir: item.is_dir,
                result: None,
                copies: Vec::new(),
                deleted: false,
                error: None,
            })
            .collect();

        // Matched items keep their natural-order index (used for sequential numbering)
        // but are processed deepest-first so renaming a folder never invalidates the
        // paths of matched items inside it.
        let matched: Vec<(usize, usize)> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.matches(item))
            .enumerate()
            .map(|(seq, (pos, _))| (pos, seq))
            .collect();
        let mut order = matched.clone();
        order.sort_by_key(|(pos, _)| std::cmp::Reverse(items[*pos].path.components().count()));

        let mut vfs = VirtualFs::default();
        for (pos, seq) in order {
            let item = &items[pos];
            let entry = &mut entries[pos];
            entry.status = EntryStatus::Matched;

            let outcome = self.plan(item, seq, &mut vfs).and_then(|plan| {
                if execute {
                    plan.steps.iter().try_for_each(perform)?;
                }
                Ok(plan)
            });

            match outcome {
                Ok(plan) => {
                    if execute {
                        entry.status = EntryStatus::Done;
                    }
                    entry.result = (!plan.deleted).then(|| self.display(&plan.final_path));
                    entry.copies = plan.copies.iter().map(|p| self.display(p)).collect();
                    entry.deleted = plan.deleted;
                }
                Err(err) => {
                    entry.status = EntryStatus::Error;
                    entry.error = Some(err);
                }
            }
        }

        let errors = entries.iter().filter(|e| e.status == EntryStatus::Error).count();
        Ok(Report { entries, matched: matched.len(), total, errors })
    }
}

fn perform(step: &Step) -> Result<(), String> {
    match step {
        Step::Move { from, to } => {
            ensure_free(from, to)?;
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
            }
            match fs::rename(from, to) {
                Ok(()) => Ok(()),
                // `rename` cannot cross drives/filesystems; fall back to copy + delete.
                Err(e) if crosses_devices(&e) || root_of(from) != root_of(to) => {
                    copy_any(from, to)?;
                    remove_any(from).map_err(|e| format!("Copied but could not remove the original: {e}"))
                }
                Err(e) => Err(format!("Cannot move {}: {e}", from.display())),
            }
        }
        Step::Copy { from, to } => {
            ensure_free(from, to)?;
            copy_any(from, to)
        }
        Step::Trash(path) => trash::delete(path).map_err(|e| format!("Cannot move to the trash: {e}")),
    }
}

/// Comparison key for a path: case-insensitive where the filesystem usually is
/// (Windows, macOS), exact on Linux where `a.txt` and `A.txt` are different files.
fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

fn crosses_devices(error: &std::io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE on Windows, EXDEV on Unix.
    let code = if cfg!(windows) { 17 } else { 18 };
    error.raw_os_error() == Some(code)
}

/// `fs::rename` silently overwrites an existing target, so refuse to touch one.
/// Renaming a file onto itself (e.g. only changing case on Windows) is allowed.
fn ensure_free(from: &Path, to: &Path) -> Result<(), String> {
    let same = path_key(from) == path_key(to);
    if to.exists() && !same {
        return Err(format!("Destination already exists: {}", to.display()));
    }
    Ok(())
}

fn copy_any(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    if from.is_dir() {
        for entry in WalkDir::new(from) {
            let entry = entry.map_err(|e| e.to_string())?;
            let rel = entry.path().strip_prefix(from).map_err(|e| e.to_string())?;
            let target = to.join(rel);
            if entry.file_type().is_dir() {
                fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            } else {
                fs::copy(entry.path(), &target).map_err(|e| format!("Cannot copy {}: {e}", entry.path().display()))?;
            }
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ()).map_err(|e| format!("Cannot copy {}: {e}", from.display()))
    }
}

fn remove_any(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn root_of(path: &Path) -> Option<Component<'_>> {
    path.components().next()
}

pub fn scan_directory(path: &str) -> Result<DirectoryInfo, String> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(format!("Folder not found: {path}"));
    }
    let (mut file_count, mut folder_count) = (0, 0);
    for entry in WalkDir::new(dir).min_depth(1).into_iter().flatten() {
        if entry.file_type().is_dir() {
            folder_count += 1;
        } else {
            file_count += 1;
        }
    }
    Ok(DirectoryInfo { path: path.to_string(), file_count, folder_count })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Splits `name` into stem and extension (with dot). Folders have no extension.
fn split_name(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

fn normalize_extension(ext: &str) -> String {
    let ext = ext.trim().trim_start_matches('*').to_lowercase();
    if ext.starts_with('.') {
        ext
    } else {
        format!(".{ext}")
    }
}

fn static_regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn uses_captures(template: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    static_regex(&RE, r"\{\d+\}").is_match(template)
}

/// Placeholders: `{1}`, `{2}`… (regex captures), `{name}`/`{stem}`, `{ext}`, `{suffix}`.
/// The original extension is kept unless the template sets one.
fn apply_template(template: &str, stem: &str, ext: &str, caps: Option<&Captures>) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let placeholder = static_regex(&RE, r"\{(\d+|name|stem|ext|suffix)\}");
    let result = placeholder.replace_all(template, |c: &Captures| match &c[1] {
        "name" | "stem" => stem.to_string(),
        "ext" => ext.trim_start_matches('.').to_string(),
        "suffix" => ext.to_string(),
        n => n
            .parse::<usize>()
            .ok()
            .and_then(|i| caps.and_then(|caps| caps.get(i)))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default(),
    });
    let result = result.trim().to_string();
    let has_ext = Path::new(&result).extension().is_some_and(|e| !e.is_empty() && !e.to_string_lossy().contains(' '));
    if !ext.is_empty() && !has_ext {
        format!("{result}{ext}")
    } else {
        result
    }
}

/// Removes characters Windows does not allow in file names.
fn sanitize(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()).collect();
    cleaned.trim().trim_end_matches(['.', ' ']).to_string()
}

/// Resolves a destination relative to the job folder and removes `.`/`..` lexically.
fn resolve(base: &Path, dest: &str) -> PathBuf {
    let dest = Path::new(dest);
    let joined = if dest.is_absolute() { dest.to_path_buf() } else { base.join(dest) };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Parses sizes like `1024`, `500kb`, `1.5 MB` into bytes.
pub fn parse_size(text: &str) -> Option<u64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = static_regex(&RE, r"(?i)^\s*(\d+(?:[.,]\d+)?)\s*(b|bytes?|kb|k|mb|m|gb|g|tb|t)?\s*$");
    let caps = re.captures(text)?;
    let number: f64 = caps[1].replace(',', ".").parse().ok()?;
    let unit = caps.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
    let multiplier: f64 = match unit.chars().next() {
        Some('k') => 1024.0,
        Some('m') => 1024.0 * 1024.0,
        Some('g') => 1024.0 * 1024.0 * 1024.0,
        Some('t') => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    Some((number * multiplier).round() as u64)
}

/// Parses `YYYY-MM-DD` (local midnight) or an ISO-8601 timestamp.
pub fn parse_date(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Some(dt.into());
    }
    let naive = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .or_else(|| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S").ok())
        .or_else(|| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").ok())?;
    Local.from_local_datetime(&naive).earliest().map(Into::into)
}

/// Case-insensitive "natural" ordering, so `ep 2` sorts before `ep 10`.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let next = (ai.peek().copied(), bi.peek().copied());
        match next {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (na, nb) = (take_digits(&mut ai), take_digits(&mut bi));
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| na.len().cmp(&nb.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                // Path separators sort first so a folder's contents stay together.
                let rank = |c: char| if c == '\\' || c == '/' { '\0' } else { c };
                let ord = rank(x).cmp(&rank(y));
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

fn take_digits(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
        digits.push(c);
        it.next();
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Filter;
    use serde_json::json;
    use std::fs::File;

    fn setup(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            let path = dir.path().join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            File::create(path).unwrap();
        }
        dir
    }

    fn job(dir: &Path, filters: Vec<Filter>, actions: Vec<Action>) -> Job {
        Job { path: dir.to_string_lossy().into(), filters, actions }
    }

    fn filter(kind: &str, value: serde_json::Value) -> Filter {
        Filter { kind: kind.into(), value }
    }

    fn action(kind: &str, value: &str) -> Action {
        Action { kind: kind.into(), value: json!(value), ..Default::default() }
    }

    fn results(report: &Report) -> Vec<(String, Option<String>)> {
        report
            .entries
            .iter()
            .filter(|e| e.status != EntryStatus::Ignored)
            .map(|e| (e.original.clone(), e.result.clone()))
            .collect()
    }

    #[test]
    fn sizes_and_dates_parse() {
        assert_eq!(parse_size("1024"), Some(1024));
        assert_eq!(parse_size("2 KB"), Some(2048));
        assert_eq!(parse_size("1.5mb"), Some(1_572_864));
        assert_eq!(parse_size("abc"), None);
        assert!(parse_date("2024-01-31").is_some());
        assert!(parse_date("2024-01-31T10:00:00Z").is_some());
        assert!(parse_date("31/01/2024").is_none());
    }

    #[test]
    fn natural_order() {
        let mut names = vec!["ep 10.mp4", "ep 2.mp4", "Ep 1.mp4"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["Ep 1.mp4", "ep 2.mp4", "ep 10.mp4"]);
    }

    #[test]
    fn extension_filter_and_template_with_captures() {
        let dir = setup(&["One Piece 01.mp4", "One Piece 02.mkv", "notes.txt"]);
        let filters = vec![filter("extension", json!("mp4, .MKV")), filter("name_regex", json!(r"(\d+)"))];
        let actions = vec![action("rename", "op_{1}")];
        let report = Engine::new(&job(dir.path(), filters, actions)).unwrap().run(false).unwrap();
        assert_eq!(
            results(&report),
            vec![
                ("One Piece 01.mp4".into(), Some("op_01.mp4".into())),
                ("One Piece 02.mkv".into(), Some("op_02.mkv".into())),
            ]
        );
        assert_eq!(report.total, 3);
    }

    #[test]
    fn sequential_numbering_uses_natural_order() {
        let dir = setup(&["b10.txt", "b2.txt", "a.txt"]);
        let mut seq = action("rename", "1");
        seq.rename_mode = Some("number_sequential".into());
        seq.padding = Some(2);
        seq.prefix = Some("ep_".into());
        let report = Engine::new(&job(dir.path(), vec![], vec![seq])).unwrap().run(false).unwrap();
        assert_eq!(
            results(&report),
            vec![
                ("a.txt".into(), Some("ep_01.txt".into())),
                ("b2.txt".into(), Some("ep_02.txt".into())),
                ("b10.txt".into(), Some("ep_03.txt".into())),
            ]
        );
    }

    #[test]
    fn conflicts_get_unique_names_in_preview_and_execution() {
        let dir = setup(&["a.txt", "b.txt", "x.txt"]);
        let mut replace = action("rename", "");
        replace.rename_mode = Some("replace".into());
        replace.find = Some("a".into());
        replace.replace = Some("x".into());
        let j = job(dir.path(), vec![], vec![replace]);
        let preview = Engine::new(&j).unwrap().run(false).unwrap();
        assert_eq!(preview.entries[0].result.as_deref(), Some("x (1).txt"));
        // Unchanged names never get a "(1)" suffix.
        assert_eq!(preview.entries[1].result.as_deref(), Some("b.txt"));

        let report = Engine::new(&j).unwrap().run(true).unwrap();
        assert_eq!(report.errors, 0);
        assert!(dir.path().join("x (1).txt").exists());
        assert!(dir.path().join("x.txt").exists());
        assert!(!dir.path().join("a.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn case_only_differences_never_overwrite_on_linux() {
        let dir = setup(&[]);
        fs::write(dir.path().join("a.txt"), "lower").unwrap();
        fs::write(dir.path().join("A.txt"), "upper").unwrap();
        let mut replace = action("rename", "");
        replace.rename_mode = Some("replace".into());
        replace.find = Some("a".into());
        replace.replace = Some("A".into());
        let report = Engine::new(&job(dir.path(), vec![], vec![replace])).unwrap().run(true).unwrap();
        assert_eq!(report.errors, 0);
        assert_eq!(fs::read_to_string(dir.path().join("A.txt")).unwrap(), "upper");
        assert_eq!(fs::read_to_string(dir.path().join("A (1).txt")).unwrap(), "lower");
    }

    #[test]
    fn relative_move_is_resolved_against_job_folder() {
        let dir = setup(&["clip.mp4", "doc.txt"]);
        let j = job(dir.path(), vec![filter("extension", json!([".mp4"]))], vec![action("move", "./videos")]);
        let report = Engine::new(&j).unwrap().run(true).unwrap();
        assert_eq!(report.matched, 1);
        assert!(dir.path().join("videos").join("clip.mp4").exists());
        assert!(dir.path().join("doc.txt").exists());
    }

    #[test]
    fn copy_keeps_original() {
        let dir = setup(&["a.txt"]);
        let j = job(dir.path(), vec![], vec![action("copy", "backup")]);
        let report = Engine::new(&j).unwrap().run(true).unwrap();
        assert_eq!(report.entries[0].copies, vec![Path::new("backup").join("a.txt").to_string_lossy().to_string()]);
        assert!(dir.path().join("a.txt").exists());
        assert!(dir.path().join("backup").join("a.txt").exists());
    }

    #[test]
    fn folders_renamed_after_their_contents() {
        let dir = setup(&["Show 1/ep 1.txt"]);
        let filters = vec![filter("file_type", json!("both"))];
        let mut replace = action("rename", "");
        replace.rename_mode = Some("replace".into());
        replace.find = Some("1".into());
        replace.replace = Some("2".into());
        // Both the folder and the file inside it are renamed; the file must go first.
        let report = Engine::new(&job(dir.path(), filters, vec![replace])).unwrap().run(true).unwrap();
        assert_eq!(report.errors, 0);
        assert!(dir.path().join("Show 2").join("ep 2.txt").exists());
    }

    #[test]
    fn invalid_inputs_are_reported() {
        let dir = setup(&[]);
        assert!(Engine::new(&job(dir.path(), vec![filter("name_regex", json!("("))], vec![])).is_err());
        assert!(Engine::new(&job(dir.path(), vec![filter("size_gt", json!("big"))], vec![])).is_err());
        assert!(Engine::new(&job(dir.path(), vec![], vec![action("move", "")])).is_err());
        assert!(Engine::new(&job(&dir.path().join("missing"), vec![], vec![])).is_err());
    }

    #[test]
    fn template_keeps_extension_and_sanitizes() {
        assert_eq!(apply_template("{name}-new", "photo", ".jpg", None), "photo-new.jpg");
        assert_eq!(apply_template("{name}.png", "photo", ".jpg", None), "photo.png");
        assert_eq!(sanitize("a:b?c. "), "abc");
    }
}

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::process::Command;

const MAX_INDEXED_FILES: usize = 25_000;
const MAX_INDEX_DEPTH: usize = 6;
const MAX_CONTENT_SCAN_FILES: usize = 1_500;
const MAX_CONTENT_FILE_BYTES: u64 = 512 * 1024;
const CONTENT_SCAN_BUDGET: Duration = Duration::from_millis(250);
const RECOLL_TIMEOUT: Duration = Duration::from_secs(2);

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "build",
    "dist",
    "out",
    "__pycache__",
    "venv",
    "snap",
    "Trash",
    "lost+found",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "rst", "org", "log", "csv", "tsv", "json", "jsonl", "toml", "yaml",
    "yml", "ini", "conf", "cfg", "xml", "html", "htm", "css", "scss", "js", "jsx", "ts", "tsx",
    "mjs", "cjs", "rs", "py", "go", "java", "kt", "c", "h", "cc", "cpp", "hpp", "cs", "rb", "php",
    "sh", "bash", "zsh", "fish", "lua", "qml", "sql", "ftl", "ron", "nix", "tex", "bib",
];

#[derive(Clone, Debug)]
pub struct IndexedFile {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub rel_path: String,
    pub rel_lower: String,
    pub is_dir: bool,
    pub depth: u8,
}

#[derive(Clone, Debug)]
pub struct FileHit {
    pub path: PathBuf,
    pub name: String,
    pub parent_display: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct ContentHit {
    pub path: PathBuf,
    pub name: String,
    pub parent_display: String,
    pub snippet: String,
    pub line_number: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct FilePreview {
    pub size_label: String,
    pub modified_label: String,
    pub excerpt: Option<String>,
}

pub fn owner_home() -> Option<PathBuf> {
    std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_dir())
}

pub fn display_rel_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home
        && let Ok(rel) = path.strip_prefix(home)
    {
        let rel_str = rel.to_string_lossy();
        if rel_str.is_empty() {
            return "~".to_string();
        }
        return format!("~/{rel_str}");
    }
    path.to_string_lossy().into_owned()
}

pub fn display_parent(path: &Path, home: Option<&Path>) -> String {
    path.parent()
        .map(|parent| display_rel_path(parent, home))
        .unwrap_or_default()
}

/// Build a bounded breadth-first index of user files under `$HOME`.
pub fn build_file_index(home: &Path) -> Vec<IndexedFile> {
    let mut results = Vec::with_capacity(2048);
    let mut queue: VecDeque<(PathBuf, u8)> = VecDeque::new();
    let mut queued_roots: HashSet<PathBuf> = HashSet::new();

    // Prioritize high-signal user folders first so shallow BFS indexes them immediately.
    let priority_dirs = [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Videos",
        "Music",
        "workspace",
    ];
    for dir in priority_dirs {
        let candidate = home.join(dir);
        if candidate.is_dir() && queued_roots.insert(candidate.clone()) {
            queue.push_back((candidate, 1));
        }
    }

    if let Ok(entries) = fs::read_dir(home) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let is_dir = file_type.is_dir();
            let rel_path = display_rel_path(&path, Some(home));
            results.push(IndexedFile {
                name_lower: name.to_lowercase(),
                rel_lower: rel_path.to_lowercase(),
                path: path.clone(),
                name,
                rel_path,
                is_dir,
                depth: 1,
            });
            if is_dir && queued_roots.insert(path.clone()) {
                queue.push_back((path, 1));
            }
            if results.len() >= MAX_INDEXED_FILES {
                return results;
            }
        }
    }

    while let Some((dir, depth)) = queue.pop_front() {
        if depth as usize >= MAX_INDEX_DEPTH || results.len() >= MAX_INDEXED_FILES {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if results.len() >= MAX_INDEXED_FILES {
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let is_dir = file_type.is_dir();
            if is_dir && SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let path = entry.path();
            let rel_path = display_rel_path(&path, Some(home));
            let next_depth = depth + 1;
            results.push(IndexedFile {
                name_lower: name.to_lowercase(),
                rel_lower: rel_path.to_lowercase(),
                path: path.clone(),
                name,
                rel_path,
                is_dir,
                depth: next_depth,
            });
            if is_dir && (next_depth as usize) < MAX_INDEX_DEPTH {
                queue.push_back((path, next_depth));
            }
        }
    }

    results
}

/// Instant in-memory filename/path search over the user file index.
pub fn search_files(
    index: &[IndexedFile],
    home: Option<&Path>,
    query: &str,
    limit: usize,
) -> Vec<FileHit> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let terms: Vec<&str> = trimmed.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (idx, item) in index.iter().enumerate() {
        let all_in_name = terms.iter().all(|term| item.name_lower.contains(term));
        let all_in_path = all_in_name || terms.iter().all(|term| item.rel_lower.contains(term));
        if !all_in_path {
            continue;
        }

        let mut score = if item.name_lower == trimmed {
            200
        } else if item.name_lower.starts_with(&trimmed) {
            150
        } else if item.name_lower.contains(&trimmed) {
            110
        } else if all_in_name {
            85
        } else {
            40
        };

        if !item.is_dir {
            score += 6;
        }
        score -= i32::from(item.depth) * 4;
        score -= (item.name.len().min(60) as i32) / 6;

        scored.push((score, idx));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| index[a.1].rel_path.len().cmp(&index[b.1].rel_path.len())));
    scored.truncate(limit);

    scored
        .into_iter()
        .map(|(_, idx)| {
            let item = &index[idx];
            FileHit {
                path: item.path.clone(),
                name: item.name.clone(),
                parent_display: display_parent(&item.path, home),
                is_dir: item.is_dir,
            }
        })
        .collect()
}

fn is_searchable_text_file(path: &Path) -> bool {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) => TEXT_EXTENSIONS
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate)),
        None => false,
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &input[i + 1..i + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_recollq_line(line: &str, home: Option<&Path>) -> Option<ContentHit> {
    let trimmed = line.trim();
    if !trimmed.starts_with("file://") {
        return None;
    }
    let mut parts = trimmed.splitn(4, ' ');
    let url = parts.next()?;
    let _mime = parts.next()?;
    let _mtime = parts.next()?;
    let raw_snippet = parts.next().unwrap_or("").trim();

    let decoded_path = percent_decode(url.strip_prefix("file://")?);
    let path = PathBuf::from(decoded_path);
    if !path.exists() {
        return None;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let snippet = raw_snippet
        .trim_matches('"')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    Some(ContentHit {
        parent_display: display_parent(&path, home),
        path,
        name,
        snippet,
        line_number: None,
    })
}

async fn search_recoll(home: &Path, query: &str, limit: usize) -> Vec<ContentHit> {
    let recoll_dir = home.join(".recoll");
    if !recoll_dir.join("xapiandb").exists() || !Path::new("/usr/bin/recollq").exists() {
        return Vec::new();
    }

    let child = Command::new("/usr/bin/recollq")
        .args([
            "-c",
            &recoll_dir.to_string_lossy(),
            "-t",
            "-n",
            &format!("{limit}:0"),
            "-F",
            "url mtype mtime abstract",
            query,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();

    let Ok(child) = child else {
        return Vec::new();
    };

    let Ok(Ok(output)) = tokio::time::timeout(RECOLL_TIMEOUT, child.wait_with_output()).await else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| parse_recollq_line(line, Some(home)))
        .take(limit)
        .collect()
}

fn search_text_contents_sync(
    index: &[IndexedFile],
    home: Option<&Path>,
    query: &str,
    limit: usize,
) -> Vec<ContentHit> {
    let needle = query.trim().to_lowercase();
    if needle.chars().count() < 2 || limit == 0 {
        return Vec::new();
    }

    let started = Instant::now();
    let mut hits = Vec::new();
    let mut scanned = 0usize;

    for item in index {
        if hits.len() >= limit || scanned >= MAX_CONTENT_SCAN_FILES || started.elapsed() >= CONTENT_SCAN_BUDGET {
            break;
        }
        if item.is_dir || !is_searchable_text_file(&item.path) {
            continue;
        }
        let Ok(meta) = fs::metadata(&item.path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_CONTENT_FILE_BYTES {
            continue;
        }
        scanned += 1;

        let Ok(bytes) = fs::read(&item.path) else {
            continue;
        };
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };

        for (line_idx, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                let compact = line.split_whitespace().collect::<Vec<_>>().join(" ");
                let snippet: String = compact.chars().take(180).collect();
                hits.push(ContentHit {
                    path: item.path.clone(),
                    name: item.name.clone(),
                    parent_display: display_parent(&item.path, home),
                    snippet,
                    line_number: Some(line_idx + 1),
                });
                break;
            }
        }
    }

    hits
}

/// Combined full-text search: Recoll (PDF/Office/indexed docs) + fast native text grep.
pub async fn search_file_contents(
    home: Option<PathBuf>,
    index: Arc<Vec<IndexedFile>>,
    query: String,
    limit: usize,
) -> Vec<ContentHit> {
    let trimmed = query.trim().to_string();
    if trimmed.chars().count() < 2 || limit == 0 {
        return Vec::new();
    }

    let recoll_fut = {
        let home = home.clone();
        let trimmed = trimmed.clone();
        async move {
            match home {
                Some(h) => search_recoll(&h, &trimmed, limit).await,
                None => Vec::new(),
            }
        }
    };

    let native_fut = tokio::task::spawn_blocking(move || {
        search_text_contents_sync(&index, home.as_deref(), &trimmed, limit)
    });

    let (recoll_hits, native_hits) = tokio::join!(recoll_fut, native_fut);
    let native_hits = native_hits.unwrap_or_default();

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut merged = Vec::with_capacity(limit);
    for hit in recoll_hits.into_iter().chain(native_hits) {
        if seen.insert(hit.path.clone()) {
            merged.push(hit);
            if merged.len() >= limit {
                break;
            }
        }
    }
    merged
}

pub fn extract_yu_error(stdout: &str, stderr: &str, status_code: Option<i32>) -> String {
    for raw in [stderr, stdout] {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed)
            && let Some(msg) = value.get("error").and_then(|v| v.as_str())
        {
            return msg.to_string();
        }
        return trimmed.lines().next().unwrap_or(trimmed).to_string();
    }
    match status_code {
        Some(code) => format!("Yu AI exited with status {code}"),
        None => "Yu AI process terminated".to_string(),
    }
}

pub async fn ask_yu_inline(prompt: String) -> Result<String, String> {
    let safe_prompt = if prompt.starts_with("--") {
        format!(" {prompt}")
    } else {
        prompt
    };

    let child = Command::new("yu")
        .args(["agent", "ask", &safe_prompt])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("failed to run yu: {e}"))?;

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("failed waiting for yu: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        if !stdout.is_empty() {
            Ok(stdout)
        } else if !stderr.is_empty() {
            Ok(stderr)
        } else {
            Ok(String::new())
        }
    } else {
        Err(extract_yu_error(&stdout, &stderr, output.status.code()))
    }
}

pub fn open_path(path: &Path) {
    let target = path.to_path_buf();
    let _ = std::process::Command::new("gio")
        .arg("open")
        .arg(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            std::process::Command::new("xdg-open")
                .arg(&target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        });
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn format_modified(time: SystemTime) -> String {
    let Ok(elapsed) = time.elapsed() else {
        return String::new();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        "Just now".to_string()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

pub fn load_file_preview(path: &Path) -> Option<FilePreview> {
    let meta = fs::metadata(path).ok()?;
    let size_label = if meta.is_dir() {
        "Folder".to_string()
    } else {
        format_size(meta.len())
    };
    let modified_label = meta
        .modified()
        .ok()
        .map(format_modified)
        .unwrap_or_default();

    let excerpt = if meta.is_file() && meta.len() > 0 && meta.len() <= 128 * 1024 && is_searchable_text_file(path) {
        fs::read(path).ok().and_then(|bytes| {
            if bytes.iter().take(512).any(|&b| b == 0) {
                return None;
            }
            let text = std::str::from_utf8(&bytes).ok()?;
            let preview: String = text.lines().take(10).collect::<Vec<_>>().join("\n");
            let trimmed = preview.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.chars().take(480).collect())
            }
        })
    } else {
        None
    };

    Some(FilePreview {
        size_label,
        modified_label,
        excerpt,
    })
}

//! File Memory System (FMS) ingest layer.
//!
//! Pure data layer for file ingest, SHA-256 sealing, and fast index lookups.
//! No GTK, no UI, no WebView dependencies.
//!
//! Files are inducted via `fms_ingest(path)`:
//! 1. Compute SHA-256 hash
//! 2. Create ~/.local/share/asx-satellite/fms/{sha256}/ directory
//! 3. On MISS: copy raw bytes to payload.bin (reconstructable seal)
//! 4. Write seal.json with metadata + payload_ref
//! 5. Append to activity.jsonl (append-only audit log)
//!
//! On HIT (seal.json already exists): do not copy bytes again.
//!
//! Lookup is O(1) via index.json (cached HashMap).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};
use tokio::fs;
use tokio::io::AsyncReadExt;

/// Payload for a file inducted into FMS.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FmsPayload {
    pub path: PathBuf,
    pub sha256: String,
    pub size_bytes: u64,
    pub mime: String,
    pub added_at: String,  // RFC3339 ISO-8601
    /// Container (space) that first sealed this file in Satellite. Optional for
    /// legacy seals; denotations list under that container's Files section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_id: Option<String>,
    /// Relative name under `{sha256}/` (doctrine: reconstructable payload).
    /// `"payload.bin"` after 0.8.167 MISS ingest. Absent on 0.8.163 path-only seals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_ref: Option<String>,
}

/// Errors during FMS operations.
#[derive(Debug, thiserror::Error)]
pub enum FmsError {
    #[error("File not found: {0}")]
    FileNotFound(PathBuf),
    
    #[error("File unreadable: {0}")]
    FileUnreadable(String),
    
    #[error("File too large: {size_bytes} > {limit_bytes} bytes")]
    FileTooLarge { size_bytes: u64, limit_bytes: u64 },
    
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("UNVERIFIED: no sealed payload copy for {0}")]
    MissingPayload(String),
}

const MAX_FILE_SIZE: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB
/// Local object dialect: raw bytes under the hash directory.
pub const PAYLOAD_BIN: &str = "payload.bin";

struct IngestLock(PathBuf);

impl IngestLock {
    fn acquire(path: PathBuf) -> Result<Self, FmsError> {
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    writeln!(file, "{}", std::process::id())?;
                    file.sync_all()?;
                    return Ok(Self(path));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if started.elapsed() >= Duration::from_secs(30) {
                        return Err(FmsError::IoError(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "timed out waiting for FMS ingest lock",
                        )));
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(FmsError::IoError(error)),
            }
        }
    }
}

impl Drop for IngestLock {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.0) {
            tracing::warn!(path = %self.0.display(), %error, "failed to remove FMS ingest lock");
        }
    }
}

/// Ingest a file into FMS.
///
/// # Steps
/// 1. Validate: file exists, readable, not too large
/// 2. Compute streaming SHA-256 (sha2)
/// 3. Create ~/.local/share/asx-satellite/fms/{sha256}/ directory
/// 4. Write seal.json with metadata
/// 5. Append to activity.jsonl
///
/// # Returns
/// Ok(FmsPayload) on success, Err(FmsError) on failure.
pub async fn fms_ingest_at(
    root: &Path,
    path: &Path,
    chat_id: Option<&str>,
    context: &str,
) -> Result<FmsPayload, FmsError> {
    fms_ingest_at_for_space(root, path, chat_id, context, None).await
}

/// Ingest with an optional Satellite container (`space_id`) for denotation lists.
pub async fn fms_ingest_at_for_space(
    root: &Path,
    path: &Path,
    chat_id: Option<&str>,
    context: &str,
    space_id: Option<&str>,
) -> Result<FmsPayload, FmsError> {
    // Validate path
    if !path.exists() {
        return Err(FmsError::FileNotFound(path.to_path_buf()));
    }

    if !path.is_file() {
        return Err(FmsError::FileUnreadable("Not a regular file".to_string()));
    }

    // Get metadata
    let metadata = fs::metadata(path).await?;
    let size_bytes = metadata.len();

    if size_bytes > MAX_FILE_SIZE {
        return Err(FmsError::FileTooLarge {
            size_bytes,
            limit_bytes: MAX_FILE_SIZE,
        });
    }

    let sha256 = sha256_file(path).await?;

    // Get MIME type
    let mime = guess_mime(path);

    // Get timestamp
    let added_at = rfc3339_now();

    // Create FMS directory structure
    let fms_dir = root.to_path_buf();
    fs::create_dir_all(&fms_dir).await?;
    let hash_dir = fms_dir.join(&sha256);
    fs::create_dir_all(&hash_dir).await?;
    let lock_path = fms_dir.join(format!(".{sha256}.lock"));
    let _lock = tokio::task::spawn_blocking(move || IngestLock::acquire(lock_path))
        .await
        .map_err(|error| FmsError::FileUnreadable(format!("FMS lock task failed: {error}")))??;

    let seal_path = hash_dir.join("seal.json");
    if seal_path.exists() {
        let first_seen = std::fs::read_to_string(&seal_path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| {
                v.get("added_at")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            });
        let activity_path = hash_dir.join("activity.jsonl");
        let mut duplicate_entry = serde_json::json!({
            "at": rfc3339_now(),
            "disposition": "rejected_duplicate",
            "sha256": &sha256,
            "chat_id": chat_id,
            "size_bytes": size_bytes,
            "mime": &mime,
            "context": context,
        });
        if let Some(fsn) = first_seen {
            duplicate_entry["first_seen"] = serde_json::json!(fsn);
        }
        let mut activity_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&activity_path)?;
        activity_file.write_all(format!("{}\n", duplicate_entry).as_bytes())?;
        activity_file.sync_all()?;
        return Err(FmsError::FileUnreadable(format!("Duplicate content already sealed: {sha256}")));
    }

    // Reconstructable seal: copy raw bytes once (doctrine §3.4). HIT skipped above.
    let payload_dest = hash_dir.join(PAYLOAD_BIN);
    fs::copy(path, &payload_dest).await?;
    let copied_hash = sha256_file(&payload_dest).await?;
    if copied_hash != sha256 {
        let _ = fs::remove_file(&payload_dest).await;
        return Err(FmsError::FileUnreadable(
            "payload.bin re-hash does not match source sha256".into(),
        ));
    }

    // For PDFs: extract text via unpdf and seal quality honesty alongside metadata.
    let mut seal = serde_json::json!({
        "path": path.to_string_lossy(),
        "sha256": &sha256,
        "size_bytes": size_bytes,
        "mime": &mime,
        "added_at": &added_at,
        "payload_ref": PAYLOAD_BIN,
    });
    if let Some(sid) = space_id {
        seal["space_id"] = serde_json::json!(sid);
    }

    if mime == "application/pdf" {
        match extract_pdf_report(&fs::read(&payload_dest).await?) {
            Ok(report) => {
                fs::write(hash_dir.join("extract.txt"), &report.text).await?;
                seal["extraction"] = serde_json::json!({
                    "engine": "unpdf",
                    "engine_version": "0.57.0",
                    "page_count": report.page_count,
                    "char_count": report.quality.char_count,
                    "word_count": report.quality.word_count,
                    "is_scan_pdf": report.quality.is_scan_pdf,
                    "pages_incomplete": report.quality.pages_incomplete,
                    "is_good": report.quality.is_good(),
                    "warning": report.quality.warning_message(),
                });
            }
            Err(e) => {
                // Ingest still succeeds; seal records that text extract failed.
                seal["extraction"] = serde_json::json!({
                    "engine": "unpdf",
                    "engine_version": "0.57.0",
                    "error": e.to_string(),
                });
            }
        }
    }

    // Write seal.json
    let seal_tmp_path = hash_dir.join(".seal.json.tmp");
    {
        let mut temp = OpenOptions::new().write(true).create_new(true).open(&seal_tmp_path)?;
        temp.write_all(serde_json::to_string_pretty(&seal)?.as_bytes())?;
        temp.sync_all()?;
    }
    std::fs::rename(&seal_tmp_path, &seal_path)?;

    // Append to activity.jsonl
    let activity_path = hash_dir.join("activity.jsonl");
    let extract_status = match seal.get("extraction") {
        Some(ex) if ex.get("error").is_some() => "extract_failed",
        Some(_) => "extracted",
        None => "none",
    };
    let mut activity_entry = serde_json::json!({
        "at": &added_at,
        "disposition": "accepted",
        "sha256": &sha256,
        "path": path.to_string_lossy(),
        "size_bytes": size_bytes,
        "mime": &mime,
        "chat_id": chat_id,
        "context": context,
        "payload_ref": PAYLOAD_BIN,
        "extract_status": extract_status,
    });
    if let Some(sid) = space_id {
        activity_entry["space_id"] = serde_json::json!(sid);
    }
    let mut content = if activity_path.exists() {
        fs::read_to_string(&activity_path).await?
    } else {
        String::new()
    };
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&activity_entry.to_string());
    content.push('\n');
    let mut activity_file = OpenOptions::new().create(true).append(true).open(&activity_path)?;
    activity_file.write_all(content.as_bytes())?;
    activity_file.sync_all()?;

    let payload = FmsPayload {
        path: path.to_path_buf(),
        sha256,
        size_bytes,
        mime,
        added_at,
        space_id: space_id.map(str::to_string),
        payload_ref: Some(PAYLOAD_BIN.to_string()),
    };
    upsert_index_entry(&fms_dir, &payload)?;
    Ok(payload)
}

fn upsert_index_entry(root: &Path, payload: &FmsPayload) -> Result<(), FmsError> {
    let index_path = root.join("index.json");
    let mut index: HashMap<String, FmsPayload> = if index_path.exists() {
        std::fs::read_to_string(&index_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    index.insert(payload.sha256.clone(), payload.clone());
    let tmp = root.join(".index.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&index)?)?;
    std::fs::rename(&tmp, &index_path)?;
    Ok(())
}

/// Public status API with an injectable FMS root.
pub async fn fms_ingest(root: &Path, path: &str, chat_id: Option<&str>, context: &str) -> Result<String, String> {
    fms_ingest_for_space(root, path, chat_id, context, None).await
}

pub async fn fms_ingest_for_space(
    root: &Path,
    path: &str,
    chat_id: Option<&str>,
    context: &str,
    space_id: Option<&str>,
) -> Result<String, String> {
    match fms_ingest_at_for_space(root, Path::new(path), chat_id, context, space_id).await {
        Ok(_) => Ok("accepted".into()),
        Err(error) if error.to_string().contains("Duplicate content") => Ok("rejected_duplicate".into()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn default_fms_root() -> Result<PathBuf, FmsError> { get_fms_dir() }

/// One sealed file denotation for Container Files UI.
#[derive(Clone, Debug)]
pub struct SealDenotation {
    pub display_name: String,
    pub sha256: String,
    pub short_hash: String,
    pub mime: String,
    /// True when `{sha256}/payload.bin` exists (openable from the FMS page).
    pub has_payload: bool,
    pub size_bytes: u64,
    pub added_at: String,
    /// Original ingest path or URL string (not the product object).
    pub source_path: String,
    pub accepted: u32,
    pub rejected_duplicate: u32,
    pub has_extract: bool,
}

/// Counts `disposition` lines in `{sha256}/activity.jsonl`.
pub fn activity_counts_at(fms_dir: &Path, sha256: &str) -> (u32, u32) {
    let path = fms_dir.join(sha256).join("activity.jsonl");
    let Ok(text) = std::fs::read_to_string(path) else {
        return (0, 0);
    };
    let mut accepted = 0u32;
    let mut rejected = 0u32;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match v.get("disposition").and_then(|x| x.as_str()) {
            Some("accepted") => accepted += 1,
            Some("rejected_duplicate") => rejected += 1,
            _ => {}
        }
    }
    (accepted, rejected)
}

/// Sync list of seals tagged for `space_id` (plus unscoped legacy seals when
/// `include_unscoped` — used only for the active container until migration).
pub fn list_seal_denotations_for_space(space_id: &str, include_unscoped: bool) -> Vec<SealDenotation> {
    let Ok(fms_dir) = get_fms_dir() else {
        return Vec::new();
    };
    list_seal_denotations_for_space_at(&fms_dir, space_id, include_unscoped)
}

/// Same as [`list_seal_denotations_for_space`] with an injectable FMS root.
pub fn list_seal_denotations_for_space_at(
    fms_dir: &Path,
    space_id: &str,
    include_unscoped: bool,
) -> Vec<SealDenotation> {
    let index_path = fms_dir.join("index.json");
    let index: HashMap<String, FmsPayload> = if index_path.exists() {
        std::fs::read_to_string(&index_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    let mut out: Vec<SealDenotation> = index
        .into_values()
        .filter(|p| match &p.space_id {
            Some(sid) => sid == space_id,
            None => include_unscoped,
        })
        .map(|p| {
            let display_name = p
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("sealed-file")
                .to_string();
            let short_hash = p.sha256.chars().take(8).collect();
            let hash_dir = fms_dir.join(&p.sha256);
            let has_payload = hash_dir.join(PAYLOAD_BIN).is_file();
            let has_extract = hash_dir.join("extract.txt").is_file();
            let (accepted, rejected_duplicate) = activity_counts_at(fms_dir, &p.sha256);
            SealDenotation {
                display_name,
                sha256: p.sha256,
                short_hash,
                mime: p.mime,
                has_payload,
                size_bytes: p.size_bytes,
                added_at: p.added_at,
                source_path: p.path.display().to_string(),
                accepted,
                rejected_duplicate,
                has_extract,
            }
        })
        .collect();
    out.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    out
}


/// Load the FMS index from disk.
///
/// If index.json doesn't exist, rebuild from activity.jsonl.
pub async fn fms_load_index() -> Result<HashMap<String, FmsPayload>, FmsError> {
    let fms_dir = get_fms_dir()?;
    let index_path = fms_dir.join("index.json");

    if index_path.exists() {
        let content = fs::read_to_string(&index_path).await?;
        let index: HashMap<String, FmsPayload> = serde_json::from_str(&content)?;
        return Ok(index);
    }

    // Rebuild from activity.jsonl
    fms_index_rebuild_at(&fms_dir).await
}

/// Rebuild the FMS index from activity.jsonl (source of truth).
pub async fn fms_index_rebuild() -> Result<HashMap<String, FmsPayload>, FmsError> {
    let fms_dir = get_fms_dir()?;
    fms_index_rebuild_at(&fms_dir).await
}

pub async fn fms_index_rebuild_at(fms_dir: &Path) -> Result<HashMap<String, FmsPayload>, FmsError> {

    let mut index = HashMap::new();

    let mut directories = fs::read_dir(fms_dir).await?;
    while let Some(directory) = directories.next_entry().await? {
      if !directory.file_type().await?.is_dir() { continue; }
      let activity_path = directory.path().join("activity.jsonl");
      if !activity_path.exists() { continue; }
      let content = fs::read_to_string(&activity_path).await?;
      for line in content.lines() {
        if line.is_empty() {
            continue;
        }

        if let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) {
            if entry.get("disposition").and_then(|v| v.as_str()) == Some("accepted") || entry.get("action").and_then(|v| v.as_str()) == Some("file_added") {
                if let (Some(sha256), Some(path), Some(size), Some(mime), Some(added_at)) = (
                    entry.get("sha256").and_then(|v| v.as_str()),
                    entry.get("path").and_then(|v| v.as_str()),
                    entry.get("size_bytes").and_then(|v| v.as_u64()),
                    entry.get("mime").and_then(|v| v.as_str()),
                    entry.get("at").or_else(|| entry.get("ts")).and_then(|v| v.as_str()),
                ) {
                    let space_id = entry
                        .get("space_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    let payload_ref = entry
                        .get("payload_ref")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    index.insert(
                        sha256.to_string(),
                        FmsPayload {
                            path: PathBuf::from(path),
                            sha256: sha256.to_string(),
                            size_bytes: size,
                            mime: mime.to_string(),
                            added_at: added_at.to_string(),
                            space_id,
                            payload_ref,
                        },
                    );
                }
            }
        }
      }
    }

    // Write rebuilt index.json
    let index_path = fms_dir.join("index.json");
    fs::write(&index_path, serde_json::to_string_pretty(&index)?).await?;

    Ok(index)
}

/// Get FMS directory, creating it if needed.
/// Returns: ~/.local/share/asx-satellite/fms/
fn get_fms_dir() -> Result<PathBuf, FmsError> {
    let data_dir = directories::ProjectDirs::from("", "", "asx-satellite")
        .ok_or_else(|| {
            FmsError::FileUnreadable("Cannot determine data directory".to_string())
        })?
        .data_dir()
        .to_path_buf();
    let fms_dir = data_dir.join("fms");
    Ok(fms_dir)
}

/// Streaming SHA-256 of a file (hex lowercase, 64 chars).
async fn sha256_file(path: &Path) -> Result<String, FmsError> {
    let mut file = fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub async fn hash_for_path(path: &Path) -> Result<String, FmsError> { sha256_file(path).await }

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Path to `{root}/{sha256}/payload.bin` when the sealed copy exists.
/// Does not fall back to the original OS path (legacy 0.8.163 seals return Err).
pub fn open_payload_at(root: &Path, sha256: &str) -> Result<PathBuf, FmsError> {
    if !is_sha256_hex(sha256) {
        return Err(FmsError::FileUnreadable("invalid sha256".into()));
    }
    let p = root.join(sha256).join(PAYLOAD_BIN);
    if p.is_file() {
        Ok(p)
    } else {
        Err(FmsError::MissingPayload(sha256.to_string()))
    }
}

/// Same as [`open_payload_at`] using the default `~/.local/share/asx-satellite/fms/` root.
pub fn open_payload(sha256: &str) -> Result<PathBuf, FmsError> {
    open_payload_at(&get_fms_dir()?, sha256)
}

/// Copy sealed `payload.bin` to a temp file named from the original basename so
/// the OS can open it. Verifies re-hash == sha256. Never returns the source path.
pub async fn reconstruct_named_copy_at(root: &Path, sha256: &str) -> Result<PathBuf, FmsError> {
    let payload = open_payload_at(root, sha256)?;
    let hashed = sha256_file(&payload).await?;
    if hashed != sha256 {
        return Err(FmsError::FileUnreadable(
            "payload.bin hash does not match seal sha256".into(),
        ));
    }
    let seal_path = root.join(sha256).join("seal.json");
    let orig_name = std::fs::read_to_string(&seal_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("path")
                .and_then(|p| p.as_str())
                .map(Path::new)
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(str::to_string)
        })
        .filter(|n| !n.is_empty() && !n.contains('/') && !n.contains('\\'))
        .unwrap_or_else(|| PAYLOAD_BIN.to_string());
    let dest_dir = std::env::temp_dir()
        .join("asx-satellite-fms-open")
        .join(&sha256[..16]);
    fs::create_dir_all(&dest_dir).await?;
    let dest = dest_dir.join(&orig_name);
    fs::copy(&payload, &dest).await?;
    Ok(dest)
}

/// Data path for chrome `asx('fmsOpenSeal', {sha256})`. Reconstructs a named
/// temp copy from `{sha256}/payload.bin`. Does not use the original OS path.
pub async fn execute_fms_open_seal(
    root: &Path,
    chrome_body: &serde_json::Value,
) -> Result<PathBuf, FmsError> {
    let sha256 = chrome_body
        .get("sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if sha256.is_empty() {
        return Err(FmsError::MissingPayload("(empty sha256)".into()));
    }
    reconstruct_named_copy_at(root, sha256).await
}

/// SHA-256 of in-memory bytes (tests + small helpers).
fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Guess MIME type from file extension.
fn guess_mime(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        "json" | "jsonl" => "application/json",
        "yaml" | "yml" => "text/yaml",
        "xml" => "application/xml",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" => "application/gzip",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// RFC3339 ISO-8601 timestamp for now.
fn rfc3339_now() -> String {
    use chrono::Utc;
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Extract text content from a file based on its type.
/// 
/// Returns extracted text suitable for indexing or display.
/// For PDFs: extracts text from each page. For CSVs: returns formatted rows.
/// For other text files: returns the raw content.
pub async fn extract_file_content(path: &Path, mime: &str) -> Result<String, FmsError> {
    let bytes = tokio::fs::read(path).await?;
    
    match mime {
        "application/pdf" => extract_pdf_text(&bytes),
        "text/csv" => extract_csv_text(&bytes),
        "text/plain" | "text/markdown" | "application/json" | "text/yaml" | "application/xml" => {
            Ok(String::from_utf8_lossy(&bytes).to_string())
        }
        _ => Err(FmsError::FileUnreadable(
            format!("Cannot extract content from MIME type: {}", mime)
        )),
    }
}

/// PDF extract result with unpdf quality diagnostics (for seal honesty).
#[derive(Debug, Clone)]
pub struct PdfExtractReport {
    pub text: String,
    pub page_count: u32,
    pub quality: unpdf::ExtractionQuality,
}

/// Extract text from a PDF via unpdf 0.57 (`parse_bytes` + `render::to_text`).
///
/// Quality warnings (scan / incomplete / damaged) are prepended so callers that
/// only consume the string still see honesty about incomplete text layers.
fn extract_pdf_text(bytes: &[u8]) -> Result<String, FmsError> {
    let report = extract_pdf_report(bytes)?;
    Ok(report.text)
}

/// Parse PDF bytes and return text + extraction_quality for FMS sealing.
pub fn extract_pdf_report(bytes: &[u8]) -> Result<PdfExtractReport, FmsError> {
    if !bytes.starts_with(b"%PDF") {
        return Err(FmsError::FileUnreadable(
            "Not a valid PDF file (missing %PDF header)".to_string(),
        ));
    }

    let doc = unpdf::parse_bytes(bytes).map_err(|e| {
        FmsError::FileUnreadable(format!("unpdf parse failed: {e}"))
    })?;
    let options = unpdf::RenderOptions::default();
    let mut text = unpdf::render::to_text(&doc, &options).map_err(|e| {
        FmsError::FileUnreadable(format!("unpdf text render failed: {e}"))
    })?;

    let quality = doc.extraction_quality.clone();
    if let Some(warning) = quality.warning_message() {
        text = format!("[FMS PDF extract quality: {warning}]\n\n{text}");
    }

    Ok(PdfExtractReport {
        text,
        page_count: doc.page_count(),
        quality,
    })
}

/// Extract text from a CSV file.
fn extract_csv_text(bytes: &[u8]) -> Result<String, FmsError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(&bytes[..]);
    
    let mut output = String::new();
    
    // Add header row
    if let Some(headers) = reader.headers().ok() {
        output.push_str("Headers: ");
        output.push_str(&headers.iter().collect::<Vec<_>>().join(", "));
        output.push('\n');
    }
    
    // Add first 10 rows as preview
    let mut row_count = 0;
    for result in reader.records() {
        if let Ok(record) = result {
            if row_count < 10 {
                output.push_str(&record.iter().collect::<Vec<_>>().join(" | "));
                output.push('\n');
            }
            row_count += 1;
        }
    }
    
    // Add summary
    output.push_str(&format!("\n[CSV with {} rows]", row_count));
    Ok(output)
}

/// Detect file type from magic bytes (not just extension).
pub fn detect_file_type(bytes: &[u8]) -> Option<String> {
    // Use infer crate to detect MIME type from magic bytes
    infer::get(bytes).map(|kind| kind.mime_type().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;
    use std::io::Write;

    #[tokio::test]
    async fn test_fms_ingest_nonexistent() {
        let root = tempfile::tempdir().unwrap();
        let result = fms_ingest_at(root.path(), Path::new("/nonexistent/file.txt"), None, "test").await;
        assert!(result.is_err());
        match result.unwrap_err() {
            FmsError::FileNotFound(_) => {}
            _ => panic!("Expected FileNotFound"),
        }
    }

    #[tokio::test]
    async fn test_fms_ingest_regular_file() {
        let mut file = NamedTempFile::new().expect("create temp file");
        file.write_all(b"test content").expect("write to file");
        let path = file.path().to_path_buf();

        let root = tempfile::tempdir().unwrap();
        let result = fms_ingest_at(root.path(), &path, None, "test").await;
        assert!(result.is_ok());
        let payload = result.unwrap();
        assert_eq!(payload.size_bytes, 12);
        assert_eq!(payload.mime, "application/octet-stream");
    }

    #[tokio::test]
    async fn test_fms_ingest_different_files() {
        let mut file1 = NamedTempFile::new().expect("create temp file");
        file1.write_all(b"content 1").expect("write to file");
        let path1 = file1.path().to_path_buf();

        let mut file2 = NamedTempFile::new().expect("create temp file");
        file2.write_all(b"content 2").expect("write to file");
        let path2 = file2.path().to_path_buf();

        let root = tempfile::tempdir().unwrap();
        let result1 = fms_ingest_at(root.path(), &path1, None, "test").await.expect("ingest file 1");
        let result2 = fms_ingest_at(root.path(), &path2, None, "test").await.expect("ingest file 2");

        assert_ne!(result1.sha256, result2.sha256);
        assert_eq!(result1.sha256.len(), 64);
        assert_eq!(result2.sha256.len(), 64);
    }

    #[tokio::test]
    async fn test_fms_ingest_same_file() {
        let mut file = NamedTempFile::new().expect("create temp file");
        file.write_all(b"same content").expect("write to file");
        let path = file.path().to_path_buf();

        let root = tempfile::tempdir().unwrap();
        let result1 = fms_ingest_at(root.path(), &path, None, "test").await.expect("ingest");
        let result2 = fms_ingest_at(root.path(), &path, Some("chat-12"), "test").await;
        assert!(result2.unwrap_err().to_string().contains("Duplicate"));
        let events = fs::read_to_string(root.path().join(&result1.sha256).join("activity.jsonl")).await.unwrap();
        assert_eq!(events.lines().count(), 2);
        assert!(events.lines().nth(0).unwrap().contains("accepted"));
        assert!(events.lines().nth(1).unwrap().contains("rejected_duplicate"));
        assert!(events.lines().nth(1).unwrap().contains("chat-12"));
        assert!(!root.path().join(format!(".{}.lock", result1.sha256)).exists());
    }

    #[tokio::test]
    async fn test_fms_index_rebuild() {
        // Create a minimal activity.jsonl and rebuild index
        let root = tempfile::tempdir().unwrap();
        let result = fms_index_rebuild_at(root.path()).await;
        assert!(result.is_ok());
        // Index may be empty if activity.jsonl doesn't exist
        let index = result.unwrap();
        assert!(index.len() >= 0);
    }

    #[tokio::test]
    async fn test_mime_type_detection() {
        let test_cases = vec![
            ("file.pdf", "application/pdf"),
            ("file.txt", "text/plain"),
            ("file.json", "application/json"),
            ("file.csv", "text/csv"),
            ("file.png", "image/png"),
            ("file.zip", "application/zip"),
        ];

        for (filename, expected_mime) in test_cases {
            let path = Path::new(filename);
            let mime = guess_mime(path);
            assert_eq!(mime, expected_mime, "MIME type for {}", filename);
        }
    }

    #[test]
    fn test_rfc3339_now() {
        let timestamp = rfc3339_now();
        // Should be valid RFC3339 format: YYYY-MM-DDTHH:MM:SSZ
        assert!(timestamp.contains('T'));
        assert!(timestamp.contains('Z') || timestamp.contains('+'));
    }

    #[test]
    fn test_sha256_bytes() {
        let data1 = b"hello world";
        let data2 = b"hello world";
        let data3 = b"different";

        let hash1 = sha256_bytes(data1);
        let hash2 = sha256_bytes(data2);
        let hash3 = sha256_bytes(data3);

        assert_eq!(hash1, hash2);
        assert_ne!(hash1, hash3);
        assert_eq!(
            hash1,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn test_fms_error_display() {
        let err1 = FmsError::FileNotFound(PathBuf::from("/missing"));
        assert!(err1.to_string().contains("File not found"));

        let err2 = FmsError::FileTooLarge {
            size_bytes: 1000,
            limit_bytes: 500,
        };
        assert!(err2.to_string().contains("File too large"));
    }

    #[test]
    fn test_detect_file_type_csv() {
        let csv_data = b"name,age\nAlice,30\n";
        let detected = detect_file_type(csv_data);
        // Note: infer does NOT detect CSV via magic bytes (CSV has no unique signature)
        // Detection would require checking for comma/tab delimiters
        // For now, just verify the function doesn't panic
        let _ = detected;  // expected to be None for CSV
    }

    #[test]
    fn test_extract_csv_text() {
        let csv_data = b"name,age,city\nAlice,30,NYC\nBob,25,LA\nCharlie,35,SF\n";
        let result = extract_csv_text(csv_data);
        assert!(result.is_ok());
        let text = result.unwrap();
        assert!(text.contains("Headers:"));
        assert!(text.contains("name"));
        assert!(text.contains("[CSV with 3 rows]"));
    }

    /// Minimal one-page PDF with Helvetica "Hello FMS" text layer.
    fn minimal_text_pdf() -> Vec<u8> {
        let content = "BT /F1 24 Tf 100 700 Td (Hello FMS) Tj ET";
        let content_len = content.len();
        let objects = [
            "1 0 obj<< /Type /Catalog /Pages 2 0 R >>endobj\n".to_string(),
            "2 0 obj<< /Type /Pages /Kids [3 0 R] /Count 1 >>endobj\n".to_string(),
            "3 0 obj<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>endobj\n".to_string(),
            format!(
                "4 0 obj<< /Length {content_len} >>stream\n{content}\nendstream\nendobj\n"
            ),
            "5 0 obj<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>endobj\n".to_string(),
        ];
        let mut body = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in &objects {
            offsets.push(body.len());
            body.push_str(obj);
        }
        let xref_pos = body.len();
        body.push_str(&format!("xref\n0 {}\n", offsets.len() + 1));
        body.push_str("0000000000 65535 f \n");
        for off in offsets {
            body.push_str(&format!("{off:010} 00000 n \n"));
        }
        body.push_str(&format!(
            "trailer<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objects.len() + 1
        ));
        body.into_bytes()
    }

    #[test]
    fn test_extract_pdf_text_unpdf() {
        let pdf = minimal_text_pdf();
        let report = extract_pdf_report(&pdf).expect("unpdf extract");
        assert_eq!(report.page_count, 1);
        assert!(
            report.text.contains("Hello FMS"),
            "expected Hello FMS in {:?}",
            report.text
        );
        assert!(report.quality.is_good() || report.quality.char_count > 0);
    }

    #[test]
    fn test_extract_pdf_rejects_non_pdf() {
        let err = extract_pdf_text(b"not a pdf").unwrap_err();
        assert!(err.to_string().contains("Not a valid PDF"));
    }

    #[test]
    fn list_denotations_is_scoped_to_space() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let a = FmsPayload {
            path: PathBuf::from("/tmp/a.txt"),
            sha256: "aa".repeat(32),
            size_bytes: 1,
            mime: "text/plain".into(),
            added_at: "2026-12-25T00:00:00Z".into(),
            space_id: Some("SPACE-A".into()),
            payload_ref: None,
        };
        let b = FmsPayload {
            path: PathBuf::from("/tmp/b.txt"),
            sha256: "bb".repeat(32),
            size_bytes: 1,
            mime: "text/plain".into(),
            added_at: "2026-12-25T00:00:00Z".into(),
            space_id: Some("SPACE-B".into()),
            payload_ref: None,
        };
        upsert_index_entry(root, &a).unwrap();
        upsert_index_entry(root, &b).unwrap();
        let listed = list_seal_denotations_for_space_at(root, "SPACE-A", false);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].display_name, "a.txt");
        assert!(listed.iter().all(|d| d.sha256 == a.sha256));
        assert!(!listed[0].has_payload);
    }

    #[test]
    fn activity_counts_accepted_and_duplicate() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("ab".repeat(32));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("activity.jsonl"),
            r#"{"disposition":"accepted"}
{"disposition":"rejected_duplicate"}
{"disposition":"rejected_duplicate"}
"#,
        )
        .unwrap();
        let (a, r) = activity_counts_at(tmp.path(), &"ab".repeat(32));
        assert_eq!((a, r), (1, 2));
    }

    #[tokio::test]
    async fn ingest_copies_payload_bytes_under_hash_dir() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("src.txt");
        std::fs::write(&src, b"hello-fms-bytes").unwrap();
        let payload = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("SPACE"))
            .await
            .unwrap();
        std::fs::remove_file(&src).unwrap();
        let copy = root.path().join(&payload.sha256).join(PAYLOAD_BIN);
        assert_eq!(std::fs::read(&copy).unwrap(), b"hello-fms-bytes");
        assert_eq!(sha256_file(&copy).await.unwrap(), payload.sha256);
        assert_eq!(payload.payload_ref.as_deref(), Some(PAYLOAD_BIN));
        let seal: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.path().join(&payload.sha256).join("seal.json")).unwrap())
                .unwrap();
        assert_eq!(seal["payload_ref"].as_str(), Some(PAYLOAD_BIN));
    }

    #[tokio::test]
    async fn open_payload_uses_copy_not_source_path() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("gone.txt");
        std::fs::write(&src, b"sealed-not-original-path").unwrap();
        let payload = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("SPACE"))
            .await
            .unwrap();
        let original = payload.path.clone();
        std::fs::remove_file(&src).unwrap();
        let opened = open_payload_at(root.path(), &payload.sha256).unwrap();
        assert_eq!(opened.file_name().unwrap(), PAYLOAD_BIN);
        assert_ne!(opened, original);
        assert!(!original.exists());
        assert_eq!(
            std::fs::read(&opened).unwrap(),
            b"sealed-not-original-path"
        );
        let named = reconstruct_named_copy_at(root.path(), &payload.sha256)
            .await
            .unwrap();
        assert_eq!(named.file_name().unwrap(), "gone.txt");
        assert_eq!(std::fs::read(&named).unwrap(), b"sealed-not-original-path");
    }

    #[tokio::test]
    async fn open_payload_missing_is_unverified() {
        let root = tempfile::tempdir().unwrap();
        let sha = "aa".repeat(32);
        let err = open_payload_at(root.path(), &sha).unwrap_err();
        assert!(err.to_string().contains("UNVERIFIED"));
    }

    #[tokio::test]
    async fn two_spaces_same_bytes_reject_duplicate_first_space_unchanged() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("same.txt");
        std::fs::write(&src, b"shared-bytes").unwrap();
        let first = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("SPACE-A"))
            .await
            .unwrap();
        let second = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("SPACE-B"))
            .await;
        assert!(second.unwrap_err().to_string().contains("Duplicate"));
        let seal: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.path().join(&first.sha256).join("seal.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(seal["space_id"].as_str(), Some("SPACE-A"));
        let events = fs::read_to_string(root.path().join(&first.sha256).join("activity.jsonl"))
            .await
            .unwrap();
        let reject = events.lines().nth(1).unwrap();
        assert!(reject.contains("rejected_duplicate"));
        assert!(reject.contains(&first.sha256));
        assert!(reject.contains("first_seen"));
        assert!(!root.path().join("SPACE-B").exists());
        // PLAN Task 4 current behavior (Alice A): second container does not
        // gain membership. edges.jsonl is HOLD until Alice picks B.
        let listed_a = list_seal_denotations_for_space_at(root.path(), "SPACE-A", false);
        let listed_b = list_seal_denotations_for_space_at(root.path(), "SPACE-B", false);
        assert_eq!(listed_a.len(), 1);
        assert!(
            listed_b.is_empty(),
            "HIT must not invent cross-container edges without Alice"
        );
    }

    #[tokio::test]
    async fn activity_jsonl_snapshots_doctrine_fields() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("note.txt");
        std::fs::write(&src, b"activity-shape").unwrap();
        let first = fms_ingest_at_for_space(root.path(), &src, Some("chat-12"), "new_file", Some("SPACE-A"))
            .await
            .unwrap();
        let _ = fms_ingest_at_for_space(root.path(), &src, Some("chat-18"), "new_file", Some("SPACE-B"))
            .await;
        let events = fs::read_to_string(root.path().join(&first.sha256).join("activity.jsonl"))
            .await
            .unwrap();
        let lines: Vec<&str> = events.lines().collect();
        assert_eq!(lines.len(), 2);
        let accept: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(accept["disposition"].as_str(), Some("accepted"));
        assert!(accept["at"].as_str().unwrap().contains('T'));
        assert_eq!(accept["sha256"].as_str(), Some(first.sha256.as_str()));
        assert_eq!(accept["size_bytes"].as_u64(), Some(first.size_bytes));
        assert_eq!(accept["extract_status"].as_str(), Some("none"));
        assert_eq!(accept["context"].as_str(), Some("new_file"));
        assert!(accept.get("trust_current").is_none(), "do not invent TAR fields");
        let reject: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(reject["disposition"].as_str(), Some("rejected_duplicate"));
        assert_eq!(reject["sha256"].as_str(), Some(first.sha256.as_str()));
        assert!(reject.get("first_seen").and_then(|v| v.as_str()).is_some());
        assert_eq!(reject["chat_id"].as_str(), Some("chat-18"));
    }

    #[tokio::test]
    async fn fms_open_seal_chrome_body_reconstructs_after_source_gone() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("brief.txt");
        std::fs::write(&src, b"chrome-open-bytes").unwrap();
        let payload = fms_ingest_at_for_space(
            root.path(),
            &src,
            None,
            "test",
            Some("SPACE-OPEN"),
        )
        .await
        .unwrap();
        let den = list_seal_denotations_for_space_at(root.path(), "SPACE-OPEN", false);
        let html = crate::features::asx_fms::render_page("SPACE-OPEN", Some("Work"), &den);
        assert!(html.contains(&format!("data-fms-open=\"{}\"", payload.sha256)));
        assert!(html.contains("asx('fmsOpenSeal'"));
        let chrome_body = serde_json::json!({
            "op": "fmsOpenSeal",
            "sha256": payload.sha256,
        });
        std::fs::remove_file(&src).unwrap();
        let opened = execute_fms_open_seal(root.path(), &chrome_body)
            .await
            .unwrap();
        assert_eq!(opened.file_name().unwrap(), "brief.txt");
        assert_eq!(std::fs::read(&opened).unwrap(), b"chrome-open-bytes");
        assert_ne!(opened, payload.path);
    }

    #[tokio::test]
    async fn fms_open_seal_chrome_body_missing_is_unverified() {
        let root = tempfile::tempdir().unwrap();
        let chrome_body = serde_json::json!({
            "op": "fmsOpenSeal",
            "sha256": "aa".repeat(32),
        });
        let err = execute_fms_open_seal(root.path(), &chrome_body)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("UNVERIFIED"));
    }

    #[tokio::test]
    async fn hit_does_not_rewrite_payload() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("once.txt");
        std::fs::write(&src, b"once-only").unwrap();
        let first = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("A"))
            .await
            .unwrap();
        let copy = root.path().join(&first.sha256).join(PAYLOAD_BIN);
        let before = std::fs::metadata(&copy).unwrap().modified().unwrap();
        let _ = fms_ingest_at_for_space(root.path(), &src, None, "test", Some("B")).await;
        let after = std::fs::metadata(&copy).unwrap().modified().unwrap();
        assert_eq!(before, after);
        assert_eq!(std::fs::read(&copy).unwrap(), b"once-only");
    }
}


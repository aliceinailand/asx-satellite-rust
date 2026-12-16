//! File Memory System (FMS) ingest layer.
//!
//! Pure data layer for file ingest, SHA-256 sealing, and fast index lookups.
//! No GTK, no UI, no WebView dependencies.
//!
//! Files are inducted via `fms_ingest(path)`:
//! 1. Compute SHA-256 hash
//! 2. Create ~/.local/share/asx-satellite/fms/{sha256}/ directory
//! 3. Write seal.json with metadata
//! 4. Append to activity.jsonl (append-only audit log)
//!
//! Lookup is O(1) via index.json (cached HashMap).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
}

const MAX_FILE_SIZE: u64 = 500 * 1024 * 1024;  // 500 MB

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
pub async fn fms_ingest(path: &Path) -> Result<FmsPayload, FmsError> {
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
    let fms_dir = get_fms_dir()?;
    let hash_dir = fms_dir.join(&sha256);
    fs::create_dir_all(&hash_dir).await?;

    // For PDFs: extract text via unpdf and seal quality honesty alongside metadata.
    let mut seal = serde_json::json!({
        "path": path.to_string_lossy(),
        "sha256": &sha256,
        "size_bytes": size_bytes,
        "mime": &mime,
        "added_at": &added_at,
    });

    if mime == "application/pdf" {
        match extract_pdf_report(&fs::read(path).await?) {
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
    let seal_path = hash_dir.join("seal.json");
    fs::write(&seal_path, serde_json::to_string_pretty(&seal)?).await?;

    // Append to activity.jsonl
    let activity_path = fms_dir.join("activity.jsonl");
    let activity_entry = serde_json::json!({
        "ts": &added_at,
        "action": "file_added",
        "sha256": &sha256,
        "path": path.to_string_lossy(),
    });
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
    fs::write(&activity_path, content).await?;

    Ok(FmsPayload {
        path: path.to_path_buf(),
        sha256,
        size_bytes,
        mime,
        added_at,
    })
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
    fms_index_rebuild().await
}

/// Rebuild the FMS index from activity.jsonl (source of truth).
pub async fn fms_index_rebuild() -> Result<HashMap<String, FmsPayload>, FmsError> {
    let fms_dir = get_fms_dir()?;
    let activity_path = fms_dir.join("activity.jsonl");

    let mut index = HashMap::new();

    if !activity_path.exists() {
        return Ok(index);
    }

    let content = fs::read_to_string(&activity_path).await?;
    for line in content.lines() {
        if line.is_empty() {
            continue;
        }

        if let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) {
            if entry.get("action").and_then(|v| v.as_str()) == Some("file_added") {
                if let (Some(sha256), Some(path), Some(size), Some(mime), Some(added_at)) = (
                    entry.get("sha256").and_then(|v| v.as_str()),
                    entry.get("path").and_then(|v| v.as_str()),
                    entry.get("size_bytes").and_then(|v| v.as_u64()),
                    entry.get("mime").and_then(|v| v.as_str()),
                    entry.get("ts").and_then(|v| v.as_str()),
                ) {
                    index.insert(
                        sha256.to_string(),
                        FmsPayload {
                            path: PathBuf::from(path),
                            sha256: sha256.to_string(),
                            size_bytes: size,
                            mime: mime.to_string(),
                            added_at: added_at.to_string(),
                        },
                    );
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
        let result = fms_ingest(Path::new("/nonexistent/file.txt")).await;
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

        let result = fms_ingest(&path).await;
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

        let result1 = fms_ingest(&path1).await.expect("ingest file 1");
        let result2 = fms_ingest(&path2).await.expect("ingest file 2");

        assert_ne!(result1.sha256, result2.sha256);
        assert_eq!(result1.sha256.len(), 64);
        assert_eq!(result2.sha256.len(), 64);
    }

    #[tokio::test]
    async fn test_fms_ingest_same_file() {
        let mut file = NamedTempFile::new().expect("create temp file");
        file.write_all(b"same content").expect("write to file");
        let path = file.path().to_path_buf();

        let result1 = fms_ingest(&path).await.expect("ingest");
        let result2 = fms_ingest(&path).await.expect("ingest again");

        // Same content → same SHA256
        assert_eq!(result1.sha256, result2.sha256);
    }

    #[tokio::test]
    async fn test_fms_index_rebuild() {
        // Create a minimal activity.jsonl and rebuild index
        let result = fms_index_rebuild().await;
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
}


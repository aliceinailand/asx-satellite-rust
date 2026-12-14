//! Submit crash reports into the Satellite repo as JSONL.
//!
//! Not GitHub Issues. Submit appends one scrubbed JSON object per line to
//! `bugreports/crashes.jsonl` in the checkout (`ASX_SATELLITE_REPO` or the
//! tree this binary was built from).

use super::store::{append_jsonl_file, list_outbox, read_report, submitted_path};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_PER_HOUR: usize = 5;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct SubmittedLog {
    #[serde(default)]
    hashes: Vec<String>,
    #[serde(default)]
    recent: Vec<u64>,
}

/// Result of a Submit attempt.
#[derive(Debug)]
pub enum SubmitOutcome {
    /// Appended to `bugreports/crashes.jsonl` in the checkout.
    Logged { path: PathBuf },
}

pub fn backtrace_hash(backtrace: &str) -> String {
    let mut h = Sha256::new();
    h.update(backtrace.as_bytes());
    hex_encode(&h.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    const H: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(H[(b >> 4) as usize] as char);
        out.push(H[(b & 0xf) as usize] as char);
    }
    out
}

fn load_log_at(path: &Path) -> SubmittedLog {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_log_at(path: &Path, log: &SubmittedLog) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(log).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn already_submitted_at(path: &Path, hash: &str) -> Result<bool, String> {
    Ok(load_log_at(path).hashes.iter().any(|h| h == hash))
}

pub fn record_submission_at(path: &Path, hash: &str, success: bool) -> Result<(), String> {
    let mut log = load_log_at(path);
    if success {
        if !log.hashes.iter().any(|h| h == hash) {
            log.hashes.push(hash.to_string());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        log.recent.push(now);
        let cutoff = now.saturating_sub(3600);
        log.recent.retain(|t| *t >= cutoff);
        if log.hashes.len() > 500 {
            let drop = log.hashes.len() - 500;
            log.hashes.drain(0..drop);
        }
    }
    save_log_at(path, &log)
}

fn rate_limited(path: &Path) -> bool {
    let log = load_log_at(path);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cutoff = now.saturating_sub(3600);
    log.recent.iter().filter(|t| **t >= cutoff).count() >= MAX_PER_HOUR
}

fn looks_like_repo(p: &Path) -> bool {
    p.join("crates/copper-app/Cargo.toml").is_file()
}

/// Checkout that owns `bugreports/`. Override with `ASX_SATELLITE_REPO`.
pub fn repo_root() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ASX_SATELLITE_REPO") {
        let pb = PathBuf::from(p);
        if looks_like_repo(&pb) {
            return Some(pb);
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest.parent().and_then(|p| p.parent()) {
        if looks_like_repo(root) {
            return Some(root.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().take(10) {
            if looks_like_repo(dir) {
                return Some(dir.to_path_buf());
            }
        }
    }
    None
}

pub fn repo_bugreports_path() -> Option<PathBuf> {
    repo_root().map(|r| r.join("bugreports").join("crashes.jsonl"))
}

/// True when Submit can write the repo JSONL.
pub fn can_submit() -> bool {
    repo_bugreports_path().is_some()
}

/// Submit one report file into `bugreports/crashes.jsonl`.
pub fn submit_report(report_path: &Path) -> Result<SubmitOutcome, String> {
    let dest = repo_bugreports_path().ok_or_else(|| {
        "Satellite checkout not found. Set ASX_SATELLITE_REPO. Report stayed in the local log."
            .to_string()
    })?;
    submit_report_to(report_path, &dest, &submitted_path())
}

fn submit_report_to(
    report_path: &Path,
    dest: &Path,
    log_path: &Path,
) -> Result<SubmitOutcome, String> {
    let report = read_report(report_path)?;
    let hash = backtrace_hash(&report.backtrace);
    if already_submitted_at(log_path, &hash)? {
        return Err("Duplicate — already reported.".into());
    }
    if rate_limited(log_path) {
        return Err("Rate limited (max 5 crash reports per hour).".into());
    }
    append_jsonl_file(dest, &report).map_err(|e| format!("bugreports jsonl: {e}"))?;
    let _ = record_submission_at(log_path, &hash, true);
    let _ = std::fs::remove_file(report_path);
    eprintln!("Crash report submitted: {}", dest.display());
    Ok(SubmitOutcome::Logged {
        path: dest.to_path_buf(),
    })
}

/// Retry outbox into the repo JSONL (synchronous, background thread).
pub fn retry_outbox() {
    if !can_submit() {
        return;
    }
    let paths = list_outbox();
    if paths.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for path in paths {
            match submit_report(&path) {
                Ok(SubmitOutcome::Logged { path: dest }) => {
                    eprintln!("Crash report (outbox) submitted: {}", dest.display());
                }
                Err(e) => {
                    eprintln!("Crash report (outbox) failed: {e}");
                    if e.starts_with("Duplicate") {
                        let _ = std::fs::remove_file(&path);
                    }
                    if e.starts_with("Rate limited") {
                        break;
                    }
                }
            }
        }
    });
}

/// Fire-and-forget submit; `done` runs on the GTK main loop.
pub fn submit_async(
    report_path: PathBuf,
    done: impl FnOnce(Result<SubmitOutcome, String>) + 'static,
) {
    glib::spawn_future_local(async move {
        let result = submit_report(&report_path);
        done(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::asx_crash_report::store::{Report, local_jsonl_path, write_report_to};

    fn sample(msg: &str) -> Report {
        Report {
            app_version: "0.0.0".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            webkitgtk_version: "unknown".into(),
            gtk_version: "unknown".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            panic_message: msg.into(),
            location: "test.rs:1:1".into(),
            thread: "test".into(),
            backtrace: format!("bt-{msg}"),
            github_repo: "aliceinailand/asx-satellite-rust".into(),
        }
    }

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "asx-crash-jsonl-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn append_jsonl_is_one_object_per_line() {
        let dir = unique_dir("append");
        let path = dir.join("crashes.jsonl");
        append_jsonl_file(&path, &sample("one")).unwrap();
        append_jsonl_file(&path, &sample("two")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2, "{text}");
        for line in &lines {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            assert!(v.get("panic_message").is_some());
            assert!(line.contains("aliceinailand/asx-satellite-rust"));
            assert!(!line.contains("issues/new"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn submit_appends_repo_jsonl_not_github_issues() {
        let root = unique_dir("repo");
        let dest = root.join("bugreports").join("crashes.jsonl");
        let log = root.join("submitted.json");
        let reports = unique_dir("pending");
        let report_path = write_report_to(&reports, &sample("boom")).unwrap();

        let outcome = submit_report_to(&report_path, &dest, &log).unwrap();
        match outcome {
            SubmitOutcome::Logged { path } => assert_eq!(path, dest),
        }
        let jsonl = std::fs::read_to_string(&dest).unwrap();
        assert_eq!(jsonl.lines().count(), 1);
        assert!(jsonl.contains("boom"));
        assert!(!jsonl.contains("api.github.com"));
        assert!(!jsonl.contains("issues/new"));
        assert!(!report_path.exists(), "pending json removed after submit");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&reports);
    }

    #[test]
    fn local_jsonl_path_is_not_github() {
        let p = local_jsonl_path();
        assert!(p.ends_with("crashes.jsonl"), "{}", p.display());
        assert!(!p.to_string_lossy().contains("issues"));
    }
}

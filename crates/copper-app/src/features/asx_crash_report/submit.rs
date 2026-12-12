//! GitHub Issues submission for crash reports.
//!
//! Order: maintainer token file → `gh` CLI (user logged in) → browser
//! pre-filled `issues/new` URL (no copy/paste required).

use super::store::{
    list_outbox, move_to_outbox, read_report, submitted_path, token_path,
};
use super::{GITHUB_OWNER, GITHUB_REPO};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_PER_HOUR: usize = 5;
/// GitHub's new-issue query string soft limit; keep body short for browser path.
const BROWSER_BODY_MAX: usize = 6_000;

#[derive(Debug, Default, Serialize, Deserialize)]
struct SubmittedLog {
    #[serde(default)]
    hashes: Vec<String>,
    #[serde(default)]
    recent: Vec<u64>,
}

pub fn token_available() -> bool {
    std::fs::read_to_string(token_path())
        .ok()
        .is_some_and(|t| !t.trim().is_empty())
}

/// True when Submit can post without opening a browser (token file or `gh`).
pub fn can_api_submit() -> bool {
    token_available() || gh_available()
}

fn gh_available() -> bool {
    Command::new("gh")
        .args(["auth", "status"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn read_token() -> Result<String, String> {
    let raw = std::fs::read_to_string(token_path())
        .map_err(|_| "GitHub token file missing (~/.config/asx-satellite/github-token)".to_string())?;
    let t = raw.trim().to_string();
    if t.is_empty() {
        return Err("GitHub token file is empty".into());
    }
    Ok(t)
}

/// Result of a Submit attempt.
#[derive(Debug)]
pub enum SubmitOutcome {
    /// Posted via API / `gh`; issue number when known.
    Posted { number: u64 },
    /// Open this URL in the system browser (pre-filled new issue).
    OpenBrowser { url: String },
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

fn crash_title(msg: &str) -> String {
    let one_line: String = msg.chars().take(80).collect();
    let one_line = one_line.replace('\n', " ").trim().to_string();
    if one_line.is_empty() {
        "[crash] unknown panic".into()
    } else {
        format!("[crash] {one_line}")
    }
}

fn parse_issue_number(json: &str) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("number")?.as_u64()
}

async fn post_issue(token: &str, title: &str, body: &str) -> Result<u64, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!(
            "ASX-Satellite-CrashHandler/{}",
            env!("CARGO_PKG_VERSION")
        ))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!("https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/issues");
    let payload = serde_json::json!({
        "title": title,
        "body": body,
        "labels": ["bug", "crash", "auto-reported"],
    });

    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .json(&payload)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.is_success() {
        return Ok(parse_issue_number(&text).unwrap_or(0));
    }
    if status.as_u16() == 422 && text.contains("label") {
        let payload2 = serde_json::json!({ "title": title, "body": body });
        let resp2 = client
            .post(&url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .json(&payload2)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status2 = resp2.status();
        let text2 = resp2.text().await.unwrap_or_default();
        if status2.is_success() {
            return Ok(parse_issue_number(&text2).unwrap_or(0));
        }
        return Err(format!("GitHub {status2}: {text2}"));
    }
    Err(format!("GitHub {status}: {text}"))
}

fn issue_body(report: &super::store::Report) -> Result<String, String> {
    Ok(format!(
        "```json\n{}\n```\n\n---\n*Reported by ASX Satellite crash handler.*",
        serde_json::to_string_pretty(report).map_err(|e| e.to_string())?
    ))
}

/// Pre-filled GitHub new-issue URL (browser path; no token required).
pub fn browser_new_issue_url(title: &str, body: &str) -> String {
    let mut truncated = body.to_string();
    if truncated.len() > BROWSER_BODY_MAX {
        truncated.truncate(BROWSER_BODY_MAX);
        truncated.push_str("\n\n…(truncated for URL; full JSON stayed on disk)");
    }
    let mut url = url::Url::parse(&format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/issues/new"
    ))
    .expect("static github URL");
    url.query_pairs_mut()
        .append_pair("title", title)
        .append_pair("body", &truncated)
        .append_pair("labels", "bug,crash,auto-reported");
    url.into()
}

fn submit_via_gh(title: &str, body: &str) -> Result<u64, String> {
    let tmp = std::env::temp_dir().join(format!(
        "asx-crash-body-{}-{}.md",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    let output = Command::new("gh")
        .args([
            "issue",
            "create",
            "--repo",
            &format!("{GITHUB_OWNER}/{GITHUB_REPO}"),
            "--title",
            title,
            "--body-file",
            tmp.to_str().ok_or("temp path")?,
            "--label",
            "bug",
            "--label",
            "crash",
            "--label",
            "auto-reported",
        ])
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        // Retry without labels (repo may lack them).
        if stderr.contains("label") || stdout.contains("label") {
            let tmp2 = std::env::temp_dir().join(format!(
                "asx-crash-body2-{}-{}.md",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::write(&tmp2, body).map_err(|e| e.to_string())?;
            let output2 = Command::new("gh")
                .args([
                    "issue",
                    "create",
                    "--repo",
                    &format!("{GITHUB_OWNER}/{GITHUB_REPO}"),
                    "--title",
                    title,
                    "--body-file",
                    tmp2.to_str().ok_or("temp path")?,
                ])
                .output()
                .map_err(|e| format!("gh: {e}"))?;
            let _ = std::fs::remove_file(&tmp2);
            let stdout2 = String::from_utf8_lossy(&output2.stdout).trim().to_string();
            let stderr2 = String::from_utf8_lossy(&output2.stderr).trim().to_string();
            if !output2.status.success() {
                return Err(format!("gh failed: {stderr2} {stdout2}"));
            }
            return Ok(parse_issue_number_from_url(&stdout2).unwrap_or(0));
        }
        return Err(format!("gh failed: {stderr} {stdout}"));
    }
    Ok(parse_issue_number_from_url(&stdout).unwrap_or(0))
}

fn parse_issue_number_from_url(s: &str) -> Option<u64> {
    // https://github.com/owner/repo/issues/123
    s.rsplit('/').next()?.parse().ok()
}

/// Submit one report file. Prefer API / `gh`; otherwise return a browser URL.
/// On hard network failure after credentials, moves the file to outbox/.
pub async fn submit_to_github(report_path: &Path) -> Result<SubmitOutcome, String> {
    let report = read_report(report_path)?;
    let hash = backtrace_hash(&report.backtrace);
    let log_path = submitted_path();
    if already_submitted_at(&log_path, &hash)? {
        return Err("Duplicate — already reported.".into());
    }
    if rate_limited(&log_path) {
        return Err("Rate limited (max 5 crash reports per hour).".into());
    }
    let title = crash_title(&report.panic_message);
    let body = issue_body(&report)?;

    // 1) Maintainer token → REST
    if token_available() {
        match read_token() {
            Ok(token) => match post_issue(&token, &title, &body).await {
                Ok(num) => {
                    let _ = record_submission_at(&log_path, &hash, true);
                    let _ = std::fs::remove_file(report_path);
                    eprintln!("Crash report submitted: issue #{num}");
                    return Ok(SubmitOutcome::Posted { number: num });
                }
                Err(e) => {
                    eprintln!("Crash report token submit failed: {e}");
                    // Fall through to gh / browser
                }
            },
            Err(e) => eprintln!("Crash report token read failed: {e}"),
        }
    }

    // 2) User `gh` CLI (already authenticated on this machine)
    if gh_available() {
        match submit_via_gh(&title, &body) {
            Ok(num) => {
                let _ = record_submission_at(&log_path, &hash, true);
                let _ = std::fs::remove_file(report_path);
                eprintln!("Crash report submitted via gh: issue #{num}");
                return Ok(SubmitOutcome::Posted { number: num });
            }
            Err(e) => {
                eprintln!("Crash report gh submit failed: {e}");
                // Fall through to browser
            }
        }
    }

    // 3) Browser pre-filled issue — user never has to copy the JSON
    let url = browser_new_issue_url(&title, &body);
    let _ = move_to_outbox(report_path);
    Ok(SubmitOutcome::OpenBrowser { url })
}

/// Retry outbox via `gh` CLI only (synchronous, no Tokio/async required).
/// This runs on the GTK main context but does NOT use reqwest/Tokio.
/// Avoids "no reactor running" panic in startup context.
pub fn retry_outbox() {
    if !gh_available() {
        // Only retry if gh is available. Token/browser paths are handled on-demand.
        return;
    }
    let paths = list_outbox();
    if paths.is_empty() {
        return;
    }
    // Defer to avoid blocking GTK startup.
    glib::idle_add_local_once(move || {
        for path in paths {
            if let Ok(report) = read_report(&path) {
                let hash = backtrace_hash(&report.backtrace);
                let log_path = submitted_path();
                if already_submitted_at(&log_path, &hash).is_ok_and(|v| v) {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                if rate_limited(&log_path) {
                    eprintln!("Crash report (outbox) rate limited");
                    break;
                }
                let title = crash_title(&report.panic_message);
                let body = match issue_body(&report) {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("Crash report (outbox) format failed: {e}");
                        break;
                    }
                };
                match submit_via_gh(&title, &body) {
                    Ok(num) => {
                        let _ = record_submission_at(&log_path, &hash, true);
                        let _ = std::fs::remove_file(&path);
                        eprintln!("Crash report (outbox) submitted: issue #{num}");
                    }
                    Err(e) => {
                        eprintln!("Crash report (outbox) failed: {e}");
                        if e.starts_with("Duplicate") {
                            let _ = std::fs::remove_file(&path);
                        }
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
        let result = submit_to_github(&report_path).await;
        done(result);
    });
}

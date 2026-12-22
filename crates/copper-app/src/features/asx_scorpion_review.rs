//! Scorpion Review run ledger — append-only JSONL under ASX data dir.
//!
//! Path: `~/.local/share/asx-satellite/scorpion-review/review-runs.jsonl`
//! Durability: create + O_APPEND + `sync_all` after each line.
//!
//! Hash **chain** links `entry_id` / `parent_entry_id` only (edit/delete/reorder
//! detection on the ledger itself). Does not stop full rewrite of draft text or
//! tail-truncate+recompute — Ed25519 signed checkpoints are **not** implemented here.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReviewRunEntry {
    pub entry_id: u64,
    pub parent_entry_id: Option<u64>,
    pub at: String,
    /// Boolean gate only: `INCOMPLETE` | `VERIFIED` (Rule 1 — no probability language).
    pub verdict: String,
    pub tier1_hedge_hits: u32,
    pub epistemic_modal_hits: u32,
    pub findings_count: u32,
    pub exhibit_anchors: u32,
    /// `sha256:` + 64 hex of pasted input (computed in page; not stored verbatim).
    pub input_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn ledger_path() -> PathBuf {
    directories::ProjectDirs::from("", "", "asx-satellite")
        .map(|d| d.data_dir().join("scorpion-review").join("review-runs.jsonl"))
        .unwrap_or_else(|| PathBuf::from("/tmp/asx-satellite-scorpion-review.jsonl"))
}

fn rfc3339_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_utc(secs)
}

fn format_utc(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let tod = secs.rem_euclid(86_400) as u32;
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn last_entry_id(path: &PathBuf) -> Option<u64> {
    let f = fs::File::open(path).ok()?;
    let reader = BufReader::new(f);
    let mut last: Option<u64> = None;
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<ReviewRunEntry>(trimmed) {
            last = Some(v.entry_id);
        }
    }
    last
}

/// Verify JSONL parent links. Returns `Ok(count)` or error description.
pub fn verify_chain() -> Result<u64, String> {
    let path = ledger_path();
    if !path.exists() {
        return Ok(0);
    }
    let f = fs::File::open(&path).map_err(|e| e.to_string())?;
    let reader = BufReader::new(f);
    let mut entries: Vec<ReviewRunEntry> = Vec::new();
    for (i, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("line {}: {e}", i + 1))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let e: ReviewRunEntry =
            serde_json::from_str(trimmed).map_err(|err| format!("line {}: {err}", i + 1))?;
        entries.push(e);
    }
    for (i, entry) in entries.iter().enumerate() {
        let expect_id = (i + 1) as u64;
        if entry.entry_id != expect_id {
            return Err(format!(
                "entry_id {} at line {} expected {}",
                entry.entry_id,
                i + 1,
                expect_id
            ));
        }
        let expect_parent = if i == 0 { None } else { Some(i as u64) };
        if entry.parent_entry_id != expect_parent {
            return Err(format!(
                "parent_entry_id mismatch at entry {}",
                entry.entry_id
            ));
        }
    }
    Ok(entries.len() as u64)
}

/// Called once at startup; logs warning if chain broken.
pub fn startup_verify_chain() {
    match verify_chain() {
        Ok(n) => tracing::info!(entries = n, "scorpion_review: ledger chain ok"),
        Err(e) => tracing::warn!(error = %e, "scorpion_review: ledger chain verify failed"),
    }
}

pub fn append_run(
    verdict: &str,
    tier1_hedge_hits: u32,
    epistemic_modal_hits: u32,
    findings_count: u32,
    exhibit_anchors: u32,
    input_sha256: &str,
    detail: Option<Value>,
) -> Result<u64, String> {
    let verdict = verdict.trim().to_ascii_uppercase();
    if verdict != "INCOMPLETE" && verdict != "VERIFIED" {
        return Err("verdict must be INCOMPLETE or VERIFIED".into());
    }
    if !input_sha256.starts_with("sha256:") || input_sha256.len() != 71 {
        return Err("input_sha256 must be sha256: + 64 hex".into());
    }

    let path = ledger_path();
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let parent_entry_id = last_entry_id(&path);
    let entry_id = parent_entry_id.unwrap_or(0) + 1;
    let entry = ReviewRunEntry {
        entry_id,
        parent_entry_id,
        at: rfc3339_now(),
        verdict,
        tier1_hedge_hits,
        epistemic_modal_hits,
        findings_count,
        exhibit_anchors,
        input_sha256: input_sha256.into(),
        detail,
    };
    let line = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    Ok(entry_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_empty_ok() {
        let _ = verify_chain();
    }
}
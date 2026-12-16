//! Append-only ops ledger — MCP / navigation / extract audit trail.
//!
//! Path: `~/.local/share/asx-satellite/ops/ledger.jsonl`
//! Never rewrite. Correction = new line. See OPS_LEDGER_V1_20261215.md.

use serde::Serialize;
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Trust class for ledger + MCP content tagging (DataOnly).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TrustTag {
    Fact,
    Model,
    Untrusted,
}

impl TrustTag {
    pub fn as_str(self) -> &'static str {
        match self {
            TrustTag::Fact => "fact",
            TrustTag::Model => "model",
            TrustTag::Untrusted => "untrusted",
        }
    }
}

/// Tools whose return value is page-derived → always `untrusted`.
pub fn trust_for_tool(tool: &str) -> TrustTag {
    match tool {
        "browser_evaluate" | "browser_get_text" | "browser_snapshot" | "browser_console_messages" => {
            TrustTag::Untrusted
        }
        _ => TrustTag::Model,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct OpsEntry {
    pub at: String,
    pub action: String,
    pub tool: Option<String>,
    pub trust_tag: TrustTag,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_id: Option<String>,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    /// Reserved for session-replay PNGs (PARK). Always null in v1.
    pub screenshot_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary_sha256: Option<String>,
}

fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Minimal UTC stamp without chrono dep: epoch seconds as ISO-ish via offset calc
    // Prefer std-only: use a compact RFC3339 via manual formatting of UTC.
    format_utc(secs)
}

fn format_utc(secs: i64) -> String {
    // Civil date from Unix days (Howard Hinnant algorithm, simplified).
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

/// Data root: `$XDG_DATA_HOME/asx-satellite` or `~/.local/share/asx-satellite`.
pub fn data_root() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("asx-satellite");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".local/share/asx-satellite")
}

pub fn ledger_path() -> PathBuf {
    data_root().join("ops").join("ledger.jsonl")
}

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Append one JSONL line. Failures are logged via tracing; never panic the MCP path.
pub fn append(entry: &OpsEntry) {
    let line = match serde_json::to_string(entry) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "ops_ledger: serialize failed");
            return;
        }
    };
    let path = ledger_path();
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            tracing::warn!(error = %e, path = %parent.display(), "ops_ledger: mkdir failed");
            return;
        }
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(mut f) => {
            if let Err(e) = writeln!(f, "{line}") {
                tracing::warn!(error = %e, "ops_ledger: append failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "ops_ledger: open failed"),
    }
}

/// Record an MCP tool invocation (success or failure).
pub fn record_mcp_tool(
    tool: &str,
    ok: bool,
    error: Option<&str>,
    tab: Option<&str>,
    detail: Option<Value>,
) {
    let trust = trust_for_tool(tool);
    append(&OpsEntry {
        at: rfc3339_now(),
        action: "mcp_tool".into(),
        tool: Some(tool.into()),
        trust_tag: trust,
        ok,
        error: error.map(str::to_string),
        tab: tab.map(str::to_string),
        container_id: None,
        actor: "mcp".into(),
        detail,
        screenshot_path: None,
        binary_sha256: None,
    });
}

/// Record a tab power-state transition (throttle / hibernate / wake).
///
/// `from` / `to` are Active | Throttled | Hibernated (string labels).
/// Trust is `fact` — the face observed its own lifecycle, not model output.
pub fn record_power_state(
    from: &str,
    to: &str,
    tab: Option<&str>,
    detail: Option<Value>,
) {
    append(&OpsEntry {
        at: rfc3339_now(),
        action: "power_state_changed".into(),
        tool: None,
        trust_tag: TrustTag::Fact,
        ok: true,
        error: None,
        tab: tab.map(str::to_string),
        container_id: None,
        actor: "system".into(),
        detail: Some(match detail {
            Some(Value::Object(mut m)) => {
                m.insert("from".into(), Value::String(from.into()));
                m.insert("to".into(), Value::String(to.into()));
                Value::Object(m)
            }
            Some(other) => serde_json::json!({
                "from": from,
                "to": to,
                "extra": other,
            }),
            None => serde_json::json!({ "from": from, "to": to }),
        }),
        screenshot_path: None,
        binary_sha256: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn trust_evaluate_is_untrusted() {
        assert_eq!(trust_for_tool("browser_evaluate"), TrustTag::Untrusted);
        assert_eq!(trust_for_tool("browser_get_text"), TrustTag::Untrusted);
        assert_eq!(trust_for_tool("browser_navigate"), TrustTag::Model);
    }

    #[test]
    fn append_roundtrip_jsonl() {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("asx-ops-ledger-test-{n}"));
        let _ = fs::remove_dir_all(&dir);
        // SAFETY: test-only env mutation; unique dir per counter.
        unsafe {
            std::env::set_var("XDG_DATA_HOME", &dir);
        }
        // ledger_path → $XDG_DATA_HOME/asx-satellite/ops/ledger.jsonl
        let entry = OpsEntry {
            at: "2026-12-15T00:00:00Z".into(),
            action: "mcp_tool".into(),
            tool: Some("browser_evaluate".into()),
            trust_tag: TrustTag::Untrusted,
            ok: true,
            error: None,
            tab: None,
            container_id: None,
            actor: "mcp".into(),
            detail: None,
            screenshot_path: None,
            binary_sha256: None,
        };
        append(&entry);
        let path = ledger_path();
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("\"tool\":\"browser_evaluate\""));
        assert!(body.contains("\"trust_tag\":\"untrusted\""));
        assert!(body.ends_with('\n'));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_utc_epoch_zero() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn record_power_state_jsonl() {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("asx-ops-ledger-power-{n}"));
        let _ = fs::remove_dir_all(&dir);
        unsafe {
            std::env::set_var("XDG_DATA_HOME", &dir);
        }
        record_power_state(
            "Throttled",
            "Hibernated",
            Some("tab-1"),
            Some(serde_json::json!({ "reaped": true })),
        );
        let body = fs::read_to_string(ledger_path()).unwrap();
        assert!(body.contains("\"action\":\"power_state_changed\""));
        assert!(body.contains("\"from\":\"Throttled\""));
        assert!(body.contains("\"to\":\"Hibernated\""));
        assert!(body.contains("\"trust_tag\":\"fact\""));
        assert!(body.contains("\"reaped\":true"));
        let _ = fs::remove_dir_all(&dir);
    }
}

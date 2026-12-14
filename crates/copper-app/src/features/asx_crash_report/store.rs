//! On-disk crash report store under `$XDG_DATA_HOME/asx-satellite/crash-reports/`.

use copper_core::settings::keys;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_REPORTS: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub webkitgtk_version: String,
    pub gtk_version: String,
    pub timestamp: String,
    pub panic_message: String,
    pub location: String,
    pub thread: String,
    pub backtrace: String,
    #[serde(default = "default_github_repo")]
    pub github_repo: String,
}

fn default_github_repo() -> String {
    "aliceinailand/asx-satellite-rust".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ask,
    Always,
    Never,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Ask => "ask",
            Mode::Always => "always",
            Mode::Never => "never",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "always" => Mode::Always,
            "never" => Mode::Never,
            _ => Mode::Ask,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Ask => "Ask before submit",
            Mode::Always => "Automatically submit crash debug reports",
            Mode::Never => "Never submit",
        }
    }

    pub const ALL: [Mode; 3] = [Mode::Ask, Mode::Always, Mode::Never];
}

pub fn data_dir() -> PathBuf {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| copper_core::platform::home_dir().map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        return base.join("asx-satellite");
    }
    #[allow(unreachable_code)]
    {
        crate::features::asx_safety::config_dir()
    }
}

pub fn reports_dir() -> PathBuf {
    data_dir().join("crash-reports")
}

pub fn outbox_dir() -> PathBuf {
    data_dir().join("crash_outbox")
}

pub fn submitted_path() -> PathBuf {
    reports_dir().join("submitted.json")
}

/// Always-on local JSONL log (one scrubbed panic per line).
pub fn local_jsonl_path() -> PathBuf {
    reports_dir().join("crashes.jsonl")
}

/// Append one compact JSON object and a newline. Creates parent dirs.
pub fn append_jsonl_file(path: &Path, report: &Report) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_vec(report)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if !line.ends_with(b"\n") {
        line.push(b'\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(&line)?;
    f.flush()?;
    Ok(())
}

pub fn mode(shell: &crate::shell::Shell) -> Mode {
    Mode::parse(
        shell
            .settings()
            .string(keys::CRASH_REPORTS_MODE)
            .unwrap_or("ask"),
    )
}

pub fn set_mode(shell: &crate::shell::Shell, mode: Mode) {
    shell.update_settings(|st| st.set(keys::CRASH_REPORTS_MODE, mode.as_str()));
}

pub fn write_report(report: &Report) -> std::io::Result<PathBuf> {
    // Panic hook must finish the write before returning (`panic = "abort"`).
    let path = write_report_to(&reports_dir(), report)?;
    let _ = write_report_to(&outbox_dir(), report);
    let _ = append_jsonl_file(&local_jsonl_path(), report);
    eprintln!("Crash report logged: {}", path.display());
    Ok(path)
}

pub fn write_report_to(dir: &Path, report: &Report) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let id = short_id();
    // Filename uses timestamp chars safe for files.
    let stamp = report
        .timestamp
        .replace(':', "")
        .replace('Z', "")
        .replace('T', "-");
    let name = format!("{stamp}-{id}.json");
    let path = dir.join(&name);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(report)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)?;
    let _ = enforce_retention_in(dir);
    Ok(path)
}

fn short_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    format!("{:04x}", ((nanos ^ pid) & 0xffff) as u16)
}

pub fn enforce_retention_in(dir: &Path) -> std::io::Result<()> {
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n != "submitted.json" && !n.ends_with(".tmp"))
        })
        .filter_map(|p| {
            let meta = std::fs::metadata(&p).ok()?;
            let modified = meta.modified().ok()?;
            Some((modified, p))
        })
        .collect();
    if files.len() <= MAX_REPORTS {
        return Ok(());
    }
    files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let drop_n = files.len() - MAX_REPORTS;
    for (_, path) in files.into_iter().take(drop_n) {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// Pending report JSON files (not submitted.json, not in outbox).
pub fn list_pending_reports() -> Vec<PathBuf> {
    let dir = reports_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n != "submitted.json")
        })
        .collect();
    out.sort();
    out
}

pub fn list_outbox() -> Vec<PathBuf> {
    let dir = outbox_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
        .collect();
    out.sort();
    out
}

pub fn read_report(path: &Path) -> Result<Report, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

pub fn delete_all_reports() -> Result<usize, String> {
    let mut n = 0usize;
    for path in list_pending_reports() {
        if std::fs::remove_file(&path).is_ok() {
            n += 1;
        }
    }
    for path in list_outbox() {
        if std::fs::remove_file(&path).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

pub fn move_to_outbox(path: &Path) -> std::io::Result<PathBuf> {
    let dest_dir = outbox_dir();
    std::fs::create_dir_all(&dest_dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no name"))?;
    let dest = dest_dir.join(name);
    std::fs::rename(path, &dest)?;
    Ok(dest)
}

//! Privacy-preserving panic crash reports for ASX Satellite.
//!
//! Local capture is always on: a pretty JSON file plus one line in
//! `~/.local/share/asx-satellite/crash-reports/crashes.jsonl`. Nothing is
//! copied into the git checkout unless the user clicks **Submit**, or
//! Settings → Privacy → Crash debug reports is **Automatically submit**.
//!
//! Submit appends the scrubbed record to `bugreports/crashes.jsonl` in the
//! Satellite repo. It does **not** open GitHub Issues.
//!
//! Distinct from [`copper_shell_core::crash`] (tab/page crash records).

mod scrub;
mod store;
mod submit;
mod ui;

pub use scrub::{scrub_report_strings, scrub_text};
pub use store::{
    Mode, delete_all_reports, list_pending_reports, mode, reports_dir, set_mode,
};
pub use submit::{can_submit, repo_bugreports_path, repo_root};

use store::{Report, write_report};
use std::panic;
use std::sync::Once;

/// Product repo (provenance on each JSON record — not an Issues tracker).
pub const GITHUB_OWNER: &str = "aliceinailand";
pub const GITHUB_REPO: &str = "asx-satellite-rust";

static HOOK: Once = Once::new();

/// Install the chained panic hook. Call once at process start, before GTK.
pub fn install_panic_hook() {
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let _ = capture_panic(info);
            previous(info);
        }));
    });
}

/// After the shell is up: retry outbox, then consent / auto-submit.
pub fn register(shell: &crate::shell::Shell) {
    ui::on_shell_ready(shell);
}

fn capture_panic(info: &panic::PanicHookInfo<'_>) -> std::io::Result<()> {
    let message = panic_message(info);
    let location = info
        .location()
        .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_else(|| "unknown".into());
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    let backtrace = format!("{}", std::backtrace::Backtrace::force_capture());

    let mut report = Report {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        webkitgtk_version: webkit_version(),
        gtk_version: gtk_version(),
        timestamp: utc_now_rfc3339(),
        panic_message: message,
        location,
        thread,
        backtrace,
        github_repo: format!("{GITHUB_OWNER}/{GITHUB_REPO}"),
    };
    scrub::scrub_report_strings(&mut report);
    scrub::enforce_size_cap(&mut report);
    write_report(&report).map(|_| ())
}

fn panic_message(info: &panic::PanicHookInfo<'_>) -> String {
    if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "Box<Any>".into()
    }
}

fn webkit_version() -> String {
    std::panic::catch_unwind(|| {
        format!(
            "{}.{}.{}",
            webkit6::functions::major_version(),
            webkit6::functions::minor_version(),
            webkit6::functions::micro_version()
        )
    })
    .unwrap_or_else(|_| "unknown".into())
}

fn gtk_version() -> String {
    std::panic::catch_unwind(|| {
        format!(
            "{}.{}.{}",
            gtk4::major_version(),
            gtk4::minor_version(),
            gtk4::micro_version()
        )
    })
    .unwrap_or_else(|_| "unknown".into())
}

fn utc_now_rfc3339() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Minimal UTC formatter (no chrono dep): YYYY-MM-DDTHH:MM:SSZ via civil math.
    let (y, mo, d, h, mi, s) = civil_utc(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn civil_utc(mut secs: u64) -> (i32, u32, u32, u32, u32, u32) {
    let s = (secs % 60) as u32;
    secs /= 60;
    let mi = (secs % 60) as u32;
    secs /= 60;
    let h = (secs % 24) as u32;
    let mut days = secs / 24;
    let mut y = 1970_i32;
    loop {
        let diy = if is_leap(y) { 366 } else { 365 };
        if days < diy {
            break;
        }
        days -= diy;
        y += 1;
    }
    let mdays = [
        31,
        if is_leap(y) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut mo = 1_u32;
    for &len in &mdays {
        if days < len as u64 {
            return (y, mo, days as u32 + 1, h, mi, s);
        }
        days -= len as u64;
        mo += 1;
    }
    (y, 12, 31, h, mi, s)
}

fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrub::scrub_text;
    use store::{MAX_REPORTS, Report, enforce_retention_in};

    #[test]
    fn scrub_redacts_home_and_tokens() {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/alice".into());
        let raw = format!(
            "path {home}/secret ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijkl Bearer abcdefghijklmnopqrstuvwxyz012345 sk-abcdefghijklmnopqrst AKIAIOSFODNN7EXAMPLE"
        );
        let out = scrub_text(&raw);
        assert!(out.contains('~'), "{out}");
        assert!(!out.contains(&home), "{out}");
        assert!(out.contains("[REDACTED]"), "{out}");
        assert!(!out.contains("ghp_ABCDEF"), "{out}");
        assert!(!out.contains("AKIAIOSFODNN7EXAMPLE"), "{out}");
    }

    #[test]
    fn retention_keeps_max_50() {
        let dir = std::env::temp_dir().join(format!(
            "asx-crash-ret-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..55 {
            // Distinct filenames so path sort breaks mtime ties.
            let name = format!("20260101-{:04}.json", i);
            let path = dir.join(&name);
            let r = sample_report(&format!("panic-{i}"));
            let bytes = serde_json::to_vec_pretty(&r).unwrap();
            std::fs::write(&path, bytes).unwrap();
        }
        enforce_retention_in(&dir).unwrap();
        let count = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .count();
        assert!(count <= MAX_REPORTS, "count={count}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dedup_skips_second_submit() {
        let dir = std::env::temp_dir().join(format!("asx-crash-dedup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let submitted = dir.join("submitted.json");
        let bt = "fake backtrace frame 1\nfake backtrace frame 2";
        let hash = submit::backtrace_hash(bt);
        submit::record_submission_at(&submitted, &hash, true).unwrap();
        assert!(submit::already_submitted_at(&submitted, &hash).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sample_report(msg: &str) -> Report {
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
            backtrace: "bt".into(),
            github_repo: "aliceinailand/asx-satellite-rust".into(),
        }
    }
}

//! Real-time memory monitor for ASX Satellite.
//!
//! Tracks resident memory (RSS) of the main process and all WebKitWebProcess
//! children. Updates the UI on memory-relevant events (tab create/close, page
//! load, process crash, hibernation, etc.).
//!
//! Uses event-driven updates (instant feedback to user) + background leak
//! detection (30s timer, logs only, doesn't update display).

use procfs::process::Process;
use std::process::Command;

/// Read total RSS (in bytes) for the main process + all WebKitWebProcess children.
///
/// Cost: ~50-100 µs (one pgrep + N status reads). Called on events only, never on a timer.
/// 
/// Uses procfs 0.16 `status().vmrss` (kB) × 1024, same unit as the live
/// kill/reload path in `crate::memory_monitor`. `/proc/pid/statm` is page
/// counts (`resident * procfs::page_size()`), not kibibytes.
///
/// # Errors
/// Returns `None` if unable to read `/proc`, call `pgrep`, or parse output.
pub fn total_rss_bytes() -> Option<u64> {
    let my_pid = std::process::id() as i32;
    let mut total: u64 = 0;

    if let Some(kb) = rss_kb(my_pid) {
        total += kb.saturating_mul(1024);
    }

    // Find all WebKitWebProcess children
    let output = Command::new("pgrep")
        .arg("-f")
        .arg("WebKitWebProcess")
        .output()
        .ok()?;

    let pids: Vec<i32> = String::from_utf8(output.stdout)
        .ok()?
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect();

    for pid in pids {
        if let Some(kb) = rss_kb(pid) {
            total += kb.saturating_mul(1024);
        }
    }

    Some(total)
}

fn rss_kb(pid: i32) -> Option<u64> {
    Process::new(pid).ok()?.status().ok()?.vmrss
}

/// Format bytes as human-readable string (e.g., "412 MB").
pub fn format_rss(bytes: u64) -> String {
    let mb = bytes / (1024 * 1024);
    format!("{} MB", mb)
}

/// Build a status string for the memory monitor label.
///
/// Example: "RAM: 412 MB · 3 tabs · 1 hibernated"
/// If no hibernated tabs: "RAM: 412 MB · 3 tabs"
pub fn status_string(total_rss: u64, tab_count: usize, hibernated_count: usize) -> String {
    let rss_text = format_rss(total_rss);
    
    if hibernated_count > 0 {
        format!(
            "RAM: {} · {} tabs · {} hibernated",
            rss_text, tab_count, hibernated_count
        )
    } else {
        format!("RAM: {} · {} tabs", rss_text, tab_count)
    }
}

/// Background leak detector: runs on a 30s timer.
///
/// Logs if memory drifted > 10 MB without a corresponding event.
/// Does NOT update the display (that's event-driven).
#[derive(Debug)]
pub struct LeakDetector {
    pub last_rss: u64,
    pub had_event: bool,
}

impl LeakDetector {
    pub fn new(initial_rss: u64) -> Self {
        Self {
            last_rss: initial_rss,
            had_event: false,
        }
    }

    /// Check if memory drifted without an event. Returns the delta in MB (or 0).
    ///
    /// Call this on the 30s timer. If delta > 10 MB and no event occurred,
    /// the return value is non-zero (the drift amount).
    pub fn check_for_drift(&mut self, current_rss: u64) -> i64 {
        let delta = current_rss as i64 - self.last_rss as i64;
        let drift_mb = delta / (1024 * 1024);

        let result = if drift_mb.abs() > 10 && !self.had_event {
            drift_mb  // Log this drift
        } else {
            0  // No anomaly
        };

        self.last_rss = current_rss;
        self.had_event = false;  // Reset for next window

        result
    }

    /// Mark that an event occurred (tab open, close, load, etc.).
    /// This prevents the leak detector from logging normal memory changes.
    pub fn mark_event(&mut self) {
        self.had_event = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_rss_megabytes() {
        assert_eq!(format_rss(0), "0 MB");
        assert_eq!(format_rss(1024 * 1024), "1 MB");
        assert_eq!(format_rss(412 * 1024 * 1024), "412 MB");
    }

    #[test]
    fn status_string_with_tabs() {
        let status = status_string(412 * 1024 * 1024, 3, 0);
        assert_eq!(status, "RAM: 412 MB · 3 tabs");
    }

    #[test]
    fn status_string_with_hibernated() {
        let status = status_string(412 * 1024 * 1024, 3, 1);
        assert_eq!(status, "RAM: 412 MB · 3 tabs · 1 hibernated");
    }

    #[test]
    fn leak_detector_ignores_normal_drift_with_event() {
        let mut detector = LeakDetector::new(100 * 1024 * 1024);
        detector.mark_event();
        
        // Memory grew by 20 MB, but we marked an event
        let drift = detector.check_for_drift(120 * 1024 * 1024);
        
        assert_eq!(drift, 0);  // No anomaly logged
    }

    #[test]
    fn leak_detector_reports_drift_without_event() {
        let mut detector = LeakDetector::new(100 * 1024 * 1024);
        // Don't mark_event()
        
        // Memory grew by 20 MB, no event
        let drift = detector.check_for_drift(120 * 1024 * 1024);
        
        assert_eq!(drift, 20);  // Log the drift
    }

    #[test]
    fn leak_detector_ignores_small_drift() {
        let mut detector = LeakDetector::new(100 * 1024 * 1024);
        // Don't mark_event()
        
        // Memory grew by 5 MB (< 10 MB threshold)
        let drift = detector.check_for_drift(105 * 1024 * 1024);
        
        assert_eq!(drift, 0);  // No anomaly (below threshold)
    }

    #[test]
    fn page_size_is_at_least_4k() {
        assert!(procfs::page_size() >= 4096);
    }

    #[test]
    fn rss_kb_self_is_nonzero() {
        let kb = rss_kb(std::process::id() as i32).expect("self rss");
        assert!(kb > 0);
    }
}

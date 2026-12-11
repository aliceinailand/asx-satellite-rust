// crates/copper-app/src/memory_monitor.rs
// Per-tab memory monitor: tracks WebKitWebProcess RSS, reloads on soft limit, kills on hard limit

use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;

/// Configuration for the memory monitor.
#[derive(Debug, Clone)]
pub struct MemoryMonitorConfig {
    /// Poll interval (default: 5 seconds)
    pub poll_interval: Duration,
    /// Soft limit: trigger reload (default: 676 MiB)
    pub soft_limit_kb: u64,
    /// Hard limit: SIGKILL the process (default: 2048 MiB)
    pub hard_limit_kb: u64,
}

impl Default for MemoryMonitorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(5),
            soft_limit_kb: 676 * 1024,   // 676 MiB
            hard_limit_kb: 2048 * 1024,  // 2 GiB
        }
    }
}

/// Event from the memory monitor to be handled by the UI.
#[derive(Debug, Clone)]
pub enum MemoryEvent {
    /// Soft limit exceeded: tab should be reloaded (forces GC)
    SoftLimitExceeded { tab_id: u32, rss_mib: u64 },
    /// Hard limit exceeded: process killed (WebKit auto-restarts)
    HardLimitExceeded { tab_id: u32, rss_mib: u64 },
    /// Process died unexpectedly
    ProcessDied { tab_id: u32 },
}

/// Tracks the WebKitWebProcess PID for each tab.
/// Note: We store only PIDs, not WebView references. WebView is not Send/Sync
/// because it's a GTK object. For soft limit reload, we send an event via mpsc channel.
#[derive(Default)]
pub struct MemoryMonitor {
    config: MemoryMonitorConfig,
    /// tab_id → web_process_pid
    tracked: HashMap<u32, i32>,
}

/// A handle to the running memory monitor, shared across threads.
/// Use this to register and unregister tabs for memory tracking.
pub struct MemoryMonitorHandle {
    inner: Arc<Mutex<MemoryMonitor>>,
}

impl Clone for MemoryMonitorHandle {
    fn clone(&self) -> Self {
        Self { inner: Arc::clone(&self.inner) }
    }
}

impl MemoryMonitorHandle {
    /// Register a tab's web process for monitoring.
    pub fn track(&self, tab_id: u32, web_process_pid: i32) {
        if let Ok(mut monitor) = self.inner.lock() {
            monitor.track(tab_id, web_process_pid);
        }
    }

    /// Unregister a tab (called on tab close).
    pub fn untrack(&self, tab_id: u32) {
        if let Ok(mut monitor) = self.inner.lock() {
            monitor.untrack(tab_id);
        }
    }
}

impl MemoryMonitor {
    pub fn new(config: MemoryMonitorConfig) -> Self {
        Self { config, tracked: HashMap::new() }
    }

    /// Register a tab's web process for monitoring.
    pub fn track(&mut self, tab_id: u32, web_process_pid: i32) {
        self.tracked.insert(tab_id, web_process_pid);
    }

    /// Unregister a tab (called on tab close).
    pub fn untrack(&mut self, tab_id: u32) {
        self.tracked.remove(&tab_id);
    }

    /// Start the background monitoring thread.
    /// Returns (monitor handle for the UI thread, receiver channel for events).
    /// The receiver will emit `MemoryEvent`s that the UI should handle.
    pub fn start(self) -> (MemoryMonitorHandle, std::sync::mpsc::Receiver<MemoryEvent>) {
        let (tx, rx) = channel();
        let monitor = Arc::new(Mutex::new(self));
        let monitor_clone = Arc::clone(&monitor);

        let handle = std::thread::spawn(move || {
            let config = monitor_clone.lock().unwrap().config.clone();
            loop {
                std::thread::sleep(config.poll_interval);
                let mut m = monitor_clone.lock().unwrap();
                m.check_all(&tx);
            }
        });

        // Detach the thread so it runs independently (we don't store the JoinHandle).
        let _ = handle;

        (MemoryMonitorHandle { inner: monitor }, rx)
    }

    /// Check all tracked tabs. Call from the monitoring thread.
    fn check_all(&mut self, tx: &Sender<MemoryEvent>) {
        let mut to_remove = Vec::new();

        for (tab_id, pid) in self.tracked.iter() {
            // Read VmRSS from /proc/PID/status
            let rss_kb = match read_vm_rss(*pid) {
                Some(rss) => rss,
                None => {
                    // Process already dead — remove from tracking
                    let _ = tx.send(MemoryEvent::ProcessDied { tab_id: *tab_id });
                    to_remove.push(*tab_id);
                    continue;
                }
            };

            let rss_mib = rss_kb / 1024;

            if rss_kb > self.config.hard_limit_kb {
                // HARD LIMIT: kill the web process. WebKit auto-restarts it.
                eprintln!(
                    "[memory-monitor] Tab {} (PID {}): {} MiB > {} MiB hard limit. Killing.",
                    tab_id, pid, rss_mib, self.config.hard_limit_kb / 1024
                );
                let _ = signal::kill(Pid::from_raw(*pid), Signal::SIGKILL);
                let _ = tx.send(MemoryEvent::HardLimitExceeded { tab_id: *tab_id, rss_mib });

            } else if rss_kb > self.config.soft_limit_kb {
                // SOFT LIMIT: send event to UI thread (which will reload the page)
                eprintln!(
                    "[memory-monitor] Tab {} (PID {}): {} MiB > {} MiB soft limit. Sending reload event.",
                    tab_id, pid, rss_mib, self.config.soft_limit_kb / 1024
                );
                let _ = tx.send(MemoryEvent::SoftLimitExceeded { tab_id: *tab_id, rss_mib });
            }
        }

        for tab_id in to_remove {
            self.tracked.remove(&tab_id);
        }
    }
}

/// Read VmRSS (in kB) from /proc/PID/status.
/// Returns None if the process no longer exists.
fn read_vm_rss(pid: i32) -> Option<u64> {
    let status_path = format!("/proc/{}/status", pid);
    let content = std::fs::read_to_string(&status_path).ok()?;
    
    for line in content.lines() {
        if line.starts_with("VmRSS:") {
            // Format: "VmRSS:            1234 kB"
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                return parts[1].parse::<u64>().ok();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_vm_rss_current_process() {
        // Test on the current process (should always exist)
        let pid = std::process::id() as i32;
        let rss = read_vm_rss(pid);
        assert!(rss.is_some());
        assert!(rss.unwrap() > 0); // Some memory in use
    }

    #[test]
    fn test_config_defaults() {
        let config = MemoryMonitorConfig::default();
        assert_eq!(config.soft_limit_kb, 676 * 1024);
        assert_eq!(config.hard_limit_kb, 2048 * 1024);
        assert_eq!(config.poll_interval, Duration::from_secs(5));
    }

    #[test]
    fn test_track_untrack() {
        let mut monitor = MemoryMonitor::new(MemoryMonitorConfig::default());
        let pid = std::process::id() as i32;
        
        monitor.track(1, pid);
        assert!(monitor.tracked.contains_key(&1));
        
        monitor.untrack(1);
        assert!(!monitor.tracked.contains_key(&1));
    }

    #[test]
    fn test_memory_event_send() {
        // Verify that MemoryEvent can be sent through a channel
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(MemoryEvent::SoftLimitExceeded { tab_id: 1, rss_mib: 700 }).unwrap();
        
        let event = rx.recv().unwrap();
        match event {
            MemoryEvent::SoftLimitExceeded { tab_id, rss_mib } => {
                assert_eq!(tab_id, 1);
                assert_eq!(rss_mib, 700);
            }
            _ => panic!("Wrong event type"),
        }
    }
}



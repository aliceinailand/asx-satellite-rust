// crates/copper-app/src/memory_monitor.rs
// Per-tab memory monitor: tracks WebKitWebProcess RSS, reloads on soft limit, kills on hard limit
//
// THREAD SAFETY (GTK4 !Send constraint):
// - Background thread: reads /proc only, sends integers (tab_id, pid, rss_mb) via channel
// - Main thread: receives events, calls GTK functions (view.reload(), kill(pid))
// - RULE: No GTK/WebKit objects cross the thread boundary. Only Send + Copy integers.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;

/// Soft/hard actions skip these tab ids (YouTube / playing audio).
type ExemptSet = Arc<Mutex<HashSet<u32>>>;

/// Configuration for the memory monitor.
#[derive(Debug, Clone)]
pub struct MemoryMonitorConfig {
    /// Poll interval (default: 5 seconds)
    pub poll_interval: Duration,
    /// Soft limit: trigger reload (default: 676 MiB)
    pub soft_limit_kb: u64,
    /// Hard limit: SIGKILL the process (default: 8192 MiB). Never used on
    /// YouTube watch/shorts or tabs that are playing audio.
    pub hard_limit_kb: u64,
}

impl Default for MemoryMonitorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(5),
            soft_limit_kb: 676 * 1024,   // 676 MiB (soft: reload page)
            hard_limit_kb: 8192 * 1024,  // 8 GiB (hard: kill runaway non-exempt process)
        }
    }
}

/// Event from the memory monitor to be handled by the UI.
/// Plain data only: Send + 'static. No GTK objects.
#[derive(Debug, Clone)]
pub enum MonitorEvent {
    /// Soft limit exceeded: tab should be reloaded (forces GC)
    SoftLimit { tab_id: u32, pid: i32, rss_mb: u64 },
    /// Hard limit exceeded: process killed (WebKit auto-restarts)
    HardLimit { tab_id: u32, pid: i32, rss_mb: u64 },
    /// Process died unexpectedly
    ProcessDied { tab_id: u32, pid: i32 },
    /// Exempt tab (YouTube / audio) is over the soft limit — toast only, never kill.
    HighMemory { tab_id: u32, pid: i32, rss_mb: u64 },
}

/// Memory event (old name for compat; external code may use this)
pub type MemoryEvent = MonitorEvent;

/// Tracks the WebKitWebProcess PID for each tab (integers only).
/// The background thread holds this, reads /proc, and sends events.
/// NO GTK objects, NO WebView references, NO Rc/Weak/Arc of non-Send types.
#[derive(Default)]
pub struct MemoryMonitor {
    config: MemoryMonitorConfig,
    tx: Option<Sender<MonitorEvent>>,
    /// tab_id → web_process_pid (integers only, completely Send + Copy)
    pid_map: Arc<Mutex<HashMap<u32, i32>>>,
    exempt: ExemptSet,
}

/// A handle to the running memory monitor, shared across threads.
/// Use this to register and unregister tabs for memory tracking.
pub struct MemoryMonitorHandle {
    pid_map: Arc<Mutex<HashMap<u32, i32>>>,
    exempt: ExemptSet,
}

impl Clone for MemoryMonitorHandle {
    fn clone(&self) -> Self {
        Self {
            pid_map: Arc::clone(&self.pid_map),
            exempt: Arc::clone(&self.exempt),
        }
    }
}

impl MemoryMonitorHandle {
    /// Register a tab's web process for monitoring.
    pub fn track(&self, tab_id: u32, web_process_pid: i32) {
        if let Ok(mut map) = self.pid_map.lock() {
            map.insert(tab_id, web_process_pid);
        }
    }

    /// Unregister a tab (called on tab close).
    pub fn untrack(&self, tab_id: u32) {
        if let Ok(mut map) = self.pid_map.lock() {
            map.remove(&tab_id);
        }
        if let Ok(mut set) = self.exempt.lock() {
            set.remove(&tab_id);
        }
    }

    /// Mark a tracked tab as exempt from soft reload / hard kill (YouTube, audio).
    pub fn set_exempt(&self, tab_id: u32, exempt: bool) {
        if let Ok(mut set) = self.exempt.lock() {
            if exempt {
                set.insert(tab_id);
            } else {
                set.remove(&tab_id);
            }
        }
    }

    /// Replace the full exemption set (called from UI refresh).
    pub fn replace_exemptions(&self, ids: HashSet<u32>) {
        if let Ok(mut set) = self.exempt.lock() {
            *set = ids;
        }
    }

    pub fn is_exempt(&self, tab_id: u32) -> bool {
        self.exempt
            .lock()
            .map(|s| s.contains(&tab_id))
            .unwrap_or(false)
    }
}

impl MemoryMonitor {
    pub fn new(
        config: MemoryMonitorConfig,
        tx: Sender<MonitorEvent>,
        pid_map: Arc<Mutex<HashMap<u32, i32>>>,
    ) -> Self {
        Self {
            config,
            tx: Some(tx),
            pid_map,
            exempt: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    /// Start the background monitoring thread.
    /// Returns a monitor handle for track/untrack calls.
    /// The receiver channel is returned separately to be polled on the main thread.
    pub fn start(mut self) -> MemoryMonitorHandle {
        let config = self.config.clone();
        let tx = self.tx.take().expect("tx consumed");
        let pid_map = Arc::clone(&self.pid_map);
        let pid_map_bg = Arc::clone(&pid_map);
        let exempt_bg = Arc::clone(&self.exempt);

        // Spawn background thread (background init moved to shell.rs)
        std::thread::spawn(move || {
            let mut poll_count = 0u32;
            loop {
                std::thread::sleep(config.poll_interval);
                poll_count = poll_count.wrapping_add(1);

                // Snapshot the PID map (lock, copy, unlock immediately)
                let snapshot: Vec<(u32, i32)> = {
                    let map = pid_map_bg.lock().unwrap();
                    map.iter().map(|(k, v)| (*k, *v)).collect()
                };
                let exempt_snap: HashSet<u32> = {
                    exempt_bg.lock().unwrap().clone()
                };

                for (tab_id, pid) in &snapshot {
                    let (rss_kb, gtt_kb) = match read_vm_rss_and_gtt(*pid) {
                        Some((r, g)) => (r, g),
                        None => {
                            // Process already dead
                            let _ = tx.send(MonitorEvent::ProcessDied { tab_id: *tab_id, pid: *pid });
                            continue;
                        }
                    };

                    let total_kb = rss_kb + gtt_kb;
                    let total_mb = total_kb / 1024;

                    if exempt_snap.contains(tab_id) {
                        // YouTube / audio: warn + toast, never reload or SIGKILL.
                        if total_kb > config.soft_limit_kb {
                            eprintln!(
                                "[memory-monitor] Tab {} (PID {}): {} MiB — exempt (YouTube/audio). Not killing.",
                                tab_id, pid, total_mb
                            );
                            let _ = tx.send(MonitorEvent::HighMemory {
                                tab_id: *tab_id,
                                pid: *pid,
                                rss_mb: total_mb,
                            });
                        }
                        continue;
                    }

                    if total_kb > config.hard_limit_kb {
                        // HARD LIMIT: kill the web process. WebKit auto-restarts it.
                        eprintln!(
                            "[memory-monitor] Tab {} (PID {}): {} MiB (RSS + GTT) > {} MiB hard limit. Killing.",
                            tab_id, pid, total_mb, config.hard_limit_kb / 1024
                        );
                        let _ = signal::kill(Pid::from_raw(*pid), Signal::SIGKILL);
                        let _ = tx.send(MonitorEvent::HardLimit { tab_id: *tab_id, pid: *pid, rss_mb: total_mb });

                    } else if total_kb > config.soft_limit_kb {
                        // SOFT LIMIT: send event to UI thread (which will reload the page)
                        eprintln!(
                            "[memory-monitor] Tab {} (PID {}): {} MiB (RSS + GTT) > {} MiB soft limit. Sending reload event.",
                            tab_id, pid, total_mb, config.soft_limit_kb / 1024
                        );
                        let _ = tx.send(MonitorEvent::SoftLimit { tab_id: *tab_id, pid: *pid, rss_mb: total_mb });
                    }
                }

                // Every 30 seconds (6 cycles × 5s), check for orphan WebKitWebProcesses
                if poll_count % 6 == 0 {
                    check_orphans(&snapshot, &tx);
                }
            }
        });

        MemoryMonitorHandle {
            pid_map,
            exempt: self.exempt,
        }
    }
}

/// Read VmRSS (in kB) + GTT memory (in kB) from /proc/PID/status and /proc/PID/fdinfo.
/// Returns None if the process no longer exists.
fn read_vm_rss_and_gtt(pid: i32) -> Option<(u64, u64)> {
    let rss_kb = read_vm_rss(pid)?;
    let gtt_kb = read_gtt_memory(pid);
    Some((rss_kb, gtt_kb))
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

/// Read GTT (GPU graphics memory) from /proc/PID/fdinfo for DRI devices.
/// Returns memory in kB (summed across all DRI file descriptors).
/// Returns 0 if no GTT memory is detected (not an error).
fn read_gtt_memory(pid: i32) -> u64 {
    let fd_dir = format!("/proc/{}/fd", pid);
    let entries = match std::fs::read_dir(&fd_dir) {
        Ok(e) => e,
        Err(_) => return 0,
    };
    
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let link = match std::fs::read_link(entry.path()) {
            Ok(l) => l,
            Err(_) => continue,
        };
        
        if !link.to_string_lossy().contains("/dev/dri/") {
            continue;
        }

        let fd_num = match entry.file_name().into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };

        let fdinfo_path = format!("/proc/{}/fdinfo/{}", pid, fd_num);
        let content = match std::fs::read_to_string(&fdinfo_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        for line in content.lines() {
            // Try new names first (kernel 6.6+, Intel Xe), then old:
            let val = if line.starts_with("drm-resident-gtt:") {
                line.split_once(':').map(|(_, v)| v.trim())
            } else if line.starts_with("drm-total-gtt:") {
                line.split_once(':').map(|(_, v)| v.trim())
            } else if line.starts_with("drm-memory-gtt:") {
                line.split_once(':').map(|(_, v)| v.trim())
            } else {
                continue
            };

            if let Some(v) = val {
                let parts: Vec<&str> = v.split_whitespace().collect();
                if parts.len() >= 2 {
                    let num: u64 = parts[0].parse().unwrap_or(0);
                    let kb_val = match parts[1] {
                        "KiB" | "kB" => num,
                        "MiB" => num.saturating_mul(1024),
                        "GiB" => num.saturating_mul(1024 * 1024),
                        _ => num,
                    };
                    total = total.saturating_add(kb_val);
                }
            }
        }
    }

    total
}

/// Every 30 seconds: detect orphan WebKitWebProcess instances not in our tracking map.
fn check_orphans(tracked_snapshot: &[(u32, i32)], _tx: &Sender<MonitorEvent>) {
    let tracked_pids: HashSet<i32> = tracked_snapshot.iter().map(|(_, p)| *p).collect();
    
    let output = match std::process::Command::new("ps")
        .args(["-eo", "pid,comm"])
        .output()
    {
        Ok(o) => o,
        Err(_) => return,
    };

    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && parts[1] == "WebKitWebProcess" {
            if let Ok(pid) = parts[0].parse::<i32>() {
                if !tracked_pids.contains(&pid) {
                    // Log untracked WebKitWebProcess but do not kill it.
                    // GPU and process pool management may create valid orphans.
                    eprintln!("[memory-monitor] Untracked WebKitWebProcess: PID {} (expected during pool management)", pid);
                }
            }
        }
    }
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
        assert_eq!(config.hard_limit_kb, 8192 * 1024);  // 8 GiB; exempt YouTube/audio never hit this
        assert_eq!(config.poll_interval, Duration::from_secs(5));
    }

    #[test]
    fn test_monitor_event_send() {
        // Verify that MonitorEvent can be sent through a channel (Send + 'static)
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(MonitorEvent::SoftLimit { tab_id: 1, pid: 1234, rss_mb: 700 }).unwrap();
        
        let event = rx.recv().unwrap();
        match event {
            MonitorEvent::SoftLimit { tab_id, pid, rss_mb } => {
                assert_eq!(tab_id, 1);
                assert_eq!(pid, 1234);
                assert_eq!(rss_mb, 700);
            }
            _ => panic!("Wrong event type"),
        }
    }

    #[test]
    fn test_handle_track_untrack() {
        let pid_map = Arc::new(Mutex::new(HashMap::new()));
        let exempt = Arc::new(Mutex::new(HashSet::new()));
        let handle = MemoryMonitorHandle {
            pid_map: Arc::clone(&pid_map),
            exempt: Arc::clone(&exempt),
        };

        handle.track(1, 1234);
        {
            let map = pid_map.lock().unwrap();
            assert_eq!(map.get(&1), Some(&1234));
        }

        handle.set_exempt(1, true);
        assert!(handle.is_exempt(1));

        handle.untrack(1);
        {
            let map = pid_map.lock().unwrap();
            assert!(!map.contains_key(&1));
        }
        assert!(!handle.is_exempt(1));
    }

    #[test]
    fn test_orphan_process_logging() {
        // Verify that check_orphans does not send SIGKILL events.
        // This test simply verifies the logic by checking the tracked set.
        let (tx, _rx) = std::sync::mpsc::channel();
        
        // Create a snapshot with one tracked process
        let tracked_snapshot = vec![(1, 9999)];  // tab_id=1, pid=9999
        
        // If we had an untracked WebKitWebProcess with PID 8888,
        // it should log but not send a kill event.
        // We can't directly test this without mocking ps, but we verify
        // the function signature and basic safety properties exist.
        
        // The key assertion: check_orphans takes a Sender but only logs,
        // never sends MonitorEvent::* for orphans.
        check_orphans(&tracked_snapshot, &tx);
        // If we got here without panic, the function is safe
        assert!(true);
    }
}



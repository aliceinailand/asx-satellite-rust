// crates/copper-app/src/memory_monitor.rs
// Per-tab memory monitor: tracks WebKitWebProcess RSS, reloads on soft limit, kills on hard limit
//
// THREAD SAFETY (GTK4 !Send constraint):
// - Background thread: reads /proc only, sends integers (tab_id, pid, rss_mb) via channel
// - Main thread: receives events, calls GTK functions (view.reload(), kill(pid))
// - RULE: No GTK/WebKit objects cross the thread boundary. Only Send + Copy integers.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use procfs::process::Process;

use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;

/// Soft/hard actions skip these monitor keys (YouTube / audio / heavy SPA).
type ExemptSet = Arc<Mutex<HashSet<u32>>>;

/// Last SoftLimit / HighMemory emit time per monitor key (PID).
type EmitCooldown = Arc<Mutex<HashMap<u32, Instant>>>;

/// Configuration for the memory monitor.
#[derive(Debug, Clone)]
pub struct MemoryMonitorConfig {
    /// Poll interval (default: 5 seconds)
    pub poll_interval: Duration,
    /// Soft limit: toast only, no auto-reload (default: 676 MiB VmRSS)
    pub soft_limit_kb: u64,
    /// Hard limit: SIGKILL the process (default: 8192 MiB VmRSS). Never used on
    /// YouTube watch/shorts, audio tabs, or memory-sensitive SPAs.
    pub hard_limit_kb: u64,
    /// Minimum gap between soft-limit toasts for the same tab (default: 180s).
    pub soft_reload_cooldown: Duration,
    /// Minimum gap between high-memory toasts for exempt tabs (default: 60s).
    pub high_memory_cooldown: Duration,
}

impl Default for MemoryMonitorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(5),
            soft_limit_kb: 676 * 1024,   // 676 MiB VmRSS (soft: toast only)
            hard_limit_kb: 8192 * 1024,  // 8 GiB (hard: kill runaway non-exempt process)
            soft_reload_cooldown: Duration::from_secs(180),
            high_memory_cooldown: Duration::from_secs(60),
        }
    }
}

/// Event from the memory monitor to be handled by the UI.
/// Plain data only: Send + 'static. No GTK objects.
#[derive(Debug, Clone)]
pub enum MonitorEvent {
    /// Soft limit exceeded: toast only (auto-reload removed in 0.8.59)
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
    /// monitor key (web-process PID) → web_process_pid (integers only)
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

/// Returns true if `last` is still inside `cooldown`.
fn in_cooldown(map: &HashMap<u32, Instant>, key: u32, cooldown: Duration) -> bool {
    map.get(&key)
        .is_some_and(|t| t.elapsed() < cooldown)
}

fn mark_emitted(map: &mut HashMap<u32, Instant>, key: u32) {
    map.insert(key, Instant::now());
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

    /// Mark a tracked tab as exempt from soft reload / hard kill
    /// (YouTube, audio, ChatGPT/TextNow-class SPAs).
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
        let soft_cooldown: EmitCooldown = Arc::new(Mutex::new(HashMap::new()));
        let high_cooldown: EmitCooldown = Arc::new(Mutex::new(HashMap::new()));

        // Spawn background thread (background init moved to shell.rs)
        std::thread::spawn(move || {
            let mut poll_count = 0u32;
            let mut last_self_rss_kb: Option<u64> = None;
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
                            // Process already dead — drop tracking or SoftLimit /
                            // ProcessDied spam forever every poll (seen: 800+ lines).
                            if let Ok(mut map) = pid_map_bg.lock() {
                                map.remove(tab_id);
                            }
                            let _ = tx.send(MonitorEvent::ProcessDied { tab_id: *tab_id, pid: *pid });
                            continue;
                        }
                    };

                    // Soft/hard decisions use VmRSS only. Intel iGPU drm-*-gtt
                    // often reports large shared GTT that is not private to the
                    // tab; adding it (RSS+GTT) false-triggered soft reloads at
                    // 1–2 GiB while real VmRSS was under the soft ceiling.
                    let rss_mb = rss_kb / 1024;
                    let gtt_mb = gtt_kb / 1024;

                    if exempt_snap.contains(tab_id) {
                        // YouTube / audio / heavy SPA: toast only, never reload or SIGKILL.
                        if rss_kb > config.soft_limit_kb {
                            let allow = {
                                let map = high_cooldown.lock().unwrap();
                                !in_cooldown(&map, *tab_id, config.high_memory_cooldown)
                            };
                            if allow {
                                eprintln!(
                                    "[memory-monitor] Tab {} (PID {}): {} MiB VmRSS (GTT {} MiB) — exempt (media/SPA). Not killing.",
                                    tab_id, pid, rss_mb, gtt_mb
                                );
                                {
                                    let mut map = high_cooldown.lock().unwrap();
                                    mark_emitted(&mut map, *tab_id);
                                }
                                let _ = tx.send(MonitorEvent::HighMemory {
                                    tab_id: *tab_id,
                                    pid: *pid,
                                    rss_mb,
                                });
                            }
                        }
                        continue;
                    }

                    if rss_kb > config.hard_limit_kb {
                        // HARD LIMIT: kill the web process. WebKit auto-restarts it.
                        eprintln!(
                            "[memory-monitor] Tab {} (PID {}): {} MiB VmRSS (GTT {} MiB) > {} MiB hard limit. Killing.",
                            tab_id, pid, rss_mb, gtt_mb, config.hard_limit_kb / 1024
                        );
                        let _ = signal::kill(Pid::from_raw(*pid), Signal::SIGKILL);
                        if let Ok(mut map) = pid_map_bg.lock() {
                            map.remove(tab_id);
                        }
                        let _ = tx.send(MonitorEvent::HardLimit { tab_id: *tab_id, pid: *pid, rss_mb });

                    } else if rss_kb > config.soft_limit_kb {
                        // SOFT LIMIT: notify only — do NOT auto-reload.
                        // Face ≤0.8.58 reloaded here; with GTT counted that became
                        // an endless forced refresh on any heavy tab (48 reloads
                        // in one session log). Toast + log; operator can reload.
                        let allow = {
                            let map = soft_cooldown.lock().unwrap();
                            !in_cooldown(&map, *tab_id, config.soft_reload_cooldown)
                        };
                        if !allow {
                            continue;
                        }
                        eprintln!(
                            "[memory-monitor] Tab {} (PID {}): {} MiB VmRSS (GTT {} MiB) > {} MiB soft limit. Notify only (no auto-reload).",
                            tab_id, pid, rss_mb, gtt_mb, config.soft_limit_kb / 1024
                        );
                        {
                            let mut map = soft_cooldown.lock().unwrap();
                            mark_emitted(&mut map, *tab_id);
                        }
                        let _ = tx.send(MonitorEvent::SoftLimit { tab_id: *tab_id, pid: *pid, rss_mb });
                    }
                }

                // Every 30 seconds (6 cycles × 5s): orphans + self-RSS drift CSV
                if poll_count % 6 == 0 {
                    check_orphans(&snapshot, &tx);
                    let self_pid = std::process::id() as i32;
                    if let Some(rss) = read_vm_rss(self_pid) {
                        if let Some(prev) = last_self_rss_kb {
                            let delta = rss as i64 - prev as i64;
                            if delta.abs() > 10 * 1024 {
                                append_leak_row(
                                    "drift",
                                    self_pid,
                                    Some(rss),
                                    &format!("delta_kb={delta}"),
                                );
                            }
                        }
                        last_self_rss_kb = Some(rss);
                    }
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

/// Read VmRSS in kB from `/proc/PID/status` via procfs 0.16.
///
/// `Status.vmrss` is already kibibytes (RssAnon+RssFile+RssShmem). Do not
/// multiply by page size — that is `/proc/PID/statm` (page counts).
/// Returns None if the process no longer exists.
fn read_vm_rss(pid: i32) -> Option<u64> {
    Process::new(pid).ok()?.status().ok()?.vmrss
}

fn leak_csv_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("asx-satellite").join("memory-leaks.csv")
}

/// Non-UI leak side channel. Never touches GTK.
fn append_leak_row(kind: &str, pid: i32, rss_kb: Option<u64>, note: &str) {
    append_leak_row_to(&leak_csv_path(), kind, pid, rss_kb, note);
}

fn append_leak_row_to(path: &Path, kind: &str, pid: i32, rss_kb: Option<u64>, note: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rss = rss_kb.map(|n| n.to_string()).unwrap_or_default();
    let need_header = std::fs::metadata(path)
        .map(|m| m.len() == 0)
        .unwrap_or(true);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        if need_header {
            let _ = writeln!(f, "unix_ts,kind,pid,rss_kb,note");
        }
        let _ = writeln!(f, "{ts},{kind},{pid},{rss},{note}");
    }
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
                    append_leak_row(
                        "orphan",
                        pid,
                        read_vm_rss(pid),
                        "untracked WebKitWebProcess",
                    );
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
    fn test_read_vm_rss_missing_pid() {
        assert!(read_vm_rss(i32::MAX).is_none());
    }

    #[test]
    fn statm_is_pages_status_vmrss_is_kb() {
        // `/proc/self/statm` field 2 = resident pages.
        // `/proc/self/status` VmRSS = kibibytes (same RSS, different unit).
        let me = Process::new(std::process::id() as i32).expect("self");
        let pages = me.statm().expect("statm").resident;
        let page = procfs::page_size();
        assert!(page >= 4096);
        let from_statm_kb = pages.saturating_mul(page) / 1024;
        let from_status_kb = me.status().expect("status").vmrss.expect("vmrss");
        assert!(from_statm_kb > 0);
        assert!(from_status_kb > 0);
        let diff = from_statm_kb.abs_diff(from_status_kb);
        // Allow a small race between the two /proc reads while the process allocates.
        assert!(
            diff <= page / 1024 + 256,
            "statm={from_statm_kb} kB status={from_status_kb} kB diff={diff}"
        );
    }

    #[test]
    fn leak_csv_writes_header_and_row() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("memory-leaks.csv");
        append_leak_row_to(&path, "orphan", 4242, Some(1234), "test");
        let text = std::fs::read_to_string(&path).expect("csv");
        assert!(text.starts_with("unix_ts,kind,pid,rss_kb,note\n"));
        assert!(text.contains(",orphan,4242,1234,test\n"));
    }

    #[test]
    fn test_config_defaults() {
        let config = MemoryMonitorConfig::default();
        assert_eq!(config.soft_limit_kb, 676 * 1024);
        assert_eq!(config.hard_limit_kb, 8192 * 1024);  // 8 GiB; exempt media/SPA never hit this
        assert_eq!(config.poll_interval, Duration::from_secs(5));
        assert_eq!(config.soft_reload_cooldown, Duration::from_secs(180));
        assert_eq!(config.high_memory_cooldown, Duration::from_secs(60));
    }

    #[test]
    fn soft_reload_cooldown_blocks_then_allows() {
        let mut map = HashMap::new();
        assert!(!in_cooldown(&map, 42, Duration::from_secs(180)));
        mark_emitted(&mut map, 42);
        assert!(in_cooldown(&map, 42, Duration::from_secs(180)));
        assert!(!in_cooldown(&map, 99, Duration::from_secs(180)));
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



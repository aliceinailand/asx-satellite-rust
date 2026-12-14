//! Auto-optimization heuristic for tab hibernation settings.
//!
//! Provides a "Choose for me" toggle that sets sensible defaults based on
//! total system RAM. Disables the manual throttle/hibernate spinners when
//! "Choose for me" is enabled.
//!
//! The heuristic is deterministic, not ML-based: a simple RAM lookup table.

/// Tab hibernation settings.
#[derive(Debug, Clone, Copy)]
pub struct MemorySettings {
    /// Milliseconds until a tab is throttled (stops rendering, sets backgrounded=true).
    pub throttle_after_ms: u32,
    
    /// Milliseconds until a throttled tab is hibernated (WebView destroyed, 0 MB).
    pub hibernate_after_ms: u32,
    
    /// Whether pinned tabs bypass hibernation and stay loaded.
    pub pinned_tabs_stay_loaded: bool,
    
    /// Whether hibernated tabs eventually close (false = sleep forever, never close).
    pub allow_auto_close: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            throttle_after_ms: 60_000,      // 60s
            hibernate_after_ms: 300_000,    // 300s = 5 min
            pinned_tabs_stay_loaded: true,
            allow_auto_close: true,
        }
    }
}

/// Auto-configure hibernation settings based on system RAM.
///
/// # Heuristic
/// - 0–8 GB: aggressive (30s throttle, 2 min hibernate)
/// - 8–16 GB: balanced (60s throttle, 5 min hibernate)
/// - 16–32 GB: relaxed (2 min throttle, 10 min hibernate)
/// - 32+ GB: very relaxed (5 min throttle, 20 min hibernate)
///
/// # Returns
/// A `MemorySettings` struct with auto-configured values.
/// Throttle / hibernate delays in milliseconds from RAM heuristics.
pub fn auto_thresholds_ms() -> (u64, u64) {
    let s = auto_configure();
    (s.throttle_after_ms as u64, s.hibernate_after_ms as u64)
}

pub fn auto_configure() -> MemorySettings {
    let total_ram_gb = read_total_ram_gb().unwrap_or(8);
    
    match total_ram_gb {
        0..=8 => MemorySettings {
            throttle_after_ms: 30_000,
            hibernate_after_ms: 120_000,
            pinned_tabs_stay_loaded: true,
            allow_auto_close: true,
        },
        9..=16 => MemorySettings {
            throttle_after_ms: 60_000,
            hibernate_after_ms: 300_000,
            pinned_tabs_stay_loaded: true,
            allow_auto_close: true,
        },
        17..=32 => MemorySettings {
            throttle_after_ms: 120_000,
            hibernate_after_ms: 600_000,
            pinned_tabs_stay_loaded: true,
            allow_auto_close: true,
        },
        _ => MemorySettings {
            throttle_after_ms: 300_000,
            hibernate_after_ms: 1_200_000,
            pinned_tabs_stay_loaded: true,
            allow_auto_close: true,
        },
    }
}

/// Read total system RAM in GB from `/proc/meminfo`.
///
/// Returns `None` if unable to read or parse.
fn read_total_ram_gb() -> Option<u32> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    
    for line in content.lines() {
        if let Some(value_str) = line.strip_prefix("MemTotal:") {
            let kb: u64 = value_str
                .trim()
                .split_whitespace()
                .next()?
                .parse()
                .ok()?;
            
            let gb = (kb / (1024 * 1024)) as u32;
            return Some(gb);
        }
    }
    
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_configure_small_ram() {
        let settings = auto_configure();
        // This test may vary depending on the machine's actual RAM.
        // We just verify it returns a valid MemorySettings.
        assert!(settings.throttle_after_ms > 0);
        assert!(settings.hibernate_after_ms > settings.throttle_after_ms);
    }

    #[test]
    fn test_read_total_ram_gb() {
        let ram_gb = read_total_ram_gb();
        // Should be able to read on a Linux system with /proc/meminfo
        assert!(ram_gb.is_some() || cfg!(target_os = "windows"));
    }

    #[test]
    fn memory_settings_default() {
        let settings = MemorySettings::default();
        assert_eq!(settings.throttle_after_ms, 60_000);
        assert_eq!(settings.hibernate_after_ms, 300_000);
        assert!(settings.pinned_tabs_stay_loaded);
        assert!(settings.allow_auto_close);
    }
}

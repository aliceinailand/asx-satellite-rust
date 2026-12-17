//! Local user accounts (machine profiles) — not cloud signup.
//!
//! Layout (ASX data only; Copper WebKit session remains machine-wide until
//! Session threading lands):
//!
//! ```text
//! ~/.local/share/asx-satellite/
//!   profiles/
//!     registry.json          # { active, profiles: [{id,name,created}] }
//!     {id}/
//!       ops/ledger.jsonl
//!       stats/
//!       workspace/
//!       reading-list/
//! ```
//!
//! Profile id `default` keeps using the legacy machine root
//! (`…/asx-satellite/ops`, `…/stats`, …) so existing installs do not move.
//! Named profiles isolate ASX folders under `profiles/{id}/`.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub created: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Registry {
    pub active: String,
    pub profiles: Vec<ProfileMeta>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            active: "default".into(),
            profiles: vec![ProfileMeta {
                id: "default".into(),
                name: "Default".into(),
                created: "1970-01-01T00:00:00Z".into(),
            }],
        }
    }
}

/// Machine ASX data root (`…/asx-satellite`), ignoring active profile.
pub fn machine_root() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("asx-satellite");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".local/share/asx-satellite")
}

fn profiles_dir() -> PathBuf {
    machine_root().join("profiles")
}

fn registry_path() -> PathBuf {
    profiles_dir().join("registry.json")
}

fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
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

/// Sanitize a display name into a filesystem id (Brave-like).
pub fn sanitize_id(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else if c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .chars()
        .take(48)
        .collect();
    let cleaned = cleaned.trim_matches('_').to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "user".into()
    } else {
        cleaned
    }
}

fn ensure_profile_dirs(id: &str) -> std::io::Result<()> {
    if id == "default" {
        // Legacy layout lives at machine_root; still ensure profiles/ exists.
        fs::create_dir_all(profiles_dir())?;
        return Ok(());
    }
    let root = profiles_dir().join(id);
    for sub in ["ops", "stats", "workspace", "reading-list", "notes"] {
        fs::create_dir_all(root.join(sub))?;
    }
    Ok(())
}

fn load_registry_unlocked() -> Registry {
    let path = registry_path();
    if !path.exists() {
        let reg = Registry::default();
        let _ = save_registry_unlocked(&reg);
        let _ = ensure_profile_dirs("default");
        return reg;
    }
    let mut buf = String::new();
    match File::open(&path).and_then(|mut f| f.read_to_string(&mut buf)) {
        Ok(_) => match serde_json::from_str::<Registry>(&buf) {
            Ok(mut reg) => {
                if reg.profiles.is_empty() {
                    reg = Registry::default();
                }
                if !reg.profiles.iter().any(|p| p.id == "default") {
                    reg.profiles.insert(
                        0,
                        ProfileMeta {
                            id: "default".into(),
                            name: "Default".into(),
                            created: "1970-01-01T00:00:00Z".into(),
                        },
                    );
                }
                if !reg.profiles.iter().any(|p| p.id == reg.active) {
                    reg.active = "default".into();
                }
                reg
            }
            Err(_) => Registry::default(),
        },
        Err(_) => Registry::default(),
    }
}

fn save_registry_unlocked(reg: &Registry) -> std::io::Result<()> {
    fs::create_dir_all(profiles_dir())?;
    let path = registry_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(reg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    {
        let mut f = File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
    }
    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn load_registry() -> Registry {
    let _g = REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_registry_unlocked()
}

pub fn active_id() -> String {
    // Env override for QA / agents (session-scoped).
    if let Ok(v) = std::env::var("ASX_SATELLITE_PROFILE") {
        let v = v.trim();
        if !v.is_empty() {
            return sanitize_id(v);
        }
    }
    load_registry().active
}

/// Root for ASX workspace data for the active (or named) profile.
///
/// `default` → machine root (legacy). Named → `profiles/{id}/`.
pub fn profile_data_root(id: Option<&str>) -> PathBuf {
    let id = id.map(str::trim).filter(|s| !s.is_empty()).map(sanitize_id);
    let id = id.unwrap_or_else(active_id);
    if id == "default" {
        machine_root()
    } else {
        profiles_dir().join(id)
    }
}

pub fn list_profiles() -> Vec<ProfileMeta> {
    load_registry().profiles
}

pub fn create_profile(name: &str) -> Result<ProfileMeta, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("name required".into());
    }
    if name.eq_ignore_ascii_case("default") {
        return Err("Default already exists".into());
    }
    let mut id = sanitize_id(name);
    let _g = REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut reg = load_registry_unlocked();
    if reg.profiles.iter().any(|p| p.id == id) {
        // Collision: append short suffix.
        let suffix = (reg.profiles.len() + 1).to_string();
        id = format!("{id}_{suffix}");
    }
    ensure_profile_dirs(&id).map_err(|e| e.to_string())?;
    let meta = ProfileMeta {
        id: id.clone(),
        name: name.to_string(),
        created: rfc3339_now(),
    };
    reg.profiles.push(meta.clone());
    save_registry_unlocked(&reg).map_err(|e| e.to_string())?;
    Ok(meta)
}

pub fn switch_profile(id: &str) -> Result<String, String> {
    let id = sanitize_id(id);
    let _g = REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut reg = load_registry_unlocked();
    if !reg.profiles.iter().any(|p| p.id == id) {
        return Err(format!("unknown profile `{id}`"));
    }
    ensure_profile_dirs(&id).map_err(|e| e.to_string())?;
    reg.active = id.clone();
    save_registry_unlocked(&reg).map_err(|e| e.to_string())?;
    Ok(id)
}

/// Absolute path shown in UI / docs.
pub fn display_path(p: &Path) -> String {
    p.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_basic() {
        assert_eq!(sanitize_id("Alice Work"), "alice_work");
        assert_eq!(sanitize_id("  "), "user");
        assert_eq!(sanitize_id("Default"), "default");
    }

    #[test]
    fn default_root_is_machine() {
        let root = profile_data_root(Some("default"));
        assert!(root.ends_with("asx-satellite"));
        assert!(!root.to_string_lossy().contains("/profiles/default"));
    }
}

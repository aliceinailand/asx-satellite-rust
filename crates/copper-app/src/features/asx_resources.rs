//! Public optional content from [`aliceinailand/asx-resources`]: root **`catalog.json`**,
//! `satellite/lang/*.jsonl`, `satellite/games/*.asx`. Local registry:
//! `{data}/installed.json`; cached catalog `{data}/addons/pkg/catalog.cache.json`.

use copper_mcp::local_profiles::profile_data_root;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::copy;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// GitHub raw base ([`asx-resources`](https://github.com/aliceinailand/asx-resources)).
pub const RESOURCES_RAW_BASE: &str = "https://raw.githubusercontent.com/aliceinailand/asx-resources";

/// Deprecated alias (packages repo era).
pub const PACKAGES_RAW_BASE: &str = RESOURCES_RAW_BASE;

const LAUNCH_CATALOG_TIMEOUT_SECS: u64 = 5;
const REFRESH_CATALOG_TIMEOUT_SECS: u64 = 15;
const INSTALL_DOWNLOAD_TIMEOUT_SECS: u64 = 120;

static CATALOG_CACHE: Mutex<Option<CachedCatalog>> = Mutex::new(None);

#[derive(Clone, Debug)]
struct CachedCatalog {
    fetched_at: u64,
    body: ResourcesCatalog,
}

/// Normalized catalog (from `catalog.json` or legacy `index.json`).
#[derive(Clone, Debug, Default)]
pub struct ResourcesCatalog {
    /// Date or semver stamp — match with remote to skip rewrite on launch.
    pub version: String,
    pub generated: String,
    pub satellite: SatelliteSection,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SatelliteSection {
    #[serde(default)]
    pub lang: HashMap<String, PackRef>,
    #[serde(default)]
    pub games: HashMap<String, GameRef>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PackRef {
    #[serde(default, alias = "v")]
    pub version: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, alias = "size")]
    pub bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GameRef {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "v")]
    pub version: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, alias = "size")]
    pub bytes: u64,
    #[serde(default)]
    pub min_satellite: String,
}

#[derive(Deserialize)]
struct CatalogJson {
    #[serde(default)]
    format: String,
    #[serde(default)]
    version: serde_json::Value,
    #[serde(default)]
    generated: String,
    #[serde(default)]
    packages: Option<PackagesSection>,
    #[serde(default)]
    satellite: Option<SatelliteSection>,
}

#[derive(Deserialize, Default)]
struct PackagesSection {
    #[serde(default)]
    lang: HashMap<String, PackRef>,
    #[serde(default)]
    games: HashMap<String, GameRef>,
}

#[derive(Deserialize)]
struct LegacyIndexJson {
    #[serde(default)]
    version: serde_json::Value,
    #[serde(default)]
    satellite: SatelliteSection,
}

/// Human-readable pack size for catalog UI (`size` / `bytes` field).
pub fn format_pack_size(bytes: u64) -> String {
    if bytes == 0 {
        return "—".into();
    }
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

pub fn catalog_games_total_bytes(catalog: &ResourcesCatalog) -> u64 {
    catalog
        .satellite
        .games
        .values()
        .map(|g| g.bytes)
        .sum()
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct InstalledRegistry {
    #[serde(default)]
    pub lang: HashMap<String, PackRef>,
    #[serde(default)]
    pub games: HashMap<String, GameRef>,
}

pub fn resources_git_ref() -> String {
    std::env::var("ASX_RESOURCES_GITHUB_REF")
        .ok()
        .or_else(|| std::env::var("ASX_PACKAGES_GITHUB_REF").ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "main".to_string())
}

pub fn catalog_raw_url() -> String {
    format!(
        "{RESOURCES_RAW_BASE}/{}/catalog.json",
        resources_git_ref()
    )
}

fn catalog_disk_cache_path() -> PathBuf {
    pkg_root().join("catalog.cache.json")
}

fn legacy_index_disk_cache_path() -> PathBuf {
    pkg_root().join("index.cache.json")
}

pub fn pkg_root() -> PathBuf {
    profile_data_root(None)
        .join("addons")
        .join("pkg")
}

pub fn games_install_root() -> PathBuf {
    pkg_root().join("games")
}

pub fn installed_registry_path() -> PathBuf {
    profile_data_root(None).join("installed.json")
}

pub fn register(_shell: &crate::shell::Shell) {
    glib::spawn_future_local(async move {
        let _ = gio::spawn_blocking(launch_poll_catalog_blocking).await;
    });
}

fn version_token(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_catalog_bytes(raw: &str) -> Result<ResourcesCatalog, String> {
  let v: serde_json::Value = serde_json::from_str(raw).map_err(|e| format!("catalog JSON: {e}"))?;
    if v.get("packages").is_some() || v.get("format").and_then(|f| f.as_str()) == Some("asx-resources-catalog") {
        let c: CatalogJson = serde_json::from_value(v).map_err(|e| e.to_string())?;
        let version = version_token(&c.version);
        let satellite = c.packages.map(|p| SatelliteSection {
            lang: p.lang,
            games: p.games,
        }).or(c.satellite).unwrap_or_default();
        return Ok(ResourcesCatalog {
            version,
            generated: c.generated,
            satellite,
        });
    }
    let leg: LegacyIndexJson = serde_json::from_str(raw).map_err(|e| format!("legacy index: {e}"))?;
    Ok(ResourcesCatalog {
        version: version_token(&leg.version),
        generated: String::new(),
        satellite: leg.satellite,
    })
}

fn read_disk_catalog_raw() -> Option<String> {
    for path in [catalog_disk_cache_path(), legacy_index_disk_cache_path()] {
        if let Ok(raw) = fs::read_to_string(&path) {
            return Some(raw);
        }
    }
    None
}

/// Load catalog: memory → disk cache (no network).
pub fn cached_catalog() -> Option<ResourcesCatalog> {
    if let Ok(guard) = CATALOG_CACHE.lock() {
        if let Some(c) = guard.as_ref() {
            return Some(c.body.clone());
        }
    }
    if let Some(raw) = read_disk_catalog_raw() {
        if let Ok(body) = parse_catalog_bytes(&raw) {
            if let Ok(mut guard) = CATALOG_CACHE.lock() {
                *guard = Some(CachedCatalog {
                    fetched_at: now_epoch(),
                    body: body.clone(),
                });
            }
            return Some(body);
        }
    }
    None
}

/// Alias for older call sites.
pub fn cached_index() -> Option<ResourcesCatalog> {
    cached_catalog()
}

fn store_catalog_cache(raw: &str, body: &ResourcesCatalog) {
    if let Some(parent) = catalog_disk_cache_path().parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(catalog_disk_cache_path(), raw.as_bytes());
    if let Ok(mut guard) = CATALOG_CACHE.lock() {
        *guard = Some(CachedCatalog {
            fetched_at: now_epoch(),
            body: body.clone(),
        });
    }
}

fn fetch_catalog_network(timeout_secs: u64) -> Result<(String, ResourcesCatalog), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())?;
    let url = catalog_raw_url();
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("network: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let raw = resp.text().map_err(|e| e.to_string())?;
    let body = parse_catalog_bytes(&raw)?;
    Ok((raw, body))
}

/// Startup: one GET (5s). Same `version` as cache → keep cache; offline → cache; no cache → discovery off.
pub fn launch_poll_catalog_blocking() -> Result<Option<ResourcesCatalog>, String> {
    let prior = cached_catalog();
    match fetch_catalog_network(LAUNCH_CATALOG_TIMEOUT_SECS) {
        Ok((raw, body)) => {
            if let Some(ref p) = prior {
                if !p.version.is_empty() && p.version == body.version {
                    return Ok(Some(p.clone()));
                }
            }
            store_catalog_cache(&raw, &body);
            Ok(Some(body))
        }
        Err(_) => Ok(prior),
    }
}

/// Manual refresh — always rewrite cache on success.
pub fn refresh_catalog_blocking() -> Result<ResourcesCatalog, String> {
    let (raw, body) = fetch_catalog_network(REFRESH_CATALOG_TIMEOUT_SECS)?;
    store_catalog_cache(&raw, &body);
    Ok(body)
}

/// Cache-first; network only when no cache (install path).
pub fn poll_catalog_blocking(force_network: bool) -> Result<ResourcesCatalog, String> {
    if !force_network {
        if let Some(c) = cached_catalog() {
            return Ok(c);
        }
    }
    let (raw, body) = fetch_catalog_network(REFRESH_CATALOG_TIMEOUT_SECS)?;
    store_catalog_cache(&raw, &body);
    Ok(body)
}

pub fn load_installed_registry() -> InstalledRegistry {
    let path = installed_registry_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return InstalledRegistry::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_installed_registry(reg: &InstalledRegistry) -> Result<(), String> {
    let path = installed_registry_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(reg).map_err(|e| e.to_string())?;
    fs::write(&path, raw).map_err(|e| e.to_string())
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn game_installed(id: &str) -> bool {
    let dir = games_install_root().join(id);
    dir.is_dir() && (dir.join("manifest.json").is_file() || dir.join("pack.json").is_file())
}

/// True when a face `games/` (or share) pack has `{id}.html` or manifest `file`.
fn flat_pack_html_present(id: &str) -> bool {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let roots = [
        home.join(".local/share/asx-satellite/games"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../games"),
        PathBuf::from(dirs_data_copper()).join("games"),
        home.join(".local/share/copper/games"),
    ];
    for root in roots {
        let direct = root.join(format!("{id}.html"));
        if direct.is_file() {
            return true;
        }
        let Ok(raw) = fs::read_to_string(root.join("manifest.json")) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<JsonValue>(&raw) else {
            continue;
        };
        if let Some(arr) = v.get("games").and_then(|g| g.as_array()) {
            for g in arr {
                if g.get("id").and_then(|x| x.as_str()) != Some(id) {
                    continue;
                }
                if let Some(file) = g.get("file").and_then(|x| x.as_str()) {
                    if root.join(file).is_file() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn dirs_data_copper() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(|p| PathBuf::from(p).join("copper"))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/copper"))
        })
        .unwrap_or_else(|| PathBuf::from("/tmp/copper"))
}

pub fn resolve_game_pack_dir(id: &str) -> Option<PathBuf> {
    let dir = games_install_root().join(id);
    if dir.is_dir() {
        if dir.join("manifest.json").is_file() || dir.join("pack.json").is_file() {
            return Some(dir);
        }
    }
    None
}

/// Per-game install: `satellite/games/{id}.asx` → `addons/pkg/games/{id}/`.
pub fn install_game_blocking(id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("invalid game id".into());
    }
    let catalog = poll_catalog_blocking(false)?;
    let meta = catalog
        .satellite
        .games
        .get(id)
        .ok_or_else(|| format!("game “{id}” not in resources catalog"))?;
    let rel = if meta.url.is_empty() {
        format!("satellite/games/{id}.asx")
    } else {
        meta.url.clone()
    };
    let url = if rel.starts_with("http://") || rel.starts_with("https://") {
        rel.clone()
    } else {
        format!(
            "{RESOURCES_RAW_BASE}/{}/{}",
            resources_git_ref(),
            rel.trim_start_matches('/')
        )
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(INSTALL_DOWNLOAD_TIMEOUT_SECS))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().map_err(|e| format!("network: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    let got = hex_sha256(bytes.as_ref());
    if meta.sha256.is_empty() || !meta.sha256.eq_ignore_ascii_case(&got) {
        return Err(format!("sha256 mismatch for {id}"));
    }
    let root = games_install_root();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let staging = root.join(format!("{id}.downloading"));
    if staging.is_dir() {
        fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let part = staging.join("package.asx.downloading");
    fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    extract_asx_zip(&part, &staging)?;
    let _ = fs::remove_file(&part);
    let dest = root.join(id);
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
    }
    fs::rename(&staging, &dest).map_err(|e| e.to_string())?;
    let mut reg = load_installed_registry();
    reg.games.insert(
        id.to_string(),
        GameRef {
            name: meta.name.clone(),
            description: meta.description.clone(),
            version: meta.version.clone(),
            sha256: meta.sha256.clone(),
            url: rel,
            bytes: meta.bytes,
            min_satellite: meta.min_satellite.clone(),
        },
    );
    save_installed_registry(&reg)?;
    Ok(())
}

pub fn remove_game(id: &str) -> Result<(), String> {
    let id = id.trim();
    if !valid_resource_id(id) {
        return Err("invalid game id".into());
    }
    let dir = games_install_root().join(id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    let staging = games_install_root().join(format!("{id}.downloading"));
    if staging.is_dir() {
        let _ = fs::remove_dir_all(&staging);
    }
    let mut reg = load_installed_registry();
    reg.games.remove(id);
    save_installed_registry(&reg)?;
    Ok(())
}

fn valid_resource_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
}

fn manage_resources_blocking(action: &str, ids: &[String]) -> Result<(usize, Vec<String>), String> {
    if action != "install" && action != "remove" {
        return Err("invalid resource action".into());
    }
    let catalog = poll_catalog_blocking(false)?;
    let mut completed = 0;
    let mut errors = Vec::new();
    for key in ids.iter().take(256) {
        let Some((kind, id)) = key.split_once(':') else { continue };
        if !valid_resource_id(id) { continue; }
        let result = match (kind, action) {
            ("game", "install") if catalog.satellite.games.contains_key(id) && !game_installed(id) => install_game_blocking(id),
            ("game", "remove") if catalog.satellite.games.contains_key(id) && game_installed(id) => remove_game(id),
            ("lang", "install") if id != "en" && catalog.satellite.lang.contains_key(id) && !crate::i18n::pack_cached(id) => crate::i18n::download_pack_blocking(id).map(|_| ()),
            ("lang", "remove") if id != "en" && catalog.satellite.lang.contains_key(id) && crate::i18n::pack_cached(id) => crate::i18n::remove_pack(id),
            _ => continue,
        };
        match result {
            Ok(()) => completed += 1,
            Err(error) => errors.push(format!("{key}: {error}")),
        }
    }
    Ok((completed, errors))
}

pub fn manage_resources_async(shell: &crate::shell::Shell, action: &str, ids: Vec<String>) {
    let action = action.to_string();
    let weak = shell.downgrade();
    shell.toast("Updating optional downloads…");
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || manage_resources_blocking(&action, &ids)).await;
        let Some(shell) = weak.upgrade() else { return };
        match result {
            Ok(Ok((count, errors))) => {
                if errors.is_empty() {
                    shell.toast(&format!("Updated {count} optional download(s)"));
                } else {
                    shell.toast(&format!("Updated {count}; {} failed: {}", errors.len(), errors[0]));
                }
            }
            Ok(Err(error)) => shell.toast(&format!("Optional downloads: {error}")),
            Err(_) => shell.toast("Optional downloads failed"),
        }
        if let Some(tab) = shell.active_id() { shell.reload(&tab); }
    });
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn zip_out_path(dest: &Path, name: &str) -> Result<PathBuf, String> {
    if name.contains('\0') || name.contains("..") {
        return Err("zip path traversal".into());
    }
    for component in Path::new(name).components() {
        if matches!(component, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return Err("zip path traversal".into());
        }
    }
    let norm = dest.join(
        Path::new(name)
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s),
                _ => None,
            })
            .collect::<PathBuf>(),
    );
    if !norm.starts_with(dest) {
        return Err("zip path traversal".into());
    }
    Ok(norm)
}

fn extract_asx_zip(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        let out = zip_out_path(dest, &name)?;
        if name.ends_with('/') {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out).map_err(|e| e.to_string())?;
            copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }
    let manifest = dest.join("manifest.json");
    let legacy = dest.join("pack.json");
    if !manifest.is_file() && legacy.is_file() {
        fs::rename(&legacy, &manifest).map_err(|e| e.to_string())?;
    }
    if !manifest.is_file() {
        return Err("missing manifest.json in .asx".into());
    }
    Ok(())
}

/// Read game entry HTML path from an installed per-game directory.
pub fn installed_game_html(id: &str) -> Option<(PathBuf, JsonValue)> {
    let dir = resolve_game_pack_dir(id)?;
    let manifest_path = dir.join("manifest.json");
    let Ok(raw) = fs::read_to_string(&manifest_path) else {
        return None;
    };
    let v: JsonValue = serde_json::from_str(&raw).ok()?;
    let entry = v
        .get("entry")
        .and_then(|x| x.as_str())
        .unwrap_or("index.html");
    let html_path = dir.join(entry);
    if html_path.is_file() {
        Some((html_path, v))
    } else {
        None
    }
}

pub fn install_game_async(shell: &crate::shell::Shell, id: &str) {
    shell.toast(&format!("Installing {id}…"));
    let weak = shell.downgrade();
    let id = id.to_string();
    glib::spawn_future_local(async move {
        let id2 = id.clone();
        let result = gio::spawn_blocking(move || install_game_blocking(&id2)).await;
        let Some(shell) = weak.upgrade() else {
            return;
        };
        match result {
            Ok(Ok(())) => {
                shell.toast(&format!("Installed {id}"));
                if let Some(tab) = shell.active_id() {
                    shell.reload(&tab);
                }
            }
            Ok(Err(e)) => shell.toast(&format!("Install failed: {e}")),
            Err(_) => shell.toast("Install failed"),
        }
    });
}

/// Install every game listed in the cached/fetched catalog that is not already on disk.
pub fn install_all_games_blocking() -> Result<usize, String> {
    let catalog = poll_catalog_blocking(false)?;
    let mut installed = 0usize;
    for id in catalog.satellite.games.keys() {
        if game_installed(id) {
            continue;
        }
        install_game_blocking(id)?;
        installed += 1;
    }
    Ok(installed)
}

pub fn install_all_games_async(shell: &crate::shell::Shell) {
    shell.toast("Installing all games…");
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(install_all_games_blocking).await;
        let Some(shell) = weak.upgrade() else {
            return;
        };
        match result {
            Ok(Ok(n)) => {
                shell.toast(&format!("Installed {n} game pack(s)"));
                if let Some(id) = shell.active_id() {
                    shell.reload(&id);
                }
            }
            Ok(Err(e)) => shell.toast(&format!("Install all failed: {e}")),
            Err(_) => shell.toast("Install all failed"),
        }
    });
}

/// Catalog games that cannot be played yet (no `.asx` unpack and no flat HTML).
pub fn missing_catalog_game_ids() -> Result<Vec<(String, String)>, String> {
    let catalog = poll_catalog_blocking(false)?;
    let mut missing = Vec::new();
    for (id, meta) in &catalog.satellite.games {
        if game_installed(id) || installed_game_html(id).is_some() {
            continue;
        }
        // Flat pack HTML elsewhere still counts as present.
        if flat_pack_html_present(id) {
            continue;
        }
        let label = if meta.name.is_empty() {
            id.clone()
        } else {
            meta.name.clone()
        };
        missing.push((id.clone(), label));
    }
    missing.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()));
    Ok(missing)
}

/// On Games page open: check catalog, download each missing `.asx` with progress.
pub fn heal_games_async(shell: &crate::shell::Shell) {
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let listed = gio::spawn_blocking(missing_catalog_game_ids).await;
        let Some(shell) = weak.upgrade() else {
            return;
        };
        let missing = match listed {
            Ok(Ok(m)) => m,
            Ok(Err(e)) => {
                shell.toast(&format!("Games check failed: {e}"));
                push_games_progress(&shell, 0, 0, &format!("Check failed: {e}"), true);
                return;
            }
            Err(_) => {
                shell.toast("Games check failed");
                return;
            }
        };
        let total = missing.len();
        if total == 0 {
            push_games_progress(&shell, 0, 0, "All catalog games present", true);
            return;
        }
        push_games_progress(
            &shell,
            0,
            total,
            &format!("Downloading… {} missing", total),
            false,
        );
        let mut ok = 0usize;
        for (i, (id, name)) in missing.into_iter().enumerate() {
            let label = format!("Downloading… {name}");
            push_games_progress(&shell, i, total, &label, false);
            shell.toast(&label);
            let id2 = id.clone();
            let result = gio::spawn_blocking(move || install_game_blocking(&id2)).await;
            match result {
                Ok(Ok(())) => ok += 1,
                Ok(Err(e)) => shell.toast(&format!("Download failed ({name}): {e}")),
                Err(_) => shell.toast(&format!("Download failed ({name})")),
            }
            push_games_progress(&shell, i + 1, total, &label, false);
        }
        push_games_progress(
            &shell,
            total,
            total,
            &format!("Downloaded {ok}/{total}"),
            true,
        );
        shell.toast(&format!("Games heal: {ok}/{total} downloaded"));
        if let Some(tab) = shell.active_id() {
            shell.reload(&tab);
        }
    });
}

fn push_games_progress(
    shell: &crate::shell::Shell,
    cur: usize,
    total: usize,
    label: &str,
    done: bool,
) {
    let Some(tab) = shell.active_id() else {
        return;
    };
    let Some(page) = shell.page(&tab) else {
        return;
    };
    let label_js = serde_json::to_string(label).unwrap_or_else(|_| "\"\"".into());
    let js = format!(
        r#"(function(){{
  var box=document.getElementById('games-dl');
  var lab=document.getElementById('games-dl-label');
  var bar=document.getElementById('games-dl-bar');
  if(!box||!lab||!bar) return;
  box.hidden=false;
  lab.textContent={label};
  bar.max={total};
  bar.value={cur};
  if({done}) {{ setTimeout(function(){{ box.hidden=true; }}, 1200); }}
}})()"#,
        label = label_js,
        cur = cur,
        total = total.max(1),
        done = if done { "true" } else { "false" },
    );
    let page = page.clone();
    glib::spawn_future_local(async move {
        use copper_engine::{PageView, World};
        let _ = page.eval(&js, &World::Page).await;
    });
}

pub fn remove_game_async(shell: &crate::shell::Shell, id: &str) {
    let id = id.to_string();
    match remove_game(&id) {
        Ok(()) => {
            shell.toast(&format!("Uninstalled {id}"));
            if let Some(tab) = shell.active_id() {
                shell.reload(&tab);
            }
        }
        Err(e) => shell.toast(&format!("Remove failed: {e}")),
    }
}

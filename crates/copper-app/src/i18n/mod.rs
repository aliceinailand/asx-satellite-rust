//! Language packs on the public **ASX Resources** repo; download on pick, cache under
//! `addons/pkg/lang` as **`{code}.jsonl`**. Legacy `.po` caches still load. GTK keeps
//! its own gettext `.mo` — not mixed here. Offline: English chrome constants only.

use copper_core::settings::{keys, primary_ui_language_tag};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use sha2::{Digest, Sha256};

/// Optional content ([`aliceinailand/asx-resources`](https://github.com/aliceinailand/asx-resources)).
pub const RESOURCES_RAW_BASE: &str = crate::features::asx_resources::RESOURCES_RAW_BASE;

/// Deprecated aliases (packages repo era).
pub const PACKAGES_RAW_BASE: &str = RESOURCES_RAW_BASE;
pub const GITHUB_RAW_BASE: &str = RESOURCES_RAW_BASE;

pub fn pack_raw_url(code: &str) -> String {
    let base = normalize_lang_code(code);
    let git_ref = crate::features::asx_resources::resources_git_ref();
    format!("{RESOURCES_RAW_BASE}/{git_ref}/satellite/lang/{base}.jsonl")
}

/// Installed pack: `{data}/addons/pkg/lang/{code}.jsonl`
pub fn lang_install_dir() -> PathBuf {
    copper_mcp::local_profiles::profile_data_root(None)
        .join("addons")
        .join("pkg")
        .join("lang")
}

fn legacy_lang_cache_dir() -> PathBuf {
    copper_mcp::local_profiles::profile_data_root(None).join("i18n")
}

pub fn cache_dir() -> PathBuf {
    lang_install_dir()
}

fn cache_path_for_write(code: &str) -> PathBuf {
    lang_install_dir().join(format!("{}.jsonl", normalize_lang_code(code)))
}

fn resolve_cached_path(code: &str) -> Option<PathBuf> {
    let base = normalize_lang_code(code);
    let modern_jsonl = lang_install_dir().join(format!("{base}.jsonl"));
    if modern_jsonl.is_file() {
        return Some(modern_jsonl);
    }
    let modern_po = lang_install_dir().join(format!("{base}.po"));
    if modern_po.is_file() {
        return Some(modern_po);
    }
    for name in [format!("{base}.jsonl"), format!("{base}.po")] {
        let legacy = legacy_lang_cache_dir().join(&name);
        if legacy.is_file() {
            if let Some(parent) = modern_jsonl.parent() {
                let _ = std::fs::create_dir_all(parent);
                let dest = lang_install_dir().join(&name);
                if std::fs::copy(&legacy, &dest).is_ok() {
                    return Some(dest);
                }
            }
            return Some(legacy);
        }
    }
    None
}

pub fn normalize_lang_code(code: &str) -> String {
    code.split('-')
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase()
}

pub const STARTER_LANGS: &[(&str, &str)] = &[
    ("en", "English"),
    ("ar", "العربية"),
    ("he", "עברית"),
    ("fa", "فارسی"),
    ("ur", "اردو"),
    ("ru", "Русский"),
    ("ja", "日本語"),
    ("zh", "中文"),
    ("ko", "한국어"),
    ("hi", "हिन्दी"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("pt", "Português"),
    ("tr", "Türkçe"),
];

static MEM: Mutex<Option<(String, HashMap<String, String>)>> = Mutex::new(None);

fn parse_jsonl(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let (Some(k), Some(val)) = (
            v.get("key").and_then(|x| x.as_str()),
            v.get("value").and_then(|x| x.as_str()),
        ) {
            out.insert(k.to_string(), val.to_string());
        }
    }
    out
}

/// Legacy gettext `.po` subset (deprecated packs repo format).
pub fn parse_po(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut msgid: Option<String> = None;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid ") {
            msgid = Some(parse_po_quoted(rest));
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgstr ") {
            let Some(id) = msgid.take() else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            out.insert(id, parse_po_quoted(rest));
        }
    }
    out
}

fn parse_po_quoted(s: &str) -> String {
    let s = s.trim();
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        unescape_po(&s[1..s.len() - 1])
    } else {
        s.to_string()
    }
}

fn unescape_po(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\"') => out.push('\"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_pack_bytes(path: &Path, raw: &str) -> HashMap<String, String> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("po") => parse_po(raw),
        Some("jsonl") => parse_jsonl(raw),
        _ if raw.contains("msgid ") => parse_po(raw),
        _ => parse_jsonl(raw),
    }
}

fn english_fallback() -> HashMap<String, String> {
    HashMap::from([(
        "app_name".into(),
        crate::PRODUCT_NAME.to_string(),
    )])
}

fn read_cache_file(path: &Path) -> Option<HashMap<String, String>> {
    let raw = std::fs::read_to_string(path).ok()?;
    let map = parse_pack_bytes(path, &raw);
    if map.is_empty() {
        None
    } else {
        Some(map)
    }
}

pub fn load_language(code: &str) -> HashMap<String, String> {
    let base = normalize_lang_code(code);
    if let Ok(guard) = MEM.lock() {
        if let Some((cached_code, map)) = guard.as_ref() {
            if cached_code == &base {
                return map.clone();
            }
        }
    }
    if base == "en" {
        return english_fallback();
    }
    if let Some(path) = resolve_cached_path(&base) {
        if let Some(map) = read_cache_file(&path) {
            if let Ok(mut guard) = MEM.lock() {
                *guard = Some((base.clone(), map.clone()));
            }
            return map;
        }
    }
    english_fallback()
}

pub fn effective_language_code(settings: &copper_core::settings::Settings) -> String {
    settings
        .string(keys::UI_LANGUAGE_PACK)
        .map(normalize_lang_code)
        .unwrap_or_else(|| normalize_lang_code(&primary_ui_language_tag()))
}

pub fn app_name(settings: &copper_core::settings::Settings) -> String {
    load_language(&effective_language_code(settings))
        .get("app_name")
        .cloned()
        .unwrap_or_else(|| crate::PRODUCT_NAME.to_string())
}

fn update_installed_lang(code: &str, version: &str, sha256: &str) {
    let mut reg = crate::features::asx_resources::load_installed_registry();
    reg.lang.insert(
        normalize_lang_code(code),
        crate::features::asx_resources::PackRef {
            version: version.to_string(),
            sha256: sha256.to_string(),
            url: format!("satellite/lang/{}.jsonl", normalize_lang_code(code)),
            bytes: 0,
        },
    );
    let _ = crate::features::asx_resources::save_installed_registry(&reg);
}

/// Blocking fetch + write cache. Call from a worker thread only.
pub fn download_pack_blocking(code: &str) -> Result<PathBuf, String> {
    let base = normalize_lang_code(code);
    let catalog = crate::features::asx_resources::poll_catalog_blocking(false)?;
    let entry = catalog.satellite.lang.get(&base).ok_or("language not in resources catalog")?;
    let url = pack_raw_url(&base);
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("network: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let body = resp.text().map_err(|e| e.to_string())?;
    let hash = format!("{:x}", Sha256::digest(body.as_bytes()));
    if entry.sha256.is_empty() || !entry.sha256.eq_ignore_ascii_case(&hash) {
        return Err(format!("sha256 mismatch for {base}"));
    }
    let map = parse_jsonl(&body);
    if map.is_empty() {
        return Err("empty language pack".into());
    }
    let dir = lang_install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = cache_path_for_write(&base);
    let staging = path.with_extension("jsonl.downloading");
    std::fs::write(&staging, body.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&staging, &path).map_err(|e| e.to_string())?;
    if let Ok(mut guard) = MEM.lock() {
        *guard = Some((base.clone(), map));
    }
    update_installed_lang(&base, &entry.version, &entry.sha256);
    Ok(path)
}

pub fn remove_pack(code: &str) -> Result<(), String> {
    let base = normalize_lang_code(code);
    if base == "en" || !STARTER_LANGS.iter().any(|(id, _)| *id == base) {
        return Err("invalid language pack".into());
    }
    for path in [
        cache_path_for_write(&base),
        lang_install_dir().join(format!("{base}.po")),
        legacy_lang_cache_dir().join(format!("{base}.jsonl")),
        legacy_lang_cache_dir().join(format!("{base}.po")),
    ] {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
    }
    if let Ok(mut guard) = MEM.lock() {
        *guard = None;
    }
    let mut registry = crate::features::asx_resources::load_installed_registry();
    registry.lang.remove(&base);
    crate::features::asx_resources::save_installed_registry(&registry)
}

pub fn pack_cached(code: &str) -> bool {
    let base = normalize_lang_code(code);
    base == "en" || resolve_cached_path(&base).is_some()
}

pub fn pick_language_pack(shell: &crate::shell::Shell, code: &str) {
    use crate::shell::Shell;
    let base = normalize_lang_code(code);
    shell.update_settings(|st| st.set(keys::UI_LANGUAGE_PACK, base.as_str()));
    let reload = |s: &Shell| {
        if let Some(id) = s.active_id() {
            s.reload(&id);
        }
    };
    if base == "en" || pack_cached(&base) {
        shell.toast("Language pack ready");
        reload(shell);
        return;
    }
    shell.toast("Downloading language pack…");
    let weak = shell.downgrade();
    let code = base;
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || download_pack_blocking(&code)).await;
        let Some(shell) = weak.upgrade() else {
            return;
        };
        match result {
            Ok(Ok(_)) => shell.toast("Language pack downloaded"),
            Ok(Err(e)) => shell.toast(&format!(
                "Language pack unavailable (using English): {e}"
            )),
            Err(_) => shell.toast("Language pack download failed (using English)"),
        }
        reload(&shell);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_jsonl_app_name() {
        let raw = r#"{"key":"app_name","value":"اختبار"}"#;
        let m = parse_jsonl(raw);
        assert_eq!(m.get("app_name").map(String::as_str), Some("اختبار"));
    }

    #[test]
    fn pack_raw_url_uses_jsonl() {
        let url = pack_raw_url("ar");
        assert!(url.ends_with("/satellite/lang/ar.jsonl"));
    }
}

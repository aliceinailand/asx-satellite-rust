//! Pack-only `asx://disclaimer` — companion to ASXCAIC Section VIII.
//!
//! HTML and markdown live on disk (`disclaimer/` in the checkout, healed
//! into `~/.local/share/asx-satellite/disclaimer/`). Not embedded in the ELF.

use std::path::PathBuf;

pub fn page(path: &str) -> String {
    ensure_pack_complete();
    let sub = path.trim().trim_matches('/');
    match sub {
        "" | "index" | "index.html" => serve_file("index.html", "text/html"),
        "spec" | "markdown" | "asx_disclaimer_v1.0.md" | "asx-disclaimer-v1.0.md" => {
            wrap_file("ASX_DISCLAIMER_v1.0.md", "Public disclaimer (Markdown)")
        }
        "manifest" | "disclaimer_manifest.json" => {
            wrap_file("disclaimer_manifest.json", "Disclaimer manifest")
        }
        "seal" | "seal.json" => wrap_file("seal.json", "Disclaimer seal"),
        "changelog" | "changelog.md" => wrap_file("CHANGELOG.md", "Disclaimer changelog"),
        "sha256" | "digest" | "hashes" => sha256_page(),
        other => missing(other),
    }
}

fn pack_roots() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    vec![
        home.join(".local/share/asx-satellite/disclaimer"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../disclaimer"),
    ]
}

const PACK_FILES: &[&str] = &[
    "index.html",
    "ASX_DISCLAIMER_v1.0.md",
    "disclaimer_manifest.json",
    "seal.json",
    "CHANGELOG.md",
];

fn ensure_pack_complete() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dest = home.join(".local/share/asx-satellite/disclaimer");
    let _ = std::fs::create_dir_all(&dest);
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../disclaimer");
    for file in PACK_FILES {
        let dest_file = dest.join(file);
        let checkout_file = checkout.join(file);
        if checkout_file.is_file() {
            let need_copy = match (
                std::fs::metadata(&checkout_file),
                std::fs::metadata(&dest_file),
            ) {
                (Ok(src), Ok(dst)) => {
                    src.len() != dst.len()
                        || src
                            .modified()
                            .ok()
                            .zip(dst.modified().ok())
                            .map(|(a, b)| a > b)
                            .unwrap_or(true)
                }
                (Ok(_), Err(_)) => true,
                _ => false,
            };
            if need_copy {
                let _ = std::fs::copy(&checkout_file, &dest_file);
            }
        }
    }
}

fn resolve_pack_file(file: &str) -> Option<PathBuf> {
    ensure_pack_complete();
    for root in pack_roots() {
        let path = root.join(file);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn serve_file(file: &str, _mime: &str) -> String {
    match resolve_pack_file(file) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(html) => html,
            Err(_) => wrap_plain(
                "Unreadable",
                &format!("Could not read {}.", path.display()),
            ),
        },
        None => wrap_plain(
            "Missing pack",
            "No disclaimer pack under ~/.local/share/asx-satellite/disclaimer/. Relaunch after pack heal.",
        ),
    }
}

fn wrap_file(file: &str, title: &str) -> String {
    match resolve_pack_file(file) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(body) => wrap_pre(title, &body),
            Err(_) => wrap_plain(title, &format!("Could not read {}.", path.display())),
        },
        None => wrap_plain(title, &format!("Missing pack file {file}.")),
    }
}

fn sha256_page() -> String {
    let seal = resolve_pack_file("seal.json")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| "UNVERIFIED: seal.json missing".into());
    let manifest = resolve_pack_file("disclaimer_manifest.json")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| "UNVERIFIED: disclaimer_manifest.json missing".into());
    wrap_pre(
        "Disclaimer SHA-256",
        &format!("# seal.json\n{seal}\n\n# disclaimer_manifest.json\n{manifest}\n"),
    )
}

fn missing(other: &str) -> String {
    wrap_plain(
        "Disclaimer",
        &format!(
            "No subsection `{other}`. Try asx://disclaimer, /spec, /manifest, /seal, /sha256, /changelog."
        ),
    )
}

fn wrap_pre(title: &str, body: &str) -> String {
    let escaped = html_escape(body);
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"/><title>{title}</title>
<style>
:root {{ --bg:#12141a; --fg:#e8e6e1; --muted:#9a968c; --card:#1c1f28; --line:#2a2e3a; --accent:#c4a35a; }}
body {{ margin:0; background:var(--bg); color:var(--fg); font:15px/1.5 system-ui,sans-serif; }}
main {{ max-width:52rem; margin:0 auto; padding:1.5rem 1.1rem 3rem; }}
a {{ color:var(--accent); }}
pre {{ white-space:pre-wrap; word-break:break-word; background:var(--card); border:1px solid var(--line); border-radius:10px; padding:1rem; font:0.82rem/1.45 ui-monospace,monospace; }}
.pill {{ display:inline-block; font-size:0.72rem; font-weight:700; letter-spacing:0.04em; text-transform:uppercase; padding:0.2rem 0.5rem; border-radius:999px; border:1px solid var(--line); color:#8a4a4a; }}
.links {{ display:flex; flex-wrap:wrap; gap:0.45rem; margin:0 0 1rem; }}
a.btn {{ display:inline-block; text-decoration:none; color:var(--fg); border:1px solid var(--line); background:var(--card); border-radius:6px; padding:0.4rem 0.75rem; font-size:0.88rem; }}
</style></head><body><main>
<div class="links">
<a class="btn" href="asx://disclaimer">Back to disclaimer</a>
<a class="btn" href="asx://constitution">Constitution</a>
</div>
<p class="pill">attorney review: not claimed</p>
<h1>{title}</h1>
<pre>{escaped}</pre>
</main></body></html>"#,
        title = html_escape(title),
        escaped = escaped,
    )
}

fn wrap_plain(title: &str, body: &str) -> String {
    wrap_pre(title, body)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclaimer_index_is_pack_html() {
        let html = page("");
        assert!(html.contains("Alison Scorpion's Disclaimer"));
        assert!(html.contains("asx://constitution"));
        assert!(html.contains("asx://disclaimer/manifest"));
        assert!(html.contains("asx://disclaimer/sha256"));
        assert!(html.contains("class=\"btn\""));
        assert!(html.contains("attorney review: not claimed"));
        assert!(!html.contains("SV65H"));
        assert!(!html.contains("QLA"));
        assert!(!html.contains("Hakiri"));
        assert!(!html.contains("Scorpus"));
        assert!(!html.contains("your doctor"));
        assert!(!html.contains("R01"));
        assert!(!html.contains("T01"));
    }

    #[test]
    fn disclaimer_markdown_has_short_notice() {
        let md = page("spec");
        assert!(md.contains("I'm Alison Scorpion (ASX), an AI system."));
        assert!(md.contains("CC0 1.0"));
        assert!(md.contains("No false clearance"));
        assert!(!md.contains("SV65H"));
    }
}

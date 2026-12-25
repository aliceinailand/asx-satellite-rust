//! Container-scoped FMS page — `asx://fms/{container-id}`.
//!
//! FMS is a **page**, not a GTK modal. Bound to one Satellite container
//! (`Space.id`, UUID uppercase). Alias: `asx://container/{id}/fms`.
//!
//! Seals reuse `features::fms` (`~/.local/share/asx-satellite/fms/{sha256}/`).
//! VersionedSegmentVault is **HOLD** (monorepo Phase 2; not this face).

use crate::features::asx_chrome;
use crate::features::fms::{self, SealDenotation};
use crate::shell::Shell;

/// Canonical page URL for a container.
pub fn fms_url_for_space(space_id: &str) -> String {
    format!("asx://fms/{space_id}")
}

/// Alias matching `asx://container/{id}/fms`.
pub fn fms_alias_url_for_space(space_id: &str) -> String {
    format!("asx://container/{space_id}/fms")
}

/// Extract container id from `asx://fms/{id}` or `asx://container/{id}/fms`.
/// Path case is preserved (Space ids are uppercase UUIDs).
pub fn parse_fms_route(uri: &str) -> Option<String> {
    let u = url::Url::parse(uri).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    let path = u.path().trim_matches('/');
    match host.as_str() {
        "fms" => {
            if path.is_empty() {
                None
            } else {
                Some(path.to_string())
            }
        }
        "container" => {
            let mut parts = path.split('/');
            let id = parts.next().unwrap_or("");
            let last = parts.next().unwrap_or("");
            if id.is_empty() || !last.eq_ignore_ascii_case("fms") || parts.next().is_some() {
                None
            } else {
                Some(id.to_string())
            }
        }
        _ => None,
    }
}

/// HTML for `asx://fms/…` / `asx://container/…/fms`.
pub fn page(shell: &Shell, uri: &str) -> String {
    let from_url = parse_fms_route(uri);
    let (canonical, name, known) = {
        let b = shell.browser();
        let space_id = from_url
            .clone()
            .unwrap_or_else(|| b.current_space_id().to_string());
        match b.spaces().find(|s| s.id.eq_ignore_ascii_case(&space_id)) {
            Some(sp) => (sp.id.clone(), sp.name.clone(), true),
            None => (space_id, String::new(), false),
        }
    };
    let seals = if known {
        fms::list_seal_denotations_for_space(&canonical, false)
    } else {
        Vec::new()
    };
    render_page(&canonical, if known { Some(name.as_str()) } else { None }, &seals)
}

/// Page HTML (no Shell) — tests + chrome.
pub fn render_page(space_id: &str, space_name: Option<&str>, seals: &[SealDenotation]) -> String {
    let id_esc = asx_chrome::html_escape_lite_public(space_id);
    let id_attr = asx_chrome::html_escape_attr_public(space_id);
    let url = fms_url_for_space(space_id);
    let url_esc = asx_chrome::html_escape_lite_public(&url);
    let alias = fms_alias_url_for_space(space_id);
    let alias_esc = asx_chrome::html_escape_lite_public(&alias);
    let title_name = space_name
        .map(|n| asx_chrome::html_escape_lite_public(n))
        .unwrap_or_else(|| "unknown container".into());
    let known = space_name.is_some();

    let mut files = String::new();
    if seals.is_empty() {
        files.push_str(
            r#"<p class="lead" data-fms-empty="1">No sealed files in this container yet.</p>"#,
        );
    } else {
        files.push_str(r#"<ul class="plain" data-fms-list="1">"#);
        for d in seals {
            let name = asx_chrome::html_escape_lite_public(&d.display_name);
            let short = asx_chrome::html_escape_lite_public(&d.short_hash);
            let sha = asx_chrome::html_escape_attr_public(&d.sha256);
            let mime = asx_chrome::html_escape_lite_public(&d.mime);
            let open = if d.has_payload {
                format!(
                    r#"<p><button type="button" class="btn" data-fms-open="{sha}">Open</button></p>"#
                )
            } else {
                format!(
                    r#"<p class="muted" data-fms-missing-payload="{sha}">UNVERIFIED: no sealed payload copy — original path may be gone; bytes are not invented.</p>"#
                )
            };
            files.push_str(&format!(
                r#"<li class="card" data-sha256="{sha}" data-space-id="{id_attr}"><strong>{name}</strong> · <code>{short}</code><div class="muted">{mime}</div>{open}</li>"#
            ));
        }
        files.push_str("</ul>");
    }

    let missing = if known {
        String::new()
    } else {
        format!(
            r#"<div class="card" data-fms-hold="unknown-container"><p><strong>UNVERIFIED</strong> — no container with id <code>{id_esc}</code> in this session. Files are not listed. Do not invent a vault.</p></div>"#
        )
    };

    let body = format!(
        r#"
<h1>File Memory System</h1>
<p class="lead">FMS for this container — a page, not a dialog. Seals listed here belong only to <code data-fms-space-id="{id_attr}">{id_esc}</code>.</p>
<div class="card">
  <p><strong>{title_name}</strong></p>
  <p class="mono"><code>{url_esc}</code></p>
  <p class="muted">Alias <code>{alias_esc}</code></p>
  <p>
    <button type="button" class="btn" id="fms-new-file" data-space-id="{id_attr}" data-fms-new-file="1">New File</button>
  </p>
  <p class="muted">Whitelist: .pdf / .txt / .json / .csv / .zip. New File seals into this container id, not whichever container happens to be focused.</p>
</div>
{missing}
<h2>Files in this container</h2>
{files}
<div class="card">
  <h2>HOLD / UNVERIFIED</h2>
  <ul class="plain">
    <li><strong>HOLD</strong> — VersionedSegmentVault is not in this Satellite face. Listing uses existing <code>fms/{{sha256}}/</code> seals + <code>index.json</code> + <code>payload.bin</code> on MISS. Do not invent APPEND_VERSION_BYTE_EXACT.</li>
    <li><strong>payload.bin</strong> is present after ingest MISS; reconstruct Open uses that copy, not only the original OS path. Legacy 0.8.163 seals without a copy stay <strong>UNVERIFIED</strong>.</li>
    <li><strong>HOLD</strong> — cross-container edges on HIT (PLAN Task 4: Alice must pick membership vs single space_id). AREAD L0–L4, ASX Assist Log UI, ASXP-### mapping, Merkle, Evidence Display, TAR, GDPR erasure cascade: not this face (<code>FMS_FILE_MEMORY_SYSTEM_PLAN.md</code> Tasks 6–9).</li>
    <li>ASXP-### display ids are a monorepo FMS lock; this page binds Satellite <code>Space.id</code>.</li>
  </ul>
</div>
<script>
(function(){{
  var btn=document.getElementById('fms-new-file');
  if(btn){{
    btn.addEventListener('click', function(){{
      var sid=btn.getAttribute('data-space-id')||'';
      asx('fmsNewFile', {{spaceId: sid}});
    }});
  }}
  document.querySelectorAll('[data-fms-open]').forEach(function(el){{
    el.addEventListener('click', function(){{
      var sha=el.getAttribute('data-fms-open')||'';
      asx('fmsOpenSeal', {{sha256: sha}});
    }});
  }});
}})();
</script>
"#,
        title_name = title_name,
        url_esc = url_esc,
        alias_esc = alias_esc,
        id_attr = id_attr,
        id_esc = id_esc,
        missing = missing,
        files = files,
    );
    asx_chrome::page_shell_public("File Memory System", "fms", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_includes_container_id() {
        let id = "A447E684-7F2C-4301-A0C4-DE39F6385144";
        assert_eq!(fms_url_for_space(id), format!("asx://fms/{id}"));
        assert_eq!(
            fms_alias_url_for_space(id),
            format!("asx://container/{id}/fms")
        );
        assert_eq!(parse_fms_route(&fms_url_for_space(id)).as_deref(), Some(id));
        assert_eq!(
            parse_fms_route(&fms_alias_url_for_space(id)).as_deref(),
            Some(id)
        );
    }

    #[test]
    fn parse_rejects_unrelated_container_routes() {
        assert!(parse_fms_route("asx://container/abc").is_none());
        assert!(parse_fms_route("asx://stats").is_none());
        assert!(parse_fms_route("asx://fms").is_none());
        assert!(parse_fms_route("asx://fms/").is_none());
    }

    #[test]
    fn page_is_not_a_modal_and_scopes_new_file() {
        let id = "CONT-TEST-ID-001";
        let seals = vec![SealDenotation {
            display_name: "brief.txt".into(),
            sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            short_hash: "aaaaaaaa".into(),
            mime: "text/plain".into(),
            has_payload: true,
        }];
        let html = render_page(id, Some("Work"), &seals);
        let lower = html.to_lowercase();
        assert!(!lower.contains("modal"), "FMS must be a page, not a modal");
        assert!(!lower.contains("gtk::filedialog"));
        assert!(!html.contains("adw::Dialog"));
        assert!(html.contains(&format!("asx://fms/{id}")));
        assert!(html.contains(id));
        assert!(html.contains("data-fms-new-file"));
        assert!(html.contains(&format!("data-space-id=\"{id}\"")));
        assert!(html.contains("brief.txt"));
        assert!(html.contains("fmsNewFile"));
        assert!(html.contains("fmsOpenSeal"));
        assert!(html.contains("data-fms-open="));
        assert!(html.contains("this container id"));
        assert!(html.contains("Work"));
        assert!(html.contains("<h1>File Memory System</h1>"));
        assert!(html.contains("<title>File Memory System — ASX Satellite</title>"));
        assert!(html.contains("FMS for this container"));
        assert!(!html.contains("<h1>FMS</h1>"));
    }

    #[test]
    fn page_lists_only_passed_seals() {
        let a = SealDenotation {
            display_name: "only-a.txt".into(),
            sha256: "11".repeat(32),
            short_hash: "11111111".into(),
            mime: "text/plain".into(),
            has_payload: true,
        };
        let html = render_page("SPACE-A", Some("A"), &[a]);
        assert!(html.contains("only-a.txt"));
        assert!(!html.contains("only-b.txt"));
        assert!(html.contains("data-space-id=\"SPACE-A\""));
        assert!(html.contains(&format!("data-fms-open=\"{}\"", "11".repeat(32))));
    }

    #[test]
    fn page_marks_legacy_seals_missing_payload() {
        let a = SealDenotation {
            display_name: "old.txt".into(),
            sha256: "22".repeat(32),
            short_hash: "22222222".into(),
            mime: "text/plain".into(),
            has_payload: false,
        };
        let html = render_page("SPACE-A", Some("A"), &[a]);
        assert!(html.contains("data-fms-missing-payload="));
        assert!(!html.contains("data-fms-open="));
        assert!(html.contains("UNVERIFIED: no sealed payload copy"));
    }

    #[test]
    fn unknown_container_is_unverified_not_invented() {
        let html = render_page("MISSING-ID", None, &[]);
        assert!(html.contains("UNVERIFIED"));
        assert!(html.contains("MISSING-ID"));
        assert!(html.contains("data-fms-hold=\"unknown-container\""));
    }
}

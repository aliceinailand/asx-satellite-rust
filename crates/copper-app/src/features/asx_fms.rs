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

fn format_bytes(n: u64) -> String {
    if n >= 1_073_741_824 {
        format!("{:.1} GB", n as f64 / 1_073_741_824.0)
    } else if n >= 1_048_576 {
        format!("{:.1} MB", n as f64 / 1_048_576.0)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

fn mime_icon(mime: &str) -> &'static str {
    if mime.contains("pdf") {
        "📑"
    } else if mime.contains("json") {
        "{ }"
    } else if mime.contains("csv") {
        "▦"
    } else if mime.contains("zip") {
        "▣"
    } else {
        "📄"
    }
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

    let total_bytes: u64 = seals.iter().map(|s| s.size_bytes).sum();
    let total_esc = asx_chrome::html_escape_lite_public(&format_bytes(total_bytes));
    let count = seals.len();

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
            let size = asx_chrome::html_escape_lite_public(&format_bytes(d.size_bytes));
            let icon = mime_icon(&d.mime);
            let uploads = d.accepted + d.rejected_duplicate;
            let payload_attr = if d.has_payload {
                format!(r#" data-fms-open="{sha}""#)
            } else {
                format!(r#" data-fms-missing-payload="{sha}""#)
            };
            files.push_str(&format!(
                r#"<li class="fms-file" data-sha256="{sha}" data-space-id="{id_attr}"{payload_attr} tabindex="0" role="button"><span class="fms-ico">{icon}</span><span class="fms-fn"><strong>{name}</strong><span class="muted">{size} · {mime} · {short} · {uploads} ingest</span></span></li>"#
            ));
        }
        files.push_str("</ul>");
    }

    let mut seals_json = String::from("[");
    for (i, d) in seals.iter().enumerate() {
        if i > 0 {
            seals_json.push(',');
        }
        let obj = serde_json::json!({
            "display_name": d.display_name,
            "sha256": d.sha256,
            "short_hash": d.short_hash,
            "mime": d.mime,
            "has_payload": d.has_payload,
            "size_bytes": d.size_bytes,
            "size_label": format_bytes(d.size_bytes),
            "added_at": d.added_at,
            "source_path": d.source_path,
            "accepted": d.accepted,
            "rejected_duplicate": d.rejected_duplicate,
            "has_extract": d.has_extract,
        });
        seals_json.push_str(&obj.to_string());
    }
    seals_json.push(']');
    let seals_json_esc = seals_json.replace('<', "\\u003c");

    let first_detail = if let Some(d) = seals.first() {
        let name = asx_chrome::html_escape_lite_public(&d.display_name);
        let sha = asx_chrome::html_escape_attr_public(&d.sha256);
        let sha_txt = asx_chrome::html_escape_lite_public(&d.sha256);
        let mime = asx_chrome::html_escape_lite_public(&d.mime);
        let size = asx_chrome::html_escape_lite_public(&format_bytes(d.size_bytes));
        let added = asx_chrome::html_escape_lite_public(&d.added_at);
        let src = asx_chrome::html_escape_lite_public(&d.source_path);
        let payload = if d.has_payload { "present" } else { "UNVERIFIED" };
        let extract = if d.has_extract { "yes" } else { "—" };
        let open = if d.has_payload {
            format!(
                r#"<p><button type="button" class="btn" data-fms-open="{sha}">Open</button></p>"#
            )
        } else {
            format!(
                r#"<p class="muted" data-fms-missing-payload="{sha}">UNVERIFIED: no sealed payload copy — original path may be gone; bytes are not invented.</p>"#
            )
        };
        format!(
            r#"<p><strong>{name}</strong></p><p class="muted">FMS ID <code>{sha_txt}</code></p><p class="muted">Size {size} · MIME {mime}</p><p class="muted">Sealed {added}</p><p class="muted">Source <code>{src}</code></p><p class="muted">Payload {payload} · extract {extract}</p><p class="muted">Uploads {acc} accepted · {rej} duplicate rejected</p>{open}"#,
            acc = d.accepted,
            rej = d.rejected_duplicate,
        )
    } else {
        r#"<p class="muted">Select a sealed file.</p>"#.into()
    };

    let missing = if known {
        String::new()
    } else {
        format!(
            r#"<div class="card" data-fms-hold="unknown-container"><p><strong>UNVERIFIED</strong> — no container with id <code>{id_esc}</code> in this session. Files are not listed. Do not invent a vault.</p></div>"#
        )
    };

    let body = format!(
        r#"
<style>
main {{ max-width: 1180px; }}
.fms-toolbar {{ display:flex; flex-wrap:wrap; gap:0.5rem; align-items:center; margin:0 0 1rem; }}
.fms-workspace {{ display:grid; grid-template-columns: minmax(12rem, 22%) minmax(14rem, 1fr) minmax(12rem, 28%); gap:0.75rem; align-items:stretch; }}
@media (max-width: 900px) {{ .fms-workspace {{ grid-template-columns: 1fr; }} }}
.fms-col {{ background:var(--card); border:1px solid var(--line); border-radius:10px; padding:0.85rem 0.9rem; min-height:22rem; }}
.fms-col h2 {{ margin:0 0 0.65rem; }}
.fms-file {{ display:flex; gap:0.45rem; padding:0.45rem 0.35rem; border-bottom:1px solid var(--line); cursor:pointer; list-style:none; }}
.fms-file:hover, .fms-file[aria-selected="true"] {{ background:var(--bg); }}
.fms-fn {{ display:flex; flex-direction:column; min-width:0; }}
.fms-fn strong {{ font-size:0.92rem; }}
.fms-fn .muted {{ font-size:0.75rem; }}
.fms-ico {{ flex-shrink:0; width:1.4rem; text-align:center; }}
.fms-foot {{ margin-top:0.75rem; font-size:0.85rem; color:var(--muted); }}
.fms-views {{ display:flex; gap:0.35rem; margin:0.85rem 0 0; }}
.fms-chat-hold {{ color:var(--muted); font-size:0.92rem; }}
.fms-drop {{ border:1px dashed var(--line); border-radius:8px; padding:0.65rem 0.75rem; margin:0.5rem 0 0; font-size:0.88rem; color:var(--muted); }}
#fms-patterns textarea {{ width:100%; min-height:4.5rem; font-family:var(--mono); font-size:0.85rem; }}
</style>
<h1>File Memory System</h1>
<p class="lead">FMS for this container — a page, not a dialog. Seals listed here belong only to <code data-fms-space-id="{id_attr}">{id_esc}</code>.</p>
<div class="fms-toolbar">
  <strong>{title_name}</strong>
  <button type="button" class="btn primary" id="fms-new-file" data-space-id="{id_attr}" data-fms-new-file="1">New File</button>
  <button type="button" class="btn" id="fms-import-url" data-fms-import-url="hold" disabled title="URL ingest is a later slice">Import URL</button>
</div>
<p class="muted mono"><code>{url_esc}</code> · alias <code>{alias_esc}</code></p>
<p class="muted">Whitelist: .pdf / .txt / .json / .csv / .zip. New File seals into this container id, not whichever container happens to be focused. Export your seals anytime as md · pdf · json · jsonl · zip from File detail (later slice).</p>
{missing}
<div class="fms-workspace" data-fms-workspace="1">
  <section class="fms-col" id="fms-files" data-fms-col="files" aria-label="Files">
    <h2>Files</h2>
    {files}
    <p class="fms-foot" data-fms-total="1">{count} seals · {total_esc}</p>
    <div class="fms-views" data-fms-views="1">
      <button type="button" class="btn" data-fms-view="list" aria-pressed="true">List</button>
      <button type="button" class="btn" data-fms-view="treemap">Treemap</button>
      <button type="button" class="btn" data-fms-view="heatmap">Heatmap</button>
    </div>
    <div id="fms-chart" data-fms-chart="1" hidden></div>
    <div class="fms-drop" data-fms-drop="1">Attach: use <strong>New File</strong>, or drop a whitelisted file onto this Satellite window (same whitelist).</div>
  </section>
  <section class="fms-col" data-fms-col="detail" aria-label="File detail">
    <h2>File detail</h2>
    <div id="fms-detail" data-fms-detail="1">{first_detail}</div>
  </section>
  <section class="fms-col" data-fms-col="chat" aria-label="Alison Scorpion">
    <h2>Alison Scorpion</h2>
    <p class="fms-chat-hold" data-fms-chat-hold="1">Chat for this container is not on this face. Reasoning stays in the container chat.</p>
    <section id="fms-patterns" class="fms-patterns" data-fms-patterns="1" aria-label="Patterns">
      <h2>Patterns</h2>
      <p class="muted">Local line filter (deterministic). Smol assist routing is a later slice — no paid tier here.</p>
      <label class="muted" for="fms-pattern-in">Pattern (grep-style substring, one per line)</label>
      <textarea id="fms-pattern-in" data-fms-pattern-in="1" placeholder="fms&#10;payload.bin"></textarea>
      <p><button type="button" class="btn" id="fms-pattern-run" data-fms-pattern-run="1">Scan selected file metadata</button></p>
      <pre id="fms-pattern-out" class="muted" data-fms-pattern-out="1"></pre>
    </section>
  </section>
</div>
<script type="application/json" id="fms-seals-json">{seals_json_esc}</script>
<script>
(function(){{
  var btn=document.getElementById('fms-new-file');
  if(btn){{
    btn.addEventListener('click', function(){{
      var sid=btn.getAttribute('data-space-id')||'';
      asx('fmsNewFile', {{spaceId: sid}});
    }});
  }}
  var seals=[];
  try {{
    var raw=document.getElementById('fms-seals-json');
    seals = JSON.parse((raw && raw.textContent) || '[]');
  }} catch(e) {{ seals=[]; }}
  var patBtn=document.getElementById('fms-pattern-run');
  var patIn=document.getElementById('fms-pattern-in');
  var patOut=document.getElementById('fms-pattern-out');
  if(patBtn && patIn && patOut){{
    patBtn.addEventListener('click', function(){{
      var needles=(patIn.value||'').split(/\\n+/).map(function(s){{return s.trim();}}).filter(Boolean);
      if(!needles.length){{ patOut.textContent='(no patterns)'; return; }}
      var hits=[];
      seals.forEach(function(s){{
        var blob=JSON.stringify(s).toLowerCase();
        needles.forEach(function(n){{ if(blob.indexOf(n.toLowerCase())>=0) hits.push(s.display_name+' ← '+n); }});
      }});
      patOut.textContent = hits.length ? hits.join('\\n') : '(no matches in seal metadata)';
    }});
  }}
  function esc(s){{ return String(s==null?'':s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/"/g,'&quot;'); }}
  function showDetail(sha){{
    var d=seals.filter(function(x){{return x.sha256===sha;}})[0];
    var el=document.getElementById('fms-detail');
    if(!d||!el) return;
    var open = d.has_payload
      ? '<p><button type="button" class="btn" data-fms-open="'+esc(d.sha256)+'">Open</button></p>'
      : '<p class="muted" data-fms-missing-payload="'+esc(d.sha256)+'">UNVERIFIED: no sealed payload copy — original path may be gone; bytes are not invented.</p>';
    el.innerHTML =
      '<p><strong>'+esc(d.display_name)+'</strong></p>'+
      '<p class="muted">FMS ID <code>'+esc(d.sha256)+'</code></p>'+
      '<p class="muted">Size '+esc(d.size_label)+' · MIME '+esc(d.mime)+'</p>'+
      '<p class="muted">Sealed '+esc(d.added_at||'—')+'</p>'+
      '<p class="muted">Source <code>'+esc(d.source_path||'—')+'</code></p>'+
      '<p class="muted">Payload '+(d.has_payload?'present':'UNVERIFIED')+' · extract '+(d.has_extract?'yes':'—')+'</p>'+
      '<p class="muted">Uploads '+esc(d.accepted)+' accepted · '+esc(d.rejected_duplicate)+' duplicate rejected</p>'+
      open;
    el.querySelectorAll('[data-fms-open]').forEach(function(b){{
      b.addEventListener('click', function(){{
        asx('fmsOpenSeal', {{sha256: b.getAttribute('data-fms-open')||''}});
      }});
    }});
    document.querySelectorAll('.fms-file').forEach(function(li){{
      li.setAttribute('aria-selected', li.getAttribute('data-sha256')===sha ? 'true' : 'false');
    }});
  }}
  document.querySelectorAll('.fms-file').forEach(function(li){{
    li.addEventListener('click', function(){{ showDetail(li.getAttribute('data-sha256')||''); }});
    li.addEventListener('keydown', function(ev){{
      if(ev.key==='Enter' || ev.key===' ') {{ ev.preventDefault(); showDetail(li.getAttribute('data-sha256')||''); }}
    }});
  }});
  if(seals.length){{ showDetail(seals[0].sha256); }}
  function drawBars(kind){{
    var box=document.getElementById('fms-chart');
    if(!box) return;
    var max=0;
    seals.forEach(function(s){{ if(s.size_bytes>max) max=s.size_bytes; }});
    if(!max) max=1;
    var html='<p class="muted">Sealed sizes in this container only — not a live disk scan.</p>';
    seals.forEach(function(s){{
      var pct=Math.max(4, Math.round(100*s.size_bytes/max));
      if(kind==='heatmap') {{
        var c=Math.round(40+160*(s.size_bytes/max));
        html+='<div style="display:inline-block;width:2.2rem;height:2.2rem;margin:0.15rem;background:rgb('+c+',90,40)" title="'+esc(s.display_name)+'"></div>';
      }} else {{
        html+='<div style="margin:0.25rem 0"><span class="muted">'+esc(s.display_name)+'</span><div style="height:0.55rem;background:var(--line);border-radius:999px"><div style="width:'+pct+'%;height:100%;background:var(--accent);border-radius:999px"></div></div></div>';
      }}
    }});
    box.innerHTML=html;
    box.hidden=false;
  }}
  document.querySelectorAll('[data-fms-view]').forEach(function(b){{
    b.addEventListener('click', function(){{
      var v=b.getAttribute('data-fms-view');
      document.querySelectorAll('[data-fms-view]').forEach(function(x){{ x.setAttribute('aria-pressed', x===b?'true':'false'); }});
      var list=document.querySelector('[data-fms-list], [data-fms-empty]');
      var chart=document.getElementById('fms-chart');
      if(v==='list'){{
        if(list) list.hidden=false;
        if(chart) chart.hidden=true;
      }} else {{
        if(list) list.hidden=true;
        drawBars(v);
      }}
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
        first_detail = first_detail,
        count = count,
        total_esc = total_esc,
        seals_json_esc = seals_json_esc,
    );
    asx_chrome::page_shell_fms_public("File Memory System", space_id, &body)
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
        let seals = vec![sample_seal("brief.txt", "aa", true)];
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
        let a = sample_seal("only-a.txt", "11", true);
        let html = render_page("SPACE-A", Some("A"), &[a]);
        assert!(html.contains("only-a.txt"));
        assert!(!html.contains("only-b.txt"));
        assert!(html.contains("data-space-id=\"SPACE-A\""));
        assert!(html.contains(&format!("data-fms-open=\"{}\"", "11".repeat(32))));
    }

    #[test]
    fn page_marks_legacy_seals_missing_payload() {
        let a = sample_seal("old.txt", "22", false);
        let html = render_page("SPACE-A", Some("A"), &[a]);
        assert!(html.contains("data-fms-missing-payload="));
        let sha = "22".repeat(32);
        assert!(!html.contains(&format!(r#"data-fms-open="{sha}""#)));
        assert!(html.contains("UNVERIFIED: no sealed payload copy"));
    }

    #[test]
    fn unknown_container_is_unverified_not_invented() {
        let html = render_page("MISSING-ID", None, &[]);
        assert!(html.contains("UNVERIFIED"));
        assert!(html.contains("MISSING-ID"));
        assert!(html.contains("data-fms-hold=\"unknown-container\""));
    }

    fn sample_seal(name: &str, nibble: &str, has_payload: bool) -> SealDenotation {
        SealDenotation {
            display_name: name.into(),
            sha256: nibble.repeat(32),
            short_hash: nibble.repeat(4),
            mime: "text/plain".into(),
            has_payload,
            size_bytes: 12,
            added_at: "2026-12-28T00:00:00Z".into(),
            source_path: format!("/tmp/{name}"),
            accepted: 1,
            rejected_duplicate: 2,
            has_extract: false,
        }
    }

    #[test]
    fn page_is_three_column_workspace() {
        let html = render_page("CONT-WS", Some("Work"), &[sample_seal("a.txt", "aa", true)]);
        assert!(html.contains("data-fms-workspace"));
        assert!(html.contains("data-fms-col=\"files\""));
        assert!(html.contains("data-fms-col=\"detail\""));
        assert!(html.contains("data-fms-col=\"chat\""));
        assert!(html.contains("data-fms-chat-hold"));
        assert!(html.contains("data-fms-import-url"));
        assert!(html.contains("data-fms-view=\"treemap\""));
        assert!(html.contains("duplicate rejected"));
        assert!(!html.to_lowercase().contains("modal"));
        assert!(html.contains("fms-chrome-nav"));
        assert!(html.contains("id=\"fms-files\""));
        assert!(html.contains("id=\"fms-patterns\""));
        assert!(!html.contains("VersionedSegmentVault"));
    }

    #[test]
    fn page_uses_fms_chrome_not_global_tools_nav() {
        let html = render_page("CONT-NAV", Some("N"), &[]);
        assert!(html.contains("fms-chrome-nav"));
        assert!(html.contains("asx://about/help"));
        assert!(!html.contains(">Games<"));
        assert!(!html.contains(">Settings<"));
    }
}

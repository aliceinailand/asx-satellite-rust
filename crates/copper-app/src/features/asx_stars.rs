//! Virtual file Stars — `asx://stars`.
//!
//! Shortcuts live in `~/.local/share/copper/stars/stars.json` (XDG). This is
//! **not** `ln -s` on disk, **not** File Memory System (`asx://fms`), and
//! **not** Star System (Ctrl+D URL stars).
//!
//! Pure store helpers are unit-testable without GTK.

use crate::features::asx_chrome;
use crate::features::asx_nav_policy;
use crate::shell::{GtkShell, Shell};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROOT_ID: &str = "root";
const STORE_VERSION: u32 = 1;

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Node {
    Folder {
        id: String,
        name: String,
        #[serde(default)]
        children: Vec<Node>,
    },
    File {
        id: String,
        name: String,
        target: String,
        #[serde(default)]
        opened_count: u64,
    },
}

impl Node {
    pub fn id(&self) -> &str {
        match self {
            Node::Folder { id, .. } | Node::File { id, .. } => id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Node::Folder { name, .. } | Node::File { name, .. } => name,
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, Node::Folder { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Store {
    pub version: u32,
    pub root: Node,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            version: STORE_VERSION,
            root: Node::Folder {
                id: ROOT_ID.into(),
                name: "Stars".into(),
                children: Vec::new(),
            },
        }
    }
}

pub fn store_path() -> PathBuf {
    asx_nav_policy::copper_data_dir()
        .join("stars")
        .join("stars.json")
}

fn new_id(prefix: &str) -> String {
    let n = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}{nanos:x}{n:x}")
}

/// Load tree JSON (missing / invalid → empty root).
pub fn load(path: &Path) -> Store {
    if !path.is_file() {
        return Store::default();
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Store::default();
    };
    parse_store(&raw).unwrap_or_default()
}

pub fn parse_store(raw: &str) -> Option<Store> {
    let store: Store = serde_json::from_str(raw).ok()?;
    if !matches!(
        store.root,
        Node::Folder {
            ref id,
            ..
        } if id == ROOT_ID
    ) {
        return None;
    }
    Some(store)
}

pub fn save(path: &Path, store: &Store) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn load_disk() -> Store {
    load(&store_path())
}

fn save_disk(store: &Store) -> Result<(), String> {
    save(&store_path(), store).map_err(|e| e.to_string())
}

fn folder_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    let is_hit = matches!(node, Node::Folder { id: fid, .. } if fid == id);
    if is_hit {
        return Some(node);
    }
    match node {
        Node::Folder { children, .. } => {
            for child in children {
                if let Some(hit) = folder_mut(child, id) {
                    return Some(hit);
                }
            }
            None
        }
        Node::File { .. } => None,
    }
}

fn find<'a>(node: &'a Node, id: &str) -> Option<&'a Node> {
    if node.id() == id {
        return Some(node);
    }
    if let Node::Folder { children, .. } = node {
        for child in children {
            if let Some(hit) = find(child, id) {
                return Some(hit);
            }
        }
    }
    None
}

fn find_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id() == id {
        return Some(node);
    }
    if let Node::Folder { children, .. } = node {
        for child in children {
            if let Some(hit) = find_mut(child, id) {
                return Some(hit);
            }
        }
    }
    None
}

/// Breadcrumb from root to `folder_id` (inclusive). Empty if missing.
pub fn breadcrumb(store: &Store, folder_id: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    fn walk(node: &Node, want: &str, trail: &mut Vec<(String, String)>) -> bool {
        if !node.is_folder() {
            return false;
        }
        trail.push((node.id().to_string(), node.name().to_string()));
        if node.id() == want {
            return true;
        }
        if let Node::Folder { children, .. } = node {
            for c in children {
                if walk(c, want, trail) {
                    return true;
                }
            }
        }
        trail.pop();
        false
    }
    if walk(&store.root, folder_id, &mut out) {
        out
    } else {
        vec![(ROOT_ID.into(), "Stars".into())]
    }
}

pub fn add_folder(store: &mut Store, parent_id: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("folder name is empty".into());
    }
    let id = new_id("d");
    let parent = folder_mut(&mut store.root, parent_id).ok_or("parent folder not found")?;
    if let Node::Folder { children, .. } = parent {
        children.push(Node::Folder {
            id: id.clone(),
            name: name.to_string(),
            children: Vec::new(),
        });
        Ok(id)
    } else {
        Err("parent is not a folder".into())
    }
}

pub fn add_file(
    store: &mut Store,
    parent_id: &str,
    name: &str,
    target: &Path,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("file name is empty".into());
    }
    let target_s = target.to_string_lossy().to_string();
    if target_s.is_empty() {
        return Err("target path is empty".into());
    }
    let id = new_id("s");
    let parent = folder_mut(&mut store.root, parent_id).ok_or("parent folder not found")?;
    if let Node::Folder { children, .. } = parent {
        children.push(Node::File {
            id: id.clone(),
            name: name.to_string(),
            target: target_s,
            opened_count: 0,
        });
        Ok(id)
    } else {
        Err("parent is not a folder".into())
    }
}

/// Remove a node (not root). Folders drop their children.
pub fn remove_id(store: &mut Store, id: &str) -> bool {
    if id == ROOT_ID {
        return false;
    }
    fn strip(children: &mut Vec<Node>, id: &str) -> bool {
        if let Some(i) = children.iter().position(|n| n.id() == id) {
            children.remove(i);
            return true;
        }
        for child in children.iter_mut() {
            if let Node::Folder { children, .. } = child
                && strip(children, id)
            {
                return true;
            }
        }
        false
    }
    if let Node::Folder { children, .. } = &mut store.root {
        strip(children, id)
    } else {
        false
    }
}

pub fn relocate_file(store: &mut Store, id: &str, new_target: &Path) -> Result<(), String> {
    let target_s = new_target.to_string_lossy().to_string();
    if target_s.is_empty() {
        return Err("target path is empty".into());
    }
    match find_mut(&mut store.root, id) {
        Some(Node::File { target, name, .. }) => {
            *target = target_s;
            if let Some(n) = new_target.file_name().and_then(|s| s.to_str())
                && !n.is_empty()
            {
                *name = n.to_string();
            }
            Ok(())
        }
        Some(_) => Err("not a file star".into()),
        None => Err("star not found".into()),
    }
}

pub fn bump_opened(store: &mut Store, id: &str) -> Option<u64> {
    match find_mut(&mut store.root, id) {
        Some(Node::File { opened_count, .. }) => {
            *opened_count = opened_count.saturating_add(1);
            Some(*opened_count)
        }
        _ => None,
    }
}

pub fn target_exists(target: &str) -> bool {
    Path::new(target).exists()
}

/// Name search (case-insensitive) over the whole tree.
pub fn search_by_name<'a>(store: &'a Store, needle: &str) -> Vec<&'a Node> {
    let n = needle.trim().to_ascii_lowercase();
    if n.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    fn walk<'a>(node: &'a Node, n: &str, hits: &mut Vec<&'a Node>) {
        if node.id() != ROOT_ID && node.name().to_ascii_lowercase().contains(n) {
            hits.push(node);
        }
        if let Node::Folder { children, .. } = node {
            for c in children {
                walk(c, n, hits);
            }
        }
    }
    walk(&store.root, &n, &mut hits);
    hits
}

pub fn folder_id_from_uri(uri: &str) -> String {
    let Ok(u) = url::Url::parse(uri) else {
        return ROOT_ID.into();
    };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    if host != "stars" && host != "star" {
        return ROOT_ID.into();
    }
    let path = u.path().trim_matches('/');
    if path.is_empty() {
        ROOT_ID.into()
    } else {
        path.to_string()
    }
}

pub fn page(shell: &Shell, uri: &str) -> String {
    let _ = shell;
    let store = load_disk();
    let folder_id = folder_id_from_uri(uri);
    render_page(&store, &folder_id)
}

pub fn render_page(store: &Store, folder_id: &str) -> String {
    let crumbs = breadcrumb(store, folder_id);
    let current_id = crumbs.last().map(|(id, _)| id.as_str()).unwrap_or(ROOT_ID);
    let folder = find(&store.root, current_id).unwrap_or(&store.root);
    let children = match folder {
        Node::Folder { children, .. } => children.as_slice(),
        Node::File { .. } => &[],
    };

    let mut crumb_html = String::new();
    for (i, (id, name)) in crumbs.iter().enumerate() {
        if i > 0 {
            crumb_html.push_str("<span class=\"muted\"> / </span>");
        }
        let href = if id == ROOT_ID {
            "asx://stars".to_string()
        } else {
            format!("asx://stars/{id}")
        };
        crumb_html.push_str(&format!(
            "<a href=\"{h}\">{n}</a>",
            h = asx_chrome::html_escape_attr_public(&href),
            n = asx_chrome::html_escape_lite_public(name),
        ));
    }

    let mut tiles = String::new();
    if children.is_empty() {
        tiles.push_str(
            r#"<p class="lead" data-stars-empty="1">No stars in this folder yet. Add a file (OS chooser) — a JSON pointer, not a symlink, and not File Cabinet.</p>"#,
        );
    }
    for child in children {
        tiles.push_str(&node_tile(child, false));
    }

    let mut hidden_search = String::new();
    fn dump_search(node: &Node, out: &mut String) {
        if node.id() != ROOT_ID {
            out.push_str(&node_tile(node, true));
        }
        if let Node::Folder { children, .. } = node {
            for c in children {
                dump_search(c, out);
            }
        }
    }
    dump_search(&store.root, &mut hidden_search);

    let folder_attr = asx_chrome::html_escape_attr_public(current_id);
    let path_label = asx_chrome::html_escape_lite_public(&store_path().display().to_string());
    let body = format!(
        r##"
<h1>Stars</h1>
<p class="lead">Virtual shortcuts to files on this computer. Store: <code>{path}</code>. Not <code>ln -s</code>. Not File Memory System. Not Star System (Ctrl+D URLs).</p>
<p class="star-crumb" data-stars-folder="{folder}">{crumbs}</p>
<div class="tools-strip">
  <p class="tools-strip-copy">Add a file into this folder, make a nested folder, or export/import the JSON tree.</p>
  <button type="button" class="primary" onclick="asx('starsAddFile',{{folderId:'{folder}'}})" aria-label="Add to Stars">Add to Stars</button>
  <button type="button" onclick="asx('starsMkFolder',{{folderId:'{folder}'}})" aria-label="New folder">New folder</button>
  <button type="button" onclick="asx('starsExport')" aria-label="Export Stars JSON">Export</button>
  <button type="button" onclick="asx('starsImport')" aria-label="Import Stars JSON">Import</button>
</div>
<input class="search-live" id="stars-filter" type="search" placeholder="Search stars by name…" autocomplete="off" aria-label="Search stars by name" />
<div class="tools-grid" id="stars-grid" data-stars-grid="1">{tiles}</div>
<div class="tools-grid" id="stars-search-hits" hidden>{hidden}</div>
<p class="mono"><a href="asx://stars">asx://stars</a> · <a href="asx://tools">Tools</a> · <a href="asx://quick-links">Quick Links</a></p>
<script>
(function(){{
  var q=document.getElementById('stars-filter');
  var grid=document.getElementById('stars-grid');
  var hits=document.getElementById('stars-search-hits');
  function apply(){{
    var n=(q.value||'').trim().toLowerCase();
    if(!n){{
      grid.hidden=false; hits.hidden=true;
      return;
    }}
    grid.hidden=true; hits.hidden=false;
    hits.querySelectorAll('.tool-tile').forEach(function(c){{
      var hay=c.getAttribute('data-search')||'';
      c.hidden = hay.indexOf(n) < 0;
    }});
  }}
  if(q) q.addEventListener('input', apply);
}})();
</script>
"##,
        path = path_label,
        folder = folder_attr,
        crumbs = crumb_html,
        tiles = tiles,
        hidden = hidden_search,
    );
    asx_chrome::page_shell_public("Stars", "stars", &body)
}

fn node_tile(node: &Node, search_copy: bool) -> String {
    match node {
        Node::Folder { id, name, .. } => {
            let href = format!("asx://stars/{id}");
            let extra = if search_copy { " data-stars-hit=\"1\"" } else { "" };
            format!(
                r##"<article class="tool-tile" id="star-{id}" data-search="{needle}" data-stars-kind="folder"{extra}>
  <div class="tool-icon" aria-hidden="true">📁</div>
  <h2 class="tool-title">{name} <span class="tool-status open" aria-label="Folder">Folder</span></h2>
  <p class="tool-desc">Open this Stars folder (page, not a modal).</p>
  <p class="tool-meta">Virtual folder</p>
  <a class="btn primary tool-cta" href="{href}">Open →</a>
  <p><button type="button" class="btn" onclick="asx('starsRemove',{{id:'{id}'}})">Remove</button></p>
</article>"##,
                id = asx_chrome::html_escape_attr_public(id),
                needle = asx_chrome::html_escape_attr_public(&name.to_ascii_lowercase()),
                name = asx_chrome::html_escape_lite_public(name),
                href = asx_chrome::html_escape_attr_public(&href),
                extra = extra,
            )
        }
        Node::File {
            id,
            name,
            target,
            opened_count,
        } => {
            let missing = !target_exists(target);
            let badge = if missing {
                r##"<span class="tool-status coming" data-stars-missing="1" aria-label="Missing">Missing</span>"##
            } else {
                r##"<span class="tool-status open" aria-label="File">File</span>"##
            };
            let extra = if search_copy { " data-stars-hit=\"1\"" } else { "" };
            let hay = format!("{name} {target}").to_ascii_lowercase();
            format!(
                r##"<article class="tool-tile" id="star-{id}" data-search="{needle}" data-stars-kind="file"{extra}>
  <div class="tool-icon" aria-hidden="true">⭐</div>
  <h2 class="tool-title">{name} {badge}</h2>
  <p class="tool-desc"><code>{target}</code></p>
  <p class="tool-meta">Opened {n} · JSON pointer, not a symlink</p>
  <button type="button" class="btn primary tool-cta" onclick="asx('starsOpen',{{id:'{id}'}})">Open →</button>
  <p>
    <button type="button" class="btn" onclick="asx('starsRelocate',{{id:'{id}'}})">Relocate</button>
    <button type="button" class="btn" onclick="asx('starsRemove',{{id:'{id}'}})">Remove</button>
  </p>
</article>"##,
                id = asx_chrome::html_escape_attr_public(id),
                needle = asx_chrome::html_escape_attr_public(&hay),
                name = asx_chrome::html_escape_lite_public(name),
                badge = badge,
                target = asx_chrome::html_escape_lite_public(target),
                n = opened_count,
                extra = extra,
            )
        }
    }
}

pub fn on_chrome_message(shell: &Shell, op: &str, body: &JsonValue) -> bool {
    match op {
        "starsAddFile" => {
            let folder = body
                .get("folderId")
                .and_then(|v| v.as_str())
                .unwrap_or(ROOT_ID)
                .to_string();
            prompt_add_file(shell, &folder);
            true
        }
        "starsMkFolder" => {
            let folder = body
                .get("folderId")
                .and_then(|v| v.as_str())
                .unwrap_or(ROOT_ID)
                .to_string();
            prompt_new_folder(shell, &folder);
            true
        }
        "starsOpen" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            open_star(shell, id);
            true
        }
        "starsRemove" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let mut store = load_disk();
            if remove_id(&mut store, id) {
                match save_disk(&store) {
                    Ok(()) => {
                        shell.toast("Removed from Stars");
                        reload_stars(shell);
                    }
                    Err(e) => shell.toast(&format!("Stars save failed: {e}")),
                }
            } else {
                shell.toast("Nothing to remove");
            }
            true
        }
        "starsRelocate" => {
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            prompt_relocate(shell, &id);
            true
        }
        "starsExport" => {
            prompt_export(shell);
            true
        }
        "starsImport" => {
            prompt_import(shell);
            true
        }
        _ => false,
    }
}

fn reload_stars(shell: &Shell) {
    if let Some(id) = asx_chrome::find_open_chrome_tab(&shell.browser(), "asx://stars") {
        shell.reload(&id);
    } else if let Some(id) = shell.active_id() {
        shell.reload(&id);
    }
}

fn prompt_add_file(shell: &Shell, folder_id: &str) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Add to Stars — choose a file (JSON pointer, not a symlink)");
    let weak = shell.downgrade();
    let folder_id = folder_id.to_string();
    dialog.open(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        let mut store = load_disk();
        match add_file(&mut store, &folder_id, &name, &path) {
            Ok(_) => match save_disk(&store) {
                Ok(()) => {
                    s.toast(&format!("Starred {name}"));
                    reload_stars(&s);
                }
                Err(e) => s.toast(&format!("Stars save failed: {e}")),
            },
            Err(e) => s.toast(&format!("Add to Stars: {e}")),
        }
    });
}

fn prompt_new_folder(shell: &Shell, parent_id: &str) {
    let dialog = adw::AlertDialog::new(
        Some("New Stars folder"),
        Some("A virtual folder in stars.json — not a directory on disk."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Folder name"));
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));
    let weak = shell.downgrade();
    let parent_id = parent_id.to_string();
    dialog.connect_response(None, move |_, response| {
        if response != "create" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        let name = entry.text().to_string();
        let mut store = load_disk();
        match add_folder(&mut store, &parent_id, &name) {
            Ok(_) => match save_disk(&store) {
                Ok(()) => {
                    s.toast("Folder added");
                    reload_stars(&s);
                }
                Err(e) => s.toast(&format!("Stars save failed: {e}")),
            },
            Err(e) => s.toast(&format!("New folder: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

fn prompt_relocate(shell: &Shell, id: &str) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Relocate Stars target");
    let weak = shell.downgrade();
    let id = id.to_string();
    dialog.open(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        let mut store = load_disk();
        match relocate_file(&mut store, &id, &path) {
            Ok(()) => match save_disk(&store) {
                Ok(()) => {
                    s.toast("Star relocated");
                    reload_stars(&s);
                }
                Err(e) => s.toast(&format!("Stars save failed: {e}")),
            },
            Err(e) => s.toast(&format!("Relocate: {e}")),
        }
    });
}

fn prompt_export(shell: &Shell) {
    let dialog = gtk::FileDialog::builder()
        .title("Export Stars JSON")
        .initial_name("stars.json")
        .build();
    let weak = shell.downgrade();
    dialog.save(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        let store = load_disk();
        match save(&path, &store) {
            Ok(()) => s.toast(&format!("Exported {}", path.display())),
            Err(e) => s.toast(&format!("Export failed: {e}")),
        }
    });
}

fn prompt_import(shell: &Shell) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Import Stars JSON");
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("JSON"));
    filter.add_suffix("json");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));
    let weak = shell.downgrade();
    dialog.open(Some(shell.window()), gio::Cancellable::NONE, move |r| {
        let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
            return;
        };
        let Some(path) = f.path() else { return };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            s.toast("Could not read import file");
            return;
        };
        let Some(store) = parse_store(&raw) else {
            s.toast("Import is not a Stars tree JSON");
            return;
        };
        match save_disk(&store) {
            Ok(()) => {
                s.toast("Stars imported");
                reload_stars(&s);
            }
            Err(e) => s.toast(&format!("Import save failed: {e}")),
        }
    });
}

fn open_star(shell: &Shell, id: &str) {
    let mut store = load_disk();
    let Some(Node::File { target, name, .. }) = find(&store.root, id).cloned() else {
        shell.toast("Star not found");
        return;
    };
    if !target_exists(&target) {
        shell.toast(&format!("Missing: {name} — relocate or remove"));
        reload_stars(shell);
        return;
    }
    let uri = gio::File::for_path(&target).uri().to_string();
    // Same effect as `gio open <file>` — default handler via launch_uris.
    let launched = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>)
        .map_err(|e| e.to_string());
    match launched {
        Ok(()) => {
            let _ = bump_opened(&mut store, id);
            let _ = save_disk(&store);
            shell.toast(&format!("Opened {name}"));
            reload_stars(shell);
        }
        Err(e) => shell.toast(&format!("Could not open: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp_store() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("stars.json");
        (dir, path)
    }

    #[test]
    fn add_remove_nested_and_broken() {
        let (_keep, path) = tmp_store();
        let mut store = Store::default();
        let folder = add_folder(&mut store, ROOT_ID, "Work").unwrap();
        let live = path.with_extension("live.txt");
        fs::write(&live, b"ok").unwrap();
        let fid = add_file(&mut store, &folder, "live.txt", &live).unwrap();
        let missing = path.with_extension("gone.txt");
        let mid = add_file(&mut store, &folder, "gone.txt", &missing).unwrap();
        assert!(target_exists(&live.display().to_string()));
        assert!(!target_exists(&missing.display().to_string()));

        save(&path, &store).unwrap();
        let loaded = load(&path);
        let html = render_page(&loaded, &folder);
        assert!(html.contains("asx://stars"));
        assert!(html.contains("Work") || html.contains("live.txt"));
        assert!(html.contains("data-stars-missing=\"1\""));
        assert!(html.contains("tools-grid"));
        assert!(html.contains("JSON pointer"));

        assert_eq!(search_by_name(&loaded, "live").len(), 1);
        assert_eq!(bump_opened(&mut store, &fid), Some(1));
        assert!(remove_id(&mut store, &mid));
        assert!(find(&store.root, &mid).is_none());
        assert!(find(&store.root, &fid).is_some());
        assert!(remove_id(&mut store, &folder));
        assert!(find(&store.root, &fid).is_none());
        assert!(!remove_id(&mut store, ROOT_ID));
    }

    #[test]
    fn export_import_roundtrip() {
        let (_keep, path) = tmp_store();
        let mut store = Store::default();
        add_folder(&mut store, ROOT_ID, "A").unwrap();
        save(&path, &store).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let again = parse_store(&raw).expect("parse");
        match again.root {
            Node::Folder { children, .. } => {
                assert_eq!(children.len(), 1);
                assert_eq!(children[0].name(), "A");
            }
            Node::File { .. } => panic!("root must be folder"),
        }
    }

    #[test]
    fn relocate_updates_target() {
        let dir = tempfile::TempDir::new().unwrap();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let mut store = Store::default();
        let id = add_file(&mut store, ROOT_ID, "a.txt", &a).unwrap();
        relocate_file(&mut store, &id, &b).unwrap();
        match find(&store.root, &id) {
            Some(Node::File { target, name, .. }) => {
                assert_eq!(Path::new(target), b.as_path());
                assert_eq!(name, "b.txt");
            }
            _ => panic!("expected file"),
        }
    }

    #[test]
    fn folder_uri_and_crumb() {
        let mut store = Store::default();
        let id = add_folder(&mut store, ROOT_ID, "Nest").unwrap();
        let crumbs = breadcrumb(&store, &id);
        assert_eq!(crumbs[0].0, ROOT_ID);
        assert_eq!(crumbs.last().unwrap().0, id);
        assert_eq!(folder_id_from_uri("asx://stars"), ROOT_ID);
        assert_eq!(folder_id_from_uri(&format!("asx://stars/{id}")), id);
        assert_eq!(folder_id_from_uri("asx://star"), ROOT_ID);
    }
}

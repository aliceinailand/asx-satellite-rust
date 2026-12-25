# Satellite 0.8.165 — chrome tab reuse + File Cabinet

**Date:** 2026-12-25  
**Face:** 0.8.165  

- Reuse open chrome tabs (`asx://` / `copper://`) by host/path identity (canvas `tab_showing` / `show` pattern). Second Quick Links click focuses the existing tab.
- FMS URLs for different container ids remain two tabs; `asx://fms/{id}` and `asx://container/{id}/fms` share one tab.
- Sidebar **File Cabinet** next to **New File** → `asx://fms/{Space.id}`. New File = OS chooser. Not Settings. Not a modal.
- FMS page `<h1>` / `<title>`: **File Memory System**. Lead keeps FMS abbreviation.
- Diskhoji not implemented. FMS PR #3 not merged. Constitution charter bytes not rewritten.

# Satellite 0.8.166 — File Cabinet foot icon

**Date:** 2026-12-25  
**Face:** 0.8.166  

- **File Cabinet** moved off the New* sidebar strip (New Container | New Tab | New File remain).
- Placement: column foot chrome, immediately **left of Quick Links**. Icon `system-file-manager-symbolic`, same visual family as Quick Links (`foot-button` / `flat`). Accessible name: File Cabinet / File Memory System.
- Click: `fms_ui::open_for_current` → `asx://fms/{Space.id}` with `chrome_page_identity` tab reuse. No modal. Not Settings.
- Diskhoji not implemented. FMS PRs not merged. Constitution charter bytes not rewritten.

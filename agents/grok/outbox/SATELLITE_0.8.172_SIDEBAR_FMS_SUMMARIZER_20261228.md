# ASX Satellite 0.8.172 — sidebar resize, FMS chrome, summarizer v2

**Date:** 2026-12-28  
**Repo:** `external-tools/asx-satellite-rust`  
**Goal:** FMS goal **not** complete (live GTK Open still operator-unverified).

## Shipped

1. **Sidebar paned (Path B)** — startup retries no longer reset expanded width to stale `expanded_w`; `sync_sidebar_paned` preserves current paned position when expanded and drops `size_request` pin that fought drag resize.
2. **FMS page chrome** — `asx://fms/{id}` uses top nav **About | Help | Files | Patterns** (`page_shell_fms_public`), not global Games/Settings/Tools. Removed visible HOLD doctrine wall; added `#fms-files`, `#fms-patterns` (local metadata scan), attach hint.
3. **Summarizer tool** — `tools/summarizer.html`: full-height layout, file load + drop one file, pattern hit stats (512 KiB slice), Shorter/Longer/Restore, exports md/txt/json/jsonl/zip (store-only zip), revisions JSONL in localStorage.

## Deferred (separate WPs)

- Wire **asx-asist-seek-scoped-file-search** + **asx-tools** belt into Tools grid
- **Universal chat export** (`asx://tools/chat-saver`) — scroll-capture spec in `COMING_SOON_LIBS_GROK_PROMPTS_20261228.md`
- **alisonscorpion** monorepo README/summary refresh
- Google SSO redirect loop (live repro)
- Live FMS Open click + MISS ingest with `payload.bin`

## Verify

```bash
CARGO_TARGET_DIR=/tmp/asx-sat-release cargo test -p copper-app --features fms asx_fms::
```

Rebuild/install: `CARGO_TARGET_DIR=/tmp/asx-sat-release cargo build --release -p copper-app` → `~/.local/bin/asx-satellite`
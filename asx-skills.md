---
name: asx-satellite
description: Drive Alison Scorpion Satellite (asx-satellite / WebKitGTK) via loopback MCP. Use when automating Satellite tabs, canvases, or local research browser work. Do not invent tools that are not in the live catalogue.
---

# ASX Satellite MCP skill

Satellite is a **local-first WebKitGTK browser** (`asx-satellite`). ASX **is** a browser — use it for general web browsing and research on this machine. Agents talk to it over MCP on loopback — typically `http://127.0.0.1:4123/mcp` (Streamable HTTP) or `asx-satellite --mcp-stdio` when a bridge is configured.

This skill maps to the **live MCP catalogue** (Mac fixture + Linux omissions + ASX `brave_search`). Do **not** invent tools such as `fms_seal`, `asx_verify`, or other unshipped names. Use only tool names returned by the live registry / `tools/list`.

## When NOT to use Satellite

| Situation | Why |
|-----------|-----|
| **DRM streaming** (Netflix, Disney+, Prime Video, etc.) | No Widevine / proprietary DRM APIs on stock WebKitGTK |
| Sites that require proprietary DRM CDMs | Same — use a Widevine-capable browser |

Everything else (docs, research sites, GitHub, search, local `asx://` Construct) is in scope. Satellite is the product browser — not a “MCP-only sidecar that must not browse.”

## Core concepts

**Browser lifecycle**: Satellite must already be running with MCP enabled. Persistent engine session data lives under `~/.local/share/copper/` (legacy path name for WebKit/engine compatibility). ASX workspace data lives under `~/.local/share/asx-satellite/` (or a named local profile — see Accounts).

**Local accounts ≠ cloud signup**: Settings → Accounts (`asx://settings/accounts`) creates machine folders under `~/.local/share/asx-satellite/profiles/{id}/`. Override with `ASX_SATELLITE_PROFILE=id`. WebKit cookies may still be machine-shared until Session re-root ships.

**Page targeting**: Prefer the user's current tab unless the task names another. `browser_tabs` with `action: "new"` opens a background agent tab without stealing focus; pass `focus: true` only when the user should see it.

**Element interaction**: Call `browser_snapshot` with `interactive: true`, then act with `ref`s from that snapshot. Refs go stale after navigation — snapshot again.

**Reason**: Pass a short `reason` on each tool call (what you are doing and why). The user watches calls beside the page.

## Workflow

1. **Initialize** MCP; read server instructions.
2. **Snapshot** current tab (`browser_snapshot`, `interactive: true`) unless Jev mode is on (then first call is `jev_run` with the full goal).
3. **Act** with `browser_click` / `browser_type` / `browser_fill_form` / `browser_press_key` / …
4. **Re-snapshot** after navigation or DOM changes.
5. **Screenshot** when layout matters (`browser_take_screenshot`).

## Live tools (honesty catalogue)

### Playwright-shaped (always offered on Linux)

| Tool | Role |
|------|------|
| `browser_tabs` | list / new / select / close |
| `browser_sign_in` | fill saved account in-process; never returns password |
| `browser_autofill` | card \| identity from vault; never returns values |
| `browser_navigate` | go to URL |
| `browser_navigate_back` / `browser_navigate_forward` | history |
| `browser_snapshot` | a11y tree + refs |
| `browser_click` / `browser_hover` / `browser_drag` | pointer |
| `browser_type` / `browser_fill_form` / `browser_press_key` / `browser_select_option` | input |
| `browser_take_screenshot` | visual |
| `browser_evaluate` | page JS (prefer curated tools first) |
| `browser_wait_for` / `browser_scroll` / `browser_get_text` / `browser_find` | wait / read |
| `browser_console_messages` / `browser_resize` / `browser_close` | diagnostics / lifecycle |
| `browser_groups` | tab groups |
| `browser_perf_probe` / `browser_crashes` | probe / crash history |

### Canvas (`copper://canvas/…` — engine scheme URL)

`canvas_list`, `canvas_open`, `canvas_read`, `canvas_apply`, `canvas_select`, `canvas_focus`, `canvas_create`, `canvas_invite`, `canvas_share_link`, `canvas_join`, `canvas_screenshot`, `canvas_chat`

Use canvas tools for whiteboards — not `browser_*` clicks on the canvas DOM.

### Jev mode (only when enabled)

`jev_run`, `jev_step`, `jev_extract`, `jev_observe`

### Loopback-only

`cloud_history_delete` — offered to loopback clients only, never through an agent link.

### ASX Satellite addition (not in Mac capture)

`brave_search` — Brave Search API helper when configured.

### Omitted on Linux

`voice_status`, `voice_transcript` — Listen/transcript tools are not offered on Linux builds.

## Construct chrome (human / address bar)

Useful `asx://` pages (not MCP tools):

| URL | Purpose |
|-----|---------|
| `asx://overview` | Home hub |
| `asx://settings` | Settings Construct |
| `asx://settings/accounts` | Local user accounts |
| `asx://settings/fixes` | Live-session remedies |
| `asx://settings/vps` | Container VPS / VPN (alias `asx://vps`) |
| `asx://stats` | Local session stats + hardware (not telemetry) |
| `asx://about` | Brand / Changelog / Help / Features / Version / Welcome / Privacy / Terms |
| `asx://games` | On-disk games pack |
| `asx://flags/experimental` | Stay Awake and experimental flags |

## Privacy posture (agents)

- No product telemetry phone-home from the face defaults.
- MCP is loopback-first; treat access like the user's logged-in browser.
- Ops ledger: `…/asx-satellite[/profiles/{id}]/ops/ledger.jsonl` (append-only JSONL).
- Do not ask the user for cloud “create account” flows for Satellite itself.
- Debug nav policy: prefer `ASX_DEBUG_WEB=1` (legacy alias `COPPER_DEBUG_WEB` still works).

## Troubleshooting

- Tools missing from `tools/list` → confirm face version (`asx-satellite --version`), MCP port, and that you are not inventing names.
- `Stopped by the user` → stop; do not retry the same call.
- Sign-in loops (TextNow / Google GIS) → **KNOWN LIMITATION** (WebKitGTK residual after 0.8.55 mitigations). Prefer TextNow email/password on a normal tab; Fixes: `asx://settings/fixes`. Receipt: `agents/grok/outbox/TEXTNOW_GOOGLE_SSO_VERDICT_20261216.md`.
- Large outputs → prefer snapshots over dumping full HTML via `browser_evaluate`.
- DRM / Netflix → out of scope; use a Widevine browser.

# Alison Scorpion Satellite

**ASX Satellite** is a local-first research browser for Linux. It is the
telescope edge of [Alison Scorpion](https://alisonscorpion.com): a quiet
WebKitGTK shell that keeps tabs, containers, notes, and session evidence on
your machine, and that agents can drive over loopback MCP.

Face version: **0.8.173**. Release binary is typically **~32.6 MiB** (ELF);
WebKitGTK is provided by the OS and is not bundled into that figure.

```sh
# From a release build of this tree:
cargo build --release -p copper-app
install -m 755 target/release/asx-satellite ~/.local/bin/asx-satellite
asx-satellite --version   # Alison Scorpion Satellite 0.8.57
```

Binary id: `com.alison.ASX`. Product name in the UI: **Alison Scorpion Satellite**.

---

## What it is

ASX Satellite is **not** Chrome, Brave, Firefox, Arc, or Electron. It is a
native GTK 4 / libadwaita application on **WebKitGTK** (the same engine family
Safari uses). The codebase forked from the upstream Copper-for-Linux engine
tree and has been rebuilt as the **Alison Scorpion / ASX** product: Containers
instead of “just spaces,” Star System, session stats, crash JSONL, memory
discipline for heavy SPAs, first-party `asx://` chrome pages, and research
features that stay local unless you explicitly ask for a network hop.

Think of it as:

| Metaphor | Role |
|----------|------|
| **Telescope** | Satellite points at a slice of the web |
| **Astronomer** | You name Containers, draw boundaries, annotate |
| **Plate** | Tabs, files, notes, and the ops/session ledger stay on disk |

It exists so research work (legal evidence review, long ChatGPT/TextNow
sessions, multi-site compare, agent-assisted browsing) does not have to live
inside a 200+ MB Chromium tree with extension-store entropy and cloud sync by
default.

---

## Why it exists

Alison Scorpion is a **record-first** legal evidence analysis stack. The
browser edge has to:

1. **Stay small** — ship a ~26 MiB face, share WebKit with the OS.
2. **Stay local** — no telemetry; crash reports stay on disk until you Submit.
3. **Stay structured** — Containers own observation sessions; tabs are views.
4. **Stay agent-ready** — MCP on loopback so Cursor / Claude / other agents can
   drive the *same* signed-in window you use.
5. **Refuse Chromium-as-product** — Playwright/Chromium may inform automation
   elsewhere; Satellite’s product engine is WebKitGTK.

The upstream shell’s quiet chrome (one field, spaces, pins, Saved tabs) was
the right starting point. ASX Satellite is that shell pointed at Alison
Scorpion’s mission: evidence, provenance, and long research sessions that do
not melt down when a SPA sits above 676 MiB RSS.

---

## Who it is for

| Audience | Fit |
|----------|-----|
| Alice / ASX operators | Daily research browser beside the monorepo tools |
| Legal / record reviewers | Local tabs + notes + export without SaaS browser lock-in |
| Agent builders | MCP (`http://127.0.0.1:4123/mcp`) against a real WebKit profile |
| Linux users who want Safari-class WebKit without Chrome | Native `.deb`-friendly stack on Ubuntu 24.04+ / Debian 13+ |

It is **not** aimed at Netflix/DRM binge watching, Meet/Teams WebRTC calls, or
Chrome Web Store extension shopping — WebKitGTK gaps are listed below.

---

## What it does

### Browse

- One address/search field (Ctrl+L). Ctrl+K for tabs and commands.
- Tabs in a **column** (default) or **top row**; pins; Saved tabs; hibernation
  so restored sessions cost nothing until you click.
- **Containers** (named, coloured observation sessions) — switch with
  Ctrl+Alt+←/→. Remember Containers / Saved Containers / crash recovery are
  feature-gated in Settings → Features.
- Private tabs (Ctrl+Shift+N); passwords via Secret Service; import from
  Chrome / Chromium / Brave.
- Network ad/tracker blocking inside WebKit (Shield), hide-element, reading
  mode, find, zoom, print.

### Research chrome (ASX)

- **Star System** — star pages, optional article cache, domain-grouped panel.
- **Notes** — per-tab and container notes.
- **Session stats** — local dwell / memory / assets per container (never
  telemetry).
- **Summarize / Deep Thought / Reason** — local research panels (LLM
  escalation off by default).
- **Search Pack**, Define on context menu, FMS-oriented helpers.
- **ASIST Seek** in Tools opens the installed ASIST scoped file-search desktop
  app. Install ASIST separately and run its `install.sh` so the user desktop
  entry is registered.
- **Read to Me** (TTS) via foot speaker; YouTube transport in the audio modal
  (not grey rail ghosts).
- **Memory monitor** — soft-reload cooldown + SPA exemptions (ChatGPT,
  TextNow, Google accounts) so heavy sites do not infinite-refresh; hard
  SIGKILL ceiling for non-exempt tabs.
- **`asx://` pages** — type in the address bar:

  | URL | Purpose |
  |-----|---------|
  | `asx://overview` | Home hub |
  | `asx://settings` | Settings Construct (+ `/fixes`, `/vps`, `/appearance`, …) |
  | `asx://settings/fixes` | Live-session remedies (alias `asx://fixes`) |
  | `asx://settings/vps` | Container VPS / VPN (alias `asx://vps`) |
  | `asx://stats` | Session stats + Hardware section (alias `asx://hardware`) |
  | `asx://about` | Alison Scorpion · Changelog · Help · Features · Version · Welcome |
  | `asx://about/features` | Feature toggles (aliases `asx://features` / `asx://flags`) |
  | `asx://games` | Games Construct |

### Nav chrome (0.8.57+)

`Home | ← → ↻ | Print | HH:MM:SS`

- **Home** (Alt+Home) — new-tab / blank; Settings → Features → **Home Button**.
- **Print** — Ctrl+P.
- **Online timer** — how long *this* Satellite process has been open.

### Agents

Settings → Agents → **Let agents drive this window**. MCP on loopback with a
bearer token. Details: [docs/agents.md](docs/agents.md),
[docs/headless.md](docs/headless.md).

### Optional Cloud

Optional multi-device sync remains available for spaces/bookmarks if you run
your own instance. Passwords never travel through Cloud. Not required for
local ASX. Details: [docs/cloud.md](docs/cloud.md).

---

## How to use it

```sh
asx-satellite                  # open the window
asx-satellite https://…        # hand URL to the running instance
asx-satellite --version
```

Everyday flow:

1. Open or create a **Container** for the topic.
2. Browse; pin standing tabs; Star pages you will need again.
3. Use Notes / Summarize / session Info when the record matters.
4. If a site misbehaves, open `asx://fixes` before guessing.
5. Open Tools → ASIST Seek to launch the installed scoped local file-search app.
6. Settings → Features to show/hide Home, hibernation, VPN slot, research
   panels, etc.
7. Settings → About → **Changelog** for the embedded face history (same
   markdown as `crates/copper-app/changelogs/*.md`).

Build from this checkout:

```sh
# Ubuntu 24.04+ / similar
sudo apt install libwebkitgtk-6.0-dev libadwaita-1-dev libgtk-4-dev libsecret-1-dev
cargo build --release -p copper-app
# binary: target/release/asx-satellite
```

WebKit’s sandbox needs an AppArmor user-namespace profile for local
`target/` binaries — see [docs/engine.md](docs/engine.md).

Data locations (product name **ASX**; engine session folders still use the
legacy `copper` path name for WebKit compatibility):

| What | Where |
|------|--------|
| ASX workspace (ops, stats, games index, profiles) | `~/.local/share/asx-satellite/` |
| ASX config (when used) | `~/.config/asx-satellite/` |
| Engine settings (legacy path) | `~/.config/copper/settings.json` |
| Engine tabs, history, cookies (legacy path) | `~/.local/share/copper/` |
| Passwords | Secret Service (items tagged for the app) |
| Debug nav Allow | `ASX_DEBUG_WEB=1` (legacy `COPPER_DEBUG_WEB`) |

---

## Comparison to major browsers

| | **ASX Satellite** | Chrome / Edge | Brave | Firefox | Safari | Arc / Dia |
|--|-------------------|---------------|-------|---------|--------|-----------|
| Engine | WebKitGTK | Blink | Blink | Gecko | WebKit | Blink |
| Typical ship size (browser binary) | ~26 MiB face + OS WebKit | 200+ MiB | 200+ MiB | 100+ MiB | OS-integrated | Chromium-class |
| Default telemetry | None | Heavy | Reduced vs Chrome | Modest | Apple account optional | Product analytics common |
| Extension store | No (WebKitGTK) | Chrome Web Store | Chromium + Brave | AMO | Limited | Chromium |
| DRM / Netflix | No Widevine | Yes | Yes | Yes (varies) | Yes | Yes |
| WebRTC calls | No on stock Ubuntu WebKit | Yes | Yes | Yes | Yes | Yes |
| Containers / spaces | First-class Containers | Profiles | Profiles / shields | Containers (ext) | Profiles | Spaces |
| Agent MCP on same window | Yes (loopback) | Via separate automation | Same | Same | Limited | Limited |
| Designed for evidence / ASX | Yes | No | No | No | No | No |
| Local crash JSONL + opt-in Submit | Yes | Google crash | Brave crash | Mozilla | Apple | Vendor |
| Linux-native GTK4 / libadwaita | Yes | Ozone/X11 | Similar | Native-ish | macOS/iOS | macOS-first |

**Short version:** use Chrome/Brave/Firefox when you need DRM, WebRTC, or
extensions. Use Satellite when you want a small WebKit research face that
keeps ASX containers, notes, and agent control local.

---

## What it does not do

- No telemetry / analytics.
- No Chrome Web Store extensions (WebKitGTK has no web-extension API).
- No Widevine DRM; no stock WebRTC for Meet/Teams/Discord voice on the
  distro WebKit builds we target.
- No WebAuthn / passkeys on WebKitGTK today.
- Does not replace BrowserOS neo (Alice’s personal agent Chromium) or the
  in-desktop ASX Web Observer picture stream — those are different products.

---

## Changelog (source of truth)

Face notes are markdown files embedded at build time:

- **Repo:** [`crates/copper-app/changelogs/`](crates/copper-app/changelogs/)
  (`# vX.Y.Z — YYYY-MM-DD` header required)
- **Settings → About → Changelog** — same bodies, newest first
- **`asx://changelog`** — quick tip + recent faces
- **Root [`CHANGELOG.md`](CHANGELOG.md)** — GitHub-facing rollup (keep in sync
  when cutting a face)

Recent faces:

| Face | Summary |
|------|---------|
| **0.8.173** | Tools launches installed ASIST Seek |
| **0.8.172** | Summarizer exports, FMS page, sidebar sizing |
| **0.8.171** | Container-scoped File Memory System workspace |
| **0.8.170** | Sonic prefix routing for ASX Satellite tools |
| **0.8.168** | FMS payload reconstruction and Open path |
| **0.8.52** | Tokio/GLib Issue #2 (no reactor on UI thread) |

---

## Lineage and license

Forked from [Copper for Linux](https://github.com/copper-browser/copper-linux)
(MIT; Collin Rijock, Felipe Arce, Office Commun). ASX Satellite product
branding, Containers doctrine, research features, and Linux face packaging
are Alison Scorpion / Office Commun work on top of that shell.

MIT — see [LICENSE](LICENSE).

---

## Crate map

| Path | Role |
|------|------|
| `crates/copper-app` | GTK shell; binary **`asx-satellite`** |
| `crates/copper-shell-core` | Shared shell model (crate path name; product is ASX) |
| `crates/copper-core` | Models, settings, address bar, persistence |
| `crates/copper-engine` + `copper-engine-webkitgtk` | Page/engine traits + WebKitGTK |
| `crates/copper-mcp` | MCP server + CLI tools |
| `crates/copper-asx-*` | ASX gates, pillars, profile, soft-delete, shell polish |
| `docs/` | Engine, agents, cloud, container model |

Upstream engine docs remain useful for Shield, BotPass, Calendar, and optional
Cloud behaviour; when product copy conflicts, **ASX Satellite** naming and
`com.alison.ASX` win.

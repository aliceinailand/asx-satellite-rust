# Changelog

**Alison Scorpion Satellite** (ASX Satellite) face history for the public
GitHub repo [`aliceinailand/asx-satellite-rust`](https://github.com/aliceinailand/asx-satellite-rust).

Source of truth for Settings → About → Changelog is
`crates/copper-app/changelogs/*.md` (embedded at compile time). Keep this
rollup aligned when cutting a face. Older Copper-for-Linux notes remain
below for lineage.

## Unreleased

## ASX Satellite face 0.8.173 — 2026-12-28

- **Tools:** ASIST Seek opens the installed scoped file-search desktop app through its user-level desktop entry.

## ASX Satellite face 0.8.172 — 2026-12-28

- **Sidebar:** paned width drag no longer reset by startup/sync `size_request` fights.
- **FMS page:** About / Help / Files / Patterns chrome (not global Tools nav); patterns panel; HOLD wall removed from landing.
- **Summarizer:** file load/drop, exports (md·txt·json·jsonl·zip), pattern stats, Shorter/Longer/Restore.

## ASX Satellite face 0.8.171 — 2026-12-28

- **FMS workspace:** `asx://fms/{id}` is a three-column container page (Files · File detail · Alison Scorpion placeholder). New File stays ingest. How it works holds HOLD/UNVERIFIED cards. Import URL and container LLM chat are labeled later slices. List / Treemap / Heatmap toggle paints sealed sizes only — not Diskhoji, not a live disk scan.

## ASX Satellite face 0.8.170 — 2026-12-27

- **Sonic prefixes:** `asx_*sonic::` in chat and MCP tools/call strip to a DreamCompute `gp1.*` flavor and force LLM reasoning. MCP channel name **Alison Scorpion Server**. Face does not nova-boot.

## ASX Satellite face 0.8.168 — 2026-12-27

- **FMS Open chrome path:** `asx('fmsOpenSeal')` reconstructs from `payload.bin` through a shared handler (`execute_fms_open_seal`). Live GTK Open click remains UNVERIFIED. Activity accept lines include doctrine `extract_status`; HIT still does not invent cross-container edges (PLAN Task 4 Alice A).

## ASX Satellite face 0.8.167 — 2026-12-25

- **FMS payload:** ingest MISS copies bytes to `fms/{sha256}/payload.bin`. The File Memory System page **Open** uses that copy, not only the original OS path. Legacy seals without a copy stay UNVERIFIED. VersionedSegmentVault still HOLD.

## ASX Satellite face 0.8.166 — 2026-12-25

- **File Cabinet** is a foot icon immediately **left of Quick Links** (same visual family: icon, not a New* label). Opens `asx://fms/{container-id}` with tab reuse. New Container / New Tab / New File stay create actions in the sidebar strip.

## ASX Satellite face 0.8.165 — 2026-12-25

- **Chrome tab reuse:** clicking Quick Links (or Help, About, Dashboard, Settings, constitution, disclaimer, this container’s FMS) focuses the existing tab of the same `asx://` / `copper://` host/path identity instead of opening another.
- **File Cabinet** beside sidebar **New File** opens `asx://fms/{container-id}`. New File remains ingest (OS chooser). FMS page header is **File Memory System**.

## ASX Satellite face 0.8.164 — 2026-12-25

- **FMS is not Settings:** Dashboard, Help page-list, and Quick Links no longer treat FMS as global chrome. Open FMS from the container sidebar (**New File** / **Files**).

## ASX Satellite face 0.8.163 — 2026-12-25

- **FMS page:** sidebar **New File** and **Files** open `asx://fms/{container-id}` (alias `asx://container/{id}/fms`) in a tab. Not a GTK FMS modal. The page lists seals for that container only; **New File** on the page seals into that id via the existing ingest store.

## ASX Satellite face 0.8.162 — 2026-12-25

- **Aa restore default actually un-zooms:** Regular / Restore default writes `text_size: 1.0` (and text-only / min-font defaults) to `accessibility.json` and always applies WebKit zoom, including 1.0. Previously restore skipped `set_zoom(1.0)`, so leftover 300% stayed on `asx://` and next launch re-read `text_size: 3.0`.
- **`asx://` follows Aa, not per-site zoom:** pack pages (constitution, disclaimer, about, stats, help, settings) no longer keep `zoom.<host>` in `settings.json`. Shared `--asx-text-size` user stylesheet is injected on every WebView. Actual Size (Ctrl+0) also persists Regular in `accessibility.json`.

## ASX Satellite face 0.8.161 — 2026-12-24

- **Alison answers ordinary questions:** `asx://` chrome is not a research document. Direct answers for facts/math/how-to. Brave Search is optional. Qwen3 `<think>` tags stripped; requests send `think: false`.

## ASX Satellite face 0.8.160 — 2026-12-24

- **Aa persistence:** typeface and accessibility text size save immediately to `accessibility.json`. Invalid GTK combo index no longer resets the font.
- **ASX Satellite Memory** (`session.memory`): off / tabs-only / full (default). Settings prefs including Aa still persist when session memory is off.

## ASX Satellite face 0.8.159 — 2026-12-24

- **`asx://disclaimer`:** pack-only Disclaimer & Safety Contract, companion to constitution Section VIII. Charter bytes unchanged.

## ASX Satellite face 0.8.158 — 2026-12-24

- **`asx://constitution`:** pack-only ASXCAIC v1.0 public charter with links to spec, manifest, seal, and SHA-256. Gate 4 shown OFF. No blockchain anchor.

## ASX Satellite face 0.8.157 — 2026-12-24

- **FMS New File:** sidebar **New File** is no longer a stub. Native picker seals `.pdf` / `.txt` / `.json` / `.csv` / `.zip` into the current container (`activity.jsonl` context `new_file`). Files section lists seals. Drag-drop ingest unchanged.

## ASX Satellite face 0.8.156 — 2026-12-23

- **Collapsed icon rail:** BrowserOS compact-tabs pattern — 48px panel, 40px hit targets, 20px glyphs, all centered on one vertical axis (not flush-left nav vs centered chips).

## ASX Satellite face 0.8.155 — 2026-12-23

- **Force dark (ASX theme):** Accessibility overlay injects universe-purple glass (`#3C2446` / `#4A179E` / `#7E27ED`) into every WebKit page. Skips pages already dark. No `filter: invert(1)`. Default off.

## ASX Satellite face 0.8.154 — 2026-12-23

- **Ignore Auto-Grouping Patterns:** Settings → Tabs blacklist (`autogroup.ignore_domains`). Exact domain, `*.example.com`, scheme prefix, or `host:port`. Not regex; whitelist not yet.

## ASX Satellite face 0.8.153 — 2026-12-23

- **Auto-Group:** tabs automatically grouped by registrable domain. Toggle in Settings → Tabs (`features.auto_group_by_domain`, default on).

## ASX Satellite face 0.8.152 — 2026-12-23

- **Establish Group** name field: UUID group label; groupable tabs in the container sit under it. Toggle `features.tab_groups` on Settings › Features. Help updated.
- **Tab-group DnD:** join by dropping on grouped tabs or the group label; leave by dropping on an ungrouped tab or pulling off the leader.
- **Aa strip mapping:** Reading Mode (`strip.show_reader`) hides only the reader icon. `show_aa` no longer gates the whole address-bar strip; Aa stays when `features.a11y_header_strip` is on.

## ASX Satellite face 0.8.121 — 2026-12-18

- Sidebar layout and collapse controls, reading preferences, page contrast, RTL tab experiment, and scroll arrows.
- ASX Resources catalog cache with individual game install/removal; native PDF viewer prototype using hayro and unpdf.
- PDF renderers are not yet optional catalog add-ons.

## ASX Satellite face 0.8.115 — 2026-12-17

- **Collapse** — CSS-first on one column (no rebuild); dual tab glyphs; Ctrl+Shift+C; motion media query.

## ASX Satellite face 0.8.114 — 2026-12-17

- **Collapsed mini bar** — collapse restored; one icon per row; generic tab glyph + tooltip; container chips under tabs.

## ASX Satellite face 0.8.113 — 2026-12-17

- **Sidebar** — collapse strip disabled; force full width after map; heal crushed paned `< WIDTH_MIN`.

## ASX Satellite face 0.8.112 — 2026-12-17

- **Sidebar** — never restore stuck `sidebar.collapsed`; collapse is session-only; heal treats width `0` as unusable.

## ASX Satellite face 0.8.111 — 2026-12-17

- **ASX Resources** — sole discovery `catalog.json` (`packages` + `v`/`size` fields); launch poll 5s; legacy `index.json` parsed from disk cache only.
- **`asx://games`** — install staging `.downloading`, stronger zip path checks; About adds Chromebook / desktop honesty.

## ASX Satellite face 0.8.110 — 2026-12-17

- **`asx://games`** — Install All Games + catalog total size; per-game Install / Play / Uninstall from ASX Resources `index.json` (`bytes` field).
- **ASX Resources** — https://github.com/aliceinailand/asx-resources (`satellite/lang/*.jsonl`, `satellite/games/*.asx`).

## ASX Satellite face 0.8.109 — 2026-12-17

- ASX Resources architecture: JSONL langs, `manifest.json` `.asx`, `installed.json`, index poll.

## ASX Satellite face 0.8.108 — 2026-12-17

### Changed

- **Optional packs** — language **`.po`** from
  [**aliceinailand/asx-resources**](https://github.com/aliceinailand/asx-resources) (`satellite/lang/*.jsonl`);
  cache `addons/pkg/lang/` (legacy `.jsonl` / `i18n/` migrate on read).
- **Games** — individual **`{id}.asx`** packs + public `catalog.json`; install UI stub on Construct.

## ASX Satellite face 0.8.107 — 2026-12-17

### Added

- **Reading position (Settings)** — `ui.reading_direction` on Appearance.
- **On-demand language packs** — `i18n/languages/*.jsonl` on GitHub raw; cache under
  `~/.local/share/asx-satellite/i18n/`; not bundled in the ~27MB face.

## ASX Satellite face 0.8.106 — 2026-12-17

### Added

- **Reading position (Settings)** — `asx://settings/appearance`: LTR | RTL | Auto
  persisted as `ui.reading_direction`. Composes with experimental
  `flags.rtl_tabs` (force on) and legacy `flags.rtl_tabs_auto`. Collapse heal
  unchanged.
- **i18n scaffold** — bundled JSONL per language under `crates/copper-app/i18n/`
  (`load_language`, native `app_name` on About).
- **Force page RTL (experimental)** — `asx://flags/experimental/force-page-rtl`.

## ASX Satellite face 0.8.105 — 2026-12-17

### Added

- **RTL tabs (experimental)** — `asx://flags/experimental/rtl-tabs` toggles
  `flags.rtl_tabs` and `flags.rtl_tabs_auto` (locale he/ar/fa/ur/…). Mirrors
  horizontal tab strip order via GTK direction; flips new-tab insert beside
  active. Side columns: strip direction (prefer Tabs Right for leading edge).
  Collapse heal (0.8.104) unchanged.

## ASX Satellite face 0.8.104 — 2026-12-17

### Fixed

- **Stuck collapsed sidebar** — 44px collapsed strip, large sidebar-show expand
  control, startup auto-heal, stale collapse cleared on Top/Bottom tabs.

## ASX Satellite face 0.8.103 — 2026-12-17

### Fixed

- **Sidebar collapse restore** — expand chevron on collapsed Left/Right strip;
  **Ctrl+Shift+B** still toggles full column.

### Changed

- **Collapsed side tabs** — compact favicon/letter chips instead of full rows.
- **Tabs Right** — mirrored collapse chevron and strip styling with Left.

### Added

- **Tabs at Bottom** — tab row under the page; Settings adds **Bottom** position.

## ASX Satellite face 0.8.102 — 2026-12-17

### Changed

- **Edit Container › Color** — Colour→Color; free hex via ColorDialogButton
  (any accent); replaces fixed swatch palette

## ASX Satellite face 0.8.101 — 2026-12-17

### Changed

- **Edit Container › Privacy › VPN** — single ComboRow (None + providers);
  removed separate on/off SwitchRow

## ASX Satellite face 0.8.100 — 2026-12-17

### Changed

- **New Container | New Tab** — split row (two columns); foot `+` removed
  (chips trash remains; File Manager planned for that strip)

## ASX Satellite face 0.8.99 — 2026-12-17

### Changed

- **Collapsed sidebar** — vertical mini bar with nav icons, tab favicons, and
  foot icons (Left + Right); collapse control right-justified when expanded
- **Foot** — password lock icon removed (Edit Container only)
- **Tabs on Top** — no collapse control / mini bar

## ASX Satellite face 0.8.98 — 2026-12-16

### Added

- **Per-container activity JSONL** — tab open / navigate / close + container
  create / switch under `~/.config/asx-satellite/containers/{id}/activity.jsonl`
  (no History UI yet; Activity Log feature gate)

## ASX Satellite face 0.8.97 — 2026-12-16

### Added

- **Crash report** — Copy button restored; click body selects all
- **Edit Container** — Created / Last active activity lines; Notes section
  (whole-container note)

### Changed

- **Column foot** — Incognito toggle and Container Note removed (use Edit)

## ASX Satellite face 0.8.96 — 2026-12-16

### Changed

- **Column foot** — duplicate container name label removed (name stays in header)

### Fixed

- **YouTube load / NVIDIA EGL** — earlier DMABUF-off env; watch autoplay
  `AllowWithoutSound`; broader memory-monitor exempt on YouTube navigations
- **Incognito foot** — distinct on/off icons + lilac pill; header stealth mark;
  space chrome refreshes on container toggle

## ASX Satellite face 0.8.95 — 2026-12-16

### Fixed

- **YouTube / NVIDIA EGL** — earlier `WEBKIT_DISABLE_*` + `GDK_DISABLE_DMABUF`;
  watch `AllowWithoutSound`; YouTube memory-monitor exempt
- **Incognito foot** — distinct on/off icons + lilac pill; header stealth mark;
  spaces refresh on toggle

## ASX Satellite face 0.8.94 — 2026-12-16

### Added

- **Sidebar resize** — draggable paned divider; persists `sidebar.width`
- **Sidebar collapse strip** — chevron + scorpion; persists `sidebar.collapsed`; **Ctrl+Shift+B**

## ASX Satellite face 0.8.93 — 2026-12-16

### Fixed

- **Back / Forward** — WebKit only when `can_go_*`; mouse side buttons → history
- **CSD spacing** — separator so Close is not adjacent to Back
- **Lock icons** — `system-lock-screen-symbolic` / `unlock-keyhole-symbolic`
- **Stop/eject** — header strip only while TTS Playing
- **Scorpion foot** — opens Alison Scorpion chat

## ASX Satellite face 0.8.92 — 2026-12-16

### Added

- **Show inactive chrome as disabled** — `features.show_inactive_chrome` (default off)

## ASX Satellite face 0.8.91 — 2026-12-16

### Changed

- **Idle chrome** — Back / Forward / Reload / Print / Home / Reopen / Pin / trash
  hidden when they cannot act (no grey ghosts)

## ASX Satellite face 0.8.90 — 2026-12-16

### Added

- **Container password lock** — argon2id write guardrail; foot + Edit row;
  Set / Unlock / Remove; view OK while locked

## ASX Satellite face 0.8.89 — 2026-12-16

### Changed

- **Container overflow menu retired** — New Container / VPS / Incognito dispersed; empty menu removed
- **Foot** — click container name → edit modal; Incognito Container toggle (Secret Agent glyph); VPS badge → `asx://settings/vps`
- **`asx://settings/vps`** — all VPN/VPS options as one-page sections (alias `asx://vps`)

## ASX Satellite face 0.8.88 — 2026-12-16

### Changed

- **Stop/eject** — visible only while TTS Playing (hidden Idle/Paused); modal omits idle Stop
- **ASX rebrand** — Privacy/Terms/About user copy; engine `copper/` paths as legacy only
- **`ASX_DEBUG_WEB`** — preferred (legacy `COPPER_DEBUG_WEB` alias)

## ASX Satellite face 0.8.87 — 2026-12-16

### Added

- **Restart confirmation** — Yes | Cancel before relaunch
- **Game save handler** — `messageHandlers.save` → `~/.local/share/copper/games/{id}_state.json`; `__COPPER_STATE__` inject
- **`asx://flags/experimental`** — Stay Awake (`systemd-inhibit`)
- **`file://` whitelist** — `copper/games/` + `copper/docs/` (+ `whitelist.json`); `COPPER_DEBUG_WEB` for https debug Allow

## ASX Satellite face 0.8.86 — 2026-12-16

### Added

- **Local user accounts** — `asx://settings/accounts`
- **About** — Privacy + Terms drafts

## ASX Satellite face 0.8.85 — 2026-12-16

### Changed

- **Unique icons** — Dashboard uses `view-grid-symbolic` (not Home); Restart uses `system-reboot-symbolic` (not Reload)

## ASX Satellite face 0.8.84 — 2026-12-16

### Changed

- **Top chrome** — About · Games · Overview · Settings · Stats
- **Fixes** — Settings submenu (`asx://settings/fixes`)
- **Hardware** — Stats section (`asx://hardware` → Stats)
- **About strip** — Alison Scorpion · Changelog · Help · Features · Version · Welcome
- **ASX Welcome** removed from top nav → About › Welcome

## ASX Satellite face 0.8.83 — 2026-12-16

### Changed

- **Hamburger retired** — Restart + Dashboard icons; Quit via window X
- **Settings Construct** — Appearance / Import / Notifications / AI; About → General
- **Aa strip** — Reading Mode + Actual Size (100%) zoom icon
- **Scorpion** — opens Alison chat; tint remains connectivity

## ASX Satellite face 0.8.82 — 2026-12-16

### Changed

- **Nav** — ABC titles; ASX Welcome first
- **ASX Welcome** — blog posts (newest first)
- **Games** — `asx://games/{id}` play routes; 14 HTML games; Jump submenu + live filter; PLAY fixed
- **Construct** — live search for Settings / Games / chrome (Ctrl+Shift+F)

## ASX Satellite face 0.8.81 — 2026-12-16

### Changed

- **Settings** — product surface is `asx://settings` Construct (`/general`, `/privacy`, …); GTK dialog retired from Menu / Ctrl+,
- Hub indexes every registered Settings page; bool/string toggles via chrome bridge

## ASX Satellite face 0.8.80 — 2026-12-16

### Changed

- **Group modal conditionals** — omit unavailable actions (no disabled stubs); parent cannot Make Parent again; child Make Parent keeps prior parent in group
- **`asx://home` / `asx://dashboard`** — aliases of `asx://overview`
- **`asx://changelog`** — chrome nav + page (embedded `changelogs/*.md`)

## ASX Satellite face 0.8.79 — 2026-12-15

### Added

- **Nav Group** right of Star, Incognito right of Group; **`asx://games`** Construct + Menu → Games
- Seed games pack under `~/.local/share/asx-satellite/games/`

### Removed

- Duplicate Group icons (topbar / column strip); Settings Hub rows from hamburger

## ASX Satellite face 0.8.76 — 2026-12-14

### Removed

- **Foot Aa / Audio / Stop** left of the scorpion — header strip owns them exclusively

## ASX Satellite face 0.8.75 — 2026-12-14

### Added

- **Header strip toggles** — entire group (`features.a11y_header_strip`) + each icon (Aa panel → Header strip icons; persist `strip.*`)

## ASX Satellite face 0.8.74 — 2026-12-14

### Added

- **`features.large_touch_targets`** — WCAG 2.1 AA ≥44×44 chrome/strip targets (`asx://flags`)

### Changed

- Aa Font subtitle: honest OpenDyslexic claim (comfort ≠ speed)

## ASX Satellite face 0.8.73 — 2026-12-14

### Changed

- **Header strip order** — **Aa** (Accessibility Options) far left; tools (Zoom±, Audio, Stop, CVD, contrast, motion, dyslexia font) to the right
- **Address bar** — expands further (Clamp max 1400)
- Dyslexia is a **tool** icon, not a second Aa menu

## ASX Satellite face 0.8.72 — 2026-12-14

### Added

- **`asx://settings`** — hamburger menu mirror + Settings preference pages + Zoom
- **Hamburger Zoom section** — Zoom In / Out / Actual Size + Settings Hub link

### Changed

- **Nav Zoom± removed** (too faint); Zoom lives on ☰ + `asx://settings` + a11y strip
- **A11y strip Zoom±** — high-contrast lavender / purple (not muted grey)

## ASX Satellite face 0.8.71 — 2026-12-14

### Added

- **Header a11y strip** — Zoom±, Audio, Stop, CVD, dark/contrast, reduce motion, Aa↔
- **CVD** — Viénot matrices + grayscale via SVG `feColorMatrix` (`linearRGB`)
- **OpenDyslexic / Atkinson** — optional XDG fonts (not in ELF); icon-font-safe CSS
- **Reading level** — Flesch-Kincaid / Gunning Fog / SMOG / ARI badge in Reading Mode

## ASX Satellite face 0.8.70 — 2026-12-14

### Changed

- **Aa** and **Audio** move to the column foot, left of the Scorpion
  (easy reach). Nav no longer packs them.

## ASX Satellite face 0.8.69 — 2026-12-14

### Added

- **FMS PDF text via `unpdf` 0.57** — `extract_pdf_text` uses `parse_bytes` +
  `render::to_text`; PDF ingest writes `extract.txt` and seals
  `extraction_quality` honesty (`is_scan_pdf`, `pages_incomplete`, warnings).

## ASX Satellite face 0.8.68 — 2026-12-14

### Changed

- **Container Info** title is `Container: {name}` (no quotes). Summary and
  `asx://stats` reorganized into **Memory** / **Active** / **Graph**
  (domain-visit bars). Local session stats only — not telemetry.

## ASX Satellite face 0.8.67 — 2026-12-14

### Changed

- **Audio** (Read to Me) moves to top Nav, far right; **Aa** is absolute
  rightmost after Audio. Both leave the column foot.

## ASX Satellite face 0.8.66 — 2026-12-14

### Changed

- **Session timer** moves to the column foot, two notches right of the
  scorpion (removed from top Nav).

## ASX Satellite face 0.8.65 — 2026-12-14

### Added

- **`asx://overview`** — Home hub (full chrome rollup). Nav Home / Alt+Home
  opens it; address bar shows `asx://overview`.

## ASX Satellite face 0.8.64 — 2026-12-14

### Fixed

- **Address bar** keeps `asx://…` for chrome pages (About / Features / Stats,
  etc.) instead of stripping to a bare host like `features`.

## ASX Satellite face 0.8.63 — 2026-12-14

### Changed

- **Nav chrome:** `Aa | Home | timer | history | Print | zoom | Incognito | Note | Pin | Star`.
  Tab-side strip keeps **Group only**; Aa leaves the foot chips.

## ASX Satellite face 0.8.62 — 2026-12-14

### Added / Fixed

- **Nav zoom + Incognito** right of Print, left of session timer.
- **Group modal** Ungroup One picker, Move to Group, leader menu parity;
  palette Ungroup All re-registered. Search Pack Tokio panic remains fixed
  since 0.8.52 (0.8.45 crash reports are obsolete).

## ASX Satellite face 0.8.61 — 2026-12-14

### Fixed

- **SSO host scope.** Bare `openai.com` is not an SSO app host; chat hosts
  only. Restores memory-sensitive host unit test.

## ASX Satellite face 0.8.60 — 2026-12-14

### Added

- **`asx://features`** — full feature catalog with toggles (`asx://flags` alias).

## ASX Satellite face 0.8.59 — 2026-12-14

### Fixed

- **Forced tab refresh.** Memory soft limit no longer auto-reloads; uses
  VmRSS only (not inflated GPU GTT). Dead web-process PIDs untracked.

## ASX Satellite face 0.8.58 — 2026-12-14

### Added

- **`asx://stats`**, **`asx://version`**, **`asx://hardware`.** Live +
  on-disk session statistics; face/WebKit/binary identity; CPU/RAM/host
  from `/proc`. Local only.

## ASX Satellite face 0.8.57 — 2026-12-14

### Added

- **Nav Home / Print / session uptime.** Home left of Back (Settings →
  Features → Home Button, Alt+Home). Print right of Reload (Ctrl+P).
  `HH:MM:SS` online timer for process age.

## ASX Satellite face 0.8.56 — 2026-12-14

### Added

- **`asx://` chrome pages:** `fixes`, `flags`, `about`, `help`, `welcome`
  (scheme registered secure like `copper://`).

## ASX Satellite face 0.8.55 — 2026-12-14

### Fixed

- **TextNow Google GIS login.** Persistent profiles: CookieAccept Always +
  ITP off; SSO WebsiteDataAccess auto-allow; `accounts.google.com`
  memory-exempt so GIS popups are not soft-reloaded mid-login.

## ASX Satellite face 0.8.54 — 2026-12-14

### Fixed

- **ChatGPT / TextNow endless refresh.** Soft-reload cooldown 180s; heavy
  SPA exemption; TerminatedByApi → toast+reload for those hosts.

## ASX Satellite face 0.8.52 — 2026-12-14

### Fixed

- **Issue #2 — Tokio reactor on GLib.** UI HTTP hops off the GTK thread
  (`no reactor running` in search pack / related paths).

## ASX Satellite face 0.8.14 — 2026-12-01

### Changed

- **Quiet toasts → Notifications panel.** Plain status lines no longer
  popup as AdwToast; they accumulate in a Construct-style side panel
  (Ctrl+Shift+N / menu Notifications). Undo/Open action toasts stay.

## ASX Satellite face 0.8.13 — 2026-12-01

### Changed

- **Settings bottom tabs are A–Z by title** (About, Agents, Cloud, …).
  Replaces the Mac rail order.

## ASX Satellite face 0.8.12 — 2026-12-01

### Added

- **Define / Search on page context menu** when text is selected.
  Define uses dictionaryapi.dev (5s) with `webster` offline fallback;
  Search opens a new tab with the Settings search-engine template.

## ASX Satellite face 0.8.11 — 2026-12-01

### Fixed

- **Crash report Submit finishes the flow.** Consent and the crash viewer
  use a **Submit** button (not copy/paste). Submit posts to
  `aliceinailand/asx-satellite` issues via `github-token`, then `gh`, then a
  pre-filled browser `issues/new` URL. Settings → Privacy → Crash debug
  reports includes **Automatically submit crash debug reports**.
- **Crash viewer hides Copy.** Submit only in that section (`show_copy=false`).


## 0.6.4 — 2026-11-17

Agents never see a secret Copper filled.

### Fixed

- **A secret Copper filled never reads back out to an agent.** A password,
  one-time code, card number or code, or vault field Copper put into a page
  reads as `•••• (secret, hidden)` in everything an agent or a model is
  handed: `browser_snapshot`, `browser_get_text`, `browser_find`,
  `browser_evaluate`, console and network listings, Jev's and
  `jev_extract`'s reads, screenshots (the boxes are masked for the picture
  and put back after), errors, the agent pane and the driver timeline.
  Password, code and card boxes read as the placeholder even when Copper
  didn't fill them, and every secret Copper filled is also taken out of any
  text the page copies it into, for as long as the tab lives and only in
  memory (`copper-mcp` `secrets.rs`). `browser_sign_in` puts a password only
  into a real, shown password box beside the account it belongs to: it
  refuses a text box, a box holding another account, and a page that copies
  the password elsewhere (every copy is emptied). As on the Mac
  (copper-browser/Copper#188).

## 0.6.3 — 2026-11-17

Agents picture any part of a tab, in HD.

### Added

- **Screenshots of any part of a tab, in HD.** `browser_take_screenshot`
  takes `selector`, `region`, `padding` and `scale` (1–4) as on the Mac: an
  element comes out whole even when it is taller than the window, a region
  is in CSS pixels (the page's with `fullPage`), and scale 2 or more is the
  page drawn again, not enlarged, for an agent's background tab. `filename`
  may be a folder (`copper-YYYYMMDD-HHMMSS.png`) and its folders are made;
  the answer starts with what was pictured (`Screenshot 520×280 PNG at scale
  2 of #box-b.`). `copper shot` takes `--ref`, `--selector`, `--region
  X,Y,W,H`, `--padding`, `--scale` and `--hd`, and doesn't write again a
  picture Copper saved. The answer's own image stays small for the model:
  scale 1 when an HD picture went to a file, never over 8000 px a side, and
  it says so (`The image here is 240×120 at scale 1; the file has the full
  picture.`). A full page is from the page's top whatever its scroll, at
  1 px per CSS px × scale, up to 20000 px tall. (`copper-mcp`
  `screenshot.rs`, `PageView::capture`, WebKitGTK `capture.rs`.)

## 0.6.2 — 2026-11-10

Sign in with Claude in the shared crates, and picking a saved account on Google's sign-in page fills it in.

### Added

- **Sign in with Claude, in the shared crates.** The Mac's Claude account
  (`ClaudeAccount.swift`, `Claude.swift`) with no toolkit: claude.ai's
  OAuth with PKCE through a loopback listener, the paste-the-code fallback,
  a refresh five minutes before the token runs out (one at a time; a
  refresh turned away signs out) and the tokens in `claude.json` (0600).
  Signed in, the model lane is the account's: the agent pane, Jev's typing
  and Check ask Anthropic's Messages API the way Claude Code does, and
  `copper claude status|signin|paste|signout|cancel` works. Windows draws
  it in Settings › Intelligence; on Linux `copper claude signin` signs in
  for now. (`copper-mcp` `claude`, `copper-shell-core` `claude`,
  `chat/wire.rs`.)

### Fixed

- **Picking an account on Google's sign-in page fills it in.** A sign-in
  that asks for the name first (Google, Microsoft) has no password box on
  its first page, so picking a saved account said "Couldn't find the
  sign-in fields anymore". The name now goes in alone and the list comes
  back on the password page. The Mac has the same gap. (`forms/relay.js`
  `fillName`, `forms/watch.rs`.)

## 0.6.1 — 2026-10-30

The Mac's keys and small touches: fold the column, stop sound, print, full screen, space keys, Recently Closed, the Clear seam, camera choices remembered.

### Added

- **The Mac's and Windows' missing keys.** `Ctrl+S` hides or shows the
  column (for this session; the field stays over the page), `Ctrl+Shift+M`
  stops the sound in the tab, `Ctrl+Shift+U` opens Hidden on This Site,
  `Ctrl+P` prints, `F11` is full screen, `Alt+1`–`Alt+9` jump to a space and
  `Alt+N` makes one, and `Ctrl+Shift+O` opens your Personal canvas, as on
  Windows. Each shows its key in Ctrl+K, and "Switch to …" rows show their
  space's `Alt` digit. (`actions.rs`, `canvas/mod.rs`, `features/curtain.rs`.)
- **Recently Closed in the empty Ctrl+T.** The two tabs closed last, newest
  first; Return brings the first back where it was
  (`copper_shell_core::palette::complete`, `Browser::reopen_closed_at`).
- **"↓ Clear" on the seam (Copper#96).** Hovering the hairline between
  Saved and Today shows a small round button at its end that clears the
  space's loose tabs; at rest it is the plain hairline, same height.
- **Camera and microphone answers are remembered per site**, as on the Mac:
  a site you allowed or refused is not asked again (never in a private
  tab). Settings › Privacy › Permissions › Camera and microphone has
  **Forget choices** (`copper_shell_core::permit`, the same `capture.` keys
  as Copper for Windows).

### Changed

- **`Alt+1`–`Alt+9` pick a space, not a tab** (`Ctrl+1`–`Ctrl+9` still pick
  tabs), and **`Ctrl+Shift+O` is the Personal canvas**: Bookmarks is in
  Ctrl+K, as on the Mac and Windows.
- **Toasts stay as long as they take to read**: 2–6 s by their length (the
  Mac's 1.7–6 s rule, `copper_shell_core::view::toast_time`, in whole
  seconds), instead of always 2 s.

## 0.6.0 — 2026-10-30

Catching up with the Mac: folders in the column, Ctrl+Tab in most-recent order, Archive Today, Settings › Intelligence, two-step codes that fill themselves, Jev's Fast mode, and Clear History that reaches Copper Cloud.

### Added

- **Ctrl+Tab in most-recent order works.** With Settings › Tabs ›
  Ctrl+Tab switches to › "The tab you were on before", Ctrl+Tab goes to
  the tab you used last; keep Ctrl held and each Tab goes one further back,
  and the order only changes when you let go, as on the Mac. Ctrl+Page
  Up/Down still walk the row. (shell-core `recent.rs`, `Shell::switch_tab`,
  `tab_cycle_ended`; `window/mod.rs`, `actions.rs`.)
- **Archive Today after 12h / 24h / 48h / Never** (Settings › Tabs › Tabs
  you leave). Today rows nobody has looked at for that long close
  themselves and wait in Reopen Closed Tab — never the tab on screen, a
  pin, a Saved row or a canvas. Swept at launch, every half hour, and when
  you switch to a space. Same setting as the Mac's, synced by Copper Cloud.
  (shell-core `archive.rs`, `Shell::archive_today`.)
- **Zoom is remembered per site.** Ctrl+= on a site, and its pages open at
  that size from then on; Ctrl+0 forgets it. Kept as the Mac keeps it
  (`zoom.<host>`), never from a private tab. (`Shell::zoom`, `pages.rs`.)
- **Settings › Cloud › Delete history on cloud.** Pick a time range and,
  if you like, one site; Copper asks before deleting it from Copper Cloud
  for every device, as the Mac does. History here stays. The card's words
  and choices are shared (`copper_shell_core::cloud::eraser`), so Copper
  for Windows can draw the same card from them. (`cloud/page.rs`;
  docs/cloud.md.)
- **Settings reopens at the page you were last on** (`settings.page`, the
  Mac's page names; a page Linux doesn't have opens General).
- **Search in Settings.** The search button finds rows by their titles.
- **The command palette offers "Install <addon> <version> for the Agent
  sidebar"** while an addon update waits, as the Mac's does.
- **Folders in the column, as the Mac draws them (GroupsUI).** Saved and
  Today show their folders — yours and the ones synced from the Mac through
  Copper Cloud — as a line with the folder in its colour and its name, its
  tabs stepped in under it, folders inside folders stepped in again. Click a
  folder's line (or press Return) to shut or open it; that stays as you left
  it on this computer. Drag a row into a folder, out of one, across the seam
  or onto the favourites: the line shows where it will land, stepped in when
  it lands in a folder. **Remove from Folder** is on a filed row's menu.
  Renaming or ungrouping a folder is not here yet. (`window/column.rs`,
  `window/tabs.rs`; the flat `window/dropzone.rs` gives way to
  `copper_shell_core::sidedrop`.)
- **Settings › Intelligence (Copper#115, #118).** Between Extensions and
  Agents, as on the Mac: the gateway's API key and address, the model size
  (Haiku, Sonnet, Opus) with the name it asks for, Model names under
  Advanced, **Check** (one small question to Jev and one to the gateway,
  answered in plain words), and the Jev key with **Get a key**
  (console.typesafe.ai). Keys Copper Cloud provides say so and their boxes
  fade. No Claude account sign-in yet, so there is no Use chooser: the API
  key is the lane. Agents › Jev mode's key row now points here with **Add
  key**, and its Advanced holds the **Text model**. Everything is still
  kept in `intelligence.json`. The Check's words live in copper-mcp
  (`intelligence::check`), for Windows to share. (`features/settings/
  intelligence.rs`, `agents/settings.rs`; docs/agents.md.)
- **Jev runs in Fast mode, as on the Mac.** Unless `jevFast` is `false` in
  `intelligence.json`, Jev types the values your goal quotes without asking a
  model, fills a whole form in one go, and the pointer glides only when you
  can see the tab — about twice the actions a minute. `jev_run` and
  `jev_step` take `strategy` (fast, literal, burst, lean, paste, watch, turbo,
  classic, llm) and `model`; `jev_run` takes `json` for a timing trace; and
  `copper run` has `--strategy`, `--model` and `--json-run`. What Jev sees
  (pictures) is not here yet.
- **Two-step codes fill themselves.** Right after you sign in by picking an
  account that has a code (Bitwarden or 1Password) from the list, the code
  page fills itself: once per pick, within ten minutes, only on that
  account's site and only into a box that is clearly a code box. Copper
  never presses the button. Settings › Passwords › **Fill two-step codes**
  turns it off, as on the Mac. (`forms/watch.rs`, `forms/relay.js`.)
- **Settings › Passwords has the Mac's other switches.** **Fill addresses
  and cards** turns the identity and card lists off, and Bitwarden has
  **Auto-lock** (5, 15 or 60 minutes, or Never). Bitwarden and 1Password
  now stay unlocked between launches until you turn it off, as on the Mac.
- **Passwords in and out as CSV.** Settings › Passwords › Import and export
  takes a passwords CSV from Chrome, Firefox, Safari or a password manager
  (**Choose File…**) into the keyring and says what happened, and
  **Export…** writes every keyring password to a CSV readable by you only,
  after a confirmation. (`forms/csv.rs`.)
- **Add and copy saved passwords.** Saved passwords has **Add a password**
  (site, username, password) and a copy button on each row.
- **Jev can sign in and fill cards and addresses.** On a page with a
  password field and an account shared with agents, Jev's controls include
  SIGN_IN; with card or address fields and a shared card or identity,
  AUTOFILL_CARD and AUTOFILL_IDENTITY — as on the Mac. The secret never
  reaches the model. (`forms::mcp::jev_extras`.)
- **`copper intelligence status|sources|refresh|set|reload`.** The model
  keys in the running Copper from the command line, as JSON and never a key;
  `set` writes `intelligence.json`, and `-` reads a value from stdin. On
  Windows too. (docs/agents.md.)
- **Let it back in.** After Stop, the capsule over the page offers **Let it
  back in** for the 30 seconds an agent's calls are refused; pressing it
  accepts them again now, as the Mac's driver card does.
- **`canvas_list` names your invitations.** Canvases you've been invited to
  and haven't answered come back as `invitations` (`{canvas, from}`).
- **Open the Chrome guide.** When tabs or bookmarks come over from Chrome,
  the Bring In summary offers the "Switching from Chrome" canvas, as the
  Mac's move does.

### Changed

- **Addons: an unknown bridge method, or `voice.*` here, answers
  `bad_request`** (`No bridge method "…"`), the Mac's code and words, not
  `unavailable`. Addons still leave their mic out. (docs/addons.md.)

### Fixed

- **Clearing history, or removing a page from History, now reaches Copper
  Cloud.** Docs said it did; only the Mac and Windows did. While history
  syncs, Clear History deletes it on the cloud too and its question says
  so, and a page removed in the History panel goes from the cloud as well.

## 0.5.2 — 2026-10-30

Settings has the Mac's pages, in the Mac's order, and is shorter.

### Changed

- **Settings has the Mac's pages, in the Mac's order (Copper#115–#118).**
  The rail reads General, Tabs, Extensions, Agents, Passwords, Privacy,
  Cloud, About (Spaces and Intelligence take their places if Linux ever has
  them). Appearance is no longer a page: its Light/Dark/System row is on
  General › Copper on this computer, and Left/Top is the first row of a new
  **Layout** group on Tabs, with Tabs show. Addons' page is called
  **Extensions**, and Updates is **About**, whose group is now called
  Updates. Agents is shorter: "The key" is gone — the port and bearer token
  fold under **Advanced** at the foot of the MCP server group, whose
  description is the "Agents act as you" note (and this session's tool
  calls); the two Copy config rows are one **Copy for another agent** row
  with **Copy config** and **Copy stdio config** side by side; and the Jev
  key row shows only while Jev mode is on and the key is missing. Passwords
  › Agent access lists accounts only while sharing everything is off.
  Ctrl+Tab and the agent rows take the Mac's shorter subtitles.
  (`window/settings.rs`, `features/settings/`, `features/updates.rs`,
  `agents/settings.rs`, `forms/settings.rs`; docs/agents.md, docs/addons.md.)
- **Addons' bridge has `copper.voice` (Copper#119).** There is no native
  voice on Linux, so `voice.*` answers "unknown method" and addons hide
  their mic.

## 0.5.1 — 2026-10-29

Copper Cloud: a computer can only overwrite what was changed on it, and a
sync that would unfile or remove many kept tabs asks first.

### Fixed

- **A computer can only overwrite what was changed on it (Copper Cloud
  spaces; incident 2026-10-28, cu-2th).** One device whose state merely
  lacked a filing — a copied session, folders made elsewhere — could win
  the merge against an unchanged server and unfile every tab in a folder on
  every device. Now each change made here to filing and kept tabs is
  recorded as an intent (`copper_cloud::sync::intent`, kept in
  `cloud-sync.json`), and where the base has an entry only an intent lets
  this device's copy through. The first spaces sync after launch or a
  reconnect pulls and applies the server's copy first. A publish or apply
  that would unfile or remove more than 10 kept tabs (or drop a folder that
  holds tabs, going out) is held and asked about — *Sync It* / *Undo Here*,
  or *Accept* / *Keep Mine* — through the shell's own question, so Copper
  for Windows asks too. Every spaces publish and apply is logged
  (`copper_cloud::sync`, now on by default). Same semantics as the Mac.

## 0.5.0 — 2026-10-28

Calendar peek on the Calendar pin, folder-aware dragging, and pins that
sync once per site.

### Added

- **Calendar peek.** Rest the pointer on a Google Calendar pin for half a
  second and a card beside it lists your meetings in the next 12 hours (up
  to four, soonest first), with **Join** for a Meet, Zoom, Teams or Webex
  call; all-day, cancelled and declined events are left out. It reads the
  calendars whose secret iCal addresses you add in Settings › Tabs ›
  Calendar, kept in `calendar.json` (0600) on this computer and never sent
  through Copper Cloud. The reading is the toolkit-free `copper-calendar`
  crate, for the Windows shell to draw too.

### Fixed

- **Dragging a tab in the column, as the Mac does (Copper#113).** Over
  its own place no marker shows, since letting go there moves nothing. With
  no favourites yet, a dragged row opens a *Drop here to pin* square where
  they go, so a row can still be pinned by dragging. The folder-aware drop
  placement Copper for Windows draws (`copper_shell_core::sidedrop`) and
  **Remove from Folder** (`agents::groups::take_out`) live in the shared
  crate; this window does not draw folders yet.
- **Pins sync once per site (Mac: Copper#92, #109–#111).** Pins are keyed
  once, under the first space; a pin for a site already pinned here takes
  that pin's key instead of pinning it again; every spaces merge keeps one
  pin per site (the lowest key); a second pin for a pinned site closes; and
  a pin another device re-keys keeps its page rather than closing and
  reopening.
- **Start-up reads history.json beside the session**, and visits synced
  from other devices write history once a minute instead of on every pull.

## 0.4.1 — 2026-10-19

Company sign-in in Settings › Cloud, and `copper://cloud/join` links that
open it.

### Added

- **Continue with Google in Settings › Cloud.** Paste a sign-in link
  (`copper-cloud://HOST/#sso=google`) where a link code goes: the page shows
  the host and the fingerprint, and a *Continue with …* button named the way
  the instance names its provider. The browser opens; the row becomes a
  spinner, *Finish signing in in your browser…* and **Cancel**. Signed in,
  it is kept exactly like a pairing and sync turns on with the default
  switches through the window's own sync. A self-signed instance with no
  `fp=` gets the same compare-and-trust step as a pairing code. Refusals
  are in words: *Use your @exowatt.com account*, *Nothing came back from the
  browser in 5 minutes — try again*.
- An instance connected with a link code that offers single sign-on shows
  **Continue with Google** above the email and password form; when its admin
  turned password sign-in off (`password_signin: false`), the form waits
  behind **Sign in with a password instead**.
- **`copper://cloud/join?code=…` opens Settings › Cloud** with the code
  filled in — from the command line, from a second `copper` handing it to
  the running one, from `GApplication.Open`, or typed into the address field
  (which offers *Join Copper Cloud — HOST*, never a search). A sign-in link
  starts the sign-in at once. A link for another instance than the one
  Copper is connected to never switches it: the page says *This link is for
  HOST* with Dismiss (and Disconnect and use it…, which asks first); one for
  the instance it is signed in to says *Already signed in to HOST as EMAIL*.
- The palette has **Join Copper Cloud — Link Code, Join Link or SSO
  Sign-In…** while not signed in (Settings has no search on Linux).
- The sign-in and the join-link decisions live in copper-shell-core
  (`cloud::sso`, `cloud::join`), toolkit-free, for the Windows shell to draw
  too.

### Fixed

- Settings › Cloud said *Plain HTTP on this device* for an instance with a
  publicly trusted certificate and no pin; it says *Publicly trusted
  certificate* now.

## 0.4.0 — 2026-10-19

Addons: the Agent sidebar, filled by your Copper Cloud.

### Added

- **Agent sidebar (Ctrl+E).** A pane on the right of the window, full height,
  340–620 px wide (`agent.paneWidth`, as on the Mac). It keeps running when
  hidden. With no addon it says so and points to Settings › Addons.
- **Addons from Copper Cloud.** Copper asks the linked cloud which addon fills
  each slot (`/v1/addons`) at launch, on link or account changes, every six
  hours, on Settings › Updates › Check now and on the cloud's event stream. A
  new addon or version is downloaded, checked against its SHA-256 and staged;
  Settings › Updates and a toast say "Update available — NAME VERSION for the
  Agent sidebar", and **Install** loads it without a relaunch.
- **Settings › Addons** lists installed addons, turns one off on this computer,
  removes one, and checks for updates. It replaces the page that said
  extensions aren't available.
- **`copper-addon://`**: addons run from their verified bundle in a view of
  their own, with a strict content policy, their own storage, no off-origin
  navigation, and the bridge v1 API (`copper.info`, `copper.identity`,
  `copper.settings`, `copper.storage`, `copper.fetch` for the hosts their
  manifest names, `copper.openUrl`, `copper.page.current`,
  `copper.oauth.authorize` in a sign-in window, `copper.ui.close`).
- `COPPER_ADDONS_DEV_DIR` runs an addon folder directly in a test world, and
  `COPPER_SELFTEST=addons` checks the whole path. See
  [docs/addons.md](docs/addons.md).

## 0.3.0 — 2026-10-19

Copper Cloud single sign-on, and Copper as an agent's own browser with no
display.

### Added

- **`copper cloud pair CODE`** pairs this profile with Copper Cloud while
  Copper is not running: it links, signs in, adopts the device id the server
  answers with, and writes `cloud.json` and the sync switches, so the browser
  syncs as soon as it starts. `--sync none|all|tabs,bookmarks,…`,
  `--name NAME`, `--trust FP` and `--json`
  (`{"ok":true,"email","device_id",…}`). It refuses while a Copper window owns
  the profile, and never prints the session token or a key.
- **`copper cloud sso [CODE]`** signs in with your company account in the
  system browser: a loopback redirect on `127.0.0.1` with PKCE (S256) and a
  state check, a 5-minute wait, and plain-words errors (`sso_domain` → "Use
  your @example.com account"). Sync turns on as with pairing.
- **`copper cloud status`** shows the link, the account, this device, the
  sync switches, and where the model keys come from, without a key.
- Copper Cloud **sign-in links** (`copper-cloud://HOST/#sso=google`, `fp=`
  optional) and **deep links** (`copper://cloud/join?code=…`) are recognised
  wherever a code is read. The desktop entry registers
  `x-scheme-handler/copper`.
- **`COPPER_ROUTER_URL`, `COPPER_ROUTER_KEY`, `COPPER_ROUTER_MODEL`** name the
  OpenAI-compatible router for this run, beating both the cloud's and
  `intelligence.json`'s (reported as source `env`). Unset, nothing changes.
- [docs/headless.md](docs/headless.md): Copper with no display (headless
  weston with pixman, a session D-Bus, the WebKit sandbox in containers), the
  `agent.json` schema, pairing before the first start, and the environment.

### Changed

- A link or pairing code **without `fp=`** is now checked against the public
  certificate authorities (Mozilla's list, built in) with the host name, as
  on the Mac and as docs/cloud.md already said. Before, Linux accepted no
  certificate without a pin. A code with `fp=` is still pinned to exactly
  that certificate, and a self-signed server without one is refused with its
  fingerprint shown.
- Pairing (and single sign-on) adopts the device id in the server's answer,
  so a code minted for a particular device signs in as that device.

### Not yet

- Settings › Cloud has no *Continue with Google* button yet, and opening a
  `copper://cloud/join` link does not open Settings › Cloud yet; use
  `copper cloud sso` and `copper cloud pair`.

## 0.2.0 — 2026-10-16

Big canvases are fast, agents can read them a page at a time, and tabs are
easier to keep: on-screen-only canvas drawing, paged `canvas_read`, Ctrl+T
sections (Open Tabs, History, Search), and Arc-style Saved tabs.

## 0.1.1 — 2026-10-13

The installer refreshes apt package lists on fresh machines.

## 0.1.0 — 2026-10-13

First Linux release.

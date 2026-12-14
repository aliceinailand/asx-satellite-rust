# Alison Scorpion Satellite — feature inventory for Brave.ai

**Product:** Alison Scorpion Satellite (`asx-satellite`)  
**Stack:** Rust + GTK4 + libadwaita + WebKitGTK (2-process model)  
**Face version:** 0.8.45 (2026-12-02)  
**Repo:** `aliceinailand/asx-satellite` · binary `~/.local/bin/asx-satellite`

Vocabulary: **Container** = Form/workspace (was Space). **Construct** = FactSheet-bound default container. **Satellite** = the browser face.

---

## Architecture (why it stays fast)

- WebKitGTK: ~1 UI process + 1 WebKit process shared across tabs (not Chromium’s per-tab process zoo).
- ASX features live in that same UI/renderer process — Settings pages, TTS, pins, panels do **not** spawn new OS processes.
- LLM chat (Ctrl+E) talks to local Ollama / OpenAI-compat via `agents.json` → `intelligence.json`; MCP tools on `:4123` are in-process.

---

## A. Settings › Features toggles

### Core
| Feature | What it does |
|---|---|
| **Crash Recovery** | Periodic `working-session.json`; toast only if live tabs don’t already cover the crash snapshot (0.8.42). |
| Auto-save interval | How often crash snapshots write. |
| **On restore load** | Active / Adjacent / All / First N when Startup Hibernation is on (0.8.45). |

### Tabs
| Feature | What it does |
|---|---|
| **Notes (Tab + Container)** | Per-tab notes + per-container notes (side panels; strip icons). |
| **Star System** | Bookmarks / starred URLs side panel (Reading List merged in). |
| **Search All Tabs** | Ctrl+Shift+F — search titles/URLs across open tabs (local; skips Incognito). |
| **Startup Hibernation** | Background tabs sleep on restore (RAM); click wakes. |
| **New Tab Page** | Cosmic clock + session list new-tab. |
| **Vimium Keys** | Alt+J/K/T/X/U navigation (Alt so pages keep typing). |

### Containers
| Feature | What it does |
|---|---|
| **Remember Containers** | Persist tabs/containers across launches (default on). Off → empty start; Crash Recovery toast still available (0.8.45). |
| **Saved Containers** | Per-container autosave to `sessions/{id}.json`; Open Container palette. |
| **Find in Container** | Find text across tabs in the current container. |
| **Local Session Stats** | Visit/dwell stats for the session. |
| **Speculative Warm-Up** | visit_stats + DIY DNS warm-up for frequent hosts. |

### Page
| Feature | What it does |
|---|---|
| **View Source** | View page / tab source (context menu; Inspect at bottom). |
| **Download Tab** | Export tab as HTML / MD / TXT. |
| **Page Tools** | Page utility menu surface. |
| **Screenshot** | Full screen or area → PNG/JPG/PDF (Ctrl+Shift+P). |
| **Dark Reader** | Page dark CSS (Ctrl+Alt+D / global). |
| **Website Properties** | Site info / properties panel. |

### Privacy
| Feature | What it does |
|---|---|
| **Incognito** | Private containers / tabs (don’t record). |
| **Clear Tracking URLs** | Strip tracking params from URLs (ClearURLs-class). |
| **VPN (WARP / Proton / GuardWire)** | Per-container SOCKS VPN; WARP default `127.0.0.1:40000`; Ctrl+Alt+V. |
| **Activity Log** | Local activity side panel. |
| **Alerts** | Activity-driven alerts. |
| **Blocks** | Stub / early hard-block surface. |
| **Per-Site Data** | Per-site data controls. |

### Research
| Feature | What it does |
|---|---|
| **Summarize** | Page/site summary side panel (toggleable; Leo-class deferred parts). |
| **Deep Thought Brief** | Ctrl+Shift+B — multi-tab deterministic brief (form 42; no LLM required). |
| **Reason** | Reason over SearchPack / evidence pack. |
| **Reason LLM** | Optional LLM lane for Reason (default off-ish). |

---

## B. Chrome / workspace (always-on product surface)

| Feature | What it does |
|---|---|
| **Containers** | Multiple named workspaces; rename; default name **Construct**. |
| **Tab groups** | Establish / ungroup / indent groups. |
| **Pin (active tab)** | Strip control left of Star; Copper favourites pin. |
| **Star strip** | Favourites squares along top. |
| **Tab Note / Container Note** | Side panels; second click toggles closed. |
| **Notifications panel** | Quiet status (replaces noisy toasts where possible). |
| **Construct panel** | FactSheet / sitemap / artifacts side panel (`present_keyed` toggle). |
| **History / Bookmarks / Downloads** | Copper panels. |
| **Search All Tabs panel** | See Features. |
| **Side-panel toggle** | Same icon/shortcut closes if already open. |
| **Cross-window tab move** | DnD + D-Bus + Move to window…. |
| **Window drag** | Drag Cosmic whitespace to move window. |
| **Connectivity scorpion** | Foot indicator green/red/orange (+ VPN lock). |
| **Foot container name** | Active container name next to scorpion. |
| **Splash** | ASX Satellite splash + real init progress. |
| **Restart** | Sole relaunch control (no Open in System Browser). |
| **Single instance** | One Satellite window / process policy. |
| **Settings A–Z** | Preferences pages sorted alphabetically by title. |
| **Context menu order** | ASX tools above; Inspect Element + View Source at bottom. |
| **Define / Search** | Selection context actions. |
| **Hide on This Site (Curtain)** | Hide page elements; restore later. |
| **Reading Mode** | Article extract dialog (Ctrl+Alt+R). |
| **Hard reload / inspector picker** | Dev reload + element picker hooks. |
| **Shield / ad-block hooks** | Copper shield lane (uBlock-class parity still open). |
| **Updates check** | Settings updates surface. |
| **Crash report Submit** | Opt-in scrubbed crash submit (no Copy in that UI). |
| **WAF toast** | Soft WAF notice path (toast later quieted). |
| **Privacy Net** | External-data / RDAP / sitemap / robots / referrer prefs. |
| **Domain info** | Domain registration-ish helpers when allowed. |
| **Selection menu** | Extra selection actions. |
| **Links helpers** | Link utility actions. |
| **Voice** | Voice-related hooks (alongside TTS). |
| **Workspace strip** | Group / Notes / Search / Construct / Save for Later / Incognito icons. |
| **Complexity · Auto menu** | Lane stubs (heuristic + bridge not fully wired). |
| **Cosmic about:blank** | Dark Cosmic fill on blank tabs. |
| **Brave Search default** | Default search + custom URL in General. |

---

## C. Read to Me / Accessibility

| Feature | What it does |
|---|---|
| **Read to Me (TTS)** | Piper → espeak-ng → spd-say; selection overrides; else full visible page; lazy ~2k sentence chunks; Cori en_GB default; speed 0.5–2× (default 1.25×). |
| **Aa Accessibility** | Tier-1 matrix: text size/zoom/font/spacing, high contrast, force dark, reduce motion, CVD filters, large cursor, caret browsing, force ARIA, announce tabs, block autoplay; Settings › Accessibility + Ctrl+Shift+A. |
| **Aa + speaker on foot** | Left of New Container when tabs Left/Right. |

---

## D. Media / YouTube / files

| Feature | What it does |
|---|---|
| **YouTube Shorts autoplay** | Allow autoplay on YouTube; Shorts force-play workaround on WebKit &lt; 2.54. |
| **Media skip strip** | Back 5s / Skip to end / Next Short on active `<video>`. |
| **File drop into pages** | GTK DropTarget → Rust → `__asxFileDrop` (WebKitGTK CVE-2025-13947 emptied `dataTransfer.files`). Cap 50 MB. |

---

## E. Agent / LLM / MCP

| Feature | What it does |
|---|---|
| **Alison Scorpion chat (Ctrl+E)** | Native sidebar agent; tools via in-process MCP. |
| **Multi-agent registry** | `~/.config/copper/agents.json`; Settings › Agents › Models; syncs into `intelligence.json`; fallback if default unreachable. |
| **Intelligence** | Gateway URL / model / key (overlaid by registry default). |
| **MCP server :4123** | Let agents drive this window; bearer token; Brave Search API key; Jev mode. |
| **Jev** | Timed click/type loop tools when enabled + key. |
| **SearchPack** | Structured search hit pack → Reason/Deep Thought. |
| **Passwords / forms** | Autofill / BotPass-class forms settings. |
| **Cloud** | Cloud account / sync settings page (when used). |

---

## F. Sessions / recovery

| Feature | What it does |
|---|---|
| **Copper `session.json`** | Always remembers tabs/containers across launches. |
| **Per-container autosave** | Silent Form snapshots; discard deletes file. |
| **Open Container** | Ctrl+Shift+O — New Window / Open Here / Append. |
| **`--asx-session`** | Restore a session JSON into a new container (hibernated bg). |
| **Crash Recovery toast gate** | No redundant Restore when tabs already live. |

---

## G. Not done / parked (honest gaps)

- Hibernation **reap** (kill WebView) — only sleep/throttle today  
- Lazy-load UserScript stub only  
- Complexity Auto heuristic + ASX bridge handoff  
- Full uBlock-class blocking parity  
- Summarize Leo-class polish; karaoke/stream TTS  
- Shorts ended/loop state machine  
- Evidence ledger / case files / pattern graph / scheduled watchers  
- Hibernation **reap** still sleep/throttle only (On restore load is wake policy, not reap)

---

## Paste tip for Brave

Use this as the **current product surface** when sketching the next feature. Prefer mapping onto existing GTK/Copper mechanisms (panels, `present_keyed`, FEATURE_* toggles, `agents.json`) rather than inventing parallel stores. Face is **0.8.45**; one repo, one build, push when the slice lands.

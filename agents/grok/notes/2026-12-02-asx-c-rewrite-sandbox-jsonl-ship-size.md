# ASX Satellite — sandbox, JSONL, process model, Cite-hide, Memory Monitor, C rewrite, ship-size moat

**Date:** 2026-12-02  
**Kind:** research (no code changes in this goal)  
**Host measurements:** Alison Scorpion Satellite **0.8.44**, WebKitGTK **2.52.6**, binary `~/.local/bin/asx-satellite`

---

## 0. Measured facts (do not reuse conversation estimates)

| Metric | Value |
|---|---|
| Unstripped ELF | **56,160,680 bytes (~53.6 MiB / ~54 MB)** |
| Same binary after `strip` | **42,988,768 bytes (~41.0 MiB)** |
| Face version | `Alison Scorpion Satellite 0.8.44` |
| WebKitGTK host | `libwebkitgtk-6.0-4` **2.52.6** |
| Rust LOC `crates/**/*.rs` | **165,899** across 419 files |
| Of which `copper-app` | **54,998** |
| Next largest crates | copper-shell-core 28,094; copper-mcp 17,022; copper-cloud 16,599; copper-core 13,393; copper-engine-webkitgtk 7,105 |

**Correction:** Pasted analysis used “~15–25K LOC” and “2–4 hour LLM conversion.” The live tree is **~166K LOC**. Even copper-app alone is ~55K. LLM conversion time must be scaled to that, not the 15–25K figure.

---

## 1. What is a “sandbox”? Can it speed up the browser?

### Definition
A **sandbox** is a **security boundary**, not a performance feature. On Linux Chromium it is layered:

1. **Semantics / privilege layer** — setuid / namespaces / user-namespace isolation so a renderer cannot open arbitrary files, devices, or spawn freely.
2. **Attack-surface reduction** — **seccomp-bpf** filters syscalls so even a compromised renderer talks to a reduced kernel surface; privileged work goes back to the browser process over IPC.

Primary docs: Chromium `docs/linux/sandboxing.md` (Brave/Chromium tree mirrors the same model): layered setuid + seccomp-bpf; `--no-sandbox` disables for testing.

### Cost
Sandboxing adds process isolation, IPC for privileged ops, and filter setup. Public Chromium engineering discussion treats that as **overhead** (memory + some latency), paid for **containment**: a renderer exploit should not own the user’s session. It does **not** make page load or UI faster.

### ASX Satellite on this host (important correction)
Past analysis claimed WebKitGTK WebProcesses run with “normal user privileges” and “no sandbox.” **On this Ubuntu 24.04 + WebKitGTK 2.52.6 install that is false for the live process tree.**

Live `asx-satellite` (PID 712467) children include:

- `WebKitNetworkProcess`
- Many `WebKitWebProcess` instances
- Each WebProcess launched under **`bwrap` (bubblewrap)** + `xdg-dbus-proxy`

So modern WebKitGTK here uses **bubblewrap sandboxes** around WebProcesses. That is lighter than Chromium’s full seccomp + multi-layer renderer sandbox stack, but it is still a security boundary with some cost. Do **not** market Satellite as “unsandboxed = faster”; market it as **fewer / lighter processes than Chromium**, with system WebKitGTK’s own sandbox.

**Bottom line:** Do not add a Chromium-style seccomp sandbox to “speed up” Satellite. Sandbox ≠ speed. Speed vs Brave comes from process count and engine weight, not from copying Chromium’s sandbox.

---

## 2. JSONL vs JSON for LLM / Grok delivery

**Prefer JSONL** for feeding a codebase (or any large record stream) to an LLM.

| Property | JSON array of files | JSONL (one object per line) |
|---|---|---|
| Parse memory | O(n) whole document | O(1) per line |
| Time to first record | After full parse | Immediate |
| Append | Rewrite whole file | Append one line |
| Corruption | One bad byte can kill the file | Skip bad line |
| Parallel / shard | Awkward | Split on `\n` |
| ML ecosystem | Common for configs/APIs | Standard for training/batch (OpenAI, HF, BigQuery-style streams) |

Sources: NDJSON advantages (ndjson.com); JSON vs JSONL streaming benchmarks (e.g. braindetox JSON Lines vs `json.load`; Medium/ZeroEntropy JSONL guides). Demo-scale numbers often show ~10–100× lower peak RSS for line readers vs full-array parse.

**Use JSON for:** single configs, one API payload, small pretty-printed docs.  
**Use JSONL for:** repo dumps (`{"file","content"}` per line), logs, conversion pipelines, append-only exports.

---

## 3. WebKitGTK process model on 2.52.x (not “2 processes total”)

### API / docs
- `WEBKIT_PROCESS_MODEL_SHARED_SECONDARY_PROCESS` — **Deprecated 2.26**; using it has **no effect** for security reasons.
- Default / remaining model: **`WEBKIT_PROCESS_MODEL_MULTIPLE_SECONDARY_PROCESSES`** — **one process per `WebKitWebView` most of the time**, with limited sharing when views interact.
- Whole `WebKitProcessModel` enum later marked deprecated in newer API docs (2.40+), but the **behavior on 2.52 remains multi-WebProcess**.

Sources:

- https://webkitgtk.org/reference/webkit2gtk/2.38.6/enum.ProcessModel.html  
- https://webkitgtk.org/reference/webkit2gtk/stable/enum.ProcessModel.html  
- https://bugs.webkit.org/show_bug.cgi?id=193749  
- GNOME distributor-list note on 2.26 / PSON (Process Swap On Navigation): shared model treated as security risk.

### Live corroboration (this host, Satellite running)
Observed under main PID 712467:

| Role | Count (this session) | Notes |
|---|---|---|
| UI (`asx-satellite`) | 1 | VmRSS ≈ **390–400 MB** (heavy session, not a 5-tab idle) |
| `WebKitNetworkProcess` | 1 | VmRSS ≈ **125 MB** |
| `WebKitWebProcess` | **Many** (dozens of tabs / views) | One WebProcess per WebView class; large RSS on media-heavy tabs |
| `bwrap` wrappers | One (or more) per WebProcess | Confirms sandbox launch path |

**Correct model for Memory Monitor / marketing:** **1 UI + N WebProcesses + 1 NetworkProcess** (+ bwrap helpers), i.e. **1+N+1**, not “2 total.”

With **5 tabs**, expect roughly **7** browser-related processes (1+5+1), still far fewer than Brave/Chrome’s **15–20+** at similar tab counts — but **not** Surf-era shared-single-WebProcess.

Evidence saved: `{SCRATCH}/live-process-rss.txt`.

---

## 4. Exact conditions for hiding “Cite this page”

**Product rule:** hide the menu item / toolbar control entirely when there is nothing citable. Do not grey it out with “no results.”

### Hard hides (no JS required) — hide if **any** is true

| Condition | Reason |
|---|---|
| URI starts with `about:` | No page |
| URI starts with `data:` | No durable source URL |
| URI starts with `chrome-extension:` / internal ASX schemes | Not a citeable web document |
| URI starts with `file:` | Prefer findex / local evidence path, not DOM cite |
| Content-Type / viewer is PDF | Cite via PDF/findex path, not HTML DOM |
| `document.readyState !== "complete"` | Re-check on load-finished; hide while incomplete |

### DOM gates (JS) — show only if **all** pass

1. `document.body.innerText.trim().length >= 100`  
2. `document.title` length > 5  
3. At least one of: author meta (`author` / `citation_author` / `article:author` / `[rel=author]`), `h1`, or a date signal (`time` / citation/publication date metas)

Equivalent: **title AND (author OR h1 OR date)** plus enough body text.

### Same “hide when empty” family

| Action | Hide / soft-fail when |
|---|---|
| View Source | `outerHTML.length < 200` → panel message, not blank tab |
| Download Tab | `innerText.length < 50` |
| Summarize | `innerText.length < 200` → toast, no panel |
| Deep Thought Brief | disable if fewer than 2 tabs with `innerText.length > 100` |

**Status:** Cite menu itself is **not shipped** yet; this is the lock for when it is built. (Deep Thought already has a “no tabs to cite” style message in compose.)

---

## 5. How to implement Memory Monitor (design only — not built in this goal)

### Architecture input
- Per-tab memory is **exact-ish via WebProcess PID**, not “WebKit RSS / tab_count.”
- Tree already has the hard part in **`asx_session_stats.rs`**: `read_vm_rss_kb`, WebKitWebProcess descendant scan (`comm` truncated to `WebKitWebProces`), and **PID set-diff attribution** to tabs. Reuse that; do not add `sysinfo`.

### v1 panel (Ctrl+Shift+M / toolbar gauge)

1. **Data (2s refresh while panel open; cancel on close)**  
   - UI: `/proc/self/status` VmRSS  
   - Network: `/proc/<pid>/status` for `WebKitNetworkProcess` child  
   - Web: existing attributed PIDs + any unattributed WebProcesses as `Web #n`  
   - System: `/proc/meminfo` MemTotal / MemAvailable / Swap*

2. **UI**  
   - Side panel (second-click toggle, same as other `register_panel` surfaces)  
   - Rows: UI | Web (tab title or Web #n) | Network | TOTAL | SYSTEM | SWAP  
   - Numbers only; green / yellow / red thresholds as product wants  
   - Label honestly: “RSS”; note shared libraries mean sum ≠ exclusive RAM

3. **Do not**  
   - Spawn a monitor daemon  
   - Add CPU% in v1  
   - Add kill-tab buttons in v1  
   - Claim Chromium Task Manager parity

4. **Settings**  
   - Features toggle “Memory Monitor” default on  

**Non-goal reminder:** this goal does **not** implement the panel; next Rust ship can.

---

## 6. Finish Rust then convert to C? Or switch now?

### Alice’s constraint (accepted)
Remaining Rust surface is mainly **backend options, MCP/audit features, and reviewing toggles already built** — not a greenfield frontend. New repo for C would be **`asx-satellite-c`**.

### Recommendation: **Finish Rust to a tagged 0.9 / 1.0 reference → then convert**

| Reason | Detail |
|---|---|
| Spec | Working Rust tree is the behavior oracle for every feature |
| Scope honesty | **~166K LOC** crates; conversion is multi-session LLM + compile-fix, not a nap |
| Safety net | Keep Rust binary as fallback while C matures |
| Remaining work | Options / MCP / audit / toggle review is cheaper and safer in Rust first |
| New repo | `asx-satellite-c` stays clean; Rust remains `asx-satellite` reference |

### Risks if convert now
- Half-finished Settings/MCP semantics get frozen wrong in C  
- Memory-safety bugs in tab/container graphs (use-after-free) with no type checker  
- MCP HTTP stack rewrite (tokio/axum → libmicrohttpd / GSocket) is not 1:1 mechanical  
- GTK/WebKit signal/`user_data` lifetime bugs dominate debug time  

### Can all features port?
**Yes in principle.** gtk4-rs / webkit6-rs / libadwaita are FFI over the same C APIs. Piper is already a subprocess. File/JSON/SQLite/HTTP map to GLib / json-glib / sqlite3 / libcurl. Nothing requires Rust-only runtime features for the product surface.

**Hardest ports:** MCP async server, dense signal graphs in copper-app chrome, anything that leaned on Rust ownership to avoid GTK ref bugs.

### LLM time (corrected)
| Scope | Pasted claim | Measured | Realistic LLM framing |
|---|---|---|---|
| “Whole browser” | 15–25K LOC, 2–4 h | **~166K LOC** | **Many sessions / days to weeks** of generate→compile→fix, not one overnight |
| copper-app–centric shell | — | ~55K | Still multi-day with fix cycles |
| Marketing “1–3 days” | Optimistic for thin shell | — | Only plausible for a **narrowed** module set after Rust is feature-complete and frozen |

Do **not** promise 2–4 hours for the full monorepo.

### Language matrix (disk vs RAM honesty)

| Language | Stripped shell ballpark | 5-tab RAM | GTK/WebKit bindings | Verdict |
|---|---|---|---|---|
| Rust (now) | ~41 MiB stripped measured | Dominated by WebProcesses | Good | Keep as reference / current ship |
| C | ~2–5 MB plausible for thin shell | ~same engine RAM (−tens of MB shell) | Native | Best **marketing .deb** target after Rust freeze |
| C++ | Slightly larger than C | Similar | Native / gtkmm optional | Viable, less “10 MB” punch |
| Go | Larger (runtime + cgo) | Worse/noisy | Poor official GTK4 | Skip |
| Java / Graal | Large native image | Worse | Poor | Skip |

**Speed vs Brave** is already mostly **architecture** (WebKitGTK 1+N+1 vs Chromium 15–20 processes). C vs Rust shell is a **disk / marketing / contributor-onboarding** win (~tens of MB RAM), not a rewrite that makes WebKit paint faster.

---

## 7. Ship-size story (ELF vs install footprint)

### What “54 MB” / “~10 MB C” means

| Layer | Approx on this host | In “10 MB AI browser” pitch? |
|---|---|---|
| Satellite ELF unstripped | **~54 MB** | No — that is current Rust |
| Satellite ELF stripped | **~41 MB** | Still Rust |
| Hypothetical C stripped | **~3–5 MB** (estimate) | Yes — marketing binary |
| Hypothetical C `.deb` | **~8–15 MB** (estimate) | Yes — marketing package |
| `libwebkitgtk-6.0-4` | **~90 MB** installed | **No — system shared lib** |
| GTK4 + Adwaita + secret | **~15 MB** | Shared |
| GStreamer Recommends (libav/bad/good/gl/pipewire) | **~20 MB** | Needed for YouTube/audio |
| espeak-ng + hunspell-en-us | **~2 MB** | TTS/spell Recommends |
| speech-dispatcher (Suggests) | **~28 MB** | Optional spd-say |
| Cloudflare WARP (optional) | **~216 MB** | Optional VPN |
| Proton VPN GTK app | **~1+ MB** + deps | Optional VPN |
| Piper + voices (user-local) | **~325 MB** | Optional neural TTS |

**Rule for copy:** “10 MB browser” = **our package/binary**, dynamically linked against system WebKitGTK — same honesty Surf/Epiphany use. Always footnote: video needs GStreamer Recommends; WARP/Piper are optional external installs.

Source of apt lists: `packaging/deb.toml` Depends / Recommends / Suggests (already inventoried in-session).

### LTO / strip without language change
Measured strip alone: **54 → 41 MiB**. Further `lto = "fat"` + `codegen-units = 1` may shave more without a rewrite. Do that on Rust **before** treating C as mandatory for “ship size.”

---

## 8. Moat claim vs lightweight-browser landscape

**Claim under test:** “No other browser combines full JS + AI + TTS + VPN + containers + ~50 features under ~~10 MB.”

### Comparison table (package class from Ubuntu apt-cache / dpkg / vendor download pages)

| Browser | Engine | Package / binary size class | Full JS modern web | AI agent / MCP | Offline TTS | VPN in-app | Containers / workspaces | Notes |
|---|---|---|---|---|---|---|---|---|
| **asx-satellite Rust** | WebKitGTK | ELF ~41–54 MB (+ system WebKit) | Yes | Yes (local) | Yes (Piper/espeak) | WARP/Proton/GuardWire | Yes | Current ship |
| **asx-satellite C (unreleased)** | WebKitGTK | Target ~8–15 MB `.deb` | Yes (same engine) | Planned port | Planned port | Planned port | Planned port | Marketing pitch |
| Surf | WebKitGTK | **~111 KiB** | Yes | No | No | No | No | Glue only |
| GNOME Web (Epiphany) | WebKitGTK | **~2.1 MiB** pkg | Yes | No | Limited / system | No | No | System WebKit |
| Dillo | Custom | **~1.4 MiB** | **No JS** | No | No | No | No | Different class |
| NetSurf | Own engine | **~5.5 MiB** | Weak / limited | No | No | No | No | Limited JS |
| Lynx | Text | **~2 MiB** | No GUI JS apps | No | No | No | No | Text only |
| Falkon | QtWebEngine | **~13 MiB** pkg (+ Chromium stack) | Yes | No | No | No | Profiles ≠ ASX | QtWebEngine |
| qutebrowser | QtWebEngine | **~5 MiB** pkg (+ engine) | Yes | No | No | No | No | Userscripts |
| **Midori (Astian)** | **Gecko (Floorp/Firefox fork)** | **Linux ~72 MB marketing / ~95.8 MB OBS tar.xz / ~107 MB openmamba installed; Android ~210–260 MB** | Yes | **No** shipping AI-agent/MCP (features page: AdBlock, Sync, VPN, Workspaces, profiles — no agent) | **No** Piper-class TTS | **Yes — MidoriVPN** | **Yes — Workspaces** | Closest VPN+workspaces peer; **Gecko-class size**, not &lt;10 MB. Ubuntu snap `midori` = old kalikiana WebKitGTK v8 (2019) — different product. |
| **Wis (named Tauri AI+Tor)** | — | **Not found as shipping product** | — | — | — | — | — | Pasted competitor claim unverified. |
| **Tauri-class nearest proxies** | OS webview / WebKitGTK | CNTRL, agent-browser (AI, early); VoidBrowser ~6 MB (privacy, no AI/Tor); ShiftBrowser (AI+workspaces+MCP, size unverified) | Varies | Partial (CNTRL / agent-browser / ShiftBrowser) | No | Tor only if claimed; none match WARP/Proton/GuardWire set | ShiftBrowser workspaces | None verified as **AI + TTS + multi-VPN + containers + 50 features under 10 MB** |
| Brave (installed here) | Chromium | **~491 MiB** installed-size | Yes | Leo (cloud) | Limited | Brave VPN product | Workspaces ≠ ASX | Full extensions |

**Midori sources (2026-12-02):** [astian.org/download](https://astian.org/midori-browser/download) (Linux **72 MB**); OBS `midori-11.9.1.linux-x86_64.tar.xz` **95.8 MB**; openmamba installed **106.87 MB**; [features](https://astian.org/midori-browser/features/) MidoriVPN + Workspaces; FAQ: Gecko-based; AUR: Floorp/Firefox fork. Evidence: `evidence/midori-wis-research.txt`.

**Wis / Tauri sources:** web search found **no** shipping “Wis” browser matching Tauri+AI+Tor ~50 MB. Proxies: [CNTRL](https://github.com/Omnikon-Org/CNTRL), [agent-browser](https://github.com/AIAnytime/agent-browser), VoidBrowser (~6 MB privacy), ShiftBrowser (Tauri+WebKitGTK+AI+MCP). Evidence file same path.

Landscape sources also: Ubuntu `apt-cache show` on this host; WebKitGTK shared-library model (Surf/Epiphany small because engine is system-wide).

### Verdict on the moat claim: **hold-with-caveats**

- **Holds** for the *intended* intersection: **modern JS WebKit browser + verification/AI habitat + TTS + multi-provider VPN + ASX containers + large compiled-in feature set**, at a **small own-package** size — **once the C `.deb` exists**. No shipping peer in the table matches that full intersection today.
- **Midori** is the strongest **VPN + Workspaces** peer, but it is a **Gecko/Floorp** browser at **~72–107 MB** Linux package class with **no shipping AI-agent/MCP and no Piper-class TTS** — outside the &lt;10 MB + AI + TTS intersection.
- **Wis** as a named Tauri AI+Tor competitor is **not a verified shipping product**; Tauri proxies exist but do not close the full intersection under 10 MB.
- **Caveats (must say out loud):**  
  1. C ~10 MB package is **unreleased**.  
  2. “10 MB” excludes **system WebKitGTK + GStreamer + optional WARP/Piper**.  
  3. “50 features” is ASX’s compiled-in module count, not Chrome Web Store parity.  
  4. Surf/Epiphany are **smaller packages** with full JS but **without** the AI/TTS/VPN/container product surface.  
  5. Dillo/NetSurf/Lynx are smaller but **fail modern JS**, so they are not the same product class.  
  6. Midori proves VPN+workspaces can ship elsewhere — at **Gecko size**, not the 10 MB pitch.

**Do not** state the moat as a shipped fact for today’s Rust 54 MB binary. State it as the **C packaging pitch** after Rust freeze.

---

## 9. Speed on 2–4 GB / ~1.1 GHz (vs Brave)

| | Brave ~5 tabs | Satellite Rust ~5 tabs | Satellite C ~5 tabs |
|---|---|---|---|
| Processes | ~15–20 | ~7 (1+5+1) + bwrap helpers | Same process model |
| RAM order | ~1.2–1.8 GB class | ~200–400 MB class (engine-dominated) | ~same − shell tens of MB |
| Swap on 4 GB | Likely pressure | Usually comfortable | Comfortable |
| Swap on 2 GB | Severe | Tight but workable if tabs few | Slightly better shell only |
| Paint/JS | Chromium | WebKitGTK | Same WebKitGTK |

**Felt speed** on a slow CPU is mostly **fewer context switches + less RAM → less swap**, not C vs Rust. C is the **USB / Pi / “10 MB download”** story.

---

## 10. Marketing / SEO (disk as first-class metric)

Treat **package size** as the pitch even when RAM delta vs C is small:

- “AI research browser whose **own package** is ~10 MB” (footnote system WebKit).  
- Keywords: lightweight Linux browser, browser for low RAM, browser for 2GB RAM, WebKitGTK browser, 10MB browser.  
- Distribution: USB next to a distro ISO, Lubuntu/Xubuntu recommendation list, Pi-class demos.  
- Credibility anchor: verification-first ASX architecture (deterministic before probabilistic) — browser as habitat UI, not “another Chromium skin.”

---

## 11. Explicit sequence recommendation

1. **Stay on Rust** in `asx-satellite`.  
2. Finish remaining surface: Settings/options review, MCP/audit, toggles; optional Memory Monitor / Cite / data-saver / “do not remember” as Rust ships.  
3. **Strip + LTO** on release profile; publish honest size (ELF + Depends/Recommends + optional WARP/Piper).  
4. Tag **0.9 / 1.0** Rust reference.  
5. Create **`asx-satellite-c`**; feed frozen tree as **JSONL**; convert module-by-module; compile-fix for **days–weeks**, not hours.  
6. Market the **C `.deb`** as the small package; keep Rust as reference/safety net.

---

## 12. Sources (primary / measured)

- WebKitGTK ProcessModel API: webkitgtk.org reference (2.38.6 + stable); bugs.webkit.org 193749; GNOME distributor-list 2019-10 on 2.26 process model.  
- Chromium Linux sandboxing.md (seccomp-bpf + setuid layers).  
- JSONL: ndjson.com advantages; streaming JSON vs JSONL memory demos.  
- Live host: `stat`/`strip` on `~/.local/bin/asx-satellite`; `find crates -name '*.rs' | xargs wc -l`; `ps`/`/proc` under running Satellite; `apt-cache show` / `dpkg-query` for browser packages and deps.  
- Packaging: `alisonscorpion/external-tools/asx-satellite/packaging/deb.toml`.  
- Existing VmRSS helpers: `crates/copper-app/src/features/asx_session_stats.rs`.

---

## Deviations from pasted chat analysis

- Rejected “2 processes total” and “no sandbox” for this host (live 1+N+1 + bwrap).  
- Rejected 15–25K LOC / 2–4 h full conversion (measured ~166K LOC).  
- Rejected presenting ~10 MB as whole-stack install size.  
- Moat = **hold-with-caveats**, not unconditional shipped fact.

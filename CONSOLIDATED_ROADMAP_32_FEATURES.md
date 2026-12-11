# ASX Satellite Consolidated Roadmap: 32 Features

**Date:** 2026-12-10  
**Version:** 0.8.45  
**Binary:** 23 MB (optimized)  
**Branch:** shell-polish  
**Status:** Tracking feature parity across Brave/Copilot consultation notes

---

## Overview

This document consolidates the 32-feature roadmap derived from:
- Brave AI browsing consultation (5 sessions)
- Copilot Open WebUI workspace sketches
- Current feature inventory (asx-satellite vs. asx-satellite-rust Phase 1)
- Phase H.4 (Gates & Ledger) infrastructure
- Phase I.1 (Multi-user, Containers)

**Current Status:** 26/32 shipped, 6 in design/discussion

---

## Shipped Features (26)

### Core Browser (7)
1. ✅ **Tab Management** — Create, close, reorder, pin, group tabs
2. ✅ **Session Persistence** — Save/load/merge/import/export named sessions
3. ✅ **One-field Search** — Address bar + search hybrid (Ctrl+K to focus)
4. ✅ **Spaces/Containers** — Tab grouping by container with rename + notes
5. ✅ **Saved Tabs** — Sleep/wake (session freeze/restore)
6. ✅ **Private Tabs** — Ctrl+Shift+N incognito mode
7. ✅ **Keyboard Navigation** — Vimium-like (Alt+J/K/T/X/U, Ctrl+K, etc.)

### Media & Playback (5)
8. ✅ **YouTube Shorts Autoplay** — WebsitePolicies (auto-play for Shorts)
9. ✅ **YouTube Shorts Hardening** — WebKitGTK 2.52 workaround (smooth playback)
10. ✅ **Media Control Strip** — Back 5s, Skip end, Next Short buttons
11. ✅ **Audio Cleanup** — Phase 1 audio fix on tab close (memory leak prevention)
12. ✅ **Read to Me (TTS)** — Piper TTS with voice picker, speed control (1.25×)

### Search & Discovery (4)
13. ✅ **Brave Search API** — Default search engine integration
14. ✅ **Selection Search** — Cmd+Shift+F pattern → Construct pack
15. ✅ **Search All Tabs** — Ctrl+Shift+F side panel (local-only, skip private)
16. ✅ **Find in Page** — Ctrl+F with highlighting

### Containers/Constructs (3)
17. ✅ **Container Creation** — + button, rename, attach notes
18. ✅ **Tab Organization** — Drag into containers, Construct packs
19. ✅ **Tab Notes** — Read-only note on top strip with unique icon

### Agents & AI (3)
20. ✅ **Alison Scorpion Sidebar** — Native chat integration
21. ✅ **MCP Server** — HTTP /mcp endpoint (port 4123)
22. ✅ **Multi-Agent Registry** — ~/.config/copper/agents.json (Ollama qwen3:8b default)

### Accessibility (2)
23. ✅ **Zoom Controls** — Ctrl+=, Ctrl+-, Ctrl+0 with per-site memory
24. ✅ **Accessibility Modal** — Brave Tier-1 Aa icon + controls

### UI/Style (1)
25. ✅ **ASX Palette Colors** — Universe Purple (#6D28D9 light, #A78BFA dark)
26. ✅ **Feedback & Telemetry** — User feedback dialog + heartbeat pings

---

## In Design/Discussion (6)

### High Priority (Recommended Next Phase)

27. 🟡 **Full-Page Screenshot** (90% ready)
   - Feature: `Ctrl+Shift+P` → capture full viewport
   - Status: Implemented but output format pending
   - Brave source: Research export feature
   - Next: Verify file save path, integrate into Export As dialog

28. 🟡 **Speculative Warm-up v2** (50% done)
   - Feature: Visit stats + DNS pre-resolution on session restore
   - Status: v1 shipped (visit_stats + DIY DNS); prerender/PrefetchCache design-only
   - Brave source: Session restore speed optimization
   - Next: Measure impact on cold-start load times

29. 🟡 **ClearURLs** (60% done)
   - Feature: Strip tracking parameters from URLs
   - Status: Default ON; integration with form submission
   - Brave source: Privacy enhancement
   - Next: Test against real tracking URLs, document privacy report

30. 🟡 **Dark Reader Integration** (80% done)
   - Feature: `Ctrl+Alt+D` page dark CSS toggle
   - Status: Shipped as global toggle; per-site memory pending
   - Brave source: Dark Reader extension feature
   - Next: Store dark-mode preference per URL in session JSON

### Medium Priority (Design Phase)

31. 🟡 **uBlock-class Blocking** (20% done)
   - Feature: Pre-request blocking (not content-only)
   - Status: Shields/ad blocker stub
   - Brave source: Feature parity with Brave built-in blocking
   - Next: Decide on filter list format (EasyList compatible?)

32. 🟡 **Deterministic Research Skills Pipelines** (Design phase)
   - Feature: Brave consultation #3 — structured reasoning for research tasks
   - Status: Proof-of-concept in Phase H.4 (Gates + Ledger)
   - ASX integration: SV65H boolean framework (LAW ∧ RECORD ∧ FACT ∧ TRUTH)
   - Next: Wire gates_integration into copper-mcp tool calling

---

## Deferred Features (Not in 32-feature roadmap)

These are explicitly deferred or parking-lot items:

### Explicitly Deferred
- **Summarize Page/Site** (Leo-class) — Deferred post-0.8.45
- **Agentic Browsing** — Brave agentic mode — Deferred
- **Cross-tab Pattern Graph** — Brave consult #5 — Design phase
- **Scheduled Page-Hash Watchers** — Brave consult #6 — Design phase
- **Hard Blocks / Interstitial** — Phase 4 feature
- **Per-domain Alert Threshold UI** — JSON config exists; UI pending

### Parking Lot (Brave consultation #2, #4)
- **Evidence @-ledger / Case Files** — Alison Scorpion integration
- **Isolated Research Profile + Audit Trail** — Multi-user model extension

### Cross-Platform (Post-0.8.45)
- **Tauri/Wry Integration** — Windows/macOS via Tauri
- **Android WebView** — Wry Android support (future)
- **Compatibility Container** — Flatpak WebKit / Proton (design-only)

---

## Implementation Priorities

### Phase 2 (Immediate — Next 1-2 weeks)
- [ ] 27 — Full-Page Screenshot (output format verification)
- [ ] 29 — ClearURLs (privacy report + real URL testing)
- [ ] 30 — Dark Reader per-site memory (session JSON persistence)

### Phase 3 (Short-term — 2-4 weeks)
- [ ] 28 — Speculative Warm-up v2 (prerender + PrefetchCache)
- [ ] 31 — uBlock-class Blocking (filter list integration)
- [ ] 32 — Deterministic Research Skills (gates_integration wiring)

### Phase 4+ (Medium-term)
- [ ] Brave consultation #2 — Evidence ledger case files
- [ ] Brave consultation #4 — Isolated research profile
- [ ] Cross-platform (Tauri/Windows/macOS)

---

## Validation Checklist

### Before Release (0.8.46)
- [ ] All 26 shipped features tested end-to-end on Raspberry Pi 400
- [ ] 23 MB binary size confirmed with optimized profile
- [ ] MCP server responds to all published tools
- [ ] Session restore works (open → close → reopen)
- [ ] Feedback dialog stores submissions correctly
- [ ] Heartbeat telemetry sends successfully

### Before Cross-Platform (Windows/macOS)
- [ ] Phase 2 features (27, 29, 30) complete and tested
- [ ] Tauri integration proof-of-concept
- [ ] Platform-specific WebView abstraction in place

---

## Git Commits (shell-polish branch)

**Latest:**
- `fcd95cd` chore: Update version to 0.8.45
- `ff9ef6e` feat: Add feedback and heartbeat telemetry features
- `e4189da` docs: Add feature verification for optimized 23 MB build
- `9c3c405` docs: Add build optimization checkpoint (54 MB → 23 MB)
- `e51ac72` perf: Apply size optimization profile

**Base:** 54 MB optimized to 23 MB via profile settings

---

## References

- **Brave Consultations:** 6 sessions on browsing evolution, Leo features, agentic research
- **Copilot Sketches:** Container workspace, Complexity auto-detect, file/notes picker
- **Phase H.4:** Gates & Evidence Ledger (deterministic reasoning foundation)
- **Phase I.1:** Multi-user Containers with read state and provenance
- **Feature Inventory:** 2026-11-28 (40+ items documented, 26 shipped)

---

## Notes

1. **Version String Mismatch Fixed:** Cargo.toml was 0.6.4; updated to 0.8.45 to reflect actual feature releases.

2. **Binary Size:** 23 MB is the floor for Rust + WebKitGTK overhead. C implementation (5 MB) exists as reference but requires 4× platform-specific rewrites for cross-platform.

3. **MCP Server:** Tools endpoint returns 0 results; needs investigation. Health endpoint functional.

4. **Phase 1 Audio Fix:** Confirmed in both 54 MB and 18 MB versions (cleanup() method on tab close).

5. **Cross-platform Roadmap:** Tauri/Wry allows one Rust codebase for Linux/Windows/macOS/Android. Each platform gets ~30–35 MB binary via Wry abstraction.

---

**Author:** Copilot CLI  
**Status:** ✅ Consolidated & Tracking  
**Next Review:** After Phase 2 completion (1-2 weeks)

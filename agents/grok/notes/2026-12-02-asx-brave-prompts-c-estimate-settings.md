# 2026-12-02 — Brave prompts + C estimate + Settings finish

## Alice ask
1. Prompt patterns for Brave.ai (research / direction / conversion).
2. Estimated start→completion for creating `asx-satellite-c` + Rust→C (keep Rust).
3. Finish remaining Settings; review final product in Settings.
4. No urgency theater; size emerges from architecture; niche window is infinite.

## Locked sequence
Stay on Rust in `asx-satellite` → finish Settings/MCP/audit/toggle review → strip/LTO → tag 0.9/1.0 → create `asx-satellite-c` (Rust remains reference). Do **not** delete Rust.

## Honest C conversion time (measured ~166K LOC crates; copper-app ~55K; copper-mcp ~17K)

| Milestone | Estimate | What “done” means |
|---|---|---|
| Repo scaffold + Makefile + MiniBrowser-shaped `main.c` (window/toolbar/one tab) | **2–6 hours** | Compiles, loads URI, strip ≈ small |
| Shell parity: tabs + signals + `user_data` + left tabs chrome | **1–3 days** | Multi-tab back/forward/close; compile-fix cycles |
| Features that are thin system calls (TTS spawn, VPN SOCKS, memory `/proc`, panels wiring) | **+3–7 days** | Same buttons/actions as Rust face |
| MCP HTTP (`:4123`) + agent registry + dense copper-app chrome | **+1–3 weeks** | Behavioral parity vs Rust oracle |
| Full tree feature parity + `.deb` Depends | **~2–6 weeks** wall-clock of LLM generate→`make`→fix sessions | Shipable C face; Rust kept |

**Not** “sleep / 2–4 hours / full browser done.” That framing fits a **thin shell first pass**, not 166K LOC. Overnight is realistic for **pass 1 (main window compiles)** only.

Honest size math Alice pasted: binary ~3–5 MB / `.deb` ~4 MB; system WebKitGTK ~90 MB shared; fresh bare ~110 MB; on Lubuntu with WebKit already → USB-stick number is the `.deb`.

## Settings remaining (this lane)
Toggle/options/MCP/audit review in Settings UI; parked product gaps (uBlock, hibernation reap, Evidence ledger, Complexity Auto) stay parked unless Alice names them for Settings knobs. Next: inventory Settings pages live, fix incomplete rows, then Alice reviews in Settings.

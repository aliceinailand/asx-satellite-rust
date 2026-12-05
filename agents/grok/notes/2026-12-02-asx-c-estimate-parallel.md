# Satellite C — time-to-completion recalc (Rust→C)

**Date:** 2026-12-02 (after Gate A green + MCP `/health` listener started)  
**Model:** supervisor + 3–5 agents, locked `asx.h` / patterns.md / `reference/`

## Bottom line

| Milestone | Kickoff plan | **Recalc now** |
|---|---|---|
| Gate A (shell + thin addons) | 3–5 days | **Complete** (this session) |
| Gate B (MCP tools + denser chrome) | +3–5 days | **2–4 days remaining** |
| Full parity vs Rust oracle | ~2 weeks from start | **~10–14 days remaining** |
| Ship-capable C product face (usable daily) | — | **~1 week** (Gate A done + Gate B usable, not full parity) |

Sequential single-agent foil remains **2–6 weeks** — do not plan against it.

## Why the number moved

Gate A compressed from “days” to **one continuous session** because headers were locked and modules were independent. That validates the parallel model.

Gate B / full parity shrink only a little: the long pole is still MCP tool surface (~copper-mcp), Settings/chrome density, and ~12 feature placeholders — not scaffolding.

## Evidence this recalc rests on

- `make` green; stripped own ELF ~39–49 KB dynlinked
- `make test`: settings, tabs, addons green; MCP listener wired (test port 14123 to avoid Rust `:4123`)
- Launch smoke: process stayed up on `DISPLAY=:0`
- Rust `../asx-satellite` intact (~166K LOC oracle)

## Unchanged

FlawIndex legal/eval gates (~34+ days) stay on that track. They do not block this conversion.

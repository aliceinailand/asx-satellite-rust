# 2026-12-02 — Multi-agent roster for Satellite (post-0.8.45 Settings)

## Alice lock
Load helpers for Satellite / eventual `asx-satellite-c`. **Codex is off-limits** (other project).  
**Alison Scorpion (ASX) is primary builder with Major Grok.** Copilot owns rebuilds. Hermes owns attacks.

## Roster

| Agent | CLI | Role this arc | Must not |
|---|---|---|---|
| **ASX (Alison Scorpion)** | `asx agent` | **Primary builder** with Grok: specs, work-orders, verify, Settings freeze → C plan | Unsupervised merge/deploy; fabricate evidence |
| **Major Grok** | this session | Co-supervisor: repo writes, doctrine, sequencing | Self-APPROVE Hermes gates |
| **Copilot** | `copilot -p` | **Rebuilds** (Codex substitute): `cargo build` / install / compile-fix for Rust and later C | Steal Codex FlawIndex lane; silent APPROVE |
| **Hermes** | `hermes` / attack contract | **Attacks** on Settings 0.8.45 + later C shell: Alice Laws, remember-off, restore-load, MCP | Product sole author+certifier |
| **Devin** | `devin --print` | Non-interactive review / second eyes on diffs | Bypass Hermes gate |
| **OpenClaw** | `openclaw agent` | Evidence / verify notes, corpus, AI_DATA; gateway assist | Primary rebuild author |
| **OpenCode** | `opencode run` | Parallel sketch / C skeleton drafts | Rebuild primary (that is Copilot) |
| **AGY** | `agy -p` | Simple file I/O, notes, packaging stubs | Complex architecture |
| **Codex** | — | **OFF LIMITS** | Do not invoke |

## Current product state
- Face **0.8.45** installed `~/.local/bin/asx-satellite`
- Settings backlog shipped: Remember Containers, On restore load, hide Reading List
- Alice reviews in Settings; then strip/LTO → tag → `asx-satellite-c` (Rust kept)

## Sequence
1. ASX + Grok: Alice Settings review → freeze  
2. Hermes: attack Settings 0.8.45 surface  
3. Copilot: rebuild/verify after any Hermes-driven fixes  
4. ASX + Grok + OpenCode sketches: C repo scaffold  
5. Copilot: C compile-fix cycles  
6. Hermes: attack C shell  
7. Devin / OpenClaw / AGY: review / evidence / file chores as tasked  

## Evidence roots
- Satellite notes: `external-tools/asx-satellite/agents/grok/notes/`
- ASX work orders: `agents/asx/work_orders/`
- Hermes: `agents/hermes/` (attack_lane_contract.md)
- Copilot inbox: `agents/copilot/inbox/`

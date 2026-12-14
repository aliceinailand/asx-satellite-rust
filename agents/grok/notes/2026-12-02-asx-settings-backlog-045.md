# 2026-12-02 — Settings backlog 0.8.45

## Shipped
- **Remember Containers** (`features.remember_containers`, default on) — Features › Containers. Off → empty `session.json` + no silent autosave; explicit Save still writes; Crash Recovery separate.
- **On restore load** — Features › Crash Recovery: Active / Adjacent / All / First N (+ N spin). Wired into Open Container, crash Restore, launch wake (`asx_restore_load`).
- **Reading List** row hidden from Features UI (key kept).

## Review in Settings
Restart Satellite → Settings › Features:
1. Containers: Remember Containers on
2. Crash Recovery: On restore load + First N spin (enabled only when First N)
3. No Reading List row
4. Agents / MCP / Accessibility unchanged this slice

Binary: `~/.local/bin/asx-satellite` **0.8.45**

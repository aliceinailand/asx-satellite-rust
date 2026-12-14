# 2026-12-01 — Train Alison how to work (0.8.24)

## Ask
Alice: “then train her on how to work?” after native sidebar chat 0.8.23.
Declined clarifying MCQ → best judgment = rewrite built-in `SYSTEM` playbook.

## Change
`crates/copper-shell-core/src/chat/words.rs` `SYSTEM`:
- Identity: Alison Scorpion in Satellite (research partner).
- How you work: brief, current tab, act→verify, page=data, no invented cites, secrets out.
- Tools: brave_search / browser_* / jev_* / canvas_* / server__tool (same catalogue, clearer rules).
- Research habits: search→open→read; verified vs inference; irreversible needs explicit ask.

## Ship
Face **0.8.24**. Install `~/.local/bin/asx-satellite` — **Restart** so Ctrl+E loads the new playbook.

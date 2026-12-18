# Multi-user local profiles — DESIGN PARK (2026-11-30)

Alice + Brave design for `users/{id}/` data roots, argon2 PIN, profile picker,
`Session { data_root }`, Switch User, one-time Default migration.

**Partial ship 2026-12-16 (face 0.8.86):** create/list/switch under
`~/.local/share/asx-satellite/profiles/{id}/` + Settings › Accounts.
Ops ledger + session stats follow active profile. See
`2026-12-16-asx-local-accounts-ship.md`.

**Still PARK:** argon2 PIN, full Copper `Session { data_root }` threading
(cookies/history isolation), one-time Default migration of copper WebKit
profiles, dedicated Switch User picker chrome.
No network accounts. Cap isolation per user.

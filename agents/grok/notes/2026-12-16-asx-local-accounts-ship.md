# Local user accounts — SHIP (2026-12-16, face 0.8.86)

Unparks the create/list/switch slice from
`2026-11-30-asx-multi-user-profiles-park.md` (PIN / full Session re-root still PARK).

## Paths

| Item | Path |
|------|------|
| Registry | `~/.local/share/asx-satellite/profiles/registry.json` |
| Named profile root | `~/.local/share/asx-satellite/profiles/{id}/` |
| Default ASX data | `~/.local/share/asx-satellite/` (legacy; unchanged) |
| Copper WebKit | `~/.local/share/copper/` (still machine-wide) |
| Env override | `ASX_SATELLITE_PROFILE={id}` |

Named profile subdirs: `ops/`, `stats/`, `workspace/`, `reading-list/`, `notes/`.

## UI

- `asx://settings/accounts` — create / list / switch
- About: `asx://about/privacy`, `asx://about/terms`

## Wired this face

- `copper_mcp::local_profiles`
- Ops ledger + session stats `data_root()` follow active profile
- MCP skill: `asx-skills.md` at satellite rust root

## Still PARK

- Argon2 PIN / Switch User picker chrome
- Threading Copper `Session { data_root }` so cookies/history isolate per user
- One-time migration of legacy copper profiles into ASX users

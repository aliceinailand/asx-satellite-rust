# Multi-agent registry (0.8.43)

## File
`~/.config/copper/agents.json` — schema from Brave/Grok prompt (`default` + `agents[]`).

## Module
`crates/copper-app/src/features/asx_agent_registry.rs`

## Integration
- Startup `register` loads LIVE registry + `sync_to_intelligence`.
- Settings › Agents gets a **Models** group (existing MCP/Brave/Jev groups stay below).
- Before each Alison Send, re-sync so reachability fallback is fresh.
- Chat wire path unchanged — still reads `intelligence.json` / Effective Keys.

## Tests
`cargo test -p copper-app --lib asx_agent_registry::tests --release` — 7 green.

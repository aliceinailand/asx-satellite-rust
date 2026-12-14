# 2026-12-01 — Alison Scorpion agent / Ollama default (0.8.22)

## Defaults
- Gateway `http://127.0.0.1:11434` (client appends `/v1/chat/completions`; `/v1` suffix stripped if pasted).
- Model `qwen3:8b`. Empty API key OK on loopback.
- Seeded `~/.local/share/copper/intelligence.json` on this host.

## UI
- Settings › Intelligence: Model text field; no Haiku/Sonnet/Opus control.
- Agent pane `state().model` = resolved gateway model string.
- Sidebar slot already named **Alison Scorpion** (`addons::SLOT_NAME`); non-removable.

## MCP
Internal `127.0.0.1:4123` unchanged. Only external dependency is the LLM endpoint.

## Next
`agent.json` multi-agent list + Settings › Agent picker when more than one entry.

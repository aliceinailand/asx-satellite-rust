# 2026-12-01 — Brave Search API tool (0.8.19)

## Why no copper-agent crate
`copper-shell-core::chat` already is the agent loop (OpenAI-compatible tools, in-process `copper_mcp::tools_call`). Missing piece was web search.

## Shipped
- `copper-mcp::brave_search` — API client, 2s throttle, attribution
- MCP / agent-pane tool `brave_search`
- Settings › Agents › Brave Search key (`search.brave_api_key` / `BRAVE_SEARCH_API_KEY`)
- SearchPack prefers Brave when keyed; Construct shows attribution
- SYSTEM prompt mentions brave_search + browser_navigate
- `SESSION.md` at repo root for next-chat handoff

## Verify
1. Settings › Agents → paste Brave key (or export env)
2. Settings › Intelligence → Ollama / router ready (qwen3:8b local)
3. Agent pane: “Search for Axum Rust and open the docs”
4. Selection Search → Construct shows Brave provider line when keyed

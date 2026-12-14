# 2026-12-01 — Native Alison Scorpion sidebar chat (0.8.23)

## Gap
0.8.22 renamed Intelligence / Ollama defaults, but Ctrl+E still showed the
placeholder because `addons/core_glue` returned `agent.unavailable` and
`pane::placeholder` was a StatusPage.

## Fix
- `agents/native_chat.rs`: `Chat<ShellChat<Gtk>>` singleton + GTK chat UI.
- `pane::placeholder` → native chat widget.
- BridgeHost implements `Capability::Agent` and hops to main thread via
  `addons::host::on_main`.
- On start: `set_enabled(true)` so MCP listens on `:4123`.

## Semisonic
Not required for sidebar. Semisonic = later VPS reason/router deploy.
Local path = Ollama + in-browser MCP.

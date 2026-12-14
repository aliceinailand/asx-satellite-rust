# ASX Satellite (Rust)

ASX Satellite is the Alison Scorpion browser surface built from a Copper/WebKitGTK codebase, adapted for ASX workflows.

This repository is the **ASX Satellite Rust tree of record** for shell behavior, container UX, MCP/browser-agent hooks, and platform packaging work.

---

## What this repository is

ASX Satellite is currently a **Copper-derived Linux browser implementation** (Rust + GTK4 + libadwaita + WebKitGTK) with ASX-focused UI and workflow changes layered on top.

It is used as a companion runtime for Alison Scorpion operator workflows, not as the deterministic legal-verification core itself.

## Current identity state (important)

- The codebase is still structurally Copper-derived in many paths and crate names.
- ASX branding and behavior updates are in progress and tracked in:
  - `ASX_FORK_BRANDING.md`
  - `asx_fork_branding.md`
  - phase/checkpoint delivery files in repo root
- Some runtime commands and package identifiers may still use `copper` naming while migration is in progress.

## Relationship to Alison Scorpion

Alison Scorpion (ASX) is a verification-first legal evidence system.  
ASX Satellite is the browser/shell surface used to support operator execution patterns around that system (navigation, containers, tooling surfaces, and agent interoperability).

## Key capabilities in this tree

- GTK/WebKit browser shell with tab/space/container workflow
- MCP-facing browser control surface for agent workflows
- Privacy-forward local profile/runtime behavior
- Packaging/build plumbing for Linux targets
- ASX-specific feature lanes under `crates/copper-app/src/features/`

## Repository layout

- `crates/` — app, engine, shell/core crates, and ASX feature modules
- `docs/` — implementation and operational docs
- `packaging/` — `.deb` / Flatpak / desktop metadata and assets
- `scripts/`, `ci/`, `.woodpecker/` — build and CI plumbing
- `agents/` — lane notes/checkpoints for ongoing delivery

## Build from source (Linux)

WebKitGTK does not build on macOS directly; use Linux.

Required packages include:

- `libwebkitgtk-6.0-dev`
- `libadwaita-1-dev`
- `libgtk-4-dev`
- `libsecret-1-dev`

Then:

```sh
cargo build --release -p copper-app
```

Run (dev world):

```sh
COPPER_WORLD=dev target/release/copper
```

> Note: binary/runtime names may still be `copper` in this transition phase.

## CI/CD

This repository uses Roadrunner (Woodpecker + Dagger) for CI orchestration.

- Check status: `gh rr status`
- Watch runs: `gh rr watch`
- View logs: `gh rr logs`
- Rerun: `gh rr rerun`

Roadrunner console: <https://cicd.apps.exowatt.com>

## Documentation pointers

- `ASX_FORK_BRANDING.md` — current branding migration map
- `docs/` — engine/platform and integration docs
- phase and checkpoint files in repo root — execution receipts and verification reports

## License

MIT (see `LICENSE`).

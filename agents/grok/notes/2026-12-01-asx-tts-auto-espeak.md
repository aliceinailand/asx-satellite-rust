# 2026-12-01 — Read to Me TTS automatic (0.8.6)

## Cause
`espeak-ng` CLI package missing (data + lib + speech-dispatcher already present). Toast told user to `sudo apt install`.

## Done
- Installed `espeak-ng` CLI on this machine (`.deb` via `pkexec dpkg -i`; apt was captive-portal broken).
- Runtime: prefer `espeak-ng` → fall back `spd-say` → else Install dialog (`pkexec apt-get install -y espeak-ng`).
- Packaging: `deb.toml` + desktop **Recommends** include `espeak-ng`.

## Verify
Restart → Ctrl+Alt+S (Read to Me) on a page with article text.

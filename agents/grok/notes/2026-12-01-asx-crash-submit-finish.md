# 2026-12-01 — Crash report Submit finished (0.8.11)

## Why
Alice: crash report UI was great but unfinished — Copy instead of Submit; Settings needed “automatically submit crash debug reports.”

## Done
- Consent dialog always shows **Submit** (default). View + Dismiss remain.
- Crash viewer primary action is **Submit** (not copy-dependent).
- Submit path: `github-token` → `gh issue create` → browser pre-filled `issues/new`.
- Settings → Privacy → Crash debug reports labels:
  - Ask before submit
  - **Automatically submit crash debug reports**
  - Never submit
- README trust line updated; CHANGELOG face 0.8.11; labels bug/crash/auto-reported on repo.

## Verify
1. Restart Satellite 0.8.11
2. Drop a JSON under `~/.local/share/asx-satellite/crash-reports/` or trigger panic
3. Consent → Submit → issue on aliceinailand/asx-satellite (via gh on this machine)
4. Settings → Privacy → see auto-submit wording

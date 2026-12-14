# Bug reports

Panic crash reports for ASX Satellite live here as JSONL. **Not GitHub Issues.**

| File | What |
|---|---|
| `crashes.jsonl` | One scrubbed panic object per line, written when the user clicks **Submit** (or Settings → Privacy → Crash debug reports is Automatic). |

Always-on local log (every panic, even if Submit is never pressed):

`~/.local/share/asx-satellite/crash-reports/` — pretty `.json` files, an outbox, and `crashes.jsonl`.

Checkout override: `ASX_SATELLITE_REPO`.

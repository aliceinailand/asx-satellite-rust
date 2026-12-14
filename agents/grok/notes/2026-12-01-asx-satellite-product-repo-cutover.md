# 2026-12-01 — Product repo cutover: asx-satellite, retire copper-asx

## Done
- Pushed orphan tip **0f6396a** to https://github.com/aliceinailand/asx-satellite (`main`) — face **0.8.5** tree of record.
- Local `origin` retargeted to `asx-satellite` (removed copper-asx remote).

## Blocked
- `gh repo delete aliceinailand/copper-asx` → **403** needs `delete_repo` scope.
  - Alice: `gh auth refresh -h github.com -s delete_repo` then `gh repo delete aliceinailand/copper-asx --yes`
  - Or delete in GitHub UI: Settings → Danger zone.
- Archive attempt may also need admin; check output in session.

## Product of record
https://github.com/aliceinailand/asx-satellite

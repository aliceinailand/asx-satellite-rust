# 2026-12-01 — Container Info labels + Construct sitemap (0.8.8)

## Done

- Checkout renamed: `external-tools/asx-satellite` (symlink from old `copper-linux-asx-fork-prep`). User-facing packaging → ASX Satellite; crates stay `copper-*`.
- Container Info: labeled metrics; current-tab assets in summary; SizeGroup-aligned columns; Assets column on tabs; labeled domain registration line.
- Construct scaffold: side panel loads sitemap XML/HTML read-only; View Sitemap → Construct (privacy gate); Copy / Open in Tab.
- Face **0.8.8**.

## Verify

- Restart Satellite → Container Info → numbers labeled and lined up; summary shows Current tab assets.
- On a host with sitemap → View Sitemap → Construct panel shows XML (not a new tab).

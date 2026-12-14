# 2026-12-02 — TTS full-page default (0.8.36)

Alice (Brave pattern): remove select-text modal. No selection → page
`innerText`; selection → selection. Soft cap 5k unchanged.

## Why the old modal copy existed
0.8.9 gated on selection so Piper would not dump nav chrome / cookie
banners for minutes. The modal body explained that gate to the user —
product rationale leaked into UI copy. Selection-as-override stays;
default now matches every major Read Aloud product.

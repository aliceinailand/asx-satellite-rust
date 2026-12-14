# 2026-12-01 — Search pack into FactSheet + Deep Thought (0.8.16–0.8.18)

Alice: selection Search should pull results **and put into a model** → Both (structured hits + Deep Thought / reason).

## Behavior
1. Right-click selection → **Search “…”**
2. Opens a **new tab** on Settings default engine with the query.
3. `asx_search_pack::run_query` also POSTs DuckDuckGo HTML, parses `result__a` / `result__snippet` (max 10).
3. `SearchPack` saved; **Construct** side panel shows the hit list (Copy / Download / Open SERP).
4. (Optional) Deep Thought → `compose_from_inputs` (hits as `ResearchInput` with snippet notes).
5. Reason pending prefill = `{ web_search, fact_sheet_seed }` → Run builds Speculation FactSheet with SourceRefs; missing `primary_source_verification`.
6. Palette open-engine uses Settings search template (Brave default) for browse-only SERP.

## Why DDG HTML, not Brave SERP scrape
Brave HTML is JS-heavy; no Brave Search API key on host. Provider field records `duckduckgo_html`. Engine browse still honors Settings.

## Files
- `features/asx_search_pack.rs`
- `asx_selection_menu` Search path
- `asx_deep_thought::compose_from_inputs`
- `asx_reason::prepare_from_search_pack` / `fact_sheet_from_web_search`

## Verify
1. Select phrase → Search → panel with hits.
2. Deep Thought → Brief with E1… evidence from hits.
3. Ctrl+Alt+E → context filled → Run → Fact Sheet sources.
4. `cargo test -p copper-app asx_search_pack --lib`

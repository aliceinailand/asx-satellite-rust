# ASX Satellite 0.8.107 — Reading position + on-demand i18n

**Face:** `0.8.107`  
**Settings:** `asx://settings/appearance`  
**Keys:** `ui.reading_direction`, `ui.language_pack`  
**Install:** `~/.local/bin/asx-satellite`

## Alice override — language packs

**Do not bundle** JSONL in the Satellite binary. Packs live in the GitHub repo and **download on demand** when the user picks a language (keeps the ~27MB face small).

| Item | Value |
|------|--------|
| **Repo path** | `i18n/languages/{code}.jsonl` |
| **Raw URL** | `https://raw.githubusercontent.com/aliceinailand/asx-satellite-rust/{ref}/i18n/languages/{code}.jsonl` |
| **Default `{ref}`** | `main` (override: env `ASX_I18N_GITHUB_REF`) |
| **Cache dir** | `~/.local/share/asx-satellite/i18n/{code}.jsonl` |
| **Offline** | Hardcoded English constants (`app_name`, etc.) until pack cached |

Prior Brave “bundle 10–15 langs” recommendation **superseded** by this ship.

## Reading position (stable)

| UI | Stored | RTL chrome |
|----|--------|------------|
| Left-to-Right | `ltr` | off (unless `flags.rtl_tabs` force) |
| Right-to-Left | `rtl` | on |
| Auto | `auto` | `gtk::Widget::default_direction()` + legacy `flags.rtl_tabs_auto` when unset |

Experimental: `asx://flags/experimental/rtl-tabs`, `asx://flags/experimental/force-page-rtl`.

## Starter langs (committed for GitHub fetch)

`en ar he fa ur ru ja zh ko hi es fr de pt tr` — 15 JSONL files under `i18n/languages/`.

## Verify

1. Appearance → Reading position toggles tab strip (collapse heal unchanged).
2. Pick العربية → toast download or cache hit; file under `~/.local/share/asx-satellite/i18n/ar.jsonl`.
3. Airplane mode + uncached lang → toast fail, English `app_name` on About.

Dual-write: `agents/grok/outbox/READING_POSITION_I18N_BRIEF_20261217.md` (asxroot).
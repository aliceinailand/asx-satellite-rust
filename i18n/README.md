# ASX Satellite UI language packs (dev mirror)

**Canonical packs:** [**aliceinailand/asx-resources**](https://github.com/aliceinailand/asx-resources) — native format **`satellite/lang/{code}.jsonl`** (one JSON object per line: `key`, `value`).

`i18n/languages/*.jsonl` here is a **dev mirror only**; not embedded in the face binary.

**Fetch:**

```
https://raw.githubusercontent.com/aliceinailand/asx-resources/main/satellite/lang/{code}.jsonl
```

**Install path:**

```
~/.local/share/asx-satellite/addons/pkg/lang/{code}.jsonl
```

**Catalog:** `https://raw.githubusercontent.com/aliceinailand/asx-resources/main/catalog.json` (sole discovery; cached as `addons/pkg/catalog.cache.json`).

**Registry:** `~/.local/share/asx-satellite/installed.json` (lang + games metadata).

Legacy: `lang/*.po` on the old packages repo and cached `.po` on disk still load; new downloads are **JSONL** only.

GTK gettext **`.po`/`.mo`** remain GTK’s own i18n — not mixed with ASX app-string packs.
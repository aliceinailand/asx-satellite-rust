#!/usr/bin/env python3
"""One-shot: reshape asx-satellite-packages → asx-resources layout (run from a clone)."""
from __future__ import annotations

import hashlib
import json
import re
import shutil
import sys
import zipfile
from pathlib import Path

MIN_SATELLITE = "0.8.109"
FACE_JSONL = Path(__file__).resolve().parents[1] / "i18n" / "languages"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def po_to_jsonl(po_path: Path) -> str:
    raw = po_path.read_text(encoding="utf-8")
    lines_out: list[str] = []
    msgid: str | None = None
    for line in raw.splitlines():
        line = line.strip()
        if line.startswith("msgid "):
            msgid = parse_po_quoted(line[6:].strip())
        elif line.startswith("msgstr ") and msgid and msgid:
            val = parse_po_quoted(line[7:].strip())
            lines_out.append(json.dumps({"key": msgid, "value": val}, ensure_ascii=False))
            msgid = None
    return "\n".join(lines_out) + ("\n" if lines_out else "")


def parse_po_quoted(s: str) -> str:
    s = s.strip()
    if s.startswith('"') and s.endswith('"') and len(s) >= 2:
        return bytes(s[1:-1], "utf-8").decode("unicode_escape")
    return s


def repack_asx(src: Path, dest: Path) -> None:
    with zipfile.ZipFile(src, "r") as zin:
        names = zin.namelist()
        pack_raw = None
        if "pack.json" in names:
            pack_raw = zin.read("pack.json")
        elif "manifest.json" in names:
            pack_raw = zin.read("manifest.json")
        if not pack_raw:
            shutil.copy2(src, dest)
            return
        pack = json.loads(pack_raw)
        manifest = {
            "id": pack.get("id", src.stem),
            "name": pack.get("name", src.stem),
            "version": pack.get("version", "1.0.0"),
            "type": "game",
            "entry": pack.get("entry", "index.html"),
            "min_satellite": MIN_SATELLITE,
            "description": pack.get("description", ""),
        }
        with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as zout:
            zout.writestr("manifest.json", json.dumps(manifest, indent=2) + "\n")
            for name in names:
                if name in ("pack.json", "manifest.json"):
                    continue
                zout.writestr(name, zin.read(name))


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    old_lang = root / "lang"
    old_games = root / "games"
    catalog_path = old_games / "catalog.json"
    if not catalog_path.is_file():
        print("expected games/catalog.json in clone root", file=sys.stderr)
        return 1

    catalog = json.loads(catalog_path.read_text())
    sat_lang = root / "satellite" / "lang"
    sat_games = root / "satellite" / "games"
    sat_addons = root / "satellite" / "addons"
    sat_lang.mkdir(parents=True, exist_ok=True)
    sat_games.mkdir(parents=True, exist_ok=True)
    sat_addons.mkdir(parents=True, exist_ok=True)
    (sat_addons / ".gitkeep").write_text("")

    lang_index: dict[str, dict] = {}
    if old_lang.is_dir():
        for po in sorted(old_lang.glob("*.po")):
            code = po.stem
            mirror = FACE_JSONL / f"{code}.jsonl"
            if mirror.is_file():
                body = mirror.read_text(encoding="utf-8")
            else:
                body = po_to_jsonl(po)
            out = sat_lang / f"{code}.jsonl"
            out.write_text(body, encoding="utf-8")
            rel = f"satellite/lang/{code}.jsonl"
            lang_index[code] = {
                "version": "1.0.0",
                "sha256": sha256_file(out),
                "url": rel,
            }
    for jl in sorted(FACE_JSONL.glob("*.jsonl")):
        code = jl.stem
        out = sat_lang / f"{code}.jsonl"
        if not out.is_file():
            shutil.copy2(jl, out)
        rel = f"satellite/lang/{code}.jsonl"
        lang_index[code] = {
            "version": "1.0.0",
            "sha256": sha256_file(out),
            "url": rel,
        }

    games_index: dict[str, dict] = {}
    for pack in catalog.get("packs", []):
        gid = pack["id"]
        src_name = pack.get("file") or f"{gid}.asx"
        src = old_games / src_name
        if not src.is_file():
            print(f"skip missing {src_name}", file=sys.stderr)
            continue
        dest = sat_games / f"{gid}.asx"
        repack_asx(src, dest)
        rel = f"satellite/games/{gid}.asx"
        games_index[gid] = {
            "name": pack.get("name", gid),
            "description": pack.get("description", ""),
            "version": pack.get("version", "1.0.0"),
            "sha256": sha256_file(dest),
            "url": rel,
            "bytes": dest.stat().st_size,
        }

    from datetime import datetime, timezone

    catalog = {
        "format": "asx-resources-catalog",
        "version": datetime.now(timezone.utc).strftime("%Y-%m-%d"),
        "generated": datetime.now(timezone.utc).replace(microsecond=0).isoformat(),
        "packages": {
            "lang": {
                code: {
                    "v": meta["version"],
                    "url": meta["url"],
                    "sha256": meta["sha256"],
                    "size": (sat_lang / f"{code}.jsonl").stat().st_size,
                }
                for code, meta in lang_index.items()
            },
            "games": {
                gid: {
                    "name": meta["name"],
                    "description": meta["description"],
                    "v": meta["version"],
                    "min_satellite": MIN_SATELLITE,
                    "url": meta["url"],
                    "sha256": meta["sha256"],
                    "size": meta["bytes"],
                }
                for gid, meta in games_index.items()
            },
        },
    }
    (root / "catalog.json").write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    legacy = root / "index.json"
    if legacy.is_file():
        legacy.unlink()

    mig = root / "MIGRATION.md"
    mig.write_text(
        "# Migration from asx-satellite-packages\n\n"
        "This repository was renamed **asx-resources** (2026-12-17).\n\n"
        "- `lang/*.po` → `satellite/lang/*.jsonl`\n"
        "- `games/*` → `satellite/games/*`\n"
        "- `games/catalog.json` → root `catalog.json`\n"
        "- `.asx` archives use root `manifest.json` (not `pack.json`)\n",
        encoding="utf-8",
    )
    readme = root / "README.md"
    readme.write_text(
        "# Alison Scorpion / ASX Resources\n\n"
        "Public optional content for **ASX Satellite** — language JSONL packs, games, "
        "and future add-ons. Nothing here is embedded in the face binary.\n\n"
        "Layout: `catalog.json` + `satellite/lang/` + `satellite/games/`.\n",
        encoding="utf-8",
    )
    for p in [old_lang, old_games, root / "scripts", root / "PACKAGE_FORMAT.md"]:
        if p.is_dir():
            shutil.rmtree(p)
        elif p.is_file():
            p.unlink()
    print(f"index: {len(lang_index)} langs, {len(games_index)} games")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
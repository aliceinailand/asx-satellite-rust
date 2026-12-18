#!/usr/bin/env python3
"""Build root catalog.json for aliceinailand/asx-resources from satellite/ tree."""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import zipfile
from datetime import datetime, timezone
from pathlib import Path

DEFAULT_MIN_SATELLITE = "0.8.111"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def read_game_manifest(asx_path: Path) -> dict:
    with zipfile.ZipFile(asx_path, "r") as zf:
        for name in ("manifest.json", "pack.json"):
            if name in zf.namelist():
                return json.loads(zf.read(name))
    return {}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "root",
        nargs="?",
        default=".",
        type=Path,
        help="asx-resources repo root (contains satellite/)",
    )
    ap.add_argument(
        "--version",
        default=datetime.now(timezone.utc).strftime("%Y-%m-%d"),
        help="catalog version stamp (date)",
    )
    ap.add_argument("--min-satellite", default=DEFAULT_MIN_SATELLITE)
    ap.add_argument(
        "--drop-index",
        action="store_true",
        help="remove legacy index.json after writing catalog.json",
    )
    args = ap.parse_args()
    root = args.root.resolve()
    sat = root / "satellite"
    lang_dir = sat / "lang"
    games_dir = sat / "games"
    if not lang_dir.is_dir() and not games_dir.is_dir():
        print("expected satellite/lang and/or satellite/games", file=sys.stderr)
        return 1

    lang: dict[str, dict] = {}
    if lang_dir.is_dir():
        for jl in sorted(lang_dir.glob("*.jsonl")):
            code = jl.stem
            rel = f"satellite/lang/{code}.jsonl"
            lang[code] = {
                "v": "1.0.0",
                "url": rel,
                "sha256": sha256_file(jl),
                "size": jl.stat().st_size,
            }

    games: dict[str, dict] = {}
    if games_dir.is_dir():
        for asx in sorted(games_dir.glob("*.asx")):
            gid = asx.stem
            manifest = read_game_manifest(asx)
            rel = f"satellite/games/{gid}.asx"
            games[gid] = {
                "name": manifest.get("name", gid),
                "description": manifest.get("description", ""),
                "v": manifest.get("version", "1.0.0"),
                "min_satellite": manifest.get("min_satellite", args.min_satellite),
                "url": rel,
                "sha256": sha256_file(asx),
                "size": asx.stat().st_size,
            }

    catalog = {
        "format": "asx-resources-catalog",
        "version": args.version,
        "generated": datetime.now(timezone.utc).replace(microsecond=0).isoformat(),
        "packages": {"lang": lang, "games": games},
    }
    out = root / "catalog.json"
    out.write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {out} ({len(lang)} langs, {len(games)} games)")
    if args.drop_index:
        legacy = root / "index.json"
        if legacy.is_file():
            legacy.unlink()
            print("removed legacy index.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
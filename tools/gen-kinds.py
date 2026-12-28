#!/usr/bin/env python3
"""Writes crates/typecase-core/data/kinds.txt from Google Fonts' list: one line a kind letter, then its families.

The fonts themselves often do not say whether they are serif or handwriting. Run it before a release."""
import json, pathlib, urllib.request

raw = urllib.request.urlopen("https://fonts.google.com/metadata/fonts", timeout=60).read().decode()
kinds = {k: [] for k in ("Sans Serif", "Serif", "Monospace", "Handwriting", "Display", "Symbols")}
for f in json.loads(raw[raw.index("{"):])["familyMetadataList"]:
    kinds["Symbols" if "Symbols" in f["classifications"] or f["family"].endswith("Emoji") else f["category"]].append(f["family"])
out = pathlib.Path(__file__).parent.parent / "crates/typecase-core/data/kinds.txt"
out.write_text("".join(f"{k}\t" + "\t".join(sorted(v)) + "\n" for k, v in kinds.items()))
print({k: len(v) for k, v in kinds.items()}, out.stat().st_size, "bytes")

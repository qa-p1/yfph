#!/usr/bin/env python3
"""Writes assets/about/licences.txt: the licences of everything in yfph that is not a Dart package.

    (cd rust && cargo metadata --offline --locked --format-version 1) | python3 tool/licences.py

Flutter collects those of the Dart packages itself. This file adds the Rust libraries (with the texts their makers ship)
the models and the fonts. About shows both. Run it again after a change of rust/Cargo.lock.

One entry: a line with `== name, name, name`, then its text up to the next such line.
"""
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets/about/licences.txt"
FILES = re.compile(r"^(licen[cs]e|copying|unlicense|notice|copyright)", re.I)

APACHE = "The whole text: https://www.apache.org/licenses/LICENSE-2.0"
OWN = [
    (
        "Models: MediaPipe and YAMNet (faces, hands, bodies, people and sounds)",
        "Copyright Google LLC. Apache License 2.0. https://github.com/google-ai-edge/mediapipe\n"
        "Changed: turned into the ONNX format. The numbers in them are the same.\n" + APACHE,
    ),
    (
        "Models: Whisper (speech into words)",
        "Copyright (c) 2022 OpenAI. MIT License. https://github.com/openai/whisper\n"
        "In the form of whisper.cpp, Copyright (c) 2023-2026 The ggml authors. MIT License.\n"
        "Only downloaded when somebody starts that download under Dictate, Captions or Translate.",
    ),
    (
        "Models: OPUS-MT (translating)",
        "Copyright (c) Helsinki-NLP, Language Technology Research Group at the University of Helsinki.\n"
        "Creative Commons Attribution 4.0: https://creativecommons.org/licenses/by/4.0/ Some languages Apache License 2.0.\n"
        "https://github.com/Helsinki-NLP/Opus-MT. Changed: made smaller, to 8 bits. Only downloaded when a language is picked.",
    ),
    (
        "OpenH264 (Cisco)",
        "Copyright (c) 2013, Cisco Systems. All rights reserved. BSD 2-Clause. https://github.com/cisco/openh264",
    ),
    (
        "ML Kit text recognition (Android)",
        "By Google, under the ML Kit Terms: https://developers.google.com/ml-kit/terms\n"
        "It reads the words of a scan on the phone itself. The picture and the words are not sent anywhere.",
    ),
]


def main() -> int:
    meta = json.load(sys.stdin)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    # Only what is built into the app: neither what tests need nor what builds it.
    seen, todo = set(), list(members)
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    texts: dict[str, set[str]] = defaultdict(set)
    kept: dict[str, str] = {}
    bare: dict[str, set[str]] = defaultdict(set)
    for i in sorted(seen - members):
        p = packages[i]
        name = f"{p['name']} {p['version']}"
        folder = Path(p["manifest_path"]).parent
        found = [f for f in sorted(folder.iterdir()) if f.is_file() and FILES.match(f.name)]
        # With a choice, the shortest text is the one that is used: MIT rather than Apache.
        choice = " OR " in (p["license"] or "") or "/" in (p["license"] or "")
        if choice and len(found) > 1:
            mit = [f for f in found if "mit" in f.name.lower()]
            found = mit or found[:1]
        if not found:
            bare[p["license"] or "see its page"].add(f"{name} ({p.get('repository') or 'crates.io'})")
            continue
        for f in found:
            text = f.read_text("utf-8", "replace").strip().replace("\r\n", "\n")
            key = re.sub(r"\s+", " ", text).lower()
            kept.setdefault(key, text)
            texts[key].add(name)
    out = []
    fonts = ROOT / "packages/yf_kit/fonts"
    for name, file in [("Font: Bricolage Grotesque", "OFL.txt"), ("Icons: Phosphor", "Phosphor-MIT.txt")]:
        out.append(f"== {name}\n{(fonts / file).read_text('utf-8').strip()}\n")
    for name, text in OWN:
        out.append(f"== {name}\n{text}\n")
    for key, names in sorted(texts.items(), key=lambda x: sorted(x[1])[0].lower()):
        body = "\n".join(l if not l.startswith("== ") else " " + l for l in kept[key].split("\n"))
        out.append(f"== {', '.join(sorted(names, key=str.lower))}\n{body}\n")
    for licence, names in sorted(bare.items()):
        listed = "\n".join(sorted(names, key=str.lower))
        out.append(f"== Rust libraries under {licence}\nThese come without a text of their own:\n\n{listed}\n")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(out), "utf-8")
    print(f"{len(seen - members)} libraries, {len(out)} entries, {OUT.stat().st_size // 1024} KB")
    return 0


if __name__ == "__main__":
    sys.exit(main())

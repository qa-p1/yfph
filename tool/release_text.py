#!/usr/bin/env python3
"""Writes the text of a release: docs/release.md, with what docs/device-tests.md still has open in the place meant for it.

    tool/release_text.py <tag, like v1.0.0> <file to write>
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLACE = "<!-- open tests -->"
LIMIT = 120_000  # GitHub takes 125,000 letters.


def still_open(text):
    """The parts of docs/device-tests.md, one line each."""
    parts = re.findall(r"^## (?:[A-Z]\d+(?:[–-][A-Z]?\d+)?: )?(.+)$", text, re.M)
    return "\n".join(f"- {p.strip()}" for p in parts)


def text(tag, root=ROOT):
    def read(name):
        with open(os.path.join(root, "docs", name), encoding="utf-8") as f:
            return f.read()

    page = read("release.md")
    if page.count(PLACE) != 1:
        raise SystemExit(f"docs/release.md needs {PLACE} once")
    out = page.replace(PLACE, still_open(read("device-tests.md")) or "- Nothing is open.").replace("{tag}", tag)
    if len(out) > LIMIT:
        raise SystemExit("The text is too long for a release")
    return out


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    with open(sys.argv[2], "w", encoding="utf-8") as f:
        f.write(text(sys.argv[1]))

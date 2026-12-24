#!/usr/bin/env python3
"""Writes the source that AltStore and SideStore read, from the app file of a release.

    tool/altstore.py <yfph-ios-unsigned.ipa> <tag, like v1.0.0> <altstore.json> [--date 2026-12-24T10:00:00Z]

Everything about the app is read from the app itself, so the two cannot differ: AltStore refuses an app that asks for more than its
source says.
"""

import argparse
import datetime
import json
import os
import plistlib
import re
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "https://github.com/qa-p1/yfph"
RAW = "https://raw.githubusercontent.com/qa-p1/yfph"
ABOUT = """Your phone becomes the webcam, microphone, touchpad, keyboard, controller, control deck and second screen of your computer. Put yfph on the computer too, scan its code once, and tap what you need.

Everything goes straight from one device to the other, encrypted, over your own Wi-Fi or a cable. No account, no ads, nobody counting."""


def plists(ipa):
    """The app's Info.plist, and all of them with those of its extensions."""
    names = [n for n in ipa.namelist() if re.fullmatch(r"Payload/[^/]+\.app/(PlugIns/[^/]+\.appex/)?Info\.plist", n)]
    main = [n for n in names if "/PlugIns/" not in n]
    if len(main) != 1:
        raise SystemExit(f"There are {len(main)} apps in the file, not one")
    read = {n: plistlib.loads(ipa.read(n)) for n in names}
    return read[main[0]], list(read.values())


def entitlements(root):
    """What the app and its extensions are signed with. An unsigned app does not carry it, so it comes from where it is written."""
    out = set()
    for folder, _, files in os.walk(os.path.join(root, "ios")):
        for f in files:
            if f.endswith(".entitlements"):
                with open(os.path.join(folder, f), "rb") as p:
                    out |= set(plistlib.load(p))
    return sorted(out)


def changes(root, version):
    """What is new, from CHANGELOG.md."""
    with open(os.path.join(root, "CHANGELOG.md"), encoding="utf-8") as f:
        found = re.search(rf"^## {re.escape(version)}\b.*?$(.*?)(?=^## |\Z)", f.read(), re.M | re.S)
    if not found or not found[1].strip():
        raise SystemExit(f"CHANGELOG.md says nothing about {version}")
    return re.sub(r"[*`]", "", found[1].strip())


def source(path, tag, date, root=ROOT):
    with zipfile.ZipFile(path) as ipa:
        info, every = plists(ipa)
    version = info["CFBundleShortVersionString"]
    if tag != f"v{version}":
        raise SystemExit(f"The app is {version} and the release is {tag}")
    privacy = {}
    for p in every:
        for key, text in p.items():
            if key.startswith("NS") and key.endswith("UsageDescription"):
                privacy.setdefault(key, text)
    icon = f"{RAW}/{tag}/assets/icon/icon.png"
    return {
        "name": "yfph",
        "identifier": f"{info['CFBundleIdentifier']}.source",
        "subtitle": "Your phone is the hardware your computer is missing",
        "iconURL": icon,
        "website": REPO,
        "tintColor": "#2C4BE8",
        "apps": [
            {
                "name": info.get("CFBundleDisplayName", "yfph"),
                "bundleIdentifier": info["CFBundleIdentifier"],
                "developerName": "qa-p1",
                "subtitle": "Your phone is the hardware your computer is missing",
                "localizedDescription": ABOUT,
                "iconURL": icon,
                "tintColor": "#2C4BE8",
                "category": "utilities",
                "versions": [
                    {
                        "version": version,
                        "buildVersion": info["CFBundleVersion"],
                        "date": date,
                        "localizedDescription": changes(root, version),
                        "downloadURL": f"{REPO}/releases/download/{tag}/{os.path.basename(path)}",
                        "size": os.path.getsize(path),
                        "minOSVersion": info["MinimumOSVersion"],
                    }
                ],
                "appPermissions": {"entitlements": entitlements(root), "privacy": dict(sorted(privacy.items()))},
            }
        ],
        "news": [],
    }


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("ipa")
    a.add_argument("tag")
    a.add_argument("out")
    a.add_argument("--date", default=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"))
    o = a.parse_args()
    made = source(o.ipa, o.tag, o.date)
    with open(o.out, "w", encoding="utf-8") as f:
        json.dump(made, f, ensure_ascii=False, indent=2)
        f.write("\n")
    print(f"{o.out}: yfph {made['apps'][0]['versions'][0]['version']}", file=sys.stderr)

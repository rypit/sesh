#!/usr/bin/env python3
"""The cards' icon font (specs/035 FR-031 to FR-033, research R12).

Fetches Material Symbols Outlined (Apache-2.0) from Google's
material-design-icons repository at a pinned commit, checks its SHA-256,
instances the variable font at FILL 0, wght 400, GRAD 0, opsz 20, keeps
only the codepoints of the icons the cards use (the `Icon` enum in
crates/sesh-gateway-core/src/cards/model/icon.rs), drops the ligatures and
writes WOFF2, with its licence and source beside it:

  crates/sesh-gateway-core/assets/card-icons.woff2
  crates/sesh-gateway-core/assets/card-icons.LICENSE
  crates/sesh-gateway-core/assets/card-icons.SOURCE

Run by hand, never in CI or a build; the three files are committed and
nothing downloads the font at build or run time. Needs fontTools and
brotli (`pip install fonttools brotli`). A new icon: add its name to
ICONS and its variant to `Icon`, then run this again and commit the
three files.

Usage: scripts/subset-icons.py
"""

import hashlib
import io
import pathlib
import sys
import urllib.parse
import urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

REPO = "google/material-design-icons"
COMMIT = "10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7"
FONT = "variablefont/MaterialSymbolsOutlined[FILL,GRAD,opsz,wght].ttf"
CODEPOINTS = "variablefont/MaterialSymbolsOutlined[FILL,GRAD,opsz,wght].codepoints"
FONT_SHA256 = "f7837ba8573d9a7a74931618ced8307bc81f96d49af296bf6c8052c772ed5282"
AXES = {"FILL": 0, "wght": 400, "GRAD": 0, "opsz": 20}

# The names of `Icon`'s variants, in its order.
ICONS = [
    "mail",
    "calendar_month",
    "language",
    "event_repeat",
    "rss_feed",
    "verified_user",
    "psychology",
    "key",
    "password",
    "lock_open",
    "add_link",
    "edit_note",
    "warning",
    "schedule",
    "check_circle",
    "cancel",
    "pause_circle",
    "draft",
    "description",
    "picture_as_pdf",
    "image",
    "table",
    "folder_zip",
    "event",
    "expand_more",
    "smart_toy",
    "touch_app",
    "link_off",
    "partly_cloudy_day",
    "clear_day",
    "clear_night",
    "partly_cloudy_night",
    "cloud",
    "foggy",
    "rainy",
    "weather_snowy",
    "thunderstorm",
    "directions",
    "directions_car",
    "directions_walk",
    "straight",
    "turn_left",
    "turn_right",
    "turn_slight_left",
    "turn_slight_right",
    "turn_sharp_left",
    "turn_sharp_right",
    "u_turn_left",
    "roundabout_right",
    "merge",
    "fork_left",
    "fork_right",
    "flag",
]

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "crates/sesh-gateway-core/assets"


def raw(path):
    url = f"https://raw.githubusercontent.com/{REPO}/{COMMIT}/{urllib.parse.quote(path)}"
    with urllib.request.urlopen(url, timeout=120) as reply:
        return url, reply.read()


def main():
    font_url, font_bytes = raw(FONT)
    digest = hashlib.sha256(font_bytes).hexdigest()
    if digest != FONT_SHA256:
        sys.exit(f"{FONT}: sha256 {digest}, expected {FONT_SHA256}")
    _, points_bytes = raw(CODEPOINTS)
    _, licence = raw("LICENSE")

    points = {}
    for line in points_bytes.decode().splitlines():
        name, _, code = line.partition(" ")
        points.setdefault(name, int(code, 16))
    missing = [name for name in ICONS if name not in points]
    if missing:
        sys.exit(f"not in the codepoints file: {', '.join(missing)}")
    kept = [(name, points[name]) for name in ICONS]

    # Keep the upstream head.modified, so the same input gives the same bytes.
    font = TTFont(io.BytesIO(font_bytes), recalcTimestamp=False)
    font = instancer.instantiateVariableFont(font, AXES, updateFontNames=False)
    options = subset.Options()
    options.layout_features = []  # no ligatures: icons are drawn from codepoints
    options.flavor = "woff2"
    options.name_IDs = ["*"]
    options.notdef_outline = True
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=[code for _, code in kept])
    subsetter.subset(font)
    for table in ("GSUB", "GPOS", "GDEF"):
        if table in font:
            del font[table]
    out = ASSETS / "card-icons.woff2"
    font.flavor = "woff2"
    font.recalcTimestamp = False
    font.save(out)

    (ASSETS / "card-icons.LICENSE").write_bytes(licence)
    lines = [
        "Material Symbols Outlined, subset for sesh's cards (specs/035 FR-031 to FR-033).",
        "Licence: Apache-2.0 (card-icons.LICENSE, the upstream repository's LICENSE).",
        f"Upstream: https://github.com/{REPO}",
        f"Commit: {COMMIT}",
        f"File: {FONT}",
        f"URL: {font_url}",
        f"SHA-256: {FONT_SHA256}",
        "Axes: " + ", ".join(f"{axis} {value}" for axis, value in AXES.items()),
        "Kept: only the codepoints below; no ligatures (GSUB, GPOS and GDEF removed); WOFF2.",
        "Command: pip install fonttools brotli && scripts/subset-icons.py",
        f"Output SHA-256: {hashlib.sha256(out.read_bytes()).hexdigest()}",
        "Codepoints:",
    ]
    lines += [f"{name} {code:04x}" for name, code in kept]
    (ASSETS / "card-icons.SOURCE").write_text("\n".join(lines) + "\n")

    for name, code in kept:
        print(f"{name} {code:04x}")
    print(f"{out}: {out.stat().st_size} bytes", file=sys.stderr)


if __name__ == "__main__":
    main()

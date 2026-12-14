#!/usr/bin/env bash
# Writes deploy/searxng/engines.txt: every engine name the pinned SearXNG
# image ships, the names `[searxng] engines` in sesh.toml may use.
# Run it after changing the image in deploy/compose.yaml.
set -euo pipefail
cd "$(dirname "$0")/.."
image=$(sed -n 's/^ *image: \(searxng\/searxng:[^ ]*\)$/\1/p' deploy/compose.yaml)
[ -n "$image" ] || { echo "no searxng image in deploy/compose.yaml" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
docker run --rm --entrypoint cat "$image" /usr/local/searxng/searx/settings.yml >"$tmp/settings.yml"
{
  echo "# Every engine the pinned SearXNG image ships, by the name sesh.toml's"
  echo "# [searxng] engines takes, and how SearXNG ships it: on, disabled (off"
  echo "# until enabled) or inactive (left out, often for a missing API key or"
  echo "# a CAPTCHA). sesh turns on exactly the engines it is given."
  echo "# Written by scripts/searxng-engines.sh from:"
  echo "# image: $image"
  python3 -I - "$tmp/settings.yml" <<'PY'
import sys, yaml
for e in yaml.safe_load(open(sys.argv[1]))["engines"]:
    state = "inactive" if e.get("inactive") else "disabled" if e.get("disabled") else "on"
    print(f"{e['name']}\t{state}")
PY
} >deploy/searxng/engines.txt
echo "wrote deploy/searxng/engines.txt"

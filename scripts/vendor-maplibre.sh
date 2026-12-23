#!/bin/sh
# MapLibre GL JS for the map on a route card (specs/098, ADR 0095).
#
# Fetches the pinned release from the npm registry, checks the tarball's
# SHA-256, and copies the three files a card's map needs, with the
# licence, into crates/sesh-gateway-core/assets/maplibre/, and writes SOURCE
# with each file's SHA-256 (the gateway's tests check them).
#
# Run by hand, never in CI or a build; the files are committed and
# nothing downloads MapLibre at build or run time. A new version: change
# VERSION and TARBALL_SHA256, run this, and review the diff.
set -eu

VERSION=6.23.0
TARBALL_SHA256=ab117e84f5beeaba4eb87f47fc2971cc55f5ba4e00ab5914b2f81c3de5958f57
URL="https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-$VERSION.tgz"
FILES="maplibre-gl.mjs maplibre-gl-worker.mjs maplibre-gl.css"

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/crates/sesh-gateway-core/assets/maplibre"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

curl -fsSL -o "$tmp/maplibre.tgz" "$URL"
got=$(sha256sum "$tmp/maplibre.tgz" | cut -d' ' -f1)
if [ "$got" != "$TARBALL_SHA256" ]; then
  echo "maplibre-gl-$VERSION.tgz: sha256 $got, expected $TARBALL_SHA256" >&2
  exit 1
fi
tar -xzf "$tmp/maplibre.tgz" -C "$tmp"
mkdir -p "$out"
for f in $FILES; do cp "$tmp/package/dist/$f" "$out/$f"; done
cp "$tmp/package/LICENSE.txt" "$out/LICENSE.txt"
{
  echo "MapLibre GL JS, for the map on a route card (specs/098, ADR 0095)."
  echo "Licence: BSD-3-Clause, with the licences of the code it holds (LICENSE.txt)."
  echo "Upstream: https://github.com/maplibre/maplibre-gl-js"
  echo "Version: $VERSION"
  echo "URL: $URL"
  echo "Tarball SHA-256: $TARBALL_SHA256"
  echo "Command: scripts/vendor-maplibre.sh"
  echo "Files:"
  for f in $FILES; do echo "$f $(sha256sum "$out/$f" | cut -d' ' -f1)"; done
} > "$out/SOURCE"
ls -l "$out"

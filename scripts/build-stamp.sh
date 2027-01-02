#!/usr/bin/env bash
# The stamp of a build of sesh (specs/125, data-model.md): the checkout's
# commit, `+dirty-` and a hash of its uncommitted changes when it has any,
# or `none` with no git or outside a repository. The `sesh` command
# (crates/sesh-cli/build.rs), every image scripts/dev-images.sh builds
# and CI's images carry it, and `sesh setup`, `sesh up`, `sesh eval` and
# `sesh doctor` refuse a command and images from different builds.
# Usage: scripts/build-stamp.sh  (prints one line)
set -uo pipefail
cd "$(dirname "$0")/.." 2>/dev/null || { echo none; exit 0; }
commit=$(git rev-parse --verify -q HEAD 2>/dev/null) || { echo none; exit 0; }
changes=$(git status --porcelain 2>/dev/null) || { echo none; exit 0; }
if [ -z "$changes" ]; then
  echo "$commit"
  exit 0
fi
if command -v sha256sum >/dev/null 2>&1; then hash() { sha256sum; }
elif command -v shasum >/dev/null 2>&1; then hash() { shasum -a 256; }
else echo none; exit 0
fi
# What differs from HEAD, then each untracked, unignored file by name
# and content: the same edits give the same hash.
sum=$({
  git diff HEAD --binary
  git ls-files -z --others --exclude-standard | while IFS= read -r -d '' f; do
    printf '%s\n' "$f"
    cat -- "$f" 2>/dev/null
  done
} | hash | cut -c1-12)
echo "$commit+dirty-$sum"

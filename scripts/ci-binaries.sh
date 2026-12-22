#!/usr/bin/env bash
# Compiles sesh's image binaries into .ci/bin/, for
# `docker build --build-arg BINARIES=prebuilt` (deploy/sesh.Dockerfile).
# It runs the Dockerfile's own compiler image and cargo command, but
# outside a build, with cargo's target directory (.ci/target) and
# registry kept on the host: CI caches both, so a run compiles only what
# changed. Extra `docker run` arguments, such as a proxy's, go in
# SESH_CI_DOCKER_ARGS.
set -euo pipefail
cd "$(dirname "$0")/.."
image=$(awk '$1 == "FROM" && $2 ~ /^rust:/ { print $2; exit }' deploy/sesh.Dockerfile)
# The Dockerfile's cargo command, so the two can't drift apart.
build=$(grep -m1 -o 'cargo build --locked --release[^\\&]*' deploy/sesh.Dockerfile | sed 's/ *$//')
[ -n "$image" ] && [ -n "$build" ] || { echo "can't read the image or the cargo command from deploy/sesh.Dockerfile" >&2; exit 1; }
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
mkdir -p .ci/target .ci/bin "$cargo_home/registry" "$cargo_home/git"
# shellcheck disable=SC2086
docker run --rm -u "$(id -u):$(id -g)" ${SESH_CI_DOCKER_ARGS:-} \
  -e HOME=/tmp -e CARGO_TARGET_DIR=/src/.ci/target \
  -v "$PWD":/src -w /src \
  -v "$cargo_home/registry":/usr/local/cargo/registry \
  -v "$cargo_home/git":/usr/local/cargo/git \
  "$image" sh -c '
    # The image has one toolchain; rust-toolchain.toml is for the host.
    export RUSTUP_TOOLCHAIN="$(rustup toolchain list | head -1 | cut -d" " -f1)"
    '"$build"' &&
    cp .ci/target/release/sesh-gateway .ci/target/release/sesh-stub-llm \
       .ci/target/release/sesh-executor-supervisor \
       .ci/target/release/sesh-converter .ci/bin/'
ls -l .ci/bin

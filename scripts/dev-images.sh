#!/usr/bin/env bash
# Builds the dev images (sesh-stub-llm, -gateway, -executor, -runtime,
# -converter, -browser)
# for `make stack-test`; `inference` (test-only, specs/025) on request. Behind an HTTPS proxy (a cloud session),
# builds use the host's network and the proxy's CA as a build secret, so
# cargo, npm, apt and the model download work; elsewhere it is a plain
# `docker build`. Usage: scripts/dev-images.sh [name...]
set -euo pipefail
cd "$(dirname "$0")/.."
names=("$@")
[ ${#names[@]} -gt 0 ] || names=(stub gateway executor runtime converter browser)
args=()
proxy="${HTTPS_PROXY:-${https_proxy:-}}"
if [ -n "$proxy" ]; then
  # HTTPS only: the proxy refuses plain HTTP (405), and apt's http://
  # mirrors are reached directly over the host's network.
  args+=(--network host --build-arg "HTTPS_PROXY=$proxy" --build-arg "https_proxy=$proxy")
  for ca in "${SSL_CERT_FILE:-}" /root/.ccr/ca-bundle.crt; do
    if [ -n "$ca" ] && [ -f "$ca" ]; then args+=(--secret "id=proxy_ca,src=$ca"); break; fi
  done
fi
# Each image carries the checkout's build stamp (specs/125): `make
# setup` gives the one it also builds the command with; otherwise it is
# computed once here.
stamp="${SESH_BUILD:-$(scripts/build-stamp.sh)}"
for n in "${names[@]}"; do
  tag="sesh-$n:dev"; [ "$n" = stub ] && tag=sesh-stub-llm:dev
  # sesh's own images are targets of one Dockerfile, sharing one Rust
  # build (#37); the browser and the inference stack have their own.
  case "$n" in
    stub | gateway | executor | runtime | converter) file=(-f deploy/sesh.Dockerfile --target "$n") ;;
    *) file=(-f "deploy/$n.Dockerfile") ;;
  esac
  # The browser is rebuilt from fresh layers each time (specs/073 US6), so
  # its distribution's security fixes reach it; the others pin digests.
  fresh=(); [ "$n" = browser ] && fresh=(--pull --no-cache)
  echo "== $tag"
  # macOS's bash 3.2 calls an empty array unbound under `set -u`.
  docker build ${args[@]+"${args[@]}"} ${fresh[@]+"${fresh[@]}"} --label "org.sesh.build=$stamp" "${file[@]}" -t "$tag" .
done

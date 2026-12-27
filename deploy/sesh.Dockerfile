# sesh's own images, one target each (issue #37):
#   gateway   the trusted MCP server agents talk to (ADR 0004)
#   stub      the stub model server, for development and CI only (never a
#             household deployment)
#   executor  the untrusted per-agent executor: the adopted Code Mode
#             runtime in workerd, run by a small supervisor that restarts it
#             when a script overruns its deadline (ADR 0004). It holds no
#             secrets and its only route is the gateway.
#   runtime   the untrusted agent runtime, one per agent with a runtime:
#             the Agents SDK in workerd (specs/019, ADR 0027). Its only
#             routes are the gateway's agent port and the model router.
#   converter the untrusted converter, which reads every file for the
#             gateway (specs/106, ADR 0102): sesh's small server around
#             Tesseract, Poppler, ExifTool and libheif, with no network
#             but the gateway's and no secrets.
# They share one Rust build, so the workspace's dependencies compile once.
# Build from the repository root (or `make images`):
#   docker build -f deploy/sesh.Dockerfile --target gateway -t sesh-gateway:dev .

# Where the images take sesh's binaries from. `rust` (the default)
# compiles them in this build. `prebuilt` takes them from `.ci/bin/`,
# where scripts/ci-binaries.sh put them: the same compiler image and the
# same cargo command, run outside the build so cargo's own cache is kept
# between CI runs (a changed Cargo.lock no longer recompiles everything).
ARG BINARIES=rust

# Every workspace member's manifest and nothing else (specs/116: a feature
# is a crate of its own under crates/features/, so the members are not a
# fixed list). The stage is rebuilt whenever a source file changes, but
# the layer that copies from it below is keyed by what it copies, so the
# dependencies are rebuilt only when a manifest changes.
FROM rust:1.100-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS manifests
WORKDIR /src
COPY crates ./crates
RUN find crates -type f ! -name Cargo.toml -delete && find crates -type d -empty -delete

FROM rust:1.100-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# Dependencies first, in their own layer: it stays cached until a manifest
# or Cargo.lock changes, so a code change rebuilds only sesh's own crates.
# Every workspace member's manifest is needed; placeholder sources stand in.
# All three binaries build in one cargo run, so every build here resolves
# the same dependency features and nothing compiles twice.
COPY --from=manifests /src/crates ./crates
# A proxy's CA, only for local builds behind one (scripts/dev-images.sh);
# CI passes none.
RUN --mount=type=secret,id=proxy_ca,required=false \
    if [ -f /run/secrets/proxy_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/proxy_ca; fi; \
    for m in crates/*/Cargo.toml crates/features/*/Cargo.toml; do d=$(dirname "$m"); mkdir -p "$d/src" && echo 'fn main() {}' > "$d/src/main.rs" && : > "$d/src/lib.rs"; done \
 && cargo build --locked --release -p sesh-gateway -p sesh-stub-llm -p sesh-executor-supervisor -p sesh-converter \
 && rm -rf crates
COPY crates ./crates
# The chat app's page, which the gateway's program embeds (specs/123,
# `crates/sesh-gateway/src/app.rs`).
COPY app ./app
# COPY keeps the context's file times, which can be older than the
# placeholders: touch them so cargo rebuilds sesh's crates. Keep only the
# binaries in this layer.
RUN find crates -name '*.rs' -exec touch {} + \
 && cargo build --locked --release -p sesh-gateway -p sesh-stub-llm -p sesh-executor-supervisor -p sesh-converter \
 && mkdir /out \
 && cp target/release/sesh-gateway target/release/sesh-stub-llm \
       target/release/sesh-executor-supervisor target/release/sesh-converter /out/ \
 && rm -rf target

FROM scratch AS prebuilt
COPY .ci/bin/ /out/

FROM ${BINARIES} AS bins

# The executor's script runtime: the Code Mode bundle and workerd.
FROM node:26-trixie-slim@sha256:a74d637856659a6f5bb7e8e815a0c9c0be1901711ae0d0279c1e8a53e8d0c27e AS bundle
WORKDIR /src
COPY executor/package.json executor/package-lock.json ./
RUN --mount=type=secret,id=proxy_ca,required=false \
    if [ -f /run/secrets/proxy_ca ]; then export NODE_EXTRA_CA_CERTS=/run/secrets/proxy_ca; fi; \
    npm ci --no-audit --no-fund --ignore-scripts
COPY executor/src ./src
RUN npm run build \
 && cp "$(node -p 'require.resolve("@cloudflare/workerd-linux-" + (process.arch === "x64" ? "64" : "arm64") + "/bin/workerd")')" /workerd

# The agent runtime's bundle (specs/019): its tests and its bundle guard
# run here, so a failing test or an optional SDK module fails the build.
FROM node:26-trixie-slim@sha256:a74d637856659a6f5bb7e8e815a0c9c0be1901711ae0d0279c1e8a53e8d0c27e AS runtime-bundle
WORKDIR /src
COPY runtime/package.json runtime/package-lock.json ./
RUN --mount=type=secret,id=proxy_ca,required=false \
    if [ -f /run/secrets/proxy_ca ]; then export NODE_EXTRA_CA_CERTS=/run/secrets/proxy_ca; fi; \
    npm ci --no-audit --no-fund --ignore-scripts
COPY runtime/build.mjs runtime/guard.mjs ./
COPY runtime/src ./src
COPY runtime/test ./test
RUN npm test && npm run build

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS stub
COPY --from=bins /out/sesh-stub-llm /usr/local/bin/sesh-stub-llm
USER 65534:65534
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/sesh-stub-llm"]

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS gateway
# Behind a proxy (scripts/dev-images.sh), apt goes over HTTPS with the
# proxy's CA, for this step only; CI passes none and nothing changes.
RUN --mount=type=secret,id=proxy_ca,required=false,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
      sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
      echo 'Acquire::https::CAInfo "/run/secrets/proxy_ca";' > /etc/apt/apt.conf.d/99-proxy-ca; \
    fi; \
    apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* /etc/apt/apt.conf.d/99-proxy-ca \
 && sed -i 's|https://deb.debian.org|http://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources
COPY --from=bins /out/sesh-gateway /usr/local/bin/sesh-gateway
# Where files' bytes (specs/106, ADR 0102) and each person's folder
# (specs/119, ADR 0113) are kept: the gateway's own volume, mounted
# here, takes these folders and their owner when it is new.
RUN mkdir -p /var/lib/sesh/files /var/lib/sesh/folders \
 && chown -R 65534:65534 /var/lib/sesh && chmod -R 0700 /var/lib/sesh
USER 65534:65534
EXPOSE 7000 7001
ENTRYPOINT ["/usr/local/bin/sesh-gateway"]

# What the executor and the agent runtime share: Debian with a CA store
# and workerd, so each runtime adds only its bundle (specs/019 R9).
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS workerd-base
# workerd refuses to start without a system CA store, even though
# neither the executor nor a runtime has a route to the internet.
# Behind a proxy (scripts/dev-images.sh), apt goes over HTTPS with the
# proxy's CA, for this step only; CI passes none and nothing changes.
RUN --mount=type=secret,id=proxy_ca,required=false,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
      sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
      echo 'Acquire::https::CAInfo "/run/secrets/proxy_ca";' > /etc/apt/apt.conf.d/99-proxy-ca; \
    fi; \
    apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* /etc/apt/apt.conf.d/99-proxy-ca \
 && sed -i 's|https://deb.debian.org|http://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources
COPY --from=bundle /workerd /usr/local/bin/workerd

FROM workerd-base AS executor
COPY --from=bins /out/sesh-executor-supervisor /usr/local/bin/sesh-executor-supervisor
COPY --from=bundle /src/dist /opt/sesh-executor/dist
COPY executor/workerd.capnp.template /opt/sesh-executor/workerd.capnp.template
USER 65534:65534
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/sesh-executor-supervisor"]

# The agent runtime (specs/019, ADR 0027): three workers in one workerd,
# stateless, its only way out the gateway and the model router.
FROM workerd-base AS runtime
COPY runtime/workerd.capnp /opt/sesh-runtime/workerd.capnp
COPY --from=runtime-bundle /src/dist /opt/sesh-runtime/dist
USER 65534:65534
EXPOSE 8642
ENTRYPOINT ["/usr/local/bin/workerd", "serve", "/opt/sesh-runtime/workerd.capnp", "--experimental"]

# The converter (specs/106, ADR 0102): reads every file for the gateway.
# Tesseract (English, and its orientation check), Poppler, ExifTool (with
# the ZIP reader it needs for office files' properties) and libheif (with
# its HEVC decoder, for phone photos). No network but the gateway's, no
# secrets, a read-only root: the Compose file says so.
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS converter
RUN --mount=type=secret,id=proxy_ca,required=false,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
      sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
      echo 'Acquire::https::CAInfo "/run/secrets/proxy_ca";' > /etc/apt/apt.conf.d/99-proxy-ca; \
    fi; \
    apt-get update \
 && apt-get install -y --no-install-recommends \
      tesseract-ocr tesseract-ocr-eng tesseract-ocr-osd \
      poppler-utils \
      libimage-exiftool-perl libarchive-zip-perl \
      libheif-examples libheif-plugin-libde265 \
 && rm -rf /var/lib/apt/lists/* /etc/apt/apt.conf.d/99-proxy-ca \
 && sed -i 's|https://deb.debian.org|http://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources
COPY --from=bins /out/sesh-converter /usr/local/bin/sesh-converter
USER 65534:65534
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/sesh-converter"]

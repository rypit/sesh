# The sesh gateway: the trusted MCP server agents talk to (ADR 0004).
# Build from the repository root:
#   docker build -f deploy/gateway.Dockerfile -t sesh-gateway:dev .
FROM rust:1.100-slim-bookworm@sha256:bb875b0f8ce726053e259034848c471840e96bfe591fd52556178ae9a05e6126 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# Dependencies first, in their own layer: it stays cached until a manifest
# or Cargo.lock changes, so a code change rebuilds only sesh's own crates.
# Every workspace member's manifest is needed; placeholder sources stand in.
COPY crates/sesh-cli/Cargo.toml crates/sesh-cli/
COPY crates/sesh-core/Cargo.toml crates/sesh-core/
COPY crates/sesh-executor-supervisor/Cargo.toml crates/sesh-executor-supervisor/
COPY crates/sesh-gateway/Cargo.toml crates/sesh-gateway/
COPY crates/sesh-stub-llm/Cargo.toml crates/sesh-stub-llm/
# A proxy's CA, only for local builds behind one (scripts/dev-images.sh);
# CI passes none.
RUN --mount=type=secret,id=proxy_ca,required=false \
    if [ -f /run/secrets/proxy_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/proxy_ca; fi; \
    for d in crates/*/; do mkdir -p "$d/src" && echo 'fn main() {}' > "$d/src/main.rs" && : > "$d/src/lib.rs"; done \
 && cargo build --locked --release -p sesh-gateway \
 && rm -rf crates/*/src
COPY crates ./crates
# COPY keeps the context's file times, which can be older than the
# placeholders: touch them so cargo rebuilds sesh's crates. Keep only the
# binary in this layer.
RUN find crates -name '*.rs' -exec touch {} + \
 && cargo build --locked --release -p sesh-gateway \
 && cp target/release/sesh-gateway /sesh-gateway \
 && rm -rf target

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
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
COPY --from=build /sesh-gateway /usr/local/bin/sesh-gateway
USER 65534:65534
EXPOSE 7000 7001
ENTRYPOINT ["/usr/local/bin/sesh-gateway"]

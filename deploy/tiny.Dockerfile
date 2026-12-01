# The tiny inference stack (specs/025, ADR 0032): TEST-ONLY. llama.cpp's
# server with four tiny models baked in (chat, embedding, reranking,
# vision; deploy/tiny/MODELS.md), so stub-mode tests can exercise real
# inference through the alias router. It is never part of a household's
# stack: only deploy/compose.tiny.yaml names it.
#
#   docker build -f deploy/tiny.Dockerfile -t sesh-tiny:dev .
#
# It holds no secrets and stores nothing; only the router reaches it.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS models
# Behind a proxy (scripts/dev-images.sh), apt goes over HTTPS with the
# proxy's CA, for this step only; CI passes none and nothing changes.
RUN --mount=type=secret,id=proxy_ca,required=false,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
      sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
      echo 'Acquire::https::CAInfo "/run/secrets/proxy_ca";' > /etc/apt/apt.conf.d/99-proxy-ca; \
    fi; \
    apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates \
 && rm -rf /var/lib/apt/lists/* /etc/apt/apt.conf.d/99-proxy-ca \
 && sed -i 's|https://deb.debian.org|http://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources
COPY deploy/tiny/models.sha256 /models.sha256
# Each file from its repository at a pinned revision (deploy/tiny/MODELS.md).
RUN --mount=type=secret,id=proxy_ca,required=false \
    ca=; if [ -f /run/secrets/proxy_ca ]; then ca="--cacert /run/secrets/proxy_ca"; fi; \
    mkdir /models && cd /models \
 && get() { curl -fsSL --retry 5 $ca -o "$3" "https://huggingface.co/$1/resolve/$2/$3"; } \
 && get bartowski/SmolLM2-135M-Instruct-GGUF 09816acd5d99df7be770d85ea30822623dab342c SmolLM2-135M-Instruct-Q4_K_M.gguf \
 && get second-state/All-MiniLM-L6-v2-Embedding-GGUF 544f204f2eaa2d71361ffc74d6df7170285b286a all-MiniLM-L6-v2-Q8_0.gguf \
 && get gpustack/jina-reranker-v1-tiny-en-GGUF 34fdafe5a08b64246bcbfdbf0b8a23f818baf8e3 jina-reranker-v1-tiny-en-Q8_0.gguf \
 && get ggml-org/SmolVLM-256M-Instruct-GGUF b9e4379657e1450d04d02eec8e345667265b0a00 SmolVLM-256M-Instruct-Q8_0.gguf \
 && get ggml-org/SmolVLM-256M-Instruct-GGUF b9e4379657e1450d04d02eec8e345667265b0a00 mmproj-SmolVLM-256M-Instruct-Q8_0.gguf \
 && grep -v '^#' /models.sha256 | sha256sum -c -

FROM ghcr.io/ggml-org/llama.cpp:server@sha256:11db9939fa0e13f9710791550f6f1b9601ebb9a4c70d63b6aae828d69bb82e6f
COPY --from=models /models /models
COPY deploy/tiny/start.sh /start.sh
ENV HOME=/tmp LLAMA_CACHE=/tmp
USER 10001:10001
EXPOSE 8001 8002 8003 8004
HEALTHCHECK NONE
ENTRYPOINT ["/start.sh"]

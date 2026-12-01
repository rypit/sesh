#!/bin/sh
# Starts one llama.cpp server per tiny model (specs/025 research R1, R2)
# and stops the container if any of them stops.
set -eu
S=/app/llama-server
M=/models
common="--host 0.0.0.0 --threads ${INFERENCE_THREADS:-2} --no-webui"
# One model for chat and for images (agent-main and sesh-vision).
$S -m $M/SmolVLM-256M-Instruct-Q8_0.gguf --mmproj $M/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf --port 8001 --jinja -c 8192 $common &
$S -m $M/all-MiniLM-L6-v2-Q8_0.gguf --port 8002 --embedding --pooling mean $common &
$S -m $M/jina-reranker-v1-tiny-en-Q8_0.gguf --port 8003 --reranking $common &
# POSIX sh has no `wait -n`: poll, and leave when one is gone.
while :; do
  for p in $(jobs -p); do
    kill -0 "$p" 2>/dev/null || exit 1
  done
  sleep 2
done

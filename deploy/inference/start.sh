#!/bin/sh
# Starts one llama.cpp server per tiny model (specs/025 research R1, R2)
# and stops the container if any of them stops.
set -eu
S=/app/llama-server
M=/models
common="--host 0.0.0.0 --threads ${INFERENCE_THREADS:-2} --no-webui"
# One model for chat and for images (agent-main and sesh-vision).
# `-n 1024`: a reply that names no limit of its own (an agent's turn
# through the runtime does not) ends after 1024 tokens with a `length`
# finish. Left unbounded, this tiny model once looped for 7,642 tokens,
# past the router's and the tests' 120 s. A request's own `max_tokens`
# still wins: the tests ask for at most 64, and an agent turn's reply,
# tool calls included, needs a few hundred. This image only; the
# inference_stack tests guard it (`chat_replies_have_a_default_limit`).
$S -m $M/SmolVLM-256M-Instruct-Q8_0.gguf --mmproj $M/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf --port 8001 --jinja -c 8192 -n 1024 $common &
# Multilingual, as a household's embedding model should be (specs/027).
$S -m $M/multilingual-e5-small-q8_0.gguf --port 8002 --embedding --pooling mean $common &
$S -m $M/jina-reranker-v1-tiny-en-Q8_0.gguf --port 8003 --reranking $common &
# POSIX sh has no `wait -n`: poll, and leave when one is gone.
while :; do
  for p in $(jobs -p); do
    kill -0 "$p" 2>/dev/null || exit 1
  done
  sleep 2
done

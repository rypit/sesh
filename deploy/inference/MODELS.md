# The inference stack's parts

Test-only (specs/025, ADR 0032). Each model is a public model from
Hugging Face, pinned to a revision and checked by hash at build
(`models.sha256`). Licences are those of the pinned revisions, read on
2026-12-01.

| Job | File | Repository | Revision | Made from | Licence |
| --- | --- | --- | --- | --- | --- |
| chat and vision | `SmolVLM-256M-Instruct-Q8_0.gguf`, `mmproj-SmolVLM-256M-Instruct-Q8_0.gguf` | `ggml-org/SmolVLM-256M-Instruct-GGUF` | `b9e4379657e1450d04d02eec8e345667265b0a00` | `HuggingFaceTB/SmolVLM-256M-Instruct` | Apache-2.0 |
| embedding | `multilingual-e5-small-q8_0.gguf` | `TwinSunsLLC/multilingual-e5-small-gguf` | `b6cac9615d4ecce28d7f22539b7322d695fc2886` | `intfloat/multilingual-e5-small` | MIT |
| reranking | `jina-reranker-v1-tiny-en-Q8_0.gguf` | `gpustack/jina-reranker-v1-tiny-en-GGUF` | `34fdafe5a08b64246bcbfdbf0b8a23f818baf8e3` | `jinaai/jina-reranker-v1-tiny-en` | Apache-2.0 |

The server is llama.cpp's (`ghcr.io/ggml-org/llama.cpp:server`, MIT),
pinned by digest in `deploy/inference.Dockerfile`.

To change a model: change its repository, revision and file in the
Dockerfile, its hash here and in `models.sha256`, and this table; then
run `make stack-test STACK_TESTS=inference_stack`.

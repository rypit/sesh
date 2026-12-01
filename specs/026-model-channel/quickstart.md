# Quickstart: the gateway's model channel

```sh
make images IMAGES="stub gateway executor runtime inference"
SESH_INFERENCE_STACK=all sesh up
SESH_INFERENCE_STACK=all sesh doctor     # model-channel: three checks answer
sesh audit --connector model             # a row per call, no content
```

On a household's stack, `sesh-vision` follows `agent-main` unless
`sesh.toml` names another model for it; `sesh-embed` and `sesh-rerank`
are added to `[aliases]` when specs/027 needs them.

Automated: `make check`, then `make stack-test STACK_TESTS=channel_stack`
and `network_stack`.

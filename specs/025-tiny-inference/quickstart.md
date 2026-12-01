# Quickstart: the tiny inference stack

```sh
make images IMAGES="stub gateway executor runtime tiny"
SESH_TINY=all sesh up            # stub mode only
```

With the router's master key (from the stack's secrets):

```sh
curl -s localhost:4000/v1/embeddings -H "authorization: Bearer $KEY" \
  -H 'content-type: application/json' \
  -d '{"model":"sesh-embed","input":["a cat","a feline"]}'
curl -s localhost:4000/v1/rerank -H "authorization: Bearer $KEY" \
  -H 'content-type: application/json' \
  -d '{"model":"sesh-rerank","query":"oil level","documents":["ferry times","check the dipstick"]}'
```

`sesh up` without `SESH_TINY` is exactly as before.

Automated: `make check`, then `make stack-test STACK_TESTS=tiny_stack`
and `make stack-test STACK_TESTS=production_stack`.

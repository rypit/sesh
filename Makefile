# sesh developer commands. `make check` runs everything that needs no
# running stack; `make stack-test` starts the stack with the stub model
# server and runs the stack tests (needs Docker).

COMPOSE_FILES := -f deploy/compose.yaml -f deploy/compose.stub.yaml -f deploy/compose.relax.yaml

.PHONY: check fmt clippy test deny npm-check diagram compose-config no-instance-data no-old-runtime no-inference-stack-in-production stack-test images

check: fmt clippy test deny npm-check diagram compose-config no-instance-data no-old-runtime no-inference-stack-in-production

fmt:
	cargo fmt --all --check

clippy:
	cargo clippy --locked --workspace --all-targets -- -D warnings

test:
	cargo test --locked --workspace

deny:
	cargo deny check

# The executor's and the agent runtime's npm packages: licences, the Node
# version, advisories and the runtime's imports,
# like cargo-deny for the Rust side (#38).
npm-check:
	python3 -I scripts/npm-check.py

diagram:
	python3 scripts/render-architecture.py --check

compose-config:
	mkdir -p target/compose-check
	touch target/compose-check/litellm.yaml
	printf '%s\n' POSTGRES_PASSWORD=x LITELLM_MASTER_KEY=x LITELLM_SALT_KEY=x WEBUI_SECRET_KEY=x \
	  WEBUI_ADMIN_EMAIL=x WEBUI_ADMIN_PASSWORD=x GATEWAY_DB_PASSWORD=x SEARXNG_SECRET=x \
	  INFISICAL_ENCRYPTION_KEY=x INFISICAL_AUTH_SECRET=x INFISICAL_SETUP_TOKEN=x NTFY_GATEWAY_PASSWORD=x \
	  SESH_GATEWAY_ADMIN_TOKEN=x PAPERLESS_ADMIN_PASSWORD=x PAPERLESS_SECRET_KEY=x MINIFLUX_ADMIN_PASSWORD=x MINIFLUX_DB_PASSWORD=x \
	  OPENWEBUI_DB_PASSWORD=x LITELLM_DB_PASSWORD=x INFISICAL_DB_PASSWORD=x PAPERLESS_DB_PASSWORD=x \
	  REDIS_OPENWEBUI_PASSWORD=x REDIS_INFISICAL_PASSWORD=x REDIS_PAPERLESS_PASSWORD=x > target/compose-check/secrets.env
	SESH_DATA_DIR=$(CURDIR)/target/compose-check SESH_WEBUI_PORT=3000 SESH_ROUTER_PORT=4000 \
	  SESH_WEBUI_CSP="img-src 'self'" docker compose --env-file target/compose-check/secrets.env $(COMPOSE_FILES) config -q
	# With the test-only inference stack overlay (specs/025).
	SESH_DATA_DIR=$(CURDIR)/target/compose-check SESH_WEBUI_PORT=3000 SESH_ROUTER_PORT=4000 \
	  SESH_WEBUI_CSP="img-src 'self'" docker compose --env-file target/compose-check/secrets.env $(COMPOSE_FILES) -f deploy/compose.inference.yaml config -q
	SESH_EVAL_DIR=$(CURDIR)/target/compose-check SESH_EVAL_NTFY_GATEWAY_PASSWORD=x docker compose -f deploy/eval/compose.yaml config -q

# specs/019 FR-017: the agent runtime ADR 0012 adopted, which ADR 0027
# replaced, is named nowhere in the repository. The pattern's character
# class keeps this file from matching itself.
no-old-runtime:
	@if git ls-files -z | xargs -0 grep -il 'herm[e]s' --; then \
	  echo "the files above name the previous agent runtime; say \"the agent runtime\" (specs/019 FR-017)" >&2; exit 1; fi

# specs/025 FR-011 (ADR 0032): the test-only inference stack is named
# only by its own overlay, never by a file a household's stack is made from.
no-inference-stack-in-production:
	@if grep -lE 'sesh-inference|compose\.inference|SESH_INFERENCE_STACK|^  inference:' deploy/compose.yaml deploy/compose.stub.yaml deploy/compose.relax.yaml; then \
	  echo "the files above name the test-only inference stack; only deploy/compose.inference.yaml may (specs/025 FR-011)" >&2; exit 1; fi

# Fails if instance data (secrets or rendered config) is ever committed (ADR 0003).
no-instance-data:
	@if git ls-files | grep -E '(^|/)(secrets\.env|litellm\.yaml|sesh\.toml)$$'; then \
	  echo "instance data is tracked in git; remove it" >&2; exit 1; fi

# The dev images the stack tests use (stub, gateway, executor, runtime, browser,
# embed), or some of them: make images IMAGES="gateway stub".
IMAGES ?=
images:
	scripts/dev-images.sh $(IMAGES)

# STACK_TESTS picks stack tests by name, space-separated (CI runs one per
# job), e.g.
#   make stack-test STACK_TESTS="secrets_stack feeds_stack"
# A name matches the test in its module (`feeds::feeds_stack`); no stack
# test's name is part of another's (the CI guard checks). Running no test
# fails: a name that matches nothing must not pass.
STACK_TESTS ?=
stack-test:
	@mkdir -p target
	bash -o pipefail -c 'cargo test --locked -p sesh-cli --test stack -- --ignored --test-threads=1 $(STACK_TESTS) 2>&1 | tee target/stack-test.log'
	@if grep -q '^running 0 tests' target/stack-test.log; then \
	  echo "no stack test matched: $(STACK_TESTS)" >&2; exit 1; fi

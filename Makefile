# sesh developer commands. `make check` runs everything that needs no
# running stack; `make stack-test` starts the stack with the stub model
# server and runs the stack tests (needs Docker).

COMPOSE_FILES := -f deploy/compose.yaml -f deploy/compose.stub.yaml -f deploy/compose.relax.yaml

.PHONY: check fmt clippy test test-db test-db-stop deny npm-check app-test vulnhunter-check pinned-skills-check diagram compose-config no-instance-data no-old-runtime no-inference-stack-in-production no-test-kit-in-the-program stack-test images setup screenshots screenshots-check

check: fmt clippy test deny npm-check app-test vulnhunter-check pinned-skills-check diagram compose-config no-instance-data no-old-runtime no-inference-stack-in-production no-test-kit-in-the-program

fmt:
	cargo fmt --all --check

clippy:
	cargo clippy --locked --workspace --all-targets -- -D warnings

test:
	cargo test --locked --workspace

deny:
	cargo deny check

# specs/037 (ADR 0043 d23): a Postgres for the kernel, conformance and
# feature tests: the stack's own pinned pgvector image (read from
# deploy/compose.yaml, never pinned twice) on 127.0.0.1:55432, its data
# on tmpfs. `sesh-test` is a fixed local test password, not a secret.
# Each test takes a fresh database from it (core/testing.rs).
TEST_DB_IMAGE := $(shell sed -n 's|^ *image: *\(pgvector/pgvector:[^ ]*\).*|\1|p' deploy/compose.yaml | head -n 1)
test-db:
	@test -n "$(TEST_DB_IMAGE)" || { echo "no pgvector image in deploy/compose.yaml" >&2; exit 1; }
	-@docker container rm --force sesh-test-db >/dev/null 2>&1
	docker run -d --name sesh-test-db -e POSTGRES_PASSWORD=sesh-test \
	  -p 127.0.0.1:55432:5432 --tmpfs /var/lib/postgresql/data $(TEST_DB_IMAGE) >/dev/null
	@for i in $$(seq 1 60); do \
	  if docker exec sesh-test-db pg_isready -q -h 127.0.0.1 -U postgres; then echo "sesh-test-db is ready on 127.0.0.1:55432"; exit 0; fi; \
	  sleep 1; \
	done; docker logs sesh-test-db >&2; echo "sesh-test-db did not start" >&2; exit 1

test-db-stop:
	-docker container rm --force sesh-test-db

# The executor's and the agent runtime's npm packages: licences, the Node
# version, advisories and the runtime's imports,
# like cargo-deny for the Rust side (#38).
npm-check:
	python3 -I scripts/npm-check.py

# The chat app's page (specs/123, ADR 0117): its pure modules tested
# with Node's own runner, no package.
app-test:
	node --test app/test/*.test.js

# The checks scripts/vulnhunter.py makes on what the weekly scan writes
# (ADR 0075): findings, duplicates and the size and place of a fix.
vulnhunter-check:
	python3 -I scripts/vulnhunter.py selftest

# The pin of each skill set sesh fetches from someone else, and the fetch's
# refusals (ADR 0106), on fixture repositories: no network.
pinned-skills-check:
	python3 -I scripts/pinned-skills.py selftest

diagram:
	python3 scripts/render-architecture.py --check

compose-config:
	mkdir -p target/compose-check
	touch target/compose-check/litellm.yaml
	printf '%s\n' POSTGRES_PASSWORD=x LITELLM_MASTER_KEY=x LITELLM_SALT_KEY=x \
	  GATEWAY_DB_PASSWORD=x SWEEPER_DB_PASSWORD=x SEARXNG_SECRET=x \
	  INFISICAL_ENCRYPTION_KEY=x INFISICAL_AUTH_SECRET=x INFISICAL_SETUP_TOKEN=x NTFY_GATEWAY_PASSWORD=x \
	  SESH_GATEWAY_ADMIN_TOKEN=x MINIFLUX_ADMIN_PASSWORD=x MINIFLUX_DB_PASSWORD=x \
	  LITELLM_DB_PASSWORD=x INFISICAL_DB_PASSWORD=x \
	  REDIS_INFISICAL_PASSWORD=x > target/compose-check/secrets.env
	SESH_DATA_DIR=$(CURDIR)/target/compose-check SESH_APP_PORT=31337 SESH_ROUTER_PORT=4000 \
	  docker compose --env-file target/compose-check/secrets.env $(COMPOSE_FILES) config -q
	# With the test-only inference stack overlay (specs/025).
	SESH_DATA_DIR=$(CURDIR)/target/compose-check SESH_APP_PORT=31337 SESH_ROUTER_PORT=4000 \
	  docker compose --env-file target/compose-check/secrets.env $(COMPOSE_FILES) -f deploy/compose.inference.yaml config -q
	SESH_EVAL_DIR=$(CURDIR)/target/compose-check SESH_EVAL_NTFY_GATEWAY_PASSWORD=x SESH_EVAL_DB_PASSWORD=x SESH_EVAL_GATEWAY_DB_PASSWORD=x SESH_EVAL_SWEEPER_DB_PASSWORD=x \
	  docker compose -f deploy/eval/compose.yaml config -q
	# With the eval's executor (`sesh eval` unless `--no-scripts`, ADR 0097 d4).
	SESH_EVAL_DIR=$(CURDIR)/target/compose-check SESH_EVAL_NTFY_GATEWAY_PASSWORD=x SESH_EVAL_DB_PASSWORD=x SESH_EVAL_GATEWAY_DB_PASSWORD=x SESH_EVAL_SWEEPER_DB_PASSWORD=x \
	  docker compose -f deploy/eval/compose.yaml -f deploy/eval/compose.scripts.yaml config -q
	# With the eval's own router (test-only, ADR 0043 d34).
	SESH_EVAL_DIR=$(CURDIR)/target/compose-check SESH_EVAL_NTFY_GATEWAY_PASSWORD=x SESH_EVAL_DB_PASSWORD=x SESH_EVAL_GATEWAY_DB_PASSWORD=x SESH_EVAL_SWEEPER_DB_PASSWORD=x \
	  SESH_EVAL_LITELLM_MASTER_KEY=x SESH_EVAL_LITELLM_SALT_KEY=x SESH_EVAL_LITELLM_DB_PASSWORD=x \
	  docker compose -f deploy/eval/compose.yaml -f deploy/eval/compose.router.yaml config -q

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

# specs/116 FR-013, FR-014 (ADR 0110): the gateway's program is built
# without the core's test kit and without any feature's seed. Cargo says
# what an ordinary build of it is made from, each crate with the features
# switched on; none of sesh's own may have `testing`, which only a
# crate's [dev-dependencies] switch on.
no-test-kit-in-the-program:
	@out=$$(cargo tree --locked -p sesh-gateway -e normal,build --prefix none -f '{p} {f}') || exit 1; \
	if printf '%s\n' "$$out" | grep -E '^sesh-' | grep -w testing; then \
	  echo "the crates above are built into sesh-gateway with testing switched on; only [dev-dependencies] may (specs/116 FR-014)" >&2; exit 1; fi; \
	printf '%s\n' "$$out" | grep -q '^sesh-gateway-core ' || { echo "cargo tree lists no sesh-gateway-core: this guard no longer checks anything" >&2; exit 1; }

# Fails if instance data (secrets or rendered config) is ever committed (ADR 0003).
no-instance-data:
	@if git ls-files | grep -E '(^|/)(secrets\.env|litellm\.yaml|sesh\.toml)$$'; then \
	  echo "instance data is tracked in git; remove it" >&2; exit 1; fi
	@# specs/119 (ADR 0113, ADR 0003): a person's folder lives under the
	@# folders root on the gateway's volume, never in this repository.
	@if git ls-files | grep -E '(^|/)(memory/MEMORY\.md|memory/(people|subjects|daily-notes)/[^/]+\.md|schedules/[^/]+/(schedule|state|log)\.md|skills/[^/]+\.md)$$'; then \
	  echo "a person's folder is tracked in git; remove it" >&2; exit 1; fi

# The dev images the stack tests use (stub, gateway, executor, runtime, browser),
# or some of them: make images IMAGES="gateway stub".
IMAGES ?=
images:
	scripts/dev-images.sh $(IMAGES)

# Builds every one of sesh's images and the `sesh` command from this
# checkout with one build stamp, then runs that command's guided setup
# (specs/123): after a pull, the way to set up or upgrade. `make setup
# STUB=1` sets up stub mode. A failed build stops it before the setup.
STUB ?=
SESH_BIN ?= $(or $(CARGO_HOME),$(HOME)/.cargo)/bin/sesh
setup: STAMP := $(shell scripts/build-stamp.sh)
setup:
	SESH_BUILD="$(STAMP)" scripts/dev-images.sh
	SESH_BUILD="$(STAMP)" cargo install --locked --force --path crates/sesh-cli
	"$(SESH_BIN)" setup$(if $(STUB), --stub)

# Card screenshots (specs/035 US6, contracts/screenshots.md): the
# gateway's example writes every card fixture as a page into target/,
# then scripts/card-gallery/shoot.mjs shoots them in Chromium inside the
# Playwright image, pinned by digest at the version the lockfile pins
# (scripts/npm-check.py checks they match). scripts/card-gallery/app.mjs
# then shoots the chat app's screens (specs/123 T054) into
# docs/screenshots/app, serving app/ as it is, answering its /api with
# fixed JSON and showing one gallery card in its frame. No stack.
# Behind an HTTPS proxy (a cloud session), npm ci reaches the registry
# through it, trusting its CA.
PLAYWRIGHT_IMAGE := mcr.microsoft.com/playwright:v1.65.1-noble@sha256:1507cbfc550a63a6b7396791ca4f00df17beb56342d2447b3f106c306f525579
GALLERY := target/card-gallery
GALLERY_HTTPS_PROXY := $(or $(HTTPS_PROXY),$(https_proxy))
GALLERY_PROXY_CA := $(firstword $(wildcard $(SSL_CERT_FILE) /root/.ccr/ca-bundle.crt))
GALLERY_NET := $(if $(GALLERY_HTTPS_PROXY),--network host -e HTTPS_PROXY=$(GALLERY_HTTPS_PROXY) \
  $(if $(GALLERY_PROXY_CA),-v $(GALLERY_PROXY_CA):/tmp/proxy-ca.crt:ro -e NODE_EXTRA_CA_CERTS=/tmp/proxy-ca.crt))
screenshots:
	rm -rf $(GALLERY)
	mkdir -p $(GALLERY)/pages docs/screenshots/cards docs/screenshots/app
	cargo run --locked -q -p sesh-features --example card-gallery -- $(GALLERY)/pages
	docker run --rm --init --ipc=host --user "$$(id -u):$$(id -g)" -e HOME=/tmp $(GALLERY_NET) \
	  -v "$(CURDIR):/repo" -w /tmp $(PLAYWRIGHT_IMAGE) sh -euc '\
	    cp /repo/scripts/card-gallery/package.json /repo/scripts/card-gallery/package-lock.json /repo/scripts/card-gallery/shoot.mjs /repo/scripts/card-gallery/app.mjs /tmp/; \
	    npm ci --ignore-scripts --no-audit --no-fund --no-update-notifier --loglevel=error; \
	    node shoot.mjs /repo/$(GALLERY)/pages /repo/docs/screenshots/cards; \
	    node app.mjs /repo/app /repo/deploy/app/theme.css /repo/$(GALLERY)/pages/weather/forecast.html /repo/docs/screenshots/app'

# Twice, byte for byte (FR-028), then against what is committed (FR-029):
# a changed, missing or extra screenshot fails.
screenshots-check:
	$(MAKE) screenshots
	rm -rf $(GALLERY)-first
	mkdir -p $(GALLERY)-first
	cp -a docs/screenshots/cards docs/screenshots/app $(GALLERY)-first/
	$(MAKE) screenshots
	diff -r $(GALLERY)-first/cards docs/screenshots/cards
	diff -r $(GALLERY)-first/app docs/screenshots/app
	@if [ -n "$$(git status --porcelain --untracked-files=all -- docs/screenshots/cards docs/screenshots/app)" ]; then \
	  git status --short --untracked-files=all -- docs/screenshots/cards docs/screenshots/app; \
	  echo "docs/screenshots differs from what the cards and the chat app draw: run make screenshots and commit it (specs/035 FR-029, specs/123 T054)" >&2; exit 1; fi

# STACK_TESTS picks stack tests by name, space-separated: each is one
# group, one stack start (crates/sesh-cli/tests/stack/main.rs), and CI
# runs one group a job, e.g.
#   make stack-test STACK_TESTS=household_stack
#   make stack-test STACK_TESTS="inference_stack browser_chrome_stack"
# A name matches the test in its module (`strict::strict_stack`); no stack
# test's name is part of another's (the CI guard checks). Running no test
# fails: a name that matches nothing must not pass. SESH_STACK_KEEP=1
# leaves the stack running and SESH_STACK_DIR=<dir> reuses it, for a
# developer's loop. Each group rotates one secret per way of applying a
# new value; SESH_STACK_ROTATIONS=all rotates every secret, as CI does on
# pushes to main and on manual runs.
STACK_TESTS ?=
stack-test:
	@mkdir -p target
	bash -o pipefail -c 'cargo test --locked -p sesh-cli --test stack -- --ignored --test-threads=1 $(STACK_TESTS) 2>&1 | tee target/stack-test.log'
	@if grep -q '^running 0 tests' target/stack-test.log; then \
	  echo "no stack test matched: $(STACK_TESTS)" >&2; exit 1; fi

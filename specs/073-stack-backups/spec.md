# Spec: The stack's ways out, its images and its backups

- **Feature**: 073-stack-backups
- **Date**: 2026-12-13
- **Threat model**: findings F13, F14, F22, F23, F24, F27, and F25's Miniflux part
- **Decision**: ADR 0071 (amends ADR 0011, 0024, 0025, 0052, 0063)
- **Owner's decision**: "5 ok": backups are encrypted by default with a
  passphrase the operator keeps outside the data folder, and the
  Infisical key stays out of backups.

## Why

- **F13.** LiteLLM, ntfy, SearXNG and Miniflux each sat on an edge
  network: the internet, the household's network, the tailnet and the
  host. One compromised service could send out what it holds anywhere.
  Each needs much less: LiteLLM one inference server, ntfy one push
  upstream, SearXNG and Miniflux public web servers on 80 and 443.
- **F25 (Miniflux).** Miniflux checks private addresses itself, but
  could still reach the household's own public address or any port.
- **F14.** `sesh backup` wrote every secret, the Infisical database and
  the key that decrypts it, and the browsers' cookies, unencrypted, and
  restore trusted checksums anyone could recompute.
- **F22.** `sesh up` handed the operator's whole shell to `docker
  compose`, so any variable a Compose file reads, image overrides
  included, came from whatever the shell held.
- **F23.** Every router key reached every path LiteLLM serves, and
  LiteLLM would fetch a picture named by a remote `image_url`.
- **F24.** Open WebUI's policy has no `default-src` or `script-src`.
- **F27.** Three GitHub Actions were pinned by tag; npm install scripts
  ran in image builds; `runtime/` had no Dependabot entry; `sesh up`
  ran the schema of whatever `sesh-gateway:dev` named at that moment as
  Postgres's superuser; Chromium was as old as the last rebuild, which
  Docker's layer cache could keep forever.

## User stories

### US1 Each service reaches only what it needs (F13, F25)

1. LiteLLM, ntfy, SearXNG and Miniflux are on internal networks only.
2. LiteLLM's loopback port is held by a forwarder, `router-port`, and
   ntfy's by `ntfy-port` (as Open WebUI's is, specs/054).
3. LiteLLM reaches the inference server only through `router-out`, a
   forwarder to the one address in `sesh.toml`, written into the
   generated overlay for a household (a test stack's inference is a
   stack service). An `http` server's host in `litellm.yaml` becomes
   `router-out`; `host.docker.internal` keeps its name, which
   `router-out` carries on LiteLLM's side and looks up in its own
   hosts file, so a server checking the `Host` header (Ollama's
   loopback check) sees what it saw before. `sesh up` refuses an
   `https` server elsewhere, and an IPv6 address, saying why.
4. ntfy, SearXNG and Miniflux each go out through their own proxy
   (`ntfy-out`, `searxng-out`, `feeds-out`): `sesh-gateway proxy`, an
   HTTP proxy that allows only the places it was started with.
   - `ntfy-out` allows exactly the upstream in `sesh.toml`
     (`https://ntfy.sh` by default) on its port, and nothing when there
     is none.
   - `searxng-out` and `feeds-out` allow any public address on ports
     80 and 443, checked and connected to as the gateway's egress port
     does (`outside::pinned`: resolved once, home network refused).
5. A test stack's fake publisher is allowed by `feeds-out` only through
   `compose.relax.yaml`, which replaces Miniflux's own private-address
   relaxation.
6. The layout table, its tests and `sesh doctor`'s `network-layout`
   follow.

### US2 Backups are encrypted, without the secret store's key (F14)

1. An archive is `sesh-<time>.tar.gz.age`: the same tar, encrypted with
   age's passphrase recipient (scrypt, ChaCha20-Poly1305), so changing a
   byte or cutting it short fails restore's check.
2. The passphrase is read from `~/.config/sesh/backup-passphrase`, or
   `--passphrase-file` on restore. The file must be outside the data
   folder, readable by its owner only, and at least 16 characters. If
   there is none, the first backup makes one (32 random bytes, hex) and
   says to keep a copy away from this machine.
3. The archive's `secrets.env` holds no `INFISICAL_ENCRYPTION_KEY`.
   Restore keeps this machine's key when it has one; otherwise it says
   that the key must come from the operator's own copy, or the secret
   store be started again (`sesh secret reset-store --yes`, which now
   makes a new key when there is none).
4. The report says the data folder itself isn't encrypted.

### US3 The operator's shell reaches Compose only by name (F22)

1. `docker compose` and `docker` run with a cleared environment: only
   `PATH`, `HOME`, `TMPDIR`, Docker's own client settings (`DOCKER_HOST`,
   `DOCKER_CONTEXT`, `DOCKER_CONFIG`, `DOCKER_CERT_PATH`,
   `DOCKER_TLS_VERIFY`) and the values `sesh` sets.
2. Image overrides (`SESH_GATEWAY_IMAGE`, `SESH_EXECUTOR_IMAGE`,
   `SESH_BROWSER_IMAGE`, `SESH_RUNTIME_IMAGE`) are honoured only in stub
   mode; a household's `sesh up` refuses while one is set.
3. `sesh doctor`'s `images` check fails when a household service runs an
   image other than the one sesh names.

### US4 The router serves each key only its paths, and no remote picture (F23)

1. Each router key carries `allowed_routes`: Open WebUI's, the eval's
   and each runtime's `/v1/chat/completions` and `/v1/models`; the
   gateway's `/v1/chat/completions`, `/v1/embeddings` and `/v1/rerank`.
2. `MAX_IMAGE_URL_DOWNLOAD_SIZE_MB=0`: LiteLLM fetches no picture by its
   address (and has no way out to do it, US1).

### US5 Open WebUI's scripts (F24)

The reason specs/018 R5 gave still holds: Open WebUI 0.14.0's page has
inline scripts (`src/app.html`: the frame-resize helper and the theme
script, and SvelteKit's start-up script), so `default-src 'self'` or
`script-src 'self'` would block them unless each is listed by hash,
which changes with every release. The policy is unchanged.

### US6 The supply chain (F27)

1. Every GitHub Action is pinned by commit SHA.
2. `npm ci --ignore-scripts` in every image build; `runtime/` gets a
   Dependabot entry.
3. `sesh` resolves the gateway image to its content id once per command
   and uses that id for the schema, the features and every container, so
   the schema run as Postgres's superuser comes from the image that runs.
4. A weekly workflow rebuilds the browser image without a cache, and
   `scripts/dev-images.sh` builds the browser with `--pull --no-cache`.
5. `sesh doctor`'s `image-age` warns when the browser image is more than
   14 days old, or another of sesh's images more than 30.

## Requirements

- FR-001 LiteLLM, ntfy, SearXNG and Miniflux are on no network that isn't internal.
- FR-002 Each one's way out reaches only what US1 names.
- FR-003 An archive can't be read or changed without its passphrase, and holds no `INFISICAL_ENCRYPTION_KEY`.
- FR-004 No variable reaches Compose that sesh didn't name.
- FR-005 A household runs only the images sesh names; the gateway by id.
- FR-006 Every router key is limited to its paths.
- FR-007 Every Action is pinned by SHA; no npm install script runs in a build.

## Left for a decision

- An `https` inference server on another machine: LiteLLM would need two
  forwarders (one carrying the server's name, one looking it up), or the
  name pinned to an address when `sesh up` runs.
- SearXNG's allowlist is any public web server: narrowing it to its
  engines means choosing the engines.
- A remote `image_url` still reaches an inference server that fetches
  pictures itself: refusing one needs a check in front of the router.
- Flagging a reply's outside links (F24's second half): the relay misses
  `agent-main` and raw HTML (specs/018 R5's alternatives).
- Excluding the data folder from Time Machine itself (`tmutil addexclusion`): `sesh backup` and the architecture doc say to, but sesh changes no setting of the Mac's.

## Not checked here

The stack tests (CI runs them); Open WebUI, LiteLLM, ntfy, SearXNG and
Miniflux weren't run behind their new ways out here, and a household's
`router-out` (its alias for `host.docker.internal`, ahead of Docker
Desktop's own name for the host) wasn't run on a Mac.

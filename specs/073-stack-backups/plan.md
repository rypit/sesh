# Plan: The stack's ways out, its images and its backups

## Research

| Question | Source | Answer |
|---|---|---|
| Does an internal network stop a container reaching the host, and is a port published for a container only on internal networks? | specs/054 plan.md (Docker's docs, checked on Engine 29.10.1) | It does with `gateway_mode_ipv4: isolated`; no port is published, hence forwarders |
| Does a container resolve its own network alias? | Checked on Engine 29.10.1 (busybox, an alias on an internal network) | Yes: a forwarder carrying a name can't also look that name up through Docker's DNS, only through its hosts file |
| Does Compose take an image id as `image:`? | Checked (Compose 5.8.1) | Yes |
| Does ntfy's upstream poll go through `HTTPS_PROXY`? | ntfy v2.38.4 `server/server.go` `forwardPollRequest`: `&http.Client{Timeout}` | Yes (Go's default transport) |
| Does Miniflux 2.3.6 go through `HTTP(S)_PROXY`? | `internal/reader/fetcher/request_builder.go` | Yes (`httpproxy.FromEnvironment`), trusting the proxy's own address; its private-address check stays for direct dials |
| Does SearXNG take an outgoing proxy? | SearXNG settings, `outgoing.proxies` (`all://`) | Yes |
| Does LiteLLM 1.113.3 honour proxy variables? | `llms/custom_httpx/http_handler.py` | Only on some paths (`AIOHTTP_TRUST_ENV`), so it gets a forwarder |
| Is a key's `allowed_routes` an enterprise feature? | `proxy/auth/route_checks.py` `assert_key_allowed_routes_grant`; `_types.py` premium fields | No: checked for every key; only the proxy-wide `allowed_routes` is |
| Can LiteLLM's own image fetching be turned off? | `constants.py`, `image_handling.py` | `MAX_IMAGE_URL_DOWNLOAD_SIZE_MB=0` |
| Does Open WebUI 0.14.0 have inline scripts? | `src/app.html` at v0.14.0 | Yes, two, plus SvelteKit's start-up script |

## Design

- `crates/sesh-gateway/src/proxy.rs`: `sesh-gateway proxy <port>
  <allow>`; `<allow>` is `none`, or `public` and/or `host:port` entries.
  It reads a request head with `core::egress::parse_head`, refuses what
  isn't allowed with 403, resolves `public` through `outside::pinned`
  (ports 80 and 443 only), and copies bytes.
- `sesh_core::layout`: `router-port`, `ntfy-port` forwarders; `router-out`
  (household only, its port per install: `Install::router_out`); the
  proxies (`PROXIES`); `NO_WAY_OUT` gains the four services.
- `deploy/compose.yaml`, `compose.stub.yaml`, `compose.relax.yaml`,
  `searxng/settings.yml`; `ways_out.rs` writes `compose/ways-out.yaml`
  (ntfy's proxy's command, and a household's `router-out`), and gives
  the router's config `router-out` in an http server's place.
- `backup.rs`: age's `scrypt::Recipient`/`Identity`; the passphrase
  file; `secrets.env` without the Infisical key; restore keeps this
  machine's key.
- `host/compose.rs`: `env_clear` and an allowlist; `image_info`
  (id and creation time); the gateway image resolved once.
- `up/mod.rs`: `allowed_routes` on every key; refuses an override in a
  household.
- `doctor`: `images` and `image-age`.
- CI: SHAs; `browser-weekly.yml`; Dependabot `runtime/`.

## Tests

Unit tests in each module named above; the stack tests that read the
networks or the relaxations follow the new layout (strict.rs).

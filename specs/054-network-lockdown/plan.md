# Plan: Network lockdown

## Research (Docker's own documentation, read 2026-12-13)

| Question | What the docs say | Checked here (Engine 29.10.1, Compose 5.8.1) |
|---|---|---|
| Does `internal: true` stop a container reaching the host? | No: "containers can still access services listening on the host's bridge address" unless the gateway mode is `isolated` (port-publishing, "Isolated"); added in Engine 28.0.0 for `--internal` only | Yes, it reached the host; with `isolated`, "Network unreachable" |
| Is a port published for a container only on internal networks? | Not stated | No: nothing listens, `docker port` is empty |
| Do outside names resolve on an internal network? | Not since Engine 26.0.0 (CVE-2024-29018) | SERVFAIL |
| Does Compose recreate a network whose `driver_opts` changed? | Compose file reference: networks | Yes, on `up` |
| Docker Desktop for Mac and the host's loopback | Desktop's traffic leaves from its own process; `host.docker.internal` "resolves to the internal IP address of your host"; nothing on loopback-only services | Not checkable here |

Sources: docs.docker.com/engine/network/drivers/bridge, /engine/network/port-publishing,
/desktop/features/networking, /desktop/features/networking/networking-how-tos,
/engine/release-notes/26.0, /engine/release-notes/28, /reference/compose-file/networks;
docker.com/blog "Docker Engine 28: hardening container networking by default".

## Design

- `x-isolated` anchor in `deploy/compose.yaml`, used by every internal
  network; the other Compose files write the option out (an anchor does
  not cross files). `up::compose::internal_network` writes it for the
  generated overlay.
- `x-forwarder` anchor: the gateway image, read-only, no capabilities,
  no new privileges, 64 MB, 64 processes, a health check on its port.
- `sesh-gateway forward` (crates/sesh-gateway/src/forward.rs): no new
  dependency; tokio's `copy_bidirectional`, 256 connections, 10 s to
  connect.
- `MINIMUM_ENGINE` 25 → 28; `setup::too_old` is shared by setup and up.

## Tests

- sesh-core layout: forwarders and no-way-out services (`open_webui_and_infisical_have_no_way_out`).
- sesh-cli up: `every_internal_network_is_isolated` (all Compose files
  and a generated overlay), `open_webui_and_infisical_publish_nothing_themselves`,
  `an_engine_older_than_28_stops_up_before_anything_changes`.
- sesh-gateway forward: arguments, bytes both ways, a target that is down.
- doctor and setup tests follow the new services and version.

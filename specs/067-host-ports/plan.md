# Plan: Host ports

- `deploy/compose.yaml`: `infisical-port` gets `profiles: [secret-setup]`;
  `infisical` drops its dependency on it.
- `crates/sesh-core/src/layout.rs`: `ON_DEMAND`, `ON_DEMAND_PROFILE`.
- `crates/sesh-cli/src/infisical.rs`: `PORT_SERVICE`, `with_port`.
- `crates/sesh-cli/src/up/mod.rs`, `secret_cmd.rs`: each Infisical call
  inside `with_port`.
- `crates/sesh-cli/src/host/compose.rs`: `down` names the profile.
- `crates/sesh-cli/src/doctor/mod.rs`: `secret-store-port`.
- `crates/sesh-cli/tests/stack/strict.rs`: closed-port and
  `host.docker.internal` probes.

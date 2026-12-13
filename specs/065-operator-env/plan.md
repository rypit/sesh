# Plan: Operator environment

- `deploy/compose.yaml`: the gateway's test switch is a literal `"0"`.
- `crates/sesh-cli/src/up/compose.rs`: no `SESH_BROWSER_FLAGS` in the
  browser service; a test for both.
- `deploy/browser/start.sh`: no flags from the environment.
- `secrets.rs`: the variable leaves the list of Compose variables that
  aren't secrets.

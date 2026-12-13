# Plan: Router records

- `crates/sesh-cli/src/render.rs`: two lines under `general_settings`.
- `deploy/compose.yaml`, `deploy/eval/compose.router.yaml`:
  `DISABLE_ADMIN_UI: "True"` on the router.
- Tests in `render.rs`: the config has both settings; both router
  services set the variable.

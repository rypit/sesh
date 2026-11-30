# Quickstart: Operations

1. **Back up:** `sesh backup`, then copy `backups/sesh-*.tar.gz` somewhere safe, off the server. It holds every secret.
2. **Restore on a new machine:**
   1. Install sesh and Docker, and build or pull the images.
   2. Run `sesh restore /path/to/sesh-….tar.gz`.
   3. Run `sesh up`.
3. **Upgrade:** pull the new sesh, rebuild the images, and run `sesh up`. It backs up first whenever the schema changes.
4. **Phones:**
   - set `gateway.approvals_base_url` and `ntfy.base_url` to the server's tailnet name;
   - run `tailscale serve` for 7002 and 8090;
   - check with `sesh doctor`: its `phone` check should pass.
5. **The admin API** now answers only on the server, at `127.0.0.1:7005`. The `sesh` commands use it, and nothing on the tailnet can reach it.

Stack test: `make stack-test STACK_TESTS=ops_stack`.

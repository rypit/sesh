# Quickstart: Hardening

1. **The reply limit:**
   - In stub mode, `sesh up`.
   - Have an agent run `search.web({query: "huge reply"})`.
   - The call fails with "larger than 2 MB", and `sesh audit --outcome refused` shows it with reason `reply too large`.
2. **Feeds:** under `SESH_STUB_STRICT=1`, `sesh feed add sam http://stub-llm:8000/fake/feeds/harbour.xml` is refused by the gateway ("home network"). Without strict mode, it's allowed, and `sesh up` lists `feed_allow` among the relaxations.
3. **The audit reader:**
   - `sesh audit --agent alice --since 1h`;
   - `sesh audit --owner sam --outcome refused --json`.
4. **Alerts:**
   - Subscribe to `sesh_operator` as `sesh_operator`.
   - Make an agent hit 10 refusals in an hour: one push arrives.
5. **Login flood:** send 100 requests with a bad token. The first 20 get 401 and the rest 429, and `sesh audit --agent unknown` shows at most two rows for the source.
6. **Retention:** `sesh audit prune` reports the rows it deleted.

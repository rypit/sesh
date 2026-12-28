# Quickstart: proving every time keeps its zone

Prerequisites: `make test-db`; for the stack checks, `make images` and
the stub stack (`sesh setup --stub`).

## 1. The checks (no stack)

```sh
cargo test -p sesh-gateway-core time::
cargo test -p sesh-cli --test principles every_time_keeps_its_zone
cargo test -p sesh-cli --test principles a_location_is_its_owners_alone
cargo test -p sesh-features a_kept_time_reads_the_same_after_a_zone_change
node --test app/test/whereabouts.test.js
```

Each passes; the first two fail on a branch that adds a `bigint *_at`
column or a `timestamptz` with no `_zone`.

## 2. Travel, by hand (stub stack)

1. Open the chat app in a browser set to `America/New_York`; allow
   location. Account shows the zone "from this browser" and a town.
2. Send a message. In the person's folder, the chat's `001.md` has
   `zone: America/New_York` and the heading ends in `-05:00`.
3. Set the browser to `Europe/Lisbon`; send another. Its heading ends
   in `+00:00 Europe/Lisbon`; the first heading is unchanged.
4. Ask for a schedule due in two minutes, then close the page. When it
   runs, its `Now:` line (in the stub's log) names Lisbon's
   zone and the town with its age.
5. Turn location off in Account: `GET /api/whereabouts` shows no
   location; the next `Now:` line has no town.

## 3. The setting is gone

Add `[gateway]\ntime_zone = "UTC"` to `sesh.toml`; `sesh doctor` refuses
it with the message of `contracts/cli.md`.

# Quickstart: checking until days, decay and dreaming

Prerequisites: main with this spec built; `make test-db`; a stub stack
(`STUB_SCRIPT=agent sesh up --stub`) or the owner's install.

1. **Until days**: in a chat, "Mom is staying with us until <the day
   after tomorrow>". `sesh memory read <owner>` on her page shows the
   entry with `until` in its stamp. Move the eval clock two days: recall
   still finds it as current. Three days: not found as current; after the
   sweep the day's note it was said on holds it marked ended, and
   asking "when did Mom last stay?" finds it as past.
2. **Decay**: `cargo test -p sesh-gateway-core index` runs
   `a_newer_hit_ranks_first_on_a_tie` and `an_old_hit_alone_is_found`.
3. **Dreaming**: chat once as a test person whose agent keeps memory; `sesh eval
   --only bench-dream` seeds a week, runs one dream and prints the
   card's rows, all unticked, and the dream's measures.
4. **Against main**: `sesh eval --only bench --times 3` on main and on
   the branch; `sesh eval compare <main> <branch>` sets them side by
   side.

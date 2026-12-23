# Quickstart: checking this change

Prerequisites: the repository, `git`, `python3`, the Rust toolchain.

1. The shape checks and the pins' map:
   `cargo test --locked -p sesh-cli --test specs` — every test passes,
   and the planted cases in [contracts/checks.md](contracts/checks.md)
   are among them.
2. The fetch's refusals, with no network:
   `python3 -I scripts/pinned-skills.py selftest` — prints one line a
   case and ends "ok".
3. Each pin, with the network:
   `python3 -I scripts/pinned-skills.py fetch architecture-review`,
   then `rust-rules`, then `rust-security-review` — each prints its
   folder under `target/pinned-skills/`; `git status` stays clean.
4. Everything: `make check` (needs the tests' Postgres, `make test-db`).
5. By eye: the top of `AGENTS.md` against
   [contracts/agents-md.md](contracts/agents-md.md); the three
   `SKILL.md` files against [contracts/skills.md](contracts/skills.md).

Not part of checking this change: running `rust-review` itself. That is
the owner's, on his machine, when he wants the review.

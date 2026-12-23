# Contract: how a moved file is named

## In documents

`AGENTS.md`, the skills and the comments in code call a file of the
core `core/<path>` and a file of a feature `features/<id>/<path>`.
Those short names stay. `AGENTS.md`'s map says once that `core/` is
`crates/sesh-gateway-core/src/` and `features/<id>/` is
`crates/features/<id>/src/`, and that a moved root's `mod.rs` is its
crate's `lib.rs`. A path written from the repository's root is
written new.

Past specs, ADRs before 0110 and `docs/research/` are history and
keep what they say.

## In the principle checks

`crates/sesh-cli/tests/principles.rs` reads "the gateway's sources" as
pairs of (short name, code). Its two readers gather, in place of
`crates/sesh-gateway/src`:

| Read from | Named |
| --- | --- |
| `crates/sesh-gateway-core/src/<path>` | `core/<path>` |
| `crates/features/<id>/src/<path>` | `features/<id>/<path>` |
| `crates/sesh-features/src/<path>` | `features/<path>` |
| `crates/sesh-gateway/src/<path>` | `<path>` |

So every row of the component map and of the other checks keeps its
text, except a row that named `mod.rs` of the core, of a feature or of
the features' folder, which names `lib.rs`. Test code is left out as
today: a file ending `tests.rs`, anything under `core/testing/`, and
now `features/together/`, which holds only tests. A feature's
`seed.rs` is read as code: it is not in the program, but the checks
cost it nothing.

A reader that finds nothing fails, as today. A new test,
`the_checks_read_every_file_of_the_gateway`, holds that the readers
return at least one file from the core, from every folder under
`crates/features/`, from the list's crate and from the program, and
that no `.rs` file under those four places' `src/` is skipped except
by the rule above.

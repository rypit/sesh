# Contract: `Kernel::with_cx`

`Kernel::with_cx(Open, code) -> Result<T, Lost>` is the only place a feature's context is made for a new transaction; `Within::cx` the only place one is made inside an open one. `Cx::new` is private to `core/cx.rs`.

1. `Open.owner` binds the transaction (`Scope::owner`), as every handle of the context is bound.
2. The context is for `Open.feature` and `Open.actor`; in `Open.run` when given; for `Open.agent` when given (a card put up for an agent).
3. `code` runs once. `Ok` and `Open.keep`: committed. Anything else: rolled back.
4. After a commit, and only then, the deferred worker is woken if the code added deferred work, through this context or one made `within` it.
5. `Lost::Open`: no connection or no transaction; the code never ran. `Lost::Code`: the code refused. `Lost::Commit`: the code returned `Ok` and nothing was kept.
6. A context made by `Within::cx` shares the transaction, the owner, the actor, the clock and the record of work added; its ending is the outer one's.
7. `crates/sesh-cli/tests/principles.rs` `a_features_context_is_opened_in_one_place` fails on `Cx::new(` anywhere but `core/cx.rs`.

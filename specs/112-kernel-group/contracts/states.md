# Contract: a state has one module

For an ask (`core/asks.rs`), a list row (`core/lists.rs`), a confirmation (`core/confirm.rs`) and an operation record (`core/operations.rs`):

1. The state is a closed enum of its module. The words it is stored under appear only in that module: in its `as_str`, its parse and its own SQL.
2. Reading a row turns the word into the enum; a word outside the set is a `data::Error`, never a default.
3. A reader that needs to know what to do asks the module where the row stands at a time (`Ask::stands`, `Confirmation::stands`), and matches the answer exhaustively: no `_ =>` arm over a `Stands`, `Shown` or `Said`.
4. Every move is a function of the module that runs one compare-and-set and returns whether it moved. A caller acts on that answer, never on what it read before.
5. A select by state belongs to the module, as a named function.
6. `crates/sesh-cli/tests/principles.rs` `a_states_words_live_in_its_module` fails on a state's word compared or written anywhere else in the core.

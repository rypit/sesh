# Contract: a feature's declaration

What a feature's `mod.rs` holds and what the core guarantees for each
part. It replaces §2 and §3 of
`specs/037-features-and-core/contracts/feature.md` for the
declaration's shape; everything that file says of an action, a card, a
hook and the conformance walk still holds.

## The shape

```rust
pub static NEWS: Feature = Feature {
    id: "news",
    about: &Words::new("What agents are told its tools are for."),
    offers: Offers {
        actions: &[ /* Action … */ ],
        cards: &[ /* CardDecl … */ ],
        settings: &[ /* Setting … */ ],
        ..Offers::NONE
    },
    reaches: Reaches {
        outside: &[client::FEEDS],
        ..Reaches::NONE
    },
    keeps: Keeps {
        schema: Schema { /* … */ },
        ..Keeps::NONE
    },
    #[cfg(test)]
    seed: Some(&tests::SEED),
    ..Feature::NONE
};
```

A feature names `id`, `about` and the parts it has. Inside a part it
names the fields it sets. Nothing else is written.

## The parts

| Part | Field | Type | Empty |
| --- | --- | --- | --- |
| `offers: Offers` | `actions` | `&'static [Action]` | `&[]` |
| | `cards` | `&'static [CardDecl]` | `&[]` |
| | `settings` | `&'static [Setting]` | `&[]` |
| | `empties` | `&'static [Empty]` | `&[]` |
| `reaches: Reaches` | `outside` | `&'static [Outside]` | `&[]` |
| | `credentials` | `&'static [Credential]` | `&[]` |
| | `purposes` | `&'static [&'static Purpose]` | `&[]` |
| | `session` | `Option<&'static Session>` | `None` |
| `keeps: Keeps` | `schema` | `Schema` | `Schema::NONE` |
| | `searchable` | `&'static [Kind]` | `&[]` |
| | `searches` | `Searches` | `Searches::Own` |
| | `files` | `Option<&'static dyn FileSource>` | `None` |
| | `shelf` | `bool` | `false` |
| | `knows` | `Option<&'static dyn Knows>` | `None` |
| `background: Background` | `deferred` | `&'static [Deferred]` | `&[]` |
| | `runs` | `Option<&'static Runs>` | `None` |
| | `takes` | `Option<&'static Takes>` | `None` |
| `hooks: Hooks` | as before | | `Hooks::NONE` |
| `test_only` | | `bool` | `false` |
| `seed` (test builds) | | `Option<&'static dyn Seed>` | `None` |

`Feature`, and each part, is `Clone + Copy` and has `NONE`.

What each field means, and what the core does with it, is unchanged
from specs/037's contract; `runs` is [runs.md](runs.md)'s, and
`outside` gains what [outside-tools.md](outside-tools.md) says.

## What the core provides

Where an action is offered:

| Constant | Tool | Command |
| --- | --- | --- |
| `Surfaces::TOOL` | any run | none |
| `Surfaces::TOOL_AND_COMMAND` | any run | printed as JSON |
| `Surfaces::COMMAND` | none | printed as JSON |
| `Surfaces::CARD` | none | none (a card's button, or the core) |

A feature writes its own `Surfaces` only for one that differs (a tool
of a chat's run only; a command printed as lines).

The change that always asks:

```rust
does: crate::asked!(Prompt { /* … */ }, "added", false, crate::checked!(actions::check_add)),
// and, where it is listed in a run held to its step (specs/100):
does: crate::asked!(Prompt { /* … */ }, "added", false, CHECK, InStep::Listed(&actions::ADD_LISTING)),
```

It is a macro of the core's, beside `typed!` and `checked!`, and not a
function: a prompt's lists are written in place, and a list of values
with a destructor (its words) is allowed in place only in a literal of
a `static`, never in a call's arguments.

`asked!(prompt, done, repeat_safe, check)` is: no scope, asks
every time, no standing rule, confirms, counts, `InStep::Bound`.

The status of a grant: a feature that declares a grant lists
`crate::core::grants::STATUS` among its actions
([outside-tools.md](outside-tools.md)).

## A change's standing in a run held to its step

`Change::in_step: InStep` (was `in_job: InJob`): `Bound`, `Reads`,
`Note`, `Listed(&Listing)`, each as before.

## What is checked

- At build: a field a part does not have, or a part's field of the
  wrong type, does not compile.
- At start and in the conformance walk
  (`every_registered_feature_conforms`): the id is a valid feature id;
  `about` is not empty; and everything the walk checked before, read
  from the parts.
- The walk, new: a feature with a grant offers the core's `STATUS` and
  no status of its own; a declared `Script`'s keys are settings of the
  feature; an `Outside` with tools is reached by a feature with a
  grant.

## Removing a feature

As before: its folder, its registry line, its fake and its eval task.
Nothing in the core names it; for the two features that start runs,
that now includes the core's run model.

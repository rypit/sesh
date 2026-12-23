//! `testgate` (test stacks only; specs/004 research R7): one change that
//! always asks, scoped by its note, so a stack test and the eval exercise
//! approvals and standing rules with no outside service. It does nothing
//! but say it was done. Never in a production registry
//! (`sesh_features::registry`).

#![forbid(unsafe_code)]

use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use sesh_gateway_core::cx::{Cx, Outcome, Refusal};
use sesh_gateway_core::declare::InStep;
use sesh_gateway_core::declare::{
    Action, Ask, Change, Does, Feature, KeyField, Offers, Prompt, Sample, Surfaces, ToolIn, Words,
};
use sesh_gateway_core::policy::{Kind, ScopeField, Source};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Act {
    /// A note the person sees on the ask, and a standing rule matches.
    #[serde(default)]
    #[schemars(length(max = 2000))]
    pub note: Option<String>,
}

fn act<'a>(_: &'a mut Cx<'_>, _: Act) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async { Ok(Outcome::result(json!({"done": true}))) })
}

pub static TESTGATE: Feature = Feature {
    id: "testgate",
    about: &Words::new("Test stacks only: an action that always asks the person first."),
    offers: Offers {
        actions: &[Action {
            id: "act",
            about: Words::new("A test action that changes nothing; it asks the person first."),
            does: Does::Change(Change {
                scope: &[ScopeField {
                    name: "note",
                    kind: Kind::Exact,
                    source: Source::Arg("note"),
                }],
                ask: Ask::Always(Prompt {
                    question: Words::new("Carry out the test action?"),
                    note: None,
                    yes: Words::new("Carry it out"),
                    no: Words::new("Don't"),
                    fields: &[KeyField {
                        arg: "note",
                        label: Words::new("Note"),
                        kind: sesh_gateway_core::declare::Shows::Quote,
                    }],
                    choices: &[],
                    about: None,
                    samples: &[Sample {
                        name: "note",
                        args: || json!({"note": "A test note"}),
                        about: &[],
                        here: false,
                        files: &[],
                    }],
                }),
                standing: true,
                repeat_safe: false,
                confirms: true,
                done: Words::new("done"),
                check: None,
                counts: true,
                in_step: InStep::Bound,
            }),
            surfaces: Surfaces {
                tool: Some(ToolIn::AnyRun),
                command: None,
            },
            run: sesh_gateway_core::typed!(act),
        }],
        ..Offers::NONE
    },
    test_only: true,
    ..Feature::NONE
};

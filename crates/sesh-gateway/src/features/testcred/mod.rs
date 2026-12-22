//! `testcred` (test stacks only; specs/004 research R7, specs/014): one
//! read that sends the install's `TOKEN` credential to the test upstream
//! (the stub's `/testcred`, which answers whether it was the expected
//! one), so a stack test proves a credential set through the secret store
//! reaches only its own service, across a rotation and a restore. Only
//! whether it worked comes back, never the credential. Never in a
//! production registry (`features::registry`).

use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{
    Action, Credential, CredentialKind, Does, Feature, Hooks, Hosts, Outside, Schema, Searches,
    Surfaces, ToolIn, Whose, Words,
};
use crate::core::input::NoArgs;
use crate::core::outside::Req;
use futures_util::future::BoxFuture;
use serde_json::json;

/// The test upstream: the stub, in a test stack.
pub const UPSTREAM: Outside = Outside {
    component: "test-upstream",
    hosts: Hosts::At("http://stub-llm:8000"),
    reply_max: 4096,
    secs: 15,
    gap_ms: 0,
};

const NOT_SET: Words = Words::new("The test credential TOKEN is not set.");

fn check<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let token = cx
            .secrets
            .get("TOKEN")
            .await?
            .ok_or(Refusal::Invalid(NOT_SET))?;
        let r = cx
            .outside
            .call(
                UPSTREAM.component,
                "/testcred",
                &[],
                Req {
                    bearer: Some(&token),
                    ..Req::default()
                },
            )
            .await?;
        Ok(Outcome::result(json!({"ok": r.success()})))
    })
}

pub static TESTCRED: Feature = Feature {
    id: "testcred",
    about: Words::new("Test stacks only: a read that uses the install's test credential."),
    actions: &[Action {
        id: "check",
        about: Words::new(
            "Calls the test service with the test credential; says only whether it was accepted.",
        ),
        does: Does::Read,
        surfaces: Surfaces {
            tool: Some(ToolIn::AnyRun),
            command: Some(crate::core::declare::Print::Json),
        },
        run: crate::typed!(check),
    }],
    cards: &[],
    hooks: Hooks::NONE,
    knows: None,
    schema: Schema::NONE,
    outside: &[UPSTREAM],
    credentials: &[Credential {
        name: "TOKEN",
        whose: Whose::Install,
        kind: CredentialKind::Key,
        rotate: None,
    }],
    purposes: &[],
    searchable: &[],
    searches: Searches::Own,
    files: None,
    shelf: false,
    profile: crate::core::declare::Profile::Complete,
    deferred: &[],
    runs: None,
    empties: &[],
    takes: None,
    settings: &[],
    session: None,
    test_only: true,
    #[cfg(test)]
    seed: None,
};

#[cfg(test)]
mod tests;

//! `testcred` (test stacks only; specs/004 research R7, specs/014): one
//! read that sends the install's `TOKEN` credential to the test upstream
//! (the stub's `/testcred`, which answers whether it was the expected
//! one), so a stack test proves a credential set through the secret store
//! reaches only its own service, across a rotation and a restore. Only
//! whether it worked comes back, never the credential. Never in a
//! production registry (`sesh_features::registry`).

#![forbid(unsafe_code)]

use futures_util::future::BoxFuture;
use serde_json::json;
use sesh_gateway_core::cx::{Cx, Outcome, Refusal};
use sesh_gateway_core::declare::{
    Action, Credential, CredentialKind, Does, Feature, Hosts, Offers, Outside, Reaches, Surfaces,
    ToolIn, Whose, Words,
};
use sesh_gateway_core::input::NoArgs;
use sesh_gateway_core::outside::Req;

/// The test upstream: the stub, in a test stack.
pub const UPSTREAM: Outside = Outside {
    component: "test-upstream",
    hosts: Hosts::At("http://stub-llm:8000"),
    reply_max: 4096,
    secs: 15,
    gap_ms: 0,
    tools: &[],
    services: &[],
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
    about: &Words::new("Test stacks only: a read that uses the install's test credential."),
    offers: Offers {
        actions: &[Action {
            id: "check",
            about: Words::new(
                "Calls the test service with the test credential; says only whether it was accepted.",
            ),
            does: Does::Read,
            surfaces: Surfaces {
                tool: Some(ToolIn::AnyRun),
                command: Some(sesh_gateway_core::declare::Print::Json),
            },
            run: sesh_gateway_core::typed!(check),
        }],
        ..Offers::NONE
    },
    reaches: Reaches {
        outside: &[UPSTREAM],
        credentials: &[Credential {
            name: "TOKEN",
            whose: Whose::Install,
            kind: CredentialKind::Key,
            rotate: None,
        }],
        ..Reaches::NONE
    },
    test_only: true,
    ..Feature::NONE
};

#[cfg(test)]
mod tests;

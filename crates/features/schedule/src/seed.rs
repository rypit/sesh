//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use futures_util::future::BoxFuture;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::testing::world::{A1, B1};

/// The conformance walk's seed: one schedule of the owner's.
pub(super) struct ScheduleSeed;

pub(super) static SEED: ScheduleSeed = ScheduleSeed;

impl sesh_gateway_core::declare::Seed for ScheduleSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<sesh_gateway_core::declare::Ids, Refusal>> {
        Box::pin(async move {
            let id = sesh_core::util::random_hex(16).unwrap();
            let t = super::trigger::Trigger::Every { minutes: 60 };
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    name: "Seeded",
                    request: &format!("seeded {mark}"),
                    trigger: &t,
                    recipe: None,
                    chat: None,
                    next_run_at: cx.now + 3600,
                    ends_at: cx.now + 86_400 * 30,
                    rings: false,
                    now: cx.now,
                },
            )
            .await?;
            Ok(vec![("id", id)])
        })
    }
}
